use crate::{
    gfx::{rect, Color, Gfx, Surface},
    shell::{self, AppWindow, Look},
};
use std::time::Instant;
use windows::{
    core::w,
    Win32::{
        Foundation::{HWND, POINT, RECT},
        UI::{HiDpi::GetDpiForWindow, WindowsAndMessaging::*},
    },
};

#[derive(Default)]
pub struct Scene {
    layer: Option<Layer>,
    start: Option<Instant>,
}
struct Sprite(HWND);
impl Drop for Sprite {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}
impl Sprite {
    fn new() -> Option<Self> {
        unsafe {
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                w!("STATIC"),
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
            .ok()
            .map(Self)
        }
    }
    fn place(&self, x: i32, y: i32, initial: bool) {
        unsafe {
            let flags = SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER;
            if initial || !IsWindowVisible(self.0).as_bool() || IsIconic(self.0).as_bool() {
                if IsIconic(self.0).as_bool() {
                    let _ = ShowWindow(self.0, SW_SHOWNOACTIVATE);
                }
                let _ = SetWindowPos(
                    self.0,
                    Some(HWND_BOTTOM),
                    x,
                    y,
                    0,
                    0,
                    flags | SWP_SHOWWINDOW,
                );
            } else {
                let _ = SetWindowPos(self.0, None, x, y, 0, 0, flags | SWP_NOZORDER);
            }
        }
    }
}
struct Layer {
    timer: HWND,
    size: (i32, i32),
    flakes: Vec<Sprite>,
    pet: Option<(Sprite, Surface)>,
    first: bool,
}
impl Drop for Layer {
    fn drop(&mut self) {
        unsafe {
            let _ = KillTimer(Some(self.timer), 3);
        }
    }
}
fn walk(t: f32) -> (f32, bool) {
    let phase = (t / 32.).rem_euclid(2.);
    (1. - (1. - phase).abs(), phase > 1.)
}

// Subtract visible app rectangles from the primary desktop, including snapped pairs.
fn covered(screen: RECT, windows: impl Iterator<Item = RECT>) -> bool {
    let mut visible = vec![screen];
    let mut next = Vec::new();
    for r in windows {
        for a in visible.drain(..) {
            let (l, t, b, h) = (
                a.left.max(r.left),
                a.top.max(r.top),
                a.right.min(r.right),
                a.bottom.min(r.bottom),
            );
            if l >= b || t >= h {
                next.push(a);
                continue;
            }
            if a.left < l {
                next.push(RECT { right: l, ..a });
            }
            if a.right > b {
                next.push(RECT { left: b, ..a });
            }
            if a.top < t {
                next.push(RECT {
                    left: l,
                    right: b,
                    bottom: t,
                    ..a
                });
            }
            if a.bottom > h {
                next.push(RECT {
                    left: l,
                    right: b,
                    top: h,
                    ..a
                });
            }
        }
        if next.is_empty() {
            return true;
        }
        std::mem::swap(&mut visible, &mut next);
    }
    false
}
impl Scene {
    pub fn update(&mut self, timer: HWND, open: &[AppWindow], look: &Look) {
        if !look.snow && look.pet == 0 {
            self.layer = None;
            return;
        }
        let (w, h) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
        let bounds = RECT {
            left: 0,
            top: 0,
            right: w,
            bottom: h,
        };
        let windows = open
            .iter()
            .filter(|a| unsafe { !IsIconic(a.hwnd).as_bool() })
            .map(|a| shell::window_rect(a.hwnd));
        if covered(bounds, windows) {
            self.layer = None;
            return;
        }
        if self.layer.as_ref().is_some_and(|l| {
            l.size == (w, h)
                && l.flakes.is_empty() == !look.snow
                && l.pet.is_some() == (look.pet > 0)
        }) {
            return;
        }
        self.layer = None;
        let mut flakes = Vec::new();
        if look.snow {
            for _ in 0..(w * h / 36000).clamp(32, 72) {
                if let Some(s) = Sprite::new() {
                    flakes.push(s)
                }
            }
        }
        let pet = if look.pet > 0 {
            Sprite::new().zip(Surface::new(80, 66).ok())
        } else {
            None
        };
        self.start.get_or_insert_with(Instant::now);
        self.layer = Some(Layer {
            timer,
            size: (w, h),
            flakes,
            pet,
            first: true,
        });
        unsafe {
            SetTimer(Some(timer), 3, if crate::extras::enabled(crate::extras::ECO){100}else{60}, None);
        }
    }
    pub fn paint(&mut self, g: &mut Gfx, look: &Look) {
        let (Some(l), Some(start)) = (&mut self.layer, self.start) else {
            return;
        };
        let t = start.elapsed().as_secs_f32();
        let (w, h) = (l.size.0 as f32, l.size.1 as f32);
        let old = g.scale;
        g.scale = 1.;
        // Upload each snow sprite only once. Subsequent frames change positions only.
        let tile = if l.first && !l.flakes.is_empty() {
            Surface::new(12, 12).ok()
        } else {
            None
        };
        for (i, s) in l.flakes.iter().enumerate() {
            let n = (i + 1) as f32;
            let d = (n * 0.618034).fract();
            let x = (n * 137.53 + 22. * (t * 0.8 + n).sin() + t * 8.).rem_euclid(w - 12.) as i32;
            let y = (n * 313.37 + t * (22. + d * 51.)).rem_euclid(h + 12.) as i32 - 12;
            if let Some(tile) = &tile {
                let r = 1.5 + d * 3.8;
                let ice = Color(0.9, 0.97, 1., 0.38 + d * 0.53);
                g.draw(tile, |g| {
                    g.fill(rect(6. - r / 2., 6. - r / 2., r, r), r / 2., ice);
                    if i % 7 == 0 {
                        for j in 0..3 {
                            let (a, b) = (j as f32 * std::f32::consts::FRAC_PI_3).sin_cos();
                            g.line((6. - a * r, 6. - b * r), (6. + a * r, 6. + b * r), 1.2, ice);
                        }
                    }
                });
                g.push(s.0, tile, POINT { x, y }, 1.);
            }
            s.place(x, y, l.first);
        }
        if let Some((s, img)) = &l.pet {
            let (p, left) = walk(t);
            let x = (18. + p * (w - 110.).max(0.)).round() as i32;
            let y = (h
                - (look.height + 20.) * look.size * unsafe { GetDpiForWindow(s.0) } as f32 / 96.
                - 66.)
                .round() as i32;
            let y = y - hop(look.pet, t);
            g.draw(img, |g| draw_pet(g, left, look.pet, t));
            g.push(s.0, img, POINT { x, y }, 1.);
            if l.first || unsafe { !IsWindowVisible(s.0).as_bool() || IsIconic(s.0).as_bool() } {
                s.place(x, y, true);
            }
        }
        l.first = false;
        g.scale = old;
    }
}
#[test]
fn desktop_occlusion() {
    let screen = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
    };
    let left = RECT {
        right: 960,
        ..screen
    };
    assert!(!covered(
        screen,
        [
            left,
            RECT {
                left: 961,
                ..screen
            }
        ]
        .into_iter()
    ));
    assert!(covered(
        screen,
        [
            left,
            RECT {
                left: 960,
                ..screen
            }
        ]
        .into_iter()
    ));
    assert!(covered(screen, [screen].into_iter()));
    assert!(!covered(screen, std::iter::empty()));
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
pub const PETS: [&str; 9] = [
    "Petsiz", "Kedi", "Köpek", "Tavşan", "Tilki", "Panda", "Penguen", "Civciv", "Kurbağa",
];

