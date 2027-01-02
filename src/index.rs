//! Dosya adlarının dizini: her disk için bir dosya. Taramayı ayrı bir süreç yapar (belleği bitince geri verir),
//! sonrası değişiklik haberleriyle güncel kalır. Dizin bellekte değil, eşlenmiş dosyada durur.
use crate::start::fold;
use std::collections::{BinaryHeap, HashMap};
use std::fs;
use std::os::windows::fs::MetadataExt;
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Condvar, Mutex, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Threading::*;

const MAGIC: u64 = 0x4144_414C_4152_0002;
const HEAD: usize = 40;
const FOLDER: u8 = 0x80; // `rank` içindeki klasör işareti

/// İçine bakılmayanlar: Windows'un ve geliştirme araçlarının on binlerce dosyası aramayı kirletmesin.
fn skipped(name: &str, at_root: bool) -> bool {
    let n = name.to_lowercase();
    matches!(n.as_str(), "node_modules" | ".git" | "__pycache__" | "appdata" | "system volume information")
        || n.starts_with('$')
        || (at_root && matches!(n.as_str(), "windows" | "recovery"))
}

/// Dizinde olmayan bir yer mi? (`path` klasör)
fn outside(path: &str) -> bool {
    path.split('\\').skip(1).enumerate().any(|(i, n)| skipped(n, i == 0))
}

/// Sonuçlarda geriye düşenler: program dosyaları, derleme çıktıları.
fn junk(name: &str) -> bool {
    let n = name.to_lowercase();
    n.starts_with('.')
        || n.ends_with("cache")
        || matches!(
            n.as_str(),
            "program files" | "program files (x86)" | "programdata" | "target" | "build" | "dist" | "obj" | "venv" | "site-packages" | "library" | "vendor"
                | "temp" | "tmp" | "cache" | "adobetemp" | "vcpkg" | "steamapps"
        )
}

pub fn now() -> u32 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as u32)
}

/// Windows zamanı (1601'den beri 100 ns) → 1970'ten beri saniye.
fn seconds(t: u64) -> u32 {
    (t / 10_000_000).saturating_sub(11_644_473_600) as u32
}

// ---- Tarama (ayrı süreç) ----

struct Found {
    name: String,
    folder: bool,
    child: usize, // klasörse içeriğinin sırası
    size: u32,    // KB
    time: u32,
}

fn enter(f: &fs::Metadata) -> bool {
    // Bulutta duran klasöre girmek onu indirmeye başlatabilir
    f.file_type().is_dir() && f.file_attributes() & 0x40000 == 0
}

fn list(dir: &Path) -> Vec<Found> {
    let Ok(all) = fs::read_dir(dir) else { return vec![] };
    all.flatten()
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            Some(Found {
                name: e.file_name().to_string_lossy().into_owned(),
                folder: m.is_dir(),
                child: if enter(&m) { 0 } else { usize::MAX },
                size: (m.file_size().div_ceil(1024)).min(u32::MAX as u64) as u32,
                time: seconds(m.last_write_time()),
            })
        })
        .collect()
}

/// `--tara C hedef gizli`: diski tarar, dizini yazar.
pub fn scan(args: &[String]) {
    let [drive, target, quiet] = args else { return };
    let quiet = quiet == "1";
    unsafe {
        let _ = SetPriorityClass(GetCurrentProcess(), BELOW_NORMAL_PRIORITY_CLASS);
    }
    struct Work {
        todo: Vec<(usize, PathBuf)>,
        busy: usize,
        dirs: Vec<Vec<Found>>,
    }
    let root = PathBuf::from(format!("\\\\?\\{drive}:\\"));
    let work = Mutex::new(Work { todo: vec![(0, root)], busy: 0, dirs: vec![vec![]] });
    let wake = Condvar::new();
    std::thread::scope(|s| {
        for _ in 0..if quiet { 2 } else { 6 } {
            s.spawn(|| {
                if quiet {
                    unsafe {
                        let _ = SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN); // diski sen kullanırken çekilsin
                    }
                }
                loop {
                    let (id, dir) = {
                        let mut w = work.lock().unwrap();
                        loop {
                            if let Some(next) = w.todo.pop() {
                                w.busy += 1;
                                break next;
                            }
                            if w.busy == 0 {
                                wake.notify_all();
                                return;
                            }
                            w = wake.wait(w).unwrap();
                        }
                    };
                    let mut found = list(&dir);
                    let mut w = work.lock().unwrap();
                    for f in &mut found {
                        if f.folder && f.child == 0 && !skipped(&f.name, id == 0) {
                            f.child = w.dirs.len();
                            w.dirs.push(vec![]);
                            w.todo.push((f.child, dir.join(&f.name)));
                        } else {
                            f.child = usize::MAX;
                        }
                    }
                    w.dirs[id] = found;
                    w.busy -= 1;
                    drop(w);
                    wake.notify_all();
                }
            });
        }
    });
    let dirs = work.into_inner().unwrap().dirs;
    if dirs[0].is_empty() {
        return; // disk okunamadı; eski dizin kalsın
    }
    let _ = write(Path::new(target), &format!("{drive}:"), &dirs);
}

