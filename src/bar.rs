//! Windows'un görev çubuklarını (bütün ekranlarda) gizler, pencerelere bütün ekranı açar.
//! Kapanınca her şeyi eski haline döndürür.
use crate::shell::{self, Monitor};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Ana ekranınki ve varsa diğer ekranlarınki.
fn taskbars() -> Vec<HWND> {
    let mut all = vec![];
    for class in [w!("Shell_TrayWnd"), w!("Shell_SecondaryTrayWnd")] {
        let mut last = None;
        while let Ok(h) = unsafe { FindWindowExW(None, last, class, None) } {
            all.push(h);
            last = Some(h);
        }
    }
    all
}

/// Explorer'a haber verilmez (bayrak 0), yoksa alanı hemen eski haline çeviriyor.
/// Bu yüzden büyütülmüş pencereleri yeni alana biz uydururuz.
fn set_work_area(screen: &Monitor, mut area: RECT) {
    let old = screen.work;
    unsafe {
        let none = SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0);
        let _ = SystemParametersInfoW(SPI_SETWORKAREA, 0, Some(&mut area as *mut _ as _), none);
        for w in shell::app_windows() {
            let r = shell::window_rect(w.hwnd);
            let here = shell::monitor_of(w.hwnd) == screen.handle;
            if IsZoomed(w.hwnd).as_bool() && here && (r.bottom - old.bottom).abs() <= 16 {
                let height = r.bottom - r.top + area.bottom - old.bottom;
                let flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
                let _ = SetWindowPos(w.hwnd, None, r.left, r.top, r.right - r.left, height, flags);
            }
        }
    }
}

/// EarTrumpet konumunu okurken geçici alan ayır. Açık pencereleri yeniden boyutlandırma.
pub fn prepare_audio(screen: &Monitor, reserve: f32) {
    let mut area = screen.area;
    area.bottom -= ((reserve - 12.0) * screen.scale).ceil() as i32;
    unsafe {
        let _ = SystemParametersInfoW(SPI_SETWORKAREA, 0, Some(&mut area as *mut _ as _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
    }
}

/// Explorer çubukları ara sıra kendisi geri getirir; düzenli çağrılmalı.
/// Büyütülmüş uygulamalar için adanın tamamını ve üst boşluğu ayır.
pub fn keep_hidden(screens: &[Monitor], reserve: f32) {
    for h in taskbars() {
        unsafe {
            if IsWindowVisible(h).as_bool() {
                let _ = ShowWindow(h, SW_HIDE);
            }
        }
    }
    for s in screens {
        let mut target = s.area;
        target.bottom -= (reserve * s.scale).ceil() as i32;
        if s.work != target {
            set_work_area(s, target);
        }
    }
}

fn program_of(h: HWND) -> Option<String> {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    Some(shell::process_path(pid)?.rsplit('\\').next()?.to_lowercase())
}

/// Windows'un kendi Başlat'ı öne geldi mi? (Tuşu yakalayamadığımız durumlar.)
pub fn windows_start(front: HWND) -> bool {
    shell::class_of(front) == "Windows.UI.Core.CoreWindow"
        && program_of(front).as_deref() == Some("startmenuexperiencehost.exe")
}

/// Ağ listesi gibi alta yapışık Windows panellerini adaların üstüne kaldırır.
pub fn lift_flyout(front: HWND, screens: &[Monitor], reserve: f32) {
    if shell::class_of(front) != "Windows.UI.Core.CoreWindow"
        || program_of(front).as_deref() != Some("shellexperiencehost.exe")
    {
        return;
    }
    let here = shell::monitor_of(front);
    let Some(s) = screens.iter().find(|s| s.handle == here) else { return };
    let r = shell::window_rect(front);
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    let (bottom, right) = (s.area.bottom - (reserve * s.scale) as i32, s.area.right - (8.0 * s.scale) as i32);
    // Ekran boyu olanlara (İşlem Merkezi) dokunma
    if r.bottom > bottom && h < (s.area.bottom - s.area.top) * 3 / 4 {
        unsafe {
            let flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
            let _ = SetWindowPos(front, None, r.left.min(right - w), bottom - h, 0, 0, flags);
        }
    }
}

/// Windows çubuklarını ve çalışma alanlarını eski haline döndürür.
pub fn restore() {
    crate::toasts::veil_all(false);
    let screens = shell::monitors();
    for h in taskbars() {
        unsafe {
            let _ = ShowWindow(h, SW_SHOWNA);
        }
        let r = shell::window_rect(h);
        let here = shell::monitor_of(h);
        if let Some(s) = screens.iter().find(|s| s.handle == here) {
            if r.left == s.area.left && r.right == s.area.right && r.bottom == s.area.bottom {
                set_work_area(s, RECT { bottom: r.top, ..s.area });
            }
        }
    }
}

/// Adalar nasıl kapanırsa kapansın (çökme dahil) çubuğu geri getiren ikinci süreç.
/// `tries`: arka arkaya kaçıncı çökmeden sonra açıldık.
pub(crate) static GUARD: std::sync::OnceLock<std::process::Child> = std::sync::OnceLock::new();
pub fn start_guard(tries: u32) {
    if let Ok(exe) = std::env::current_exe() {
        if let Ok(child) = std::process::Command::new(exe).args(["--bekci", &std::process::id().to_string(), &tries.to_string()]).spawn(){
            let _ = GUARD.set(child);
        }
    }
}

/// Çubuğu geri getirir; adalar çöktüyse yeniden açar. Kullanıcı kapattıysa açmaz.
pub fn guard(pid: u32, tries: u32) {
    let begin = std::time::Instant::now();
    let mut code = 0;
    unsafe {
        if let Ok(p) = OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            WaitForSingleObject(p, INFINITE);
            let _ = GetExitCodeProcess(p, &mut code);
        }
    }
    restore();
    let tries = if begin.elapsed().as_secs() > 60 { 1 } else { tries + 1 };
    // 0xC... kodlar çökmedir. Açılır açılmaz üç kez çökerse ısrar etme.
    if (0xC000_0000..0xD000_0000).contains(&code) && tries <= 3 {
        if let Ok(exe) = std::env::current_exe() {
            std::thread::sleep(std::time::Duration::from_millis(600));
            let _ = std::process::Command::new(exe).args(["--yeniden", &tries.to_string()]).spawn();
        }
    }
}
