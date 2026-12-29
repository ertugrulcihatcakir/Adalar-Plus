//! İndirilenler penceresi: yeni gelen üstte, eskiler yığında; türe, zamana ve geldiği siteye göre bulunur.
//! Yalnız istenen dosyayı Geri Dönüşüm Kutusu'na gönderir; kendiliğinden hiçbir şeye dokunmaz.
use crate::find::{age, edit, midnight, size_text};
use crate::gfx::*;
use crate::image;
use crate::motion::Spring;
use crate::office::Part;
use crate::model::Viewer;
use crate::peek::{self, Inside};
use crate::player::{Player, SOUNDS, VIDEOS};
use crate::shell;
use crate::start::fold;
use crate::theme::*;
use crate::trash::{self, Done, Job};
use crate::views::*;
use std::collections::HashMap;
use std::os::windows::fs::MetadataExt;
use std::sync::mpsc::{channel, Sender};
use std::sync::Mutex;
use std::time::{Duration, Instant, UNIX_EPOCH};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;
use windows::Win32::Graphics::DirectWrite::IDWriteTextLayout;
use windows::Win32::System::Com::*;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::{FOLDERID_Downloads, SHGetKnownFolderPath, KF_FLAG_DEFAULT};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

/// Dock'taki simgenin kimliği.
pub const LINK: &str = "indirilenler";

const WIDTH: f32 = 780.0;
const INPUT: f32 = 58.0;
const TOP: f32 = 100.0;
const VIEW: f32 = 430.0;
const FOOT: f32 = 32.0;
const LIST: f32 = 506.0; // listenin sağ kenarı
const PANE: f32 = WIDTH - LIST - 20.0;
const ROW: f32 = 44.0;
const HEAD: f32 = 28.0;
const THUMB: i32 = 48;
const LARGE: i32 = 256;
const BAR: f32 = 48.0; // oynatma çubuğu
const PAPER: f32 = 900.0;
const LINE: f32 = 18.0;
const DAY: u32 = 86_400;
const OLD: &str = "\u{1}"; // "Eskiler" satırı; dosya yolu olamaz

const KINDS: [&str; 7] = ["Hepsi", "Görsel", "3D", "Belge", "Ses", "Video", "Diğer"];
const OTHER: usize = KINDS.len() - 1;
const ENDS: [&[&str]; 6] = [
    &[],
    &["png", "jpg", "jpeg", "jfif", "webp", "gif", "bmp", "svg", "avif", "heic", "ico", "psd", "tif", "tiff"],
    &["3mf", "stl", "obj", "glb", "gltf", "step", "stp", "blend", "fbx", "gcode"],
    &["pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "txt", "md", "csv", "rtf", "epub"],
    &["mp3", "wav", "flac", "m4a", "ogg", "aac", "opus"],
    &["mp4", "mov", "mkv", "webm", "avi", "wmv", "m4v"],
];
/// Aramada tür yerine geçen kelimeler.
const WORDS: [(&str, usize); 11] = [
    ("gorsel", 1), ("resim", 1), ("foto", 1), ("fotograf", 1), ("3d", 2), ("model", 2),
    ("belge", 3), ("ses", 4), ("muzik", 4), ("sarki", 4), ("video", 5),
];
const GROUPS: [(&str, &[&str]); 3] = [("arsiv", &["zip", "rar", "7z"]), ("kurulum", &["exe", "msi"]), ("program", &["exe", "msi"])];
const FILLER: [&str; 6] = ["inen", "indirilen", "indirdigim", "dosya", "olan", "gelen"];
const PARTIAL: [&str; 5] = ["crdownload", "part", "partial", "opdownload", "tmp"]; // inmesi bitmemiş

#[derive(Clone, PartialEq)]
struct Item {
    path: String,
    name: String,
    folded: String,
    end: String,
    folder: bool,
    size: u64,
    time: u32,
    kind: usize,
    source: String, // indiği site; bilinmiyorsa boş
}

type Picture = (Vec<u8>, u32, u32);
type Wanted = (String, i32);
static FOUND: Mutex<Option<Vec<Item>>> = Mutex::new(None);
static WANTED: Mutex<Vec<Wanted>> = Mutex::new(Vec::new());
static PICTURES: Mutex<Vec<(Wanted, Option<Picture>)>> = Mutex::new(Vec::new());

pub fn folder() -> Option<String> {
    unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DEFAULT, None).ok()?;
        let text = p.to_string().ok();
        CoTaskMemFree(Some(p.as_ptr() as _));
        text
    }
}

fn kind_of(end: &str) -> usize {
    (1..OTHER).find(|k| ENDS[*k].contains(&end)).unwrap_or(OTHER)
}

fn entry(path: String, name: String, m: &std::fs::Metadata) -> Option<Item> {
    let folder = m.is_dir();
    let end = if folder { String::new() } else { name.rsplit_once('.').map_or(String::new(), |n| n.1.to_lowercase()) };
    let time = m.created().or_else(|_| m.modified()).ok()?.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as u32);
    Some(Item { folded: fold(&name), kind: kind_of(&end), path, name, end, folder, size: m.len(), time, source: String::new() })
}

/// Klasörün bir kat içindekiler, yeniden eskiye.
fn read(sources: &HashMap<String, String>) -> Vec<Item> {
    let Some(all) = folder().and_then(|f| std::fs::read_dir(f).ok()) else { return vec![] };
    let mut items: Vec<Item> = all
        .flatten()
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            let name = e.file_name().to_string_lossy().into_owned();
            let path = e.path().to_string_lossy().into_owned();
            let i = entry(path, name, &m)?;
            if m.file_attributes() & 6 != 0 || PARTIAL.contains(&i.end.as_str()) {
                return None; // gizli, sistem ya da hâlâ iniyor
            }
            let source = sources.get(&i.path).cloned().unwrap_or_default();
            Some(Item { source, ..i })
        })
        .collect();
    items.sort_by(|a, b| b.time.cmp(&a.time).then_with(|| a.name.cmp(&b.name)));
    items
}

/// Tarayıcının dosyaya iliştirdiği nottan site adı. Adresin kalanı (kişisel olabilir) okunup atılır.
fn site(note: &str) -> String {
    let host = |key: &str| {
        let url = note.lines().find_map(|l| l.trim().strip_prefix(key))?;
        let url = url.strip_prefix("blob:").unwrap_or(url);
        let rest = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://"))?;
        let host = rest.split(['/', '?', '#']).next()?.rsplit('@').next()?.split(':').next()?;
        Some(host.trim_start_matches("www.").to_lowercase()).filter(|h| !h.is_empty())
    };
    host("ReferrerUrl=").or_else(|| host("HostUrl=")).unwrap_or_default()
}

// ---- Arama ----

/// Bugünün takvimdeki yeri.
struct Today {
    midnight: u32,
    weekday: u32, // pazartesi 0
    day: u32,
    before: u32, // önceki ay kaç gün
}

impl Today {
    fn now() -> Today {
        let t = unsafe { GetLocalTime() };
        let year = t.wYear as u32;
        let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        let before = match (t.wMonth + 10) % 12 + 1 {
            2 => 28 + leap as u32,
            4 | 6 | 9 | 11 => 30,
            _ => 31,
        };
        Today { midnight: midnight(), weekday: (t.wDayOfWeek as u32 + 6) % 7, day: t.wDay as u32, before }
    }
}

enum Word {
    Kind(usize, String),
    Ends(&'static [&'static str], String),
    Text(String),
}

struct Wish {
    from: u32,
    to: u32,
    big: bool,
    words: Vec<Word>,
}