#[derive(Default)]
struct Build {
    parent: Vec<u32>,
    low_at: Vec<u32>,
    name_at: Vec<u32>,
    size: Vec<u32>, // klasörde: içeriğinin bittiği yer
    time: Vec<u32>,
    rank: Vec<u8>, // derinlik | 0x40 önemsiz yer | klasör
    low: Vec<u8>,  // aranan, sadeleştirilmiş adlar
    names: Vec<u8>,
}

impl Build {
    fn add(&mut self, parent: u32, name: &str, size: u32, time: u32, rank: u8) -> usize {
        self.parent.push(parent);
        self.low_at.push(self.low.len() as u32);
        self.name_at.push(self.names.len() as u32);
        self.size.push(size);
        self.time.push(time);
        self.rank.push(rank);
        self.low.extend_from_slice(fold(name).as_bytes());
        self.low.push(b'\n');
        self.names.extend_from_slice(name.as_bytes());
        self.parent.len() - 1
    }
}

fn rank_of(name: &str, parent: u8) -> u8 {
    ((parent & 0x3F) + 1).min(24) | if junk(name) { 0x40 } else { parent & 0x40 }
}

/// Klasörün bütün içi ardışık durur; klasör içinde arama bu yüzden yalnız o dilime bakar.
fn write(target: &Path, root: &str, dirs: &[Vec<Found>]) -> std::io::Result<()> {
    let mut b = Build::default();
    b.add(0, root, 0, 0, FOLDER);
    let mut stack = vec![(0usize, 0usize, 0usize)]; // klasör, sıradaki dosyası, dizindeki yeri
    while let Some((dir, next, me)) = stack.pop() {
        let Some(f) = dirs[dir].get(next) else {
            b.size[me] = b.parent.len() as u32;
            continue;
        };
        stack.push((dir, next + 1, me));
        let rank = rank_of(&f.name, b.rank[me]);
        let id = b.add(me as u32, &f.name, f.size, f.time, if f.folder { rank | FOLDER } else { rank });
        if f.child != usize::MAX {
            stack.push((f.child, 0, id));
        } else if f.folder {
            b.size[id] = id as u32 + 1;
        }
    }
    b.low_at.push(b.low.len() as u32);
    b.name_at.push(b.names.len() as u32);
    use std::io::Write;
    let mut out = std::io::BufWriter::new(fs::File::create(target)?);
    for v in [MAGIC, b.parent.len() as u64, b.low.len() as u64, b.names.len() as u64, now() as u64] {
        out.write_all(&v.to_le_bytes())?;
    }
    for v in [&b.parent, &b.low_at, &b.name_at, &b.size, &b.time].into_iter().flatten() {
        out.write_all(&v.to_le_bytes())?;
    }
    [&b.rank, &b.low, &b.names].into_iter().try_for_each(|part| out.write_all(part))?;
    out.flush()
}

// ---- Eşlenmiş dizin ----

struct Map {
    view: *const u8,
    size: usize,
    count: usize,
    low: usize, // sadeleştirilmiş adların uzunluğu
}

// Yalnız okunur; kaldırılması VOLUMES kilidiyle korunur.
unsafe impl Send for Map {}
unsafe impl Sync for Map {}

impl Drop for Map {
    fn drop(&mut self) {
        unsafe {
            let _ = UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS { Value: self.view as _ });
        }
    }
}

impl Map {
    fn open(path: &Path) -> Option<Map> {
        let file = fs::File::open(path).ok()?;
        let size = file.metadata().ok()?.len() as usize;
        if size < HEAD {
            return None;
        }
        unsafe {
            let handle = HANDLE(file.as_raw_handle() as _);
            let mapping = windows::core::Owned::new(CreateFileMappingW(handle, None, PAGE_READONLY, 0, 0, None).ok()?);
            let view = MapViewOfFile(*mapping, FILE_MAP_READ, 0, 0, 0).Value as *const u8;
            if view.is_null() {
                return None;
            }
            let head = std::slice::from_raw_parts(view as *const u64, 5);
            let m = Map { view, size, count: head[1] as usize, low: head[2] as usize };
            // Yarım kalmış ya da eski biçimli dosyayı hiç kullanma
            let whole = HEAD as u64 + 21 * head[1] + 8 + head[2] + head[3];
            let ok = head[0] == MAGIC && head[1] > 0 && head[1] < u32::MAX as u64 && whole == size as u64;
            (ok && m.at(1)[m.count] as usize == m.low && m.at(2)[m.count] as u64 == head[3]).then_some(m)
        }
    }

