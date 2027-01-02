use crate::{
    gfx::{rect, Color, Gfx},
    shell,
    theme::pal,
    views::{hover_fill, Act, View},
};
use std::sync::{atomic::AtomicBool, Mutex};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Storage::FileSystem::*,
        System::{
            Com::*, Ioctl::*, SystemInformation::*, Threading::GetSystemTimes, Variant::*, Wmi::*,
            IO::DeviceIoControl,
        },
    },
};

pub static PLAYING: AtomicBool = AtomicBool::new(false);
const N: usize = 7;
const LEN: usize = 30;
pub(crate) const LABELS: [&str; N] = [
    "GPU sıcaklığı",
    "CPU kullanımı",
    "RAM kullanımı",
    "CPU sıcaklığı",
    "RAM sıcaklığı",
    "SSD sıcaklığı",
    "GPU fanı",
];
const UNIT: [&str; N] = ["°C", "%", "%", "°C", "°C", "°C", "RPM"];
const EMPTY: [i32; N] = [-1; N];
static LOG: Mutex<[[i32; N]; LEN]> = Mutex::new([EMPTY; LEN]);

fn times() -> Option<(u64, u64)> {
    let (mut idle, mut kernel, mut user) = (
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
    );
    unsafe {
        GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)).ok()?;
    }
    let n = |v: FILETIME| ((v.dwHighDateTime as u64) << 32) | v.dwLowDateTime as u64;
    Some((n(idle), n(kernel) + n(user)))
}
fn cpu(prev: (u64, u64), now: (u64, u64)) -> Option<i32> {
    let total = now.1.checked_sub(prev.1)?;
    let busy = total.checked_sub(now.0.checked_sub(prev.0)?)?;
    Some(((busy * 100 + total / 2).checked_div(total)?) as i32)
}
fn memory() -> Option<i32> {
    let mut m = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    unsafe {
        GlobalMemoryStatusEx(&mut m).ok()?;
    }
    Some(m.dwMemoryLoad as i32)
}