impl Wish {
    fn new(query: &str, t: &Today) -> Wish {
        let mut wish = Wish { from: 0, to: u32::MAX, big: false, words: vec![] };
        let query = fold(query);
        let all: Vec<&str> = query.split_whitespace().map(|w| w.split(['\'', '’']).next().unwrap_or(w)).filter(|w| !w.is_empty()).collect();
        let monday = t.midnight - t.weekday * DAY;
        let first = t.midnight - (t.day - 1) * DAY;
        let mut i = 0;
        while i < all.len() {
            let span = match (all[i], all.get(i + 1).copied().unwrap_or("")) {
                ("bugun", _) => Some((t.midnight, u32::MAX, 1)),
                ("dun", _) => Some((t.midnight - DAY, t.midnight, 1)),
                ("bu", "hafta") => Some((monday, u32::MAX, 2)),
                ("gecen", "hafta") => Some((monday - 7 * DAY, monday, 2)),
                ("bu", "ay") => Some((first, u32::MAX, 2)),
                ("gecen", "ay") => Some((first - t.before * DAY, first, 2)),
                _ => None,
            };
            if let Some((from, to, used)) = span {
                (wish.from, wish.to) = (from, to);
                i += used;
                continue;
            }
            let word = all[i];
            i += 1;
            // "görseller", "videolarım" da olur
            let root = ["lerim", "larim", "leri", "lari", "ler", "lar"].iter().find_map(|s| word.strip_suffix(s)).filter(|r| r.len() > 1).unwrap_or(word);
            if FILLER.contains(&root) {
                continue;
            }
            if root == "buyuk" {
                wish.big = true;
            } else if let Some((_, k)) = WORDS.iter().find(|w| w.0 == root) {
                wish.words.push(Word::Kind(*k, word.into()));
            } else if let Some((_, ends)) = GROUPS.iter().find(|w| w.0 == root) {
                wish.words.push(Word::Ends(ends, word.into()));
            } else if let Some(end) = ENDS.iter().flat_map(|e| e.iter()).find(|e| **e == root) {
                wish.words.push(Word::Ends(std::slice::from_ref(end), word.into()));
            } else {
                wish.words.push(Word::Text(word.into()));
            }
        }
        wish
    }

    fn fits(&self, i: &Item) -> bool {
        let named = |w: &String| i.folded.contains(w.as_str()) || i.source.contains(w.as_str());
        (self.from..self.to).contains(&i.time)
            && (!self.big || i.size >= 50 << 20)
            && self.words.iter().all(|w| match w {
                Word::Kind(k, text) => i.kind == *k || named(text),
                Word::Ends(ends, text) => ends.contains(&i.end.as_str()) || named(text),
                Word::Text(text) => named(text),
            })
    }
}

/// Hangi başlığın altında? 4: eskiler.
fn shelf_of(time: u32, midnight: u32) -> usize {
    [0, 1, 6, 29].iter().position(|d| time >= midnight - d * DAY).unwrap_or(4)
}

// ---- Pencere ----

enum Row {
    Head(&'static str),
    File(usize),
    Old(usize, u64),
}

impl Row {
    fn height(&self) -> f32 {
        if matches!(self, Row::Head(_)) { HEAD } else { ROW }
    }
}

#[derive(PartialEq, Clone, Copy)]
enum Over {
    Chip(usize),
    Row(usize),
    Button(usize),
    Folder,
    Look,  // önizleme resmi
    Undo,
    Close,
    Big,
    Play,
    Seek,
}

pub struct Files {
    items: Vec<Item>,
    rows: Vec<Row>,
    counts: [usize; KINDS.len()],
    query: String,
    kind: usize,
    old_open: bool,
    chosen: String,
    by_hand: bool,
    ready: bool,
    pub shelved: Vec<String>,
    pictures: HashMap<Wanted, Option<ID2D1Bitmap>>,
    hover: Option<Over>,
    glow: Spring,
    scroll: Spring,
    at: (f32, f32),
    press: Option<(f32, f32)>,
    last: Option<(Instant, String)>,
    seen: Instant,
    list: Sender<()>,
    draw: Sender<()>,
    was: usize, // seçilinin son sırası; silinince komşusu seçilsin
    note: Option<(String, bool)>, // alttaki haber, geri alınabilir mi
    trash: Sender<Job>,
    peek: bool,
    page: u32,
    pages: u32,
    asked: Option<peek::Ask>,
    inside: Option<Shown>,
    slide: Spring, // büyük görünümde yazıyı kaydırma
    scale: f32,
    looks: Sender<peek::Ask>,
    target: isize,
    message: u32,
    pub room: (f32, f32), // ekranda açılabilecek en büyük yer
    player: Option<Player>,
    from_end: bool, // önceki sayfaya sonundan girilir
    guest: bool,     // başka yerden (Gezgin, hızlı panel) gelen dosyaları gösteriyor
    home: Vec<Item>, // o sırada kenarda duran İndirilenler listesi
    leave: bool,     // misafir önizleme kapatılmak istendi
}

enum Shown {
    Picture(ID2D1Bitmap),
    Lines(Vec<String>),
    Paper(Paper),
    Model(Viewer),
    Nothing,
}

/// Belge sayfası: yeri hesaplanmış yazı ve resimler.
struct Paper {
    width: f32,
    height: f32,
    parts: Vec<(D2D_RECT_F, Ink)>,
}

enum Ink {
    Text(IDWriteTextLayout),
    Picture(ID2D1Bitmap),
    Line,
    Frame,
}

impl Paper {
    fn new(g: &Gfx, all: Vec<Part>, room: f32) -> Paper {
        const PAD: f32 = 56.0;
        let sheet = all.iter().all(|p| matches!(p, Part::Row(_)));
        let width = if sheet { room } else { room.min(PAPER) };
        let (x, inner) = if sheet { (16.0, width - 32.0) } else { (PAD, width - PAD * 2.0) };
        let mut y = if sheet { 16.0 } else { 44.0 };
        let mut parts = vec![];
        let widest: Vec<usize> = all.iter().map(|p| if let Part::Row(c) = p { c.len() } else { 0 }).collect();
        for (n, part) in all.into_iter().enumerate() {
            match part {
                Part::Text(t) => {
                    if t.size > 16.5 {
                        y += t.size * 0.4;
                    }
                    if let Some((l, h)) = g.prose(&t.text, t.size, t.bold, t.center, inner) {
                        parts.push((rect(x, y, inner, h), Ink::Text(l)));
                        y += h + t.size * 0.45;
                    }
                }
                Part::Row(cells) => {
                    // Aynı tablonun satırları aynı sütunlara otursun
                    let start = widest[..n].iter().rposition(|w| *w == 0).map_or(0, |i| i + 1);
                    let columns = widest[start..].iter().take_while(|w| **w > 0).max().copied().unwrap_or(1).min(12);
                    let w = inner / columns as f32;
                    let mut tall: f32 = 26.0;
                    for (i, c) in cells.iter().take(columns).enumerate() {
                        if let Some((l, h)) = g.prose(c, 13.0, false, false, (w - 12.0).max(20.0)) {
                            parts.push((rect(x + i as f32 * w + 6.0, y + 4.0, w - 12.0, h), Ink::Text(l)));
                            tall = tall.max(h + 8.0);
                        }
                    }
                    (0..columns).for_each(|i| parts.push((rect(x + i as f32 * w, y, w, tall), Ink::Frame)));
                    y += tall;
                    if widest.get(n + 1).is_none_or(|w| *w == 0) {
                        y += 12.0;
                    }
                }
                Part::Picture(b) => {
                    let most = ((inner * g.scale) as u32, (560.0 * g.scale) as u32);
                    let Some((p, pw, ph)) = image::fit_bytes(&b, most) else { continue };
                    let (w, h) = (pw as f32 / g.scale, ph as f32 / g.scale);
                    if let Some(b) = g.bitmap(&p, pw, ph) {
                        parts.push((rect(x + (inner - w) / 2.0, y, w, h), Ink::Picture(b)));
                        y += h + 12.0;
                    }
                }
                Part::Gap => {
                    parts.push((rect(x, y + 14.0, inner, 1.0), Ink::Line));
                    y += 34.0;
                }
            }
        }
        Paper { width, height: y + 30.0, parts }
    }

