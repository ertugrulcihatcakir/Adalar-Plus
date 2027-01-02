//! Alt + Boşluk: dosya, uygulama, hesap, para ve pano tek kutuda.
use crate::calc::{self, Line};
use crate::clip;
use crate::gfx::*;
use crate::index::{self, Answer, Hit};
use crate::motion::Spring;
use crate::rates;
use crate::shell;
use crate::start::fold;
use crate::theme::*;
use crate::views::*;
use std::collections::HashMap;
use std::sync::mpsc::{channel, Sender};
use std::sync::Mutex;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL};
use windows::Win32::System::Com::*;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, PostMessageW};

const WIDTH: f32 = 680.0;
const INPUT: f32 = 58.0;
const CHIPS: f32 = 38.0;
const TOP: f32 = INPUT + CHIPS + 4.0;
const VIEW: f32 = 8.0 * ROW + 2.0 * HEAD;
const ROW: f32 = 46.0;
const HEAD: f32 = 28.0;
const FOOT: f32 = 32.0;
const CLIPS: usize = index::KINDS.len(); // "Pano" süzgeci

enum Ask {
    Folder(isize),
    Search(u64, String, usize),
}

static FOLDER: Mutex<Option<String>> = Mutex::new(None);
static ANSWER: Mutex<Option<(u64, Answer)>> = Mutex::new(None);

pub struct AppHit {
    pub name: String,
    pub id: String,
    pub icon: Option<ID2D1Bitmap>,
}

