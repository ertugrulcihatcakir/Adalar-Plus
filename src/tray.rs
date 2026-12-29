//! Saatin yanındaki ok: bildirim alanı simgelerini kendi panelimizde gösterir.
//! Liste Explorer'ın (gizli) araç çubuklarından okunur, tıklama doğrudan uygulamaya iletilir.
use crate::gfx::*;
use crate::theme::*;
use crate::motion::Spring;
use crate::shell;
use crate::views::*;
use std::ffi::c_void;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;
use windows::Win32::System::Diagnostics::Debug::ReadProcessMemory;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const CELL: f32 = 36.0;
const ICON: f32 = 16.0;
const PAD: f32 = 10.0;
const TIP: f32 = 26.0;
const COLUMNS: usize = 6;

/// Explorer'ın her simge için tuttuğu kayıt (belgelenmemiş, Windows 10).
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct TrayData {
    hwnd: isize,
    id: u32,
    message: u32,
    state: u32,
    version: u32,
    icon: isize,
}

struct Icon {
    data: TrayData,
    tip: String,
    bitmap: Option<ID2D1Bitmap>,
}

pub struct Tray {
    icons: Vec<Icon>,
    hover: Option<usize>,
    glow: Spring,
    pub slider: Slider,
}

enum Press {
    Left,
    Double,
    Right,
}

impl Tray {
    pub fn new() -> Tray {
        Tray { icons: vec![], hover: None, glow: Spring::new(0.0, 500.0, 0.0), slider: Slider::new(0.0) }
    }

    /// Listeyi yeniden okur; değiştiyse true.
    pub fn refresh(&mut self, g: &Gfx) -> bool {
        let found = read_icons();
        let same = found.len() == self.icons.len()
            && found.iter().zip(&self.icons).all(|((d, t), i)| d.icon == i.data.icon && d.hwnd == i.data.hwnd && *t == i.tip);
        if same {
            return false;
        }
        let size = (ICON * g.scale).round() as i32;
        self.icons = found
            .into_iter()
            .map(|(data, tip)| {
                let bitmap = shell::icon_pixels(HICON(data.icon as _), size)
                    .map(|p| (p, size as u32, size as u32))
                    .or_else(|| {
                        // Simge okunamıyorsa programın kendi simgesi
                        let mut pid = 0;
                        unsafe { GetWindowThreadProcessId(HWND(data.hwnd as _), Some(&mut pid)) };
                        shell::icon(&shell::process_path(pid)?.to_lowercase(), size)
                    })
                    .and_then(|(p, w, h)| g.bitmap(&p, w, h));
                Icon { data, tip, bitmap }
            })
            .collect();
        true
    }

    // Son göz: İşlem Merkezi (bildirimler)
    fn count(&self) -> usize {
        self.icons.len() + 1
    }

    fn at(&self, x: f32, y: f32) -> Option<usize> {
        let (c, r) = ((x - PAD) / CELL, (y - PAD - TIP) / CELL);
        if c < 0.0 || r < 0.0 || c >= COLUMNS as f32 {
            return None;
        }
        Some(r as usize * COLUMNS + c as usize).filter(|i| *i < self.count())
    }

    pub fn double(&self, x: f32, y: f32) {
        self.press(x, y, Press::Double);
    }

    fn press(&self, x: f32, y: f32, kind: Press) {
        let Some(i) = self.at(x, y) else { return };
        let Some(icon) = self.icons.get(i) else { return };
        let d = icon.data;
        let hwnd = HWND(d.hwnd as _);
        const SELECT: u32 = WM_USER; // NIN_SELECT
        let messages: &[u32] = match kind {
            Press::Left => &[WM_LBUTTONDOWN, WM_LBUTTONUP, SELECT],
            Press::Double => &[WM_LBUTTONDBLCLK],
            Press::Right => &[WM_RBUTTONDOWN, WM_RBUTTONUP, WM_CONTEXTMENU],
        };
        unsafe {
            let mut pid = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            let _ = AllowSetForegroundWindow(pid); // uygulama kendi menüsünü öne getirebilsin
            let mut p = POINT::default();
            let _ = GetCursorPos(&mut p);
            for &m in messages {
                // Eski uygulamalar (sürüm 0) SELECT ve CONTEXTMENU beklemez.
                if d.version == 0 && (m == SELECT || m == WM_CONTEXTMENU) {
                    continue;
                }
                let (w, l) = if d.version >= 4 {
                    let place = (p.x as u16 as usize) | ((p.y as u16 as usize) << 16);
                    (place, ((m & 0xFFFF) | (d.id << 16)) as isize)
                } else {
                    (d.id as usize, m as isize)
                };
                let _ = SendNotifyMessageW(hwnd, d.message, WPARAM(w), LPARAM(l));
            }
        }
    }
}

impl View for Tray {
    fn size(&self) -> (f32, f32) {
        let rows = self.count().div_ceil(COLUMNS);
        (COLUMNS as f32 * CELL + PAD * 2.0, rows as f32 * CELL + PAD * 2.0 + TIP + SLIDER)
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
        self.slider.step(dt) | self.glow.moving()
    }

    fn down(&mut self, x: f32, y: f32) -> Option<Act> {
        (y > self.size().1 - PAD - SLIDER).then(|| Act::Volume(self.slider.press(x)))
    }

