//! Dosya rafı: adaya bırakılan dosyaların yalnız yolu tutulur; dosyanın kendisi yerinden oynamaz.
//! Buradan başka klasöre ya da programa tek tek veya toplu çekilir, hep kopya olarak gider.
use crate::convert;
use crate::gfx::*;
use crate::motion::Spring;
use crate::shell::{self, read_setting, write_setting, SETTINGS};
use crate::theme::*;
use crate::views::*;
use crate::{push, Event};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::Relaxed};
use std::sync::mpsc::{channel, Sender};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;
use windows::Win32::System::Com::*;
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::{MK_LBUTTON, MODIFIERKEYS_FLAGS};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

const PAD: f32 = 12.0;
const COLUMNS: usize = 4;
const CELL: (f32, f32) = (96.0, 104.0);
const TOP: f32 = 44.0;
const FOOT: f32 = 48.0;
const EMPTY: f32 = 96.0;
const ROWS: f32 = 3.0;

type Picture = (Vec<u8>, u32, u32);
static PICTURES: Mutex<Vec<(String, Option<Picture>)>> = Mutex::new(Vec::new());
static CANCEL: AtomicBool = AtomicBool::new(false); // çekerken Esc'e basıldı
static PULLING: AtomicBool = AtomicBool::new(false); // şu an bizden bir şey çekiliyor
static CLOSED: AtomicIsize = AtomicIsize::new(0); // çekilirken bırakılamayacak penceremiz; -1: hiçbiri

struct Item {
    path: String,
    name: String,
    picture: Option<ID2D1Bitmap>,
    gone: bool, // silinmiş, taşınmış ya da diski takılı değil
}

#[derive(PartialEq, Clone, Copy)]
enum Over {
    Item(usize),
    Drop(usize),
    Clear,
    All,
    Convert,
    Phone,
    Send,
}

pub struct Shelf {
    items: Vec<Item>,
    hover: Option<Over>,
    glow: Spring,
    scroll: Spring,
    at: (f32, f32),
    press: Option<(f32, f32)>,
    chosen: Option<usize>,
    last: Option<(Instant, usize)>,
    jobs: Sender<String>,
    pub work: Option<convert::Work>, // süren dönüştürme
}