enum Row {
    Head(String, bool), // sağında "Temizle" var mı
    Say(&'static str),
    Sum(Line),
    App(usize),
    File(Hit),
    Clip(String),
}

impl Row {
    fn height(&self) -> f32 {
        if matches!(self, Row::Head(..)) { HEAD } else { ROW }
    }
    fn live(&self) -> bool {
        !matches!(self, Row::Head(..) | Row::Say(_))
    }
}

#[derive(PartialEq, Clone, Copy)]
enum Over {
    Chip(usize),
    Row(usize),
    Clear,
}

pub struct Find {
    query: String,
    kind: usize,
    rows: Vec<Row>,
    apps: Vec<AppHit>,
    answer: Answer,
    folder: Option<String>,
    selected: usize,
    moved_by_hand: bool,
    hover: Option<Over>,
    glow: Spring,
    scroll: Spring,
    turn: u64,
    waiting: bool,
    jobs: std::sync::OnceLock<Sender<Ask>>,
    target: (HWND,u32),
    icons: HashMap<String, Option<ID2D1Bitmap>>,
}

impl Find {
    fn jobs(&self)->&Sender<Ask>{
        self.jobs.get_or_init(||Self::worker(self.target.0,self.target.1))
    }
    fn worker(target: HWND, message:u32)->Sender<Ask>{
        let (jobs, inbox) = channel();
        let target = target.0 as isize;
        let _ = std::thread::Builder::new().stack_size(512 * 1024).spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            }
            while let Ok(ask) = inbox.recv() {
                let mut last = None;
                // Hızlı yazınca yalnız son hali aransın
                for a in std::iter::once(ask).chain(inbox.try_iter()) {
                    match a {
                        Ask::Folder(h) => {
                            *FOLDER.lock().unwrap() = folder_of(HWND(h as _));
                            index::warm();
                        }
                        search => last = Some(search),
                    }
                }
                if let Some(Ask::Search(turn, text, kind)) = last {
                    let here = FOLDER.lock().unwrap().clone();
                    let answer = index::search(&text, kind, here.as_deref(), midnight());
                    *ANSWER.lock().unwrap() = Some((turn, answer));
                }
                unsafe {
                    let _ = PostMessageW(Some(HWND(target as _)), message, WPARAM(0), LPARAM(0));
                }
            }
        });
        jobs
    }
    pub fn new(target: HWND, message: u32) -> Find {
        Find {
            query: String::new(),
            kind: 0,
            rows: vec![],
            apps: vec![],
            answer: Answer::default(),
            folder: None,
            selected: 0,
            moved_by_hand: false,
            hover: None,
            glow: Spring::new(0.0, 500.0, 0.0),
            scroll: Spring::new(0.0, 340.0, 0.0),
            turn: 0,
            waiting: false,
            jobs:Default::default(),
            target:(target,message),
            icons: HashMap::new(),
        }
    }

    /// `before`: arama açılmadan önce öndeki pencere.
    pub fn open(&mut self, before: HWND, query: String) {
        (self.query, self.kind, self.folder) = (query, 0, None);
        self.answer = Answer::default();
        *FOLDER.lock().unwrap() = None;
        let _ = self.jobs().send(Ask::Folder(before.0 as isize));
        self.changed();
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    pub fn set_apps(&mut self, apps: Vec<AppHit>) {
        self.apps = apps;
        self.arrange();
    }

    /// Arka plandan sonuç geldi.
    pub fn receive(&mut self) {
        self.folder = FOLDER.lock().unwrap().clone();
        let mut fresh = ANSWER.lock().unwrap();
        if let Some((_, a)) = fresh.take_if(|a| a.0 == self.turn) {
            self.answer = a;
            self.waiting = false;
        }
        drop(fresh);
        self.arrange();
    }

    fn changed(&mut self) {
        self.turn += 1;
        self.waiting = false;
        self.moved_by_hand = false;
        self.scroll.to = 0.0;
        if self.query.trim().is_empty() || self.kind == CLIPS {
            self.answer = Answer { ready: true, ..Default::default() };
        } else {
            self.waiting = true;
            let _ = self.jobs().send(Ask::Search(self.turn, self.query.clone(), self.kind));
        }
        self.arrange();
    }

    pub fn arrange(&mut self) {
        let mut rows = vec![];
        let query = fold(self.query.trim());
        if self.kind == CLIPS || query.is_empty() {
            let count = if self.kind == CLIPS { usize::MAX } else { 6 };
            let clips: Vec<String> = clip::history().into_iter().filter(|c| query.is_empty() || fold(c).contains(&query)).take(count).collect();
            if !clips.is_empty() {
                rows.push(Row::Head("Son kopyaladıkların".into(), true));
                rows.extend(clips.into_iter().map(Row::Clip));
            } else {
                rows.push(Row::Say(match (self.kind == CLIPS, query.is_empty()) {
                    (true, false) => "Kopyaladıkların arasında yok.",
                    (true, true) => "Henüz bir şey kopyalamadın.",
                    _ => "Dosya adı, uygulama, 3x5 ya da 100 dolar yaz.",
                }));
            }
        } else {
            if self.kind == 0 {
                let t = rates::table();
                for mut line in calc::solve(&self.query, &t.rates) {
                    if line.note.starts_with("Merkez") {
                        line.note = format!("{} · {}", line.note, t.day);
                    }
                    rows.push(Row::Sum(line));
                }
                rows.extend((0..self.apps.len()).map(Row::App));
            }
            let a = &self.answer;
            if let (Some(f), false) = (&self.folder, a.here.is_empty()) {
                let name = f.trim_end_matches('\\').rsplit('\\').next().unwrap_or(f);
                rows.push(Row::Head(format!("Açık klasörde: {name}"), false));
                rows.extend(a.here.iter().cloned().map(Row::File));
            }
            let rest: Vec<Row> = a.all.iter().filter(|h| !a.here.iter().any(|o| o.path == h.path)).cloned().map(Row::File).collect();
            if !rest.is_empty() {
                rows.push(Row::Head(if a.here.is_empty() { "Dosyalar" } else { "Her yerde" }.into(), false));
                rows.extend(rest);
            }
            if !a.ready {
                rows.push(Row::Say("Diskler ilk kez taranıyor, birazdan hepsi burada."));
            } else if rows.is_empty() && !self.waiting {
                rows.push(Row::Say("Bu adda bir şey bulamadım."));
            }
        }
        self.rows = rows;
        if !self.moved_by_hand || !self.rows.get(self.selected).is_some_and(Row::live) {
            self.selected = self.rows.iter().position(Row::live).unwrap_or(0);
        }
        self.scroll.to = self.scroll.to.min(self.limit());
        if !matches!(self.hover, Some(Over::Chip(_))) {
            self.hover = None;
        }
    }

    fn height(&self) -> f32 {
        self.rows.iter().map(Row::height).sum()
    }

    fn shown(&self) -> f32 {
        self.height().min(VIEW)
    }

    fn limit(&self) -> f32 {
        (self.height() - VIEW).max(0.0)
    }

    fn chip(&self, i: usize) -> D2D_RECT_F {
        rect(16.0 + i as f32 * 92.0, INPUT + 3.0, 88.0, 28.0)
    }

    fn at(&self, x: f32, y: f32) -> Option<Over> {
        if (INPUT..INPUT + CHIPS).contains(&y) {
            return (0..=CLIPS).find(|i| (self.chip(*i).left..self.chip(*i).right).contains(&x)).map(Over::Chip);
        }
        if y < TOP || y >= TOP + self.shown() || !(8.0..WIDTH - 8.0).contains(&x) {
            return None;
        }
        let mut top = TOP - self.scroll.x;
        for (i, r) in self.rows.iter().enumerate() {
            if y < top + r.height() {
                return match r {
                    Row::Head(_, true) if x > WIDTH - 90.0 => Some(Over::Clear),
                    r => r.live().then_some(Over::Row(i)),
                };
            }
            top += r.height();
        }
        None
    }

    fn run(&self, i: usize, other: bool) -> Option<Act> {
        Some(match self.rows.get(i)? {
            Row::Sum(l) => Act::Copy(l.copy.clone()),
            Row::App(n) => Act::App(self.apps.get(*n)?.id.clone()),
            Row::File(h) if other => Act::Locate(h.path.clone()),
            Row::File(h) => Act::OpenFile(h.path.clone()),
            Row::Clip(s) if other => Act::Copy(s.clone()),
            Row::Clip(s) => Act::Paste(s.clone()),
            _ => return None,
        })
    }

    pub fn typed(&mut self, c: char) {
        if edit(&mut self.query, c) {
            self.changed();
        }
    }

    pub fn key(&mut self, k: VIRTUAL_KEY) -> Option<Act> {
        let ctrl = unsafe { GetAsyncKeyState(VK_CONTROL.0 as i32) } < 0;
        match k {
            VK_RETURN => return self.run(self.selected, ctrl),
            VK_TAB => {
                let back = unsafe { GetAsyncKeyState(VK_SHIFT.0 as i32) } < 0;
                self.kind = (self.kind + if back { CLIPS } else { 1 }) % (CLIPS + 1);
                self.changed();
            }
            VK_DELETE => {
                if let Some(Row::Clip(s)) = self.rows.get(self.selected) {
                    clip::forget(s);
                    self.arrange();
                }
            }
            VK_DOWN | VK_UP | VK_NEXT | VK_PRIOR => {
                let live: Vec<usize> = (0..self.rows.len()).filter(|i| self.rows[*i].live()).collect();
                let now = live.iter().position(|i| *i == self.selected).unwrap_or(0);
                let to = match k {
                    VK_DOWN => now + 1,
                    VK_UP => now.saturating_sub(1),
                    VK_NEXT => now + 7,
                    _ => now.saturating_sub(7),
                };
                self.selected = *live.get(to.min(live.len().saturating_sub(1)))?;
                self.moved_by_hand = true;
                let top: f32 = self.rows[..self.selected].iter().map(Row::height).sum();
                let low = (top + ROW - VIEW).max(0.0);
                self.scroll.to = self.scroll.to.clamp(low, (top - HEAD).max(low)).min(self.limit());
            }
            _ => {}
        }
        None
    }

    fn icon(&mut self, g: &Gfx, h: &Hit) -> Option<ID2D1Bitmap> {
        let end = if h.folder { "\\" } else { h.path.rsplit('\\').next().and_then(|n| n.rsplit_once('.')).map_or("", |e| e.1) };
        let end = end.to_lowercase();
        self.icons.entry(end).or_insert_with_key(|end| type_icon(end).and_then(|p| g.bitmap(&p, 32, 32))).clone()
    }
}

