use super::*;
use std::sync::atomic::{AtomicU32, AtomicU64};
use windows::Win32::NetworkManagement::IpHelper::*;

pub const NET: u32 = 1;
pub const MIC: u32 = 2;
pub const ALERT: u32 = 4;
pub const DYNAMIC: u32 = 8;
pub const ECO: u32 = 16;
pub const MUSIC_BAR: u32 = 32;
static FLAGS: AtomicU32 = AtomicU32::new(0);
pub static LINK: AtomicU32 = AtomicU32::new(0);
static SPEED: AtomicU64 = AtomicU64::new(u64::MAX);

pub fn load() {
    let flags = shell::read_setting(shell::SETTINGS, w!("Extras"))
        .and_then(|s| s.parse().ok())
        .unwrap_or(NET | MIC | ALERT | DYNAMIC | ECO);
    FLAGS.store(flags, Relaxed);
}
pub fn enabled(flag: u32) -> bool {
    FLAGS.load(Relaxed) & flag != 0
}
pub fn toggle(flag: u32) {
    let next = FLAGS.fetch_xor(flag, Relaxed) ^ flag;
    shell::write_setting(shell::SETTINGS, w!("Extras"), &next.to_string());
    if flag == NET {
        SPEED.store(u64::MAX, Relaxed);
    }
}

#[derive(Default)]
pub struct Traffic {
    last: Option<(Instant, u64, u64, u64)>,
}
impl Traffic {
    pub fn update(&mut self, visible: bool) {
        LINK.store(0,Relaxed);
        if !visible || !enabled(NET) {
            self.last = None;
            SPEED.store(u64::MAX, Relaxed);
            return;
        }
        let mut table = std::ptr::null_mut();
        let (mut key, mut down, mut up) = (0u64, 0u64, 0u64);
        unsafe {
            if GetIfTable2(&mut table).is_ok() && !table.is_null() {
                let rows = std::slice::from_raw_parts(
                    std::ptr::addr_of!((*table).Table).cast::<MIB_IF_ROW2>(),
                    (*table).NumEntries as usize,
                );
                for row in rows {
                    // Yalnızca etkin fiziksel bağdaştırıcılar. VPN trafiğini iki kez sayma.
                    if row.OperStatus.0 != 1 || row.InterfaceAndOperStatusFlags._bitfield & 1 == 0 {
                        continue;
                    }
                    if row.Type==71 || LINK.load(Relaxed)==0 {LINK.store(row.Type,Relaxed);}
                    key ^= row.InterfaceLuid.Value;
                    down = down.saturating_add(row.InOctets);
                    up = up.saturating_add(row.OutOctets);
                }
                FreeMibTable(table.cast());
            }
        }
        let now = Instant::now();
        let rates = self.last.and_then(|(at, id, d, u)| {
            if key == 0 || id != key {
                return None;
            }
            let secs = now.duration_since(at).as_secs_f64();
            Some((rate(down, d, secs)? << 32) | rate(up, u, secs)?)
        });
        self.last = Some((now, key, down, up));
        SPEED.store(rates.unwrap_or(u64::MAX), Relaxed);
    }
}
fn rate(value: u64, prev: u64, secs: f64) -> Option<u64> {
    if secs < 0.1 || secs > 12. {
        return None;
    }
    Some(((value.checked_sub(prev)? as f64 / 1000. / secs).round() as u32) as u64)
}

fn speed(u: u64) -> String {
    if u == u32::MAX as u64 {
        "—".into()
    } else if u >= 1_000_000 {
        format!("{:.1} GB/s", u as f64 / 1e6)
    } else if u >= 1000 {
        format!("{:.1} MB/s", u as f64 / 1000.)
    } else {
        format!("{u} KB/s")
    }
}
pub fn width(room: f32) -> f32 {
    let mut w = LEFT_WIDTH;
    if enabled(MIC) && room >= w + 34. {
        w += 34.;
    }
    if enabled(NET) && room >= w + 94. {
        w += 94.;
    }
    w
}
pub fn paint(g: &Gfx, height: f32, width: f32, mute: Option<bool>) {
    let mut x = LEFT_WIDTH - 5.;
    if enabled(MIC) && width >= LEFT_WIDTH + 34. {
        let (glyph, color) = match mute {
            Some(true) => ("\u{EC54}", pal().bad),
            Some(false) => ("\u{E720}", pal().text),
            None => ("\u{E720}", pal().faint),
        };
        g.text(glyph, &g.icons, rect(x, 0., 34., height), color);
        x += 34.;
    }
    if width >= LEFT_WIDTH + 94. {
        let v = SPEED.load(Relaxed);
        for (i, n) in [v >> 32, v & 0xffffffff].into_iter().enumerate() {
            let y = height / 2. - 15. + 15. * i as f32;
            g.text(
                if i == 0 { "↓" } else { "↑" },
                &g.middle,
                rect(x, y, 16., 15.),
                if i == 0 { pal().good } else { pal().accent },
            );
            g.text(&speed(n), &g.label, rect(x + 18., y, 74., 15.), pal().text);
        }
    }
}

#[test]
fn rates() {
    assert_eq!(rate(601000, 1000, 3.), Some(200));
    assert_eq!(rate(10, 50, 3.), None);
    assert_eq!(rate(65000, 0, 15.), None);
    assert_eq!(speed(1500), "1.5 MB/s");
}

#[test]
#[ignore = "Etkin fiziksel ağ bağdaştırıcısı ve varsayılan mikrofon"]
fn local_devices() {
    use windows::Win32::System::Com::*;
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
    }
    let muted = audio::microphone(false);
    unsafe {
        CoUninitialize();
    }
    assert!(muted.is_ok(), "{muted:?}");
    let old = FLAGS.fetch_or(NET | MIC, Relaxed);
    assert_eq!(width(LEFT_WIDTH + 10.), LEFT_WIDTH);
    assert_eq!(width(LEFT_WIDTH + 130.), LEFT_WIDTH + 128.);
    let mut traffic = Traffic::default();
    traffic.update(true);
    std::thread::sleep(Duration::from_millis(250));
    traffic.update(true);
    let value = SPEED.load(Relaxed);
    traffic.update(false);
    FLAGS.store(old, Relaxed);
    assert_ne!(value, u64::MAX);
    assert_eq!(SPEED.load(Relaxed), u64::MAX);
}