impl Shelf {
    /// Küçük resim hazır olunca `target` penceresine `message` gelir.
    pub fn new(target: HWND, message: u32) -> Shelf {
        let (jobs, inbox) = channel::<String>();
        let target = target.0 as isize;
        let _ = std::thread::Builder::new().stack_size(512 * 1024).spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            }
            while let Ok(path) = inbox.recv() {
                let picture = shell::thumbnail(&path, 64);
                PICTURES.lock().unwrap().push((path, picture));
                unsafe {
                    let _ = PostMessageW(Some(HWND(target as _)), message, WPARAM(0), LPARAM(0));
                }
            }
        });
        let mut shelf = Shelf {
            items: vec![],
            hover: None,
            glow: Spring::new(0.0, 500.0, 0.0),
            scroll: Spring::new(0.0, 340.0, 0.0),
            at: (0.0, 0.0),
            press: None,
            chosen: None,
            last: None,
            jobs,
            work: None,
        };
        let saved = read_setting(SETTINGS, w!("Raf")).unwrap_or_default();
        shelf.put(saved.lines().map(str::to_string).collect());
        shelf
    }

    pub fn count(&self) -> usize {
        self.items.len()
    }

    fn put(&mut self, paths: Vec<String>) -> usize {
        let before = self.items.len();
        for path in paths {
            if !self.items.iter().any(|i| i.path == path) {
                let name = path.trim_end_matches('\\').rsplit('\\').next().unwrap_or(&path).to_string();
                self.items.push(Item { path, name, picture: None, gone: false });
            }
        }
        self.items.len() - before
    }

    /// Kaç yeni dosya girdi?
    pub fn add(&mut self, paths: Vec<String>) -> usize {
        let new = self.put(paths);
        self.save();
        new
    }

    pub fn remove(&mut self, i: usize) {
        if i < self.items.len() {
            self.items.remove(i);
        }
        (self.hover, self.chosen, self.last) = (None, None, None);
        self.scroll.to = self.scroll.to.min(self.limit());
        self.save();
    }

    pub fn clear(&mut self) {
        self.items.clear();
        self.scroll.jump(0.0);
        (self.hover, self.chosen, self.last) = (None, None, None);
        self.save();
    }

    fn save(&self) {
        write_setting(SETTINGS, w!("Raf"), &self.items.iter().map(|i| i.path.as_str()).collect::<Vec<_>>().join("\n"));
    }

    /// Açılıyor (ya da yeni dosya geldi): eksik resimler istensin.
    pub fn open(&mut self) {
        (self.press, self.hover, self.chosen, self.last) = (None, None, None, None);
        for i in &mut self.items {
            i.gone = !Path::new(&i.path).exists();
            if i.picture.is_none() && !i.gone {
                let _ = self.jobs.send(i.path.clone());
            }
        }
    }

    pub fn receive(&mut self, g: &Gfx) {
        for (path, picture) in PICTURES.lock().unwrap().drain(..) {
            if let (Some(i), Some((p, w, h))) = (self.items.iter_mut().find(|i| i.path == path), picture) {
                i.picture = g.bitmap(&p, w, h);
            }
        }
    }

    /// Biri ya da hepsi; diskte bulunmayanlar hariç.
    pub fn paths(&self, which: Option<usize>) -> Vec<String> {
        let wanted = |n: usize| which.is_none_or(|w| w == n);
        self.items.iter().enumerate().filter(|(n, i)| wanted(*n) && Path::new(&i.path).exists()).map(|(_, i)| i.path.clone()).collect()
    }

    pub fn chosen(&self) -> Option<usize> {
        self.chosen
    }

    pub fn let_go(&mut self) {
        self.press = None;
    }

    fn rows(&self) -> f32 {
        self.items.len().div_ceil(COLUMNS) as f32
    }

    fn view(&self) -> f32 {
        if self.items.is_empty() { EMPTY } else { self.rows().min(ROWS) * CELL.1 }
    }

    fn limit(&self) -> f32 {
        ((self.rows() - ROWS) * CELL.1).max(0.0)
    }

    fn cell(&self, i: usize) -> D2D_RECT_F {
        let (x, y) = ((i % COLUMNS) as f32 * CELL.0, (i / COLUMNS) as f32 * CELL.1);
        rect(PAD + x, TOP + y - self.scroll.x, CELL.0, CELL.1)
    }

    fn clear_button(&self) -> D2D_RECT_F {
        rect(self.size().0 - PAD - 68.0, 9.0, 68.0, 28.0)
    }

    fn all_bar(&self) -> D2D_RECT_F {
        let right = if self.work.is_some() { 0.0 } else { 98.0 + 124.0 };
        rect(PAD, TOP + self.view() + 4.0, self.size().0 - PAD * 2.0 - right, 34.0)
    }

    fn convert_button(&self) -> D2D_RECT_F {
        rect(self.size().0 - PAD - 92.0 - 124.0, TOP + self.view() + 4.0, 92.0, 34.0)
    }

    fn send_button(&self) -> D2D_RECT_F {
        rect(self.size().0 - PAD - 118.0, TOP + self.view() + 4.0, 118.0, 34.0)
    }

    fn phone_button(&self) -> D2D_RECT_F {
        let right = if self.items.is_empty() { PAD } else { PAD + 72.0 };
        rect(self.size().0 - right - 112.0, 9.0, 112.0, 28.0)
    }

    fn at(&self, x: f32, y: f32) -> Option<Over> {
        let within = |r: D2D_RECT_F| x >= r.left && x < r.right && y >= r.top && y < r.bottom;
        if within(self.phone_button()) {
            return Some(Over::Phone);
        }
        if self.items.is_empty() {
            return None;
        }
        if self.work.is_none() && within(self.convert_button()) {
            return Some(Over::Convert);
        }
        if self.work.is_none() && within(self.send_button()) {
            return Some(Over::Send);
        }
        if within(self.clear_button()) {
            return Some(Over::Clear);
        }
        if within(self.all_bar()) {
            return Some(Over::All);
        }
        if !(TOP..TOP + self.view()).contains(&y) {
            return None;
        }
        let i = (0..self.items.len()).find(|i| within(self.cell(*i)))?;
        let r = self.cell(i);
        Some(if x > r.right - 28.0 && y < r.top + 28.0 { Over::Drop(i) } else { Over::Item(i) })
    }
}