    fn drag(&mut self, x: f32) -> Option<Act> {
        self.slider.drag(x).map(Act::Volume)
    }

    fn click(&mut self, x: f32, y: f32) -> Option<Act> {
        if self.slider.release() {
            return None;
        }
        if self.at(x, y)? == self.icons.len() {
            return Some(Act::Notifications);
        }
        self.press(x, y, Press::Left);
        None
    }

    fn right(&mut self, x: f32, y: f32) -> Option<Act> {
        self.press(x, y, Press::Right);
        None
    }

    fn paint(&mut self, g: &Gfx) {
        let (w, h) = self.size();
        g.panel(rect(0.0, 0.0, w, h), 18.0);
        let tip = match self.hover {
            Some(i) => self.icons.get(i).map_or("İşlem Merkezi", |i| i.tip.as_str()),
            None => "Arka plan",
        };
        let tip = tip.lines().next().unwrap_or("");
        g.text(tip, &g.label, rect(PAD + 8.0, PAD, w - PAD * 2.0 - 16.0, TIP - 6.0), pal().faint);
        for i in 0..self.count() {
            let x = PAD + (i % COLUMNS) as f32 * CELL;
            let y = PAD + TIP + (i / COLUMNS) as f32 * CELL;
            let on = if self.hover == Some(i) { self.glow.x.clamp(0.0, 1.0) } else { 0.0 };
            hover_fill(g, rect(x + 2.0, y + 2.0, CELL - 4.0, CELL - 4.0), 10.0, on);
            let r = rect(x + (CELL - ICON) / 2.0, y + (CELL - ICON) / 2.0, ICON, ICON);
            match self.icons.get(i) {
                Some(Icon { bitmap: Some(b), .. }) => g.image(b, r, 1.0),
                Some(_) => g.fill(r, 5.0, pal().text.alpha(0.2)),
                None => g.text("\u{E91C}", &g.icons, rect(x, y, CELL, CELL), pal().text),
            }
        }
        self.slider.paint(g, PAD, h - PAD - SLIDER, w - PAD * 2.0);
    }
}

/// Önce görünen, sonra taşma alanındaki simgeler.
fn read_icons() -> Vec<(TrayData, String)> {
    let mut result = vec![];
    unsafe {
        let child = |p: HWND, class| FindWindowExW(Some(p), None, class, None).ok();
        let visible = FindWindowW(w!("Shell_TrayWnd"), None)
            .ok()
            .and_then(|h| child(h, w!("TrayNotifyWnd")))
            .and_then(|h| child(h, w!("SysPager")))
            .and_then(|h| child(h, w!("ToolbarWindow32")));
        let hidden = FindWindowW(w!("NotifyIconOverflowWindow"), None).ok().and_then(|h| child(h, w!("ToolbarWindow32")));
        for bar in [visible, hidden].into_iter().flatten() {
            read_toolbar(bar, &mut result);
        }
    }
    result
}

unsafe fn read_toolbar(bar: HWND, out: &mut Vec<(TrayData, String)>) -> Option<()> {
    let mut pid = 0;
    GetWindowThreadProcessId(bar, Some(&mut pid));
    let explorer = Owned::new(OpenProcess(PROCESS_VM_OPERATION | PROCESS_VM_READ, false, pid).ok()?);
    // TB_GETBUTTON cevabı Explorer'ın belleğine yazar; orada küçük bir yer açıp okuyoruz.
    let shared = VirtualAllocEx(*explorer, None, 4096, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE);
    if shared.is_null() {
        return None;
    }
    let ask = |m: u32, w: usize, l: isize| {
        let mut answer = 0usize;
        SendMessageTimeoutW(bar, m, WPARAM(w), LPARAM(l), SMTO_ABORTIFHUNG, 200, Some(&mut answer));
        answer
    };
    for i in 0..ask(TB_BUTTONCOUNT, 0, 0).min(64) {
        if ask(TB_GETBUTTON, i, shared as isize) == 0 {
            continue;
        }
        let Some(button) = read::<TBBUTTON>(*explorer, shared) else { continue };
        let Some(data) = read::<TrayData>(*explorer, button.dwData as _) else { continue };
        // Kapanmış uygulamaların simgeleri listede kalabiliyor.
        let gone = !IsWindow(Some(HWND(data.hwnd as _))).as_bool();
        if gone || button.fsState as u32 & TBSTATE_HIDDEN != 0 {
            continue;
        }
        let tip = read::<[u16; 128]>(*explorer, button.iString as _)
            .map(|t| String::from_utf16_lossy(&t[..t.iter().position(|c| *c == 0).unwrap_or(t.len())]))
            .unwrap_or_default();
        // Windows'un ses simgesi: yerine panelin altındaki kendi çubuğumuz var.
        let mut owner = 0;
        GetWindowThreadProcessId(HWND(data.hwnd as _), Some(&mut owner));
        if owner == pid && tip.contains('%') {
            continue;
        }
        out.push((data, tip));
    }
    let _ = VirtualFreeEx(*explorer, shared, 0, MEM_RELEASE);
    Some(())
}

unsafe fn read<T: Copy>(process: HANDLE, at: *const c_void) -> Option<T> {
    let mut value = std::mem::MaybeUninit::<T>::zeroed();
    ReadProcessMemory(process, at, value.as_mut_ptr() as _, size_of::<T>(), None).ok()?;
    Some(value.assume_init())
}
