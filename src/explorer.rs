//! Gezgin'de (ya da masaüstünde) seçili olan dosyayı sorar.
use std::sync::mpsc::{channel, Sender};
use std::sync::Mutex;
use windows::core::Interface;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Ole::IOleWindow;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::{GetAncestor, GetClassNameW, PostMessageW, GA_ROOT};

const MOST: u32 = 3000;

/// Seçili dosyanın yolu, klasördekiler (görünen sırayla) ve sorulan pencere.
pub static FOUND: Mutex<Option<(String, Vec<String>, isize)>> = Mutex::new(None);

pub fn start(target: HWND, message: u32) -> Sender<isize> {
    let (ask, inbox) = channel::<isize>();
    let target = target.0 as isize;
    // Gezgin takılırsa adalar beklemesin diye ayrı iş parçacığı
    let _ = std::thread::Builder::new().stack_size(256 * 1024).spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        while let Ok(front) = inbox.recv() {
            if let Some((path, all)) = selected(HWND(front as _)) {
                *FOUND.lock().unwrap() = Some((path, all, front));
                unsafe {
                    let _ = PostMessageW(Some(HWND(target as _)), message, WPARAM(0), LPARAM(0));
                }
            }
        }
    });
    ask
}

fn selected(front: HWND) -> Option<(String, Vec<String>)> {
    unsafe {
        let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL).ok()?;
        let mut name = [0u16; 32];
        let n = GetClassNameW(front, &mut name) as usize;
        if matches!(String::from_utf16_lossy(&name[..n]).as_str(), "Progman" | "WorkerW") {
            let mut h = 0i32;
            let desktop = windows.FindWindowSW(&VARIANT::from(0), &VARIANT::default(), SWC_DESKTOP, &mut h, SWFO_NEEDDISPATCH).ok()?;
            return of(&browser(&desktop)?);
        }
        for i in 0..windows.Count().ok()? {
            let Ok(window) = windows.Item(&VARIANT::from(i)) else { continue };
            let Some(b) = browser(&window) else { continue };
            // Verdiği pencere içteki sekme penceresi; en dıştakine bakılır
            if b.cast::<IOleWindow>().ok().and_then(|w| w.GetWindow().ok()).is_some_and(|h| GetAncestor(h, GA_ROOT) == front) {
                return of(&b);
            }
        }
        None
    }
}

unsafe fn browser(window: &IDispatch) -> Option<IShellBrowser> {
    window.cast::<IServiceProvider>().ok()?.QueryService(&SID_STopLevelBrowser).ok()
}

unsafe fn of(b: &IShellBrowser) -> Option<(String, Vec<String>)> {
    let view: IFolderView2 = b.QueryActiveShellView().ok()?.cast().ok()?;
    let item = view.GetSelection(false).ok()?.GetItemAt(0).ok()?;
    let chosen = path_of(&item)?;
    let mut all = vec![];
    // 3D'nin kendi penceresi yalnız seçileni gösterir; gerisi için komşular da lazım
    if !crate::model::is_model(&chosen) {
        let order = _SVGIO(SVGIO_ALLVIEW.0 | SVGIO_FLAG_VIEWORDER.0);
        if let Ok(items) = view.Items::<IShellItemArray>(order) {
            let count = items.GetCount().unwrap_or(0).min(MOST);
            all = (0..count).filter_map(|i| path_of(&items.GetItemAt(i).ok()?)).collect();
        }
    }
    if !all.contains(&chosen) {
        all = vec![chosen.clone()];
    }
    Some((chosen, all))
}

unsafe fn path_of(item: &IShellItem) -> Option<String> {
    let p = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
    let path = p.to_string().ok();
    CoTaskMemFree(Some(p.0 as _));
    path
}
