//! Windows bildirimleri: kendi kutusu saydam yapılıp ekran dışına alınır, içeriği bizim kartımızda gösterilir.
//! Okuyamadığımız bildirimde kutu yerine geri konur; hiçbir bildirim kaybolmaz.
use crate::image::Pixels;
use crate::shell;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::UI::Notifications::Management::{UserNotificationListener as Listener, UserNotificationListenerAccessStatus as Access};
use windows::UI::Notifications::{NotificationKinds, UserNotification};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Default)]
pub struct Note {
    pub id: u32, // 0: bizim kendi haberimiz
    pub app: String,
    pub aumid: String,
    pub title: String,
    pub body: String,
    pub time: String,
    pub buttons: Vec<String>,
    pub icon: Option<Arc<Pixels>>,
}

pub enum Ask {
    Shown(isize), // Windows'un kutusu çıktı
    List,
    Remove(u32),
    Clear,
    Open,         // canlı kutuya tıkla
    Press(usize), // canlı kutunun düğmesi
}

/// Kartı gösterilecek yeniler ve paneldeki bütün liste (en yeni başta).
pub static FRESH: Mutex<Vec<Note>> = Mutex::new(Vec::new());
pub static ALL: Mutex<Vec<Note>> = Mutex::new(Vec::new());
/// Kutusu hâlâ açık olan bildirim: düğmeleri ancak bu sürede çalışır.
pub static LIVE: AtomicU32 = AtomicU32::new(0);
static ENABLED: AtomicBool = AtomicBool::new(false);
static ALLOWED: AtomicBool = AtomicBool::new(false);
static SENDER: Mutex<Option<Sender<Ask>>> = Mutex::new(None);
static PLACE: Mutex<(i32, i32)> = Mutex::new((0, 0));
const AWAY: i32 = -8000;
const SHOWN: u32 = 0x8018; // EVENT_OBJECT_UNCLOAKED

pub fn ask(a: Ask) {
    if let Some(s) = SENDER.lock().unwrap().as_ref() {
        let _ = s.send(a);
    }
}

fn is_toast(h: HWND) -> bool {
    matches!(shell::title(h).as_str(), "Yeni bildirim" | "New notification") && shell::class_of(h) == "Windows.UI.Core.CoreWindow"
}

extern "system" fn shown(_: HWINEVENTHOOK, _: u32, h: HWND, object: i32, _: i32, _: u32, _: u32) {
    if object == 0 && ENABLED.load(Relaxed) && ALLOWED.load(Relaxed) && is_toast(h) {
        veil(h, true);
        move_away(h);
        ask(Ask::Shown(h.0 as isize));
    }
}

/// Kutuyu saydam yapar ya da geri getirir. Yalnız taşımak yetmiyor: Windows açılış
/// animasyonu bitene kadar eski yerinde çiziyor.
fn veil(h: HWND, on: bool) {
    unsafe {
        let style = GetWindowLongW(h, GWL_EXSTYLE);
        let layered = WS_EX_LAYERED.0 as i32;
        if on {
            if style & layered == 0 {
                SetWindowLongW(h, GWL_EXSTYLE, style | layered);
            }
            let _ = SetLayeredWindowAttributes(h, COLORREF(0), 0, LWA_ALPHA);
        } else if style & layered != 0 {
            let _ = SetLayeredWindowAttributes(h, COLORREF(0), 255, LWA_ALPHA);
            SetWindowLongW(h, GWL_EXSTYLE, style & !layered);
        }
    }
}

/// Windows'un bütün bildirim kutuları için.
pub fn veil_all(on: bool) {
    let mut last = None;
    while let Ok(h) = unsafe { FindWindowExW(None, last, w!("Windows.UI.Core.CoreWindow"), None) } {
        if is_toast(h) {
            veil(h, on);
        }
        last = Some(h);
    }
}

pub fn enable(on: bool) {
    ENABLED.store(on, Relaxed);
    if ALLOWED.load(Relaxed) {
        veil_all(on);
    }
}

fn move_away(h: HWND) {
    let r = shell::window_rect(h);
    if r.left > AWAY / 2 {
        *PLACE.lock().unwrap() = (r.left, r.top);
        place(h, AWAY, AWAY);
    }
}

