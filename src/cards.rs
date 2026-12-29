//! Dock simgesinin üstüne gelince açılan kart: uygulamanın pencereleri canlı küçük görüntüleriyle.
use crate::gfx::*;
use crate::theme::*;
use crate::motion::Spring;
use crate::shell;
use crate::views::*;
use windows::core::BOOL;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;
use windows::Win32::Graphics::Dwm::*;

const PAD: f32 = 8.0;
const TITLE: f32 = 30.0;

struct Card {
    window: HWND,
    title: String,
    picture: isize, // DWM'in canlı görüntüsü; 0: yok
    source: SIZE,
}

pub struct Cards {
    cards: Vec<Card>,
    icon: Option<ID2D1Bitmap>,
    columns: usize,
    width: f32,
    many_screens: bool,
    hover: Option<(usize, u8)>, // (kart, 0: pencere, 1: diğer ekran, 2: kapat)
    glow: Spring,
}

impl Cards {
    pub fn new() -> Cards {
        Cards {
            cards: vec![],
            icon: None,
            columns: 1,
            width: 208.0,
            many_screens: false,
            hover: None,
            glow: Spring::new(0.0, 500.0, 0.0),
        }
    }

    /// `host`: görüntülerin üstüne çizileceği pencere. `room`: ekran genişliği.
    pub fn show(&mut self, host: HWND, windows: &[HWND], icon: Option<ID2D1Bitmap>, room: f32, many_screens: bool) {
        self.clear();
        self.icon = icon;
        self.many_screens = many_screens;
        self.width = if windows.len() > 4 { 168.0 } else { 208.0 };
        self.columns = windows.len().clamp(1, ((room - 60.0) / self.width) as usize);
        for w in windows {
            let mut picture = 0;
            let mut source = SIZE::default();
            unsafe {
                // Simge durumundakinin de son görüntüsü gelir. Hiç açılmamışsa yalnız başlık çubuğu
                // kadardır; onda simge gösterilir.
                if let Ok(p) = DwmRegisterThumbnail(host, *w) {
                    source = DwmQueryThumbnailSourceSize(p).unwrap_or_default();
                    if source.cy > 60 {
                        picture = p;
                    } else {
                        let _ = DwmUnregisterThumbnail(p);
                    }
                }
            }
            self.cards.push(Card { window: *w, title: shell::title(*w), picture, source });
        }
    }

    pub fn clear(&mut self) {
        for c in self.cards.drain(..) {
            if c.picture != 0 {
                unsafe {
                    let _ = DwmUnregisterThumbnail(c.picture);
                }
            }
        }
        self.hover = None;
    }

    pub fn windows(&self) -> Vec<HWND> {
        self.cards.iter().map(|c| c.window).collect()
    }

    /// Başlığı değişen kart varsa true.
    pub fn retitle(&mut self) -> bool {
        self.cards.iter_mut().fold(false, |changed, c| {
            let now = shell::title(c.window);
            let new = now != c.title;
            c.title = now;
            changed || new
        })
    }

    fn picture_height(&self) -> f32 {
        ((self.width - 12.0) * 9.0 / 16.0).round()
    }

    fn cell(&self, i: usize) -> D2D_RECT_F {
        let h = self.picture_height() + TITLE + 8.0;
        rect(PAD + (i % self.columns) as f32 * self.width, PAD + (i / self.columns) as f32 * h, self.width, h)
    }

    fn button(&self, i: usize, which: u8) -> D2D_RECT_F {
        let c = self.cell(i);
        rect(c.right - 8.0 - 26.0 * if which == 2 { 1.0 } else { 2.0 }, c.top + 6.0, 24.0, 24.0)
    }

    fn at(&self, x: f32, y: f32) -> Option<(usize, u8)> {
        let inside = |r: D2D_RECT_F| x >= r.left && x < r.right && y >= r.top && y < r.bottom;
        let i = (0..self.cards.len()).find(|i| inside(self.cell(*i)))?;
        let buttons = if self.many_screens { 1..=2 } else { 2..=2 };
        Some((i, buttons.into_iter().find(|b| inside(self.button(i, *b))).unwrap_or(0)))
    }

