//! Pano geçmişi: son kopyalanan yazılar. Yalnız bellekte durur, diske yazılmaz; adalar kapanınca silinir.
//! Şifre yöneticilerinin "geçmişe alma" diye işaretledikleri hiç okunmaz.
use crate::shell;
use std::sync::Mutex;
use std::time::Duration;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::Win32::UI::WindowsAndMessaging::*;

static HISTORY: Mutex<Vec<String>> = Mutex::new(Vec::new());
const KEEP: usize = 40;
const LONGEST: usize = 100_000; // harf
const TEXT: u32 = 13; // CF_UNICODETEXT
const SECRET: [&str; 3] = ["pass", "bitwarden", "dashlane"]; // "pass": 1password, keepass, lastpass, nordpass…

/// Panoyu açar, iş bitince kapatır. Başka program tutuyorsa birkaç kez dener.
fn with<T>(owner: Option<HWND>, work: impl FnOnce() -> Option<T>) -> Option<T> {
    for _ in 0..8 {
        if unsafe { OpenClipboard(owner) }.is_ok() {
            let result = work();
            unsafe {
                let _ = CloseClipboard();
            }
            return result;
        }
        std::thread::sleep(Duration::from_millis(12));
    }
    None
}

fn text() -> Option<String> {
    unsafe {
        let h = HGLOBAL(GetClipboardData(TEXT).ok()?.0);
        let (p, size) = (GlobalLock(h) as *const u16, GlobalSize(h) / 2);
        if p.is_null() {
            return None;
        }
        let all = std::slice::from_raw_parts(p, size);
        let end = all.iter().position(|c| *c == 0).unwrap_or(size);
        let text = (end <= LONGEST).then(|| String::from_utf16_lossy(&all[..end]));
        let _ = GlobalUnlock(h);
        text
    }
}

/// Şu an panodaki yazı.
pub fn current() -> Option<String> {
    with(None, text)
}

/// `owner`: bizim penceremiz; sahipsiz panoya yazılamıyor.
pub fn copy(owner: HWND, s: &str) {
    let wide: Vec<u16> = s.encode_utf16().chain([0]).collect();
    with(Some(owner), || unsafe {
        EmptyClipboard().ok()?;
        let h = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2).ok()?;
        std::ptr::copy_nonoverlapping(wide.as_ptr(), GlobalLock(h) as *mut u16, wide.len());
        let _ = GlobalUnlock(h);
        SetClipboardData(TEXT, Some(HANDLE(h.0))).ok()
    });
    remember(s.to_string());
}

fn remember(s: String) {
    if s.trim().is_empty() {
        return;
    }
    let mut all = HISTORY.lock().unwrap();
    all.retain(|o| *o != s);
    all.insert(0, s);
    all.truncate(KEEP);
}

pub fn history() -> Vec<String> {
    HISTORY.lock().unwrap().clone()
}

pub fn forget(s: &str) {
    HISTORY.lock().unwrap().retain(|o| o != s);
}

pub fn clear() {
    HISTORY.lock().unwrap().clear();
}

fn secret() -> bool {
    unsafe {
        let has = |name: PCWSTR| IsClipboardFormatAvailable(RegisterClipboardFormatW(name)).is_ok();
        if has(w!("ExcludeClipboardContentFromMonitorProcessing")) || has(w!("Clipboard Viewer Ignore")) {
            return true;
        }
        let allowed = RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory"));
        if IsClipboardFormatAvailable(allowed).is_ok() {
            let denied = with(None, || {
                let h = HGLOBAL(GetClipboardData(allowed).ok()?.0);
                let p = GlobalLock(h) as *const u32;
                let v = (!p.is_null() && GlobalSize(h) >= 4).then(|| *p);
                let _ = GlobalUnlock(h);
                Some(v == Some(0))
            });
            if denied != Some(false) {
                return true;
            }
        }
        let mut pid = 0;
        if let Ok(owner) = GetClipboardOwner() {
            GetWindowThreadProcessId(owner, Some(&mut pid));
        }
        let path = shell::process_path(pid).unwrap_or_default().to_lowercase();
        SECRET.iter().any(|s| path.contains(s))
    }
}

/// Kendi iş parçacığında dinler: ağır bir programın panosu adaları dondurmasın.
pub fn listen() {
    let _ = std::thread::Builder::new().stack_size(256 * 1024).spawn(|| unsafe {
        let window = CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), None, WINDOW_STYLE(0), 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None);
        let Ok(window) = window else { return };
        if AddClipboardFormatListener(window).is_err() {
            return;
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.message == WM_CLIPBOARDUPDATE {
                std::thread::sleep(Duration::from_millis(40)); // kopyalayan işini bitirsin
                if !secret() && IsClipboardFormatAvailable(TEXT).is_ok() {
                    current().into_iter().for_each(remember);
                }
            }
            DispatchMessageW(&msg);
        }
    });
}