    /// 0: üst klasör, 1: aranan ad yeri, 2: asıl ad yeri, 3: boy, 4: zaman
    fn at(&self, n: usize) -> &[u32] {
        let c = self.count;
        let (from, len) = [(0, c), (c, c + 1), (2 * c + 1, c + 1), (3 * c + 2, c), (4 * c + 2, c)][n];
        unsafe { std::slice::from_raw_parts((self.view.add(HEAD) as *const u32).add(from), len) }
    }

    fn bytes(&self) -> &[u8] {
        let from = HEAD + (5 * self.count + 2) * 4;
        unsafe { std::slice::from_raw_parts(self.view.add(from), self.size - from) }
    }

    fn rank(&self, id: usize) -> u8 {
        self.bytes()[id]
    }

    fn low(&self) -> &[u8] {
        &self.bytes()[self.count..self.count + self.low]
    }

    fn low_name(&self, id: usize) -> &[u8] {
        let at = self.at(1);
        &self.low()[at[id] as usize..at[id + 1] as usize - 1]
    }

    fn name(&self, id: usize) -> String {
        let at = self.at(2);
        let from = self.count + self.low;
        String::from_utf8_lossy(&self.bytes()[from + at[id] as usize..from + at[id + 1] as usize]).into_owned()
    }

    fn path(&self, mut id: usize) -> String {
        let mut parts = vec![];
        while id != 0 {
            parts.push(self.name(id));
            id = self.at(0)[id] as usize;
        }
        parts.push(self.name(0));
        parts.reverse();
        parts.join("\\")
    }

    /// Klasörün dizindeki aralığı.
    fn range(&self, folder: &str) -> Option<(usize, usize)> {
        let (parent, ends) = (self.at(0), self.at(3));
        let mut id = 0;
        for part in folder.split('\\').skip(1).filter(|p| !p.is_empty()) {
            let (want, end) = (fold(part), ends[id] as usize);
            let mut i = id + 1;
            id = loop {
                if i >= end {
                    return None;
                }
                debug_assert_eq!(parent[i] as usize, id);
                let dir = self.rank(i) & FOLDER != 0;
                if dir && self.low_name(i) == want.as_bytes() && self.name(i).to_lowercase() == part.to_lowercase() {
                    break i;
                }
                i = if dir { ends[i] as usize } else { i + 1 };
            };
        }
        Some((id + 1, ends[id] as usize))
    }
}

// ---- Arama ----