// Only query devices reporting no seek penalty, never request write access.
fn drive(n: u8) -> Option<i32> {
    unsafe {
        let path = HSTRING::from(format!(r"\\.\PhysicalDrive{n}"));
        let f = Owned::new(
            CreateFileW(
                &path,
                0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                None,
            )
            .ok()?,
        );
        let query = |id, ptr: *mut std::ffi::c_void, len: usize| {
            let q = STORAGE_PROPERTY_QUERY {
                PropertyId: id,
                ..Default::default()
            };
            let mut got = 0;
            DeviceIoControl(
                *f,
                IOCTL_STORAGE_QUERY_PROPERTY,
                Some(&q as *const _ as _),
                size_of_val(&q) as u32,
                Some(ptr),
                len as u32,
                Some(&mut got),
                None,
            )
            .ok()?;
            Some(got as usize)
        };
        let mut seek = DEVICE_SEEK_PENALTY_DESCRIPTOR::default();
        if query(
            StorageDeviceSeekPenaltyProperty,
            &mut seek as *mut _ as _,
            size_of_val(&seek),
        )? < 9
            || seek.IncursSeekPenalty
        {
            return None;
        }
        let mut data = [STORAGE_TEMPERATURE_DATA_DESCRIPTOR::default(); 8];
        if query(
            StorageDeviceTemperatureProperty,
            data.as_mut_ptr() as _,
            size_of_val(&data),
        )? < size_of_val(&data[0])
            || data[0].InfoCount == 0
        {
            return None;
        }
        let v = data[0].TemperatureInfo[0].Temperature as i32;
        (1..=130).contains(&v).then_some(v)
    }
}
fn classify(id: &str, name: &str) -> Option<usize> {
    let id = id.to_ascii_lowercase();
    let name = name.to_ascii_lowercase();
    if id.contains("cpu/")
        && (name.contains("package")
            || name.contains("tctl")
            || name.contains("tdie")
            || name.contains("core"))
    {
        Some(3)
    } else if ["dimm", "/ram/", "/memory/", "/spd/", "/dram/"]
        .iter()
        .any(|s| id.contains(s))
        || name.contains("dimm")
    {
        Some(4)
    } else if id.contains("/nvme/") || id.contains("/ssd/") {
        Some(5)
    } else {
        None
    }
}
fn external(values: &mut [i32; N]) -> bool {
    unsafe {
        let Ok(loc): Result<IWbemLocator> =
            CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)
        else {
            return false;
        };
        let empty = BSTR::new();
        for ns in [r"ROOT\LibreHardwareMonitor", r"ROOT\OpenHardwareMonitor"] {
            let Ok(svc) =
                loc.ConnectServer(&BSTR::from(ns), &empty, &empty, &empty, 0, &empty, None)
            else {
                continue;
            };
            let Ok(items) = svc.ExecQuery(
                &BSTR::from("WQL"),
                &BSTR::from(
                    "SELECT Identifier,Name,Value FROM Sensor WHERE SensorType='Temperature'",
                ),
                WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
                None,
            ) else {
                continue;
            };
            for _ in 0..128 {
                let mut one = [None];
                let mut count = 0;
                if items.Next(150, &mut one, &mut count).is_err() || count == 0 {
                    break;
                }
                let Some(obj) = one[0].take() else { break };
                let field = |key: PCWSTR| {
                    let mut v = VARIANT::default();
                    obj.Get(key, 0, &mut v, None, None).ok()?;
                    let mut buf = [0u16; 256];
                    let ok = VariantToString(&v, &mut buf).is_ok();
                    let _ = VariantClear(&mut v);
                    ok.then(|| {
                        String::from_utf16_lossy(
                            &buf[..buf.iter().position(|x| *x == 0).unwrap_or(buf.len())],
                        )
                    })
                };
                let Some(index) = classify(
                    &field(w!("Identifier")).unwrap_or_default(),
                    &field(w!("Name")).unwrap_or_default(),
                ) else {
                    continue;
                };
                let mut v = VARIANT::default();
                if obj.Get(w!("Value"), 0, &mut v, None, None).is_ok() {
                    let temp = VariantToDouble(&v).unwrap_or(-1.).round() as i32;
                    let _ = VariantClear(&mut v);
                    if (1..=135).contains(&temp) {
                        values[index] = values[index].max(temp);
                    }
                }
            }
            return true;
        }
        false
    }
}
pub struct Sampler {
    prev: Option<(u64, u64)>,
    disks: i32,
    step: u32,
    wmi: bool,
}
impl Sampler {
    pub fn new() -> Self {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        Self {
            prev: times(),
            disks: -1,
            step: 0,
            wmi: false,
        }
    }
    pub fn read(&mut self, gpu: i32, fan: i32) {
        let mut v = EMPTY;
        v[0] = gpu;
        v[6] = fan;
        let now = times();
        v[1] = self
            .prev
            .zip(now)
            .and_then(|(a, b)| cpu(a, b))
            .unwrap_or(-1);
        self.prev = now;
        v[2] = memory().unwrap_or(-1);
        if self.step % 5 == 0 {
            self.disks = (0..8).filter_map(drive).max().unwrap_or(-1);
        }
        v[5] = self.disks;
        if self.wmi || self.step % 20 == 0 {
            self.wmi = external(&mut v);
        }
        self.step = self.step.wrapping_add(1);
        let mut log = LOG.lock().unwrap();
        log.rotate_left(1);
        log[LEN - 1] = v;
    }
}
pub fn latest(i: usize) -> i32 {
    LOG.lock().unwrap()[LEN - 1][i]
}
pub fn color(i: usize, n: i32) -> Color {
    let p = pal();
    if n < 0 {
        return p.faint;
    }
    if i == 6 {
        return p.accent;
    }
    let (warm, hot) = match i {
        1 | 2 => (75, 92),
        4 | 5 => (55, 70),
        _ => (70, 85),
    };
    if n >= hot {
        p.bad
    } else if n >= warm {
        p.warn
    } else {
        p.good
    }
}
pub struct Panel {
    pub selected: usize,
    mask: u32,
    edit: bool,
    hot: Option<usize>,
}
impl Panel {
    pub fn load() -> Self {
        let n = shell::read_setting(shell::SETTINGS, w!("SensorPanel"))
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(127);
        let selected = ((n >> 8) as usize).min(N - 1);
        Self {
            selected,
            mask: (n & 127) | (1 << selected),
            edit: false,
            hot: None,
        }
    }
    fn rows(&self) -> impl Iterator<Item = usize> + '_ {
        (0..N).filter(|i| self.edit || (self.mask & (1 << i)) != 0)
    }
    fn hit(&self, x: f32, y: f32) -> Option<usize> {
        if !(10. ..318.).contains(&x) {
            return None;
        }
        if (8. ..42.).contains(&y) && x > 208. {
            return Some(N);
        }
        if y < 46. {
            return None;
        }
        self.rows().nth(((y - 46.) / 39.) as usize)
    }
    pub fn visible(&self,i:usize)->bool { self.mask & (1<<i) != 0 }

    pub fn configure(&mut self,i:usize,visibility:bool){
        let edit=self.edit;
        self.edit=visibility;
        if !visibility { self.mask |= 1<<i; }
        self.change(i);
        self.edit=edit;
    }

    pub fn change(&mut self, i: usize) {
        if i == N {
            self.edit = !self.edit
        } else if self.edit {
            if self.mask != 1 << i {
                self.mask ^= 1 << i;
            }
            if self.mask & (1 << self.selected) == 0 {
                self.selected = self.mask.trailing_zeros() as usize;
            }
        } else {
            self.selected = i
        }
        self.hot = None;
        shell::write_setting(
            shell::SETTINGS,
            w!("SensorPanel"),
            &(self.mask | ((self.selected as u32) << 8)).to_string(),
        );
    }
}
impl View for Panel {
    fn size(&self) -> (f32, f32) {
        (328., 82. + 39. * self.rows().count() as f32)
    }
    fn paint(&mut self, g: &Gfx) {
        let p = pal();
        let (w, h) = self.size();
        g.panel(rect(0., 0., w, h), 20.);
        g.text("Donanım", &g.clock, rect(14., 8., 104., 32.), p.text);
        hover_fill(
            g,
            rect(216., 9., 100., 30.),
            9.,
            if self.hot == Some(N) { 1. } else { 0.35 },
        );
        g.text(
            if self.edit { "Tamam" } else { "Düzenle" },
            &g.middle,
            rect(216., 9., 100., 30.),
            p.accent,
        );
        let log = *LOG.lock().unwrap();
        for (row, i) in self.rows().enumerate() {
            let y = 46. + row as f32 * 39.;
            let v = log[LEN - 1][i];
            let c = color(i, v);
            let active = if self.edit {
                self.mask & (1 << i) != 0
            } else {
                self.selected == i
            };
            let r = rect(10., y, 308., 36.);
            if active {
                g.fill(r, 10., p.accent.alpha(0.13));
                g.fill(rect(12., y + 9., 3., 18.), 1.5, p.accent);
            }
            hover_fill(g, r, 10., if self.hot == Some(i) { 0.7 } else { 0. });
            g.text(
                LABELS[i],
                &g.value,
                rect(22., y, 116., 36.),
                if self.edit && !active {
                    p.faint
                } else {
                    p.text
                },
            );
            let max = if i == 6 { 4000. } else { 100. };
            let point = |n: usize| {
                (
                    143. + n as f32 * 2.6,
                    y + 28. - (log[n][i] as f32 / max).clamp(0., 1.) * 20.,
                )
            };
            for n in 1..LEN {
                if log[n - 1][i] >= 0 && log[n][i] >= 0 {
                    g.line(point(n - 1), point(n), 1.6, c);
                }
            }
            let text = if v < 0 {
                "Veri yok".into()
            } else {
                format!("{} {}", v, UNIT[i])
            };
            g.text(&text, &g.note, rect(220., y, 86., 36.), c);
        }
        g.text(
            if self.edit {
                "Görünecek satırları seçin"
            } else {
                "Çubukta göstermek için bir satır seçin"
            },
            &g.middle,
            rect(4., h - 32., w - 8., 25.),
            p.faint,
        );
    }
    fn moved(&mut self, x: f32, y: f32) -> bool {
        let n = self.hit(x, y);
        let changed = n != self.hot;
        self.hot = n;
        changed
    }
    fn left(&mut self) -> bool {
        self.hot.take().is_some()
    }
    fn click(&mut self, x: f32, y: f32) -> Option<Act> {
        self.hit(x, y).map(Act::Sensor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn metrics() {
        assert_eq!(cpu((10, 20), (35, 120)), Some(75));
        assert_eq!(cpu((10, 20), (10, 20)), None);
        assert_eq!(classify("/gpu-nvidia/0/temperature/1", "GPU Memory"), None);
        assert_eq!(classify("/amdcpu/0/temperature/1", "CPU Package"), Some(3));
        assert_eq!(classify("/ram/0/temperature/0", "DIMM"), Some(4));
    }
    #[test]
    fn live() {
        let mut sampler = Sampler::new();
        std::thread::sleep(std::time::Duration::from_millis(300));
        let gpu = crate::sensors::sample_for_test();
        println!("GPU °C / RPM: {gpu:?}");
        sampler.read(gpu.0, gpu.1);
        println!(
            "CPU/RAM/CPU temp/RAM temp/SSD: {:?}",
            &LOG.lock().unwrap()[LEN - 1][1..6]
        );
        assert!((0..=100).contains(&latest(2)));
        let mut panel = Panel {
            selected: 0,
            mask: 127,
            edit: false,
            hot: None,
        };
        assert_eq!(panel.hit(41., 50.), Some(0));
        assert_eq!(panel.hit(255., 23.), Some(N));
        panel.mask = 0b101;
        assert_eq!(panel.hit(40., 90.), Some(2));
        panel.mask = 127;
        if let Some(path) = std::env::var_os("ADALAR_HARDWARE") {
            let g = Gfx::new(1.).unwrap();
            let s = crate::gfx::Surface::new(348, 375).unwrap();
            let mut look = shell::Look::DEFAULT;
            crate::theme::choose(&mut look, crate::theme::LIQUID);
            crate::theme::apply(&look);
            g.draw(&s, |g| {
                g.fill(rect(0., 0., 348., 375.), 0., Color(0.08, 0.14, 0.21, 1.));
                g.shift(10., 10.);
                panel.paint(g);
            });
            let mut rgb = Vec::new();
            for y in 0..s.h {
                for x in 0..s.w {
                    rgb.extend(s.pixel(x, y).unwrap());
                }
            }
            std::fs::write(path, rgb).unwrap();
        }
    }
}

#[derive(Default)]
struct Usage {
    previous: Option<(u64,u64)>,
    at: Option<std::time::Instant>,
    label: String,
}
thread_local! {static USAGE: std::cell::RefCell<Usage> = Default::default();}

fn process_sample(h: HANDLE) -> Option<(u64,u64)> {
    use windows::Win32::System::{ProcessStatus::*,Threading::GetProcessTimes};
    let mut mem=PROCESS_MEMORY_COUNTERS::default();
    let cb=size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    mem.cb=cb;
    let [mut created,mut exit,mut kernel,mut user]=[FILETIME::default();4];
    unsafe {
        K32GetProcessMemoryInfo(h,&mut mem,cb).ok().ok()?;
        GetProcessTimes(h,&mut created,&mut exit,&mut kernel,&mut user).ok()?;
    }
    let ticks=|t:FILETIME| ((t.dwHighDateTime as u64)<<32)|t.dwLowDateTime as u64;
    Some((mem.WorkingSetSize as u64,ticks(kernel)+ticks(user)))
}
fn usage_snapshot()->Option<(u64,u64,u64)> {
    use std::os::windows::io::AsRawHandle;
    let (mut bytes,mut ticks)=process_sample(unsafe{windows::Win32::System::Threading::GetCurrentProcess()})?;
    if let Some(child)=crate::bar::GUARD.get(){
        let (b,t)=process_sample(HANDLE(child.as_raw_handle()))?;
        bytes+=b;
        ticks+=t;
    }
    Some((bytes,ticks,times()?.1))
}
fn share(old:(u64,u64),new:(u64,u64))->Option<f64>{
    let elapsed=new.1.checked_sub(old.1)?;
    if elapsed==0{return None}
    Some((100.*new.0.checked_sub(old.0)? as f64/elapsed as f64).min(100.))
}
pub fn reset_usage(){
    USAGE.with_borrow_mut(|s|if s.at.is_some(){*s=Usage::default()});
}
pub fn sample_usage()->bool{
    USAGE.with_borrow_mut(|s|{
        if s.at.is_some_and(|t|t.elapsed().as_millis()<950){return false}
        s.at=Some(std::time::Instant::now());
        let Some((bytes,used,total))=usage_snapshot() else{
            s.previous=None;
            s.label="ADALAR · Ölçüm alınamadı".into();
            return true
        };
        let cpu=s.previous.replace((used,total)).and_then(|old|share(old,(used,total)))
            .map(|n|format!("%{n:.2}")).unwrap_or_else(||"…".into());
        s.label=format!("ADALAR · RAM {:.1} MiB   ·   CPU {cpu}",bytes as f64/1048576.);
        true
    })
}
pub fn usage_label()->String{
    sample_usage();
    USAGE.with_borrow(|s|s.label.clone())
}
#[test]
fn app_usage(){
    assert_eq!(share((2,10),(12,110)),Some(10.));
    assert_eq!(share((2,10),(2,10)),None);
    assert_eq!(share((2,10),(1,110)),None);
    assert!(usage_snapshot().unwrap().0>0);
    assert!(usage_label().contains("MiB"));
    assert!(!sample_usage());
    reset_usage();
    assert!(sample_usage());
}