fn place(h: HWND, x: i32, y: i32) {
    unsafe {
        let _ = SetWindowPos(h, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

fn hidden(h: HWND) -> bool {
    let mut cloaked = 0u32;
    unsafe {
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4);
        cloaked != 0 || !IsWindow(Some(h)).as_bool()
    }
}

struct Live {
    window: HWND,
    since: Instant,
    found: bool,
}

/// `message`: WPARAM 1 yeni bildirim, 0 liste hazır.
pub fn start(target: HWND, message: u32) {
    let (tx, rx) = channel();
    *SENDER.lock().unwrap() = Some(tx);
    unsafe { SetWinEventHook(SHOWN, SHOWN, None, Some(shown), 0, 0, WINEVENT_OUTOFCONTEXT) };
    let target = target.0 as isize;
    let tell = move |fresh: usize| unsafe {
        let _ = PostMessageW(Some(HWND(target as _)), message, WPARAM(fresh), LPARAM(0));
    };
    let _ = std::thread::Builder::new().stack_size(256 * 1024).spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let Ok(listener) = Listener::Current() else { return };
        let mut access = listener.GetAccessStatus().unwrap_or_default();
        if access == Access::Unspecified {
            access = listener.RequestAccessAsync().and_then(|a| a.join()).unwrap_or(access);
        }
        if access != Access::Allowed {
            return;
        }
        let mut icons = HashMap::new();
        let mut seen: HashSet<u32> = all(&listener).iter().filter_map(|n| n.Id().ok()).collect();
        ALLOWED.store(true, Relaxed);
        enable(ENABLED.load(Relaxed));
        let mut live: Option<Live> = None;
        loop {
            let ask = if live.is_some() {
                rx.recv_timeout(Duration::from_millis(120))
            } else {
                rx.recv().map_err(|_| RecvTimeoutError::Disconnected)
            };
            match ask {
                Ok(Ask::Shown(h)) => {
                    LIVE.store(0, Relaxed);
                    live = Some(Live { window: HWND(h as _), since: Instant::now(), found: false });
                }
                Ok(Ask::Open) => {
                    live.as_ref().and_then(|l| press(l.window, None).ok());
                }
                Ok(Ask::Press(n)) => {
                    live.as_ref().and_then(|l| press(l.window, Some(n)).ok());
                }
                Ok(change) => {
                    let _ = match change {
                        Ask::Remove(id) => listener.RemoveNotification(id),
                        Ask::Clear => {
                            // Toplu silme yalnız mağaza uygulamalarına açık; tek tek silmek hepsine
                            all(&listener).iter().filter_map(|n| n.Id().ok()).for_each(|id| {
                                let _ = listener.RemoveNotification(id);
                            });
                            Ok(())
                        }
                        _ => Ok(()),
                    };
                    let list = all(&listener).iter().rev().take(40).filter_map(|n| read(n, &mut icons).ok()).collect();
                    *ALL.lock().unwrap() = list;
                    tell(0);
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            let Some(l) = &mut live else { continue };
            let age = l.since.elapsed().as_millis();
            if age > 400 && hidden(l.window) {
                LIVE.store(0, Relaxed);
                veil(l.window, ENABLED.load(Relaxed)); // gösteremediğimiz için açılmış olabilir
                live = None;
                continue;
            }
            let given_up = l.found && LIVE.load(Relaxed) == u32::MAX;
            if given_up {
                continue; // Windows kendi göstersin
            }
            move_away(l.window);
            let mut fresh: Vec<Note> = vec![];
            for n in all(&listener) {
                if n.Id().is_ok_and(|id| seen.insert(id)) {
                    fresh.extend(read(&n, &mut icons));
                }
            }
            if fresh.is_empty() && !l.found && age > 700 {
                // Listede yok (yenilenen ya da saklanmayan bildirim): yazıları kutudan oku.
                match look(l.window).ok().filter(|n| !n.title.is_empty()) {
                    Some(n) => fresh.push(n),
                    None => {
                        let (x, y) = *PLACE.lock().unwrap();
                        place(l.window, x, y);
                        veil(l.window, false);
                        l.found = true;
                        LIVE.store(u32::MAX, Relaxed);
                        continue;
                    }
                }
            }
            if let Some(last) = fresh.last_mut() {
                l.found = true;
                if last.buttons.is_empty() {
                    last.buttons = look(l.window).map(|n| n.buttons).unwrap_or_default();
                }
                LIVE.store(last.id, Relaxed);
                FRESH.lock().unwrap().append(&mut fresh);
                tell(1);
            }
        }
    });
}

fn all(l: &Listener) -> Vec<UserNotification> {
    let read = || l.GetNotificationsAsync(NotificationKinds::Toast)?.join();
    let mut all: Vec<UserNotification> = read().map(|v| v.into_iter().collect()).unwrap_or_default();
    all.sort_by_key(|n| n.CreationTime().map_or(0, |t| t.UniversalTime));
    all
}

fn read(n: &UserNotification, icons: &mut HashMap<String, Option<Arc<Pixels>>>) -> Result<Note> {
    let mut lines = vec![];
    for b in n.Notification()?.Visual()?.Bindings()? {
        for t in b.GetTextElements()? {
            lines.push(t.Text()?.to_string().split_whitespace().collect::<Vec<_>>().join(" "));
        }
        break; // ilk düzen yeter; diğerleri aynı yazının kısa hali
    }
    lines.retain(|l| !l.is_empty());
    let (app, aumid) = match n.AppInfo() {
        Ok(a) => (a.DisplayInfo()?.DisplayName()?.to_string(), a.AppUserModelId()?.to_string()),
        Err(_) => ("Bildirim".into(), String::new()),
    };
    let icon = match aumid.as_str() {
        "" => None,
        id => icons.entry(id.into()).or_insert_with(|| shell::icon(id, 48).map(Arc::new)).clone(),
    };
    let title = if lines.is_empty() { app.clone() } else { lines.remove(0) };
    let time = ago(n.CreationTime()?.UniversalTime);
    Ok(Note { id: n.Id()?, app, aumid, title, body: lines.join(" · "), time, buttons: vec![], icon })
}

/// `t`: 1601'den beri 100 nanosaniye.
fn ago(t: i64) -> String {
    let now = unsafe { GetSystemTimeAsFileTime() };
    let now = ((now.dwHighDateTime as i64) << 32) | now.dwLowDateTime as i64;
    match (now - t) / 600_000_000 {
        m if m < 1 => "şimdi".into(),
        m if m < 60 => format!("{m} dk"),
        m if m < 60 * 24 => format!("{} sa", m / 60),
        m => format!("{} gün", m / 60 / 24),
    }
}

pub(crate) fn elements(h: HWND) -> Result<Vec<IUIAutomationElement>> {
    unsafe {
        let ui: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
        let found = ui.ElementFromHandle(h)?.FindAll(TreeScope_Descendants, &ui.CreateTrueCondition()?)?;
        (0..found.Length()?).map(|i| found.GetElement(i)).collect()
    }
}

/// Ekran dışındaki kutunun yazıları ve düğmeleri.
fn look(h: HWND) -> Result<Note> {
    let mut n = Note { time: "şimdi".into(), ..Default::default() };
    let mut writes = false; // yazı kutusu varsa düğmesi tek başına işe yaramaz
    for e in elements(h)? {
        let (id, name) = unsafe { (e.CurrentAutomationId()?.to_string(), e.CurrentName()?.to_string()) };
        writes |= unsafe { e.CurrentControlType()? } == UIA_EditControlTypeId;
        match id.as_str() {
            "SenderName" => n.app = name,
            "TitleText" => n.title = name,
            "MessageText" => n.body = name,
            "VerbButton" => n.buttons.push(name),
            _ => {}
        }
    }
    if writes {
        n.buttons.clear();
    }
    n.buttons.truncate(3);
    Ok(n)
}

/// `button`: yoksa bildirimin kendisi.
fn press(h: HWND, button: Option<usize>) -> Result<()> {
    let mut left = button.unwrap_or(0);
    for e in elements(h)? {
        let id = unsafe { e.CurrentAutomationId()?.to_string() };
        let match_ = if button.is_some() { id == "VerbButton" } else { id.ends_with("ToastView") };
        if match_ && left == 0 {
            return unsafe { e.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)?.Invoke() };
        }
        left -= match_ as usize;
    }
    Ok(())
}
