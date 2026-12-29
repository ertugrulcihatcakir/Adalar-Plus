//! Windows tuşu bizim Başlat'ı açsın. Kendi iş parçacığında durur ki çizim klavyeyi geciktirmesin.
//! Yalnızca Windows tuşu, Ctrl+Esc, Alt+Boşluk, Win+Shift+C, panel açıkken Esc ve Gezgin'deki Boşluk ile ilgilenir; hiçbir tuş kaydedilmez.
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::Relaxed};
use windows::Win32::Foundation::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const START: u32 = WM_APP + 2;
pub const ESCAPE: u32 = WM_APP + 3;
pub const PICK: u32 = WM_APP + 11; // Win + Shift + C
pub const FIND: u32 = WM_APP + 9; // Alt + Boşluk
pub const LOOK: u32 = WM_APP + 17; // Gezgin'de Boşluk
/// Panel açıkken Esc onu kapatır, alttaki uygulamaya gitmez.
pub static PANEL_OPEN: AtomicBool = AtomicBool::new(false);

static TARGET: AtomicIsize = AtomicIsize::new(0);
static SPACE: AtomicBool = AtomicBool::new(false); // Alt + Boşluk'un boşluğu hâlâ basılı
static ALONE: AtomicBool = AtomicBool::new(false);
const OURS: usize = 0xADA1;
const NOTHING: VIRTUAL_KEY = VIRTUAL_KEY(0xE8); // hiçbir işe atanmamış tuş

pub fn listen(target: HWND) {
    TARGET.store(target.0 as isize, Relaxed);
    let _ = std::thread::Builder::new().stack_size(64 * 1024).spawn(|| unsafe {
        let Ok(_hook) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), None, 0) else { return };
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {}
    });
}

fn tell(message: u32) {
    tell_with(message, 0);
}

fn tell_with(message: u32, value: isize) {
    unsafe {
        let _ = PostMessageW(Some(HWND(TARGET.load(Relaxed) as _)), message, WPARAM(value as usize), LPARAM(0));
    }
}

/// Öndeki pencerede klavye dosya listesindeyse (ad değiştirme ya da arama kutusunda değil) o pencere.
unsafe fn file_list() -> Option<HWND> {
    let front = GetForegroundWindow();
    let mut info = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    GetGUIThreadInfo(GetWindowThreadProcessId(front, None), &mut info).ok()?;
    let class = |h: HWND| {
        let mut name = [0u16; 32];
        let n = GetClassNameW(h, &mut name) as usize;
        String::from_utf16_lossy(&name[..n])
    };
    let list = matches!(class(info.hwndFocus).as_str(), "DirectUIHWND" | "SysListView32");
    (list && class(GetParent(info.hwndFocus).ok()?) == "SHELLDLL_DefView").then_some(front)
}

fn send(keys: &[(VIRTUAL_KEY, bool)]) {
    let all: Vec<INPUT> = keys
        .iter()
        .map(|(k, up)| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: *k,
                    dwFlags: if *up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) },
                    dwExtraInfo: OURS,
                    ..Default::default()
                },
            },
        })
        .collect();
    unsafe {
        SendInput(&all, size_of::<INPUT>() as i32);
    }
}

/// Zararsız bir tuş: Windows odağı ancak son girdiyi üreten programa verir.
pub fn nudge() {
    send(&[(NOTHING, false), (NOTHING, true)]);
}

unsafe extern "system" fn on_key(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    let next = || CallNextHookEx(None, code, w, l);
    if code < 0 {
        return next();
    }
    let k = &*(l.0 as *const KBDLLHOOKSTRUCT);
    if k.dwExtraInfo == OURS {
        return next();
    }
    let key = VIRTUAL_KEY(k.vkCode as u16);
    let down = w.0 as u32 == WM_KEYDOWN || w.0 as u32 == WM_SYSKEYDOWN;
    match (key, down) {
        (VK_LWIN | VK_RWIN, true) => {
            // Basılı tutunca tekrar gelir; ilk basışta başka tuş basılı değilse tek başına sayılır.
            if GetAsyncKeyState(key.0 as i32) >= 0 {
                ALONE.store(true, Relaxed);
            }
        }
        (VK_LWIN | VK_RWIN, false) if ALONE.swap(false, Relaxed) => {
            // Araya boş tuş girince Windows kendi Başlat'ını açmaz.
            send(&[(NOTHING, false), (NOTHING, true), (key, true)]);
            tell(START);
            return LRESULT(1);
        }
        (VK_ESCAPE, true) if GetAsyncKeyState(VK_CONTROL.0 as i32) < 0 && GetAsyncKeyState(VK_SHIFT.0 as i32) >= 0 => {
            tell(START);
            return LRESULT(1);
        }
        (VK_ESCAPE, true) if PANEL_OPEN.load(Relaxed) => {
            tell(ESCAPE);
            return LRESULT(1);
        }
        (VK_SPACE, false) if SPACE.swap(false, Relaxed) => return LRESULT(1),
        (VK_SPACE, true) if SPACE.load(Relaxed) => return LRESULT(1),
        (VK_SPACE, true) if k.flags.contains(LLKHF_ALTDOWN) && GetAsyncKeyState(VK_CONTROL.0 as i32) >= 0 => {
            SPACE.store(true, Relaxed);
            nudge(); // Alt tek başına bırakılmış sayılıp uygulamanın menüsünü açmasın
            tell(FIND);
            return LRESULT(1);
        }
        // Tuş yutulmaz: Gezgin de görür, biz yalnız seçili dosyaya bakarız
        (VK_SPACE, true)
            if GetAsyncKeyState(VK_SPACE.0 as i32) >= 0
                && [VK_CONTROL, VK_SHIFT, VK_LWIN, VK_RWIN].iter().all(|k| GetAsyncKeyState(k.0 as i32) >= 0) =>
        {
            ALONE.store(false, Relaxed);
            if let Some(front) = file_list() {
                tell_with(LOOK, front.0 as isize);
            }
        }
        (VK_C, true) if [VK_LWIN, VK_RWIN].iter().any(|k| GetAsyncKeyState(k.0 as i32) < 0) && GetAsyncKeyState(VK_SHIFT.0 as i32) < 0 => {
            ALONE.store(false, Relaxed);
            tell(PICK);
            return LRESULT(1);
        }
        (_, true) => ALONE.store(false, Relaxed),
        _ => {}
    }
    next()
}