// The last row contains the feet. Eyes blink independently of the walk cycle.
const FRIENDS: [&[&str]; 6] = [
    &[
        ".......##..##",
        "......#ww##ww#",
        "......#wp##pw#",
        "......#wp##pw#",
        "......#wwwwww##",
        ".....#wwwwwwwww#",
        ".....#wwewwwwew#",
        ".....#wpwwpwwpw#",
        "....##wwwwwwww#",
        "..##ww#tttttt#",
        ".#wwwww#tt#ww#",
        "..##wwwwwwwww#",
        "...#wwwwwwwww#",
        "....#########",
        "....www....www",
    ],
    &[
        "........#......#",
        "........##....##",
        ".......#op####po#",
        ".......#oooooooo#",
        "..###..#ooeoooeo#",
        ".#www#.#wwooooow#",
        ".#wwoo#.#www#ww#",
        "..#ooo####www##",
        "...#ooooooott#",
        "....#ooooooww#",
        "....#ooooooow#",
        ".....########",
        ".....###...###",
    ],
    &[
        ".....###....###",
        "....#####..#####",
        "....###wwwww####",
        ".....#wwwwwwww#",
        "....#ww##www##w#",
        "....#w#h#www#h##",
        "....#ww##w#w##w#",
        "....#wpwwwwwwwp#",
        ".....##wwwwww##",
        "....###ttttt###",
        "...###wwwwww####",
        "....##wwwwww###",
        ".....#########",
        ".....###...###",
    ],
    &[
        ".......#####",
        "......#bbbbb#",
        ".....#bbbbbbb#",
        "....#bbwwbbwwb#",
        "....#bwewwwwwe#",
        "....#bwwwoyoww#",
        "....#bwpwwwwpw#",
        "....#brrrrrrrr#",
        "...#bbwwwrrwwbb#",
        "..#bbwwwwwrwwwbb#",
        "...##wwwwwwwww##",
        "....#bwwwwwwwb#",
        ".....#########",
        ".....ooo...ooo",
    ],
    &[
        "........y.y",
        ".........y",
        ".......#####",
        "......#yyyyy#",
        ".....#yyyyyyy#",
        ".....#yyeyyye#",
        ".....#ypyyooy#",
        "..#..#yyyyyyy#",
        "..#yy#oyyyyyy#",
        "...#yyoooyyy#",
        "....#yyyyyy#",
        ".....######",
        ".....oo..oo",
    ],
    &[
        ".....###...###",
        "....#www#.#www#",
        "....#wew###wew#",
        "....#ggggggggg#",
        "...#ggggggggggg#",
        "...#gpgg###ggpg#",
        "....#ggggggggg#",
        "...#gggccccggg#",
        "..#gg#gccccg#gg#",
        "...##ggccccgg##",
        "....##########",
        "...ggg......ggg",
    ],
];