    /// Canlı görüntüleri kartlardaki yerine koyar. `edge`: panelin gölge payı.
    pub fn place(&self, scale: f32, edge: f32, alpha: f32) {
        for (i, c) in self.cards.iter().enumerate().filter(|(_, c)| c.picture != 0 && c.source.cx > 0) {
            let cell = self.cell(i);
            let (bw, bh) = (self.width - 12.0, self.picture_height());
            let fit = (bw / c.source.cx as f32).min(bh / c.source.cy as f32);
            let (w, h) = (c.source.cx as f32 * fit, c.source.cy as f32 * fit);
            let x = edge + cell.left + 6.0 + (bw - w) / 2.0;
            let y = edge + cell.top + TITLE + 2.0 + (bh - h) / 2.0;
            let px = |v: f32| (v * scale).round() as i32;
            let props = DWM_THUMBNAIL_PROPERTIES {
                dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_OPACITY,
                rcDestination: RECT { left: px(x), top: px(y), right: px(x + w), bottom: px(y + h) },
                opacity: (alpha.clamp(0.0, 1.0) * 255.0) as u8,
                fVisible: BOOL(1),
                ..Default::default()
            };
            unsafe {
                let _ = DwmUpdateThumbnailProperties(c.picture, &props);
            }
        }
    }
}

impl View for Cards {
    fn size(&self) -> (f32, f32) {
        let rows = self.cards.len().div_ceil(self.columns).max(1);
        let h = self.picture_height() + TITLE + 8.0;
        (self.columns as f32 * self.width + PAD * 2.0, rows as f32 * h + PAD * 2.0)
    }

    fn moved(&mut self, x: f32, y: f32) -> bool {
        let now = self.at(x, y);
        if now == self.hover {
            return false;
        }
        if now.map(|n| n.0) != self.hover.map(|n| n.0) {
            self.glow.jump(0.0);
            self.glow.to = 1.0;
        }
        self.hover = now;
        true
    }

    fn left(&mut self) -> bool {
        self.hover.take().is_some()
    }

    fn step(&mut self, dt: f32) -> bool {
        self.glow.step(dt);
        self.glow.moving()
    }

    fn click(&mut self, x: f32, y: f32) -> Option<Act> {
        let (i, part) = self.at(x, y)?;
        let w = self.cards[i].window;
        Some(match part {
            1 => Act::NextScreen(w),
            2 => Act::Close(vec![w]),
            _ => Act::Focus(w),
        })
    }

    fn paint(&mut self, g: &Gfx) {
        let (w, h) = self.size();
        g.panel(rect(0.0, 0.0, w, h), 18.0);
        for (i, card) in self.cards.iter().enumerate() {
            let c = self.cell(i);
            let on = self.hover.is_some_and(|h| h.0 == i);
            if on {
                let r = rect(c.left + 1.0, c.top + 1.0, c.right - c.left - 2.0, c.bottom - c.top - 2.0);
                hover_fill(g, r, 13.0, self.glow.x);
            }
            if let Some(icon) = &self.icon {
                g.image(icon, rect(c.left + 9.0, c.top + 8.0, 16.0, 16.0), 1.0);
            }
            let buttons = if !on { 0.0 } else if self.many_screens { 54.0 } else { 28.0 };
            let title = rect(c.left + 32.0, c.top + 4.0, self.width - 40.0 - buttons, 24.0);
            g.text(&card.title, &g.label, title, pal().text);
            let picture = rect(c.left + 6.0, c.top + TITLE + 2.0, self.width - 12.0, self.picture_height());
            g.fill(picture, 8.0, Color(0.0, 0.0, 0.0, 0.28));
            if card.picture == 0 {
                let (cx, cy) = ((picture.left + picture.right) / 2.0, (picture.top + picture.bottom) / 2.0);
                if let Some(icon) = &self.icon {
                    g.image(icon, rect(cx - 20.0, cy - 26.0, 40.0, 40.0), 0.75);
                }
                g.text("simge durumunda", &g.small, rect(picture.left, cy + 18.0, self.width - 12.0, 18.0), pal().faint);
            }
            if on {
                for (which, glyph) in [(1, "\u{E8A7}"), (2, "\u{E711}")] {
                    if which == 1 && !self.many_screens {
                        continue;
                    }
                    let r = self.button(i, which);
                    let lit = self.hover == Some((i, which));
                    if lit {
                        g.fill(r, 8.0, if which == 2 { pal().bad.alpha(0.85) } else { pal().text.alpha(0.18) });
                    }
                    g.text(glyph, &g.bolt, r, pal().text);
                }
            }
        }
    }
}
