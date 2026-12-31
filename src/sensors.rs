//! Kulaklık ve klavye pili (USB alıcısına sorarak) ile ekran kartı sıcaklığı.
//! Pil protokolleri: github.com/Sapd/HeadsetControl, github.com/sherrys8/AulaBattery
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Wdk::Graphics::Direct3D::*;
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Devices::HumanInterfaceDevice::HidD_GetHidGuid;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Threading::*;
use windows::Win32::System::IO::*;
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

/// Bilinmiyorsa -1. Pillerde alt 8 bit yüzde, `CHARGING` biti şarj.
pub static HEADSET: AtomicI32 = AtomicI32::new(-1);
pub static KEYBOARD: AtomicI32 = AtomicI32::new(-1);
pub static GPU: AtomicI32 = AtomicI32::new(-1);
/// Adalar gizliyken sıcaklık okunmaz.
pub static VISIBLE: AtomicBool = AtomicBool::new(true);
pub const CHARGING: i32 = 0x100;
pub const ASLEEP: i32 = -2;
pub const OFFLINE: i32 = -3;
pub const LOW_FLAG: i32 = 0x200;
pub static HUB: AtomicBool = AtomicBool::new(false);

fn snapshot(bytes: &[u8]) -> Option<[i32; 2]> {
    let data: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    let devices = data["devices"].as_array()?;
    Some(["mouse", "keyboard"].map(|kind| {
        let Some(d) = devices.iter().find(|d| d["kind"] == kind) else { return OFFLINE };
        if d["asleep"] == true { return ASLEEP }
        if d["connected"] == false { return OFFLINE }
        if d["live"] != true { return -1 }
        let Some(n) = d["percent"].as_u64().filter(|n| *n <= 100) else { return -1 };
        n as i32 | if d["charging"] == true { CHARGING } else { 0 }
            | if d["low"] == true { LOW_FLAG } else { 0 }
    }))
}

fn hub_path() -> Option<std::path::PathBuf> {
    Some(std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("WirelessBattery/status.json"))
}

fn start_hub(path: Option<&std::path::Path>) -> bool {
    let Some(dir) = path.and_then(|p| p.parent()).and_then(|p| p.parent()) else { return false };
    let Ok(config) = std::fs::read_to_string(dir.join("Adalar/BatteryHub.txt")) else { return false };
    let exe = std::path::Path::new(config.trim());
    if !exe.is_absolute() || !exe.ends_with("BatteryHub.exe") || !exe.is_file() { return false }
    if path.and_then(hub_read).is_none() {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new(exe).current_dir(exe.parent().unwrap())
            .creation_flags(0x08000000).spawn();
    }
    true
}

fn hub_read(path: &std::path::Path) -> Option<[i32; 2]> {
    let meta = path.metadata().ok()?;
    if meta.len() > 1048576 || meta.modified().ok()?.elapsed().ok()? > Duration::from_secs(180) {
        return None;
    }
    snapshot(&std::fs::read(path).ok()?)
}

