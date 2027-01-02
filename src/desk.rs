use super::*;
use serde_json::Value;
use std::cell::Cell;
use std::sync::{
    atomic::{AtomicBool, AtomicU64},
    Mutex, OnceLock,
};
static REV: AtomicU64 = AtomicU64::new(1);
pub fn revision() -> u64 {
    REV.load(Relaxed)
}
fn change() {
    REV.fetch_add(1, Relaxed);
}
fn read(k: windows::core::PCWSTR) -> String {
    shell::read_setting(shell::SETTINGS, k).unwrap_or_default()
}
fn save(k: windows::core::PCWSTR, v: &str) {
    shell::write_setting(shell::SETTINGS, k, v);
    change();
}
fn short(s: &str, max: usize) -> String {
    let mut v: String = s
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(max + 1)
        .collect();
    if v.chars().count() > max {
        v.pop();
        v.push('…');
    }
    v
}
fn list(task: bool) -> Vec<String> {
    read(if task {
        w!("DeskTasks")
    } else {
        w!("DeskNotes")
    })
    .lines()
    .map(str::to_string)
    .collect()
}
thread_local! {
 static TAB:Cell<usize>=const{Cell::new(0)};
 static DRAG:Cell<Option<(usize,usize,i32,i32,i32,i32)>>=const{Cell::new(None)};
 static OFFSETS:Cell<[(i32,i32);6]>=Cell::new(offsets(&read(w!("BarOffsets"))));
}
fn offsets(raw: &str) -> [(i32, i32); 6] {
    let mut parts = raw
        .split_whitespace()
        .map(|s| s.parse::<i32>().unwrap_or(0).clamp(-32000, 32000));
    std::array::from_fn(|_| (parts.next().unwrap_or(0), parts.next().unwrap_or(0)))
}
pub fn position(i: usize, x: i32, a: &RECT, w: i32, h: i32) -> POINT {
    let (dx, dy) = OFFSETS.get()[i];
    POINT {
        x: (x + dx).clamp(a.left, (a.right - w).max(a.left)),
        y: (a.bottom - h + dy).clamp(a.top, (a.bottom - h).max(a.top)),
    }
}
fn store_offsets() {
    save(
        w!("BarOffsets"),
        &OFFSETS
            .get()
            .iter()
            .map(|(x, y)| format!("{x} {y}"))
            .collect::<Vec<_>>()
            .join(" "),
    );
}
impl App {
    pub(super) fn drag_bar(&mut self, e: &Event) -> bool {
        if let Event::Down(hwnd, ..) = *e {
            DRAG.set(None);
            if unsafe { GetAsyncKeyState(VK_SHIFT.0 as i32) } < 0 {
                if let From::Island(s, i) = self.from(hwnd) {
                    let p = cursor();
                    let (x, y) = OFFSETS.get()[i];
                    DRAG.set(Some((s, i, p.x, p.y, x, y)));
                    return true;
                }
            }
        }
        if let Some((s, i, sx, sy, x, y)) = DRAG.get() {
            if matches!(e, Event::Move(..) | Event::Click(..)) {
                let p = cursor();
                let mut values = OFFSETS.get();
                values[i] = (
                    (x + p.x - sx).clamp(-32000, 32000),
                    (y + p.y - sy).clamp(-32000, 0),
                );
                OFFSETS.set(values);
                for screen in &mut self.screens {
                    screen.panels[i].dirty = true;
                }
                if matches!(e, Event::Click(..))
                    || unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) } >= 0
                {
                    store_offsets();
                    DRAG.set(None);
                }
                let _ = s;
                return true;
            }
        }
        false
    }
    pub(super) fn desk_action(&mut self, n: usize) {
        let task = TAB.get() == 1;
        let key = if task {
            w!("DeskTasks")
        } else {
            w!("DeskNotes")
        };
        let mut items = list(task);
        let copied = || clip::current().unwrap_or_default().trim().to_owned();
        match n {
            0..=2 => TAB.set(n),
            3 => {
                let text = copied();
                if text.is_empty() {
                    return self.tell("Önce bir metin kopyala");
                }
                if items.len() >= 6 {
                    return self.tell("Altı kayıt dolu · Birini kaldır");
                }
                if text.chars().count() > 500 {
                    return self.tell("En fazla 500 karakter kopyala");
                }
                items.insert(
                    0,
                    format!("{}{}", if task { "○ " } else { "" }, short(&text, 500)),
                );
                save(key, &items.join("\n"));
            }
            4 => {
                let city = copied();
                if !valid_city(&city) {
                    return self.tell("Bir şehir adı kopyala");
                }
                save(w!("DeskCity"), &city);
                *forecast().lock().unwrap() = Default::default();
                weather_tick();
            }
            5 => {
                save(w!("DeskCity"), "");
                *forecast().lock().unwrap() = Default::default();
            }
            6 => {
                OFFSETS.set([(0, 0); 6]);
                store_offsets();
                for s in &mut self.screens {
                    for p in &mut s.panels {
                        p.dirty = true
                    }
                }
            }
            7 => {
                clip::copy(
                    self.window(),
                    &format!(
                        "ADALAR1 {}",
                        self.look
                            .encoded()
                            .split_whitespace()
                            .take(7)
                            .collect::<Vec<_>>()
                            .join(" ")
                    ),
                );
                return self.tell("Tema kodu kopyalandı");
            }
            8 => {
                let raw = copied();
                let Some(code) = design(&raw) else {
                    return self.tell("Geçersiz ADALAR tema kodu");
                };
                self.look.apply_design(&code);
                self.look.save();
                return self.look_changed();
            }
            9 => check_release(),
            11 => {
                if phone::progress().is_none() {
                    install_release()
                } else {
                    return self.tell("Önce aktarımı tamamla");
                }
            }
            12 => {
                let on = read(w!("AutoCheck")) != "1";
                save(w!("AutoCheck"), if on { "1" } else { "0" });
                if on {
                    check_release();
                }
            }
            10 => {
                shell::launch("https://github.com/ertugrulcihatcakir/Adalar-Plus/releases/latest")
            }
            20..=25 if n - 20 < items.len() => {
                let line = &mut items[n - 20];
                if task {
                    *line = format!(
                        "{} {}",
                        if line.starts_with('✓') {
                            "○"
                        } else {
                            "✓"
                        },
                        line.split_once(' ').map_or("", |r| r.1)
                    );
                    save(key, &items.join("\n"))
                } else {
                    clip::copy(self.window(), line);
                    return self.tell("Not kopyalandı");
                }
            }
            30..=35 if n - 30 < items.len() => {
                items.remove(n - 30);
                save(key, &items.join("\n"));
            }
            _ => {}
        }
        self.refresh_menu()
    }
}
fn design(s: &str) -> Option<String> {
    let code = s.strip_prefix("ADALAR1 ")?;
    let v: Vec<f32> = code
        .split_whitespace()
        .map(str::parse)
        .collect::<std::result::Result<_, _>>()
        .ok()?;
    if v.len() != 7
        || v.iter().any(|x| !x.is_finite())
        || v[4..].iter().any(|x| *x < 0. || x.fract() != 0.)
        || v[4] >= theme::THEMES.len() as f32
        || v[5] >= theme::SHAPES.len() as f32
        || v[6] >= theme::ACCENTS as f32
    {
        return None;
    }
    Some(format!("{code} 0 0"))
}
pub fn rows() -> Vec<Row> {
    let tab = TAB.get();
    let mut rows = vec![Row::Split(pick(
        &["Notlar", "Görevler", "Sistem"],
        tab as u8,
        |n| Act::Desk(n as usize),
    ))];
    if tab < 2 {
        let tasks = tab == 1;
        rows.push(views::item(
            "\u{E710}",
            if tasks {
                "Panodan görev ekle"
            } else {
                "Panodan not ekle"
            },
            Act::Desk(3),
        ));
        rows.push(Row::Caption(
            if tasks {
                "Göreve tıklayarak tamamla veya geri al"
            } else {
                "Kopyalamak için nota tıkla"
            }
            .into(),
        ));
        for (i, line) in list(tasks).iter().enumerate().take(6) {
            rows.push(Row::Split(vec![
                (
                    short(line, 19),
                    tasks && line.starts_with('✓'),
                    Act::Desk(20 + i),
                ),
                ("Kaldır".into(), false, Act::Desk(30 + i)),
            ]));
        }
    } else {
        rows.push(Row::Caption(short(&weather().0, 45)));
        rows.push(Row::Split(pick(
            &["Panodan şehir", "Havayı kapat"],
            255,
            |i| Act::Desk(4 + i as usize),
        )));
        rows.push(Row::Caption("Şehir adı Open-Meteo’ya gönderilir.".into()));
        rows.push(Row::Split(pick(
            &["Temayı kopyala", "Panodan uygula"],
            255,
            |i| Act::Desk(7 + i as usize),
        )));
        rows.push(views::item(
            "\u{E777}",
            "Shift ile taşı · Bar konumlarını sıfırla",
            Act::Desk(6),
        ));
        rows.push(Row::Switch(
            "Günlük GitHub sürüm kontrolü",
            read(w!("AutoCheck")) == "1",
            Act::Desk(12),
        ));
        rows.push(Row::Caption(
            UPDATE
                .lock()
                .unwrap()
                .clone()
                .unwrap_or_else(|| "GitHub · Sürüm denetimi".into()),
        ));
        rows.push(Row::Split(pick(
            &["Denetle", "GitHub", "Güncelle"],
            255,
            |i| Act::Desk(9 + i as usize),
        )));
    }
    rows
}
pub fn card(g: &Gfx, i: u8) {
    let white = Color(1., 1., 1., 1.);
    let heading = match i {
        9 => "HAVA  ·  OPEN-METEO",
        10 => "NOTLAR",
        _ => "GÖREVLER",
    };
    g.text(
        heading,
        &g.middle,
        rect(12., 10., 284., 24.),
        white.alpha(0.78),
    );
    if i == 9 {
        let (text, _, _) = weather();
        g.text(
            &short(&text, 29),
            &g.clock,
            rect(10., 46., 288., 36.),
            white,
        );
        g.text(
            "Ayarlar → Araçlar → Sistem",
            &g.tiny,
            rect(8., 103., 292., 20.),
            white.alpha(0.7),
        );
    } else {
        let lines = list(i == 11);
        if lines.is_empty() {
            g.text(
                "Araçlar’dan ekle",
                &g.middle,
                rect(10., 55., 288., 26.),
                white,
            );
        }
        for (j, line) in lines.iter().take(4).enumerate() {
            g.text(
                &short(line, 33),
                &g.middle,
                rect(14., 36. + j as f32 * 24., 280., 22.),
                white,
            );
        }
    }
}