    fn paint(&self, g: &Gfx, body: D2D_RECT_F, slide: f32) {
        let dark = Color(0.11, 0.12, 0.14, 1.0);
        let left = body.left + (body.right - body.left - self.width) / 2.0;
        let page = body.bottom - body.top;
        g.fill(rect(left, body.top - slide, self.width, self.height.max(page)), 0.0, Color(0.985, 0.985, 0.98, 1.0));
        g.moved_by(left, body.top - slide, || {
            for (r, ink) in self.parts.iter().filter(|(r, _)| r.bottom > slide && r.top < slide + page) {
                match ink {
                    Ink::Text(l) => g.draw_layout(l, r.left, r.top, dark),
                    Ink::Picture(b) => g.image(b, *r, 1.0),
                    Ink::Line => g.fill(*r, 0.0, dark.alpha(0.25)),
                    Ink::Frame => g.outline(*r, 0.0, 0.7, dark.alpha(0.28)),
                }
            }
        });
    }
}

impl Files {
    /// Liste ya da resim hazır olunca `target` penceresine `message` gelir.
    pub fn new(target: HWND, message: u32) -> Files {
        let (trash, looks) = (trash::start(target, message), peek::start(target, message));
        let target = target.0 as isize;
        let tell = move || unsafe {
            let _ = PostMessageW(Some(HWND(target as _)), message, WPARAM(0), LPARAM(0));
        };
        let (list, asked) = channel::<()>();
        let _ = std::thread::Builder::new().stack_size(512 * 1024).spawn(move || {
            let (mut last, mut sources) = (None, HashMap::<String, String>::new());
            while asked.recv().is_ok() {
                asked.try_iter().for_each(drop);
                let mut now = read(&sources);
                if last.as_ref() == Some(&now) {
                    continue;
                }
                *FOUND.lock().unwrap() = Some(now.clone());
                tell();
                // Liste göründükten sonra: hangi siteden inmiş
                let mut new = false;
                for i in now.iter_mut().filter(|i| !i.folder && !sources.contains_key(&i.path)).collect::<Vec<_>>() {
                    let note = std::fs::read(format!("{}:Zone.Identifier", i.path)).unwrap_or_default();
                    i.source = site(&String::from_utf8_lossy(&note));
                    sources.insert(i.path.clone(), i.source.clone());
                    new = true;
                }
                if new {
                    *FOUND.lock().unwrap() = Some(now.clone());
                    tell();
                }
                last = Some(now);
            }
        });
        let (draw, asked) = channel::<()>();
        let _ = std::thread::Builder::new().stack_size(1024 * 1024).spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            }
            let mut last = (String::new(), 0);
            while asked.recv().is_ok() {
                asked.try_iter().for_each(drop);
                loop {
                    let next = WANTED.lock().unwrap().pop();
                    let Some(next) = next else { break };
                    if next == last {
                        continue;
                    }
                    let picture = shell::thumbnail(&next.0, next.1);
                    last = next.clone();
                    PICTURES.lock().unwrap().push((next, picture));
                    tell();
                }
                last.1 = 0; // resimler bırakılıp yeniden istenebilir
            }
        });
        Files {
            items: vec![],
            rows: vec![],
            counts: [0; KINDS.len()],
            query: String::new(),
            kind: 0,
            old_open: false,
            chosen: String::new(),
            by_hand: false,
            ready: false,
            shelved: vec![],
            pictures: HashMap::new(),
            hover: None,
            glow: Spring::new(0.0, 500.0, 0.0),
            scroll: Spring::new(0.0, 340.0, 0.0),
            at: (0.0, 0.0),
            press: None,
            last: None,
            seen: Instant::now(),
            list,
            draw,
            was: 0,
            note: None,
            trash,
            peek: false,
            page: 0,
            pages: 1,
            asked: None,
            inside: None,
            slide: Spring::new(0.0, 340.0, 0.0),
            scale: 1.0,
            looks,
            target,
            message,
            room: (1200.0, 800.0),
            player: None,
            from_end: false,
            guest: false,
            home: vec![],
            leave: false,
        }
    }

    /// Verilen dosyaları yalnız büyük görünümde gösterir; ↑ ↓ aralarında gezer.
    pub fn guest(&mut self, paths: Vec<String>, chosen: &str, scale: f32) {
        let items = paths.into_iter().filter_map(|p| {
            let m = std::fs::metadata(&p).ok().filter(|m| !m.is_dir())?;
            let name = p.rsplit('\\').next().unwrap_or(&p).to_string();
            entry(p, name, &m)
        });
        let items: Vec<Item> = items.collect();
        let mine = std::mem::replace(&mut self.items, items);
        if !self.guest {
            self.home = mine;
        }
        (self.guest, self.leave, self.ready, self.scale) = (true, false, true, scale);
        (self.kind, self.press, self.hover, self.last, self.note) = (0, None, None, None, None);
        self.query.clear();
        self.chosen = chosen.into();
        self.arrange();
        self.show_big();
    }

    pub fn is_guest(&self) -> bool {
        self.guest
    }

    pub fn wants_to_leave(&mut self) -> bool {
        std::mem::take(&mut self.leave)
    }

    /// Misafir dosyalar gider, İndirilenler geri gelir.
    pub fn end_guest(&mut self) {
        if !std::mem::take(&mut self.guest) {
            return;
        }
        self.items = std::mem::take(&mut self.home);
        (self.peek, self.asked, self.inside, self.player, self.leave) = (false, None, None, None, false);
        self.chosen.clear();
        self.arrange();
    }

    pub fn open(&mut self) {
        self.end_guest();
        (self.kind, self.old_open, self.by_hand) = (0, false, false);
        (self.press, self.hover, self.last) = (None, None, None);
        (self.peek, self.asked, self.inside, self.note, self.player) = (false, None, None, None, None);
        self.query.clear();
        self.scroll.jump(0.0);
        self.refresh();
        self.arrange();
    }

    /// Pencere açıkken arada bir: yeni inen dosya görünsün.
    pub fn refresh(&mut self) {
        self.seen = Instant::now();
        let _ = self.list.send(());
    }

    /// Kapandıktan biraz sonra resimleri bellekten atar.
    pub fn rest(&mut self) {
        if (!self.pictures.is_empty() || self.inside.is_some()) && self.seen.elapsed() > Duration::from_secs(6) {
            WANTED.lock().unwrap().clear();
            PICTURES.lock().unwrap().clear();
            self.pictures = HashMap::new();
            (self.asked, self.inside) = (None, None);
        }
    }

    pub fn receive(&mut self, g: &Gfx) {
        self.scale = g.scale;
        let fresh = peek::ANSWER.lock().unwrap().take();
        if let Some(a) = fresh.filter(|a| self.asked.as_ref() == Some(&a.ask)) {
            self.pages = a.pages;
            let media = self.media();
            if media && self.player.is_none() {
                self.player = Player::start(&a.ask.path, HWND(self.target as _), self.message);
            }
            self.inside = Some(match a.inside {
                Inside::Picture((p, w, h)) => g.bitmap(&p, w, h).map_or(Shown::Nothing, Shown::Picture),
                Inside::Lines(l) => Shown::Lines(l),
                Inside::Paper(p) => Shown::Paper(Paper::new(g, p, self.body().right - self.body().left)),
                Inside::Model(m) => Shown::Model(Viewer::new(m)),
                Inside::Nothing => Shown::Nothing,
            });
            let end = std::mem::take(&mut self.from_end);
            self.slide.jump(if end { self.slide_limit() } else { 0.0 });
        }
        for done in trash::DONE.lock().unwrap().drain(..) {
            self.note = Some(match done {
                Done::Deleted(name) => (format!("{name} çöp kutusunda"), true),
                Done::Restored(name) => (format!("{name} yerine geri geldi"), false),
                Done::Failed(text) => (text, false),
            });
            let _ = self.list.send(());
        }
        for (key, picture) in PICTURES.lock().unwrap().drain(..) {
            self.pictures.insert(key, picture.and_then(|(p, w, h)| g.bitmap(&p, w, h)));
        }
        let fresh = FOUND.lock().unwrap().take();
        if let Some(items) = fresh {
            if self.guest {
                self.home = items;
                return;
            }
            self.items = items;
            self.ready = true;
            self.arrange();
        }
    }

    pub fn let_go(&mut self) {
        self.press = None;
    }

    fn arrange(&mut self) {
        if self.guest {
            self.rows = (0..self.items.len()).map(Row::File).collect(); // geldiği sırayla, gruplamasız
            return;
        }
        let today = Today::now();
        let wish = Wish::new(&self.query, &today);
        let searching = !self.query.trim().is_empty();
        self.counts = [0; KINDS.len()];
        let mut groups: [Vec<usize>; 5] = Default::default();
        for (n, i) in self.items.iter().enumerate().filter(|(_, i)| wish.fits(i)) {
            self.counts[0] += 1;
            self.counts[i.kind] += 1;
            if self.kind == 0 || self.kind == i.kind {
                groups[shelf_of(i.time, today.midnight)].push(n);
            }
        }
        let fresh = groups[..4].iter().any(|g| !g.is_empty());
        self.rows.clear();
        for (g, name) in groups.iter().zip(["Bugün", "Dün", "Son 7 gün", "Son 30 gün"]).filter(|(g, _)| !g.is_empty()) {
            self.rows.push(Row::Head(name));
            self.rows.extend(g.iter().map(|n| Row::File(*n)));
        }
        let old = &groups[4];
        if !old.is_empty() {
            if searching || !fresh {
                self.rows.push(Row::Head("Daha eski"));
            } else {
                self.rows.push(Row::Old(old.len(), old.iter().map(|n| self.items[*n].size).sum()));
            }
            if searching || !fresh || self.old_open {
                self.rows.extend(old.iter().map(|n| Row::File(*n)));
            }
        }
        if self.by_hand && self.place().is_none() {
            let live = |r: &Row| self.key_of(r).filter(|k| k != OLD);
            let at = self.was.min(self.rows.len());
            if let Some(key) = self.rows[at..].iter().find_map(live).or_else(|| self.rows[..at].iter().rev().find_map(live)) {
                self.chosen = key;
            }
        }
        if !self.by_hand || self.place().is_none() {
            self.chosen = self.rows.iter().find_map(|r| self.key_of(r)).unwrap_or_default();
        }
        self.was = self.place().unwrap_or(0);
        self.scroll.to = self.scroll.to.min(self.limit());
        if matches!(self.hover, Some(Over::Row(_))) {
            self.hover = self.at(self.at.0, self.at.1);
        }
        self.look();
    }

    fn key_of(&self, r: &Row) -> Option<String> {
        match r {
            Row::Head(_) => None,
            Row::File(n) => Some(self.items[*n].path.clone()),
            Row::Old(..) => Some(OLD.into()),
        }
    }

    fn is_chosen(&self, r: &Row) -> bool {
        match r {
            Row::Head(_) => false,
            Row::File(n) => self.items[*n].path == self.chosen,
            Row::Old(..) => self.chosen == OLD,
        }
    }

    /// Seçili satırın sırası.
    fn place(&self) -> Option<usize> {
        self.rows.iter().position(|r| self.is_chosen(r))
    }

    fn item(&self) -> Option<&Item> {
        match self.rows.get(self.place()?)? {
            Row::File(n) => self.items.get(*n),
            _ => None,
        }
    }

    fn height(&self) -> f32 {
        self.rows.iter().map(Row::height).sum()
    }

    fn limit(&self) -> f32 {
        (self.height() - VIEW).max(0.0)
    }

    fn changed(&mut self) {
        self.by_hand = false;
        self.scroll.jump(0.0);
        self.arrange();
    }

    fn choose(&mut self, i: usize) -> Option<()> {
        self.chosen = self.key_of(self.rows.get(i)?)?;
        (self.by_hand, self.was) = (true, i);
        self.look();
        Some(())
    }

    // ---- Büyük görünüm ve silme ----

    /// Büyük görünüm açıksa seçili dosyanın içini ister.
    fn look(&mut self) {
        if !self.peek {
            return;
        }
        let Some(path) = self.item().map(|i| i.path.clone()) else {
            self.peek = false;
            return;
        };
        if self.asked.as_ref().is_none_or(|a| a.path != path) {
            (self.page, self.pages, self.inside, self.player) = (0, 1, None, None);
            self.slide.jump(0.0);
        }
        let px = |v: f32| (v * self.scale) as u32;
        let mut b = self.body();
        if self.item().is_some_and(|i| SOUNDS.contains(&i.end.as_str())) {
            b = rect(0.0, 0.0, 300.0, 300.0); // kapak resmi; simgeyi dev yapmasın
        }
        let paper = path.to_lowercase().ends_with(".pdf");
        let wide = if paper { (b.right - b.left).min(PAPER) } else { b.right - b.left };
        let ask = peek::Ask { path, page: self.page, size: (px(wide), px(b.bottom - b.top)) };
        if self.asked.as_ref() != Some(&ask) {
            self.asked = Some(ask.clone());
            let _ = self.looks.send(ask);
        }
    }

    fn show_big(&mut self) {
        self.peek = self.item().is_some();
        self.by_hand = true;
        (self.hover, self.asked, self.inside, self.player) = (None, None, None, None);
        self.look();
    }

    /// Büyük görünümden listeye döner. Zaten listedeyse false.
    pub fn back(&mut self) -> bool {
        (self.hover, self.player) = (None, None);
        if self.guest && self.peek {
            self.leave = true; // listeye değil, geldiği yere dönülür
            return true;
        }
        if matches!(self.inside, Some(Shown::Model(_))) {
            (self.inside, self.asked) = (None, None); // model büyük; bellekte beklemesin
        }
        std::mem::take(&mut self.peek)
    }

    fn turn(&mut self, by: i32) {
        self.page = (self.page as i32 + by).clamp(0, self.pages as i32 - 1) as u32;
        self.look();
    }

    // Büyük görünümün boyu ekrana göre
    fn big(&self) -> (f32, f32) {
        ((self.room.0 - 40.0).clamp(560.0, 1180.0), (self.room.1 - 12.0).clamp(420.0, 1040.0))
    }

    fn body(&self) -> D2D_RECT_F {
        let (w, h) = self.big();
        rect(14.0, 56.0, w - 28.0, h - 56.0 - FOOT - 4.0 - if self.media() { BAR } else { 0.0 })
    }

    fn close_button(&self) -> D2D_RECT_F {
        rect(self.big().0 - 86.0, 15.0, 70.0, 28.0)
    }

    fn play_button(&self) -> D2D_RECT_F {
        rect(16.0, self.body().bottom + 7.0, 38.0, 34.0)
    }

    fn track(&self) -> D2D_RECT_F {
        rect(122.0, self.body().bottom + 7.0, self.big().0 - 122.0 - 150.0, 34.0)
    }

    fn media(&self) -> bool {
        self.item().is_some_and(|i| VIDEOS.contains(&i.end.as_str()) || SOUNDS.contains(&i.end.as_str()))
    }

    pub fn hush(&mut self) {
        self.player = None;
    }

    /// Video penceresini önizlemenin içine oturtur. `at`: pencerenin ekrandaki yeri.
    pub fn stage(&self, at: POINT, scale: f32, edge: f32) {
        let Some(p) = &self.player else { return };
        let (w, h) = p.state().size;
        if w == 0 || h == 0 || !self.peek {
            return;
        }
        let b = self.body();
        let k = ((b.right - b.left) / w as f32).min((b.bottom - b.top) / h as f32);
        let (vw, vh) = (w as f32 * k, h as f32 * k);
        let (x, y) = (b.left + (b.right - b.left - vw) / 2.0, b.top + (b.bottom - b.top - vh) / 2.0);
        let px = |v: f32| ((v + edge) * scale).round() as i32;
        p.place(RECT { left: at.x + px(x), top: at.y + px(y), right: at.x + px(x + vw), bottom: at.y + px(y + vh) });
    }

    fn seek_to(&mut self, x: f32) {
        let t = self.track();
        if let Some(p) = &mut self.player {
            p.seek(p.state().length * ((x - t.left) / (t.right - t.left)).clamp(0.0, 1.0) as f64);
        }
    }

    fn jump(&mut self, by: f64) {
        if let Some(p) = &mut self.player {
            let s = p.state();
            p.seek((s.at + by).clamp(0.0, s.length));
        }
    }

    fn play_pause(&mut self) {
        if let Some(p) = &mut self.player {
            p.toggle();
        }
    }

    fn delete(&mut self) {
        if let Some(path) = self.item().map(|i| i.path.clone()) {
            self.by_hand = true;
            self.player = None; // dosyayı bıraksın
            let _ = self.trash.send(Job::Delete(path));
        }
    }

    fn undo(&mut self) {
        let _ = self.trash.send(Job::Undo);
    }

    /// Büyük görünümde en çok ne kadar aşağı kayılır.
    fn slide_limit(&self) -> f32 {
        let all = match &self.inside {
            Some(Shown::Lines(l)) => l.len() as f32 * LINE + 16.0,
            Some(Shown::Paper(p)) => p.height,
            Some(Shown::Picture(b)) if self.pages > 1 || self.asked.as_ref().is_some_and(|a| a.path.to_lowercase().ends_with(".pdf")) => unsafe { b.GetSize() }.height / self.scale,
            _ => 0.0,
        };
        let b = self.body();
        (all - (b.bottom - b.top)).max(0.0)
    }

    fn toggle_old(&mut self) {
        self.old_open = !self.old_open;
        self.arrange();
        if let (true, Some(i)) = (self.old_open, self.place()) {
            let top: f32 = self.rows[..i].iter().map(Row::height).sum();
            self.scroll.to = top.min(self.limit()); // açılan yığın göze gelsin
        }
    }

    pub fn typed(&mut self, c: char) {
        match c {
            '\u{1A}' => return self.undo(), // Ctrl + Z
            ' ' if self.peek => {
                self.back();
                return;
            }
            // Arama yazarken boşluk harftir; dosyalarda gezinince içini gösterir
            ' ' if self.query.is_empty() || self.by_hand => return self.show_big(),
            'p' | 'P' if self.peek => return self.play_pause(),
            _ if self.peek => return,
            _ => {}
        }
        if edit(&mut self.query, c) {
            self.changed();
        }
    }

    pub fn key(&mut self, k: VIRTUAL_KEY) -> Option<Act> {
        let held = |k: VIRTUAL_KEY| unsafe { GetAsyncKeyState(k.0 as i32) } < 0;
        match k {
            VK_DELETE if self.guest => {}
            VK_DELETE => self.delete(),
            VK_LEFT if self.player.is_some() => self.jump(-5.0),
            VK_RIGHT if self.player.is_some() => self.jump(5.0),
            VK_LEFT if self.peek => self.turn(-1),
            VK_RIGHT if self.peek => self.turn(1),
            VK_TAB if self.peek => {}
            VK_RETURN if self.chosen == OLD => self.toggle_old(),
            VK_RETURN => return self.press_button(if held(VK_CONTROL) { 2 } else { 0 }),
            VK_TAB => {
                let step = if held(VK_SHIFT) { KINDS.len() - 1 } else { 1 };
                loop {
                    self.kind = (self.kind + step) % KINDS.len();
                    if self.kind == 0 || self.counts[self.kind] > 0 {
                        break;
                    }
                }
                self.changed();
            }
            VK_DOWN | VK_UP | VK_NEXT | VK_PRIOR => {
                let live: Vec<usize> = (0..self.rows.len()).filter(|i| !matches!(self.rows[*i], Row::Head(_))).collect();
                let now = self.place().and_then(|p| live.iter().position(|i| *i == p)).unwrap_or(0);
                let to = match k {
                    VK_DOWN => now + 1,
                    VK_UP => now.saturating_sub(1),
                    VK_NEXT => now + 8,
                    _ => now.saturating_sub(8),
                };
                let i = *live.get(to.min(live.len().saturating_sub(1)))?;
                if self.peek && matches!(self.rows[i], Row::Old(..)) {
                    return None;
                }
                self.choose(i);
                let top: f32 = self.rows[..i].iter().map(Row::height).sum();
                let low = (top + ROW - VIEW).max(0.0);
                self.scroll.to = self.scroll.to.clamp(low, (top - HEAD).max(low)).min(self.limit());
            }
            _ => {}
        }
        None
    }

    fn press_button(&self, n: usize) -> Option<Act> {
        let path = self.item()?.path.clone();
        match n {
            0 => Some(Act::OpenFile(path)),
            1 if self.shelved.contains(&path) => None,
            1 => Some(Act::Keep(path)),
            _ => Some(Act::Locate(path)),
        }
    }

    // ---- Yerler ----

    fn chips(&self) -> Vec<(usize, D2D_RECT_F)> {
        let shown: Vec<usize> = (0..KINDS.len()).filter(|k| *k == 0 || *k == self.kind || self.counts[*k] > 0).collect();
        let w = ((WIDTH - 32.0 + 6.0) / shown.len() as f32 - 6.0).min(100.0);
        shown.into_iter().enumerate().map(|(n, k)| (k, rect(16.0 + n as f32 * (w + 6.0), INPUT + 3.0, w, 28.0))).collect()
    }

    fn folder_button(&self) -> D2D_RECT_F {
        rect(WIDTH - 118.0, 15.0, 102.0, 28.0)
    }

    fn undo_button(&self) -> D2D_RECT_F {
        let (w, h) = self.size();
        rect(w - 98.0, h - FOOT + 3.0, 84.0, 24.0)
    }

    fn button(&self, n: usize) -> D2D_RECT_F {
        rect(LIST + 18.0, TOP + VIEW - 148.0 + n as f32 * 36.0, PANE - 12.0, 32.0)
    }

    fn at(&self, x: f32, y: f32) -> Option<Over> {
        let within = |r: D2D_RECT_F| x >= r.left && x < r.right && y >= r.top && y < r.bottom;
        if self.note.as_ref().is_some_and(|n| n.1) && within(self.undo_button()) {
            return Some(Over::Undo);
        }
        if self.peek {
            return Some(match () {
                _ if within(self.close_button()) => Over::Close,
                _ if self.player.is_some() && within(self.play_button()) => Over::Play,
                _ if self.player.is_some() && within(self.track()) => Over::Seek,
                _ => Over::Big,
            });
        }
        if within(self.folder_button()) {
            return Some(Over::Folder);
        }
        if let Some((k, _)) = self.chips().into_iter().find(|c| within(c.1)) {
            return Some(Over::Chip(k));
        }
        if let (Some(n), true) = ((0..4).find(|n| within(self.button(*n))), self.item().is_some()) {
            return Some(Over::Button(n));
        }
        if within(rect(LIST + 20.0, TOP + 10.0, PANE - 20.0, 180.0)) && self.item().is_some() {
            return Some(Over::Look);
        }
        if !(TOP..TOP + VIEW).contains(&y) || !(8.0..LIST).contains(&x) {
            return None;
        }
        let mut top = TOP - self.scroll.x;
        for (i, r) in self.rows.iter().enumerate() {
            top += r.height();
            if y < top {
                return (!matches!(r, Row::Head(_))).then_some(Over::Row(i));
            }
        }
        None
    }
}

