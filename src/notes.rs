//! Bildirim kartı ve saatin üstündeki panel: bildirimler, altında takvim.
use crate::gfx::*;
use crate::motion::Spring;
use crate::theme::*;
use crate::toasts::Note;
use crate::views::*;
use std::collections::HashMap;
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;

fn within(r: D2D_RECT_F, x: f32, y: f32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

#[derive(Default)]
struct Icons(HashMap<String, Option<ID2D1Bitmap>>);

impl Icons {
    fn paint(&mut self, g: &Gfx, n: &Note, r: D2D_RECT_F) {
        let made = || n.icon.as_ref().and_then(|p| g.bitmap(&p.0, p.1, p.2));
        match self.0.entry(n.aumid.clone()).or_insert_with(made) {
            Some(b) => g.image(b, r, 1.0),
            None => {
                g.fill(r, round(9.0, 40.0), pal().text.alpha(0.09));
                g.text(if n.id == 0 && n.aumid.is_empty() { "\u{EBA0}" } else { "\u{EA8F}" }, &g.icons, r, pal().accent);
            }
        }
    }
}

// ---- Yeni bildirim kartı ----

const WIDTH: f32 = 350.0;

#[derive(Default)]
pub struct Toast {
    pub note: Note,
    lines: usize,
    hover: Option<usize>, // 0: gövde, 1: kapat, 2..: düğmeler
    icons: Icons,
}

impl Toast {
    pub fn set(&mut self, g: &Gfx, note: Note) {
        let width = g.layout(&note.body, &g.para, 20.0).map_or(0.0, |l| l.1);
        self.lines = if note.body.is_empty() { 0 } else { 1 + (width > WIDTH - 78.0) as usize };
        self.note = note;
        self.hover = None;
    }

    pub fn hovered(&self) -> bool {
        self.hover.is_some()
    }

    fn text_height(&self) -> f32 {
        54.0 + self.lines as f32 * 17.0
    }

    fn button(&self, i: usize) -> D2D_RECT_F {
        let each = (WIDTH - 24.0 + 6.0) / self.note.buttons.len() as f32;
        rect(12.0 + i as f32 * each, self.text_height() + 4.0, each - 6.0, 30.0)
    }

    fn at(&self, x: f32, y: f32) -> usize {
        if within(rect(WIDTH - 36.0, 6.0, 30.0, 30.0), x, y) {
            return 1;
        }
        (0..self.note.buttons.len()).find(|i| within(self.button(*i), x, y)).map_or(0, |i| i + 2)
    }
}

impl View for Toast {
    fn size(&self) -> (f32, f32) {
        (WIDTH, self.text_height() + if self.note.buttons.is_empty() { 0.0 } else { 44.0 })
    }

    fn moved(&mut self, x: f32, y: f32) -> bool {
        let now = Some(self.at(x, y));
        std::mem::replace(&mut self.hover, now) != now
    }

    fn left(&mut self) -> bool {
        self.hover.take().is_some()
    }

    fn click(&mut self, x: f32, y: f32) -> Option<Act> {
        Some(match self.at(x, y) {
            0 => Act::NoteOpen(self.note.id, self.note.aumid.clone()),
            1 => Act::NoteDrop(self.note.id),
            n => Act::NotePress(n - 2),
        })
    }

    fn paint(&mut self, g: &Gfx) {
        let (w, h) = self.size();
        let p = pal();
        g.panel(rect(0.0, 0.0, w, h), 18.0);
        self.icons.paint(g, &self.note, rect(14.0, 14.0, 34.0, 34.0));
        let n = &self.note;
        let head = if n.time.is_empty() { n.app.clone() } else { format!("{}  ·  {}", n.app, n.time) };
        g.text(&head, &g.tiny, rect(62.0, 9.0, w - 104.0, 16.0), p.faint);
        g.text(&n.title, &g.value, rect(62.0, 25.0, w - 78.0, 20.0), p.text);
        g.text(&n.body, &g.para, rect(62.0, 45.0, w - 78.0, self.lines as f32 * 17.0 + 1.0), p.text.alpha(0.78));
        if self.hover.is_some() {
            let r = rect(w - 34.0, 8.0, 24.0, 24.0);
            hover_fill(g, r, 8.0, (self.hover == Some(1)) as i32 as f32 * 1.6);
            g.text("\u{E711}", &g.bolt, r, p.faint);
        }
        for (i, name) in n.buttons.iter().enumerate() {
            let on = self.hover == Some(i + 2);
            g.fill(self.button(i), round(9.0, 30.0), p.text.alpha(if on { 0.17 } else { 0.08 }));
            g.text(name, &g.middle, self.button(i), p.text);
        }
    }
}

// ---- Bildirimler + takvim ----

const ROW: f32 = 60.0;
const HEAD: f32 = 40.0;
const SHOWN: f32 = 4.4; // sonuncunun yarım görünmesi kaydırılabildiğini belli eder
const SPACE: f32 = 8.0;

#[derive(PartialEq, Clone, Copy)]
enum Hit {
    Clear,
    Note(usize),
    Close(usize),
}

pub struct Center {
    pub calendar: Calendar,
    pub notes: Vec<Note>,
    scroll: Spring,
    hover: Option<Hit>,
    icons: Icons,
}

impl Center {
    pub fn new() -> Center {
        Center { calendar: Calendar::new(), notes: vec![], scroll: Spring::new(0.0, 380.0, 0.0), hover: None, icons: Icons::default() }
    }

    pub fn open(&mut self) {
        self.calendar = Calendar::new();
        self.scroll.jump(0.0);
        self.hover = None;
    }

    pub fn receive(&mut self, notes: Vec<Note>) {
        self.notes = notes;
        self.scroll.to = self.scroll.to.min(self.limit());
        self.hover = None;
    }

    fn view(&self) -> f32 {
        (self.notes.len() as f32).min(SHOWN) * ROW
    }

    fn limit(&self) -> f32 {
        (self.notes.len() as f32 * ROW - self.view()).max(0.0)
    }

    /// Bildirim bölümünün yüksekliği.
    fn top(&self) -> f32 {
        HEAD + if self.notes.is_empty() { 0.0 } else { self.view() + 8.0 }
    }

    fn at(&self, x: f32, y: f32) -> Option<Hit> {
        let w = self.size().0;
        if y < HEAD {
            return (x > w - 86.0 && !self.notes.is_empty()).then_some(Hit::Clear);
        }
        if y >= HEAD + self.view() {
            return None;
        }
        let y = y - HEAD + self.scroll.x;
        let i = (y / ROW) as usize;
        (i < self.notes.len()).then(|| if x > w - 40.0 && y % ROW < 34.0 { Hit::Close(i) } else { Hit::Note(i) })
    }

    fn below(&self) -> f32 {
        self.top() + SPACE
    }
}

impl View for Center {
    fn size(&self) -> (f32, f32) {
        let (w, h) = self.calendar.size();
        (w, self.below() + h)
    }

    fn moved(&mut self, x: f32, y: f32) -> bool {
        let now = self.at(x, y);
        let below = self.below();
        (std::mem::replace(&mut self.hover, now) != now) | self.calendar.moved(x, y - below)
    }

    fn left(&mut self) -> bool {
        self.hover.take().is_some() | self.calendar.left()
    }

    fn step(&mut self, dt: f32) -> bool {
        self.scroll.step(dt);
        self.scroll.moving() | self.calendar.step(dt)
    }

    fn click(&mut self, x: f32, y: f32) -> Option<Act> {
        match self.at(x, y) {
            Some(Hit::Clear) => Some(Act::NoteClear),
            Some(Hit::Note(i)) => Some(Act::NoteOpen(self.notes[i].id, self.notes[i].aumid.clone())),
            Some(Hit::Close(i)) => Some(Act::NoteDrop(self.notes[i].id)),
            None => self.calendar.click(x, y - self.below()),
        }
    }

    fn wheel_at(&mut self, y: f32, notches: f32) -> bool {
        if y >= self.top() {
            return self.calendar.wheel(notches);
        }
        self.scroll.to = (self.scroll.to - notches * ROW * 1.5).clamp(0.0, self.limit());
        true
    }

    fn paint(&mut self, g: &Gfx) {
        let p = pal();
        let (w, _) = self.size();
        g.panel(rect(0.0, 0.0, w, self.top()), 20.0);
        g.text(if self.notes.is_empty() { "Yeni bildirim yok" } else { "Bildirimler" }, &g.body, rect(18.0, 0.0, 180.0, HEAD), if self.notes.is_empty() { p.faint } else { p.text });
        if !self.notes.is_empty() {
            let r = rect(w - 80.0, 8.0, 68.0, 26.0);
            hover_fill(g, r, 9.0, (self.hover == Some(Hit::Clear)) as i32 as f32);
            g.text("Temizle", &g.middle, r, p.faint);
        }
        let view = self.view();
        let (scroll, hover) = (self.scroll.x, self.hover);
        let icons = &mut self.icons;
        g.clip(rect(4.0, HEAD, w - 8.0, view), || {
            for (i, n) in self.notes.iter().enumerate() {
                let y = HEAD + i as f32 * ROW - scroll;
                if y > HEAD + view || y + ROW < HEAD {
                    continue;
                }
                let on = matches!(hover, Some(Hit::Note(h) | Hit::Close(h)) if h == i);
                hover_fill(g, rect(8.0, y + 1.0, w - 16.0, ROW - 2.0), 12.0, on as i32 as f32);
                icons.paint(g, n, rect(17.0, y + 10.0, 26.0, 26.0));
                let wide = w - 70.0;
                g.text(&format!("{}  ·  {}", n.app, n.time), &g.tiny, rect(54.0, y + 5.0, wide - 26.0, 15.0), p.faint);
                g.text(&n.title, &g.label, rect(54.0, y + 20.0, wide, 17.0), p.text);
                g.text(&n.body, &g.tiny, rect(54.0, y + 37.0, wide, 16.0), p.faint);
                if on {
                    let r = rect(w - 36.0, y + 5.0, 22.0, 22.0);
                    hover_fill(g, r, 7.0, (hover == Some(Hit::Close(i))) as i32 as f32 * 1.6);
                    g.text("\u{E711}", &g.bolt, r, p.faint);
                }
            }
        });
        g.moved_by(0.0, self.below(), || self.calendar.paint(g));
    }
}
