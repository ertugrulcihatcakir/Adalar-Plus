use crate::{gfx::Gfx, image, shell, toasts};
use std::sync::mpsc::{self, Receiver};
use windows::core::*;
use windows::Win32::{Graphics::Direct2D::ID2D1Bitmap, System::{Com::*, Registry::*}, UI::{Accessibility::*,WindowsAndMessaging::*}};

pub const CELL: f32 = 28.0;
pub const EAR: &str = "EarTrumpet";
pub struct Strip {
    pub items: Vec<(String, Option<ID2D1Bitmap>)>,
    updates: Receiver<Vec<String>>,
}

fn buttons() -> Result<Vec<(String,IUIAutomationElement)>> {
    unsafe {
        let bar = FindWindowW(w!("Shell_TrayWnd"),None)?;
        let root = FindWindowExW(Some(bar),None,w!("Windows.UI.Composition.DesktopWindowContentBridge"),None).unwrap_or(bar);
        let mut out = Vec::new();
        for e in toasts::elements(root)? {
            if e.CurrentAutomationId().unwrap_or_default().to_string() != "NotifyItemIcon" { continue }
            let label = e.CurrentName().unwrap_or_default().to_string();
            let label = label.trim();
            if !label.is_empty() { out.push((label.to_owned(),e)); }
        }
        Ok(out)
    }
}

fn names() -> Result<Vec<String>> {
    Ok(buttons()?.into_iter().map(|(s,_)|s).filter(|s| !s.starts_with(EAR)).collect())
}

fn score(name: &str, path: &str, tip: &str) -> u8 {
    let file = path.rsplit('\\').next().unwrap_or("").to_lowercase();
    let stem = file.trim_end_matches(".exe");
    if name.eq_ignore_ascii_case(tip) { return 5 }
    if name.starts_with("Sunbird") { return if tip.starts_with("Sunbird") {5} else {0} }
    if tip.starts_with("Sunbird") { return 0 }
    if (name == "EA app" && stem == "eadesktop")
        || (name.starts_with("TeamSpeak 3 Client") && matches!(stem,"ts3client_win64"|"ts3client_win32"))
        || (name.starts_with("NVIDIA") && matches!(stem,"nvcontainer"|"nvdisplay.container"))
        || (name.starts_with("Windows Güvenliği") && stem=="securityhealthsystray") {return 4}
    let name = name.to_lowercase();
    let tip = tip.to_lowercase();
    if name == stem {return 4}
    if tip.len() >= 3 && (name.starts_with(&tip) || tip.starts_with(&name)) {return 3}
    if stem.len() >= 3 && (name.starts_with(stem) || stem.starts_with(&name)) {return 2}
    0
}

fn images(g: &Gfx, labels: &[String]) -> Vec<Option<ID2D1Bitmap>> {
    let mut icons = vec![None; labels.len()];
    let mut scores = vec![0; labels.len()];
    unsafe {
        let mut root = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, w!("Control Panel\\NotifyIconSettings"), None, KEY_READ, &mut root).is_err() { return icons; }
        for i in 0..4096 {
            let mut name = [0u16; 256];
            let mut len = name.len() as u32;
            if RegEnumKeyExW(root,i,Some(PWSTR(name.as_mut_ptr())),&mut len,None,None,None,None).is_err() { break; }
            let key = HSTRING::from(format!("Control Panel\\NotifyIconSettings\\{}",String::from_utf16_lossy(&name[..len as usize])));
            let k = PCWSTR(key.as_ptr());
            let Some(path) = shell::read_setting(k,w!("ExecutablePath")) else { continue };
            let tip = shell::read_setting(k,w!("InitialTooltip")).unwrap_or_default();
            for (n,label) in labels.iter().enumerate() {
                let weight = score(label,&path,&tip);
                if weight <= scores[n] {continue}
                let mut bytes = vec![0u8;65536];
                let mut size = bytes.len() as u32;
                if RegGetValueW(HKEY_CURRENT_USER,k,w!("IconSnapshot"),RRF_RT_REG_BINARY,None,Some(bytes.as_mut_ptr() as _),Some(&mut size)).is_ok() {
                    if let Some((p,w,h)) = image::fit_bytes(&bytes[..size as usize],(32,32)) {
                        if let Some(b) = g.bitmap(&p,w,h) { icons[n]=Some(b); scores[n]=weight; }
                    }
                }
            }
        }
        let _ = RegCloseKey(root);
    }
    icons
}