pub const KINDS: [&str; 5] = ["Hepsi", "Klasör", "Resim", "Belge", "Video, ses"];
const ENDS: [&[&str]; 5] = [
    &[],
    &[],
    &["jpg", "jpeg", "png", "gif", "webp", "bmp", "svg", "psd", "heic", "tif", "tiff", "ico", "avif"],
    &["pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "txt", "md", "csv", "rtf", "odt", "epub"],
    &["mp4", "mkv", "mov", "avi", "webm", "mp3", "wav", "flac", "m4a", "ogg", "wmv", "aac"],
];

#[derive(Clone, Default, Debug)]
pub struct Hit {
    pub path: String,
    pub folder: bool,
    pub size: u32, // KB
    pub time: u32,
    score: i32,
}

#[derive(Default, Clone)]
struct Wanted {
    words: Vec<String>, // en az biri adda geçer, kalanı üst klasörlerde olabilir
    kind: usize,
    since: u32,
    until: u32,
    bigger: u32, // KB
}

impl Wanted {
    /// "bugün", "dün", "büyük" süzgeçtir; gerisi aranan sözcükler.
    fn new(text: &str, kind: usize, midnight: u32) -> Wanted {
        let mut w = Wanted { kind, until: u32::MAX, ..Default::default() };
        for word in fold(text).split_whitespace() {
            match word {
                "bugun" => w.since = midnight,
                "dun" => (w.since, w.until) = (midnight.saturating_sub(86_400), midnight),
                "buyuk" => w.bigger = 100 * 1024,
                _ => w.words.push(word.into()),
            }
        }
        w
    }

    fn empty(&self) -> bool {
        self.words.is_empty() && self.since == 0 && self.bigger == 0
    }

    fn fits(&self, name: &[u8], folder: bool, size: u32, time: u32) -> bool {
        let filtered = self.since > 0 || self.bigger > 0;
        if (filtered && folder) || time < self.since || time >= self.until || size < self.bigger {
            return false;
        }
        match self.kind {
            0 => true,
            1 => folder,
            k => {
                let end = name.iter().rposition(|c| *c == b'.').map_or(&name[..0], |i| &name[i + 1..]);
                !folder && ENDS[k].iter().any(|e| e.as_bytes() == end)
            }
        }
    }

    /// Küçük olan üstte.
    fn score(&self, name: &[u8], main: usize, rank: u8, size: u32, time: u32, today: u32) -> i32 {
        let mut s = (rank & 0x3F) as i32 * 3 + name.len() as i32 / 4 + if rank & 0x40 != 0 { 120 } else { 0 };
        if let Some(w) = self.words.get(main) {
            let w = w.as_bytes();
            s += 45 * self.words.iter().filter(|o| find(name, o.as_bytes(), 0).is_none()).count() as i32;
            s += match name {
                n if n == w || (n.starts_with(w) && n.get(w.len()) == Some(&b'.') && !n[w.len() + 1..].contains(&b'.')) => 0,
                n if n.starts_with(w) => 60,
                n if n.windows(w.len() + 1).any(|p| !p[0].is_ascii_alphanumeric() && p[0] < 128 && &p[1..] == w) => 90,
                _ => 160,
            };
            let end = name.iter().rposition(|c| *c == b'.').map_or(&name[..0], |i| &name[i + 1..]);
            if !end.is_empty() && self.words.iter().any(|o| o.trim_start_matches('.').as_bytes() == end) {
                s -= 90; // "rapor pdf"
            }
            if end == b"exe" || end == b"lnk" {
                s -= 25; // açılabilir olan
            }
            s -= match today.saturating_sub(time) / 86_400 {
                0..2 => 40,
                2..8 => 30,
                8..32 => 15,
                _ => 0,
            };
        } else if self.bigger > 0 {
            s = -((size / 1024) as i32);
        } else {
            s += (today.saturating_sub(time) / 60) as i32;
        }
        if rank & FOLDER != 0 { s - 12 } else { s }
    }
}

/// `needle`, `from`'dan sonra ilk nerede? İlk ve son harfi 16'şar bayt birden karşılaştırır.
fn find(hay: &[u8], needle: &[u8], mut from: usize) -> Option<usize> {
    use std::arch::x86_64::*;
    let n = needle.len();
    if n == 0 || hay.len() < n {
        return None;
    }
    unsafe {
        let (first, last) = (_mm_set1_epi8(needle[0] as i8), _mm_set1_epi8(needle[n - 1] as i8));
        while from + n + 15 <= hay.len() {
            let a = _mm_loadu_si128(hay.as_ptr().add(from) as _);
            let b = _mm_loadu_si128(hay.as_ptr().add(from + n - 1) as _);
            let mut hits = _mm_movemask_epi8(_mm_and_si128(_mm_cmpeq_epi8(a, first), _mm_cmpeq_epi8(b, last))) as u32;
            while hits != 0 {
                let i = from + hits.trailing_zeros() as usize;
                if &hay[i..i + n] == needle {
                    return Some(i);
                }
                hits &= hits - 1;
            }
            from += 16;
        }
    }
    (from..=hay.len() - n).find(|i| &hay[*i..*i + n] == needle)
}

const KEEP: usize = 150;
type Best = BinaryHeap<(i32, usize)>;

fn scan_part(m: &Map, from: usize, to: usize, w: &Wanted, main: usize, today: u32) -> Best {
    let (parent, at, size, time) = (m.at(0), m.at(1), m.at(3), m.at(4));
    let low = m.low();
    let mut best = Best::new();
    let mut check = |id: usize| {
        let (name, rank) = (m.low_name(id), m.rank(id));
        let folder = rank & FOLDER != 0;
        let bytes = if folder { 0 } else { size[id] };
        if !w.fits(name, folder, bytes, time[id]) {
            return;
        }
        let score = w.score(name, main, rank, bytes, time[id], today);
        if best.len() >= KEEP && best.peek().is_some_and(|b| b.0 <= score) {
            return;
        }
        // Diğer sözcükler üst klasörlerin adında da olabilir: "proje rapor"
        let everywhere = w.words.iter().all(|word| {
            let mut i = id;
            loop {
                if find(m.low_name(i), word.as_bytes(), 0).is_some() {
                    return true;
                }
                if i == 0 {
                    return false;
                }
                i = parent[i] as usize;
            }
        });
        if everywhere {
            best.push((score, id));
            if best.len() > KEEP {
                best.pop();
            }
        }
    };
    let Some(word) = w.words.get(main) else {
        (from..to).for_each(check);
        return best;
    };
    let (mut pos, end, mut id) = (at[from] as usize, at[to] as usize, from);
    while let Some(i) = find(&low[..end], word.as_bytes(), pos) {
        // Hangi dosyanın adı? Çoğunlukla yakındadır: önce katlanarak ilerle, sonra ikiye böl
        let mut step = 1;
        while id + step < to && at[id + step] as usize <= i {
            id += step;
            step *= 2;
        }
        let top = (id + step).min(to);
        id += at[id..top].partition_point(|a| *a as usize <= i) - 1;
        check(id);
        id += 1;
        if id >= to {
            break;
        }
        pos = at[id] as usize;
    }
    best
}

fn scan_all(m: &Map, range: (usize, usize), w: &Wanted, today: u32) -> Vec<(i32, usize)> {
    let (from, to) = range;
    let parts = if to - from > 60_000 { 6 } else { 1 };
    let each = (to - from).div_ceil(parts).max(1);
    let mains = w.words.len().clamp(1, 4);
    let mut all: Vec<(i32, usize)> = if from >= to {
        vec![]
    } else if parts == 1 {
        (0..mains).flat_map(|n| scan_part(m, from, to, w, n, today)).collect()
    } else {
        std::thread::scope(|s| {
            let jobs: Vec<_> = (0..parts)
                .map(|i| (from + i * each, (from + (i + 1) * each).min(to)))
                .filter(|(a, b)| a < b)
                .map(|(a, b)| s.spawn(move || (0..mains).flat_map(|n| scan_part(m, a, b, w, n, today)).collect::<Vec<_>>()))
                .collect();
            jobs.into_iter().flat_map(|j| j.join().unwrap_or_default()).collect()
        })
    };
    all.sort_unstable();
    let mut seen = std::collections::HashSet::new();
    all.retain(|(_, id)| seen.insert(*id)); // iki sözcükle de bulunan
    all.truncate(KEEP);
    all
}

// ---- Diskler ve değişiklikler ----

struct Change {
    path: String,
    now: Option<(bool, u32, u32)>, // klasör mü, KB, zaman; None: silindi
    at: Instant,
}

struct Volume {
    letter: char,
    map: Option<Map>,
    changes: HashMap<String, Change>, // anahtar: küçük harfli yol
}

static VOLUMES: RwLock<Vec<Volume>> = RwLock::new(Vec::new());
const CROWD: usize = 30_000; // bu kadar değişiklik birikince disk yeniden taranır

fn drives() -> Vec<char> {
    ('A'..='Z').filter(|c| unsafe { GetDriveTypeW(&HSTRING::from(format!("{c}:\\"))) } == 3).collect() // DRIVE_FIXED
}

fn home() -> Option<PathBuf> {
    let dir = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Adalar");
    fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

/// Dizinleri açar, eksik ya da eskiyse arka planda taratır.
// Called from the search workers, never the window thread.
fn ensure_index() {
    static READY:std::sync::Once=std::sync::Once::new();
    READY.call_once(|| {
        if !VOLUMES.read().unwrap().is_empty(){return}
        let Some(home) = home() else { return };
        let file = |c: char| home.join(format!("dizin-{c}.bin"));
        let letters = drives();
        let first: Vec<char> = {
            let mut all = VOLUMES.write().unwrap();
            for c in &letters {
                all.push(Volume { letter: *c, map: Map::open(&file(*c)), changes: HashMap::new() });
            }
            all.iter().filter(|v| v.map.is_none()).map(|v| v.letter).collect()
        };
        let _ = std::thread::Builder::new().stack_size(256 * 1024).spawn(move || {
        let file = |c: char| home.join(format!("dizin-{c}.bin"));
        let (tx, rx) = channel();
        for c in letters.iter().copied() {
            let tx = tx.clone();
            let _ = std::thread::Builder::new().stack_size(256 * 1024).spawn(move || watch(c, tx));
        }
        first.iter().for_each(|c| scan_drive(*c, &file(*c), false));
        // Biz kapalıyken değişenler için bir kez daha, bilgisayarın açılışını beklemeden önce değil
        if first.len() < letters.len() {
            std::thread::sleep(Duration::from_secs(90));
        }
        letters.iter().filter(|c| !first.contains(c)).for_each(|c| scan_drive(*c, &file(*c), true));
        while let Ok(c) = rx.recv() {
            std::thread::sleep(Duration::from_secs(60)); // büyük kopyalama bitsin
            while rx.try_recv().is_ok_and(|other| other == c) {}
            scan_drive(c, &file(c), true);
            std::thread::sleep(Duration::from_secs(600));
        }
        });
    });
}

fn scan_drive(c: char, file: &Path, quiet: bool) {
    let begin = Instant::now();
    let fresh = file.with_extension("yeni");
    let Ok(exe) = std::env::current_exe() else { return };
    let mut child = std::process::Command::new(exe);
    child.args(["--tara", &c.to_string()]).arg(&fresh).arg(if quiet { "1" } else { "0" });
    if !child.status().is_ok_and(|s| s.success()) {
        return;
    }
    let mut all = VOLUMES.write().unwrap();
    let Some(v) = all.iter_mut().find(|v| v.letter == c) else { return };
    if Map::open(&fresh).is_none() {
        return;
    }
    v.map = None; // eşliyken üstüne yazılamaz
    let _ = fs::rename(&fresh, file);
    v.map = Map::open(file);
    v.changes.retain(|_, c| c.at >= begin);
}

fn note(all: &mut HashMap<String, Change>, path: String, now: Option<(bool, u32, u32)>) {
    all.insert(path.to_lowercase(), Change { path, now, at: Instant::now() });
}

fn facts(m: &fs::Metadata) -> (bool, u32, u32) {
    (m.is_dir(), m.file_size().div_ceil(1024).min(u32::MAX as u64) as u32, seconds(m.last_write_time()))
}

fn watch(c: char, rescan: Sender<char>) {
    let root = format!("{c}:\\");
    let share = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
    let handle = unsafe {
        CreateFileW(&HSTRING::from(&root), FILE_LIST_DIRECTORY.0, share, None, OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS, None)
    };
    let Ok(dir) = handle else { return };
    let mut buffer = vec![0u32; 96 * 1024];
    loop {
        let mut len = 0;
        let what = FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_DIR_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE;
        if unsafe { ReadDirectoryChangesW(dir, buffer.as_mut_ptr() as _, (buffer.len() * 4) as u32, true, what, Some(&mut len), None, None) }.is_err() {
            return;
        }
        if len == 0 {
            let _ = rescan.send(c); // haberler taştı, neyin değiştiği bilinmiyor
        }
        let mut names: HashMap<String, bool> = HashMap::new(); // yol → adı mı değişti
        let mut at = 0usize;
        while at + 12 <= len as usize {
            let head = &buffer[at / 4..];
            let (next, action, bytes) = (head[0] as usize, head[1], head[2] as usize);
            let text = unsafe { std::slice::from_raw_parts(head.as_ptr().add(3) as *const u16, bytes / 2) };
            let name = String::from_utf16_lossy(text);
            let parent = name.rfind('\\').map_or("", |i| &name[..i]);
            if !outside(&format!("{root}{parent}")) {
                *names.entry(name).or_default() |= action != 3; // FILE_ACTION_MODIFIED
            }
            if next == 0 {
                break;
            }
            at += next;
        }
        let mut news = vec![];
        for (name, renamed) in names {
            let path = format!("{root}{name}");
            let now = fs::symlink_metadata(&path).ok().map(|m| (facts(&m), enter(&m)));
            if now.is_some_and(|(f, _)| f.0) && !renamed {
                continue; // klasörün içi değişti; içindekiler ayrıca haber verir
            }
            if now.is_some_and(|(_, enter)| enter) {
                // Taşınan ya da adı değişen klasörün içindekiler için haber gelmez
                let mut todo = vec![path.clone()];
                while let Some(d) = todo.pop().filter(|_| news.len() < CROWD) {
                    if outside(&d) {
                        continue;
                    }
                    for e in fs::read_dir(&d).into_iter().flatten().flatten() {
                        let (Ok(m), p) = (e.metadata(), e.path().to_string_lossy().into_owned()) else { continue };
                        if enter(&m) {
                            todo.push(p.clone());
                        }
                        news.push((p, Some(facts(&m))));
                    }
                }
            }
            news.push((path, now.map(|n| n.0)));
        }
        if !news.is_empty() {
            let mut all = VOLUMES.write().unwrap();
            if let Some(v) = all.iter_mut().find(|v| v.letter == c) {
                let before = v.changes.len();
                news.into_iter().for_each(|(p, n)| note(&mut v.changes, p, n));
                if before < CROWD && v.changes.len() >= CROWD {
                    let _ = rescan.send(c);
                }
            }
        }
        std::thread::sleep(Duration::from_millis(1500)); // haberler birikir, tek seferde işlenir
    }
}

/// Dizindeki kayıt hâlâ geçerli mi? (Kendisi değişmediyse ve üst klasörü silinmediyse.)
fn stale(changes: &HashMap<String, Change>, path: &str) -> bool {
    if changes.is_empty() {
        return false;
    }
    let low = path.to_lowercase();
    if changes.contains_key(&low) {
        return true;
    }
    low.match_indices('\\').any(|(i, _)| changes.get(&low[..i]).is_some_and(|c| c.now.is_none()))
}

#[derive(Default)]
pub struct Answer {
    pub here: Vec<Hit>, // açık klasörün içinde
    pub all: Vec<Hit>,
    pub ready: bool, // bütün disklerin dizini hazır mı
}

/// `here`: Dosya Gezgini'nde açık klasör. `midnight`: bugünün başı.
pub fn search(text: &str, kind: usize, here: Option<&str>, midnight: u32) -> Answer {
    ensure_index();
    let w = Wanted::new(text, kind, midnight);
    let mut answer = Answer { ready: true, ..Default::default() };
    if w.empty() {
        return answer;
    }
    let today = now();
    let all = VOLUMES.read().unwrap();
    answer.ready = all.iter().all(|v| v.map.is_some());
    for v in all.iter() {
        if let Some(m) = &v.map {
            answer.all.extend(collect(v, m, (1, m.count), &w, today));
        }
        answer.all.extend(changed(v, "", &w, today));
    }
    if let Some(folder) = here.map(|h| h.trim_end_matches('\\')) {
        let v = all.iter().find(|v| folder.to_uppercase().starts_with(v.letter));
        let indexed = v.and_then(|v| Some((v, v.map.as_ref()?))).filter(|_| !outside(folder));
        let range = indexed.and_then(|(_, m)| m.range(folder));
        answer.here = match (indexed, range) {
            (Some((v, m)), Some(r)) => {
                let mut hits = collect(v, m, r, &w, today);
                hits.extend(changed(v, &format!("{}\\", folder.to_lowercase()), &w, today));
                hits
            }
            _ => walk(folder, &w, today), // dizinde yok: doğrudan bak
        };
    }
    for list in [&mut answer.here, &mut answer.all] {
        list.sort_by_key(|h| h.score);
        list.truncate(60);
    }
    answer
}

fn collect(v: &Volume, m: &Map, range: (usize, usize), w: &Wanted, today: u32) -> Vec<Hit> {
    scan_all(m, range, w, today)
        .into_iter()
        .map(|(score, id)| {
            let folder = m.rank(id) & FOLDER != 0;
            Hit { path: m.path(id), folder, size: if folder { 0 } else { m.at(3)[id] }, time: m.at(4)[id], score }
        })
        .filter(|h| !stale(&v.changes, &h.path))
        .collect()
}

/// Dizinden sonra değişenler. `under`: küçük harfli, sonu ters bölülü klasör.
fn changed(v: &Volume, under: &str, w: &Wanted, today: u32) -> Vec<Hit> {
    v.changes.iter().filter(|(k, _)| k.starts_with(under)).filter_map(|(_, c)| judge(&c.path, c.now?, w, today)).collect()
}

fn judge(path: &str, (folder, size, time): (bool, u32, u32), w: &Wanted, today: u32) -> Option<Hit> {
    let low = fold(path);
    let name = low.rsplit('\\').next()?;
    let main = w.words.iter().position(|f| name.contains(f.as_str()));
    if (main.is_none() && !w.words.is_empty()) || !w.words.iter().all(|o| low.contains(o.as_str())) {
        return None;
    }
    if !w.fits(name.as_bytes(), folder, size, time) {
        return None;
    }
    let rank = path.split('\\').skip(1).fold(0, |r, n| rank_of(n, r)) | if folder { FOLDER } else { 0 };
    let size = if folder { 0 } else { size };
    Some(Hit { path: path.into(), folder, size, time, score: w.score(name.as_bytes(), main.unwrap_or(0), rank, size, time, today) })
}

/// Dizine girmeyen klasör (AppData, ağ, takılan disk): kısa süreli doğrudan arama.
fn walk(folder: &str, w: &Wanted, today: u32) -> Vec<Hit> {
    let begin = Instant::now();
    let mut todo = std::collections::VecDeque::from([PathBuf::from(format!("{folder}\\"))]);
    let mut hits = vec![];
    while let Some(d) = todo.pop_front().filter(|_| begin.elapsed().as_millis() < 500) {
        for e in fs::read_dir(&d).into_iter().flatten().flatten() {
            let Ok(m) = e.metadata() else { continue };
            let path = e.path();
            hits.extend(judge(&path.to_string_lossy(), facts(&m), w, today));
            if enter(&m) {
                todo.push_back(path);
            }
        }
    }
    hits
}

/// İlk harfte beklememek için dizini diskten belleğe getirir.
pub fn warm() {
    ensure_index();
    for v in VOLUMES.read().unwrap().iter() {
        if let Some(m) = &v.map {
            std::hint::black_box(m.low().iter().step_by(4096).fold(0u8, |a, b| a ^ b));
        }
    }
}

/// Sınama: hazır dizin dosyasında arama sürelerini yazar.
#[cfg(debug_assertions)]
pub fn bench(dir: &str, words: &[String]) {
    let mut all = VOLUMES.write().unwrap();
    for c in drives() {
        let map = Map::open(&Path::new(dir).join(format!("dizin-{c}.bin")));
        all.extend(map.map(|m| Volume { letter: c, map: Some(m), changes: HashMap::new() }));
    }
    drop(all);
    let mut out = String::new();
    for w in words {
        let (text, here) = w.split_once('@').map_or((w.as_str(), None), |(a, b)| (a, Some(b)));
        let t = Instant::now();
        let a = search(text, 0, here, now() - 40_000);
        out += &format!("{w}: {:.1} ms, burada {}, her yerde {}\n", t.elapsed().as_secs_f32() * 1000.0, a.here.len(), a.all.len());
        a.here.iter().take(3).chain(a.all.iter().take(4)).for_each(|h| out += &format!("    {} {} {}\n", h.score, h.path, h.size));
    }
    let _ = fs::write(Path::new(dir).join("sonuc.txt"), out);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_bytes() {
        let hay = b"bir uzun yazinin icinde aranan sozcuk en sonda: kelebek";
        for word in ["bir", "u", "kelebek", "k", "aranan sozcuk"] {
            let want = std::str::from_utf8(hay).unwrap().find(word);
            assert_eq!(find(hay, word.as_bytes(), 0), want, "{word}");
        }
        assert_eq!(find(hay, b"yok", 0), None);
        assert_eq!(find(b"ab", b"abc", 0), None);
    }

    #[test]
    fn index_round_trip() {
        let base = std::env::temp_dir().join(format!("adalar-sinama-{}", std::process::id()));
        let f = |name: &str, child: usize| Found { name: name.into(), folder: child != 9, child: if child == 9 { usize::MAX } else { child }, size: 5, time: 1000 };
        let dirs = vec![
            vec![f("Projeler", 1), f("not.txt", 9), f("Şişe", 3)],
            vec![f("Yıllık", 2), f("rapor.pdf", 9)],
            vec![f("Rapor 2026.docx", 9), f("ÖZET.md", 9)],
            vec![f("rapor eski.pdf", 9)],
        ];
        write(&base, "Q:", &dirs).unwrap();
        let m = Map::open(&base).unwrap();
        assert_eq!(m.count, 9);
        let look = |text: &str, kind: usize, r: Option<(usize, usize)>| -> Vec<String> {
            let w = Wanted::new(text, kind, 0);
            scan_all(&m, r.unwrap_or((1, m.count)), &w, 2000).into_iter().map(|(_, id)| m.path(id)).collect()
        };
        assert_eq!(look("ozet", 0, None), ["Q:\\Projeler\\Yıllık\\ÖZET.md"]);
        assert_eq!(look("rapor", 0, None).len(), 3);
        assert_eq!(look("rapor", 0, None)[0], "Q:\\Projeler\\rapor.pdf");
        assert_eq!(look("yıllık rapor", 0, None), ["Q:\\Projeler\\Yıllık\\Rapor 2026.docx"]);
        assert_eq!(look("r", 1, None), ["Q:\\Projeler"]);
        assert_eq!(look("rapor", 3, m.range("Q:\\projeler")).len(), 2);
        assert_eq!(look("rapor", 0, m.range("Q:\\şişe")), ["Q:\\Şişe\\rapor eski.pdf"]);
        assert!(m.range("Q:\\yok").is_none());
        let mut changes = HashMap::new();
        note(&mut changes, "Q:\\Projeler".into(), None);
        assert!(stale(&changes, "Q:\\Projeler\\Yıllık\\ÖZET.md") && !stale(&changes, "Q:\\not.txt"));
        drop(m);
        fs::remove_file(base).unwrap();
    }
}
