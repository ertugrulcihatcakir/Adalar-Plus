use crate::{
    gfx::{rect, Color, Gfx, Surface},
    shell::Look,
};
use std::time::Instant;
use windows::{
    core::w,
    Win32::{
        Foundation::{HWND, POINT},
        UI::{HiDpi::GetDpiForWindow, WindowsAndMessaging::*},
    },
};

#[derive(Default)]
pub struct Scene(Option<Layer>);
struct Layer {
    hwnd: HWND,
    timer: HWND,
    image: Surface,
    start: Instant,
    y: i32,
}
impl Drop for Layer {
    fn drop(&mut self) {
        unsafe {
            let _ = KillTimer(Some(self.timer), 3);
            let _ = DestroyWindow(self.hwnd);
        }
    }
}
fn walk(t: f32) -> (f32, bool) {
    let phase = (t / 32.).rem_euclid(2.);
    (1. - (1. - phase).abs(), phase > 1.)
}
impl Scene {
    pub fn update(&mut self, timer: HWND, desktop: bool, look: &Look) {
        if !desktop || (!look.snow && look.pet == 0) {
            self.0 = None;
            return;
        }
        unsafe {
            let (w, h) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
            let y = if look.snow { 0 } else { (h - 240).max(0) };
            if self
                .0
                .as_ref()
                .is_some_and(|l| (l.image.w, l.image.h, l.y) == (w, h - y, y))
            {
                return;
            }
            self.0 = None;
            let Ok(image) = Surface::new(w, h - y) else {
                return;
            };
            let Ok(hwnd) = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                w!("STATIC"),
                w!("Adalar Plus"),
                WS_POPUP,
                0,
                y,
                w,
                h - y,
                None,
                None,
                None,
                None,
            ) else {
                return;
            };
            self.0 = Some(Layer {
                hwnd,
                timer,
                image,
                start: Instant::now(),
                y,
            });
            SetTimer(Some(timer), 3, 50, None);
        }
    }
    pub fn paint(&self, g: &mut Gfx, look: &Look) {
        let Some(l) = &self.0 else { return };
        let t = l.start.elapsed().as_secs_f32();
        let (w, h) = (l.image.w as f32, l.image.h as f32);
        let old = g.scale;
        g.scale = 1.;
        g.draw(&l.image, |g| {
            if look.snow {
                for i in 1..=((w * h / 14500.) as u32).clamp(45, 240) {
                    let n = i as f32;
                    let d = (n * 0.618034).fract();
                    let r = 1.1 + d * 3.8;
                    let x = (n * 137.53 + 22. * (t * 0.8 + n).sin() + t * 8.).rem_euclid(w);
                    let y = (n * 313.37 + t * (22. + d * 51.)).rem_euclid(h + 8.) - 5.;
                    let ice = Color(0.9, 0.97, 1., 0.38 + d * 0.53);
                    g.fill(rect(x, y, r, r), r / 2., ice);
                    if i % 11 == 0 {
                        for j in 0..3 {
                            let (a, b) = (j as f32 * std::f32::consts::FRAC_PI_3).sin_cos();
                            let (cx, cy) = (x + r / 2., y + r / 2.);
                            g.line((cx - a * r, cy - b * r), (cx + a * r, cy + b * r), 1.2, ice);
                        }
                    }
                }
            }
            if look.pet > 0 {
                let (p, left) = walk(t);
                let x = 18. + p * (w - 110.).max(0.);
                let y = h
                    - (look.height + 20.) * look.size * unsafe { GetDpiForWindow(l.hwnd) } as f32
                        / 96.
                    - 66.;
                pet(g, x.round(), y.round(), left, look.pet == 2, t);
            }
        });
        g.scale = old;
        g.push(l.hwnd, &l.image, POINT { x: 0, y: l.y }, 1.);
        unsafe {
            if !IsWindowVisible(l.hwnd).as_bool() {
                let _ = ShowWindow(l.hwnd, SW_SHOWNOACTIVATE);
            }
        }
    }
}

// Original pixel sprites. Mirror the whole pose when the pet turns.
fn pet(g: &Gfx, x: f32, y: f32, left: bool, dog: bool, t: f32) {
    let step = (t * 6.) as usize % 4;
    let ink = Color(0.13, 0.1, 0.16, 1.);
    let fur = if dog {
        Color(0.69, 0.37, 0.2, 1.)
    } else {
        Color(1., 0.61, 0.21, 1.)
    };
    let cream = Color(1., 0.94, 0.79, 1.);
    let dark = Color(0.46, 0.23, 0.16, 1.);
    let scarf = Color(0.04, 0.76, 0.72, 1.);
    let mut rows = [
        "..........#.....#..",
        "..........##...##..",
        ".........#ff###ff#.",
        ".........#fffffff#.",
        ".........#f#fff#f#.",
        ".........#f#ccc#f#.",
        "..........#cc#cc#..",
        ".....######ccccc#..",
        "....#fffffttttt#...",
        "...#ffdfdfffct#....",
        "...#ffdfdfffcc#....",
        "...#ffffffffcc#....",
        "....#ff####ff#.....",
    ];
    if dog {
        rows[..5].copy_from_slice(&[
            "...........#####...",
            "..........#fffff#..",
            ".........#ddffffd#.",
            "........#dddffffdd#",
            "........#dd#fff#dd#",
        ]);
    }
    if t % 4.3 < 0.16 {
        rows[4] = ".........#fffffff#.";
    }
    let block = |a: usize, b: usize, c| {
        g.fill(
            rect(
                x + 4. * (if left { 18 - a } else { a }) as f32,
                y + 4. * b as f32,
                4.,
                4.,
            ),
            0.,
            c,
        )
    };
    g.fill(rect(x + 9., y + 57., 55., 6.), 3., ink.alpha(0.35));
    for i in 0..6 {
        let a = if i < 3 {
            3 - i
        } else {
            1 + usize::from(step < 2)
        };
        let b = 10 - i;
        block(a, b, ink);
        block(a, b - 1, if i == 5 { cream } else { fur });
    }
    for (b, row) in rows.iter().enumerate() {
        for (a, c) in row.bytes().enumerate() {
            block(
                a,
                b + step % 2,
                match c {
                    b'#' => ink,
                    b'f' => fur,
                    b'c' => cream,
                    b'd' => dark,
                    b't' => scarf,
                    _ => continue,
                },
            );
        }
    }
    for (i, a) in [5, 7, 11, 13].into_iter().enumerate() {
        let lift = usize::from((step + i) % 4 == 0);
        block(a, 13, fur);
        block(a, 14 - lift, cream);
        block(a + 1, 14 - lift, cream);
    }
}

#[test]
fn turns_at_edges() {
    assert_eq!(walk(0.), (0., false));
    assert_eq!(walk(32.).0, 1.);
    assert_eq!(walk(48.), (0.5, true));
    assert_eq!(walk(64.), walk(0.));
}