impl View for Files {
    fn size(&self) -> (f32, f32) {
        if self.peek { self.big() } else { (WIDTH, TOP + VIEW + FOOT) }
    }

    fn moved(&mut self, x: f32, y: f32) -> bool {
        let (dx, dy) = (x - self.at.0, y - self.at.1);
        self.at = (x, y);
        // Basılı sürükleme 3D modeli döndürür
        if self.peek && self.press.is_some() && self.hover == Some(Over::Big) {
            if let Some(Shown::Model(v)) = &mut self.inside {
                v.rotate(dx, dy);
                return true;
            }
        }
        let now = self.at(x, y);
        if now == self.hover || self.press.is_some() {
            return false;
        }
        self.hover = now;
        self.glow.jump(0.0);
        self.glow.to = 1.0;
        true
    }

    fn left(&mut self) -> bool {
        self.press.is_none() && self.hover.take().is_some()
    }

    fn step(&mut self, dt: f32) -> bool {
        self.glow.step(dt);
        self.scroll.step(dt);
        self.slide.step(dt);
        self.glow.moving() || self.scroll.moving() || self.slide.moving()
    }

    fn wheel(&mut self, notches: f32) -> bool {
        if self.peek {
            if let Some(Shown::Model(v)) = &mut self.inside {
                v.wheel(notches);
                return true;
            }
            if let Some(p) = &mut self.player {
                p.louder(notches as f64 * 0.05);
                return true;
            }
            let (now, limit) = (self.slide.to, self.slide_limit());
            // Sayfanın sonuna gelince sıradaki sayfa
            if notches < 0.0 && now >= limit - 1.0 && self.page + 1 < self.pages {
                self.turn(1);
            } else if notches > 0.0 && now <= 1.0 && self.page > 0 {
                self.from_end = true;
                self.turn(-1);
            } else {
                self.slide.to = (now - notches * LINE * 6.0).clamp(0.0, limit);
            }
            return true;
        }
        self.scroll.to = (self.scroll.to - notches * ROW * 2.0).clamp(0.0, self.limit());
        true
    }

