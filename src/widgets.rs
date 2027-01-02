use super::*;
use crate::{
    hardware, pick, sensors,
    theme::pal,
    views::{Act, Row},
};
use std::sync::atomic::Ordering::Relaxed;
use windows::Win32::System::SystemInformation::GetLocalTime;

#[derive(Clone, Copy)]
pub enum Widget {
    Edit,
    Toggle(u8),
    Layout(u8),
    Rail(u8),
    Slot(u8),
    Corner(u8),
    Size(u8),
    Water(i32),
    Focus(u8),
}

const WIDTH: f32 = 244.;
const STEP: f32 = 100.;
#[derive(PartialEq, Default)]
struct Snapshot {
    revision:u64,
    time: [u16; 6],
    media: Option<Instant>,
    values: [i32; 5],
    total: u64,
    seconds: u64,
    water: i32,
    style: [u8; 2],
    screen: [i32; 2],
}
#[path = "free.rs"]
mod free;
pub struct Board {
    free: free::Free,
    mask: u8,
    grid: bool,
    pub rail: u8,
    corner: u8,
    size: u8,
    day: u32,
    water: i32,
    focus: Option<(Instant, u64)>,
    phase: u8,
    panel: Option<(Sprite, Surface, Snapshot)>,
}
fn cycle(elapsed:u64,work:u64)->(u8,u64,u64){
    let rest=work/5;
    let mut left=elapsed%(work*4+rest*3+900);
    for i in 0..8 {
        let duration=if i==7{900}else if i%2==0{work}else{rest};
        if left<duration{return(i,duration-left,duration)}
        left-=duration;
    }
    unreachable!()
}
fn phase_name(total:u64)->&'static str{
    match total {300|600=>"MOLA",900=>"UZUN MOLA",_=>"ODAK"}
}
#[test]
fn automatic_breaks(){
    for work in [1500,3000] {
        let rest=work/5;
        assert_eq!(cycle(work,work),(1,rest,rest));
        assert_eq!(cycle(work+rest,work),(2,work,work));
        assert_eq!(cycle(4*work+3*rest,work),(7,900,900));
        assert_eq!(cycle(4*work+3*rest+900,work),(0,work,work));
    }
}
fn today() -> u32 {
    let t = unsafe { GetLocalTime() };
    t.wYear as u32 * 10000 + t.wMonth as u32 * 100 + t.wDay as u32
}
impl Default for Board {
    fn default() -> Self {
        let raw = shell::read_setting(shell::SETTINGS, w!("DesktopCards")).unwrap_or_default();
        let mut parts = raw.split_whitespace().map(|s| s.parse::<u32>().ok());
        let mut val = |n| parts.next().flatten().unwrap_or(n);
        let mask = val(255) as u8;
        let corner = val(1).min(3) as u8;
        let size = val(1).min(2) as u8;
        let day = today();
        let saved_day = val(0);
        let water = val(0).min(400) as i32 * (saved_day == day) as i32;
        let kind = val(1);
        let grid = kind != 0;
        let mut free = free::Free::load();
        if kind == 2 {
            let active=match free.slot{1=>0b01001011,2=>0b10110001,_=>mask};
            free.prepare(active, corner, size, false);
        }
        let rail = val(1).min(3) as u8;
        Self {
            free,
            mask,
            grid,
            rail,
            corner,
            size,
            day,
            water,
            focus: None,
            phase:0,
            panel: None,
        }
    }
}
impl Board {
    pub fn phase_message(&self)->&'static str{
        match self.phase {7=>"Uzun mola · 15 dk",1|3|5=>if self.focus.is_some_and(|f|f.1==3000){"Mola · 10 dk"}else{"Mola · 5 dk"},_=>"Yeni odak turu başladı"}
    }
    pub fn rows(&self) -> Vec<Row> {
        use Widget::*;
        let mut rows = vec![
            Row::Caption("Masaüstü · Kartları seç".into()),
            Row::Split(pick(
                &["Liste", "Mozaik", "Serbest"],
                if self.free.enabled {
                    2
                } else {
                    self.grid as u8
                },
                |n| Act::Widget(Layout(n)),
            )),
        ];
        if self.free.enabled {
            rows.push(Row::Split(pick(&["Kişisel","Çalışma","Dinlenme"],self.free.slot,|n|Act::Widget(Slot(n)))));
        } else {
            for (k, group) in [
                "Saat", "Sistem", "Piller", "Odak", "Su", "Müzik", "Takvim", "Manzara",
            ]
            .chunks(4)
            .enumerate()
            {
                rows.push(Row::Split(
                    group
                        .iter()
                        .enumerate()
                        .filter_map(|(j, t)| {
                            let n = k * 4 + j;
                            (self.grid || n < 5).then(|| {
                                (
                                    t.to_string(),
                                    self.mask & (1 << n) != 0,
                                    Act::Widget(Toggle(n as u8)),
                                )
                            })
                        })
                        .collect(),
                ));
            }
        }
        rows.push(crate::views::item(
            "\u{E70F}",
            "Widget’ları düzenle",
            Act::Widget(Edit),
        ));
        rows.push(Row::Caption("Dock · Bilgi şeridi".into()));
        rows.push(Row::Split(pick(
            &["Kapalı", "Dock üstü", "Üst", "Dinamik"],
            self.rail,
            |n| Act::Widget(Rail(n)),
        )));
        if !self.free.enabled {
            rows.push(Row::Split(pick(
                &["Sol üst", "Sağ üst", "Sol alt", "Sağ alt"],
                self.corner,
                |n| Act::Widget(Corner(n)),
            )));
            rows.push(Row::Split(pick(
                &["Küçük", "Orta", "Büyük"],
                self.size,
                |n| Act::Widget(Size(n)),
            )));
        }
        rows.push(Row::Caption(format!(
            "Bugün {} ml    ·    Pomodoro",
            self.water * 250
        )));
        rows.push(Row::Split(pick(
            &["−250 ml", "+250 ml", "25 dk", "50 dk", "Durdur"],
            match self.focus {
                Some((_, 1500)) => 2,
                Some(_) => 3,
                None => 255,
            },
            |n| {
                Act::Widget(match n {
                    0 => Water(-1),
                    1 => Water(1),
                    2 => Focus(25),
                    3 => Focus(50),
                    _ => Focus(0),
                })
            },
        )));
        rows
    }
    pub fn change(&mut self, op: Widget) {
        use Widget::*;
        self.rollover();
        match op {
            Edit => return self.edit(),
            Layout(n) => {
                self.free.clear();
                self.free.enabled = n == 2;
                if n == 2 {
                    self.free.prepare(self.mask, self.corner, self.size, false);
                } else {
                    self.grid = n == 1;
                }
            }
            Slot(n)=>{
                self.free.select(n);
                let mask=match n{1=>0b01001011,2=>0b10110001,_=>self.mask};
                self.free.prepare(mask,self.corner,self.size,false);
            }
            Rail(n) => self.rail = n,
            Toggle(n) => self.mask ^= 1 << n,
            Corner(n) => self.corner = n,
            Size(n) => self.size = n,
            Water(d) => {
                self.water = (self.water + d).clamp(0, 400);
                self.mask |= 16;
            }
            Focus(minutes) => {
                self.phase=0;
                self.focus = (minutes > 0).then(|| (Instant::now(), minutes as u64 * 60));
                if minutes > 0 {
                    self.mask |= 8;
                    self.free.reveal_focus();
                }
            }
        }
        self.panel = None;
        self.save();
    }
    fn save(&self) {
        shell::write_setting(
            shell::SETTINGS,
            w!("DesktopCards"),
            &format!(
                "{} {} {} {} {} {} {}",
                self.mask,
                self.corner,
                self.size,
                self.day,
                self.water,
                if self.free.enabled {
                    2
                } else {
                    self.grid as u8
                },
                self.rail
            ),
        );
    }
    fn rollover(&mut self) {
        let now = today();
        if self.day != now {
            self.day = now;
            self.water = 0;
        }
    }
    pub fn tick(
        &mut self,
        g: &mut Gfx,
        open: &[AppWindow],
        look: &Look,
        pause: bool,
        music: Option<&crate::Music>,
    ) -> bool {
        let (next,remaining,total)=self.focus.map_or((0,0,0),|(start,work)|cycle(start.elapsed().as_secs(),work));
        let done=self.phase!=next;
        self.phase=next;
        let mask = if self.free.enabled {
            255
        } else if self.grid {
            self.mask
        } else {
            self.mask & 31
        };
        if pause || mask == 0 {
            self.free.clear();
            self.panel = None;
            return done;
        }
        self.rollover();
        let (w, h) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
        let (width, height) = if self.grid {
            tiles(mask, |_, _, _| {})
        } else {
            (WIDTH, mask.count_ones() as f32 * STEP - 8.)
        };
        let scale = [0.85f32, 1., 1.25][self.size as usize]
            .min((h - 150).max(1) as f32 / height)
            .min((w - 48).max(1) as f32 / width);
        let (sx, sy) = (
            (width * scale).ceil() as i32,
            (height * scale).ceil() as i32,
        );
        let x = if self.corner & 1 == 0 {
            24
        } else {
            w - 24 - sx
        };
        let y = if self.corner < 2 { 24 } else { h - 126 - sy };
        let bounds = RECT {
            left: x,
            top: y,
            right: x + sx,
            bottom: y + sy,
        };
        if !self.free.enabled
            && covered(
                bounds,
                open.iter()
                    .filter(|a| unsafe { !IsIconic(a.hwnd).as_bool() })
                    .map(|a| shell::window_rect(a.hwnd)),
            )
        {
            self.panel = None;
            return done;
        }
        let mut state = Snapshot {
            screen: [w, h],
            style: [look.theme, look.accent],
            ..Default::default()
        };
        if mask & 32 != 0 {
            state.media = music.map(|m| m.since);
        }
        if mask & 193 != 0 {
            let t = unsafe { GetLocalTime() };
            state.time = [t.wDayOfWeek, t.wDay, t.wMonth, t.wYear, t.wHour, t.wMinute];
        }
        if mask & 2 != 0 {
            state.values[..3].copy_from_slice(&[
                hardware::latest(1),
                hardware::latest(2),
                hardware::latest(0),
            ]);
        }
        if mask & 4 != 0 {
            state.values[3] = sensors::HEADSET.load(Relaxed);
            state.values[4] = sensors::KEYBOARD.load(Relaxed);
            for v in &mut state.values[3..] {
                if *v >= 0 {
                    *v &= 255;
                }
            }
        }
        if mask & 8 != 0 {
            state.seconds = remaining;
            state.total = total;
        }
        if mask & 16 != 0 {
            state.water = self.water;
        }
        if self.free.enabled {
            self.free.render(g, open, &state, music);
            return done;
        }
        if self
            .panel
            .as_ref()
            .is_some_and(|(_, s, _)| s.w != sx || s.h != sy)
        {
            self.panel = None;
        }
        if self.panel.is_none() {
            let (Some(sprite), Ok(surface)) = (Sprite::new(), Surface::new(sx, sy)) else {
                return done;
            };
            self.panel = Some((sprite, surface, Snapshot::default()));
        }
        let (sprite, surface, previous) = self.panel.as_mut().unwrap();
        if *previous == state
            && unsafe { IsWindowVisible(sprite.0).as_bool() && !IsIconic(sprite.0).as_bool() }
        {
            return done;
        }
        let old = g.scale;
        g.scale = scale;
        g.draw(surface, |g| {
            if self.grid {
                mosaic(g, mask, &state, music)
            } else {
                paint_cards(g, mask, &state)
            }
        });
        g.scale = old;
        g.push(sprite.0, surface, POINT { x, y }, 1.);
        sprite.place(x, y, true);
        *previous = state;
        done
    }
}
fn paint_cards(g: &Gfx, mask: u8, s: &Snapshot) {
    let p = pal();
    let mut y = 0.;
    for i in 0..5 {
        if mask & (1 << i) == 0 {
            continue;
        }
        g.shift(0., y);
        let r = rect(1., 1., 242., 90.);
        let radius = crate::theme::island_radius(44.).clamp(4., 21.);
        let Color(a, b, c, _) = p.panel;
        g.fill(r, radius, Color(a, b, c, 0.94));
        g.fill(r, radius, p.accent.alpha(0.06));
        g.outline(r, radius, 1., p.text.alpha(0.18));
        let bar = |x: f32, w: f32, n: f32| {
            g.fill(rect(x, 70., w, 5.), 2.5, p.text.alpha(0.12));
            if n > 0. {
                g.fill(rect(x, 70., (w * n.min(1.)).max(2.), 5.), 2.5, p.accent);
            }
        };
        match i {
            0 => {
                let [day, d, m, year, h, min] = s.time;
                let days = [
                    "Pazar",
                    "Pazartesi",
                    "Salı",
                    "Çarşamba",
                    "Perşembe",
                    "Cuma",
                    "Cumartesi",
                ];
                g.text(
                    &format!("{h:02}:{min:02}"),
                    &g.big,
                    rect(15., 6., 115., 58.),
                    p.text,
                );
                g.text(
                    days[day as usize],
                    &g.clock,
                    rect(127., 12., 108., 26.),
                    p.accent,
                );
                g.text(
                    &format!("{d:02}.{m:02}.{year}"),
                    &g.middle,
                    rect(127., 38., 108., 22.),
                    p.text,
                );
                bar(17., 210., (h * 60 + min) as f32 / 1440.);
            }
            1 | 2 => {
                let names: &[&str] = if i == 1 {
                    &["CPU", "RAM", "GPU"]
                } else if sensors::HUB.load(Relaxed) {
                    &["Fare", "Klavye"]
                } else {
                    &["Kulaklık", "Klavye"]
                };
                let width = 216. / names.len() as f32;
                for (k, name) in names.iter().enumerate() {
                    let x = 14. + k as f32 * width;
                    let v = s.values[if i == 1 { k } else { k + 3 }];
                    let text = if v < 0 {
                        "—".into()
                    } else if i == 1 && k == 2 {
                        format!("{v}°C")
                    } else {
                        format!("%{v}")
                    };
                    g.text(name, &g.middle, rect(x, 10., width, 23.), p.faint);
                    g.text(&text, &g.clock, rect(x, 31., width, 32.), p.text);
                    bar(x + 6., width - 12., v as f32 / 100.);
                }
            }
            _ => {
                let (title, value, fraction) = if i == 3 {
                    let t = s.seconds;
                    if t == 0 {
                        ("ODAK", "Hazır".into(), 0.)
                    } else {
                        (
                            phase_name(s.total),
                            format!("{:02}:{:02}", t / 60, t % 60),
                            t as f32 / s.total.max(1) as f32,
                        )
                    }
                } else {
                    (
                        "SU · 2 L",
                        format!("{} ml", s.water * 250),
                        s.water as f32 / 8.,
                    )
                };
                g.text(title, &g.middle, rect(12., 16., 72., 38.), p.accent);
                g.text(&value, &g.clock, rect(85., 14., 143., 42.), p.text);
                bar(17., 210., fraction);
            }
        }
        y += STEP;
    }
}

