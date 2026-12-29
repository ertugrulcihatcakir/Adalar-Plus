//! Monitör girişi (DisplayPort / HDMI, DDC/CI ile) ve konsol modu.
use crate::{audio, shell};
use std::collections::HashMap;
use std::sync::Mutex;
use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone)]
pub struct Inputs {
    pub device: String,
    pub number: usize,
    pub all: Vec<u8>,
    pub current: Option<u8>,
}

/// Monitörlerin son okunan girişleri. Okuma yavaştır, hep arka planda yapılır.
pub static LIST: Mutex<Vec<Inputs>> = Mutex::new(Vec::new());
static WIRE: Mutex<Option<HashMap<String, Vec<u8>>>> = Mutex::new(None); // DDC hattı aynı anda tek komut kaldırır

pub fn name(input: u8, all: &[u8]) -> Option<&'static str> {
    Some(match input {
        0x0F if all.contains(&0x10) => "DisplayPort 1",
        0x0F => "DisplayPort",
        0x10 => "DisplayPort 2",
        0x11 if all.contains(&0x12) => "HDMI 1",
        0x11 => "HDMI",
        0x12 => "HDMI 2",
        _ => return None,
    })
}

fn with_monitor<T>(device: &str, action: impl FnOnce(HANDLE) -> T) -> Option<T> {
    let screen = shell::monitors().into_iter().find(|m| m.device == device)?;
    let mut physical = [PHYSICAL_MONITOR::default()];
    unsafe {
        GetPhysicalMonitorsFromHMONITOR(screen.handle, &mut physical).ok()?;
        let result = action(physical[0].hPhysicalMonitor);
        let _ = DestroyPhysicalMonitors(&physical);
        Some(result)
    }
}

fn capabilities(h: HANDLE) -> Option<Vec<u8>> {
    unsafe {
        let mut length = 0;
        if GetCapabilitiesStringLength(h, &mut length) == 0 {
            return None;
        }
        let mut text = vec![0u8; length as usize];
        if CapabilitiesRequestAndCapabilitiesReply(h, &mut text) == 0 {
            return None;
        }
        Some(parse(&String::from_utf8_lossy(&text)))
    }
}

/// "... 52 60(0F 11 12) 62 ..." içinden 60 kodunun değerleri.
fn parse(text: &str) -> Vec<u8> {
    let found = text.match_indices("60(").find(|(i, _)| {
        text[..*i].chars().last().is_none_or(|c| !c.is_ascii_alphanumeric())
    });
    let Some((at, _)) = found else { return vec![] };
    let list = text[at + 3..].split(')').next().unwrap_or("");
    list.split_whitespace().filter_map(|v| u8::from_str_radix(v, 16).ok()).collect()
}

/// Bitince `notify` penceresine `message` gönderir.
pub fn refresh(notify: HWND, message: u32) {
    let target = notify.0 as isize;
    let _ = std::thread::Builder::new().stack_size(256 * 1024).spawn(move || {
        let mut wire = WIRE.lock().unwrap();
        let cache = wire.get_or_insert_default();
        let mut result = vec![];
        for (i, screen) in shell::monitors().iter().enumerate() {
            let read = with_monitor(&screen.device, |h| {
                let all = match cache.get(&screen.device) {
                    Some(all) => all.clone(),
                    None => {
                        let all = capabilities(h)?;
                        cache.insert(screen.device.clone(), all.clone());
                        all
                    }
                };
                let (mut now, mut max) = (0, 0);
                let ok = unsafe { GetVCPFeatureAndVCPFeatureReply(h, 0x60, None, &mut now, Some(&mut max)) } != 0;
                Some((all, ok.then_some(now as u8)))
            });
            if let Some(Some((all, current))) = read {
                if all.iter().filter(|i| name(**i, &all).is_some()).count() > 1 {
                    result.push(Inputs { device: screen.device.clone(), number: i + 1, all, current });
                }
            }
        }
        *LIST.lock().unwrap() = result;
        unsafe {
            let _ = PostMessageW(Some(HWND(target as _)), message, WPARAM(0), LPARAM(0));
        }
    });
}

fn set(device: &str, input: u8) -> bool {
    let _wire = WIRE.lock().unwrap();
    with_monitor(device, |h| unsafe { SetVCPFeature(h, 0x60, input as u32) } != 0).unwrap_or(false)
}

/// Arka planda değiştirir; sonuç `message` ile (wparam 1: oldu) gelir.
pub fn switch(device: String, input: u8, notify: HWND, message: u32) {
    let target = notify.0 as isize;
    std::thread::spawn(move || {
        let ok = set(&device, input);
        unsafe {
            let _ = PostMessageW(Some(HWND(target as _)), message, WPARAM(ok as usize), LPARAM(0));
        }
    });
}

struct Saved {
    window: HWND,
    placement: WINDOWPLACEMENT,
    rect: RECT,
    maximized: bool,
    moved: bool,
}

/// 1. ekranı konsola verir: HDMI'ya geçer, oradaki pencereleri diğer ekrana taşır.
/// Kapanınca giriş, pencereler ve ses eski haline döner.
#[derive(Default)]
pub struct Console {
    pub active: bool,
    pub device: String,
    hdmi: u8,
    back: u8,
    waiting: bool,
    saved: Vec<Saved>,
    stuck: Vec<HWND>,
    audio: Option<String>,
}