impl View for Shelf {
    fn size(&self) -> (f32, f32) {
        let foot = if self.items.is_empty() { PAD } else { FOOT };
        (CELL.0 * COLUMNS as f32 + PAD * 2.0, TOP + self.view() + foot)
    }

    fn moved(&mut self, x: f32, y: f32) -> bool {
        self.at = (x, y);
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
        self.glow.moving() || self.scroll.moving()
    }

    fn down(&mut self, x: f32, y: f32) -> Option<Act> {
        self.hover = self.at(x, y);
        self.press = self.hover.map(|_| (x, y));
        None
    }

    fn drag(&mut self, _: f32) -> Option<Act> {
        let (x, y) = self.press?;
        if (self.at.0 - x).hypot(self.at.1 - y) < 6.0 {
            return None;
        }
        self.press = None;
        match self.hover? {
            Over::Item(i) => Some(Act::ShelfPull(Some(i))),
            Over::All if self.work.is_none() => Some(Act::ShelfPull(None)),
            _ => None,
        }
    }

    fn click(&mut self, x: f32, y: f32) -> Option<Act> {
        self.press.take()?; // sürüklemenin sonundaki bırakış tıklama değil
        match self.at(x, y)? {
            Over::Item(i) => {
                self.chosen = Some(i);
                if self.last.take().is_some_and(|(t, n)| n == i && t.elapsed() < Duration::from_millis(500)) {
                    return Some(Act::OpenFile(self.items[i].path.clone()));
                }
                self.last = Some((Instant::now(), i));
                None
            }
            Over::Drop(i) => Some(Act::ShelfDrop(i)),
            Over::Clear => Some(Act::ShelfClear),
            Over::All => self.work.is_some().then_some(Act::ConvertStop),
            Over::Convert => Some(Act::ConvertMenu),
            Over::Phone => Some(Act::Phone),
            Over::Send => Some(Act::PhoneSend),
        }
    }

    fn right(&mut self, x: f32, y: f32) -> Option<Act> {
        match self.at(x, y)? {
            Over::Item(i) if !self.items[i].gone => Some(Act::Locate(self.items[i].path.clone())),
            _ => None,
        }
    }

    fn wheel(&mut self, notches: f32) -> bool {
        self.scroll.to = (self.scroll.to - notches * CELL.1).clamp(0.0, self.limit());
        true
    }

