//! Günlük kurlar: Merkez Bankası'nın herkese açık dosyası. Adaların internete çıktığı tek yer;
//! hiçbir bilgi gönderilmez, dosya günde birkaç kez okunur.
use crate::calc::{read_rates, Rates};
use crate::index::now;
use crate::shell::{read_setting, write_setting, SETTINGS};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Mutex;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Networking::WinHttp::*;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

#[derive(Clone, Default)]
pub struct Table {
    pub day: String,
    pub rates: Rates,
    read: u32,
}

static TABLE: Mutex<Option<Table>> = Mutex::new(None);
static BUSY: AtomicBool = AtomicBool::new(false);

pub fn table() -> Table {
    TABLE.lock().unwrap().get_or_insert_with(|| saved().unwrap_or_default()).clone()
}

fn saved() -> Option<Table> {
    let text = read_setting(SETTINGS, w!("Kurlar"))?;
    let mut lines = text.lines();
    let (read, day) = lines.next()?.split_once(' ')?;
    let rates = lines.filter_map(|l| l.split_once(' ')).filter_map(|(c, v)| Some((c.into(), v.parse().ok()?))).collect();
    Some(Table { day: day.into(), rates, read: read.parse().ok()? })
}

/// Eskidiyse arka planda yeniler; bitince `message` gelir.
pub fn refresh(target: HWND, message: u32) {
    if now().saturating_sub(table().read) < 3 * 3600 || BUSY.swap(true, Relaxed) {
        return;
    }
    let target = target.0 as isize;
    let _ = std::thread::Builder::new().stack_size(512 * 1024).spawn(move || {
        if let Some(xml) = download() {
            let rates = read_rates(&xml);
            if !rates.is_empty() {
                let day = xml.split("Tarih=\"").nth(1).and_then(|s| s.split('"').next()).unwrap_or("").to_string();
                let lines: Vec<String> = rates.iter().map(|(c, v)| format!("{c} {v}")).collect();
                write_setting(SETTINGS, w!("Kurlar"), &format!("{} {day}\n{}", now(), lines.join("\n")));
                *TABLE.lock().unwrap() = Some(Table { day, rates, read: now() });
            }
        }
        BUSY.store(false, Relaxed);
        unsafe {
            let _ = PostMessageW(Some(HWND(target as _)), message, WPARAM(0), LPARAM(0));
        }
    });
}

struct Net(*mut std::ffi::c_void);

impl Net {
    fn new(h: *mut std::ffi::c_void) -> Option<Net> {
        (!h.is_null()).then_some(Net(h))
    }
}

impl Drop for Net {
    fn drop(&mut self) {
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}

fn download() -> Option<String> {
    unsafe {
        let session = Net::new(WinHttpOpen(w!("Mozilla/5.0"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, None, None, 0))?;
        let _ = WinHttpSetTimeouts(session.0, 5000, 5000, 5000, 8000);
        let site = Net::new(WinHttpConnect(session.0, w!("www.tcmb.gov.tr"), 443, 0))?;
        let ask = Net::new(WinHttpOpenRequest(site.0, w!("GET"), w!("/kurlar/today.xml"), None, None, std::ptr::null(), WINHTTP_FLAG_SECURE))?;
        WinHttpSendRequest(ask.0, None, None, 0, 0, 0).ok()?;
        WinHttpReceiveResponse(ask.0, std::ptr::null_mut()).ok()?;
        let mut all = vec![];
        let mut part = [0u8; 8192];
        loop {
            let mut n = 0;
            WinHttpReadData(ask.0, part.as_mut_ptr() as _, part.len() as u32, &mut n).ok()?;
            if n == 0 || all.len() > 500_000 {
                break;
            }
            all.extend_from_slice(&part[..n as usize]);
        }
        Some(String::from_utf8_lossy(&all).into_owned())
    }
}