impl Console {
    pub fn candidate() -> Option<Inputs> {
        let list = LIST.lock().unwrap();
        let fits = |m: &&Inputs| {
            m.all.iter().any(|i| (0x0F..=0x10).contains(i)) && m.all.iter().any(|i| (0x11..=0x12).contains(i))
        };
        list.iter().find(fits).cloned()
    }

    pub fn enable(&mut self, notify: HWND, message: u32) {
        let Some(m) = Self::candidate().filter(|_| !self.active && !self.waiting) else { return };
        let display = |i: &u8| (0x0F..=0x10).contains(i);
        self.hdmi = if m.all.contains(&0x11) { 0x11 } else { 0x12 };
        self.back = m.current.filter(display).or_else(|| m.all.iter().copied().find(display)).unwrap_or(0x0F);
        self.device = m.device.clone();
        self.waiting = true;
        switch(m.device, self.hdmi, notify, message);
    }

    /// Monitör HDMI'ya geçti mi haberi geldi.
    pub fn answered(&mut self, ok: bool) {
        self.waiting = false;
        if !ok {
            return;
        }
        self.saved.clear();
        self.stuck.clear();
        for w in shell::app_windows() {
            if shell::device_of(w.hwnd) != self.device {
                continue;
            }
            let mut placement = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
            unsafe {
                let _ = GetWindowPlacement(w.hwnd, &mut placement);
                let maximized = IsZoomed(w.hwnd).as_bool();
                let rect = shell::window_rect(w.hwnd);
                self.saved.push(Saved { window: w.hwnd, placement, rect, maximized, moved: false });
            }
        }
        self.audio = audio::default_id();
        if let Some(id) = audio::console_output() {
            audio::set_default(&id);
        }
        self.active = true;
        self.move_away();
    }

    /// Konsol ekranında açılan pencereleri de diğer ekrana alır; düzenli çağrılır.
    pub fn move_away(&mut self) {
        if !self.active {
            return;
        }
        let screens = shell::monitors();
        let Some(target) = screens.iter().find(|m| m.device != self.device) else { return };
        for w in shell::app_windows() {
            let minimized = unsafe { IsIconic(w.hwnd).as_bool() };
            if minimized || self.stuck.contains(&w.hwnd) || shell::device_of(w.hwnd) != self.device {
                continue;
            }
            shell::to_screen(w.hwnd, target);
            if shell::device_of(w.hwnd) == self.device {
                self.stuck.push(w.hwnd); // yönetici penceresi olabilir; her turda yeniden deneme
            } else if let Some(s) = self.saved.iter_mut().find(|s| s.window == w.hwnd) {
                s.moved = true;
            }
        }
    }

    /// `input`: dönülecek giriş (None: açmadan önceki). `wait`: program kapanıyor, komutun bitmesini bekle.
    pub fn disable(&mut self, input: Option<u8>, wait: bool, notify: HWND, message: u32) {
        if !self.active {
            return;
        }
        self.active = false;
        let input = input.unwrap_or(self.back);
        if wait {
            set(&self.device, input);
        } else {
            switch(self.device.clone(), input, notify, message);
        }
        for s in self.saved.drain(..).filter(|s| s.moved) {
            unsafe {
                let gone = !IsWindow(Some(s.window)).as_bool() || IsHungAppWindow(s.window).as_bool();
                if !gone {
                    restore(s);
                }
            }
        }
        if let Some(id) = self.audio.take().filter(|id| audio::default_id().as_ref() != Some(id)) {
            audio::set_default(&id);
        }
    }

    pub fn owns(&self, device: &str, input: u8) -> bool {
        self.active && self.device == device && input != self.hdmi
    }
}

unsafe fn restore(s: Saved) {
    let mut p = s.placement;
    if IsIconic(s.window).as_bool() {
        // Simge durumunda kalsın, açılınca eski yerine gelsin.
        p.showCmd = SW_SHOWMINNOACTIVE.0 as u32;
        let _ = SetWindowPlacement(s.window, &p);
        return;
    }
    if IsZoomed(s.window).as_bool() {
        let _ = ShowWindow(s.window, SW_RESTORE);
    }
    if s.maximized {
        p.showCmd = SW_SHOWNORMAL.0 as u32;
        let _ = SetWindowPlacement(s.window, &p);
        let _ = ShowWindow(s.window, SW_MAXIMIZE);
        return;
    }
    let r = s.rect;
    for _ in 0..2 {
        let flags = SWP_NOZORDER | SWP_NOACTIVATE;
        let _ = SetWindowPos(s.window, None, r.left, r.top, r.right - r.left, r.bottom - r.top, flags);
    }
}


#[cfg(test)]
mod tests {
    #[test]
    fn inputs_from_capabilities() {
        let text = "(prot(monitor)vcp(02 04 52 60(0F 11 12) 62 AC))";
        assert_eq!(super::parse(text), [0x0F, 0x11, 0x12]);
        assert!(super::parse("vcp(02 A60(01) 62)").is_empty());
    }
}