    fn down(&mut self, x: f32, y: f32) -> Option<Act> {
        self.hover = self.at(x, y);
        self.press = self.hover.map(|_| (x, y));
        if self.hover == Some(Over::Seek) {
            self.seek_to(x);
        }
        None
    }

    fn drag(&mut self, _: f32) -> Option<Act> {
        let (x, y) = self.press?;
        if self.hover == Some(Over::Seek) {
            self.seek_to(self.at.0);
            return None;
        }
        if (self.at.0 - x).hypot(self.at.1 - y) < 6.0 {
            return None;
        }
        match self.hover {
            Some(Over::Row(i)) => self.choose(i)?,
            Some(Over::Big) if matches!(self.inside, Some(Shown::Model(_))) => return None, // dosya taşınmaz, model döner
            Some(Over::Big | Over::Look) => {}
            _ => return None,
        }
        self.press = None;
        Some(Act::Pull(self.item()?.path.clone()))
    }

    fn click(&mut self, x: f32, y: f32) -> Option<Act> {
        self.press.take()?; // sürüklemenin sonundaki bırakış tıklama değil
        match self.at(x, y)? {
            Over::Chip(k) => {
                self.kind = k;
                self.changed();
                None
            }
            Over::Folder => folder().map(Act::OpenFile),
            Over::Button(3) => {
                self.delete();
                None
            }
            Over::Button(n) => self.press_button(n),
            Over::Undo => {
                self.undo();
                None
            }
            Over::Look => {
                self.show_big();
                None
            }
            Over::Close => {
                self.back();
                None
            }
            Over::Play => {
                self.play_pause();
                None
            }
            Over::Big | Over::Seek => None,
            Over::Row(i) => {
                self.choose(i)?;
                if self.chosen == OLD {
                    self.toggle_old();
                    return None;
                }
                let twice = self.last.take().is_some_and(|(t, p)| p == self.chosen && t.elapsed() < Duration::from_millis(500));
                if twice {
                    return self.press_button(0);
                }
                self.last = Some((Instant::now(), self.chosen.clone()));
                None
            }
        }
    }

