//! Video ve ses oynatır. İş ayrı süreçtedir: görüntü kütüphaneleri belleğimizde kalmaz, bozuk dosyada yalnız o düşer.
use std::io::{BufRead, BufReader, Write};
use std::os::windows::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Mutex;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const VIDEOS: [&str; 9] = ["mp4", "mov", "webm", "mkv", "avi", "m4v", "wmv", "3gp", "mpg"];
pub const SOUNDS: [&str; 8] = ["mp3", "wav", "m4a", "flac", "ogg", "opus", "aac", "wma"];

#[derive(Clone, Copy, Default)]
pub struct State {
    run: u32,
    pub window: isize,
    pub size: (u32, u32), // ses ise 0
    pub length: f64,
    pub at: f64,
    pub paused: bool,
    pub volume: f64,
    pub ready: bool,
    pub failed: bool,
}

static STATE: Mutex<State> = Mutex::new(State { run: 0, window: 0, size: (0, 0), length: 0.0, at: 0.0, paused: false, volume: 1.0, ready: false, failed: false });
static RUNS: AtomicU32 = AtomicU32::new(0);

pub struct Player {
    child: Child,
}

impl Player {
    /// Durum değiştikçe `target` penceresine `message` gelir.
    pub fn start(path: &str, target: HWND, message: u32) -> Option<Player> {
        let mut child = Command::new(std::env::current_exe().ok()?)
            .args(["--oynat", path])
            .creation_flags(0x0800_0000) // penceresiz
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let out = child.stdout.take()?;
        let run = RUNS.fetch_add(1, Relaxed) + 1;
        *STATE.lock().unwrap() = State { run, volume: 1.0, ..Default::default() };
        let target = target.0 as isize;
        let _ = std::thread::Builder::new().stack_size(128 * 1024).spawn(move || {
            let tell = |change: &dyn Fn(&mut State)| {
                let mut s = STATE.lock().unwrap();
                if s.run == run {
                    change(&mut s);
                    unsafe {
                        let _ = PostMessageW(Some(HWND(target as _)), message, WPARAM(0), LPARAM(0));
                    }
                }
            };
            for line in BufReader::new(out).lines().map_while(std::result::Result::ok) {
                let n: Vec<f64> = line.split(' ').skip(1).filter_map(|v| v.parse().ok()).collect();
                match (line.as_bytes().first(), n.as_slice()) {
                    (Some(b'h'), [window, w, h]) => tell(&|s| (s.window, s.size, s.ready) = (*window as isize, (*w as u32, *h as u32), true)),
                    (Some(b't'), [at, length, paused, volume]) => tell(&|s| (s.at, s.length, s.paused, s.volume) = (*at, *length, *paused > 0.0, *volume)),
                    (Some(b'x'), _) => tell(&|s| s.failed = true),
                    _ => {}
                }
            }
            tell(&|s| {
                s.window = 0;
                s.failed |= !s.ready;
            });
        });
        Some(Player { child })
    }

    pub fn state(&self) -> State {
        *STATE.lock().unwrap()
    }

    fn tell(&mut self, text: &str) {
        if let Some(pipe) = &mut self.child.stdin {
            let _ = writeln!(pipe, "{text}").and_then(|_| pipe.flush());
        }
    }

    pub fn toggle(&mut self) {
        self.tell("d 0");
    }

    pub fn seek(&mut self, to: f64) {
        STATE.lock().unwrap().at = to; // çubuk beklemeden yerine gitsin
        self.tell(&format!("g {to}"));
    }

    pub fn louder(&mut self, by: f64) {
        self.tell(&format!("s {by}"));
    }

    /// Görüntü penceresini yerine koyar; hep en üstte.
    pub fn place(&self, r: RECT) {
        let window = self.state().window;
        if window != 0 {
            let flags = SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_ASYNCWINDOWPOS;
            unsafe {
                let _ = SetWindowPos(HWND(window as _), Some(HWND_TOPMOST), r.left, r.top, r.right - r.left, r.bottom - r.top, flags);
            }
        }
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        STATE.lock().unwrap().run = 0;
        let _ = self.child.kill();
        let _ = self.child.wait(); // dosyayı bıraksın: hemen silinebilir
    }
}

// ---- Oynatan süreç ----

const COMMAND: u32 = WM_APP + 1;
const EVENT: u32 = WM_APP + 2;
const RESIZED: u32 = WM_APP + 3;

#[implement(IMFMediaEngineNotify)]
struct Notify(isize);

impl IMFMediaEngineNotify_Impl for Notify_Impl {
    fn EventNotify(&self, event: u32, _: usize, _: u32) -> Result<()> {
        unsafe { PostMessageW(Some(HWND(self.0 as _)), EVENT, WPARAM(event as usize), LPARAM(0)) }
    }
}

fn say(text: String) {
    let mut out = std::io::stdout().lock();
    if writeln!(out, "{text}").and_then(|_| out.flush()).is_err() {
        std::process::exit(0); // dinleyen kalmadı
    }
}