/// Yazılan harfi arama kutusuna işler. Yazı değiştiyse true.
pub fn edit(query: &mut String, c: char) -> bool {
    match c {
        '\u{8}' => {
            query.pop();
        }
        '\u{7F}' => query.clear(),
        '\u{16}' => {
            let text = clip::current().unwrap_or_default();
            query.extend(text.lines().next().unwrap_or("").chars().filter(|c| !c.is_control()).take(120));
        }
        c if c.is_control() => return false,
        c if query.chars().count() < 120 => query.push(c),
        _ => return false,
    }
    true
}

/// Uzantının simgesi; dosyanın kendisine dokunmaz, uyuyan diski uyandırmaz.
pub fn type_icon(end: &str) -> Option<Vec<u8>> {
    let (name, kind) = if end == "\\" { ("klasör".into(), FILE_ATTRIBUTE_DIRECTORY) } else { (format!("a.{end}"), FILE_ATTRIBUTE_NORMAL) };
    let mut info = SHFILEINFOW::default();
    unsafe {
        let flags = SHGFI_ICON | SHGFI_LARGEICON | SHGFI_USEFILEATTRIBUTES;
        SHGetFileInfoW(&HSTRING::from(name), kind, Some(&mut info), size_of::<SHFILEINFOW>() as u32, flags);
        let pixels = shell::icon_pixels(info.hIcon, 32);
        let _ = DestroyIcon(info.hIcon);
        pixels
    }
}

