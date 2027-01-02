use super::*;
use crate::Event;
const N: usize = 12;
const NAMES: [&str; N] = [
    "Saat", "Sistem", "Piller", "Odak", "Su", "Müzik", "Takvim", "Manzara", "Gün", "Hava", "Not", "İşler",
];
const SCALES: [f32; 9] = [0.78, 1., 1.28, 0.65, 0.88, 1.12, 1.20, 1.40, 1.55];
const ORDER:[u8;9]=[3,0,4,1,5,6,2,7,8];
fn resized(size:u8,delta:i32)->u8{
    let at=ORDER.iter().position(|&v|v==size).unwrap_or(3) as i32;
    ORDER[if delta==0{(at+1)%9}else{(at+delta).clamp(0,8)} as usize]
}
const BAR: i32 = 738;
const GAP: i32 = 10;
#[derive(Clone, Copy, PartialEq, Debug, Default)]
struct Place {
    x: i32,
    y: i32,
    size: u8,
}
#[derive(Clone, Copy, PartialEq, Debug, Default)]
struct Layout {
    mask: u16,
    places: [Place; N],
    w: i32,
    h: i32,
}
fn span(i: usize) -> f32 {
    if matches!(i, 1 | 5 | 6 | 9..=11) {
        308.
    } else {
        148.
    }
}
fn dims(i: usize, size: u8) -> (i32, i32) {
    let s = SCALES[size as usize];
    ((span(i) * s).ceil() as i32, (148. * s).ceil() as i32)
}
fn screen() -> (i32, i32) {
    unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) }
}
impl Layout {
    fn active(&self, i: usize) -> bool {
        self.mask & (1 << i) != 0
    }
    fn bounded(&self, i: usize, mut p: Place) -> Place {
        let (w, h) = dims(i, p.size);
        p.x = p.x.clamp(8, (self.w - w - 8).max(8));
        p.y = p.y.clamp(8, (self.h - h - 194).max(8));
        p
    }
    fn fits(&self, i: usize, p: Place) -> bool {
        let (w, h) = dims(i, p.size);
        self.bounded(i, p) == p
            && (0..N).all(|j| {
                if j == i || !self.active(j) {
                    return true;
                }
                let q = self.places[j];
                let (a, b) = dims(j, q.size);
                p.x + w + GAP <= q.x
                    || q.x + a + GAP <= p.x
                    || p.y + h + GAP <= q.y
                    || q.y + b + GAP <= p.y
            })
    }
    fn nearest(&self, i: usize, p: Place) -> Option<Place> {
        let p = self.bounded(i, p);
        if self.fits(i, p) {
            return Some(p);
        }
        let (w, h) = dims(i, p.size);
        let mut xs = vec![8, p.x, self.w - w - 8];
        let mut ys = vec![8, p.y, self.h - h - 194];
        for (j, q) in self.places.iter().enumerate() {
            if j == i || !self.active(j) {
                continue;
            }
            let (a, b) = dims(j, q.size);
            xs.extend([q.x - w - GAP, q.x + a + GAP, q.x]);
            ys.extend([q.y - h - GAP, q.y + b + GAP, q.y]);
        }
        let mut best = None;
        let mut cost = i64::MAX;
        for x in xs {
            for &y in &ys {
                let d = (x as i64 - p.x as i64).pow(2) + (y as i64 - p.y as i64).pow(2);
                let q = Place { x, y, ..p };
                if d < cost && self.fits(i, q) {
                    best = Some(q);
                    cost = d;
                }
            }
        }
        best
    }
    fn insert(&mut self, i: usize, p: Place) -> bool {
        if let Some(q) = self.nearest(i, p) {
            self.mask |= 1 << i;
            self.places[i] = q;
            true
        } else {
            false
        }
    }
    fn preset(w: i32, h: i32, mask: u8, corner: u8, size: u8) -> Self {
        let mut l = Self {
            w,
            h,
            ..Default::default()
        };
        let (tw, th) = tiles(mask, |_, _, _| {});
        let size = (0..=size)
            .rev()
            .find(|&n| {
                tw * SCALES[n as usize] + 48. <= w as f32
                    && th * SCALES[n as usize] + 220. <= h as f32
            })
            .unwrap_or(0);
        let scale = SCALES[size as usize];
        let left = if corner & 1 == 0 {
            24
        } else {
            w - (tw * scale).ceil() as i32 - 24
        };
        let top = if corner < 2 {
            // Üst şerit için orta bölgeye yaklaşan kartlara pay bırak.
            if tw * scale + 24. > (w as f32 - 724.) / 2. && th * scale + 290. <= h as f32 {
                88
            } else {
                24
            }
        } else {
            h - (th * scale).ceil() as i32 - 200
        };
        tiles(mask, |i, x, y| {
            let p = Place {
                x: left + (x * scale).round() as i32,
                y: top + (y * scale).round() as i32,
                size,
            };
            l.insert(i as usize, p);
        });
        l
    }
    fn encode(&self) -> String {
        let mut s = format!("{} {} {}", self.w, self.h, self.mask);
        for p in self.places {
            s.push_str(&format!(" {} {} {}", p.x, p.y, p.size));
        }
        s
    }
    fn parse(raw: &str) -> Option<Self> {
        let mut it = raw.split_whitespace().map(|v| v.parse::<i32>().ok());
        let mut next = || it.next().flatten();
        let mut l = Self {
            w: next()?,
            h: next()?,
            mask: next()?.try_into().ok()?,
            ..Default::default()
        };
        if !(320..=65536).contains(&l.w) || !(240..=65536).contains(&l.h) || l.mask >= 4096 {
            return None;
        }
        let old=raw.split_whitespace().count()==30 && l.mask<512;
        for p in l.places.iter_mut().take(if old{9}else{N}) {
            *p = Place {
                x: next()?,
                y: next()?,
                size: next()?.try_into().ok()?,
            };
            if p.size >= SCALES.len() as u8 || !(0..=65536).contains(&p.x) || !(0..=65536).contains(&p.y) {
                return None;
            }
        }
        Some(l)
    }
    fn adapt(&mut self, w: i32, h: i32) {
        if (self.w, self.h) == (w, h) {
            return;
        }
        let old = *self;
        *self = Self {
            w,
            h,
            ..Default::default()
        };
        for (i, q) in old.places.iter().enumerate() {
            if old.active(i) {
                let mut p = Place {
                    x: (q.x as f32 * w as f32 / old.w as f32) as i32,
                    y: (q.y as f32 * h as f32 / old.h as f32) as i32,
                    ..*q
                };
                while !self.insert(i, p) && p.size != ORDER[0] {
                    p.size = resized(p.size,-1);
                }
            }
        }
    }
    fn snap(&self, i: usize, p: Place) -> Place {
        let p = self.bounded(i, p);
        let (w, h) = dims(i, p.size);
        let (mut dx, mut dy) = (13i32, 13i32);
        let mut consider = |x: i32, y: i32| {
            if (p.x - x).abs() < dx.abs() {
                dx = x - p.x
            }
            if (p.y - y).abs() < dy.abs() {
                dy = y - p.y
            }
        };
        consider(24, 24);
        consider(self.w - w - 24, self.h - h - 200);
        for (j, q) in self.places.iter().enumerate() {
            if j == i || !self.active(j) {
                continue;
            }
            let (a, b) = dims(j, q.size);
            consider(q.x, q.y);
            consider(q.x + a - w, q.y + b - h);
            consider(q.x + a + 12, q.y + b + 12);
            consider(q.x - w - 12, q.y - h - 12);
        }
        self.bounded(
            i,
            Place {
                x: p.x + if dx == 13 { 0 } else { dx },
                y: p.y + if dy == 13 { 0 } else { dy },
                ..p
            },
        )
    }
}
struct Tile {
    win: Sprite,
    surface: Surface,
    prev: Option<Snapshot>,
}
struct Drag {
    index: usize,
    x: i32,
    y: i32,
}
#[derive(Default)]
pub(super) struct Free {
    pub(super) slot:u8,
    layout: Layout,
    backup: Option<(Layout, bool)>,
    pub(super) enabled: bool,
    bar: Option<Tile>,
    cards: [Option<Tile>; N],
    drag: Option<Drag>,
    warning: bool,
}
impl Tile {
    fn new(w: i32, h: i32, edit: bool) -> Option<Self> {
        let win = if edit {
            unsafe {
                Sprite(
                    CreateWindowExW(
                        WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                        w!("Ada"),
                        w!(""),
                        WS_POPUP,
                        0,
                        0,
                        1,
                        1,
                        None,
                        None,
                        None,
                        None,
                    )
                    .ok()?,
                    std::cell::Cell::new(None),
                )
            }
        } else {
            Sprite::new()?
        };
        Some(Self {
            win,
            surface: Surface::new(w, h).ok()?,
            prev: None,
        })
    }
    fn place(&self, x: i32, y: i32, edit: bool) {
        if edit {
            unsafe {
                let _ = SetWindowPos(
                    self.win.0,
                    Some(HWND_TOPMOST),
                    x,
                    y,
                    0,
                    0,
                    SWP_NOACTIVATE | SWP_NOSIZE | SWP_SHOWWINDOW,
                );
            }
        } else {
            self.win.place(x, y, true)
        }
    }
}
impl Free {
    fn slot_name(slot:u8)->windows::core::PCWSTR{
        match slot{1=>w!("FreeWork"),2=>w!("FreeRest"),_=>w!("FreeCards")}
    }
    pub(super) fn select(&mut self,n:u8){
        if n>2 || self.editing(){return}
        self.slot=n;
        self.layout=shell::read_setting(shell::SETTINGS,Self::slot_name(n)).and_then(|s|Layout::parse(&s)).unwrap_or_default();
        shell::write_setting(shell::SETTINGS,w!("FreeSlot"),&n.to_string());
    }
    pub(super) fn load() -> Self {
        let slot=shell::read_setting(shell::SETTINGS,w!("FreeSlot")).and_then(|s|s.parse::<u8>().ok()).unwrap_or(0).min(2);
        let saved=shell::read_setting(shell::SETTINGS,Self::slot_name(slot)).and_then(|s|Layout::parse(&s));
        Self {
            slot,
            layout: saved.unwrap_or_default(),
            ..Default::default()
        }
    }
    pub(super) fn editing(&self) -> bool {
        self.backup.is_some()
    }
    pub(super) fn clear(&mut self) {
        self.cards = Default::default();
        self.bar = None;
        self.drag = None;
    }
    pub(super) fn prepare(&mut self, mask: u8, corner: u8, size: u8, edit: bool) {
        let (w, h) = screen();
        if edit && !self.editing() {
            self.backup = Some((self.layout, self.enabled));
        }
        if self.layout.w == 0 {
            self.layout = Layout::preset(w, h, mask, corner, size);
        }
        self.layout.adapt(w, h);
        self.enabled = true;
        self.warning = false;
        self.clear();
    }
    pub(super) fn finish(&mut self, save: bool) {
        if let Some((old, enabled)) = self.backup.take() {
            if save {
                shell::write_setting(shell::SETTINGS, Self::slot_name(self.slot), &self.layout.encode());
            } else {
                self.layout = old;
                self.enabled = enabled;
            }
        }
        self.clear();
    }
    fn toolbar(&mut self, g: &mut Gfx) {
        let w = self.layout.w;
        let h = self.layout.h;
        let scale = ((w - 16) as f32 / BAR as f32).min(1.);
        let width = (BAR as f32 * scale).ceil() as i32;
        let height = (88. * scale).ceil() as i32;
        if self.bar.is_some() {
            return;
        }
        let Some(tile) = Tile::new(width, height, true) else {
            return;
        };
        let old = g.scale;
        g.scale = scale;
        g.draw(&tile.surface, |g| {
            let white = rgb(0xfafafa);
            g.fill(rect(1., 1., 736., 86.), 22., rgb(0x20212b));
            g.outline(rect(1., 1., 736., 86.), 22., 1., white.alpha(0.22));
            g.text(
                if self.warning {
                    "Yer yok · Kartları küçültüp tekrar dene"
                } else {
                    "Sürükle   ·   Tekerlekle boyutlandır   ·   − ile kaldır"
                },
                &g.middle,
                rect(8., 6., 422., 34.),
                white,
            );
            for (k, t) in ["Sıfırla", "Vazgeç", "Bitti"].iter().enumerate() {
                let x = 434. + k as f32 * 98.;
                g.fill(
                    rect(x, 9., 92., 28.),
                    14.,
                    if k == 2 {
                        rgb(0x237afa)
                    } else {
                        white.alpha(0.1)
                    },
                );
                g.text(t, &g.middle, rect(x, 9., 92., 28.), white);
            }
            for (i, t) in NAMES.iter().enumerate() {
                let x = 10. + i as f32 * 60.;
                let on = self.layout.active(i);
                g.fill(
                    rect(x, 46., 56., 30.),
                    11.,
                    if on { rgb(0x344e77) } else { white.alpha(0.07) },
                );
                g.text(
                    &format!("{} {t}", if on { "✓" } else { "+" }),
                    &g.middle,
                    rect(x, 46., 56., 30.),
                    white,
                );
            }
        });
        g.scale = old;
        let x = (w - width) / 2;
        let y = h - 186;
        g.push(tile.win.0, &tile.surface, POINT { x, y }, 1.);
        tile.place(x, y, true);
        self.bar = Some(tile);
    }