#[derive(Default, Clone)]
struct Forecast {
    next: Option<Instant>,
    value: Option<(String, i64, f64)>,
}
fn forecast() -> &'static Mutex<Forecast> {
    static DATA: OnceLock<Mutex<Forecast>> = OnceLock::new();
    DATA.get_or_init(Default::default)
}
fn valid_city(s: &str) -> bool {
    (2..=50).contains(&s.chars().count())
        && s.chars().all(|c| c.is_alphabetic() || c == ' ' || c == '-')
}
fn json(host: &str, path: &str) -> Option<Value> {
    serde_json::from_str(&rates::get(host, path)?).ok()
}
fn fetch(city: &str) -> Option<(String, i64, f64)> {
    let q = city
        .as_bytes()
        .iter()
        .map(|v| format!("%{v:02X}"))
        .collect::<String>();
    let response = json(
        "geocoding-api.open-meteo.com",
        &format!("/v1/search?name={q}&count=1&language=tr"),
    )?;
    let r = &response["results"][0];
    let lat = r["latitude"].as_f64()?;
    let lon = r["longitude"].as_f64()?;
    let current = json(
        "api.open-meteo.com",
        &format!(
            "/v1/forecast?latitude={lat:.4}&longitude={lon:.4}&current=temperature_2m,weather_code"
        ),
    )?;
    let t = current["current"]["temperature_2m"].as_f64()?;
    let code = current["current"]["weather_code"].as_i64()?;
    let condition = match code {
        0 => "Açık",
        1..=3 => "Bulutlu",
        45 | 48 => "Sis",
        71..=77 | 85 | 86 => "Kar",
        95.. => "Fırtına",
        _ => "Yağmur",
    };
    Some((
        format!("{} · {t:.0}° · {condition}", r["name"].as_str()?),
        code,
        t,
    ))
}
pub fn weather() -> (String, i64, f64) {
    let f = forecast().lock().unwrap();
    f.value.clone().unwrap_or_else(|| {
        (
            if f.next.is_some() {
                "Hava verisi bekleniyor"
            } else {
                "Şehir seçilmedi"
            }
            .into(),
            -1,
            18.,
        )
    })
}
pub fn auto_check() {
    if read(w!("AutoCheck")) == "1"
        && index::now().saturating_sub(read(w!("LastCheck")).parse().unwrap_or(0)) >= 86400
    {
        check_release();
    }
}
pub fn weather_tick() {
    let mut f = forecast().lock().unwrap();
    if f.next.is_some_and(|n| n > Instant::now()) {
        return;
    }
    let city = read(w!("DeskCity"));
    if !valid_city(&city) {
        f.next = Some(Instant::now() + Duration::from_secs(3600));
        f.value = Some(("Şehir seçilmedi".into(), -1, 18.));
        return;
    }
    f.next = Some(Instant::now() + Duration::from_secs(900));
    std::thread::spawn(move || {
        let value = fetch(&city);
        let mut f = forecast().lock().unwrap();
        if read(w!("DeskCity")) == city {
            f.value = Some(value.unwrap_or(("Hava alınamadı".into(), -1, 18.)));
            change();
        }
    });
}
static UPDATE: Mutex<Option<String>> = Mutex::new(None);
static CHECKING: AtomicBool = AtomicBool::new(false);
fn version(s: &str) -> Option<[u32; 3]> {
    s.trim_start_matches('v')
        .split('.')
        .map(str::parse)
        .collect::<std::result::Result<Vec<_>, _>>()
        .ok()?
        .try_into()
        .ok()
}
pub static RESTART: AtomicBool = AtomicBool::new(false);
fn candidate(j: &Value) -> Option<(String, String, String)> {
    let tag = j["tag_name"].as_str()?;
    let v = version(tag)?;
    let name = format!("{}.{}.{}", v[0], v[1], v[2]);
    if v <= version(env!("CARGO_PKG_VERSION"))? || tag != format!("v{name}") {
        return None;
    }
    let asset = j["assets"]
        .as_array()?
        .iter()
        .find(|a| a["name"] == "adalar.exe")?;
    let url = format!(
        "https://github.com/ertugrulcihatcakir/Adalar-Plus/releases/download/{tag}/adalar.exe"
    );
    if !j["assets"].as_array()?.iter().any(|a| {
        a["name"] == "adalar.exe.sig"
            && a["browser_download_url"] == format!("{url}.sig")
            && a["size"].as_u64().is_some_and(|s| (88..=100).contains(&s))
    }) {
        return None;
    }
    let hash = asset["digest"].as_str()?.strip_prefix("sha256:")?;
    if asset["browser_download_url"] != url
        || asset["size"].as_u64()? > 64 * 1024 * 1024
        || hash.len() != 64
        || !hash.bytes().all(|c| c.is_ascii_hexdigit())
    {
        return None;
    }
    Some((url, name, hash.to_string()))
}
fn start_install() -> Option<&'static str> {
    use std::{
        io::{BufRead, BufReader},
        os::windows::process::CommandExt,
        process::{Command, Stdio},
    };
    let j = json(
        "api.github.com",
        "/repos/ertugrulcihatcakir/Adalar-Plus/releases/latest",
    )?;
    if version(j["tag_name"].as_str()?)? <= version(env!("CARGO_PKG_VERSION"))? {
        return Some("Daha yeni sürüm yok");
    }
    let (url, name, hash) = candidate(&j)?;
    let installed = std::env::current_exe().ok()?;
    let dir = security::system_dir()?;
    let (stage, file) = security::reserve(installed.parent()?, "exe").ok()?;
    drop(file);
    let tmp = security::Scratch(stage);
    let mut process = Command::new(dir.join(r"WindowsPowerShell\v1.0\powershell.exe"))
        .current_dir(&dir)
        .creation_flags(0x08000000)
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            include_str!("update.ps1"),
        ])
        .env("ADALAR_PUBLIC", include_str!("release.pub").trim())
        .env("ADALAR_SOURCE", url)
        .env("ADALAR_VERSION", name)
        .env("ADALAR_PATH", &installed)
        .env("ADALAR_HASH", hash)
        .env("ADALAR_STAGE", &tmp.0)
        .env("ADALAR_PID", std::process::id().to_string())
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    let mut line = String::new();
    BufReader::new(process.stdout.take()?)
        .read_line(&mut line)
        .ok()?;
    if line.trim() == "verified" {
        std::mem::forget(tmp);
        RESTART.store(true, Relaxed);
        return Some("Doğrulandı · Yeniden başlatılıyor");
    }
    let _ = process.wait();

    None
}
fn install_release() {
    if CHECKING.swap(true, Relaxed) {
        return;
    }
    *UPDATE.lock().unwrap() = Some("Sürüm ve imza denetleniyor…".into());
    std::thread::spawn(|| {
        *UPDATE.lock().unwrap() = Some(
            start_install()
                .unwrap_or("Paket doğrulanamadı · Kurulmadı")
                .into(),
        );
        CHECKING.store(false, Relaxed);
    });
}
fn check_release() {
    if CHECKING.swap(true, Relaxed) {
        return;
    }
    save(w!("LastCheck"), &index::now().to_string());
    *UPDATE.lock().unwrap() = Some("GitHub denetleniyor…".into());
    std::thread::spawn(|| {
        let latest = json(
            "api.github.com",
            "/repos/ertugrulcihatcakir/Adalar-Plus/releases/latest",
        )
        .and_then(|j| version(j["tag_name"].as_str()?));
        let text = match latest {
            Some(v) if Some(v) > version(env!("CARGO_PKG_VERSION")) => {
                format!("Yeni sürüm {}.{}.{} · GitHub’dan indir", v[0], v[1], v[2])
            }
            Some(_) => "Daha yeni sürüm yok".into(),
            None => "GitHub sürümü alınamadı".into(),
        };
        *UPDATE.lock().unwrap() = Some(text);
        CHECKING.store(false, Relaxed);
    });
}
#[test]
fn desk_checks() {
    assert!(design("ADALAR1 1 46 1 1 2 1 0").is_some());
    assert!(design("ADALAR1 1 46 1 NaN 2 1 0").is_none());
    assert!(valid_city("İstanbul") && !valid_city("abc?x"));
    let mut j = serde_json::json!({"tag_name":"v1.0.0","assets":[{"name":"adalar.exe","size":1024,"browser_download_url":"https://github.com/ertugrulcihatcakir/Adalar-Plus/releases/download/v1.0.0/adalar.exe","digest":format!("sha256:{}","0".repeat(64))}]});
    assert!(candidate(&j).is_none());
    j["assets"].as_array_mut().unwrap().push(serde_json::json!({"name":"adalar.exe.sig","size":88,"browser_download_url":"https://github.com/ertugrulcihatcakir/Adalar-Plus/releases/download/v1.0.0/adalar.exe.sig"}));
    assert!(candidate(&j).is_some());
    j["assets"][0]["browser_download_url"] = Value::String("https://example.org/".into());
    assert!(candidate(&j).is_none());
    assert!(version("v1.10.0") > version("v1.9.9"));
    assert_eq!(offsets("10 -10")[0], (10, -10));
    assert_eq!(short("a\nb", 5), "a b");
}