    fn right(&mut self, x: f32, y: f32) -> Option<Act> {
        let Over::Row(i) = self.at(x, y)? else { return None };
        self.choose(i)?;
        self.press_button(2)
    }

    fn paint(&mut self, g: &Gfx) {
        let (w, h) = self.size();
        let p = pal();
        let glow = self.glow.x;
        let hover = self.hover;
        let lit = |o: Over| if hover == Some(o) { glow } else { 0.0 };
        let mut wanted: Vec<Wanted> = vec![];
        g.panel(rect(0.0, 0.0, w, h), 22.0);
        self.scale = g.scale;
        if self.peek {
            self.paint_big(g, &lit);
            let hint = if matches!(self.inside, Some(Shown::Model(_))) {
                "Boşluk ya da Esc geri    Sürükle döndür    Tekerlek yakınlaştır    ↑ ↓ sıradaki dosya    Enter aç    Delete sil"
            } else if self.media() {
                "Boşluk ya da Esc geri    P duraklat    ← → 5 saniye    Tekerlek ses    ↑ ↓ sıradaki dosya    Enter aç    Delete sil"
            } else {
                "Boşluk ya da Esc geri    Tekerlek kaydır    ↑ ↓ sıradaki dosya    Enter aç    Delete sil    Tut, istediğin yere bırak"
            };
            let hint = if self.guest { hint.replace("    Delete sil", "") } else { hint.into() };
            return self.paint_foot(g, &lit, &hint);
        }

        g.text("\u{E721}", &g.icons, rect(16.0, 0.0, 28.0, INPUT), p.accent);
        let field = rect(54.0, 0.0, WIDTH - 184.0, INPUT - 1.0);
        let mut caret = field.left;
        if self.query.is_empty() {
            g.text("İndirilenlerde ara: geçen hafta inen pdf", &g.search, rect(60.0, 0.0, 500.0, INPUT - 1.0), p.text.alpha(0.38));
        } else {
            g.text(&self.query, &g.search, field, p.text);
            let width = |s: &str| g.layout(s, &g.search, INPUT).map_or(0.0, |l| l.1);
            caret += width(&format!("{}|", self.query)) - width("|") + 1.0;
        }
        g.fill(rect(caret.min(field.right), 20.0, 1.5, 18.0), 0.7, p.accent);
        let f = self.folder_button();
        g.fill(f, round(10.0, 28.0), p.text.alpha(0.05));
        hover_fill(g, f, 10.0, lit(Over::Folder));
        g.text("Klasörü aç", &g.middle, f, p.faint);

        for (k, r) in self.chips() {
            let on = k == self.kind;
            g.fill(r, round(10.0, 28.0), if on { p.accent.alpha(0.24) } else { p.text.alpha(0.05) });
            if !on {
                hover_fill(g, r, 10.0, lit(Over::Chip(k)));
            }
            g.text(&format!("{} {}", KINDS[k], self.counts[k]), &g.middle, r, if on { p.text } else { p.faint });
        }

        let night = midnight();
        g.clip(rect(4.0, TOP, LIST - 4.0, VIEW), || {
            let mut y = TOP - self.scroll.x;
            for (n, row) in self.rows.iter().enumerate() {
                let h = row.height();
                if y + h > TOP && y < TOP + VIEW {
                    let on = if self.is_chosen(row) { 1.0 } else { lit(Over::Row(n)) * 0.6 };
                    hover_fill(g, rect(8.0, y + 1.0, LIST - 16.0, h - 2.0), 12.0, on);
                    self.paint_row(g, row, y, night, &mut wanted);
                }
                y += h;
            }
        });
        if self.rows.is_empty() {
            let say = if !self.ready { "Bakıyorum…" } else if self.items.is_empty() { "İndirilenler boş." } else { "Buna uyan bir dosya yok." };
            g.text(say, &g.middle, rect(0.0, TOP + 20.0, LIST, 40.0), p.faint);
        }
        if self.limit() > 0.0 {
            let size = (VIEW * VIEW / self.height()).max(30.0);
            let y = TOP + (VIEW - size) * (self.scroll.x / self.limit()).clamp(0.0, 1.0);
            g.fill(rect(LIST - 3.0, y, 3.0, size), 1.5, p.text.alpha(0.22));
        }
        self.paint_pane(g, &mut wanted, &lit);
        self.paint_foot(g, &lit, "Boşluk içini göster    Çift tık ya da Enter aç    Delete sil    Sağ tık klasörde göster    Tut, istediğin yere bırak");

        // Yalnız görünenler istenir; sondan alındığı için büyük resim ilk gelir.
        wanted.reverse();
        if let Some(n) = wanted.iter().position(|w| w.1 != THUMB) {
            let large = wanted.remove(n);
            wanted.push(large);
        }
        let any = !wanted.is_empty();
        *WANTED.lock().unwrap() = wanted;
        if any {
            let _ = self.draw.send(());
        }
    }
}