    fn paint(&mut self, g: &Gfx) {
        let (w, h) = self.size();
        let p = pal();
        g.panel(rect(0.0, 0.0, w, h), 20.0);
        g.text("Dosya rafı", &g.value, rect(PAD + 8.0, 9.0, 160.0, 28.0), p.text);
        let glow = self.glow.x;
        let lit = |o: Over| if self.hover == Some(o) { glow } else { 0.0 };
        hover_fill(g, self.phone_button(), 9.0, lit(Over::Phone));
        g.text("Telefondan al", &g.middle, self.phone_button(), p.faint);
        if self.items.is_empty() {
            g.text("\u{E7B8}", &g.icons, rect(0.0, TOP + 14.0, w, 24.0), p.accent);
            g.text("Dosyaları tutup adalardan birinin üstüne bırak.", &g.middle, rect(PAD, TOP + 44.0, w - PAD * 2.0, 22.0), p.faint);
            return;
        }
        hover_fill(g, self.clear_button(), 9.0, lit(Over::Clear));
        g.text("Temizle", &g.middle, self.clear_button(), p.faint);
        g.clip(rect(PAD, TOP, w - PAD * 2.0, self.view()), || {
            for (n, i) in self.items.iter().enumerate() {
                let r = self.cell(n);
                if r.bottom < TOP || r.top > TOP + self.view() {
                    continue;
                }
                let on = lit(Over::Item(n)).max(lit(Over::Drop(n)));
                hover_fill(g, rect(r.left + 2.0, r.top + 2.0, CELL.0 - 4.0, CELL.1 - 4.0), 14.0, if self.chosen == Some(n) { 1.0 } else { on });
                let fade = if i.gone { 0.35 } else { 1.0 };
                match &i.picture {
                    Some(b) => {
                        let size = unsafe { b.GetSize() };
                        let k = 56.0 / size.width.max(size.height).max(1.0);
                        let (pw, ph) = (size.width * k, size.height * k);
                        g.image(b, rect(r.left + (CELL.0 - pw) / 2.0, r.top + 10.0 + (56.0 - ph) / 2.0, pw, ph), fade);
                    }
                    None => g.text("\u{E8A5}", &g.icons, rect(r.left, r.top + 10.0, CELL.0, 56.0), p.faint.alpha(fade)),
                }
                let name = if i.gone { "Yerinde yok" } else { &i.name };
                g.text(name, &g.small, rect(r.left + 8.0, r.top + 72.0, CELL.0 - 16.0, 20.0), p.text.alpha(fade));
                if on > 0.0 {
                    let x = rect(r.right - 26.0, r.top + 6.0, 20.0, 20.0);
                    g.fill(x, 10.0, p.panel.mix(p.accent, 0.5 * lit(Over::Drop(n))));
                    g.text("\u{E711}", &g.bolt, x, p.text);
                }
            }
        });
        let bar = self.all_bar();
        if self.work.is_some() {
            let part = convert::state().part.clamp(0.0, 1.0);
            g.fill(bar, 11.0, p.accent.alpha(0.12));
            g.clip(rect(bar.left, bar.top, (bar.right - bar.left) * part, 34.0), || g.fill(bar, 11.0, p.accent.alpha(0.26)));
            let text = if lit(Over::All) > 0.0 { "Vazgeç".into() } else { format!("Dönüştürülüyor  %{:.0}", part * 100.0) };
            g.text(&text, &g.middle, bar, p.text);
            return;
        }
        let b = self.convert_button();
        g.fill(b, 11.0, p.accent.alpha(0.12 + 0.14 * lit(Over::Convert)));
        g.text("Dönüştür", &g.middle, b, p.text);
        let b = self.send_button();
        g.fill(b, 11.0, p.accent.alpha(0.12 + 0.14 * lit(Over::Send)));
        g.text("Telefona gönder", &g.middle, b, p.text);
        g.fill(bar, 11.0, p.accent.alpha(0.12 + 0.14 * lit(Over::All)));
        let text = if self.items.len() == 1 { "Buradan çek" } else { "Hepsini buradan çek" };
        g.text(text, &g.middle, bar, p.text);
    }
}

// ---- Bırakma ve çekme ----

#[implement(IDropTarget)]
struct Target(HWND);

/// Bu pencerenin üstüne dosya bırakılabilsin.
pub fn accept(h: HWND) {
    let target: IDropTarget = Target(h).into();
    unsafe {
        let _ = RegisterDragDrop(h, &target);
    }
}

pub fn refuse(h: HWND) {
    unsafe {
        let _ = RevokeDragDrop(h);
    }
}

const FILES: FORMATETC = FORMATETC {
    cfFormat: CF_HDROP.0,
    ptd: std::ptr::null_mut(),
    dwAspect: DVASPECT_CONTENT.0,
    lindex: -1,
    tymed: TYMED_HGLOBAL.0 as u32,
};

fn files_in(data: &IDataObject) -> Vec<String> {
    unsafe {
        let Ok(mut medium) = data.GetData(&FILES) else { return vec![] };
        let drop = HDROP(medium.u.hGlobal.0);
        let all = (0..DragQueryFileW(drop, u32::MAX, None))
            .map(|i| {
                let mut name = vec![0u16; DragQueryFileW(drop, i, None) as usize + 1];
                let n = DragQueryFileW(drop, i, Some(&mut name)) as usize;
                String::from_utf16_lossy(&name[..n])
            })
            .filter(|p| !p.is_empty())
            .collect();
        ReleaseStgMedium(&mut medium);
        all
    }
}

