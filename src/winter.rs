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
struct Sprite(HWND, std::cell::Cell<Option<(i32, i32)>>);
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
            .map(|h| Self(h, std::cell::Cell::new(None)))
        }
    }
    fn place(&self, x: i32, y: i32, initial: bool) {
        unsafe {
            if !initial && self.1.get() == Some((x, y)) {
                return;
            }
            self.1.set(Some((x, y)));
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
#[path = "widgets.rs"]
mod widgets;
pub use widgets::{Board, Widget};
const MAX_FLAKES: usize = 72;
#[derive(Default)]
struct PetMotion{
    location:Option<(f32,f32)>,
    last:Option<Instant>,
    left:bool,
    ledge:Option<RECT>,
    weather:i64,
    temp:f64,
}
fn bedtime(hour:u16,idle:u32)->bool{
    idle>=60000 || (!(7..22).contains(&hour)&&idle>=12000)
}
struct Layer {
    motion:PetMotion,
    clock: FrameClock,
    next_pet: Instant,
    size: (i32, i32),
    flakes: Vec<Sprite>,
    pet: Option<(Sprite, Surface)>,
    first: bool,
}

use std::time::Duration;
use windows::Win32::{
    Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0},
    Graphics::Gdi::{EnumDisplaySettingsW, DEVMODEW, ENUM_CURRENT_SETTINGS},
    System::Threading::{
        CreateWaitableTimerExW, SetWaitableTimer, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
        TIMER_ALL_ACCESS,
    },
};

pub const SPEEDS: [&str; 4] = ["30 FPS", "60 FPS", "120 FPS", "Otomatik"];
pub fn setting() -> u8 {
    shell::read_setting(shell::SETTINGS, w!("SnowSpeed"))
        .and_then(|s| s.parse().ok())
        .filter(|n: &u8| (*n as usize) < SPEEDS.len())
        .unwrap_or(1)
}

fn refresh_rate() -> u32 {
    let mut mode = DEVMODEW::default();
    mode.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
    if unsafe { EnumDisplaySettingsW(None, ENUM_CURRENT_SETTINGS, &mut mode) }.as_bool()
        && mode.dmDisplayFrequency > 1
    {
        mode.dmDisplayFrequency
    } else {
        60
    }
}

fn period(index: u8, hz: u32) -> Duration {
    let fps = match index {
        0 => 30,
        2 => 120,
        3 => hz.clamp(1, 500),
        _ => 60,
    };
    Duration::from_secs_f64(1. / fps.min(hz.max(1)) as f64)
}

fn pet_period() -> Duration {
    Duration::from_millis(if crate::extras::enabled(crate::extras::ECO) {
        100
    } else {
        60
    })
}

fn idle_delay(ms:u32,base:Duration)->Duration{
    if ms>=120_000{base.max(Duration::from_millis(200))}
    else if ms>=30_000{base.max(Duration::from_millis(66))}
    else{base}
}
fn idle_ms()->u32{
    use windows::Win32::{UI::Input::KeyboardAndMouse::{GetLastInputInfo,LASTINPUTINFO},System::SystemInformation::GetTickCount};
    let mut info=LASTINPUTINFO{cbSize:size_of::<LASTINPUTINFO>() as u32,dwTime:0};
    unsafe{if GetLastInputInfo(&mut info).as_bool(){GetTickCount().wrapping_sub(info.dwTime)}else{0}}
}
pub fn pet_scale(n:u8)->f32{[0.75,1.,1.35][n.min(2) as usize]}
struct FrameClock {
    idle:u32,
    handle: Option<HANDLE>,
    next: Instant,
    interval: Duration,
}
impl FrameClock {
    fn new(snow: bool) -> Self {
        let interval = if snow {
            period(setting(), refresh_rate())
        } else {
            pet_period()
        };
        let handle = unsafe {
            CreateWaitableTimerExW(
                None,
                None,
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS.0,
            )
        }
        .ok();
        Self {
            handle,
            next: Instant::now(),
            idle:0,
            interval,
        }
    }
    fn due(&mut self) -> bool {
        let now = Instant::now();
        if now < self.next {
            return false;
        }
        let delay=idle_delay(self.idle,self.interval);
        self.next += delay;
        if self.next <= now {
            self.next = now + delay;
        }
        true
    }
    fn wait(&self) -> bool {
        let delay = self.next.saturating_duration_since(Instant::now());
        if delay.is_zero() {
            return false;
        }
        unsafe {
            if let Some(h) = self.handle {
                let due = -((delay.as_nanos() / 100).max(1) as i64);
                if SetWaitableTimer(h, &due, 0, None, None, false).is_ok() {
                    return MsgWaitForMultipleObjectsEx(
                        Some(&[h]),
                        u32::MAX,
                        QS_ALLINPUT,
                        MWMO_INPUTAVAILABLE,
                    ) == WAIT_OBJECT_0;
                }
            }
            MsgWaitForMultipleObjectsEx(
                None,
                delay.as_millis() as u32 + 1,
                QS_ALLINPUT,
                MWMO_INPUTAVAILABLE,
            );
        }
        false
    }
}
impl Drop for FrameClock {
    fn drop(&mut self) {
        if let Some(h) = self.handle {
            unsafe {
                let _ = CloseHandle(h);
            }
        }
    }
}

#[cfg(test)]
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
    pub fn update(&mut self, open: &[AppWindow], look: &Look) {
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
        let scale=pet_scale(look.pet_size);
        let pw=(80.*scale).ceil() as i32;
        let ph=(66.*scale).ceil() as i32;
        if let Some(layer)=self.layer.as_mut(){
            if look.pet!=0{
                let (_,weather,temp)=crate::desk::weather();
                layer.motion.weather=weather;
                layer.motion.temp=temp;
                layer.motion.ledge=open.iter().filter(|a|unsafe{IsWindowVisible(a.hwnd).as_bool()&&!IsIconic(a.hwnd).as_bool()})
                    .map(|a|shell::frame(a.hwnd)).find(|r|r.top>ph+12 && r.top<h-80 && r.right.min(w)-r.left.max(0)>pw+80);
            }
            let elapsed=idle_ms();
            if elapsed<layer.clock.idle{layer.clock.next=Instant::now();}
            layer.clock.idle=elapsed;
        }
        if self.layer.as_ref().is_some_and(|l| {
            if l.pet.as_ref().is_some_and(|(_,img)|img.w!=pw){return false}
            l.size == (w, h)
                && l.flakes.is_empty() == !look.snow
                && l.pet.is_some() == (look.pet > 0)
        }) {
            return;
        }
        self.layer = None;
        let mut flakes = Vec::new();
        if look.snow {
            for _ in 0..(w * h / 36000).clamp(32, MAX_FLAKES as i32) {
                if let Some(s) = Sprite::new() {
                    flakes.push(s)
                }
            }
        }
        let pet = if look.pet > 0 {
            Sprite::new().zip(Surface::new(pw, ph).ok())
        } else {
            None
        };
        self.start.get_or_insert_with(Instant::now);
        self.layer = Some(Layer {
            motion:Default::default(),
            clock: FrameClock::new(look.snow),
            next_pet: Instant::now(),
            size: (w, h),
            flakes,
            pet,
            first: true,
        });
    }
    pub fn refresh_rate(&mut self) {
        if let Some(layer) = &mut self.layer {
            if !layer.flakes.is_empty() {
                layer.clock.interval = period(setting(), refresh_rate());
                layer.clock.next = Instant::now();
            }
        }
    }
    pub fn wait(&mut self, g: &mut Gfx, look: &Look) -> windows::core::Result<()> {
        if self.layer.is_none() {
            return unsafe { WaitMessage() };
        }
        // Kar tek başına güncellenirken diğer panellerin çizim döngüsünü çalıştırma.
        while self.layer.as_ref().is_some_and(|l| l.clock.wait()) {
            self.paint(g, look);
        }
        Ok(())
    }
    pub fn paint(&mut self, g: &mut Gfx, look: &Look) {
        let (Some(l), Some(start)) = (&mut self.layer, self.start) else {
            return;
        };
        if !l.clock.due() {
            return;
        }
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
        let mut moves = [(0usize, 0i32, 0i32); MAX_FLAKES];
        let mut count = 0;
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
            if l.first || unsafe { !IsWindowVisible(s.0).as_bool() || IsIconic(s.0).as_bool() } {
                s.place(x, y, true);
            } else if s.1.get() != Some((x, y)) {
                moves[count] = (i, x, y);
                count += 1;
            }
        }
        if count > 0 {
            // Commit the changed positions together, without allocating a frame buffer.
            let moves = &moves[..count];
            let result = (|| unsafe {
                let mut batch = BeginDeferWindowPos(count as i32)?;
                for &(i, x, y) in moves {
                    batch = DeferWindowPos(
                        batch,
                        l.flakes[i].0,
                        None,
                        x,
                        y,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_NOZORDER,
                    )?;
                }
                EndDeferWindowPos(batch)
            })();
            for &(i, x, y) in moves {
                let sprite = &l.flakes[i];
                if result.is_ok() {
                    sprite.1.set(Some((x, y)))
                } else {
                    sprite.place(x, y, false)
                }
            }
        }
        if let Some((s, img)) = l
            .pet
            .as_ref()
            .filter(|_| l.flakes.is_empty() || Instant::now() >= l.next_pet)
        {
            l.next_pet = Instant::now() + pet_period();
            let m=&mut l.motion;
            let speed=[0.55,1.,1.65][look.pet_speed.min(2) as usize];
            let hour=unsafe{crate::GetLocalTime()}.wHour;
            let sleeping=bedtime(hour,l.clock.idle);
            let wet=m.weather>=51;
            let pace=speed*if m.temp>31. {0.7}else if wet{1.2}else if !(7..22).contains(&hour){0.78}else{1.};
            let now=Instant::now();
            let dt=m.last.replace(now).map_or(0.,|last|(now-last).as_secs_f32().min(0.25));
            let mouse=crate::cursor();
            let max=(w-img.w as f32-4.).max(4.);
            let floor=(h-(look.height+20.)*look.size*unsafe{GetDpiForWindow(s.0)} as f32/96.-img.h as f32).max(1.);
            let (mut fx,mut fy)=m.location.unwrap_or((18.,floor));
            let follow=l.clock.idle<3500 && (0..w as i32).contains(&mouse.x) && (0..h as i32).contains(&mouse.y);
            let mut lo=4.;let mut hi=max;let mut target_y=floor;
            if let Some(r)=m.ledge.filter(|r| if follow {mouse.x>=r.left&&mouse.x<=r.right&&mouse.y<r.top+100}else{t%48.<25.}){
                lo=(r.left.max(4) as f32).min(max);
                hi=((r.right-img.w) as f32).clamp(lo,max);
                target_y=(r.top-img.h) as f32;
            }
            let target=if follow{(mouse.x as f32-img.w as f32/2.).clamp(lo,hi)}else if m.left{lo}else{hi};
            let dx=target-fx;
            let playing=!sleeping && ((follow&&dx.abs()<22.)||t%28.>24.);
            let run=(follow&&dx.abs()>80.)||playing;
            if !sleeping{
                if dx.abs()>1.{m.left=dx<0.}else if !follow{m.left=!m.left;}
                let step=dt*pace*if run{360.}else{64.};
                fx+=dx.clamp(-step,step);
                fy+=(target_y-fy).clamp(-dt*540.,dt*540.);
            }
            m.location=Some((fx,fy));
            let phase=t*pace*if run{2.2}else{1.};
            let lift=if sleeping{0.}else if playing{(t*6.).sin().abs()*14.}else{hop(look.pet,phase) as f32};
            let (x,y)=(fx.round() as i32,(fy-lift).max(0.).round() as i32);
            g.scale=pet_scale(look.pet_size);
            g.draw(img,|g|{
                if sleeping{
                    let k=0.75+0.025*(t*2.).sin();
                    g.scaled_at(40.*(1.-k),66.*(1.-k),k,||draw_pet(g,m.left,look.pet,0.));
                    g.text("z Z",&g.tiny,rect(41.,2.,38.,16.),rgb(0xbceaff));
                }else{
                    draw_pet(g,m.left,look.pet,phase);
                    if playing{
                        let bx=if m.left{1.}else{69.};
                        g.fill(rect(bx,48.-(t*7.).sin().abs()*20.,10.,10.),5.,rgb(0xff9840));
                    }
                    if wet{
                        for j in 0..3{
                            let x=4.+j as f32*32.;
                            let y=(t*40.+j as f32*5.)%17.;
                            g.line((x,y),(x-2.,y+5.),1.6,rgb(0x89d9ff));
                        }
                    }else if m.weather>=0 && m.temp>31.{
                        g.fill(rect(64.,3.,10.,10.),5.,rgb(0xffcc37));
                    }
                }
            });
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
// The same palette is used by the desktop sprite and the settings thumbnails.
struct Coat {
    ink: Color,
    white: Color,
    trim: Color,
    tint: Color,
    strength: f32,
    style: u8,
}

fn rgb(hex: u32) -> Color {
    Color(
        (hex >> 16) as f32 / 255.,
        ((hex >> 8) & 255) as f32 / 255.,
        (hex & 255) as f32 / 255.,
        1.,
    )
}

impl Coat {
    fn current() -> Self {
        use crate::theme::*;
        let p = pal();
        let (ink, white, trim, tint, strength) = match p.style {
            LIGHT => (0x443650, 0xfffcf3, p.accent, rgb(0xffd5de), 0.32),
            GLASS => (0x23374d, 0xe2faff, p.accent, rgb(0x98dfef), 0.36),
            WALLPAPER => (0x191825, 0xffffff, p.accent, p.accent, 0.54),
            AURORA => (0x102244, 0xcafff4, p.good, rgb(0x8660fc), 0.54),
            LINEN => (0x514031, 0xfff1cf, rgb(0x719084), rgb(0xdab589), 0.57),
            PIXEL => (0x301657, 0xffedf9, rgb(0xf750b9), rgb(0xb681ff), 0.32),
            COPPER => (0x321921, 0xffdeb0, rgb(0xffa76b), rgb(0xc66735), 0.64),
            HOLIDAY => (0x0c302a, 0xfff7dc, rgb(0xed3549), rgb(0xffbe58), 0.16),
            ARCADE => (0x150b42, 0xd7ffff, p.good, rgb(0xff3796), 0.38),
            LIQUID => (0x102f56, 0xe9fbff, p.accent, rgb(0x30c4ff), 0.57),
            _ => (0x211b2a, 0xfff4df, p.accent, p.accent, 0.09),
        };
        Self {
            ink: rgb(ink),
            white: rgb(white),
            trim,
            tint,
            strength,
            style: p.style,
        }
    }

    fn shade(&self, base: Color, y: usize) -> Color {
        use crate::theme::*;
        let body = base.mix(self.tint, self.strength);
        match self.style {
            LIQUID | GLASS => body
                .mix(
                    self.white,
                    match y {
                        0..=3 => 0.44,
                        4 => 0.63,
                        5..=8 => 0.12,
                        _ => 0.,
                    },
                )
                .alpha(0.94),
            AURORA => body.mix(self.trim, (14. - y as f32) * 0.05),
            COPPER => body.mix(self.white, if y == 4 || y == 10 { 0.35 } else { 0. }),
            _ => body,
        }
    }

    fn decorate(&self, g: &Gfx, left: bool, id: u8, t: f32) {
        use crate::theme::*;
        let x = if left { 65. } else { 11. };
        let star = |x: f32, y: f32, c: Color| {
            g.fill(rect(x - 1.5, y - 5., 3., 10.), 0., c);
            g.fill(rect(x - 5., y - 1.5, 10., 3.), 0., c);
        };
        match self.style {
            HOLIDAY => {
                let x = if id <= 2 { 54. } else { 39. };
                let x = if left { 76. - x } else { x };
                let y = if id <= 2 || id == 3 { 9. } else { 8. };
                g.fill(rect(x - 9., y - 6., 8., 6.), 1., rgb(0x039564));
                g.fill(rect(x + 1., y - 6., 8., 6.), 1., rgb(0x45ce81));
                g.fill(rect(x - 4., y - 4., 8., 8.), 4., rgb(0xed273f));
                g.fill(rect(x - 2., y - 3., 3., 3.), 1., self.white);
                star(if left { 66. } else { 10. }, 10., pal().good);
            }
            GLASS | LIQUID | AURORA => {
                let twinkle = 0.72 + 0.25 * (t * 3.).sin();
                star(x, 10., self.white.alpha(twinkle));
                g.fill(rect(x + 5., 15., 4., 4.), 2., self.trim);
            }
            ARCADE | PIXEL => {
                for (a, b, w) in [(0., 0., 4.), (8., 0., 4.), (0., 4., 12.), (4., 8., 4.)] {
                    g.fill(rect(x - 6. + a, 3. + b, w, 4.), 0., pal().bad);
                }
            }
            _ => {}
        }
    }
}

pub fn icon(g: &Gfx, id: u8, x: f32, y: f32, scale: f32) {
    g.scaled_at(x, y, scale, || draw_pet(g, false, id, 1.65));
}

// Original pixel sprites. Mirror the whole pose when the pet turns.
fn pet(g: &Gfx, x: f32, y: f32, left: bool, dog: bool, t: f32) {
    let step = (t * 6.) as usize % 4;

    let coat = Coat::current();
    let ink = coat.ink;
    let fur = if dog { rgb(0xaf6034) } else { rgb(0xff9b36) };
    let cream = coat.white;
    let dark = ink.mix(fur, 0.38);
    let scarf = coat.trim;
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
        block(a, b - 1, if i == 5 { cream } else { coat.shade(fur, b) });
    }
    for (b, row) in rows.iter().enumerate() {
        for (a, c) in row.bytes().enumerate() {
            block(
                a,
                b + step % 2,
                match c {
                    b'#' => ink,
                    b'f' => coat.shade(fur, b),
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
        block(a, 13, coat.shade(fur, 13));
        block(a, 14 - lift, cream);
        block(a + 1, 14 - lift, cream);
    }
}

#[test]
fn turns_at_edges() {
    assert!(bedtime(23,13000)&&!bedtime(14,13000)&&bedtime(14,60000));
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
        pet(g, 0., 0., left, id == 2, t);
        return Coat::current().decorate(g, left, id, t);
    }
    let Some(rows) = FRIENDS.get((id - 3) as usize) else {
        return;
    };
    let phase = (t * if id == 7 { 10. } else { 5. }) as usize % 4;
    let blink = t % 4.3 < 0.15;
    let coat = Coat::current();
    let ink = coat.ink;
    let white = coat.white;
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
                b'r' => coat.trim,
                b't' => coat.trim,
                b'g' => Color(0.38, 0.83, 0.32, 1.),
                b'c' => Color(0.88, 0.98, 0.52, 1.),
                _ => continue,
            };
            let col = match c {
                b'o' | b'y' | b'g' | b'c' => coat.shade(col, b),
                b'b' => col.mix(coat.tint, coat.strength * 0.45),
                b'w' if b > 8 => white.mix(coat.tint, coat.strength * 0.4),
                _ => col,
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
    coat.decorate(g, left, id, t);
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
    if let Some(path) = std::env::var_os("ADALAR_PET_THEMES") {
        let s = Surface::new(816, 792).unwrap();
        g.draw(&s, |g| {
            for (i, name) in crate::theme::THEMES.iter().enumerate() {
                let mut look = Look::DEFAULT;
                crate::theme::choose(&mut look, i as u8);
                crate::theme::apply(&look);
                g.shift(0., 72. * i as f32);
                g.fill(
                    rect(0., 0., 816., 72.),
                    0.,
                    if i % 2 == 0 {
                        rgb(0x37465c)
                    } else {
                        rgb(0x42526b)
                    },
                );
                g.text(name, &g.middle, rect(0., 0., 100., 72.), rgb(0xffffff));
                for n in 0..8 {
                    icon(g, n + 1, 104. + 88. * n as f32, 4., 1.);
                }
            }
        });
        let mut rgb = Vec::new();
        for y in 0..s.h {
            for x in 0..s.w {
                rgb.extend(s.pixel(x, y).unwrap());
            }
        }
        std::fs::write(path, rgb).unwrap();
    }
}

#[test]
fn snow_periods() {
    let base=Duration::from_millis(16);
    assert_eq!(idle_delay(0,base),base);
    assert_eq!(idle_delay(30_000,base).as_millis(),66);
    assert_eq!(idle_delay(120_000,base).as_millis(),200);
    assert!(pet_scale(0)<pet_scale(1) && pet_scale(1)<pet_scale(2));
    assert_eq!(period(0, 165), Duration::from_secs_f64(1. / 30.));
    assert_eq!(period(1, 165), period(2, 60));
    assert_eq!(period(2, 165), Duration::from_secs_f64(1. / 120.));
    assert_eq!(period(3, 165), Duration::from_secs_f64(1. / 165.));
}

#[test]
fn snow_profile() {
    let Some(path) = std::env::var_os("ADALAR_SNOW_PROFILE") else {
        return;
    };
    let mut g = Gfx::new(1.).unwrap();
    let mut look = Look::DEFAULT;
    look.pet = 4;
    look.snow = true;
    let mut scene = Scene::default();
    scene.update(&[], &look);
    assert!(!scene.layer.as_ref().unwrap().flakes.is_empty());
    for fps in [10, 30, 60, 120, refresh_rate(), 10] {
        let clock = &mut scene.layer.as_mut().unwrap().clock;
        clock.interval = Duration::from_secs_f64(1. / fps as f64);
        clock.next = Instant::now();
        std::fs::write(&path, fps.to_string()).unwrap();
        let start = Instant::now();
        let mut count = 0;
        while start.elapsed() < Duration::from_secs(3) {
            unsafe {
                let mut m = MSG::default();
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
            }
            if scene.layer.as_ref().unwrap().clock.next <= Instant::now() {
                scene.paint(&mut g, &look);
                count += 1;
            }
            scene.layer.as_ref().unwrap().clock.wait();
        }
        println!(
            "target {fps} actual {:.1}",
            count as f64 / start.elapsed().as_secs_f64()
        );
    }
}
