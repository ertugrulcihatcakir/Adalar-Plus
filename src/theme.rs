//! Renkler ve köşe biçimi: koyu, açık, cam ve duvar kâğıdından renk alan görünüm.
use crate::gfx::Color;
use crate::image;
use crate::shell::Look;
use std::cell::Cell;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const LIGHT: u8 = 1;
pub const GLASS: u8 = 2;
pub const WALLPAPER: u8 = 3;
pub const AURORA: u8 = 4;
pub const LINEN: u8 = 5;
pub const PIXEL: u8 = 6;
pub const COPPER: u8 = 7;
pub const HOLIDAY: u8 = 8;
pub const ARCADE: u8 = 9;
pub const LIQUID: u8 = 10;
pub const THEMES: [&str; 11] = ["Koyu", "Açık", "Cam", "Duvar", "Aurora", "Keten", "Piksel", "Bakır", "Yılbaşı", "Pixel 8-bit", "Liquid Glass"];
pub const SHAPES: [&str; 3] = ["Yumuşak", "Kapsül", "Köşeli"];

/// Vurgu renkleri; ilki duvar kâğıdından gelir.
pub const ACCENTS: usize = 7;
const COLORS: [Color; ACCENTS - 1] = [
    MINT,
    Color(0.40, 0.68, 1.00, 1.0),
    Color(0.69, 0.56, 1.00, 1.0),
    Color(1.00, 0.52, 0.72, 1.0),
    Color(1.00, 0.67, 0.36, 1.0),
    Color(0.92, 0.92, 0.94, 1.0),
];
const MINT: Color = Color(0.45, 0.86, 0.66, 1.0);

#[derive(Clone, Copy)]
pub struct Palette {
    pub style: u8,
    pub surface: Color,
    pub raised: Color, // üstüne gelinen, öne çıkan
    pub panel: Color,
    pub edge: Color,
    pub text: Color,
    pub faint: Color,
    pub good: Color,
    pub warn: Color,
    pub bad: Color,
    pub accent: Color,
    pub on_accent: Color,
    pub shape: u8,
}

thread_local! {
    static NOW: Cell<Palette> = const { Cell::new(DARK) };
    static WALL: Cell<Option<Color>> = const { Cell::new(None) };
}

const DARK: Palette = Palette {
    style: 0,
    surface: Color(0.105, 0.105, 0.118, 1.0),
    raised: Color(0.20, 0.20, 0.225, 1.0),
    panel: Color(0.095, 0.095, 0.106, 1.0),
    edge: Color(1.0, 1.0, 1.0, 0.13),
    text: Color(0.95, 0.95, 0.96, 1.0),
    faint: Color(0.95, 0.95, 0.96, 0.58),
    good: MINT,
    warn: Color(0.97, 0.74, 0.36, 1.0),
    bad: Color(0.96, 0.42, 0.40, 1.0),
    accent: MINT,
    on_accent: Color(0.07, 0.09, 0.10, 1.0),
    shape: 0,
};

const BRIGHT: Palette = Palette {
    style: LIGHT,
    surface: Color(0.965, 0.965, 0.975, 1.0),
    raised: Color(1.0, 1.0, 1.0, 1.0),
    panel: Color(0.975, 0.975, 0.985, 1.0),
    edge: Color(0.0, 0.0, 0.0, 0.12),
    text: Color(0.10, 0.10, 0.12, 1.0),
    faint: Color(0.10, 0.10, 0.12, 0.62),
    good: Color(0.08, 0.60, 0.38, 1.0),
    warn: Color(0.80, 0.50, 0.05, 1.0),
    bad: Color(0.84, 0.22, 0.20, 1.0),
    accent: MINT,
    on_accent: Color(1.0, 1.0, 1.0, 1.0),
    shape: 0,
};

pub fn pal() -> Palette {
    NOW.get()
}

/// Köşe yarıçapını seçilen biçime uydurur. `height`: parçanın yüksekliği.
pub fn round(radius: f32, height: f32) -> f32 {
    match pal().shape {
        1 => (radius * 1.3).min(height / 2.0),
        2 => (radius * 0.3).max(2.0),
        _ => radius.min(height / 2.0),
    }
}