/// Taşıma asla kabul edilmez; yoksa kaynak program dosyayı yerinden silebilir.
unsafe fn answer(effect: *mut DROPEFFECT, yes: bool) {
    let offered = *effect;
    *effect = match yes {
        true if offered.contains(DROPEFFECT_COPY) => DROPEFFECT_COPY,
        true if offered.contains(DROPEFFECT_LINK) => DROPEFFECT_LINK,
        _ => DROPEFFECT_NONE,
    };
}

thread_local!(static HOLDS_FILES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });

impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, data: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        let closed = PULLING.load(Relaxed) && [-1, self.0 .0 as isize].contains(&CLOSED.load(Relaxed));
        let yes = !closed && data.as_ref().is_some_and(|d| unsafe { d.QueryGetData(&FILES) }.is_ok());
        HOLDS_FILES.set(yes);
        unsafe { answer(effect, yes) };
        if yes {
            push(Event::Carry(Some(self.0)));
        }
        Ok(())
    }

    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        unsafe { answer(effect, HOLDS_FILES.get()) };
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        push(Event::Carry(None));
        Ok(())
    }

    fn Drop(&self, data: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        let yes = HOLDS_FILES.replace(false);
        unsafe { answer(effect, yes) };
        push(Event::Carry(None));
        if let (true, Some(d)) = (yes, data.as_ref()) {
            push(Event::Put(files_in(d)));
        }
        Ok(())
    }
}

/// Şu an bir şey çekiliyorsa vazgeçirir.
pub fn cancel() -> bool {
    let busy = PULLING.load(Relaxed);
    if busy {
        CANCEL.store(true, Relaxed);
    }
    busy
}

/// Pencerelerimiz odak almadığı için Esc sürüklemeye ulaşmaz; klavye dinleyicimiz haber verir.
#[implement(IDropSource)]
struct Source;

impl IDropSource_Impl for Source_Impl {
    fn QueryContinueDrag(&self, escape: BOOL, keys: MODIFIERKEYS_FLAGS) -> HRESULT {
        if escape.as_bool() || CANCEL.load(Relaxed) {
            DRAGDROP_S_CANCEL
        } else if !keys.contains(MK_LBUTTON) {
            DRAGDROP_S_DROP
        } else {
            S_OK
        }
    }

    fn GiveFeedback(&self, _: DROPEFFECT) -> HRESULT {
        DRAGDROP_S_USEDEFAULTCURSORS
    }
}

/// Dosyaları fareye verir; bırakılana kadar dönmez. Yalnız kopya ve kısayol önerilir.
/// `from_shelf`: zaten rafta, adalara geri bırakılmasın; değilse yalnız çekildiği pencere kapalı.
pub fn pull(h: HWND, paths: &[String], from_shelf: bool) -> Result<()> {
    CLOSED.store(if from_shelf { -1 } else { h.0 as isize }, Relaxed);
    unsafe {
        let mut ids = vec![];
        for p in paths {
            let mut id = std::ptr::null_mut();
            if SHParseDisplayName(&HSTRING::from(p.as_str()), None, &mut id, 0, None).is_ok() {
                ids.push(id as *const _);
            }
        }
        let run = || -> Result<()> {
            let data: IDataObject = SHCreateShellItemArrayFromIDLists(&ids)?.BindToHandler(None, &BHID_DataObject)?;
            let source: IDropSource = Source.into();
            CANCEL.store(false, Relaxed);
            PULLING.store(true, Relaxed);
            let done = SHDoDragDrop(Some(h), &data, &source, DROPEFFECT_COPY | DROPEFFECT_LINK);
            PULLING.store(false, Relaxed);
            done.map(|_| ())
        };
        let done = if ids.is_empty() { Ok(()) } else { run() };
        ids.into_iter().for_each(|id| ILFree(Some(id)));
        done
    }
}