    pub(super) fn render(
        &mut self,
        g: &mut Gfx,
        open: &[AppWindow],
        state: &Snapshot,
        music: Option<&crate::Music>,
    ) {
        let [w, h] = state.screen;
        if (w, h) != (self.layout.w, self.layout.h) {
            self.clear();
            self.layout.adapt(w, h);
        }
        let edit = self.editing();
        if edit
            && self.drag.is_some()
            && unsafe {
                windows::Win32::UI::Input::KeyboardAndMouse::GetCapture()
                    != self.cards[self.drag.as_ref().unwrap().index]
                        .as_ref()
                        .map_or(HWND::default(), |t| t.win.0)
            }
        {
            self.motion(true);
        }
        if edit {
            self.toolbar(g);
        }
        for i in 0..N {
            let p = self.layout.places[i];
            let (sx, sy) = dims(i, p.size);
            let bounds = RECT {
                left: p.x,
                top: p.y,
                right: p.x + sx,
                bottom: p.y + sy,
            };
            if self.drag.as_ref().is_some_and(|d| d.index == i) {
                continue;
            }
            let slot = &mut self.cards[i];
            if !self.layout.active(i)
                || (!edit
                    && covered(
                        bounds,
                        open.iter()
                            .filter(|a| unsafe { !IsIconic(a.hwnd).as_bool() })
                            .map(|a| shell::window_rect(a.hwnd)),
                    ))
            {
                *slot = None;
                continue;
            }
            if slot.is_none() {
                *slot = Tile::new(sx, sy, edit);
            }
            let Some(tile) = slot else { continue };
            let mut key = Snapshot {
                style: state.style,
                ..Default::default()
            };
            match i {
                0 | 6 | 7 | 8 => key.time = state.time,
                1 => key.values[..3].copy_from_slice(&state.values[..3]),
                2 => key.values[3..].copy_from_slice(&state.values[3..]),
                3 => {
                    key.seconds = state.seconds;
                    key.total = state.total;
                }
                4 => key.water = state.water,
                5 => key.media = state.media,
                9..=11=>key.revision=crate::desk::revision(),
                _ => {}
            }
            if tile.prev.as_ref() == Some(&key)
                && unsafe {
                    IsWindowVisible(tile.win.0).as_bool() && !IsIconic(tile.win.0).as_bool()
                }
            {
                continue;
            }
            let old = g.scale;
            g.scale = SCALES[p.size as usize];
            g.draw(&tile.surface, |g| {
                paint_tile(g, i as u8, 0., 0., state, music);
                if edit {
                    let w = span(i);
                    let white = rgb(0xffffff);
                    g.outline(rect(2., 2., w - 4., 144.), 29., 2., white.alpha(0.85));
                    g.fill(rect(1., 1., 26., 26.), 13., rgb(0x343640));
                    g.line((9., 14.), (19., 14.), 2., white);
                    g.fill(rect(w - 31., 119., 30., 26.), 13., rgb(0x343640));
                    g.text(
                        &format!("{}",ORDER.iter().position(|&v|v==p.size).unwrap_or(3)+1),
                        &g.middle,
                        rect(w - 31., 119., 30., 26.),
                        white,
                    );
                }
            });
            g.scale = old;
            g.push(tile.win.0, &tile.surface, POINT { x: p.x, y: p.y }, 1.);
            tile.place(p.x, p.y, edit);
            tile.prev = Some(key);
        }
    }
    pub(super) fn reveal_focus(&mut self) {
        if self.enabled && !self.layout.active(3) && !self.editing(){self.toggle(3);}
    }
    fn toggle(&mut self, i: usize) {
        self.drag = None;
        self.warning = false;
        if self.layout.active(i) {
            self.layout.mask &= !(1 << i);
            self.cards[i] = None;
        } else {
            let mut p = self.layout.places[i];
            if p.x == 0 {
                p = Place {
                    x: 24,
                    y: 24,
                    size: 1,
                };
            }
            if !self.layout.insert(i, p) {
                p.size = 0;
                self.warning = !self.layout.insert(i, p);
            }
        }
        self.bar = None;
    }
    fn resize(&mut self, i: usize, delta: i32) {
        self.drag = None;
        let mut p = self.layout.places[i];
        p.size = resized(p.size,delta);
        self.warning = !self.layout.insert(i, p);
        self.bar = None;
        self.cards[i] = None;
    }
    fn motion(&mut self, release: bool) {
        let pointer = crate::cursor();
        self.move_to(pointer, release);
    }
    fn move_to(&mut self, pointer: POINT, release: bool) {
        let Some(d) = &self.drag else { return };
        let i = d.index;
        let old = self.layout.places[i];
        let mut p = self.layout.snap(
            i,
            Place {
                x: pointer.x - d.x,
                y: pointer.y - d.y,
                ..old
            },
        );
        if release {
            // Eş boyutlu iki kartın merkezi çakışınca yerlerini değiştir.
            for j in 0..N {
                let q = self.layout.places[j];
                if i != j
                    && self.layout.active(j)
                    && dims(i, p.size) == dims(j, q.size)
                    && (q.x - p.x).abs() < 42
                    && (q.y - p.y).abs() < 42
                {
                    self.layout.places[j] = old;
                    self.cards[j] = None;
                    p = q;
                    break;
                }
            }
            p = self.layout.nearest(i, p).unwrap_or(old);
            self.layout.places[i] = p;
            self.drag = None;
        }
        if let Some(tile) = &self.cards[i] {
            tile.place(p.x, p.y, true);
        }
    }
}
impl Board {
    pub fn cancel_edit(&mut self) {
        self.free.finish(false);
    }
    pub fn editing(&self) -> bool {
        self.free.editing()
    }
    pub fn edit(&mut self) {
        self.panel = None;
        self.free.prepare(self.mask, self.corner, self.size, true);
    }
    pub fn editor_event(&mut self, e: &Event) -> bool {
        if !self.editing() {
            return false;
        }
        let f = &mut self.free;
        let h = match *e {
            Event::Click(h, ..)
            | Event::Menu(h, ..)
            | Event::Down(h, ..)
            | Event::Double(h, ..)
            | Event::Move(h, ..)
            | Event::Wheel(h, ..)
            | Event::Leave(h) => h,
            _ => return false,
        };
        if f.bar.as_ref().is_some_and(|b| b.win.0 == h) {
            if let Event::Click(_, x, y) = *e {
                let scale = ((f.layout.w - 16) as f32 / BAR as f32).min(1.);
                let (x, y) = (x as f32 / scale, y as f32 / scale);
                if (46.0..76.).contains(&y) && x >= 10. {
                    let n = ((x - 10.) / 60.) as usize;
                    if n < N && (x - 10.) % 60. < 56. {
                        f.toggle(n);
                    }
                } else if (9.0..37.).contains(&y) && x >= 434. && (x - 434.) % 98. < 92. {
                    match ((x - 434.) / 98.) as u8 {
                        0 => {
                            f.layout = Layout::preset(f.layout.w, f.layout.h, 255, 1, 1);
                            f.clear();
                            f.warning = false;
                        }
                        1 => f.finish(false),
                        2 => {
                            f.finish(true);
                            self.save();
                        }
                        _ => {}
                    }
                }
            }
            return true;
        }
        let Some(i) = f
            .cards
            .iter()
            .position(|c| c.as_ref().is_some_and(|t| t.win.0 == h))
        else {
            return false;
        };
        let p = f.layout.places[i];
        let scale = SCALES[p.size as usize];
        match *e {
            Event::Down(_, x, y) | Event::Double(_, x, y) => {
                let (a, b) = (x as f32 / scale, y as f32 / scale);
                if (a - 14.).hypot(b - 14.) <= 14. {
                    f.toggle(i);
                } else if a >= span(i) - 32. && b >= 118. {
                    f.resize(i, 0);
                } else {
                    f.drag = Some(Drag { index: i, x, y });
                }
            }
            Event::Move(..) if f.drag.is_some() => f.motion(false),
            Event::Click(..) => f.motion(true),
            Event::Menu(..) => f.resize(i, 0),
            Event::Wheel(_, n) => f.resize(i, if n > 0. { 1 } else { -1 }),
            _ => {}
        }
        true
    }
}
#[test]
fn free_positions() {
    for pair in ORDER.windows(2){
        assert!(dims(1,pair[0]).0<dims(1,pair[1]).0);
        assert_eq!(resized(pair[1],-1),pair[0]);
        assert_eq!(resized(pair[0],1),pair[1]);
    }
    for (w, h) in [(1280, 720), (1920, 1080), (1024, 768), (2560, 1440)] {
        let mut l = Layout::preset(w, h, 255, 1, 1);
        assert_eq!(l.mask, 511);
        assert_eq!(Some(l), Layout::parse(&l.encode()));
        for i in 0..9 {
            assert!(l.fits(i, l.places[i]));
        }
        l.adapt(1366, 768);
        for i in 0..N {
            if l.active(i) {
                assert!(l.fits(i, l.places[i]));
            }
        }
    }
    let mut old=Layout::preset(1920,1080,255,1,1);
    let text=old.encode().split_whitespace().take(30).collect::<Vec<_>>().join(" ");
    assert_eq!(Layout::parse(&text),Some(old));
    old.mask|=1<<11;
    assert_eq!(Layout::parse(&old.encode()),Some(old));
    assert!(Layout::parse("1 2 99999").is_none());
}