#[cfg(test)]
mod hub_tests {
    use super::*;
    #[test]
    fn levels() {
        assert_eq!(snapshot(br#"{"devices":[{"kind":"keyboard","live":true,"charging":true,"percent":100},{"kind":"mouse","live":true,"percent":9,"low":true}]}"#), Some([9|LOW_FLAG,100|CHARGING]));
    }
    #[test]
    fn unavailable() {
        assert_eq!(snapshot(br#"{"devices":[{"kind":"mouse","asleep":true},{"kind":"keyboard","connected":false}]}"#), Some([ASLEEP,OFFLINE]));
        assert_eq!(snapshot(br#"{"devices":[{"kind":"mouse","live":true,"percent":101}]}"#),Some([-1,OFFLINE]));
        assert_eq!(snapshot(b"{"),None);
    }
    #[test]
    #[ignore = "Yerel BatteryHub gerektirir"]
    fn local_snapshot() {
        let values = hub_read(&hub_path().unwrap()).unwrap();
        println!("BatteryHub: {values:?}");
    }
}

pub fn start(notify: HWND) {
    let target = notify.0 as isize;
    let _ = std::thread::Builder::new().stack_size(1024 * 1024).spawn(move || {
        let gpu = Gpu::open();
        let mut sampler=crate::hardware::Sampler::new();
        let mut traffic=crate::extras::Traffic::default();
        let mut skipped=0;
        let path = hub_path();
        let configured = start_hub(path.as_deref());
        let mut headset_asked: Option<Instant> = None;
        let mut keyboard_asked: Option<Instant> = None;
        let mut keyboard_at: Option<Instant> = None;
        loop {
            if crate::hardware::PLAYING.load(Relaxed) && skipped<4 {
                skipped+=1;
                std::thread::sleep(Duration::from_secs(3));
                continue;
            }
            skipped=0;
            let mut changed = false;
            let mut set = |slot: &AtomicI32, v: i32| changed |= slot.swap(v, Relaxed) != v;
            let sampling=VISIBLE.load(Relaxed);
            traffic.update(sampling);
            if sampling {
                let (heat,fan)=gpu.as_ref().and_then(|g|g.stats()).unwrap_or((-1,-1));
                set(&GPU,heat);
                sampler.read(heat,fan);
            }
            // Sık sormak klavyeyi uyanık tutar; pil zaten yavaş değişir. Bilinmiyorsa daha sık dene.
            let due = |at: Option<Instant>, slot: &AtomicI32| {
                let wait = if slot.load(Relaxed) < 0 { 8 } else { 45 };
                at.is_none_or(|t| t.elapsed() > Duration::from_secs(wait))
            };
            let hub = configured || path.as_ref().is_some_and(|p| p.is_file()) || HUB.load(Relaxed);
            if hub {
                let [mouse, keys] = path.as_deref().and_then(hub_read).unwrap_or([-1; 2]);
                set(&HEADSET, mouse);
                set(&KEYBOARD, keys);
            } else if due(headset_asked, &HEADSET) {
                headset_asked = Some(Instant::now());
                set(&HEADSET, headset().unwrap_or(-1));
            }
            if !hub && due(keyboard_asked, &KEYBOARD) {
                keyboard_asked = Some(Instant::now());
                match keyboard() {
                    Some(v) => {
                        keyboard_at = Some(Instant::now());
                        set(&KEYBOARD, v);
                    }
                    // Uyuyan klavye cevap vermez: son değer 10 dakika geçerli.
                    None if keyboard_at.is_none_or(|t| t.elapsed() > Duration::from_secs(600)) => set(&KEYBOARD, -1),
                    None => {}
                }
            }
            if hub && !HUB.swap(true, Relaxed) { changed = true; }
            if changed || sampling {
                unsafe {
                    let _ = PostMessageW(Some(HWND(target as _)), WM_APP, WPARAM(0), LPARAM(0));
                }
            }
            let slow=crate::extras::enabled(crate::extras::ECO) && !crate::hardware::PLAYING.load(Relaxed);
            std::thread::sleep(Duration::from_secs(if slow {6}else{3}));
        }
    });
}

fn headset() -> Option<i32> {
    let mut ask = [0u8; 65];
    ask[1] = 0xB0;
    // [2]: 2 = kapalı, [4]: yüzde, [5]: 1 = şarjda
    let r = query("vid_1038&pid_226d&mi_03", &ask, |r| r[1] == 0xB0, 300)?;
    (r[2] != 2 && r[4] <= 100).then(|| r[4] as i32 | if r[5] == 1 { CHARGING } else { 0 })
}

fn keyboard() -> Option<i32> {
    let mut ask = [0u8; 20];
    (ask[0], ask[1], ask[19]) = (0x13, 0x4A, 0x5D); // son byte: öncekilerin toplamı
    // [5]: yüzde, [6]: 0x10 biti = kablo takılı
    let r = query("vid_3554&pid_fa09&mi_01&col01", &ask, |r| r[0] == 0x13 && r[1] == 0x4A && r[5] <= 100, 1500)?;
    Some(r[5] as i32 | if r[6] & 0x10 != 0 { CHARGING } else { 0 })
}

fn query(device: &str, ask: &[u8], answer: impl Fn(&[u8]) -> bool, timeout: u64) -> Option<Vec<u8>> {
    let path = find(device)?;
    unsafe {
        let file = Owned::new(
            CreateFileW(
                PCWSTR(path.as_ptr()),
                GENERIC_READ.0 | GENERIC_WRITE.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_FLAG_OVERLAPPED,
                None,
            )
            .ok()?,
        );
        let event = Owned::new(CreateEventW(None, true, false, None).ok()?);
        let end = Instant::now() + Duration::from_millis(timeout);
        transfer(*file, *event, end, |o| WriteFile(*file, Some(ask), None, Some(o)))?;
        // Alıcı araya başka paketler de gönderebilir; beklenen cevaba kadar oku.
        loop {
            let mut buffer = vec![0u8; ask.len()];
            transfer(*file, *event, end, |o| ReadFile(*file, Some(&mut buffer), None, Some(o)))?;
            if answer(&buffer) {
                return Some(buffer);
            }
        }
    }
}

/// Süre dolarsa işlemi iptal eder ve bitmesini bekler; tampon ancak ondan sonra bırakılabilir.
unsafe fn transfer(
    file: HANDLE,
    event: HANDLE,
    end: Instant,
    begin: impl FnOnce(*mut OVERLAPPED) -> Result<()>,
) -> Option<()> {
    let mut o = OVERLAPPED { hEvent: event, ..Default::default() };
    if let Err(e) = begin(&mut o) {
        if e.code() != ERROR_IO_PENDING.to_hresult() {
            return None;
        }
    }
    let left = end.saturating_duration_since(Instant::now()).as_millis() as u32;
    let mut done = 0;
    if WaitForSingleObject(event, left) != WAIT_OBJECT_0 {
        let _ = CancelIoEx(file, Some(&o));
        let _ = GetOverlappedResult(file, &o, &mut done, true);
        return None;
    }
    GetOverlappedResult(file, &o, &mut done, false).ok()
}

/// Adında `device` geçen HID arayüzünün yolu (sonu sıfırlı).
fn find(device: &str) -> Option<Vec<u16>> {
    unsafe {
        let hid = HidD_GetHidGuid();
        let set = SetupDiGetClassDevsW(Some(&hid), None, None, DIGCF_PRESENT | DIGCF_DEVICEINTERFACE).ok()?;
        let mut found = None;
        let mut data =
            SP_DEVICE_INTERFACE_DATA { cbSize: size_of::<SP_DEVICE_INTERFACE_DATA>() as u32, ..Default::default() };
        let mut i = 0;
        while found.is_none() && SetupDiEnumDeviceInterfaces(set, None, &hid, i, &mut data).is_ok() {
            i += 1;
            let mut buffer = [0u32; 512]; // yapı 4 byte hizalı olmalı
            let detail = buffer.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
            (*detail).cbSize = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
            if SetupDiGetDeviceInterfaceDetailW(set, &data, Some(detail), size_of_val(&buffer) as u32, None, None).is_ok() {
                let path = PCWSTR(std::ptr::addr_of!((*detail).DevicePath) as *const u16);
                if path.to_string().is_ok_and(|p| p.to_lowercase().contains(device)) {
                    found = Some(path.as_wide().iter().copied().chain([0]).collect());
                }
            }
        }
        let _ = SetupDiDestroyDeviceInfoList(set);
        found
    }
}

/// Ekran kartı, Görev Yöneticisi'nin de kullandığı Windows yolundan okunur.
/// (NVIDIA'nın kendi kütüphanesi aynı sayı için ~18 MB bellek tutuyordu.)
struct Gpu(u32);

impl Gpu {
    fn open() -> Option<Gpu> {
        unsafe {
            // Ana ekranı süren kart
            let mut screen = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
            let mut i = 0;
            while EnumDisplayDevicesW(None, i, &mut screen, 0).as_bool() {
                if screen.StateFlags.contains(DISPLAY_DEVICE_PRIMARY_DEVICE) {
                    let mut open = D3DKMT_OPENADAPTERFROMGDIDISPLAYNAME { DeviceName: screen.DeviceName, ..Default::default() };
                    return D3DKMTOpenAdapterFromGdiDisplayName(&mut open).is_ok().then_some(Gpu(open.hAdapter));
                }
                i += 1;
            }
            None
        }
    }

    fn stats(&self) -> Option<(i32,i32)> {
        let mut data = D3DKMT_ADAPTER_PERFDATA::default();
        let mut ask = D3DKMT_QUERYADAPTERINFO {
            hAdapter: self.0,
            Type: KMTQAITYPE_ADAPTERPERFDATA,
            pPrivateDriverData: &mut data as *mut _ as _,
            PrivateDriverDataSize: size_of::<D3DKMT_ADAPTER_PERFDATA>() as u32,
        };
        let ok = unsafe { D3DKMTQueryAdapterInfo(&mut ask) }.is_ok();
        if !ok {return None}
        let temp=if (1..=1500).contains(&data.Temperature){(data.Temperature as i32+5)/10}else{-1};
        let fan=if (1..=30000).contains(&data.FanRPM){data.FanRPM as i32}else{-1};
        Some((temp,fan))
    }
}

#[cfg(test)]
pub fn sample_for_test()->(i32,i32) {
    Gpu::open().and_then(|gpu|gpu.stats()).unwrap_or((-1,-1))
}