/// Dosya Gezgini penceresinde açık olan klasör.
fn folder_of(h: HWND) -> Option<String> {
    if shell::class_of(h) != "CabinetWClass" {
        return None;
    }
    unsafe {
        let all: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL).ok()?;
        for i in 0..all.Count().ok()? {
            let Ok(w) = all.Item(&VARIANT::from(i)).and_then(|d| d.cast::<IWebBrowser2>()) else { continue };
            if w.HWND().is_ok_and(|o| o.0 as isize == h.0 as isize) {
                let url = w.LocationURL().ok()?;
                let mut path = [0u16; 2048];
                let mut len = path.len() as u32;
                PathCreateFromUrlW(PCWSTR(url.as_ptr()), PWSTR(path.as_mut_ptr()), &mut len, 0).ok()?;
                return Some(String::from_utf16_lossy(&path[..len as usize])).filter(|p| !p.is_empty());
            }
        }
    }
    None
}

pub fn midnight() -> u32 {
    let t = unsafe { GetLocalTime() };
    index::now() - t.wHour as u32 * 3600 - t.wMinute as u32 * 60 - t.wSecond as u32
}

pub fn size_text(kb: u32) -> String {
    match kb as f32 {
        k if k < 1000.0 => format!("{k:.0} KB"),
        k if k < 1_000_000.0 => format!("{:.1} MB", k / 1024.0).replace('.', ","),
        k => format!("{:.1} GB", k / 1_048_576.0).replace('.', ","),
    }
}

pub fn age(t: u32) -> String {
    let days = |a: u32| (a + 86_399) / 86_400;
    match midnight() {
        m if t >= m => "bugün".into(),
        m if t + 86_400 >= m => "dün".into(),
        m => match days(m - t) {
            d if d < 60 => format!("{d} gün önce"),
            d if d < 730 => format!("{} ay önce", d / 30),
            d => format!("{} yıl önce", d / 365),
        },
    }
}

/// Uzun yolun ortasını kısaltır; baş ve son daha çok şey söyler.
pub fn short(path: &str) -> String {
    let parts: Vec<&str> = path.split('\\').collect();
    if path.chars().count() < 72 || parts.len() < 5 {
        return path.replace('\\', " › ");
    }
    format!("{} › {} › … › {}", parts[0], parts[1], parts[parts.len() - 2..].join(" › "))
}

impl View for Find {
    fn size(&self) -> (f32, f32) {
        (WIDTH, TOP + VIEW + FOOT)
    }