#[test]
fn editor_windows() {
    let Some(path) = std::env::var_os("ADALAR_EDITOR_PREVIEW") else {
        return;
    };
    unsafe {
        let class = WNDCLASSW {
            style: CS_DBLCLKS,
            lpfnWndProc: Some(crate::window_proc),
            hInstance: crate::GetModuleHandleW(None).unwrap().into(),
            lpszClassName: w!("Ada"),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap(),
            ..Default::default()
        };
        assert_ne!(RegisterClassW(&class), 0);
    }
    let mut g = Gfx::new(1.).unwrap();
    let mut b = Board::default();
    b.free = Free::default();
    b.mask = 255;
    b.size = 1;
    b.edit();
    let tick = |b: &mut Board, g: &mut Gfx| {
        b.tick(g, &[], &Look::DEFAULT, false, None);
    };
    tick(&mut b, &mut g);
    let tile = b.free.bar.as_ref().unwrap();
    let s = &tile.surface;
    let mut rgb = Vec::new();
    for y in 0..s.h {
        for x in 0..s.w {
            rgb.extend(s.pixel(x, y).unwrap());
        }
    }
    std::fs::write(path, rgb).unwrap();
    assert_eq!(b.free.cards.iter().flatten().count(), 9);
    let tile = b.free.cards[0].as_ref().unwrap();
    assert!(unsafe { IsWindowVisible(tile.win.0).as_bool() });
    let win = tile.win.0;
    let before = b.free.layout.places[0];
    let target = b.free.layout.places[4];
    assert!(b.editor_event(&Event::Down(win, 40, 40)));
    b.free.move_to(
        POINT {
            x: target.x + 40,
            y: target.y + 40,
        },
        true,
    );
    assert_eq!(b.free.layout.places[0], target);
    assert_eq!(b.free.layout.places[4], before);
    assert!(b.editor_event(&Event::Menu(win, 60, 60)));
    tick(&mut b, &mut g);
    assert_ne!(b.free.layout.places[0].size, before.size);
    let h = b.free.cards[0].as_ref().unwrap().win.0;
    let scale = SCALES[b.free.layout.places[0].size as usize];
    let d = (scale * 14.) as i32;
    assert!(b.editor_event(&Event::Down(h, d, d)));
    tick(&mut b, &mut g);
    assert!(!b.free.layout.active(0));
    let toolbar = b.free.bar.as_ref().unwrap().win.0;
    assert!(b.editor_event(&Event::Click(toolbar, 38, 60)));
    assert!(b.free.layout.active(0));
    tick(&mut b, &mut g);
    let toolbar = b.free.bar.as_ref().unwrap().win.0;
    assert!(b.editor_event(&Event::Click(toolbar, 570, 22)));
    assert!(!b.editing() && !b.free.enabled);
}