impl Files {
    /// Resmi kutunun ortasına sığdırır; henüz yoksa ister, yerine işaret koyar.
    fn picture(&self, g: &Gfx, i: &Item, size: i32, r: D2D_RECT_F, wanted: &mut Vec<Wanted>) {
        let key = (i.path.clone(), size);
        let found = self.pictures.get(&key);
        if found.is_none() {
            wanted.push(key);
        }
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        match found {
            Some(Some(b)) => {
                let real = unsafe { b.GetSize() };
                let most = size as f32 / g.scale; // küçük resmi büyütüp bulandırma
                let k = (w / real.width).min(h / real.height).min(most / real.width.max(real.height).max(1.0) * 1.2);
                let (pw, ph) = (real.width * k, real.height * k);
                g.image(b, rect(r.left + (w - pw) / 2.0, r.top + (h - ph) / 2.0, pw, ph), 1.0);
            }
            _ => g.text(if i.folder { "\u{E8B7}" } else { "\u{E8A5}" }, &g.icons, r, pal().faint),
        }
    }

    fn paint_row(&self, g: &Gfx, row: &Row, y: f32, night: u32, wanted: &mut Vec<Wanted>) {
        let p = pal();
        let mark = rect(18.0, y + 6.0, 32.0, 32.0);
        let two = |title: &str, note: &str, right: f32| {
            let wide = LIST - 62.0 - 16.0 - right;
            g.text(title, &g.body, rect(62.0, y + 4.0, wide, 19.0), p.text);
            g.text(note, &g.tiny, rect(62.0, y + 22.0, wide, 16.0), p.faint);
        };
        match row {
            Row::Head(name) => g.text(name, &g.label, rect(20.0, y + 4.0, 200.0, 22.0), p.faint),
            Row::Old(count, size) => {
                g.text("\u{E81C}", &g.icons, mark, p.accent);
                two("Eskiler", &format!("{count} dosya, 30 günden eski, {}", size_text((size >> 10) as u32)), 40.0);
                g.text(if self.old_open { "\u{E70E}" } else { "\u{E70D}" }, &g.bolt, rect(LIST - 44.0, y, 24.0, ROW), p.faint);
            }
            Row::File(n) => {
                let i = &self.items[*n];
                self.picture(g, i, THUMB, mark, wanted);
                two(&i.name, if i.folder { "Klasör" } else if i.source.is_empty() { KINDS[i.kind] } else { &i.source }, 96.0);
                let at = |t: f32| rect(LIST - 112.0, y + t, 96.0, 19.0);
                if !i.folder {
                    g.text(&size_text((i.size >> 10).max(1) as u32), &g.note, at(3.0), p.text.alpha(0.75));
                }
                g.text(&when(i.time, night), &g.note, at(if i.folder { 12.0 } else { 21.0 }), p.faint);
            }
        }
    }

    /// Alttaki kısa yollar; bir şey silindiyse onun haberi.
    fn paint_foot(&self, g: &Gfx, lit: impl Fn(Over) -> f32, hint: &str) {
        let p = pal();
        let (w, h) = self.size();
        let line = rect(12.0, h - FOOT + 3.0, w - 24.0, FOOT - 6.0);
        let Some((text, undo)) = &self.note else { return g.text(hint, &g.small, line, p.faint) };
        g.text(text, &g.label, rect(22.0, line.top, w - 130.0, FOOT - 6.0), p.text);
        if *undo {
            let r = self.undo_button();
            g.fill(r, round(9.0, 24.0), p.accent.alpha(0.18));
            hover_fill(g, r, 9.0, lit(Over::Undo));
            g.text("Geri al", &g.middle, r, p.text);
        }
    }

    fn paint_big(&self, g: &Gfx, lit: impl Fn(Over) -> f32) {
        let p = pal();
        let body = self.body();
        let Some(i) = self.item() else { return };
        let close = self.close_button();
        g.text(&i.name, &g.search, rect(22.0, 6.0, close.left - 40.0, 24.0), p.text);
        let mut about = if i.folder { age(i.time) } else { format!("{}, {}", size_text((i.size >> 10).max(1) as u32), age(i.time)) };
        if let Some(Shown::Model(v)) = &self.inside {
            about = format!("{about}, {}  (sürükle döndür, tekerlek yakınlaştır)", v.about());
        }
        if self.pages > 1 {
            about += &format!(", sayfa {} / {}  (← → ile çevir)", self.page + 1, self.pages);
        }
        g.text(&about, &g.label, rect(22.0, 30.0, close.left - 40.0, 18.0), p.faint);
        g.fill(close, round(10.0, 28.0), p.text.alpha(0.05));
        hover_fill(g, close, 10.0, lit(Over::Close));
        g.text("Geri", &g.middle, close, p.faint);
        g.fill(body, round(14.0, 400.0), p.text.alpha(0.04));
        let (w, h) = (body.right - body.left, body.bottom - body.top);
        match &self.inside {
            None => g.text("Bakıyorum…", &g.middle, body, p.faint),
            Some(Shown::Nothing) => g.text("Bunun içi gösterilemiyor. Enter ile açabilirsin.", &g.middle, body, p.faint),
            Some(Shown::Paper(paper)) => g.clip(body, || paper.paint(g, body, self.slide.x)),
            // PDF sayfası pikseli pikseline: ölçeklenmez, tam piksele oturur
            Some(Shown::Picture(b)) if self.asked.as_ref().is_some_and(|a| a.path.to_lowercase().ends_with(".pdf")) => g.clip(body, || {
                let real = unsafe { b.GetSize() };
                let (pw, ph) = (real.width / g.scale, real.height / g.scale);
                let snap = |v: f32| (v * g.scale).round() / g.scale;
                let y = if ph < h { (h - ph) / 2.0 } else { -self.slide.x };
                g.image(b, rect(snap(body.left + (w - pw) / 2.0), snap(body.top + y), pw, ph), 1.0);
            }),
            Some(Shown::Model(v)) => v.draw(g, body),
            Some(Shown::Picture(b)) => {
                let real = unsafe { b.GetSize() };
                let k = (w / real.width.max(1.0)).min(h / real.height.max(1.0)).min(1.0 / g.scale);
                let (pw, ph) = (real.width * k, real.height * k);
                let snap = |v: f32| (v * g.scale).round() / g.scale;
                g.image(b, rect(snap(body.left + (w - pw) / 2.0), snap(body.top + (h - ph) / 2.0), pw, ph), 1.0);
            }
            Some(Shown::Lines(lines)) => g.clip(body, || {
                let first = (self.slide.x / LINE).max(0.0) as usize;
                for (n, line) in lines.iter().enumerate().skip(first).take((h / LINE) as usize + 2) {
                    g.text(line, &g.label, rect(body.left + 14.0, body.top + 8.0 + n as f32 * LINE - self.slide.x, w - 28.0, LINE), p.text);
                }
            }),
        }
        let limit = self.slide_limit();
        if limit > 0.0 {
            let size = (h * h / (h + limit)).max(30.0);
            g.fill(rect(body.right - 5.0, body.top + (h - size) * (self.slide.x / limit).clamp(0.0, 1.0), 3.0, size), 1.5, Color(0.5, 0.5, 0.5, 0.6));
        }
        self.paint_bar(g, lit);
    }