impl Strip {
    pub fn new() -> Self {
        let (tx,updates) = mpsc::channel();
        std::thread::spawn(move || unsafe {
            if CoInitializeEx(None,COINIT_MULTITHREADED).is_err() {return}
            let mut last = Vec::new();
            loop {
                if let Ok(labels) = names() {
                    if labels != last {
                        if tx.send(labels.clone()).is_err() {break}
                        last = labels;
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(1500));
            }
            CoUninitialize();
        });
        Self { items: Vec::new(), updates }
    }
    pub fn refresh(&mut self, g: &Gfx) -> bool {
        let Some(labels) = self.updates.try_iter().last() else {return false};
        let icons = images(g,&labels);
        self.items = labels.into_iter().zip(icons).collect();
        true
    }
    pub fn width(&self) -> f32 { self.items.len() as f32 * CELL + 12.0 }
    pub fn at(&self,x:f32) -> Option<&str> {
        if x < 8.0 {return None}
        self.items.get(((x-8.0)/CELL) as usize).map(|(s,_)|s.as_str())
    }
}

pub fn double(label:&str) -> bool {
    match label {
        "EA app" => shell::launch(r"shell:AppsFolder\ElectronicArts.EADesktop"),
        "Steam" => shell::launch("steam://open/main"),
        _ => return false,
    }
    true
}

pub fn invoke(label: String, target: isize, screen: usize) {
    dispatch(label,target,screen,false);
}

pub fn context(label: String, target: isize, screen: usize) {
    dispatch(label,target,screen,true);
}

fn dispatch(label: String, target: isize, screen: usize, context: bool) {
    std::thread::spawn(move || unsafe {
        let mut opened = false;
        if CoInitializeEx(None,COINIT_MULTITHREADED).is_ok() {
            if let Some((_,e)) = buttons().unwrap_or_default().into_iter().find(|(s,_)| if label==EAR {s.starts_with(EAR)} else {*s==label}) {
                opened = if context {
                    e.cast::<IUIAutomationElement3>().and_then(|icon| icon.ShowContextMenu()).is_ok()
                } else {
                    e.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
                        .and_then(|pattern| pattern.Invoke()).is_ok()
                };
            }
            CoUninitialize();
        }
        if !opened && (context || label == EAR) {
            use windows::Win32::Foundation::{HWND,WPARAM,LPARAM};
            let message = if context { crate::MENU_FAILED } else { crate::AUDIO_FALLBACK };
            let _ = PostMessageW(Some(HWND(target as _)), message, WPARAM(screen), LPARAM(0));
        }
    });
}

#[test]
#[ignore = "Yerel Windows bildirim alanı"]
fn local_icons() {
    unsafe { CoInitializeEx(None,COINIT_MULTITHREADED).ok().unwrap(); }
    let g = Gfx::new(1.0).unwrap();
    let labels = names().unwrap();
    let icons = images(&g,&labels);
    println!("Simgeler {:?}",labels.iter().zip(icons.iter().map(Option::is_some)).collect::<Vec<_>>());
    assert!(!labels.is_empty() && icons.iter().all(Option::is_some));
}

#[test]
fn tray_order() {
    let mut strip = Strip {items:vec![("EA app".into(),None),("Steam".into(),None)],updates:mpsc::channel().1};
    assert_eq!(strip.at(50.0),Some("Steam"));
    strip.items.remove(0);
    assert_eq!(strip.at(22.0),Some("Steam"));
    assert_eq!(strip.at(50.0),None);
    assert!(score("TeamSpeak 3 Client\nConnected",r"C:\Apps\ts3client_win64.exe","")>0);
    assert!(score("Steam","steam.exe","Steam - eşitleme")>0);
}