/// `--oynat yol`
pub fn run(path: &str) -> Result<()> {
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        MFStartup(MF_VERSION, 0)?;
        let class = WNDCLASSW {
            lpfnWndProc: Some(on_message),
            hInstance: GetModuleHandleW(None)?.into(),
            lpszClassName: w!("AdaOynatici"),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        RegisterClassW(&class);
        let ex = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let window = CreateWindowExW(ex, class.lpszClassName, None, WS_POPUP, 0, 0, 1280, 720, None, None, Some(class.hInstance), None)?;

        let mut settings = None;
        MFCreateAttributes(&mut settings, 2)?;
        let settings = settings.ok_or(E_FAIL)?;
        let notify: IMFMediaEngineNotify = Notify(window.0 as isize).into();
        settings.SetUnknown(&MF_MEDIA_ENGINE_CALLBACK, &notify)?;
        settings.SetUINT64(&MF_MEDIA_ENGINE_PLAYBACK_HWND, window.0 as u64)?;
        let maker: IMFMediaEngineClassFactory = CoCreateInstance(&CLSID_MFMediaEngineClassFactory, None, CLSCTX_ALL)?;
        let engine = maker.CreateInstance(0, &settings)?;
        engine.SetAutoPlay(true)?;
        engine.SetSource(&BSTR::from(path))?;

        let handle = window.0 as isize;
        std::thread::spawn(move || {
            let send = |c: u8, v: f64| {
                let _ = PostMessageW(Some(HWND(handle as _)), COMMAND, WPARAM(c as usize), LPARAM(v.to_bits() as isize));
            };
            for line in std::io::stdin().lock().lines().map_while(std::result::Result::ok) {
                if let (Some(c), Some(v)) = (line.bytes().next(), line.get(2..).and_then(|v| v.parse().ok())) {
                    send(c, v);
                }
            }
            std::process::exit(0); // adalar kapandı
        });
        SetTimer(Some(window), 1, 200, None);

        let tell = || {
            let length = engine.GetDuration();
            let length = if length.is_finite() { length } else { 0.0 };
            say(format!("t {:.2} {:.2} {} {:.2}", engine.GetCurrentTime(), length, engine.IsPaused().as_bool() as u8, engine.GetVolume()));
        };
        let toggle = || {
            if engine.IsPaused().as_bool() || engine.IsEnded().as_bool() {
                let _ = engine.Play();
            } else {
                let _ = engine.Pause();
            }
        };
        let louder = |by: f64| {
            let _ = engine.SetVolume((engine.GetVolume() + by).clamp(0.0, 1.0));
        };
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let mut news = true;
            match msg.message {
                COMMAND => {
                    let v = f64::from_bits(msg.lParam.0 as u64);
                    match msg.wParam.0 as u8 {
                        b'd' => toggle(),
                        b's' => louder(v),
                        b'g' => {
                            let _ = engine.SetCurrentTime(v);
                        }
                        _ => {}
                    }
                }
                EVENT => match MF_MEDIA_ENGINE_EVENT(msg.wParam.0 as i32) {
                    MF_MEDIA_ENGINE_EVENT_LOADEDMETADATA => {
                        let (mut w, mut h) = (0, 0);
                        if engine.HasVideo().as_bool() {
                            let _ = engine.GetNativeVideoSize(Some(&mut w), Some(&mut h));
                        }
                        say(format!("h {} {w} {h}", window.0 as isize));
                    }
                    MF_MEDIA_ENGINE_EVENT_ERROR => say("x".into()),
                    MF_MEDIA_ENGINE_EVENT_PLAYING | MF_MEDIA_ENGINE_EVENT_PAUSE | MF_MEDIA_ENGINE_EVENT_ENDED | MF_MEDIA_ENGINE_EVENT_SEEKED => {}
                    _ => news = false,
                },
                RESIZED => {
                    // Yoksa görüntü ilk boyunda kalıp büyütülür, bulanık olur
                    let mut r = RECT::default();
                    let _ = GetClientRect(window, &mut r);
                    if let Ok(e) = engine.cast::<IMFMediaEngineEx>() {
                        let _ = e.UpdateVideoStream(None, Some(&r), None);
                    }
                    news = false;
                }
                WM_LBUTTONUP => toggle(),
                WM_MOUSEWHEEL => louder(((msg.wParam.0 >> 16) as i16).signum() as f64 * 0.05),
                WM_TIMER if msg.hwnd == window && msg.wParam.0 == 1 => news = !engine.IsPaused().as_bool(),
                _ => news = false,
            }
            if news {
                tell();
            }
            DispatchMessageW(&msg);
        }
        Ok(())
    }
}

unsafe extern "system" fn on_message(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize), // yazı odağı adalarda kalsın
        WM_SIZE => {
            let _ = PostMessageW(Some(h), RESIZED, WPARAM(0), LPARAM(0));
            LRESULT(0)
        }
        _ => DefWindowProcW(h, m, w, l),
    }
}