    fn moved(&mut self, x: f32, y: f32) -> bool {
        let now = self.at(x, y);
        if now == self.hover {
            return false;
        }
        self.hover = now;
        self.glow.jump(0.0);
        self.glow.to = 1.0;
        true
    }

    fn left(&mut self) -> bool {
        self.hover.take().is_some()
    }

    fn step(&mut self, dt: f32) -> bool {
        self.glow.step(dt);
        self.scroll.step(dt);
        self.glow.moving() || self.scroll.moving()
    }

    fn wheel(&mut self, notches: f32) -> bool {
        self.scroll.to = (self.scroll.to - notches * ROW * 2.0).clamp(0.0, self.limit());
        true
    }

    fn click(&mut self, x: f32, y: f32) -> Option<Act> {
        match self.at(x, y)? {
            Over::Chip(i) => {
                self.kind = i;
                self.changed();
                None
            }
            Over::Clear => {
                clip::clear();
                self.arrange();
                None
            }
            Over::Row(i) => self.run(i, unsafe { GetAsyncKeyState(VK_CONTROL.0 as i32) } < 0),
        }
    }

    fn right(&mut self, x: f32, y: f32) -> Option<Act> {
        match self.at(x, y)? {
            Over::Row(i) => self.run(i, true),
            _ => None,
        }
    }

    fn paint(&mut self, g: &Gfx) {
        let p = pal();
        let view = self.shown();
        g.panel(rect(0.0, 0.0, WIDTH, TOP + view + FOOT), 22.0);
        g.text("\u{E721}", &g.icons, rect(16.0, 0.0, 28.0, INPUT), p.accent);
        let field = rect(54.0, 0.0, WIDTH - 80.0, INPUT - 1.0);
        let mut caret = field.left;
        if self.query.is_empty() {
            g.text("Ne arıyorsun?", &g.search, rect(60.0, 0.0, 400.0, INPUT - 1.0), p.text.alpha(0.38));
        } else {
            g.text(&self.query, &g.search, field, p.text);
            let width = |s: &str| g.layout(s, &g.search, INPUT).map_or(0.0, |l| l.1);
            caret += width(&format!("{}|", self.query)) - width("|") + 1.0;
        }
        g.fill(rect(caret.min(WIDTH - 24.0), 20.0, 1.5, 18.0), 0.7, p.accent);

        let glow = self.glow.x;
        for i in 0..=CLIPS {
            let r = self.chip(i);
            if i == self.kind {
                g.fill(r, round(10.0, 28.0), p.accent.alpha(0.24));
            } else {
                g.fill(r, round(10.0, 28.0), p.text.alpha(0.05));
                hover_fill(g, r, 10.0, if self.hover == Some(Over::Chip(i)) { glow } else { 0.0 });
            }
            let name = index::KINDS.get(i).copied().unwrap_or("Pano");
            g.text(name, &g.middle, r, if i == self.kind { p.text } else { p.faint });
        }

        let scroll = self.scroll.x;
        let rows = std::mem::take(&mut self.rows);
        g.clip(rect(4.0, TOP, WIDTH - 8.0, view), || {
            let mut y = TOP - scroll;
            for (i, row) in rows.iter().enumerate() {
                let h = row.height();
                if y + h > TOP && y < TOP + view {
                    let on = if i == self.selected && row.live() { 1.0 } else if self.hover == Some(Over::Row(i)) { glow * 0.6 } else { 0.0 };
                    hover_fill(g, rect(8.0, y + 1.0, WIDTH - 16.0, h - 2.0), 12.0, on);
                    self.paint_row(g, row, y);
                }
                y += h;
            }
        });
        self.rows = rows;
        if self.limit() > 0.0 {
            let size = (VIEW * VIEW / self.height()).max(30.0);
            let y = TOP + (VIEW - size) * (scroll / self.limit()).clamp(0.0, 1.0);
            g.fill(rect(WIDTH - 7.0, y, 3.0, size), 1.5, p.text.alpha(0.22));
        }
        let hint = match self.rows.get(self.selected) {
            Some(Row::Clip(_)) => "Enter yapıştır    Ctrl + Enter kopyala    Delete sil    Tab süzgeç",
            Some(Row::Sum(_)) => "Enter sonucu kopyala",
            Some(Row::App(_)) => "Enter aç    Tab süzgeç",
            _ => "Enter aç    Ctrl + Enter klasörünü göster    Tab süzgeç    bugün, dün, büyük",
        };
        g.text(hint, &g.small, rect(12.0, TOP + view + 2.0, WIDTH - 24.0, FOOT - 6.0), p.faint);
    }
}