/// Adanın köşesi: kapsülde tam yuvarlak.
pub fn island_radius(height: f32) -> f32 {
    match pal().shape {
        1 => height / 2.0,
        2 => 6.0,
        _ => 19f32.min(height * 0.38),
    }
}

/// `n`. vurgu rengi (0: duvar kâğıdından).
pub fn accent(n: usize) -> Color {
    if n == 0 { wall() } else { COLORS[(n - 1).min(COLORS.len() - 1)] }
}

pub fn forget_wallpaper() {
    WALL.set(None);
}

pub fn choose(look: &mut Look, n: u8) {
    look.theme = n;
    look.opacity = match n { GLASS => 0.45, AURORA => 0.89, LINEN | PIXEL => 0.98, COPPER => 0.96, _ => Look::DEFAULT.opacity };
    match n {
        AURORA => {look.shape = 1; look.accent = 1;}
        LINEN => {look.shape = 0; look.accent = 5;}
        PIXEL => {look.shape = 2; look.accent = 3;}
        COPPER => {look.shape = 0; look.accent = 5;}
        HOLIDAY => {look.shape = 0; look.accent = 5; look.opacity = 0.97;}
        LIQUID => {look.shape = 1; look.accent = 2; look.opacity = 0.52;}
        ARCADE => {look.shape = 2; look.accent = 2; look.opacity = 1.0;}
        _ => {}
    }
}

pub fn apply(look: &Look) {
    let mut p = if look.theme == LIGHT { BRIGHT } else { DARK };
    p.accent = accent(look.accent as usize);
    if look.theme == LIGHT {
        p.accent = p.accent.mix(Color(0.0, 0.0, 0.0, 1.0), 0.38);
    }
    if look.theme == WALLPAPER {
        let deep = wall().mix(Color(0.03, 0.03, 0.04, 1.0), 0.82);
        p.surface = deep;
        p.panel = deep.mix(Color(0.0, 0.0, 0.0, 1.0), 0.12);
        p.raised = wall().mix(Color(0.05, 0.05, 0.06, 1.0), 0.64);
    }
    if look.theme == GLASS {
        p.edge = Color(1.0, 1.0, 1.0, 0.26);
    }
    let rgb = |v:u32| Color((v >> 16) as f32 / 255., ((v >> 8) & 255) as f32 / 255., (v & 255) as f32 / 255., 1.);
    match look.theme {
        AURORA => {
            p.surface = rgb(0x0b2836); p.panel = rgb(0x0b202e); p.raised = rgb(0x18465a);
            p.good = rgb(0x5ce7cf); p.text = rgb(0xe4fffb); p.faint = rgb(0x9ec5d3);
            p.edge = rgb(0x71d9e5).alpha(0.48);
        }
        LINEN => {
            p = Palette {surface: rgb(0xfff6df), panel: rgb(0xfffaec), raised: rgb(0xede1ca),
                text: rgb(0x322b23), faint: rgb(0x715d4c), good: rgb(0x217467),
                edge: rgb(0xa07140).alpha(0.52), accent: accent(look.accent as usize).mix(rgb(0x391e0d),0.54),
                ..BRIGHT};
        }
        PIXEL => {
            p.surface = rgb(0x19152b); p.panel = rgb(0x151125); p.raised = rgb(0x392b56);
            p.text = rgb(0xf7f1ff); p.faint = rgb(0xbeb1da); p.good = rgb(0xb4f669);
            p.edge = rgb(0xa58aff).alpha(0.65);
        }
        COPPER => {
            p.surface = rgb(0x291d1a); p.panel = rgb(0x241915); p.raised = rgb(0x51332a);
            p.text = rgb(0xffeed8); p.faint = rgb(0xd2b19c); p.good = rgb(0xf5b683);
            p.edge = rgb(0xd79365).alpha(0.75);
        }
        _ => {}
    }
    if look.theme == HOLIDAY {
        p.surface = rgb(0x093b32); p.panel = rgb(0x092e27); p.raised = rgb(0x17604c);
        p.text = rgb(0xfff7dc); p.faint = rgb(0xc3dfcd); p.good = rgb(0xffd573);
        p.edge = rgb(0xe8bf65).alpha(0.8); p.bad = rgb(0xff6572);
    } else if look.theme == ARCADE {
        p.surface = rgb(0x101e42); p.panel = rgb(0x101934); p.raised = rgb(0x204b70);
        p.text = rgb(0xf0fbff); p.faint = rgb(0xbad5ff); p.good = rgb(0x43f5ed);
        p.edge = rgb(0x40cdec); p.warn = rgb(0xffdf5d); p.bad = rgb(0xff618c);
    }
    if look.theme == LIQUID {
        p.surface = rgb(0x102135);
        p.panel = rgb(0x112033);
        p.raised = rgb(0x426183);
        p.edge = rgb(0xe0f4ff).alpha(0.35);
        p.text = rgb(0xffffff);
        p.faint = rgb(0xdbeafa);
        p.good = rgb(0x80f8d8);
    }
    p.style = look.theme;
    p.surface.3 = look.opacity;
    p.panel.3 = if look.theme == LIQUID { look.opacity.max(0.82) } else { look.opacity.max(0.975) }; // yazı okunaklı kalsın
    p.shape = look.shape;
    NOW.set(p);
}

