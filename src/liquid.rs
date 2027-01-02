use crate::{
    gfx::{rect, Color, Gfx},
    theme,
};
use std::cell::{Cell, RefCell};
use windows::Win32::{
    Foundation::RECT,
    Graphics::Direct2D::{Common::D2D_RECT_F, ID2D1Bitmap},
};

#[derive(Default)]
pub struct Glass {
    origin: Cell<(i32, i32, i32, i32)>,
    pixels: RefCell<Option<Vec<u8>>>,
    wall: RefCell<Option<ID2D1Bitmap>>,
    sheen: RefCell<Option<ID2D1Bitmap>>,
    active: bool,
}

impl Glass {
    pub fn configure(&mut self, style: u8) {
        if style != theme::LIQUID {
            *self = Self::default();
            return;
        }
        if !self.active {
            self.active = true;
            *self.pixels.get_mut() = theme::wall_pixels().map(frost);
        }
    }
    pub fn locate(&self, x: i32, y: i32, m: &RECT) {
        self.origin
            .set((m.left - x, m.top - y, m.right - m.left, m.bottom - m.top));
    }
    pub fn backdrop(&self, g: &Gfx, r: D2D_RECT_F, radius: f32) {
        if let Some(p) = self.pixels.borrow_mut().take() {
            *self.wall.borrow_mut() = g.bitmap(&p, 96, 96);
        }
        let (x, y, w, h) = self.origin.get();
        if w <= 0 || h <= 0 {
            return;
        }
        if let Some(b) = self.wall.borrow().as_ref() {
            let (dx, dy) = g.offset();
            let (cx, cy) = ((r.left + r.right) * 0.5, (r.top + r.bottom) * 0.5);
            // Magnify around the pane centre, independent of monitor DPI.
            let k = 1.12;
            let area = rect(
                cx + (x as f32 / g.scale - dx - cx) * k,
                cy + (y as f32 / g.scale - dy - cy) * k,
                w as f32 / g.scale * k,
                h as f32 / g.scale * k,
            );
            g.texture(b, area, r, radius, 0.48);
        }
    }
    pub fn glint(&self,g:&Gfx,r:D2D_RECT_F,radius:f32,t:f32,on:f32){
        let w=r.right-r.left;
        let len=w*0.32;
        let x=r.left+w*(0.34+t*0.54);
        for i in 0..5{
            let k=i as f32;
            let ink=Color(0.82,0.96,1.,on*(0.09+0.055*k));
            g.clip(rect(x+k,r.top,(len-2.*k).max(1.),(r.bottom-r.top)*0.46),||{
                g.outline(r,radius,1.+(4.-k)*0.75,ink);
            });
        }
        g.clip(rect(r.left+r.right-x-len,r.bottom-6.,len,7.),||{
            g.outline(r,radius,2.,Color(0.43,0.84,1.,0.58*on));
        });
    }
    pub fn light(&self, g: &Gfx, r: D2D_RECT_F, radius: f32) {
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        if w < 6. || h < 6. {
            return;
        }
        let mut sheen = self.sheen.borrow_mut();
        if sheen.is_none() {
            let mut pixels = Vec::with_capacity(64 * 32 * 4);
            for j in 0..32 {
                for i in 0..64 {
                    let x = i as f32 / 63.;
                    let y = j as f32 / 31.;
                    let top = (1. - y).powi(6) * (0.22 - 0.12 * x);
                    let reflection = 0.085 * (-48. * (x + 0.22 * y - 0.26).powi(2)).exp();
                    let base = 0.17 * y.powi(5) * x;
                    let a = top + reflection + base;
                    pixels.extend([
                        (255. * a) as u8,
                        (242. * a) as u8,
                        (222. * (top + reflection) + 75. * base) as u8,
                        (255. * a) as u8,
                    ]);
                }
            }
            *sheen = g.bitmap(&pixels, 64, 32);
        }
        if let Some(b) = sheen.as_ref() {
            g.image_round(b, r, radius);
        }
        let inset = |d| rect(r.left + d, r.top + d, w - 2. * d, h - 2. * d);
        let white = Color(1., 1., 1., 1.);
        g.outline(
            inset(2.),
            (radius - 2.).max(0.),
            1.5,
            Color(0.59, 0.85, 1., 0.11),
        );
        // Two broad reflections fade into opposite sections of the rim.
        for (top, c) in [(true, white), (false, Color(0.54, 0.94, 1., 1.))] {
            let span = (w * 0.68).min(230.);
            let clip = if top {
                rect(r.left, r.top, span, h * 0.46)
            } else {
                rect(r.right - span, r.bottom - h * 0.46, span, h * 0.46)
            };
            g.clip(clip, || {
                g.outline(
                    inset(0.85),
                    (radius - 0.85).max(0.),
                    1.3,
                    c.alpha(if top { 0.44 } else { 0.29 }),
                )
            });
        }
    }
}
fn frost(mut rgba: Vec<u8>) -> Vec<u8> {
    let mut out = rgba.clone();
    for _ in 0..2 {
        for y in 0..96i32 {
            for x in 0..96i32 {
                let mut sums = [0u32; 4];
                for j in -1..=1 {
                    for i in -1..=1 {
                        let k = 4 * ((y + j).clamp(0, 95) * 96 + (x + i).clamp(0, 95)) as usize;
                        for c in 0..4 {
                            sums[c] += rgba[k + c] as u32;
                        }
                    }
                }
                for c in 0..4 {
                    out[4 * (y * 96 + x) as usize + c] = (sums[c] / 9) as u8;
                }
            }
        }
        std::mem::swap(&mut out, &mut rgba);
    }
    rgba
}

#[test]
fn liquid_preview() {
    use crate::{gfx::Surface, shell::Look};
    let mut look = Look::DEFAULT;
    theme::choose(&mut look, theme::LIQUID);
    theme::apply(&look);
    assert_eq!(theme::pal().style, 10);
    let g = Gfx::new(1.).unwrap();
    let s = Surface::new(384, 160).unwrap();
    let mut bg = Vec::new();
    for y in 0..96 {
        for x in 0..96 {
            bg.extend(if (x + y) % 42 < 5 {
                [255u8, 166, 69, 255]
            } else {
                [78, 40, 16, 255]
            });
        }
    }
    let b = g.bitmap(&bg, 96, 96).unwrap();
    *g.glass.pixels.borrow_mut() = Some(frost(bg));
    g.glass.locate(
        0,
        0,
        &RECT {
            left: 0,
            top: 0,
            right: 384,
            bottom: 160,
        },
    );
    g.draw(&s, |g| {
        g.image(&b, rect(0., 0., 384., 160.), 1.);
        for (x, w, label) in [(16., 214., "Liquid Glass"), (240., 128., "18:42")] {
            g.island(rect(x, 54., w, 52.), 0.);
            g.text(label, &g.clock, rect(x, 54., w, 52.), theme::pal().text);
        }
    });
    assert_ne!(s.pixel(53, 54), s.pixel(53, 74));
    if let Some(path) = std::env::var_os("ADALAR_GLASS") {
        let mut rgb = Vec::new();
        for y in 0..s.h {
            for x in 0..s.w {
                rgb.extend(s.pixel(x, y).unwrap());
            }
        }
        std::fs::write(path, rgb).unwrap();
    }
}