impl Find {
    fn paint_row(&mut self, g: &Gfx, row: &Row, y: f32) {
        let p = pal();
        let mark = rect(20.0, y + 9.0, 28.0, 28.0);
        let two = |title: &str, note: &str, right: f32| {
            let wide = WIDTH - 62.0 - 24.0 - right;
            g.text(title, &g.body, rect(62.0, y + 5.0, wide, 19.0), p.text);
            g.text(note, &g.tiny, rect(62.0, y + 24.0, wide, 16.0), p.faint);
        };
        let glyph = |s: &str| {
            g.fill(mark, round(9.0, 28.0), p.accent.alpha(0.16));
            g.text(s, &g.icons, mark, p.accent);
        };
        match row {
            Row::Head(text, clear) => {
                g.text(text, &g.label, rect(20.0, y + 4.0, WIDTH - 130.0, 22.0), p.faint);
                if *clear {
                    let r = rect(WIDTH - 86.0, y + 3.0, 70.0, 23.0);
                    hover_fill(g, r, 8.0, (self.hover == Some(Over::Clear)) as i32 as f32);
                    g.text("Temizle", &g.small, r, p.faint);
                }
            }
            Row::Say(text) => g.text(text, &g.middle, rect(0.0, y, WIDTH, ROW), p.faint),
            Row::Sum(l) => {
                glyph(if l.note == "Sonuç" { "\u{E8EF}" } else { "\u{E8C7}" });
                g.text(&l.text, &g.search, rect(62.0, y, WIDTH - 280.0, ROW - 1.0), p.text);
                g.text(&l.note, &g.note, rect(WIDTH - 220.0, y, 200.0, ROW), p.faint);
            }
            Row::App(n) => {
                let Some(a) = self.apps.get(*n) else { return };
                match &a.icon {
                    Some(b) => g.image(b, mark, 1.0),
                    None => g.fill(mark, 8.0, p.text.alpha(0.06)),
                }
                two(&a.name, "Uygulama", 0.0);
            }
            Row::File(h) => {
                match self.icon(g, h) {
                    Some(b) => g.image(&b, rect(mark.left + 1.0, mark.top + 1.0, 26.0, 26.0), 1.0),
                    None => glyph("\u{E8A5}"),
                }
                let (folder, name) = h.path.rsplit_once('\\').unwrap_or(("", &h.path));
                two(name, &short(folder), 96.0);
                if !h.folder {
                    g.text(&size_text(h.size), &g.note, rect(WIDTH - 144.0, y + 4.0, 124.0, 20.0), p.text.alpha(0.75));
                }
                g.text(&age(h.time), &g.note, rect(WIDTH - 144.0, y + if h.folder { 13.0 } else { 22.0 }, 124.0, 19.0), p.faint);
            }
            Row::Clip(s) => {
                glyph("\u{E8C8}");
                let line: String = s.split_whitespace().take(40).collect::<Vec<_>>().join(" ").chars().take(160).collect();
                let (lines, letters) = (s.lines().count(), s.chars().count());
                two(&line, &if lines > 1 { format!("{lines} satır, {letters} harf") } else { format!("{letters} harf") }, 0.0);
            }
        }
    }
}

#[test]
fn worker_is_lazy(){
    let panel=Find::new(HWND::default(),0);
    assert!(panel.jobs.get().is_none());
    assert!(std::ptr::eq(panel.jobs(),panel.jobs()));
}