#[test]
fn cards_preview() {
    let g = Gfx::new(1.).unwrap();
    let s = Surface::new(244, 492).unwrap();
    let state = Snapshot {
        time: [5, 1, 1, 2027, 18, 43],
        values: [16, 45, 52, 84, 62],
        total: 1500,
        seconds: 724,
        water: 5,
        ..Default::default()
    };
    crate::theme::apply(&Look::DEFAULT);
    g.draw(&s, |g| paint_cards(g, 31, &state));
    for n in 0..5 {
        assert_ne!(s.pixel(20, n * 100 + 20), Some([0, 0, 0]));
    }
    if let Some(path) = std::env::var_os("ADALAR_CARD_PREVIEW") {
        let mut rgb = Vec::new();
        for y in 0..s.h {
            for x in 0..s.w {
                rgb.extend(s.pixel(x, y).unwrap());
            }
        }
        std::fs::write(path, rgb).unwrap();
    }
}

// 4 sütuna soldan sağa yerleştir. İlk boşluğa sığmayan çiftler sonraki satıra geçer.
fn tiles(mask: u8, mut draw: impl FnMut(u8, f32, f32)) -> (f32, f32) {
    let mut used = 0u32;
    let mut width = 0;
    let mut height = 0;
    for (kind, bit, span) in [
        (1, 1, 2),
        (0, 0, 1),
        (4, 4, 1),
        (5, 5, 2),
        (3, 3, 1),
        (2, 2, 1),
        (8, 6, 1),
        (6, 6, 2),
        (7, 7, 1),
    ] {
        if mask & (1 << bit) == 0 {
            continue;
        }
        let mut k = 0;
        while k % 4 + span > 4 || used & (((1 << span) - 1) << k) != 0 {
            k += 1;
        }
        used |= ((1 << span) - 1) << k;
        width = width.max(k % 4 + span);
        height = height.max(k / 4 + 1);
        draw(kind, (k % 4) as f32 * 160., (k / 4) as f32 * 160.);
    }
    (width as f32 * 160. - 12., height as f32 * 160. - 12.)
}
fn rgb(v: u32) -> Color {
    Color(
        (v >> 16) as f32 / 255.,
        ((v >> 8) & 255) as f32 / 255.,
        (v & 255) as f32 / 255.,
        1.,
    )
}
fn point(x: f32, y: f32, r: f32, t: f32) -> (f32, f32) {
    let (sn, cs) = (std::f32::consts::TAU * t).sin_cos();
    (x + sn * r, y - cs * r)
}
fn arc(g: &Gfx, x: f32, y: f32, r: f32, t: f32, c: Color, ink: Color) {
    g.outline(rect(x - r, y - r, 2. * r, 2. * r), r, 7., ink.alpha(0.17));
    let n = (t.clamp(0., 1.) * 80.).round() as i32;
    for j in 0..n {
        g.line(
            point(x, y, r, j as f32 / 80.),
            point(x, y, r, (j + 1) as f32 / 80.),
            7.,
            c,
        );
    }
}
fn mosaic(g: &Gfx, mask: u8, s: &Snapshot, music: Option<&crate::Music>) {
    tiles(mask, |i, x, y| paint_tile(g, i, x, y, s, music));
}
fn paint_tile(g: &Gfx, i: u8, x: f32, y: f32, s: &Snapshot, music: Option<&crate::Music>) {
    let white = rgb(0xffffff);
    let dark = rgb(0x202130);

    let red = rgb(0xef4549);
    let [day, d, m, yr, h, min] = s.time;
    let month = [
        "Ocak", "Şubat", "Mart", "Nisan", "Mayıs", "Haziran", "Temmuz", "Ağustos", "Eylül", "Ekim",
        "Kasım", "Aralık",
    ][m.saturating_sub(1) as usize];
    let weekday = [
        "Pazar",
        "Pazartesi",
        "Salı",
        "Çarşamba",
        "Perşembe",
        "Cuma",
        "Cumartesi",
    ][day as usize];
    g.shift(x, y);
    let w = if matches!(i, 1 | 5 | 6 | 9..=11) { 308. } else { 148. };
    let bg = match i {
        9=>0x17567b,10=>0x604222,11=>0x234c45,
        0 => 0x176853,
        1 => 0xd5eee6,
        4 => 0x468be9,
        5 | 6 => 0xe9ebf7,
        7 => 0x213867,
        _ => 0x282933,
    };
    let card = rect(1., 1., w - 2., 146.);
    g.fill(card, 30., rgb(bg));
    for j in 0..20 {
        g.clip(rect(0., j as f32 * 7.4, w, 7.5), || {
            g.fill(card, 30., white.alpha((20 - j) as f32 * 0.005))
        });
    }
    let label = |t: &str, x, y, w, c| g.text(t, &g.middle, rect(x, y, w, 20.), c);
    let bold = |t: &str, x, y, w, c| g.text(t, &g.clock, rect(x, y, w, 24.), c);
    match i {
        9..=11=>crate::desk::card(g,i),
        0 => {
            for j in 0..60 {
                let a = j as f32 / 60.;
                g.line(
                    point(74., 74., if j % 5 == 0 { 59. } else { 62. }, a),
                    point(74., 74., 64., a),
                    1.,
                    white.alpha(0.52),
                );
            }
            for j in 1..=12 {
                let (x, y) = point(74., 74., 49., j as f32 / 12.);
                label(&j.to_string(), x - 12., y - 10., 24., white);
            }
            let mins = min as f32 / 60.;
            g.line(
                (74., 74.),
                point(74., 74., 32., (h as f32 + mins) / 12.),
                5.,
                white,
            );
            g.line((74., 74.), point(74., 74., 52., mins), 3., white);
            g.fill(rect(70., 70., 8., 8.), 4., rgb(0xffb12d));
        }
        1 => {
            g.text("Sistem", &g.clock, rect(12., 10., 70., 28.), rgb(0x16654f));
            label("CANLI", 222., 15., 72., rgb(0x377564));
            for (k, title) in ["CPU", "RAM", "GPU"].iter().enumerate() {
                let v = s.values[k];
                let x = 17. + 95. * k as f32;
                let txt = if v < 0 {
                    "—".into()
                } else if k == 2 {
                    format!("{v}°C")
                } else {
                    format!("%{v}")
                };
                label(title, x, 46., 80., dark.alpha(0.7));
                g.scaled_at(x, 66., 1.4, || bold(&txt, 0., 0., 56., dark));
                for n in 0..10 {
                    g.fill(
                        rect(x + 1. + 8. * n as f32, 112., 6., 10.),
                        2.,
                        if v > n * 10 {
                            rgb(0x128264)
                        } else {
                            dark.alpha(0.12)
                        },
                    );
                }
            }
        }
        2 => {
            let idx = if s.values[3] >= 0 { 3 } else { 4 };
            let v = s.values[idx];
            let name = if idx == 4 {
                "Klavye"
            } else if sensors::HUB.load(Relaxed) {
                "Fare"
            } else {
                "Kulaklık"
            };
            arc(g, 74., 56., 38., v as f32 / 100., rgb(0x36df61), white);
            let txt = if v < 0 { "—".into() } else { format!("%{v}") };
            bold(&txt, 34., 44., 80., white);
            if v < 0 {
                label("Pil bilgisi yok", 4., 107., 140., white);
            } else {
                label(name, 4., 97., 140., white);
                if idx == 3 && s.values[4] >= 0 {
                    label(
                        &format!("Klavye  %{}", s.values[4]),
                        4.,
                        116.,
                        140.,
                        white.alpha(0.72),
                    );
                }
            }
        }
        3 => {
            let a = rgb(0xffb12d);
            label(phase_name(s.total), 5., 17., 138., a);
            let t = s.seconds;
            let txt = if t == 0 {
                "Hazır".into()
            } else {
                format!("{:02}:{:02}", t / 60, t % 60)
            };
            g.scaled_at(4., 47., 1.75, || bold(&txt, 0., 0., 80., white));
            g.fill(rect(20., 101., 108., 5.), 2.5, white.alpha(0.18));
            if t > 0 {
                g.fill(
                    rect(20., 101., 108. * t as f32 / s.total.max(1) as f32, 5.),
                    2.5,
                    a,
                );
            }
            label(
                if t == 0 {
                    "25 / 50 dakika"
                } else {
                    "Kalan süre"
                },
                4.,
                113.,
                140.,
                white.alpha(0.7),
            );
        }
        4 => {
            arc(g, 74., 52., 34., s.water as f32 / 8., white, white);
            let txt = format!("{} ml", s.water * 250);
            label(&txt, 32., 42., 84., white);
            label("SU TAKİBİ", 4., 93., 140., white);
            label("2 L ölçek", 4., 112., 140., white.alpha(0.78));
        }
        5 => {
            for n in 0..7 {
                let r = 60. - n as f32 * 5.;
                g.outline(
                    rect(74. - r, 74. - r, r * 2., r * 2.),
                    r,
                    1.,
                    dark.alpha(0.09),
                );
            }
            if let Some(art) = music.and_then(|m| m.art.as_ref()) {
                g.image_round(art, rect(44., 44., 60., 60.), 30.);
            } else {
                g.fill(rect(44., 44., 60., 60.), 30., rgb(0x674dbb));
                g.text("\u{E8D6}", &g.icons, rect(44., 44., 60., 60.), white);
            }
            let (title, artist, status) =
                music.map_or(("Müzik", "Oturum yok", "Beklemede"), |m| {
                    (
                        m.title.as_str(),
                        m.artist.as_str(),
                        if m.playing {
                            "Çalıyor"
                        } else {
                            "Duraklatıldı"
                        },
                    )
                });
            g.clip(rect(143., 17., 150., 112.), || {
                g.text(title, &g.body, rect(148., 22., 142., 28.), dark);
                g.text(
                    artist,
                    &g.tiny,
                    rect(148., 50., 142., 20.),
                    dark.alpha(0.65),
                );
                for n in 0..18 {
                    let v = if music.is_some_and(|m| m.playing) {
                        (n * 17 % 23) as f32 + 4.
                    } else {
                        3.
                    };
                    g.fill(
                        rect(148. + n as f32 * 8., 88. - v / 2., 4., v),
                        2.,
                        rgb(0x7157c1),
                    );
                }
                g.text(
                    status,
                    &g.tiny,
                    rect(148., 106., 142., 22.),
                    dark.alpha(0.7),
                );
            });
        }
        6 => {
            let first = crate::views::weekday(yr as i32, m as i32 - 1, 1);
            let count = crate::views::month_days(yr as i32, m as i32 - 1);
            bold(month, 5., 24., 102., red);
            label(&yr.to_string(), 5., 50., 102., dark);
            bold(&format!("{h:02}:{min:02}"), 5., 87., 102., dark);
            for (j, t) in ["Pt", "Sa", "Ça", "Pe", "Cu", "Ct", "Pz"]
                .iter()
                .enumerate()
            {
                label(t, 108. + 26. * j as f32, 9., 26., dark.alpha(0.55));
            }
            for n in 1..=count {
                let slot = first + n - 1;
                let x = 108. + 26. * (slot % 7) as f32;
                let y = 29. + 17.5 * (slot / 7) as f32;
                let sel = n == d as i32;
                if sel {
                    g.fill(rect(x + 4., y + 1., 18., 18.), 9., red);
                }
                label(&n.to_string(), x, y, 26., if sel { white } else { dark });
            }
        }
        7 => {
            let night = !(6..19).contains(&h);
            for j in 0..37 {
                g.clip(rect(0., j as f32 * 4., 148., 4.), || {
                    g.fill(
                        card,
                        30.,
                        rgb(if night { 0x191939 } else { 0x3374ba })
                            .mix(rgb(if night { 0x50cdad } else { 0xffbf91 }), j as f32 / 31.),
                    )
                });
            }
            g.fill(
                rect(52., 55., 44., 44.),
                22.,
                rgb(if night { 0xbceaff } else { 0xffecad }),
            );
            for k in 0..3 {
                for j in 0..15 {
                    let top = (83 + k * 15 + ((j * 13 + k * 5) % 21)) as f32;
                    g.clip(rect(j as f32 * 10., top, 10., 70.), || {
                        g.fill(card, 30., rgb([0x356d62, 0x164646, 0x0e2d31][k]))
                    });
                }
            }
        }
        _ => {
            bold(weekday, 2., 16., 144., rgb(0xff6866));
            g.scaled_at(2., 38., 3., || bold(&d.to_string(), 0., 0., 48., white));
            label(month, 2., 113., 144., white.alpha(0.8));
        }
    }
    g.outline(card, 30., 1., white.alpha(0.2));
}
#[test]
fn mosaic_preview() {
    let g = Gfx::new(1.).unwrap();
    let s = Surface::new(628, 468).unwrap();
    let state = Snapshot {
        time: [5, 1, 1, 2027, 18, 43],
        values: [16, 45, 52, 84, 62],
        total: 1500,
        seconds: 724,
        water: 5,
        ..Default::default()
    };
    crate::theme::apply(&Look::DEFAULT);
    for mask in 1..=255 {
        let mut slots = [false; 12];
        let (w, h) = tiles(mask, |i, x, y| {
            let pos = (y / 160.) as usize * 4 + (x / 160.) as usize;
            for slot in &mut slots[pos..pos + if matches!(i, 1 | 5 | 6) { 2 } else { 1 }] {
                assert!(!*slot);
                *slot = true;
            }
        });
        assert!(w <= 628. && h <= 468.);
    }
    g.draw(&s, |g| mosaic(g, 255, &state, None));
    if let Some(path) = std::env::var_os("ADALAR_GRID") {
        let mut rgb = Vec::new();
        for y in 0..s.h {
            for x in 0..s.w {
                rgb.extend(s.pixel(x, y).unwrap());
            }
        }
        std::fs::write(path, rgb).unwrap();
    }
}