    /// Oynat düğmesi, zaman çubuğu, ses.
    fn paint_bar(&self, g: &Gfx, lit: impl Fn(Over) -> f32) {
        let p = pal();
        if !self.media() {
            return;
        }
        let (button, track) = (self.play_button(), self.track());
        let state = self.player.as_ref().map(Player::state).unwrap_or_default();
        if state.failed {
            let all = rect(16.0, button.top, self.big().0 - 32.0, 34.0);
            return g.text("Windows bunu oynatamıyor. Enter ile kendi programında açabilirsin.", &g.middle, all, p.faint);
        }
        g.fill(button, round(11.0, 34.0), p.accent.alpha(0.2));
        hover_fill(g, button, 11.0, lit(Over::Play));
        g.text(if state.paused || !state.ready { "\u{E768}" } else { "\u{E769}" }, &g.icons, button, p.text);
        let time = |t: f64| format!("{}:{:02}", t as u32 / 60, t as u32 % 60);
        g.text(&time(state.at), &g.middle, rect(button.right + 4.0, track.top, 60.0, 33.0), p.text);
        let (y, w) = ((track.top + track.bottom) / 2.0, track.right - track.left);
        let part = if state.length > 0.0 { (state.at / state.length).clamp(0.0, 1.0) as f32 } else { 0.0 };
        let thick = 4.0 + 2.0 * lit(Over::Seek);
        g.fill(rect(track.left, y - thick / 2.0, w, thick), thick / 2.0, p.text.alpha(0.14));
        g.fill(rect(track.left, y - thick / 2.0, w * part, thick), thick / 2.0, p.accent);
        g.fill(rect(track.left + w * part - 6.0, y - 6.0, 12.0, 12.0), 6.0, p.text);
        g.text(&time(state.length), &g.middle, rect(track.right + 6.0, track.top, 56.0, 33.0), p.faint);
        g.text(&format!("Ses %{:.0}", state.volume * 100.0), &g.middle, rect(track.right + 62.0, track.top, 76.0, 33.0), p.faint);
    }

    fn paint_pane(&self, g: &Gfx, wanted: &mut Vec<Wanted>, lit: impl Fn(Over) -> f32) {
        let p = pal();
        let pane = rect(LIST + 8.0, TOP, PANE + 4.0, VIEW);
        g.fill(pane, round(16.0, VIEW), p.text.alpha(0.045));
        let (x, w) = (LIST + 20.0, PANE - 20.0);
        let Some(i) = self.item() else {
            let text = if self.chosen == OLD && !self.old_open { "Tıklayınca eskiler açılır" } else { "" };
            g.text(text, &g.middle, pane, p.faint);
            return;
        };
        self.picture(g, i, (LARGE as f32 * g.scale) as i32, rect(x, TOP + 12.0, w, 176.0), wanted);
        let name = rect(x, TOP + 196.0, w, 34.0);
        g.clip(name, || g.text(&i.name, &g.para, name, p.text));
        let size = if i.folder { "Klasör".into() } else { size_text((i.size >> 10).max(1) as u32) };
        g.text(&format!("{size}, {}", age(i.time)), &g.label, rect(x, TOP + 234.0, w, 18.0), p.faint);
        if !i.source.is_empty() {
            g.text(&format!("Geldiği yer: {}", i.source), &g.label, rect(x, TOP + 253.0, w, 18.0), p.faint);
        }
        let kept = self.shelved.contains(&i.path);
        let shelf = if kept { ("\u{E73E}", "Rafta") } else { ("\u{E7B8}", "Rafa koy") };
        for (n, (glyph, text)) in [("\u{E8A7}", "Aç"), shelf, ("\u{E8B7}", "Klasörde göster"), ("\u{E74D}", "Sil")].into_iter().enumerate() {
            let r = self.button(n);
            if !(kept && n == 1) {
                hover_fill(g, r, 10.0, lit(Over::Button(n)));
            }
            g.text(glyph, &g.icons, rect(r.left + 4.0, r.top, 28.0, 32.0), if n == 3 { p.bad } else { p.accent });
            g.text(text, &g.body, rect(r.left + 40.0, r.top, w - 44.0, 31.0), p.text);
        }
    }
}

/// Bugünküler saatiyle, kalanlar kaç gün önce diye.
fn when(t: u32, night: u32) -> String {
    if t < night {
        return age(t);
    }
    let m = (t - night) / 60;
    format!("{:02}:{:02}", m / 60 % 24, m % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    // 23 Aralık Çarşamba, gece yarısı 1000. gün
    const T: Today = Today { midnight: 1000 * DAY, weekday: 2, day: 23, before: 30 };

    fn item(name: &str, days: u32, source: &str) -> Item {
        let end = name.rsplit('.').next().unwrap().to_string();
        let (kind, folded) = (kind_of(&end), fold(name));
        Item { path: name.into(), name: name.into(), folded, end, folder: false, size: 1, time: T.midnight - days * DAY + 60, kind, source: source.into() }
    }

    fn fits(query: &str, i: &Item) -> bool {
        Wish::new(query, &T).fits(i)
    }

    #[test]
    fn download_words() {
        let bill = item("Fatura Kasım.pdf", 5, "mail.example.com"); // cuma, geçen hafta
        for yes in ["geçen hafta inen pdf", "FATURA", "kasım", "bu ay belgeler", "example'dan inen pdf", "pdf'ler", ""] {
            assert!(fits(yes, &bill), "{yes}");
        }
        for no in ["bu hafta pdf", "bugün", "dün", "geçen ay", "görsel", "büyük pdf", "resimler"] {
            assert!(!fits(no, &bill), "{no}");
        }
        assert!(fits("bugün görseller", &item("a.PNG".to_lowercase().as_str(), 0, "")));
        assert!(fits("dün videolarım", &item("k.mp4", 1, "")));
        assert!(fits("geçen ay 3d", &item("k.3mf", 23, "")) && !fits("bu ay", &item("k.3mf", 23, "")));
        assert!(fits("video", &item("video kapak.png", 1, "")));
        assert!(fits("kurulum", &item("a.exe", 1, "")));
    }

    #[test]
    fn download_groups() {
        let of = |days: u32| shelf_of(T.midnight - days * DAY, T.midnight);
        assert_eq!([0, 1, 2, 6, 7, 29, 30].map(of), [0, 1, 2, 2, 3, 3, 4]);
        assert_eq!(shelf_of(T.midnight - 1, T.midnight), 1);
    }

    #[test]
    fn download_site() {
        assert_eq!(site("[ZoneTransfer]\r\nZoneId=3\r\nReferrerUrl=https://www.Site.com/a?x=1\r\nHostUrl=https://cdn.b.com/f"), "site.com");
        assert_eq!(site("HostUrl=blob:https://chatgpt.com/12"), "chatgpt.com");
        assert_eq!(site("HostUrl=about:internet"), "");
        assert_eq!(site(""), "");
    }
}