fn hop(id: u8, t: f32) -> i32 {
    let (rate, height) = match id {
        3 => (1.55, 15.),
        8 => (0.85, 24.),
        7 => (2.5, 5.),
        _ => return 0,
    };
    let phase = (t * rate).fract();
    (height * (4. * phase * (1. - phase) - 0.15))
        .max(0.)
        .round() as i32
}
fn draw_pet(g: &Gfx, left: bool, id: u8, t: f32) {
    if id == 0 {
        return;
    }
    if id <= 2 {
        return pet(g, 0., 0., left, id == 2, t);
    }
    let Some(rows) = FRIENDS.get((id - 3) as usize) else {
        return;
    };
    let phase = (t * if id == 7 { 10. } else { 5. }) as usize % 4;
    let blink = t % 4.3 < 0.15;
    let ink = Color(0.12, 0.10, 0.18, 1.);
    let white = Color(1., 0.97, 0.90, 1.);
    let sway = if id == 6 { [-1, 0, 1, 0][phase] } else { 0 };
    g.fill(rect(13., 59., 50., 5.), 2.5, ink.alpha(0.28));
    for (b, row) in rows.iter().enumerate() {
        let foot = b + 1 == rows.len();
        for (a, c) in row.bytes().enumerate() {
            let col = match c {
                b'#' => ink,
                b'w' => white,
                b'p' => Color(1., 0.57, 0.66, 1.),
                b'e' => ink,
                b'h' => {
                    if blink {
                        ink
                    } else {
                        white
                    }
                }
                b'o' => Color(1., 0.42, 0.10, 1.),
                b'y' => Color(1., 0.83, 0.20, 1.),
                b'b' => Color(0.15, 0.24, 0.41, 1.),
                b'r' => Color(1., 0.24, 0.29, 1.),
                b't' => Color(0.02, 0.8, 0.75, 1.),
                b'g' => Color(0.38, 0.83, 0.32, 1.),
                b'c' => Color(0.88, 0.98, 0.52, 1.),
                _ => continue,
            };
            let x = if left { 18 - a } else { a };
            let offset = if !foot && b < 7 { sway } else { 0 };
            let lift = if foot {
                usize::from(!matches!(id, 3 | 8) && (phase == 0 && a < 9 || phase == 2 && a >= 9))
            } else {
                phase % 2
            };
            let y = 15 - rows.len() + b - lift.min(15 - rows.len() + b);
            let eye = c == b'e' && blink;
            g.fill(
                rect(
                    4. * (x as i32 + offset) as f32,
                    4. * y as f32 + if eye { 2. } else { 0. },
                    4.,
                    if eye { 1. } else { 4. },
                ),
                0.,
                col,
            );
        }
    }
}

#[test]
fn pet_gallery() {
    assert_eq!(FRIENDS.len() + 3, PETS.len());
    for rows in FRIENDS {
        assert!(rows.len() <= 15 && rows.iter().all(|r| r.len() <= 19));
    }
    let g = Gfx::new(1.).unwrap();
    let s = Surface::new(4 * 96, 2 * 80).unwrap();
    for (left, t) in [(true, 0.05), (false, 1.65)] {
        g.draw(&s, |g| {
            g.fill(rect(0., 0., 384., 160.), 0., Color(0.29, 0.36, 0.47, 1.));
            for i in 0..8 {
                g.shift((i % 4 * 96 + 8) as f32, (i / 4 * 80 + 8) as f32);
                draw_pet(g, left, i as u8 + 1, t);
            }
        });
        for i in 0..8 {
            let x = i % 4 * 96;
            let y = i / 4 * 80;
            assert!((y..y + 80).any(|b| (x..x + 96).any(|a| s.pixel(a, b) != s.pixel(x, y))));
        }
    }
    if let Some(path) = std::env::var_os("ADALAR_PETS") {
        let mut rgb = Vec::new();
        for y in 0..s.h {
            for x in 0..s.w {
                rgb.extend(s.pixel(x, y).unwrap());
            }
        }
        std::fs::write(path, rgb).unwrap();
    }
}