fn wall() -> Color {
    if let Some(c) = WALL.get() {
        return c;
    }
    let c = read_wallpaper().unwrap_or(MINT);
    WALL.set(Some(c));
    c
}

fn read_wallpaper() -> Option<Color> {
    main_color(&wall_pixels()?)
}

pub fn wall_pixels() -> Option<Vec<u8>> {
    let mut path = [0u16; 512];
    unsafe {
        let none = SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0);
        SystemParametersInfoW(SPI_GETDESKWALLPAPER, 512, Some(path.as_mut_ptr() as _), none).ok()?;
    }
    let end = path.iter().position(|c| *c == 0)?;
    let (pixels, ..) = image::from_file(&String::from_utf16_lossy(&path[..end]), 96).or_else(|| {
        let base = std::env::var("APPDATA").ok()?;
        image::from_file(&format!("{base}\\Microsoft\\Windows\\Themes\\TranscodedWallpaper"), 96)
    })?;
    Some(pixels)
}

/// Resimdeki en baskın canlı renk; renksiz resimde yok.
fn main_color(pixels: &[u8]) -> Option<Color> {
    let mut hues = [(0f32, 0f32, 0f32, 0f32); 12]; // ağırlık, r, g, b
    for p in pixels.chunks(4) {
        let (b, g, r) = (p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0);
        let (high, low) = (r.max(g).max(b), r.min(g).min(b));
        let span = high - low;
        if span < 0.08 {
            continue;
        }
        let hue = if high == r { (g - b) / span } else if high == g { 2.0 + (b - r) / span } else { 4.0 + (r - g) / span };
        let slot = &mut hues[((hue.rem_euclid(6.0) * 2.0) as usize).min(11)];
        let weight = span * span;
        *slot = (slot.0 + weight, slot.1 + r * weight, slot.2 + g * weight, slot.3 + b * weight);
    }
    let best = hues.into_iter().max_by(|a, b| a.0.total_cmp(&b.0))?;
    // Kapkara resmin köşesindeki küçük ateş de sayılsın; tek tük nokta sayılmasın
    if best.0 < pixels.len() as f32 / 4.0 * 0.0001 {
        return None;
    }
    let (r, g, b) = (best.1 / best.0, best.2 / best.0, best.3 / best.0);
    // Koyu zeminde okunacak kadar parlat, neon olmasın
    let (high, low) = (r.max(g).max(b), r.min(g).min(b));
    let calm = |c: f32| {
        let pure = (c - low) / (high - low).max(0.001);
        0.95 * (1.0 - 0.52 * (1.0 - pure))
    };
    Some(Color(calm(r), calm(g), calm(b), 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wallpaper_color() {
        let blue: Vec<u8> = [120, 60, 20, 255].repeat(100);
        let c = main_color(&blue).unwrap();
        assert!(c.2 > c.1 && c.1 > c.0 && c.2 > 0.9);
        assert!(main_color(&[90, 90, 90, 255].repeat(100)).is_none());
    }
}
