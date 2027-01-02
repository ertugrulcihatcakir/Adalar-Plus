//! Her ekranın altında yüzen adalar: göstergeler, dock, ok ve saat. Windows görev çubuğunun yerini alır.
//! Bir şey hareket etmiyorsa çizim yapmaz, uyur.
#![windows_subsystem = "windows"]

mod audio;
mod bar;
mod calc;
mod cards;
mod clip;
mod convert;
mod dock;
mod explorer;
mod files;
mod find;
mod gfx;
mod image;
mod index;
mod keys;
mod media;
mod model;
mod monitor;
mod motion;
mod notes;
mod office;
mod peek;
mod phone;
mod picker;
mod pinned;
mod places;
mod player;
mod rail;
mod desk;
mod qr;
mod rates;
mod sensors;
mod shelf;
mod security;
mod shell;
mod start;
mod theme;
mod winter;
mod game;
mod hardware;
mod extras;
mod settings;
mod liquid;
mod toasts;
mod trash;
mod tray;
mod view3d;
mod views;

use cards::Cards;
use dock::Dock;
use find::{AppHit, Find};
use gfx::*;
use monitor::Console;
use motion::Spring;
use notes::{Center, Toast};
use picker::{Picker, Rgb};
use sensors::CHARGING;
use files::Files;
use shelf::Shelf;
use shell::Look;
use start::Start;
use std::cell::RefCell;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::time::{Duration, Instant};
use std::sync::mpsc::Sender;
use theme::*;
use toasts::Note;
use tray::Tray;
use views::*;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Ole::OleInitialize;
use windows::Win32::System::Power::SetSuspendState;
use windows::Win32::System::Shutdown::LockWorkStation;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const MARGIN: f32 = 8.0;
const GAP: f32 = 8.0; // adalarla üstlerinde açılanlar arası
const EDGE: f32 = 8.0; // açılan panellerin gölge payı

const LEFT: usize = 0;
const DOCK: usize = 1;
const ARROW: usize = 2;
const CLOCK: usize = 3;
const MUSIC: usize = 4;
const SHELF: usize = 5;
const STAT: f32 = 84.0;
const LEFT_WIDTH: f32 = STAT * 3.0 + 12.0;
const SOUND_WIDTH: f32 = 62.0;

const CLOCK_WIDTH: f32 = 98.0;
const MUSIC_WIDTH: f32 = 252.0;
const SHELF_WIDTH: f32 = 62.0;
const BUTTON: f32 = 30.0; // müzik düğmeleri
const LOW: i32 = 15; // pil uyarısı

const READY: u32 = WM_APP + 1; // Başlat listesi ya da simgesi geldi
const INPUTS: u32 = WM_APP + 4;
const CONSOLE: u32 = WM_APP + 5;
const SWITCHED: u32 = WM_APP + 6;
const NOTES: u32 = WM_APP + 7;
const MEDIA: u32 = WM_APP + 8;
const FOUND: u32 = WM_APP + 10; // arama sonucu ya da kurlar geldi
const CONVERTED: u32 = WM_APP + 15; // dönüştürme ilerledi ya da bitti
const PHONED: u32 = WM_APP + 16; // telefondan haber var
const EXPLORED: u32 = WM_APP + 18; // Gezgin'deki seçili dosya geldi
const AUDIO_FALLBACK: u32 = WM_APP + 20;
const MENU_FAILED: u32 = WM_APP + 21;
const PHONE_FOLDER: u32 = WM_APP + 22;
const MODELLED: u32 = WM_APP + 19; // 3D model okundu
const PLACES: u32 = WM_APP + 14; // hızlı erişim listesi geldi
const FILES: u32 = WM_APP + 13; // indirilenler listesi ya da resmi geldi
const SHELVED: u32 = WM_APP + 12; // raftaki dosyanın küçük resmi geldi

enum Event {
    Move(HWND, i32, i32),
    Leave(HWND),
    Down(HWND, i32, i32),
    Click(HWND, i32, i32),
    Double(HWND, i32, i32),
    Menu(HWND, i32, i32),
    Wheel(HWND, f32),
    Middle(HWND, i32),
    Char(char),
    Key(u16),
    Message(u32, usize),
    Flash(HWND),
    Windows, // pencere açıldı ya da kapandı
    Focus,
    Tick,
    Poll,
    Screen,
    Wallpaper,
    Carry(Option<HWND>), // elinde dosyayla bu pencerenin üstünde
    Put(Vec<String>),    // dosyalar bırakıldı
}

// Pencere yordamı yalnızca kuyruğa yazar; iç içe çağrılması bu yüzden sorun olmaz.
thread_local!(static EVENTS: RefCell<Vec<Event>> = const { RefCell::new(Vec::new()) });
static SHELL_HOOK: AtomicU32 = AtomicU32::new(0);

fn push(e: Event) {
    EVENTS.with_borrow_mut(|q| q.push(e));
}

extern "system" fn window_proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let x = (l.0 & 0xFFFF) as i16 as i32;
    let y = ((l.0 >> 16) & 0xFFFF) as i16 as i32;
    match msg {
        WM_MOUSEMOVE => {
            let mut track = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: h,
                dwHoverTime: 0,
            };
            unsafe {
                let _ = TrackMouseEvent(&mut track);
            }
            push(Event::Move(h, x, y));
        }
        WM_SETCURSOR if picker::PICKING.load(Relaxed) => {
            unsafe { SetCursor(LoadCursorW(None, IDC_CROSS).ok()) };
            return LRESULT(1);
        }
        WM_MOUSELEAVE => push(Event::Leave(h)),
        WM_LBUTTONDOWN => {
            unsafe { SetCapture(h) };
            push(Event::Down(h, x, y));
        }
        WM_LBUTTONUP => {
            unsafe {
                let _ = ReleaseCapture();
            }
            push(Event::Click(h, x, y));
        }
        WM_LBUTTONDBLCLK => {
            unsafe { SetCapture(h) };
            push(Event::Double(h, x, y));
        }
        WM_RBUTTONUP => push(Event::Menu(h, x, y)),
        WM_MBUTTONUP => push(Event::Middle(h, x)),
        WM_MOUSEWHEEL => push(Event::Wheel(h, (w.0 >> 16) as i16 as f32 / 120.0)),
        WM_CHAR => push(Event::Char(char::from_u32(w.0 as u32).unwrap_or('\0'))),
        WM_KEYDOWN => push(Event::Key(w.0 as u16)),
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        keys::ESCAPE if shelf::cancel() => {}
        WM_APP..=PHONE_FOLDER => push(Event::Message(msg, w.0)),
        WM_TIMER => push(if w.0 == 1 { Event::Tick } else { Event::Poll }),
        WM_SETTINGCHANGE if w.0 == SPI_SETDESKWALLPAPER.0 as usize => push(Event::Wallpaper),
        WM_DISPLAYCHANGE | WM_SETTINGCHANGE => push(Event::Screen),
        _ if msg == SHELL_HOOK.load(Relaxed) => match w.0 {
            0x8006 => push(Event::Flash(HWND(l.0 as _))), // HSHELL_FLASH
            1 | 2 => push(Event::Windows),
            _ => {}
        },
        _ => return unsafe { DefWindowProcW(h, msg, w, l) },
    }
    LRESULT(0)
}

extern "system" fn focus_changed(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    push(Event::Focus);
}

struct Panel {
    hwnd: HWND,
    surface: Option<Surface>,
    show: Spring,
    hover: Spring,
    delay: f32, // adalar sırayla gelsin
    wait: f32,
    dirty: bool,
}

impl Panel {
    fn new(delay: f32) -> Result<Panel> {
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                w!("Ada"),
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
            )?
        };
        Ok(Panel {
            hwnd,
            surface: None,
            show: Spring::new(0.0, 210.0, 0.30),
            hover: Spring::new(0.0, 300.0, 0.0),
            delay,
            wait: 0.0,
            dirty: true,
        })
    }

    /// Resmi gereken boyda tutar; boy değişmediyse dokunmaz.
    fn fit(&mut self, w: i32, h: i32) {
        if self.surface.as_ref().is_none_or(|s| (s.w, s.h) != (w, h)) {
            self.surface = Surface::new(w, h).ok();
        }
    }

    fn put_on_top(&self) {
        unsafe {
            let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW;
            let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
        }
    }

    fn hide(&mut self) {
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
        self.surface = None;
    }
}

impl Screen {
    fn left_width(&self,look:&Look)->f32 {
        let room=(self.m.area.right-self.m.area.left) as f32/(2.*self.m.scale*look.size)-self.dock.half()-MARGIN-GAP;
        extras::width(room)
    }
}

struct Screen {
    m: shell::Monitor,
    panels: [Panel; 6],
    rail: rail::Rail,
    dock: Dock,
    arrow: Spring, // ok: 0 yukarı, 1 aşağı bakıyor
    visible: bool,
    full: bool,        // tam ekran oyun ya da video var
    edge: u32,         // fare kaç bakıştır ekranın dibinde
    keep: Instant,     // bu ana kadar gizlenme
}

struct Music {
    title: String,
    artist: String,
    app: String,
    playing: bool,
    art: Option<ID2D1Bitmap>,
    since: Instant, // çalma durumu en son ne zaman değişti
}

/// Adaların üstünde açılan pencere: menüler, kartlar, kısa bilgi.
struct Overlay {
    panel: Panel,
    open: bool,
    redraw: bool,
    screen: usize,
    center: i32,
    bottom: i32,
}

impl Overlay {
    fn new(stiffness: f32) -> Result<Overlay> {
        let mut panel = Panel::new(0.0)?;
        panel.show = Spring::new(0.0, stiffness * 1.45, 0.09);
        Ok(Overlay { panel, open: false, redraw: false, screen: 0, center: 0, bottom: 0 })
    }

    fn show(&mut self, screen: usize, center: i32, bottom: i32) {
        (self.screen, self.center, self.bottom) = (screen, center, bottom);
        (self.open, self.redraw, self.panel.dirty) = (true, true, true);
        self.panel.show.to = 1.0;
        self.panel.put_on_top();
    }

    fn close(&mut self) {
        self.open = false;
        self.panel.show.to = 0.0;
    }

    fn step(&mut self, dt: f32, view: &mut dyn View) -> bool {
        let mut any = self.panel.show.moving();
        self.panel.show.step(dt);
        self.panel.dirty |= any;
        if self.open && view.step(dt) {
            self.redraw = true;
            any = true;
        }
        any
    }

    /// Kapandıysa true. `extra`: resim basıldıktan sonra (canlı görüntüler için).
    fn paint(&mut self, g: &mut Gfx, m: &shell::Monitor, view: &mut dyn View, extra: impl FnOnce(f32)) {
        if !self.panel.dirty && !self.redraw {
            return;
        }
        self.panel.dirty = false;
        let show = self.panel.show.x;
        if !self.open && show <= 0.01 {
            self.panel.show.jump(0.0);
            self.redraw = false;
            self.panel.hide();
            return;
        }
        g.scale = m.scale;
        let px = |v: f32| (v * m.scale).ceil() as i32;
        if self.redraw && self.open {
            let (w, h) = view.size();
            self.panel.fit(px(w + EDGE * 2.0), px(h + EDGE * 2.0));
            if let Some(s) = &self.panel.surface {
                let x = (self.center - s.w/2).clamp(m.area.left,(m.area.right-s.w).max(m.area.left));
                g.glass.locate(x, (self.bottom+px(EDGE)-s.h).max(m.area.top), &m.area);
                g.draw(s, |g| {
                    g.shift(EDGE, EDGE);
                    view.paint(g);
                });
            }
        }
        self.redraw = false;
        let Some(s) = &self.panel.surface else { return };
        let (low, high) = (m.area.left, m.area.right - s.w);
        let x = (self.center - s.w / 2).clamp(low, high.max(low));
        let y = (self.bottom + px(EDGE) - s.h).max(m.area.top) + ((1.0 - show.clamp(0.,1.)).powi(2) * 11.0 * m.scale).round() as i32;
        g.push(self.panel.hwnd, s, POINT { x, y }, show * 1.4);
        extra(show * 1.4);
    }

    fn point(&self, x: i32, y: i32, scale: f32) -> (f32, f32) {
        (x as f32 / scale - EDGE, y as f32 / scale - EDGE)
    }

    fn contains(&self, p: POINT) -> bool {
        self.open && inside(&shell::window_rect(self.panel.hwnd), p)
    }
}

fn inside(r: &RECT, p: POINT) -> bool {
    p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom
}

fn cursor() -> POINT {
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    p
}

#[derive(PartialEq, Clone)]
enum Kind {
    Start,
    Calendar,
    Tray,
    Control,
    Quick,
    Hardware,
    System,
    Look,
    Settings(usize),
    Power,
    App(usize),
    Dock(String),
    Find,
    Mixer,
    Group(usize),
    Color(Rgb),
    Shelf,
    Files,
    Places,
    Convert,
    Phone,
    Model,
}

struct Views {
    hardware: hardware::Panel,
    start: Start,
    center: Center,
    tray: Tray,
    list: List,
    find: Find,
    shelf: Shelf,
    files: Files,
    places: places::Places,
    phone: phone::Phone,
    model: view3d::Model,
}

impl Views {
    fn get(&mut self, k: &Kind) -> &mut dyn View {
        match k {
            Kind::Hardware => &mut self.hardware,
            Kind::Start => &mut self.start,
            Kind::Calendar => &mut self.center,
            Kind::Tray => &mut self.tray,
            Kind::Find => &mut self.find,
            Kind::Shelf => &mut self.shelf,
            Kind::Files => &mut self.files,
            Kind::Places => &mut self.places,
            Kind::Phone => &mut self.phone,
            Kind::Model => &mut self.model,
            _ => &mut self.list,
        }
    }
}

struct Gauge {
    status: i32,
    glyph: &'static str,
    value: Spring,
    known: bool,
    charging: bool,
    heat: bool,
}

struct App {
    game: game::Mode,
    sensor_hover: Option<(usize,Instant)>,
    sensor_leave: Option<Instant>,
    sensor_pinned: bool,
    overlay_windows: bool,
    ear_until: Instant,
    strip: pinned::Strip,
    g: Gfx,
    screens: Vec<Screen>,
    popup: Overlay,
    kind: Kind,
    views: Views,
    before: HWND, // Başlat açılmadan önce öndeki pencere
    card: Overlay,
    cards: Cards,
    card_want: Option<(usize, String)>,
    card_shown: String,
    card_since: Instant,
    card_wait: bool, // tıklandı; fare başka simgeye geçene kadar kart açma
    bubble: Overlay,
    bubble_view: Bubble,
    bubble_until: Instant,
    console: Console,
    pins: Vec<shell::Pin>,
    widgets: winter::Board,
    winter: winter::Scene,
    look: Look,
    gauges: [Gauge; 3],
    time: (String, String),
    windows: Vec<HWND>, // açık pencereler
    live_audio: Option<(Option<String>,u8)>,
    music: Option<Music>,
    music_hot: Option<usize>, // farenin altındaki müzik düğmesi
    player: Sender<media::Ask>,
    mixer: Vec<audio::AppSound>,
    own_sound: Option<(String, Instant, Vec<audio::AppSound>)>, // tekerlek çevrilen simgenin sesi
    convert: Vec<String>, // dönüştürme menüsünün dosyaları
    to_phone: Vec<String>, // açılacak telefon penceresinin göndereceği dosyalar
    asked: bool, // onay isteği haber verildi
    guests: Option<(Vec<String>, String)>, // önizlemeye gidecek dosyalar
    to_places: bool, // önizleme kapanınca hızlı panele dön
    resume: bool,
    explorer: std::sync::OnceLock<std::sync::mpsc::Sender<isize>>,
    note: Overlay,
    note_view: Toast,
    note_until: Instant,
    notes: Vec<Note>, // sırasını bekleyenler
    unread: bool,
    muted: Option<bool>,
    warned: [bool; 2],
    find_text: String, // arama kutusu bununla açılır
    skip_click: bool, // çift tıklamanın ikinci bırakışı
    picker: Option<Picker>,
    pick_at: Option<Instant>, // açık menü sönsün, sonra ekran dondurulsun
    carrying: bool,           // birisi elinde dosyayla adaların üstünde
    carried: Instant,         // bu ana kadar raf açık dursun: adadan adaya geçerken kaçmasın
    pull: Option<POINT>,      // raf adasına burada basıldı
    ticks: u32,
}

/// Olayın geldiği pencere.
enum From {
    Island(usize, usize),
    Popup,
    Card,
    Note,
    Other,
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        match args.get(1).map(String::as_str) {
            Some("--lisans") => {
                let text = concat!(include_str!("../LICENSE"), "\n", include_str!("../THIRD-PARTY.txt"));
                if let Some(path) = std::env::var_os("TEMP") {
                    let file = std::path::PathBuf::from(path).join("Adalar-Lisanslar.txt");
                    if std::fs::write(&file, text).is_ok() {
                        if let Some(dir)=security::system_dir(){
                            let _=std::process::Command::new(dir.join("notepad.exe")).arg(file).spawn();
                        }
                    }
                }
                return Ok(());
            }
            Some("--bekci") => {
                let number = |n: usize| args.get(n).and_then(|p| p.parse().ok()).unwrap_or(0);
                bar::guard(number(2), number(3));
                return Ok(());
            }
            Some("--oynat") => return player::run(args.get(2).map_or("", String::as_str)),
            Some("--pdf") => {
                peek::print_page(&args);
                return Ok(());
            }
            Some("--donustur") => {
                convert::run();
                return Ok(());
            }
            Some("--3mf") => {
                model::print(args.get(2).map_or("", String::as_str));
                return Ok(());
            }
            Some("--telefon") => {
                phone::serve();
                return Ok(());
            }
            Some("--tara") => {
                index::scan(&args[2..]);
                return Ok(());
            }
            #[cfg(debug_assertions)]
            Some("--ara") => {
                index::bench(&args[2], &args[3..]);
                return Ok(());
            }
            Some("--geri") => {
                bar::restore();
                return Ok(());
            }
            _ => {}
        }
        let _single = CreateMutexW(None, true, w!("AdalarRustTekKopya"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Ok(());
        }
        let again = args.iter().position(|a| a == "--yeniden").and_then(|i| args.get(i + 1)?.parse().ok());
        bar::start_guard(again.unwrap_or(0));
        std::panic::set_hook(Box::new(|e| {
            // Nerede çöktüğü kalsın; bekçi bizi yeniden açar
            if let Some(dir) = std::env::var_os("LOCALAPPDATA") {
                let _ = std::fs::write(std::path::Path::new(&dir).join("Adalar").join("hata.txt"), format!("{e}\n"));
            }
        }));
        OleInitialize(None)?; // sürükle bırak için

        let class = WNDCLASSW {
            style: CS_DBLCLKS,
            lpfnWndProc: Some(window_proc),
            hInstance: GetModuleHandleW(None)?.into(),
            lpszClassName: w!("Ada"),
            hIcon: LoadIconW(Some(GetModuleHandleW(None)?.into()), windows::core::PCWSTR(1usize as *const u16))?,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        RegisterClassW(&class);

        let mut app = App::new()?;
        app.g.glass.configure(app.look.theme);
        let main = app.window();
        SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(focus_changed), 0, 0, WINEVENT_OUTOFCONTEXT);
        SHELL_HOOK.store(RegisterWindowMessageW(w!("SHELLHOOK")), Relaxed);
        let _ = RegisterShellHookWindow(main);
        SetTimer(Some(main), 1, 120, None);
        extras::load();
        sensors::start(main);
        keys::listen(main);
        monitor::refresh(main, INPUTS);
        // Sınama: fare dock üstünde geziyormuş gibi yapar, kare sürelerini dosyaya yazar.
        app.run(args.iter().any(|a| a == "--olc"))
    }
}

impl App {
    fn new() -> Result<App> {
        let g = Gfx::new(1.0)?;
        let gauge = |glyph, heat| Gauge { status: -1, glyph, value: Spring::new(0.0, 45.0, 0.1), known: false, charging: false, heat };
        let popup = Overlay::new(420.0)?;
        let start = Start::new(popup.panel.hwnd, READY);
        let find = Find::new(popup.panel.hwnd, FOUND);
        let shelf = Shelf::new(popup.panel.hwnd, SHELVED);
        let files = Files::new(popup.panel.hwnd, FILES);
        let places = places::Places::new(popup.panel.hwnd, PLACES);
        shelf::accept(popup.panel.hwnd);

        clip::listen();
        let look = Look::load();
        theme::apply(&look);
        toasts::enable(look.toasts);
        toasts::start(popup.panel.hwnd, NOTES);
        let player = media::start(popup.panel.hwnd, MEDIA);
        let mut app = App {
            game:game::Mode::load(),
            sensor_hover:None, sensor_leave:None, sensor_pinned:false,
            overlay_windows: shell::read_setting(shell::SETTINGS, w!("OverlayWindows")).as_deref() != Some("0"),
            ear_until: Instant::now(),
            strip: pinned::Strip::new(),
            screens: vec![],
            kind: Kind::Calendar,
            views: Views { hardware:hardware::Panel::load(), start, center: Center::new(), tray: Tray::new(), list: List::new(260.0, vec![], 0.0), find, shelf, files, places, phone: phone::Phone::new(), model: Default::default() },
            before: HWND::default(),
            card: Overlay::new(420.0)?,
            cards: Cards::new(),
            card_want: None,
            card_shown: String::new(),
            card_since: Instant::now(),
            card_wait: false,
            bubble: Overlay::new(420.0)?,
            bubble_view: Bubble { slider: Slider::new(0.0), text: None, name: None },
            bubble_until: Instant::now(),
            console: Console::default(),
            pins: first_pins(),
            widgets: winter::Board::default(),
            winter: winter::Scene::default(),
            look,
            gauges: [gauge("\u{E95B}", false), gauge("\u{E765}", false), gauge("\u{E950}", true)],
            time: Default::default(),
            windows: vec![],
            live_audio: None,
            music: None,
            music_hot: None,
            player,
            mixer: vec![],
            own_sound: None,
            convert: vec![],
            to_phone: vec![],
            asked: false,
            guests: None,
            to_places: false,
            resume: false,
            explorer: Default::default(),
            note: Overlay::new(300.0)?,
            note_view: Toast::default(),
            note_until: Instant::now(),
            notes: vec![],
            unread: false,
            muted: audio::microphone(false).ok(),
            warned: [false; 2],
            find_text: String::new(),
            skip_click: false,
            picker: None,
            pick_at: None,
            carrying: false,
            carried: Instant::now(),
            pull: None,
            ticks: 0,
            popup,
            g,
        };
        app.build_screens()?;
        app.tick();
        Ok(app)
    }

    /// Ekrandan bağımsız, hep duran pencere: zamanlayıcı ve haberler buna gelir.
    fn window(&self) -> HWND {
        self.popup.panel.hwnd
    }

    fn build_screens(&mut self) -> Result<()> {
        self.popup.close();
        self.card.close();
        self.card_want = None;
        self.picker = None;
        for s in self.screens.drain(..) {
            for p in s.panels {
                shelf::refuse(p.hwnd);
                unsafe {
                    let _ = DestroyWindow(p.hwnd);
                }
            }
        }
        for m in shell::monitors() {
            self.g.scale = m.scale;
            let mut dock = Dock::new(&self.g, self.pins.clone());
            dock.set_look(&self.look);
            let panels = [Panel::new(0.0)?, Panel::new(0.05)?, Panel::new(0.10)?, Panel::new(0.13)?, Panel::new(0.03)?, Panel::new(0.08)?];
            panels.iter().for_each(|p| shelf::accept(p.hwnd));
            self.screens.push(Screen {
                rail: rail::Rail::new()?,
                m,
                panels,
                dock,
                arrow: Spring::new(0.0, 320.0, 0.25),
                visible: false,
                full: false,
                edge: 0,
                keep: Instant::now(),
            });
        }
        (self.popup.screen, self.card.screen, self.bubble.screen, self.note.screen) = (0, 0, 0, 0);
        self.note.close();
        self.ticks = 0;
        Ok(())
    }

    fn run(&mut self, bench: bool) -> Result<()> {
        let mut last = Instant::now();
        let mut idle = true;
        let begin = Instant::now();
        let mut frames: Vec<(f32, f32)> = vec![];
        loop {
            let mut msg = MSG::default();
            unsafe {
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    if msg.message == WM_QUIT {
                        return Ok(());
                    }
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
            for e in EVENTS.take() {
                self.handle(e);
                self.guests();
            }
            if bench {
                let t = begin.elapsed().as_secs_f32();
                if t > 9.0 {
                    let mut gaps: Vec<f32> = frames.iter().map(|f| f.0).collect();
                    let mut work: Vec<f32> = frames.iter().map(|f| f.1).collect();
                    gaps.sort_by(f32::total_cmp);
                    work.sort_by(f32::total_cmp);
                    let n = frames.len();
                    let report = format!(
                        "kare={n} fps={:.0} aralik_orta={:.2}ms aralik_%99={:.2}ms cizim_orta={:.2}ms cizim_%99={:.2}ms",
                        n as f32 / gaps.iter().sum::<f32>(),
                        gaps[n / 2] * 1000.0,
                        gaps[n * 99 / 100] * 1000.0,
                        work[n / 2] * 1000.0,
                        work[n * 99 / 100] * 1000.0
                    );
                    let _ = std::fs::write(std::env::temp_dir().join("adalar-olcum.txt"), report);
                    return Ok(());
                }
                if t > 3.0 {
                    let dock = &mut self.screens[0].dock;
                    let half = dock.body().1;
                    dock.moved(&self.g, ((t - 3.0) * 1.7).sin() * half * 0.7);
                }
            }

            let now = Instant::now();
            // Uykudan uyanınca geçen süreyi sayma, yoksa ilk karede sıçrar.
            let dt = if idle { 0.004 } else { (now - last).as_secs_f32().min(0.05) };
            last = now;
            self.winter.paint(&mut self.g,&self.look);
            let moving = self.step(dt);
            self.paint();
            if bench && begin.elapsed().as_secs_f32() > 3.0 && !idle {
                frames.push((dt, now.elapsed().as_secs_f32()));
            }
            idle = !moving;
            unsafe {
                if moving {
                    let _ = DwmFlush(); // ekranın bir sonraki karesini bekle
                } else {
                    self.winter.wait(&mut self.g,&self.look)?;
                }
            }
        }
    }

    // ---- Olaylar ----

    fn from(&self, h: HWND) -> From {
        if h == self.popup.panel.hwnd {
            return From::Popup;
        }
        if h == self.card.panel.hwnd {
            return From::Card;
        }
        if h == self.note.panel.hwnd {
            return From::Note;
        }
        for (s, screen) in self.screens.iter().enumerate() {
            if let Some(i) = screen.panels.iter().position(|p| p.hwnd == h) {
                return From::Island(s, i);
            }
        }
        From::Other
    }

    fn handle(&mut self, e: Event) {
        if self.drag_bar(&e){return}
        if self.widgets.editing() && self.widgets.editor_event(&e){
            if !matches!(e,Event::Move(..)|Event::Leave(..)){self.ticks=0;}
            if !self.widgets.editing(){self.settle();}
            return
        }
        if let Some(p) = &mut self.picker {
            match e {
                Event::Move(..) => return p.moved(),
                Event::Wheel(_, n) => return p.zoom(n),
                Event::Click(..) => {
                    p.moved();
                    let c = p.color();
                    self.end_pick();
                    return self.show_color(c);
                }
                Event::Menu(..) => return self.end_pick(),
                Event::Leave(_) | Event::Down(..) | Event::Double(..) | Event::Focus => return,
                _ => {}
            }
        }
        match e {
            Event::Carry(at) => {
                self.carrying = at.is_some();
                self.carried = Instant::now() + Duration::from_millis(2500);
                self.screens.iter_mut().for_each(|s| s.panels[SHELF].dirty = true);
                match at.map(|h| self.from(h)) {
                    Some(From::Island(s, _)) => {
                        self.close_card();
                        self.bubble_view.text = Some("Bırak, rafta dursun.".into());
                        let m = &self.screens[s].m;
                        self.show_bubble(s, (m.area.left + m.area.right) / 2, 60_000);
                    }
                    _ => self.bubble_until = Instant::now(),
                }
                self.arrange();
            }
            Event::Put(paths) => {
                let new = self.views.shelf.add(paths);
                self.views.shelf.open();
                self.shelf_changed();
                let s = self.screen_here();
                let m = &self.screens[s].m;
                self.bubble_view.text = Some(if new == 0 { "Zaten raftaydı.".into() } else { format!("{new} dosya rafta. Yeri değişmedi.") });
                self.show_bubble(s, (m.area.left + m.area.right) / 2, 1800);
                self.arrange();
            }
            Event::Click(h,x,y) if self.screens.iter().any(|s|s.rail.panel.hwnd==h)=>{
                if let Some(i)=self.screens.iter().position(|s|s.rail.panel.hwnd==h){self.rail_click(i,x,y);}
            }
            Event::Menu(h,_,_) if self.screens.iter().any(|s|s.rail.panel.hwnd==h)=>{
                if let Some(i)=self.screens.iter().position(|s|s.rail.panel.hwnd==h){self.toggle(Kind::Settings(7),i,None);}
            }
            Event::Move(h, x, y) => match self.from(h) {
                From::Popup if self.popup.open => {
                    let (x, y) = self.popup.point(x, y, self.screens[self.popup.screen].m.scale);
                    let view = self.views.get(&self.kind);
                    self.popup.redraw |= view.moved(x, y);
                    if let Some(act) = view.drag(x) {
                        self.act(act);
                    }
                }
                From::Card => {
                    let (x, y) = self.card.point(x, y, self.screens[self.card.screen].m.scale);
                    self.card.redraw |= self.cards.moved(x, y);
                }
                From::Note => {
                    let (x, y) = self.note.point(x, y, self.screens[self.note.screen].m.scale);
                    self.note.redraw |= self.note_view.moved(x, y);
                }
                From::Island(s, i) => {
                    if i==DOCK && self.widgets.rail==1 {self.screens[s].rail.hide();}
                    self.screens[s].panels[i].hover.to = 1.0;
                    if i==LEFT && (STAT*2. ..LEFT_WIDTH-5.).contains(&self.island_x(s,i,x)) && !self.popup.open {
                        self.sensor_hover.get_or_insert((s,Instant::now()));
                    } else { self.sensor_hover=None; }
                    if i == MUSIC {
                        let hot = music_button(self.island_x(s, MUSIC, x));
                        if hot != self.music_hot {
                            self.music_hot = hot;
                            self.screens[s].panels[MUSIC].dirty = true;
                        }
                    }
                    if let (SHELF, Some(p)) = (i, self.pull) {
                        let now = cursor();
                        if (now.x - p.x).abs().max((now.y - p.y).abs()) > 6 {
                            self.pull = None;
                            self.act(Act::ShelfPull(None));
                        }
                    }
                    if i == DOCK {
                        let x = self.dock_x(s, x);
                        let held = unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) } < 0;
                        if held && self.screens[s].dock.drag(x) {
                            self.screens[s].panels[DOCK].dirty = true;
                            self.close_card();
                            self.close_popup();
                            return;
                        }
                        self.screens[s].dock.moved(&self.g, x);
                        let over = self.screens[s].dock.item(x).filter(|i| !i.windows.is_empty());
                        self.want_card(over.map(|i| (s, i.key.clone())));
                    }
                }
                _ => {}
            },
            Event::Leave(h) => match self.from(h) {
                From::Popup => self.popup.redraw |= self.views.get(&self.kind).left(),
                From::Card => self.card.redraw |= self.cards.left(),
                From::Note => self.note.redraw |= self.note_view.left(),
                From::Island(s, i) => {
                    self.screens[s].panels[i].hover.to = 0.0;
                    if i==LEFT { self.sensor_hover=None; }
                    self.music_hot = self.music_hot.filter(|_| i != MUSIC);
                    if i == DOCK {
                        self.screens[s].dock.left();
                        self.want_card(None);
                        self.card_wait = false;
                    }
                }
                From::Other => {}
            },
            Event::Double(h, x, y) if matches!(self.from(h), From::Popup) && self.kind == Kind::Tray => {
                let (x, y) = self.popup.point(x, y, self.screens[self.popup.screen].m.scale);
                self.views.tray.double(x, y);
                self.skip_click = true;
            }
            Event::Double(h, x, _) if matches!(self.from(h), From::Island(_, ARROW)) => {
                if let From::Island(s, ARROW) = self.from(h) {
                    self.skip_click = self.strip.at(self.island_x(s, ARROW, x)).is_some_and(pinned::double);
                }
            }
            Event::Down(h, x, y) | Event::Double(h, x, y) => match self.from(h) {
                From::Popup => {
                    let (x, y) = self.popup.point(x, y, self.screens[self.popup.screen].m.scale);
                    if let Some(act) = self.views.get(&self.kind).down(x, y) {
                        self.act(act);
                    }
                }
                From::Island(s, DOCK) => {
                    let x = self.dock_x(s, x);
                    self.screens[s].dock.down(x);
                }
                From::Island(_, SHELF) => self.pull = Some(cursor()),
                _ => {}
            },
            Event::Click(_, _, _) if std::mem::take(&mut self.skip_click) => {}
            Event::Click(h, x, y) => match self.from(h) {
                From::Popup if self.popup.open => {
                    let (x, y) = self.popup.point(x, y, self.screens[self.popup.screen].m.scale);
                    self.popup.redraw = true;
                    if let Some(act) = self.views.get(&self.kind).click(x, y) {
                        self.act(act);
                    }
                    if matches!(self.kind,Kind::Look | Kind::Settings(1)) {
                        self.look.save();
                    }
                }
                From::Card => {
                    let (x, y) = self.card.point(x, y, self.screens[self.card.screen].m.scale);
                    if let Some(act) = self.cards.click(x, y) {
                        if !matches!(act, Act::Close(_)) {
                            self.close_card();
                        }
                        self.act(act);
                    }
                }
                From::Note => {
                    let (x, y) = self.note.point(x, y, self.screens[self.note.screen].m.scale);
                    if let Some(act) = self.note_view.click(x, y) {
                        self.act(act);
                    }
                }
                From::Island(s, DOCK) if self.screens[s].dock.drop() => self.order_changed(s),
                From::Island(s, i) => self.click_island(s, i, x),
                _ => {}
            },
            Event::Menu(h, x, y) => match self.from(h) {
                From::Popup if self.popup.open => {
                    let (x, y) = self.popup.point(x, y, self.screens[self.popup.screen].m.scale);
                    if let Some(act) = self.views.get(&self.kind).right(x, y) {
                        self.act(act);
                    }
                }
                From::Island(s, LEFT) => self.toggle(Kind::Hardware, s, None),
                From::Island(s, ARROW) => {
                    let pos = self.island_x(s, ARROW, x);
                    let sound = self.strip.width()..self.strip.width() + 34.0;
                    let icon = self.strip.at(pos).or_else(|| sound.contains(&pos).then_some(pinned::EAR));
                    if let Some(label) = icon.map(str::to_owned) {
                        self.close_popup();
                        pinned::context(label, self.window().0 as isize, s);
                    } else {
                        self.toggle(Kind::System, s, None);
                    }
                }
                From::Island(s, MUSIC) => self.toggle(Kind::Mixer, s, Some(cursor().x)),
                From::Island(s, DOCK) => {
                    let x = self.dock_x(s, x);
                    let Some(key) = self.screens[s].dock.item(x).map(|i| i.key.clone()) else { return };
                    let at = Some(cursor().x);
                    self.toggle(if key.is_empty() { Kind::System } else { Kind::Dock(key) }, s, at);
                }
                From::Island(s, _) => self.toggle(Kind::System, s, None),
                _ => {}
            },
            Event::Wheel(h, n) => {
                let popup = matches!(self.from(h), From::Popup) && self.popup.open;
                let ctrl = unsafe { GetAsyncKeyState(VK_CONTROL.0 as i32) } < 0;
                let r = shell::window_rect(h);
                let y = self.popup.point(0, cursor().y - r.top, self.screens[self.popup.screen].m.scale).1;
                if popup && self.views.get(&self.kind).wheel_at(y, n) {
                    self.popup.redraw = true;
                } else if let (true, From::Island(s, _)) = (ctrl, self.from(h)) {
                    self.resize(s, n);
                } else if !self.turn_app(h, cursor().x - r.left, Some(n)) {
                    self.turn_volume(n, h);
                }
            }
            Event::Middle(h, x) => {
                self.turn_app(h, x, None);
            }
            Event::Char(c) => {
                match self.kind {
                    _ if !self.popup.open => return,
                    Kind::Start => self.views.start.typed(c),
                    Kind::Find => {
                        self.views.find.typed(c);
                        self.find_apps();
                    }
                    Kind::Files => self.views.files.typed(c),
                    Kind::Places => self.views.places.typed(c),
                    _ => return,
                }
                self.popup.redraw = true;
            }
            Event::Key(k) => {
                let act = match self.kind {
                    _ if !self.popup.open => return,
                    Kind::Start => self.views.start.key(VIRTUAL_KEY(k)),
                    Kind::Find => self.views.find.key(VIRTUAL_KEY(k)),
                    Kind::Files => self.views.files.key(VIRTUAL_KEY(k)),
                    Kind::Places => self.views.places.key(VIRTUAL_KEY(k)),
                    _ => return,
                };
                self.popup.redraw = true;
                if let Some(act) = act {
                    self.act(act);
                }
            }
            Event::Message(m, w) => self.message(m, w),
            Event::Flash(w) => self.screens.iter_mut().for_each(|s| {
                s.dock.call(w);
                s.panels[DOCK].dirty = true;
            }),
            Event::Windows => self.ticks = 0,
            Event::Focus => self.focus(),
            Event::Tick => self.tick(),
            Event::Poll => self.poll(),
            Event::Wallpaper => {
                theme::forget_wallpaper();
                self.g.glass = Default::default();
                if matches!(self.look.theme, WALLPAPER | LIQUID) || self.look.accent == 0 {
                    self.look_changed();
                }
            }
            Event::Screen => {
                self.winter.refresh_rate();
                let now = shell::monitors();
                let same = now.len() == self.screens.len()
                    && now.iter().zip(&self.screens).all(|(a, s)| {
                        a.handle == s.m.handle && a.area == s.m.area && a.scale == s.m.scale
                    });
                if !same && !now.is_empty() {
                    let _ = self.build_screens();
                }
            }
        }
    }

    fn message(&mut self, m: u32, w: usize) {
        match m {
            WM_APP => self.read_gauges(),
            PHONE_FOLDER => {
                self.views.phone.folder=phone::folder_label();
                self.refresh_menu();
                self.popup.redraw=true;
                self.tell(if w==1 {"Telefondan al klasörü değiştirildi."} else {"Kayıt klasörü değiştirilemedi."});
            }
            MENU_FAILED => self.tell("Simge menüsü açılamadı."),
            AUDIO_FALLBACK if w < self.screens.len() => self.toggle(Kind::Tray, w, None),
            READY => {
                if let Some(s) = self.screens.get(self.popup.screen) {
                    self.g.scale = s.m.scale;
                }
                if self.views.start.receive(&self.g) && self.kind == Kind::Start {
                    self.popup.redraw |= self.popup.open;
                }
                if self.popup.open && self.kind == Kind::Find {
                    self.find_apps();
                }
            }
            keys::START => {
                let s = self.screen_here();
                self.toggle(Kind::Start, s, None);
            }
            keys::FIND => {
                let s = self.screen_here();
                self.find_text = String::new();
                self.toggle(Kind::Find, s, None);
            }
            FOUND if self.popup.open && self.kind == Kind::Find => {
                self.views.find.receive();
                self.popup.redraw = true;
            }
            keys::PICK => self.start_pick(),
            SHELVED => {
                self.views.shelf.receive(&self.g);
                self.popup.redraw |= self.popup.open && self.kind == Kind::Shelf;
            }
            CONVERTED => {
                let state = convert::state();
                if state.done && self.views.shelf.work.take().is_some() {
                    self.views.shelf.add(state.made.clone());
                    if self.popup.open && self.kind == Kind::Shelf {
                        self.views.shelf.open();
                    }
                    self.shelf_changed();
                    self.tell(&match (state.made.len(), state.fails.as_slice()) {
                        (0, [f, ..]) => format!("Olmadı. {f}"),
                        (n, []) => format!("{n} yeni dosya rafta."),
                        (n, f) => format!("{n} dosya hazır, {} tanesi olmadı.", f.len()),
                    });
                    self.arrange();
                }
                self.popup.redraw |= self.popup.open && self.kind == Kind::Shelf;
            }
            keys::LOOK => {
                if self.popup.open && (self.kind == Kind::Model || self.kind == Kind::Files && self.views.files.is_guest()) {
                    self.close_popup();
                } else {
                    let target=self.popup.panel.hwnd;
                    let _ = self.explorer.get_or_init(||explorer::start(target, EXPLORED)).send(w as isize);
                }
            }
            EXPLORED => {
                let found = explorer::FOUND.lock().unwrap().take();
                if let Some((path, all, front)) = found.filter(|f| std::path::Path::new(&f.0).is_file()) {
                    let front = HWND(front as _);
                    if model::is_model(&path) {
                        self.look_at(path, front);
                    } else {
                        let r = shell::window_rect(front);
                        let on = shell::monitor_of(front);
                        let s = self.screens.iter().position(|s| s.m.handle == on).unwrap_or(0);
                        self.preview(all, path, s, (r.left + r.right) / 2, false);
                    }
                }
            }
            MODELLED => {
                self.views.model.receive();
                self.popup.redraw |= self.popup.open && self.kind == Kind::Model;
            }
            PHONED => {
                let new = self.views.phone.receive();
                let shown = self.popup.open && self.kind == Kind::Phone;
                if let (Some(p), false) = (new.last(), shown) {
                    self.tell(&format!("Telefondan geldi: {}", p.rsplit('\\').next().unwrap_or(p)));
                }
                self.popup.redraw |= shown;
            }
            PLACES => {
                self.views.places.receive();
                self.popup.redraw |= self.popup.open && self.kind == Kind::Places;
            }
            FILES => {
                self.views.files.receive(&self.g);
                self.popup.redraw |= self.popup.open && self.kind == Kind::Files;
            }
            keys::ESCAPE if self.widgets.editing()=>{self.widgets.cancel_edit();self.settle();self.ticks=0;},
            keys::ESCAPE if self.picker.is_some() => self.end_pick(),
            keys::ESCAPE if self.popup.open && self.kind == Kind::Files && self.views.files.back() => self.popup.redraw = true,
            keys::ESCAPE => self.close_popup(),
            INPUTS => self.refresh_menu(),
            MEDIA => self.read_music(),
            NOTES if w == 1 => {
                let fresh = std::mem::take(&mut *toasts::FRESH.lock().unwrap());
                fresh.into_iter().for_each(|n| self.notify(n));
            }
            NOTES => {
                let all = toasts::ALL.lock().unwrap().clone();
                self.views.center.receive(all);
                self.popup.redraw |= self.popup.open && self.kind == Kind::Calendar;
            }
            CONSOLE => {
                self.console.answered(w == 1);
                if w != 1 {
                    self.tell("Monitör HDMI'ya geçmedi, konsol modu açılmadı.");
                }
            }
            SWITCHED if w != 1 => self.tell("Monitör girişi değişmedi. Monitörün tuşundan seçebilirsin."),
            _ => {}
        }
    }

    /// Farenin bulunduğu ekran; konsola verilmişse öbürü (orada açılırsa görünmez).
    fn screen_here(&self) -> usize {
        let p = cursor();
        let here = self.screens.iter().position(|s| inside(&s.m.area, p)).unwrap_or(0);
        let taken = self.console.active && self.screens.get(here).is_some_and(|s| s.m.device == self.console.device);
        if taken { self.screens.iter().position(|s| s.m.device != self.console.device).unwrap_or(here) } else { here }
    }

    /// Aramadaki uygulama satırları.
    fn find_apps(&mut self) {
        let scale = self.g.scale;
        let found: Vec<(String, String)> =
            self.views.start.matches(self.views.find.query(), 3).into_iter().map(|a| (a.name.clone(), a.id.clone())).collect();
        let hits = found.into_iter().map(|(name, id)| AppHit { icon: self.views.start.icon(&id, scale), name, id }).collect();
        self.views.find.set_apps(hits);
        self.popup.redraw = true;
    }

    /// Program yolu ya da kimliğinden okunur ad.
    fn name_of(&self, key: &str) -> String {
        let low = key.to_lowercase();
        let file = format!("\\{}.exe", low.trim_end_matches(".exe")); // kimi uygulama yalnız "opera.exe" diye tanıtır
        let known = self.views.start.apps.iter().filter(|a| a.id == key || a.key() == low || a.key().ends_with(&file)).min_by_key(|a| a.name.len());
        match known {
            Some(a) => a.name.clone(),
            None if key.is_empty() => "Windows sesleri".into(),
            None if key.contains(":\\") => shell::program_name(key),
            None => key.rsplit('.').find(|p| p.len() > 3 && !p.bytes().all(|b| b.is_ascii_digit())).unwrap_or(key).into(),
        }
    }

    fn click_island(&mut self, s: usize, i: usize, x: i32) {
        match i {
            LEFT if self.island_x(s,i,x)>=LEFT_WIDTH-5. && self.screens[s].left_width(&self.look)>LEFT_WIDTH => {
                self.popup.screen=s;
                if extras::enabled(extras::MIC) && self.island_x(s,i,x)<LEFT_WIDTH+29. {
                    self.act(Act::Microphone);
                }else{self.act(Act::Settings(6));}
            }
            LEFT if self.island_x(s,i,x)>=2.*STAT => {
                if self.popup.open && self.kind==Kind::Hardware && !self.sensor_pinned {self.sensor_pinned=true;}
                else {self.toggle(Kind::Hardware,s,None);}
            }
            LEFT => self.toggle(Kind::Control, s, None),
            ARROW => {
                let pos = self.island_x(s, ARROW, x);
                if let Some(label) = self.strip.at(pos).map(str::to_owned) {
                    self.close_popup();
                    pinned::invoke(label, self.window().0 as isize, s);
                } else if (self.strip.width()..self.strip.width() + 34.0).contains(&pos) {
                    self.close_popup();
                    if self.overlay_windows || self.look.smart {
                        bar::prepare_audio(&self.screens[s].m, self.reach());
                        self.ear_until = Instant::now() + Duration::from_millis(450);
                    }
                    pinned::invoke(pinned::EAR.into(), self.window().0 as isize, s);
                } else {
                    self.toggle(Kind::Tray, s, None);
                }
            }
            CLOCK => self.toggle(Kind::Calendar, s, None),
            SHELF => {
                if self.pull.take().is_some() {
                    self.toggle(Kind::Shelf, s, None); // sürüklemenin sonu değil, tıklama
                }
            }
            MUSIC => {
                let ask = match music_button(self.island_x(s, MUSIC, x)) {
                    Some(0) => media::Ask::Previous,
                    Some(1) => media::Ask::Toggle,
                    Some(_) => media::Ask::Next,
                    None if media::SOURCES.lock().unwrap().len() > 1 => return self.toggle(Kind::Mixer, s, Some(cursor().x)),
                    None => return self.show_player(),
                };
                let _ = self.player.send(ask);
            }
            _ => {
                let x = self.dock_x(s, x);
                self.card.close(); // hangi simgede olduğumuz unutulmaz; yoksa fare kıpırdayınca kart yine açılır
                self.card_wait = true;
                match self.screens[s].dock.click(x) {
                    Some(act) => self.act(act),
                    None => self.close_popup(),
                }
            }
        }
    }

    // ---- Renk seçici ----

    fn start_pick(&mut self) {
        if self.picker.is_none() {
            self.close_popup();
            self.close_card();
            self.pick_at = Some(Instant::now() + Duration::from_millis(180));
            self.start_poll();
        }
    }

    fn end_pick(&mut self) {
        self.picker = None;
        self.settle();
    }

    /// Rengi panoya koyar, öbür yazılışlarıyla gösterir.
    fn show_color(&mut self, c: Rgb) {
        clip::copy(self.window(), &picker::hex(c));
        picker::remember(c);
        let (p, s) = (cursor(), self.screen_here());
        self.open(Kind::Color(c), s, p.x, p.y - 12);
    }

    fn focus(&mut self) {
        let front = unsafe { GetForegroundWindow() };
        if bar::windows_start(front) {
            // Tuşu yakalayamadık (yönetici penceresi öndeydi): Windows'unkini kapat, bizimkini aç.
            shell::press(&[VK_ESCAPE]);
            self.message(keys::START, 0);
            return;
        }
        let ours = matches!(self.from(front), From::Popup);
        if self.popup.open && !ours && !front.is_invalid() {
            self.popup.close(); // başka pencere öne geçti
            self.settle();
        }
        for s in &mut self.screens {
            s.panels[DOCK].dirty |= s.dock.focus();
            if s.visible {
                s.panels.iter().filter(|p| p.show.to > 0.0).for_each(Panel::put_on_top);
            }
        }
        for o in [&self.popup, &self.card, &self.bubble, &self.note] {
            if o.open {
                o.panel.put_on_top();
            }
        }
        self.stage();
        self.ticks = 0; // pencere listesine hemen bak
        self.tick();
    }

    /// Oynayan videoyu büyük görünümün üstünde tutar; görünüm kapandıysa susturur.
    fn stage(&mut self) {
        if !self.popup.open || self.kind != Kind::Files {
            return self.views.files.hush();
        }
        if self.popup.panel.show.x > 0.9 {
            let at = shell::window_rect(self.popup.panel.hwnd);
            self.views.files.stage(POINT { x: at.left, y: at.top }, self.screens[self.popup.screen].m.scale, EDGE);
        }
    }

    /// Farenin adanın gövdesindeki yeri.
    fn island_x(&self, s: usize, i: usize, x: i32) -> f32 {
        debug_assert!(i != DOCK);
        x as f32 / (self.screens[s].m.scale * self.look.size) - MARGIN
    }

    fn dock_x(&self, s: usize, x: i32) -> f32 {
        let s = &self.screens[s];
        let w = s.panels[DOCK].surface.as_ref().map_or(0, |s| s.w);
        (x as f32 - w as f32 / 2.0) / (s.m.scale * self.look.size)
    }

    // ---- Açılan paneller ----

    /// Adaların üstünde açılanların alt kenarı.
    /// İndirilenler'in büyük görünümü, başka yerden gelen dosyalarla.
    fn preview(&mut self, all: Vec<String>, chosen: String, s: usize, center: i32, from_places: bool) {
        self.to_places = from_places;
        self.guests = Some((all, chosen));
        let bottom = self.above(s);
        self.open(Kind::Files, s, center, bottom);
    }

    /// Her olaydan sonra: hızlı panel önizleme istedi mi, misafir önizleme kapandı mı?
    fn guests(&mut self) {
        let open = self.popup.open;
        if let Some((all, chosen)) = self.views.places.wants().filter(|_| open && self.kind == Kind::Places) {
            let s = self.popup.screen;
            let area = self.screens[s].m.area;
            return self.preview(all, chosen, s, (area.left + area.right) / 2, true);
        }
        if !self.views.files.is_guest() {
            return;
        }
        let leave = self.views.files.wants_to_leave();
        if !(self.popup.open && self.kind == Kind::Files) {
            self.views.files.end_guest();
        } else if leave && std::mem::take(&mut self.to_places) {
            let s = self.popup.screen;
            let area = self.screens[s].m.area;
            let bottom = self.above(s);
            self.resume = true; // panel kaldığı klasörde ve seçimde kalsın
            self.open(Kind::Places, s, (area.left + area.right) / 2, bottom);
            self.views.files.end_guest();
        } else if leave {
            self.close_popup();
            self.views.files.end_guest();
        }
    }

    /// Gezgin penceresinin ortasında 3D görünüm.
    fn look_at(&mut self, path: String, front: HWND) {
        let h = self.window();
        self.views.model.open(path, h, MODELLED);
        let r = shell::window_rect(front);
        let on = shell::monitor_of(front);
        let s = self.screens.iter().position(|s| s.m.handle == on).unwrap_or(0);
        let m = &self.screens[s].m;
        let half = (self.views.model.size().1 * m.scale / 2.0) as i32;
        let bottom = ((r.top + r.bottom) / 2 + half).min(self.above(s)).max(m.area.top + half * 2);
        self.open(Kind::Model, s, (r.left + r.right) / 2, bottom);
    }

    fn above(&self, s: usize) -> i32 {
        let m = &self.screens[s].m;
        m.area.bottom - (self.reach() * m.scale) as i32
    }

    /// Ekranın altından adaların üstündeki boşluğun sonuna kadar.
    fn reach(&self) -> f32 {
        (self.look.height + MARGIN) * self.look.size + GAP
    }

    fn toggle(&mut self, kind: Kind, s: usize, center: Option<i32>) {
        if self.popup.open && self.kind == kind && self.popup.screen == s {
            self.close_popup();
            return;
        }
        let m = &self.screens[s].m;
        let px = |v: f32| (v * m.scale) as i32;
        let center = center.unwrap_or(match kind {
            Kind::Control | Kind::Hardware => m.area.left, // kenara yaslanır
            Kind::Calendar | Kind::System => m.area.right,
            Kind::Shelf => m.area.right - px((MARGIN + clock_width(&self.look) + GAP * 2.0 + self.strip.width() + SOUND_WIDTH + SHELF_WIDTH / 2.0) * self.look.size),
            Kind::Tray => m.area.right - px((MARGIN + clock_width(&self.look) + GAP + SOUND_WIDTH / 2.0) * self.look.size),
            _ => (m.area.left + m.area.right) / 2,
        });
        // Arama ekranın ortasında, üst üçte birde açılır
        let bottom = if kind == Kind::Find { m.area.top + (m.area.bottom - m.area.top) / 6 + px(self.views.find.size().1) } else { self.above(s) };
        self.open(kind, s, center, bottom);
    }

    fn open(&mut self, kind: Kind, s: usize, center: i32, bottom: i32) {
        if self.widgets.editing(){self.widgets.cancel_edit();self.settle();}
        self.close_card();
        self.g.scale = self.screens[s].m.scale;
        let front = unsafe { GetForegroundWindow() };
        if front != self.window() {
            self.before = front;
        }
        self.sensor_hover=None;
        self.sensor_leave=None;
        self.sensor_pinned=true;
        self.kind = kind;
        match &self.kind {
            Kind::Hardware => {},
            Kind::Start => self.views.start.open(),
            Kind::Find => {
                rates::refresh(self.window(), FOUND);
                self.views.find.open(self.before, std::mem::take(&mut self.find_text));
                self.find_apps();
            }
            Kind::Shelf => self.views.shelf.open(),
            Kind::Phone => {
                let h = self.window();
                let send = std::mem::take(&mut self.to_phone);
                self.views.phone.open(h, PHONED, send);
            }
            Kind::Places => {
                let open = self.screens[s].dock.by_key(&self.explorer_key()).map_or(vec![], |i| i.windows.clone());
                self.views.places.windows = open.into_iter().map(|w| (w, shell::title(w))).collect();
                if !std::mem::take(&mut self.resume) {
                    self.views.places.open();
                }
            }
            Kind::Files => {
                self.views.files.shelved = self.views.shelf.paths(None);
                let m = &self.screens[s].m;
                self.views.files.room = ((m.area.right - m.area.left) as f32 / m.scale, (self.above(s) - m.area.top) as f32 / m.scale);
                match self.guests.take() {
                    Some((all, chosen)) => self.views.files.guest(all, &chosen, self.screens[s].m.scale),
                    None => self.views.files.open(),
                }
            }
            Kind::Mixer => {
                self.mixer = audio::apps();
                self.views.list = List::new(330.0, self.rows(), 0.0);
                self.views.list.tunes = self.mixer.iter().map(|a| Slider::new(a.level)).collect();
            }
            Kind::Calendar => {
                self.views.center.open();
                self.unread = false;
                self.screens.iter_mut().for_each(|s| s.panels[CLOCK].dirty = true);
                toasts::ask(toasts::Ask::List);
                self.note.close();
                self.notes.clear();
            }
            Kind::Tray => {
                self.views.tray.slider = Slider::new(audio::volume());
                self.views.tray.refresh(&self.g);
            }
            k => {
                let width = if matches!(k,Kind::Settings(_)){544.0} else if matches!(k, Kind::Control | Kind::Quick | Kind::Look) { 290.0 } else { 244.0 };
                self.views.list = List::new(width, self.rows(), audio::volume());
                if let Kind::Settings(page)=k {self.views.list.settings=Some(*page);}
                if matches!(k,Kind::Look | Kind::Settings(1)) {
                    self.views.list.tunes = (0..4).map(|n| Slider::new(self.look.part(n))).collect();
                }
                if *k == Kind::Control {
                    monitor::refresh(self.window(), INPUTS);
                }
            }
        }
        if self.widgets.rail!=3 { self.screens[s].rail.hide(); }
        self.popup.show(s, center, bottom);
        self.settle();
        unsafe {
            // Açan tıklama "dışarı tıklama" sayılmasın
            GetAsyncKeyState(VK_LBUTTON.0 as i32);
            GetAsyncKeyState(VK_RBUTTON.0 as i32);
        }
        if matches!(self.kind, Kind::Start | Kind::Find | Kind::Files | Kind::Places) {
            take_focus(self.window()); // yazı yazılabilsin
        }
        self.start_poll();
    }

    fn close_popup(&mut self) {
        if !self.popup.open {
            return;
        }
        self.popup.close();
        self.settle();
        unsafe {
            if GetForegroundWindow() == self.window() && !self.before.is_invalid() {
                let _ = SetForegroundWindow(self.before); // yazdığın yere geri dön
            }
        }
    }

    /// Panel açıldı ya da kapandı: ok ve Esc ona göre.
    fn settle(&mut self) {
        keys::PANEL_OPEN.store(self.popup.open || self.widgets.editing(), Relaxed);
        for (i, s) in self.screens.iter_mut().enumerate() {
            s.arrow.to = (self.popup.open && self.kind == Kind::Tray && self.popup.screen == i) as i32 as f32;
        }
    }

    fn start_poll(&self) {
        unsafe {
            SetTimer(Some(self.window()), 2, 30, None);
        }
    }

    fn rows(&self) -> Vec<Row> {
        self.rows_for(&self.kind)
    }

    fn rows_for(&self,kind:&Kind) -> Vec<Row> {
        let screens = self.screens.len();
        match kind {
            Kind::Settings(page)=>self.settings_rows(*page),
            Kind::Quick => vec![
                Row::Caption("Hızlı panel".into()),
                Row::Split(vec![("Wi-Fi".into(),false,Act::Launch("ms-settings:network-wifi".into())),("Bluetooth".into(),false,Act::Launch("ms-settings:bluetooth".into())),("Parlaklık".into(),false,Act::Launch("ms-settings:display".into()))]),
                Row::Caption("Ses ve medya".into()),Row::Volume,
                Row::Split(pick(&["Önceki","Oynat / Dur","Sonraki"],255,Act::Playback)),
                item("\u{E767}","Ses çıkışı ve uygulama sesleri",Act::Controls),
                item("\u{E722}","Ekran görüntüsü",Act::Capture),
                item("\u{ECA5}","Widget’lar ve bilgi şeridi",Act::Settings(7)),
                Row::Split(vec![("Kilitle".into(),false,Act::Lock),("Uyku".into(),false,Act::Sleep)])
            ],
            Kind::Control => {
                let mut rows = vec![];
                if self.console.active || (screens > 1 && Console::candidate().is_some()) {
                    let text = if self.console.active { "Konsol modu açık" } else { "Konsol modu" };
                    rows.push(Row::Item {
                        glyph: "\u{E7FC}",
                        text: text.into(),
                        note: String::new(),
                        on: self.console.active,
                        act: Act::Console,
                    });
                }
                for m in monitor::LIST.lock().unwrap().iter() {
                    rows.push(Row::Caption(format!("Ekran {} girişi", m.number)));
                    let mut all = m.all.clone();
                    all.sort();
                    rows.push(Row::Split(
                        all.iter()
                            .filter_map(|i| {
                                let name = monitor::name(*i, &m.all)?;
                                Some((name.to_string(), m.current == Some(*i), Act::Input(m.device.clone(), *i)))
                            })
                            .collect(),
                    ));
                }
                rows.push(Row::Caption("Ses çıkışı".into()));
                let headset = sensors::HEADSET.load(Relaxed);
                for o in audio::outputs() {
                    let battery = o.name.contains("Arctis Nova 3X") && headset >= 0;
                    rows.push(Row::Item {
                        glyph: if o.name.contains("Arctis") { "\u{E95B}" } else { "\u{E767}" },
                        note: if battery { format!("%{}", headset & 0xFF) } else { String::new() },
                        text: o.name,
                        on: o.current,
                        act: Act::Output(o.id),
                    });
                }
                rows.push(Row::Volume);
                rows.push(item("\u{E9E9}", "Uygulama sesleri", Act::Mixer));
                rows.push(item("\u{E713}", "Hızlı panel", Act::Quick));
                rows.push(item("\u{E790}", "Boyut, renk ve stil", Act::Look));
                rows.push(item("\u{E713}", "Adalar Ayarları", Act::Settings(0)));
                rows
            }
            Kind::Look => vec![
                Row::Split(pick(&THEMES[..4], self.look.theme, Act::Theme)),
                Row::Split(pick(&THEMES[4..8], self.look.theme.wrapping_sub(4), |i| Act::Theme(i+4))),
                Row::Split(pick(&THEMES[8..], self.look.theme.wrapping_sub(8), |i| Act::Theme(i+8))),
                Row::Split(pick(&SHAPES, self.look.shape, Act::Shape)),
                Row::Colors(self.look.accent),
                Row::Split(pick(&winter::PETS[..3], self.look.pet, Act::Pet)),
                Row::Split(pick(&winter::PETS[3..6], self.look.pet.wrapping_sub(3), |i| Act::Pet(i+3))),
                Row::Split(pick(&winter::PETS[6..], self.look.pet.wrapping_sub(6), |i| Act::Pet(i+6))),
                toggle("\u{E9CA}", "Masaüstünde kar", self.look.snow, Act::Snow),
                Row::Tune(0, "Boyut", format!("%{:.0}", self.look.size * 100.0)),
                Row::Tune(1, "Kalınlık", format!("{:.0}", self.look.height)),
                Row::Tune(2, "Büyüme", format!("%{:.0}", self.look.grow * 43.4)),
                Row::Tune(3, "Doluluk", format!("%{:.0}", self.look.opacity * 100.0)),
                item("\u{E777}", "Varsayılana dön", Act::LookReset),
            ],
            Kind::System => vec![
                item("\u{E713}", "Adalar Ayarları", Act::Settings(0)),
                toggle("\u{E7FC}", "Otomatik oyun modu", self.game.enabled, Act::GameMode),
                Row::Item { glyph: "\u{EF3C}", text: "Renk seç".into(), note: "Win+Shift+C".into(), on: false, act: Act::PickColor },
                item("\u{E896}", "İndirilenler", Act::Files),
                item("\u{E7B8}", "Dosya rafı", Act::Shelf),
                item("\u{E8EA}", "Telefondan al", Act::Phone),
                item("\u{E790}", "Boyut, renk ve stil", Act::Look),
                item("\u{E713}", "Windows ayarları", Act::Launch("ms-settings:".into())),
                item("\u{E9D9}", "Görev Yöneticisi", Act::Launch("taskmgr.exe".into())),
                toggle("\u{E73F}", "Adaları sabit tut", !self.look.smart, Act::SmartHide),
                toggle("\u{E740}", "Pencerelerin üzerinde göster", self.overlay_windows, Act::OverlayWindows),
                toggle("\u{EA8F}", "Bildirimler bizden", self.look.toasts, Act::OwnToasts),
                toggle("\u{E7B5}", "Windows açıldığında başlat", shell::autostart(), Act::Autostart),
                item("\u{E711}", "Adalar’ı kapat", Act::Quit),
            ],
            Kind::Power => vec![
                item("\u{E72E}", "Kilitle", Act::Lock),
                item("\u{E708}", "Uyku", Act::Sleep),
                item("\u{E777}", "Yeniden başlat", Act::Restart),
                item("\u{E7E8}", "Bilgisayarı kapat", Act::Shutdown),
            ],
            Kind::App(i) => {
                let Some(app) = self.views.start.apps.get(*i) else { return vec![] };
                let mut rows = vec![item("\u{E8A7}", "Aç", Act::App(app.id.clone()))];
                if !app.target.is_empty() {
                    rows.push(item("\u{E7EF}", "Yönetici olarak aç", Act::Admin(app.link())));
                }
                rows.push(self.pin_row(&app.key(), &app.name, &app.link()));
                rows.push(item("\u{E8B3}", "Grubunu değiştir", Act::GroupMenu(*i)));
                if !app.target.is_empty() {
                    rows.push(item("\u{E8B7}", "Dosya konumu", Act::Locate(app.target.clone())));
                }
                rows
            }
            Kind::Group(i) => {
                let Some(app) = self.views.start.apps.get(*i) else { return vec![] };
                let mut rows = vec![Row::Caption(app.name.clone())];
                rows.extend(start::GROUPS.iter().enumerate().map(|(n, name)| toggle("\u{E8B7}", name, app.group == n, Act::Group(app.id.clone(), n))));
                rows
            }
            Kind::Color(c) => {
                let mut rows = vec![Row::Caption(format!("{} kopyalandı", picker::hex(*c)))];
                for text in [picker::hex(*c), picker::rgb(*c), picker::hsl(*c)] {
                    rows.push(item("\u{E8C8}", text.clone(), Act::Copy(text)));
                }
                rows.push(Row::Caption("Son seçtiklerin".into()));
                rows.push(Row::Paints(picker::recent()));
                rows.push(item("\u{EF3C}", "Bir daha seç", Act::PickColor));
                rows
            }
            Kind::Convert => {
                let name = match self.convert.as_slice() {
                    [one] => one.rsplit('\\').next().unwrap_or(one).to_string(),
                    all => format!("Raftaki {} dosya", all.len()),
                };
                let many = self.convert.len() > 1;
                let one = |(id, glyph, text, n): (&'static str, &'static str, &'static str, usize)| Row::Item {
                    glyph,
                    text: text.into(),
                    note: if many { format!("{n} dosya") } else { String::new() },
                    on: false,
                    act: Act::Convert(id),
                };
                std::iter::once(Row::Caption(name)).chain(convert::choices(&self.convert).into_iter().map(one)).collect()
            }
            Kind::Mixer => {
                let mut rows = vec![];
                let sources = media::SOURCES.lock().unwrap().clone();
                if sources.len() > 1 {
                    rows.push(Row::Caption("Müzik adasında hangisi görünsün?".into()));
                    for (n, s) in sources.into_iter().enumerate() {
                        let text = if s.title.is_empty() { self.name_of(&s.app) } else { format!("{} · {}", self.name_of(&s.app), s.title) };
                        rows.push(toggle(if s.playing { "\u{E768}" } else { "\u{E769}" }, &text, s.shown, Act::Source(n)));
                    }
                }
                rows.push(Row::Caption(if self.mixer.is_empty() { "Şu an ses açan uygulama yok" } else { "Uygulama sesleri" }.into()));
                for (n, a) in self.mixer.iter().enumerate() {
                    let icon = shell::icon(&a.key, 32).filter(|_| !a.key.is_empty()).and_then(|(p, w, h)| self.g.bitmap(&p, w, h));
                    rows.push(Row::Mix(n, self.name_of(&a.key), icon));
                }
                rows
            }
            Kind::Dock(key) if key == files::LINK => {
                let mut rows = vec![item("\u{E8A7}", "Aç", Act::Files)];
                rows.extend(files::folder().map(|f| item("\u{E8B7}", "Klasörü aç", Act::OpenFile(f))));
                rows.push(item("\u{E8EA}", "Telefondan al", Act::Phone));
                rows.push(self.pin_row(key, "İndirilenler", key));
                rows
            }
            Kind::Dock(key) => {
                let Some(i) = self.screens.get(self.popup.screen).and_then(|s| s.dock.by_key(key)) else { return vec![] };
                let known = self.views.start.find(key);
                let link = i.link.clone().or_else(|| known.map(|a| a.link())).unwrap_or_else(|| {
                    if key.contains(":\\") { key.clone() } else { format!("shell:AppsFolder\\{key}") }
                });
                let open = i.windows.len();
                let explorer = key.ends_with(shell::EXPLORER);
                let fresh = if open > 0 || explorer { Act::NewWindow(key.clone(), link.clone()) } else { Act::Launch(link.clone()) };
                let mut rows = vec![item("\u{E8A7}", if open > 0 || explorer { "Yeni pencere" } else { "Aç" }, fresh)];
                if explorer {
                    rows.insert(0, item("\u{E823}", "Hızlı erişim", Act::Places));
                }
                rows.push(self.pin_row(key, known.map_or(&i.name, |a| &a.name), &link));
                if open>0 && !explorer {
                    rows.push(toggle("\u{E7FC}", "Oyun olarak tanı", self.game.marked(key), Act::GameRule(key.clone())));
                }
                if open == 1 && screens > 1 {
                    rows.push(item("\u{E7F4}", "Diğer ekrana taşı", Act::NextScreen(i.windows[0])));
                }
                if open > 0 {
                    let text = if open > 1 { format!("{open} pencereyi de kapat") } else { "Pencereyi kapat".into() };
                    rows.push(item("\u{E711}", text, Act::Close(i.windows.clone())));
                }
                rows
            }
            _ => vec![],
        }
    }

    fn explorer_key(&self) -> String {
        self.pins.iter().find(|p| p.key.ends_with(shell::EXPLORER)).map_or_else(|| "c:\\windows\\explorer.exe".into(), |p| p.key.clone())
    }

    fn pin_row(&self, key: &str, name: &str, link: &str) -> Row {
        if self.pins.iter().any(|p| p.key == key) {
            item("\u{E77A}", "Dock'tan kaldır", Act::Unpin(key.into()))
        } else {
            item("\u{E718}", "Dock'a sabitle", Act::Pin(shell::Pin { name: name.into(), link: link.into(), key: key.into() }))
        }
    }

    /// Açık menünün satırlarını yeniler (seçim ya da monitör bilgisi değişti).
    fn refresh_menu(&mut self) {
        if self.popup.open && matches!(self.kind, Kind::Control | Kind::System | Kind::Look | Kind::Settings(_) | Kind::Mixer) {
            let rows = self.rows();
            self.views.list.replace(rows);
            self.popup.redraw = true;
        }
    }

    /// Raf değişti: adası ve açık pencere tazelensin.
    fn shelf_changed(&mut self) {
        self.screens.iter_mut().for_each(|s| s.panels[SHELF].dirty = true);
        self.views.files.shelved = self.views.shelf.paths(None);
        self.popup.redraw |= self.popup.open && matches!(self.kind, Kind::Shelf | Kind::Files);
    }

    /// Dosyaları fareye verir; bırakılana kadar dönmez.
    fn pull_out(&mut self, paths: Vec<String>, from_shelf: bool) {
        if paths.is_empty() {
            return self.tell("Bu dosya artık yerinde değil.");
        }
        keys::PANEL_OPEN.store(true, Relaxed); // Esc bize gelsin, sürüklemeyi bıraktırsın
        unsafe {
            let _ = ReleaseCapture();
        }
        let _ = shelf::pull(self.window(), &paths, from_shelf);
        unsafe {
            // Bırakırken basılı olan tuş "dışarı tıklama" sayılmasın
            GetAsyncKeyState(VK_LBUTTON.0 as i32);
            GetAsyncKeyState(VK_RBUTTON.0 as i32);
        }
        self.popup.redraw = true;
        self.settle();
    }

    fn act(&mut self, act: Act) {
        match act {
            Act::Desk(n)=>return self.desk_action(n),
            // Menü açık kalır
            Act::Volume(v) => {
                audio::set_volume(v);
                if let Some(s)=self.screens.get_mut(self.popup.screen).filter(|s|s.rail.live.visible){
                    s.rail.live.notify(format!("Ses   %{:.0}",v*100.),1300,Some(v));
                }
                self.popup.redraw = true;
                return;
            }
            Act::Settings(page) => {
                let s=self.popup.screen;
                let area=self.screens[s].m.area;
                return self.open(Kind::Settings(page),s,(area.left+area.right)/2,self.above(s));
            }
            Act::Playback(n) => {
                let _=self.player.send(match n{0=>media::Ask::Previous,1=>media::Ask::Toggle,_=>media::Ask::Next});
                return;
            }
            Act::Quick => return self.toggle(Kind::Quick,self.popup.screen,None),
            Act::Controls => return self.open(Kind::Control,self.popup.screen,self.popup.center,self.popup.bottom),
            Act::Extra(flag) => {
                extras::toggle(flag);
                if flag==extras::ECO {self.winter=Default::default();}
                if flag==extras::ALERT {self.warned=[false;2];}
                self.read_gauges();
                for s in &mut self.screens {s.panels[MUSIC].dirty=true;}
                self.arrange();
                return self.refresh_menu();
            }
            Act::Microphone => {
                self.muted=audio::microphone(true).ok();
                for s in &mut self.screens {s.panels[LEFT].dirty=true;}
                self.tell_for(match self.muted {Some(true)=>"Mikrofon kapalı",Some(false)=>"Mikrofon açık",None=>"Mikrofon değiştirilemedi"},1600);
                return self.refresh_menu();
            }
            Act::Metric(i,visibility) => {
                self.views.hardware.configure(i,visibility);
                self.read_gauges();
                return self.refresh_menu();
            }
            Act::Look => return self.open(Kind::Look, self.popup.screen, self.popup.center, self.popup.bottom),
            Act::Tune(n, part) if self.kind == Kind::Mixer => {
                self.mixer[n].set(part);
                self.popup.redraw = true;
                return;
            }
            Act::Mixer => return self.open(Kind::Mixer, self.popup.screen, self.popup.center, self.popup.bottom),
            Act::PickColor => return self.start_pick(),
            Act::Color(c) => {
                clip::copy(self.window(), &picker::hex(c));
                return self.open(Kind::Color(c), self.popup.screen, self.popup.center, self.popup.bottom);
            }
            Act::Shelf => {
                let s = self.popup.screen;
                return self.toggle(Kind::Shelf, s, None);
            }
            Act::PhoneFolder => {
                phone::choose(self.window(),PHONE_FOLDER);
                return;
            }
            Act::PhoneReset => {
                if !phone::save_folder("") {self.tell("Klasör sıfırlanamadı.");}
                return self.refresh_menu();
            }
            Act::Phone => {
                let s = self.screen_here();
                return self.toggle(Kind::Phone, s, None);
            }
            Act::PhoneSend => {
                let all = self.views.shelf.paths(self.views.shelf.chosen());
                self.to_phone = all.into_iter().filter(|p| std::path::Path::new(p).is_file()).collect();
                if self.to_phone.is_empty() {
                    return self.tell("Gönderilecek dosya yok. Klasörse önce Dönüştür'den Zip'le.");
                }
                return self.open(Kind::Phone, self.popup.screen, self.popup.center, self.popup.bottom);
            }
            Act::ConvertMenu => {
                self.convert = self.views.shelf.paths(self.views.shelf.chosen());
                if self.convert.is_empty() {
                    return self.tell("Bu dosya artık yerinde değil.");
                }
                return self.open(Kind::Convert, self.popup.screen, self.popup.center, self.popup.bottom);
            }
            Act::Convert(id) => {
                let h = self.window();
                self.views.shelf.work = convert::start(id, &self.convert, h, CONVERTED);
                if self.views.shelf.work.is_none() {
                    self.tell("Dönüştürme başlatılamadı.");
                }
                return self.open(Kind::Shelf, self.popup.screen, self.popup.center, self.popup.bottom);
            }
            Act::ConvertStop => {
                self.views.shelf.work = None;
                self.popup.redraw = true;
                return self.tell("Vazgeçildi.");
            }
            Act::ShelfPull(which) => {
                let paths = self.views.shelf.paths(which);
                self.views.shelf.let_go();
                return self.pull_out(paths, true);
            }
            Act::Files => {
                let s = self.screen_here();
                return self.toggle(Kind::Files, s, None);
            }
            Act::Places => {
                let s = self.screen_here();
                return self.toggle(Kind::Places, s, None);
            }
            Act::Pull(path) => {
                self.views.files.let_go();
                self.views.places.let_go();
                let there = std::path::Path::new(&path).exists();
                return self.pull_out(if there { vec![path] } else { vec![] }, false);
            }
            Act::Keep(path) => {
                self.views.shelf.add(vec![path]);
                self.shelf_changed();
                return self.arrange();
            }
            Act::ShelfDrop(_) | Act::ShelfClear => {
                match act {
                    Act::ShelfDrop(i) => self.views.shelf.remove(i),
                    _ => self.views.shelf.clear(),
                }
                self.screens.iter_mut().for_each(|s| s.panels[SHELF].dirty = true);
                self.popup.redraw = true;
                return self.arrange();
            }
            Act::Source(n) if media::SOURCES.lock().unwrap().get(n).is_some_and(|s| s.shown) => {
                self.close_popup();
                return self.show_player(); // zaten gösterilen: penceresine git
            }
            Act::Source(n) => {
                let _ = self.player.send(media::Ask::Pick(n));
                return;
            }
            Act::GroupMenu(i) => return self.open(Kind::Group(i), self.popup.screen, self.popup.center, self.popup.bottom),
            Act::Group(id, n) => {
                self.views.start.set_group(&id, n);
                let s = self.popup.screen;
                return self.toggle(Kind::Start, s, None);
            }
            Act::Find(text) => {
                self.find_text = text;
                let s = self.popup.screen;
                return self.toggle(Kind::Find, s, None);
            }
            Act::DockStyle(index) => {
                let (size,height,grow,opacity)=match index {
                    0=>(0.86,38.,0.32,0.92),
                    1=>(1.,46.,0.85,0.84),
                    _=>(1.12,54.,1.18,0.74),
                };
                self.look.size=size;
                self.look.height=height;
                self.look.grow=grow;
                self.look.opacity=opacity;
                self.look.save();
                self.views.list.tunes=(0..4).map(|n|Slider::new(self.look.part(n))).collect();
                return self.look_changed();
            }
            Act::Tune(n, part) => {
                self.look.set_part(n, part);
                return self.look_changed();
            }
            Act::Design(n)=>{
                let slot=if n<2{w!("DesignA")}else{w!("DesignB")};
                if n%2==0{
                    let raw=self.look.encoded();
                    shell::write_setting(shell::SETTINGS,slot,&raw);
                    return self.tell(if shell::read_setting(shell::SETTINGS,slot)==Some(raw){"Tema kaydedildi"}else{"Tema kaydedilemedi"});
                }
                let Some(raw)=shell::read_setting(shell::SETTINGS,slot) else{return self.tell("Önce bu alana bir tema kaydet")};
                self.look.apply_design(&raw);
                self.look.save();
                self.views.list.tunes=(0..4).map(|i|Slider::new(self.look.part(i))).collect();
                return self.look_changed();
            }
            Act::PetSize(n)|Act::PetSpeed(n)=>{
                if matches!(act,Act::PetSize(_)){self.look.pet_size=n}else{self.look.pet_speed=n}
                self.look.save();
                return self.refresh_menu();
            }
            Act::Pet(n) => {
                self.look.pet = n;
                self.look.save();
                return self.refresh_menu();
            }
            Act::Widget(winter::Widget::Edit) => {
                self.close_popup();
                self.close_card();
                self.widgets.edit();
                self.settle();
                self.ticks=0;
                return self.arrange();
            }
            Act::Widget(command) => {
                self.widgets.change(command);
                self.ticks=0;
                return self.refresh_menu();
            }
            Act::SnowSpeed(index) => {
                shell::write_setting(shell::SETTINGS,w!("SnowSpeed"),&index.to_string());
                self.winter.refresh_rate();
                return self.refresh_menu();
            }
            Act::Snow => {
                self.look.snow = !self.look.snow;
                self.look.save();
                return self.refresh_menu();
            }
            Act::Theme(n) => {
                theme::choose(&mut self.look, n);
                let part = self.look.part(3);
                self.views.list.tunes[3].set(part);
                return self.look_changed();
            }
            Act::Shape(n) => {
                self.look.shape = n;
                return self.look_changed();
            }
            Act::Accent(n) => {
                self.look.accent = n;
                return self.look_changed();
            }
            Act::OverlayWindows => {
                self.overlay_windows = !self.overlay_windows;
                shell::write_setting(shell::SETTINGS, w!("OverlayWindows"), if self.overlay_windows { "1" } else { "0" });
                self.ticks = 0;
                return self.refresh_menu();
            }
            Act::Sensor(i) => {
                self.sensor_pinned=true;
                self.views.hardware.change(i);
                self.read_gauges();
                return;
            }
            Act::GameMode => {
                self.game.toggle();
                self.ticks=0;
                return self.refresh_menu();
            }
            Act::GameRule(ref key) => {
                self.game.flip(key.clone());
                self.ticks=0;
                if matches!(self.kind,Kind::Settings(_)){return self.refresh_menu();}
            }
            Act::SmartHide => {
                self.look.smart = !self.look.smart;
                self.look.save();
                return self.refresh_menu();
            }
            Act::OwnToasts => {
                self.look.toasts = !self.look.toasts;
                toasts::enable(self.look.toasts);
                self.look.save();
                return self.refresh_menu();
            }
            Act::NoteDrop(id) => {
                self.next_note(Some(id));
                return if id > 0 { toasts::ask(toasts::Ask::Remove(id)) };
            }
            Act::NoteClear => return toasts::ask(toasts::Ask::Clear),
            Act::NotePress(n) => {
                unsafe {
                    let _ = AllowSetForegroundWindow(ASFW_ANY); // düğme bir pencere açacaksa öne gelsin
                }
                toasts::ask(toasts::Ask::Press(n));
                return self.next_note(None);
            }
            Act::NoteOpen(id, aumid) => {
                let live = toasts::LIVE.load(Relaxed) == id && self.note.open && self.note_view.note.id == id;
                unsafe {
                    let _ = AllowSetForegroundWindow(ASFW_ANY);
                }
                self.next_note(Some(id));
                self.close_popup();
                if live && !aumid.is_empty() {
                    toasts::ask(toasts::Ask::Open); // doğrudan ilgili sohbete, sayfaya gider
                } else if !aumid.is_empty() {
                    shell::launch(&format!("shell:AppsFolder\\{aumid}"));
                    toasts::ask(toasts::Ask::Remove(id));
                }
                return;
            }
            Act::LookReset => {
                let desktop=(self.look.pet,self.look.snow);
                self.look = Look { smart: self.look.smart, toasts: self.look.toasts, ..Look::DEFAULT };
                if matches!(self.kind,Kind::Settings(_)){(self.look.pet,self.look.snow)=desktop;}
                for (n, t) in self.views.list.tunes.iter_mut().enumerate() {
                    t.set(self.look.part(n));
                }
                return self.look_changed();
            }
            Act::Output(id) => {
                if audio::set_default(&id) {
                    if self.console.active {
                        audio::remember_console_output(&id);
                    }
                    self.views.list.slider.set(audio::volume());
                } else {
                    self.tell("Ses çıkışı değişmedi.");
                }
                self.refresh_menu();
                return;
            }
            Act::Autostart => {
                shell::set_autostart(!shell::autostart());
                self.refresh_menu();
                return;
            }
            Act::Start => {
                let p = cursor();
                let s = self.screens.iter().position(|s| inside(&s.m.area, p)).unwrap_or(0);
                self.toggle(Kind::Start, s, None);
                return;
            }
            Act::AppMenu(i) => {
                let p = cursor();
                self.open(Kind::App(i), self.popup.screen, p.x, p.y);
                return;
            }
            Act::PowerMenu => {
                let p = cursor();
                self.open(Kind::Power, self.popup.screen, p.x, self.above(self.popup.screen));
                return;
            }
            _ => {}
        }
        self.close_popup();
        let window = self.window();
        match act {
            Act::Focus(w) => shell::activate(w),
            Act::Close(all) => {
                all.into_iter().for_each(shell::close);
                self.ticks = 0;
            }
            Act::NextScreen(w) => shell::to_next_screen(w),
            Act::Capture => shell::press(&[VK_LWIN,VK_SHIFT,VK_S]),
            Act::Launch(link) => shell::launch(&link),
            Act::NewWindow(key, link) => shell::new_window(&key, &link),
            Act::Explorer(path) if path.is_empty() => shell::new_window("explorer.exe", ""),
            Act::Explorer(path) => {
                // "E:\\" tırnak içinde yanlış okunur
                shell::run(w!("open"), "explorer.exe", &if path.ends_with('\\') { path } else { format!("\"{path}\"") })
            }
            Act::Code(path) => {
                if let Some(code) = &self.views.places.code {
                    shell::run(w!("open"), code, &format!("\"{}\"", path.trim_end_matches('\\')));
                }
            }
            Act::Admin(link) => shell::run(w!("runas"), &link, ""),
            Act::OpenFile(path) if std::path::Path::new(&path).exists() => shell::launch(&path),
            Act::OpenFile(_) => self.tell("Bu dosya artık orada değil."),
            Act::Copy(text) => {
                clip::copy(window, &text);
                let start: String = text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(36).collect();
                self.tell_for(&format!("Kopyalandı: {start}"), 1500);
            }
            Act::Paste(text) => {
                clip::copy(window, &text);
                let ours = window.0 as isize;
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(120)); // odak eski pencereye dönsün
                    if unsafe { GetForegroundWindow() }.0 as isize != ours {
                        shell::press(&[VK_CONTROL, VK_V]);
                    }
                });
            }
            Act::Locate(path) => shell::run(w!("open"), "explorer.exe", &format!("/select,\"{path}\"")),
            Act::App(id) => {
                self.views.start.count_use(&id);
                shell::launch(&format!("shell:AppsFolder\\{id}"));
            }
            Act::Pin(mut p) => {
                shell::mend(&mut p);
                self.pins.push(p);
                self.pins_changed();
            }
            Act::Unpin(key) => {
                self.pins.retain(|p| p.key != key);
                self.pins_changed();
            }
            Act::Input(device, input) => {
                // Konsol modundayken o ekranı geri istemek modu kapatmak demektir.
                if self.console.owns(&device, input) {
                    self.console.disable(Some(input), false, window, SWITCHED);
                } else {
                    monitor::switch(device, input, window, SWITCHED);
                }
            }
            Act::Console if self.console.active => self.console.disable(None, false, window, SWITCHED),
            Act::Console => self.console.enable(window, CONSOLE),
            Act::Notifications => shell::press(&[VK_LWIN, VK_A]),
            Act::Lock => unsafe {
                let _ = LockWorkStation();
            },
            Act::Sleep => unsafe {
                let _ = SetSuspendState(false, false, false);
            },
            Act::Restart => shell::run(w!("open"), "shutdown.exe", "/r /t 0"),
            Act::Shutdown => shell::run(w!("open"), "shutdown.exe", "/s /hybrid /t 0"),
            Act::Quit => {
                self.console.disable(None, true, window, SWITCHED);
                unsafe { PostQuitMessage(0) };
            }
            _ => {}
        }
    }

    /// Ctrl + tekerlek.
    fn resize(&mut self, s: usize, notches: f32) {
        let part = self.look.part(0) + notches * 0.05;
        self.look.set_part(0, part);
        self.look.save();
        self.look_changed();
        self.card.close(); // hangi simgede olduğumuz unutulmaz; yoksa fare kıpırdayınca kart yine açılır
        self.card_wait = true;
        self.bubble_view.text = Some(format!("Boyut %{:.0}", self.look.size * 100.0));
        let m = &self.screens[s].m;
        self.show_bubble(s, (m.area.left + m.area.right) / 2, 1100);
    }

    fn look_changed(&mut self) {
        theme::apply(&self.look);
        self.g.glass.configure(self.look.theme);
        for s in &mut self.screens {
            s.dock.set_look(&self.look);
            s.panels.iter_mut().for_each(|p| p.dirty = true);
        }
        self.popup.bottom = self.above(self.popup.screen);
        self.refresh_menu();
    }

    /// Simge sürüklendi: sıra kalıcı olsun, diğer ekranda da aynısı görünsün.
    fn order_changed(&mut self, from: usize) {
        let keys = self.screens[from].dock.keys();
        self.pins.sort_by_key(|p| keys.iter().position(|k| *k == p.key).unwrap_or(usize::MAX));
        shell::save_pins(&self.pins);
        for (i, s) in self.screens.iter_mut().enumerate() {
            if i != from {
                s.dock.reorder(&keys);
            }
            s.panels[DOCK].dirty = true;
        }
    }

    fn pins_changed(&mut self) {
        shell::save_pins(&self.pins);
        for s in &mut self.screens {
            self.g.scale = s.m.scale;
            s.dock.set_pins(&self.g, &self.pins);
            s.panels[DOCK].dirty = true;
        }
        self.ticks = 0;
    }

    // ---- Kısa bilgi ----

    /// Simgenin üstünde: tekerlek o uygulamanın sesini değiştirir, orta tık (`None`) susturur ya da açar.
    /// O uygulama ses açmamışsa false.
    fn turn_app(&mut self, h: HWND, x: i32, notches: Option<f32>) -> bool {
        let From::Island(s, DOCK) = self.from(h) else { return false };
        let x = self.dock_x(s, x);
        let Some((key, name)) = self.screens[s].dock.item(x).filter(|i| !i.key.is_empty()).map(|i| (i.key.clone(), i.name.clone())) else { return false };
        if !self.own_sound.as_ref().is_some_and(|o| o.0 == key && o.1.elapsed().as_secs() < 3) {
            let low = key.to_lowercase();
            let file = low.rsplit('\\').next().unwrap_or("").to_string();
            let family = low.split_once('_').filter(|_| low.contains('!')).map(|f| format!("\\{}_", f.0)); // mağaza uygulaması
            let mine = |a: &audio::AppSound| {
                let a = a.key.to_lowercase();
                !a.is_empty() && (a == low || a.rsplit('\\').next() == Some(&file) || family.as_ref().is_some_and(|f| a.contains(f)))
            };
            self.own_sound = Some((key.clone(), Instant::now(), audio::apps().into_iter().filter(mine).collect()));
        }
        let name = name.rsplit('\\').next().unwrap_or(&name).to_string();
        let Some((_, at, sounds)) = &mut self.own_sound else { return false };
        *at = Instant::now();
        let Some(level) = sounds.first().map(|a| a.level) else {
            if notches.is_none() {
                self.tell_for(&format!("{name} şu an ses çıkarmıyor."), 1500);
            }
            return false;
        };
        match notches {
            Some(n) => sounds.iter_mut().for_each(|a| a.set((level + n * 0.04).clamp(0.0, 1.0))),
            None => sounds.iter_mut().filter(|a| (a.level > 0.005) == (level > 0.005)).for_each(|a| a.mute()),
        }
        let level = sounds[0].level;
        self.show_level(s, level, Some(name));
        true
    }

    fn turn_volume(&mut self, notches: f32, h: HWND) {
        let level = (audio::volume() + notches * 0.02).clamp(0.0, 1.0);
        audio::set_volume(level);
        if self.popup.open {
            match self.kind {
                Kind::Tray => return self.views.tray.slider.set(level),
                Kind::Control | Kind::Quick | Kind::Settings(_) => return self.views.list.slider.set(level),
                _ => {}
            }
        }
        let From::Island(s, _) = self.from(h) else { return };
        self.show_level(s, level, None);
    }

    fn show_level(&mut self, s: usize, level: f32, name: Option<String>) {
        self.card.close(); // hangi simgede olduğumuz unutulmaz; yoksa fare kıpırdayınca kart yine açılır
        self.card_wait = true;
        if self.screens[s].rail.live.visible {
            return self.screens[s].rail.live.notify(format!("{}   %{:.0}",name.as_deref().unwrap_or("Ses"),level*100.),1300,Some(level));
        }
        self.bubble_view.text = None;
        if !self.bubble.open || self.bubble_view.name != name {
            self.bubble_view.slider = Slider::new(level);
        }
        self.bubble_view.name = name;
        self.bubble.redraw = true;
        self.bubble_view.slider.set(level);
        let center = if self.bubble.open { self.bubble.center } else { cursor().x };
        self.show_bubble(s, center, 1100);
    }

    fn tell(&mut self, text: &str) {
        self.tell_for(text, 4500);
    }

    fn tell_for(&mut self, text: &str, ms: u64) {
        let s = self.popup.screen;
        if self.screens[s].rail.live.visible && text.chars().count()<42 {return self.screens[s].rail.live.notify(text.into(),ms,None);}
        self.bubble_view.text = Some(text.into());
        let m = &self.screens[s].m;
        self.show_bubble(s, (m.area.left + m.area.right) / 2, ms);
    }

    fn show_bubble(&mut self, s: usize, center: i32, ms: u64) {
        if self.screens[s].full { return; }
        let lift = if self.popup.open { 0 } else { (dock::LABEL_ROOM * self.screens[s].m.scale) as i32 };
        let bottom = self.above(s) - lift;
        self.bubble.show(s, center, bottom);
        self.bubble_until = Instant::now() + Duration::from_millis(ms);
        self.start_poll();
    }

    // ---- Bildirimler ----

    fn notify(&mut self, n: Note) {
        self.unread = true;
        self.screens.iter_mut().for_each(|s| s.panels[CLOCK].dirty = true);
        if self.popup.open && self.kind == Kind::Calendar {
            return toasts::ask(toasts::Ask::List); // zaten listeye bakıyor
        }
        if hardware::PLAYING.load(Relaxed) { return; }
        if let Some(s)=self.screens.iter_mut().find(|s| s.rail.live.visible && inside(&s.m.area,cursor())) {
            s.rail.live.notification(&n.app,&n.title,&n.body);
        }
        self.notes.push(n);
        if !self.note.open {
            self.next_note(None);
        }
    }

    /// Sıradaki bildirimi gösterir, yoksa kartı kapatır. `only`: ancak bu gösteriliyorsa.
    fn next_note(&mut self, only: Option<u32>) {
        if only.is_some_and(|id| !self.note.open || self.note_view.note.id != id) {
            return;
        }
        if self.notes.is_empty() {
            return self.note.close();
        }
        self.note_view.set(&self.g, self.notes.remove(0));
        let p = cursor();
        let s = self.screens.iter().position(|s| inside(&s.m.area, p)).unwrap_or(0);
        self.note.show(s, self.screens[s].m.area.right, self.above(s));
        self.note_until = Instant::now() + Duration::from_millis(6500);
        self.start_poll();
    }

    /// Pil azaldıysa bir kez haber verir; şarj olunca yeniden kurulur.
    fn check_batteries(&mut self, levels: [i32; 2]) {
        for (i, v) in levels.into_iter().enumerate().filter(|(_, v)| *v >= 0) {
            let (level, charging) = (v & 0xFF, v & CHARGING != 0);
            if charging || level > LOW + 5 {
                self.warned[i] = false;
            } else if level <= LOW && !std::mem::replace(&mut self.warned[i], true) {
                let name = if i == 1 { "Klavyenin" } else if sensors::HUB.load(Relaxed) { "Farenin" } else { "Kulaklığın" };
                self.notify(Note {
                    app: "Adalar".into(),
                    title: format!("{name} pili azaldı: %{level}"),
                    body: "Şarja takmayı unutma.".into(),
                    ..Default::default()
                });
            }
        }
    }

    // ---- Müzik ----

    fn pulse(&mut self,text:String){
        if self.popup.open || self.bubble.open || self.note.open || hardware::PLAYING.load(Relaxed){return}
        let p=cursor();
        let Some(s)=self.screens.iter().position(|s|inside(&s.m.area,p)&&!s.full) else{return};
        if self.screens[s].rail.live.visible {return self.screens[s].rail.live.notify(text,2600,None);}
        let a=self.screens[s].m.area;
        self.bubble_view.text=Some(text);
        self.show_bubble(s,(a.left+a.right)/2,2400);
    }

    fn read_music(&mut self) {
        let mut now = media::NOW.lock().unwrap();
        let old = self.music.take();
        let changed=(self.widgets.rail==3 || extras::enabled(extras::DYNAMIC)) && now.as_ref().is_some_and(|t|t.playing && !t.title.is_empty() && old.as_ref().is_none_or(|o|o.title!=t.title || o.artist!=t.artist));
        self.music = now.as_mut().filter(|t| !t.title.is_empty()).map(|t| {
            let same = old.as_ref().is_some_and(|o| o.playing == t.playing && o.title == t.title);
            Music {
                art: t.art.as_ref().and_then(|p| self.g.bitmap(&p.0, p.1, p.2)),
                title: t.title.clone(),
                artist: t.artist.clone(),
                app: t.app.clone(),
                playing: t.playing,
                since: old.filter(|_| same).map_or_else(Instant::now, |o| o.since),
            }
        });
        drop(now);
        if changed {
            if let Some(m)=&self.music {self.pulse(format!("♫  {}  {}",m.title,m.artist));}
        }
        if self.kind == Kind::Mixer {
            self.refresh_menu();
        }
        self.screens.iter_mut().for_each(|s| s.panels[MUSIC].dirty = true);
        self.arrange();
    }

    /// Çalan uygulamanın penceresini öne getirir.
    fn show_player(&mut self) {
        let Some(app) = self.music.as_ref().map(|m| m.app.to_lowercase()) else { return };
        let stem = app.trim_end_matches(".exe").to_string();
        let found = shell::app_windows().into_iter().find(|w| {
            let key = w.key.to_lowercase();
            key == app || key.rsplit('\\').next().unwrap_or("").trim_end_matches(".exe") == stem
        });
        if let Some(w) = found {
            shell::activate(w.hwnd);
        }
    }

    // ---- Pencere kartları ----

    fn want_card(&mut self, want: Option<(usize, String)>) {
        if want == self.card_want {
            return;
        }
        if want.is_some() {
            self.card_wait = false;
        }
        self.card_want = want;
        self.card_since = Instant::now();
        self.start_poll();
    }

    fn close_card(&mut self) {
        self.card.close();
        self.card_want = None;
    }

    fn show_card(&mut self, s: usize, key: &str) {
        let screen = &self.screens[s];
        let Some(i) = screen.dock.by_key(key).filter(|i| !i.windows.is_empty()) else { return self.close_card() };
        let m = &screen.m;
        let room = (m.area.right - m.area.left) as f32 / m.scale;
        let same = self.card.open && self.card_shown == key && self.card.screen == s;
        if same && self.cards.windows().iter().all(|w| i.windows.contains(w)) && self.cards.windows().len() == i.windows.len() {
            return;
        }
        self.cards.show(self.card.panel.hwnd, &i.windows, i.icon.clone(), room, self.screens.len() > 1);
        self.card_shown = key.to_string();
        let x = screen.dock.preview_center(key);
        let scale = m.scale * self.look.size;
        let center = (m.area.left + m.area.right) / 2 + (x * scale).round() as i32;
        let bottom = self.above(s) - (4.0 * m.scale + screen.dock.expansion() * scale).ceil() as i32;
        self.card.show(s, center, bottom);
    }

    /// Panel ya da kart açıkken sık bakılanlar: dışarı tıklama, farenin karttan ayrılması.
    fn poll(&mut self) {
        let p = cursor();
        if self.pick_at.take_if(|t| *t <= Instant::now()).is_some() {
            self.bubble.close();
            self.picker = Picker::new(&self.g);
            keys::PANEL_OPEN.store(self.picker.is_some(), Relaxed); // Esc vazgeçirsin
        }
        if self.popup.open {
            let pressed = unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) | GetAsyncKeyState(VK_RBUTTON.0 as i32) } != 0;
            let over_island = self.screens.iter().any(|s| s.panels.iter().any(|w| inside(&shell::window_rect(w.hwnd), p)));
            if pressed && !self.popup.contains(p) && !over_island {
                self.popup.close();
                self.settle();
            }
        }
        let waited = self.card_since.elapsed().as_millis();
        match self.card_want.clone() {
            Some((s, key)) if !self.card_wait && !self.popup.open && (self.card.open || waited > 260) => {
                self.show_card(s, &key)
            }
            None if self.card.open && waited > 220 && !self.card.contains(p) => self.card.close(),
            _ => {}
        }
        if self.card.contains(p) && self.card_want.is_none() {
            self.card_since = Instant::now(); // karttan çıkınca süre baştan başlasın
        }
        if self.bubble.open && Instant::now() > self.bubble_until {
            self.bubble.close();
        }
        if self.note.open {
            if self.note_view.hovered() {
                self.note_until = self.note_until.max(Instant::now() + Duration::from_millis(2500)); // okurken kaçmasın
            } else if Instant::now() > self.note_until {
                self.next_note(None);
            }
        }
        if !self.popup.open && !self.card.open && !self.bubble.open && !self.note.open && self.card_want.is_none() && self.pick_at.is_none() {
            unsafe {
                let _ = KillTimer(Some(self.window()), 2);
            }
        }
    }

    // ---- Düzenli işler ----

    /// Saniyede birkaç kez: saat, açık pencereler ve gizlenme kararı.
    fn tick(&mut self) {
        if desk::RESTART.swap(false,Relaxed){return self.act(Act::Quit)}
        if let Some((s,since))=self.sensor_hover {
            if since.elapsed().as_millis()>=320 {
                self.sensor_hover=None;
                if !self.popup.open && self.screens.get(s).is_some_and(|m|m.visible && m.panels[LEFT].hover.to>0.) {
                    self.toggle(Kind::Hardware,s,None);
                    self.sensor_pinned=false;
                }
            }
        }
        if self.popup.open && self.kind==Kind::Hardware && !self.sensor_pinned {
            let point=cursor();
            if self.popup.contains(point) || self.screens.get(self.popup.screen).is_some_and(|s|inside(&shell::window_rect(s.panels[LEFT].hwnd),point)) {
                self.sensor_leave=None;
            }else if self.sensor_leave.get_or_insert_with(Instant::now).elapsed().as_millis()>240{
                self.close_popup();
            }
        }
        let front = unsafe { GetForegroundWindow() };
        if self.popup.open && self.kind == Kind::Calendar {
            self.popup.redraw |= self.views.center.calendar.tick();
        }
        if self.popup.open && self.kind == Kind::Places {
            self.views.places.renew();
        }
        if !(self.popup.open && self.kind == Kind::Files) {
            self.views.files.rest();
        } else if self.ticks % 10 == 0 {
            self.views.files.refresh(); // açıkken inen dosya da görünsün
        }
        self.views.phone.rest(self.popup.open && self.kind == Kind::Phone);
        if !(self.popup.open && self.kind == Kind::Model) {
            self.views.model.close();
        }
        if self.strip.refresh(&self.g) {
            for s in &mut self.screens {
                s.panels[ARROW].dirty = true;
                s.panels[SHELF].dirty = true;
            }
        }
        self.ticks = self.ticks.wrapping_add(1);
        if self.ticks%10==0 {
            desk::weather_tick();
            if self.ticks==10 || self.ticks%3000==0{desk::auto_check();}
            if self.popup.open && self.kind==Kind::Settings(8){self.refresh_menu();}
        }
        if self.popup.open && self.kind==Kind::Settings(6) {
            if hardware::sample_usage(){self.refresh_menu();}
        }else{hardware::reset_usage();}
        if self.ticks % 5 != 1 {
            return self.arrange();
        }
        if self.widgets.rail==3 && self.screens.iter().any(|s|s.rail.live.visible) && !hardware::PLAYING.load(Relaxed){
            let id=audio::default_id();
            let v=(audio::volume()*100.).round() as u8;
            if let Some((old,level))=&self.live_audio{
                if let Some(s)=self.screens.iter_mut().find(|s|s.rail.live.visible && inside(&s.m.area,cursor())){
                    if old!=&id {
                        let name=audio::outputs().into_iter().find(|o|o.current).map(|o|o.name).unwrap_or_else(||"Ses çıkışı yok".into());
                        s.rail.live.notify(name,2200,None);
                    }else if *level!=v{
                        s.rail.live.notify(format!("Ses   %{v}"),1300,Some(v as f32/100.));
                    }
                }
            }
            self.live_audio=Some((id,v));
        }else{self.live_audio=None;}
        let now = shell::monitors();
        if Instant::now() >= self.ear_until {
            bar::keep_hidden(&now, if self.look.smart || self.overlay_windows { 0.0 } else { self.reach() });
        }
        bar::lift_flyout(front, &now, self.reach());

        self.console.move_away();
        if self.popup.open && self.kind == Kind::Tray {
            self.g.scale = self.screens[self.popup.screen].m.scale;
            self.popup.redraw |= self.views.tray.refresh(&self.g);
        }
        let open = shell::app_windows();
        let gaming = self.game.active(front,&open);
        let mut pause=gaming;
        for s in &mut self.screens {
            self.g.scale = s.m.scale;
            if s.dock.sync(&self.g, &open) {
                s.panels[DOCK].dirty = true;
            }
            // Tam ekran oyun ya da video varsa o ekranda çekil.
            let here = |h: HWND| shell::monitor_of(h) == s.m.handle;
            let first = open.iter().map(|w| w.hwnd).find(|h| !unsafe { IsIconic(*h).as_bool() } && here(*h));
            let fullscreen = [Some(front).filter(|h| here(*h)), first].into_iter().flatten().any(|h| shell::covers(h, &s.m.area));
            s.full = fullscreen || (gaming && here(front));
            pause |= fullscreen && here(front);
            if s.full && (s.visible || s.panels.iter().any(|p| p.show.x>0.)) {
                for p in &mut s.panels {p.show.jump(0.);p.wait=0.;p.hover.jump(0.);p.hide();}
            }
        }
        if pause && self.widgets.editing(){self.widgets.cancel_edit();self.settle();}
        if hardware::PLAYING.swap(pause,Relaxed)!=pause && pause {
            self.sensor_hover=None;
            self.popup.close(); self.settle(); self.close_card(); self.bubble.close(); self.note.close();
            self.notes.clear();
            self.winter=Default::default();
        }
        if !pause { self.winter.update(&open, &self.look); }
        if self.widgets.tick(&mut self.g, &open, &self.look, pause, self.music.as_ref()) && !pause {
            self.pulse(self.widgets.phase_message().into());
        }
        self.windows = open.iter().map(|w| w.hwnd).collect();
        let asking = self.screens.iter().any(|s| s.dock.asking());
        if asking && !self.asked {
            // Fare neredeyse (kaldırmaya basılan yer) orada söyle
            let s = self.screen_here();
            let m = &self.screens[s].m;
            let middle = (m.area.left + m.area.right) / 2;
            self.bubble_view.name = None;
            self.bubble_view.text = Some("Bir uygulama izin istiyor. Dock'taki kalkana tıkla.".into());
            self.bubble.redraw = true;
            self.show_bubble(s, middle, 8000);
        }
        self.asked = asking;
        self.arrange();
        if self.card.open {
            let (s, key) = (self.card.screen, self.card_shown.clone());
            self.show_card(s, &key); // kapanan pencerenin kartı gitsin
            self.card.redraw |= self.cards.retitle();
        }
        self.read_clock();
    }

    /// Hangi ekranda adalar görünsün? Pencere değiyorsa çekilir, fare dibe inince gelir.
    fn arrange(&mut self) {
        if self.picker.is_some() {
            return; // donmuş ekranın üstüne çıkmasınlar
        }
        let p = cursor();
        let now = Instant::now();
        let pressed = unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) } < 0;
        let playing = self.music.as_ref().is_some_and(|m| m.playing || m.since.elapsed().as_secs() < 300);
        let filled = self.carrying || self.views.shelf.count() > 0 || Instant::now() < self.carried;
        let mut shown = false;
        for (i, s) in self.screens.iter_mut().enumerate() {
            let (a, scale) = (s.m.area, s.m.scale * self.look.size);
            let px = |v: f32| (v * scale) as i32;
            let top = a.bottom - px(self.look.height + MARGIN);
            let middle = (a.left + a.right) / 2;
            let dock = px(s.dock.half());
            let left_width=s.left_width(&self.look);
            let music_end = a.left + px(MARGIN + left_width + GAP + MUSIC_WIDTH);
            let music = extras::enabled(extras::MUSIC_BAR) && playing && music_end + px(GAP) < middle - dock;

            let here = inside(&a, p);
            s.edge = if here && p.y >= a.bottom - 2 { s.edge + 1 } else { 0 };
            // Tuş basılıyken (dosya taşıyor olabilir) biraz bekletince gelir
            let enough = if pressed && !s.visible { 6 } else { 2 };
            let using = [&self.popup, &self.card, &self.bubble].iter().any(|o| o.open && o.screen == i);
            if s.edge >= enough || using || s.dock.asking() || (s.visible && here && p.y >= top - px(14.0)) {
                s.keep = now + Duration::from_millis(450);
            }
            let left = a.left + px(MARGIN + left_width);
            let mut right = a.right - px(MARGIN + clock_width(&self.look) + GAP + self.strip.width() + SOUND_WIDTH);
            let shelf = filled && right - px(GAP * 2.0 + SHELF_WIDTH) > middle + dock;
            if shelf {
                right -= px(GAP + SHELF_WIDTH);
            }
            let spots = [(a.left, if music { music_end } else { left }), (middle - dock, middle + dock), (right, a.right)];
            let touched = || {
                self.windows.iter().any(|w| {
                    let r = shell::frame(*w);
                    let over = r.bottom > top && r.top < a.bottom && spots.iter().any(|(x0, x1)| r.left < *x1 && r.right > *x0);
                    over && unsafe { IsWindowVisible(*w).as_bool() && !IsIconic(*w).as_bool() }
                })
            };
            s.visible = !s.full && (now < s.keep || !self.look.smart || !touched());
            for (n, panel) in s.panels.iter_mut().enumerate() {
                let to = (s.visible && (n != MUSIC || music) && (n != SHELF || shelf)) as i32 as f32;
                if panel.show.to != to {
                    panel.wait = if to == 0.0 { 0.0 } else { panel.delay };
                    panel.show.to = to;
                }
            }
            let mode=self.widgets.rail;
            if self.widgets.editing() || mode==0 || s.full || (mode!=3 && (!s.visible || using)) || hardware::PLAYING.load(Relaxed) || (mode==1 && s.panels[DOCK].hover.to>0.) {
                s.rail.hide();
            }else{
                s.rail.show(&mut self.g,&s.m,&self.look,mode,&self.time.0,s.dock.active_name(),self.music.as_ref());
            }
            shown |= s.visible;
        }
        shown &= !hardware::PLAYING.load(Relaxed);
        if shown && !sensors::VISIBLE.swap(true, Relaxed) {
            self.read_gauges();
        }
        sensors::VISIBLE.store(shown, Relaxed);
    }

    fn read_gauges(&mut self) {
        if sensors::HUB.load(Relaxed) { self.gauges[0].glyph = "\u{E962}"; }
        if self.popup.open && self.kind==Kind::Hardware {self.popup.redraw=true;}
        let selected=self.views.hardware.selected;
        let raw = [sensors::HEADSET.load(Relaxed), sensors::KEYBOARD.load(Relaxed), hardware::latest(selected)];
        if extras::enabled(extras::MIC) || matches!(self.kind,Kind::Settings(6)) {
            let mute=audio::microphone(false).ok();
            if self.muted!=mute {
                self.muted=mute;
                if self.popup.open && self.kind==Kind::Settings(6){self.refresh_menu();}
            }
        }
        if !hardware::PLAYING.load(Relaxed){
            if extras::enabled(extras::ALERT){ self.check_batteries([raw[0], raw[1]]); }
            if extras::enabled(extras::DYNAMIC) && sensors::HUB.load(Relaxed) {
                for (i,level) in raw[..2].iter().enumerate(){
                    if self.gauges[i].status==sensors::OFFLINE && *level>=0 {
                        self.pulse(if i==0{"Fare bağlandı".into()}else{"Klavye bağlandı".into()});
                    }
                }
            }
        }
        for (g, v) in self.gauges.iter_mut().zip(raw) {
            g.status = v;
            g.known = v >= 0;
            g.charging = v >= 0 && !g.heat && v & CHARGING != 0;
            let now = if v < 0 { 0.0 } else if g.heat {v as f32} else { (v & 0xFF) as f32 };
            if g.heat || (now - g.value.x).abs() < 5.0 {
                g.value.jump(now); // bir iki derece için saniyelerce çizim yapmaya değmez
            } else {
                g.value.to = now;
            }
        }
        self.screens.iter_mut().for_each(|s| s.panels[LEFT].dirty = true);
    }

    fn read_clock(&mut self) {
        const MONTHS: [&str; 12] =
            ["Oca", "Şub", "Mar", "Nis", "May", "Haz", "Tem", "Ağu", "Eyl", "Eki", "Kas", "Ara"];
        const DAYS: [&str; 7] = ["Paz", "Pzt", "Sal", "Çar", "Per", "Cum", "Cmt"];
        let t = unsafe { GetLocalTime() };
        let now = (
            format!("{:02}:{:02}", t.wHour, t.wMinute),
            format!("{} {} {}", t.wDay, MONTHS[t.wMonth as usize - 1], DAYS[t.wDayOfWeek as usize]),
        );
        if now != self.time {
            self.time = now;
            self.screens.iter_mut().for_each(|s| s.panels[CLOCK].dirty = true);
        }
    }

    // ---- Çizim ----

    fn step(&mut self, dt: f32) -> bool {
        let mut any = false;
        for s in &mut self.screens {
            any |= s.rail.live.frame(&mut s.rail.panel,&mut self.g,&s.m,&self.look,&self.time.0,self.music.as_ref(),dt);
        }
        let gauges = self.gauges.iter_mut().fold(false, |moved, g| {
            let moving = g.value.moving();
            g.value.step(dt);
            moved | moving
        });
        for s in &mut self.screens {
            for p in &mut s.panels {
                if p.wait > 0.0 {
                    p.wait -= dt;
                    any = true;
                    continue;
                }
                let moving = p.show.moving() || p.hover.moving();
                p.show.step(dt);
                p.hover.step(dt);
                p.dirty |= moving;
                any |= moving;
            }
            // Gizliyken içerik animasyonu beklesin; görününce kaldığı yerden oynar.
            if s.panels[DOCK].show.x > 0.0 && s.dock.step(dt) {
                s.panels[DOCK].dirty = true;
                any = true;
            }
            if s.arrow.moving() {
                s.arrow.step(dt);
                s.panels[ARROW].dirty = true;
                any = true;
            }
            s.panels[LEFT].dirty |= gauges;
        }
        any |= self.popup.step(dt, self.views.get(&self.kind));
        any |= self.card.step(dt, &mut self.cards);
        any |= self.bubble.step(dt, &mut self.bubble_view);
        any |= self.note.step(dt, &mut self.note_view);
        any || gauges
    }

    fn paint(&mut self) {
        for s in &mut self.screens {
            for i in 0..6 {
                let face = Face {
                    look: &self.look,
                    pins: &self.strip,
                    muted:self.muted,
                    metric:self.views.hardware.selected,
                    gauges: &self.gauges,
                    time: &self.time,
                    music: self.music.as_ref(),
                    hot: self.music_hot,
                    unread: self.unread,
                    sources: media::SOURCES.lock().unwrap().len(),
                    shelf: self.views.shelf.count(),
                    carrying: self.carrying || self.views.shelf.count() == 0,
                };
                paint_island(&mut self.g, s, i, face);
            }
        }
        if self.screens.is_empty() {
            return;
        }
        if let Some(p) = &mut self.picker {
            let screens: Vec<_> = self.screens.iter().map(|s| (s.m.area, s.m.scale)).collect();
            p.paint(&mut self.g, &screens);
        }
        let (popup, card, bubble) = (self.popup.screen, self.card.screen, self.bubble.screen);
        self.popup.paint(&mut self.g, &self.screens[popup].m, self.views.get(&self.kind), |_| {});
        self.stage();
        let m = &self.screens[card].m;
        if self.card.redraw || self.card.panel.dirty {
            self.card.paint(&mut self.g, m, &mut self.cards, |_| {});
            if self.card.panel.surface.is_some() {
                self.cards.place(m.scale, EDGE, self.card.panel.show.x * 1.4);
            } else {
                self.cards.clear();
            }
        }
        let note = self.note.screen;
        self.note.paint(&mut self.g, &self.screens[note].m, &mut self.note_view, |_| {});
        self.bubble.paint(&mut self.g, &self.screens[bubble].m, &mut self.bubble_view, |_| {});
    }
}

/// Dock'takiler; ilk seferde İndirilenler de Dosya Gezgini'nin yanına konur. Kaldırılırsa geri gelmez.
fn first_pins() -> Vec<shell::Pin> {
    let mut pins = shell::pins();
    if pins.iter_mut().fold(false, |any, p| shell::mend(p) | any) {
        shell::save_pins(&pins);
    }
    if shell::read_setting(shell::SETTINGS, w!("Indirilenler")).is_none() {
        shell::write_setting(shell::SETTINGS, w!("Indirilenler"), "1");
        if !pins.iter().any(|p| p.key == files::LINK) {
            let at = pins.iter().position(|p| p.key.ends_with("\\explorer.exe")).map_or(0, |n| n + 1);
            pins.insert(at, shell::Pin { name: "İndirilenler".into(), link: files::LINK.into(), key: files::LINK.into() });
            shell::save_pins(&pins);
        }
    }
    pins
}

/// Seçenekleri yan yana düğme yapar.
fn pick(names: &[&str], now: u8, act: impl Fn(u8) -> Act) -> Vec<(String, bool, Act)> {
    names.iter().enumerate().map(|(i, n)| (n.to_string(), i as u8 == now, act(i as u8))).collect()
}

fn toggle(glyph: &'static str, text: &str, on: bool, act: Act) -> Row {
    Row::Item { glyph, text: text.into(), note: String::new(), on, act }
}

/// Müzik adasında `x` hangi düğmeye denk geliyor? (0: önceki, 1: duraklat, 2: sonraki)
fn music_button(x: f32) -> Option<usize> {
    let from = MUSIC_WIDTH - 8.0 - BUTTON * 3.0;
    (x >= from && x < MUSIC_WIDTH).then(|| (((x - from) / BUTTON) as usize).min(2))
}

/// Adaların çiziminde gerekenler.
struct Face<'a> {
    pins: &'a pinned::Strip,
    look: &'a Look,
    gauges: &'a [Gauge; 3],
    time: &'a (String, String),
    music: Option<&'a Music>,
    hot: Option<usize>,
    unread: bool,
    sources: usize,
    shelf: usize,
    muted:Option<bool>,
    metric:usize,
    carrying: bool,
}

fn take_focus(h: HWND) {
    unsafe {
        keys::nudge();
        let _ = SetForegroundWindow(h);
        let front = GetForegroundWindow();
        if front != h {
            let (other, me) = (GetWindowThreadProcessId(front, None), GetCurrentThreadId());
            let _ = AttachThreadInput(other, me, true);
            let _ = SetForegroundWindow(h);
            let _ = AttachThreadInput(other, me, false);
        }
        let _ = SetFocus(Some(h));
    }
}

/// İnce adada saat ile tarih yan yana durur.
fn clock_width(look: &Look) -> f32 {
    if look.height < 44.0 { 134.0 } else { CLOCK_WIDTH }
}

fn paint_island(g: &mut Gfx, s: &mut Screen, i: usize, face: Face) {
    let Face { look, gauges, time, .. } = face;
    let left_width=s.left_width(look);
    let p = &mut s.panels[i];
    if !std::mem::take(&mut p.dirty) {
        return;
    }
    let show = p.show.x;
    if show <= 0.0 {
        p.hide();
        return;
    }
    g.scale = s.m.scale * look.size;
    let height = look.height;
    let clock = clock_width(look);
    let px = |v: f32| (v * g.scale).ceil() as i32;
    let room = 16.0; // yay hedefi aşınca ve gölge için
    let arrow_width = face.pins.width() + SOUND_WIDTH;
    let body = [left_width, 0.0, arrow_width, clock, MUSIC_WIDTH, SHELF_WIDTH][i];
    let (w, h) = if i == DOCK {
        // 64'ün katı: tek simge eklenince hemen yeniden ayırmasın
        ((px(s.dock.room()) + 63) / 64 * 64, px(height + MARGIN + dock::HEADROOM))
    } else {
        (px(body + MARGIN * 2.0), px(height + MARGIN + room))
    };
    p.fit(w, h);
    let Some(surface) = &p.surface else { return };
    let a = &s.m.area;
    let x = match i {
        LEFT => a.left,
        DOCK => (a.left + a.right - w) / 2,
        ARROW => a.right - w - px(clock + GAP),
        MUSIC => a.left + px(left_width + GAP),
        SHELF => a.right - w - px(clock + arrow_width + GAP * 2.0),
        _ => a.right - w,
    };
    let at = desk::position(i,x,a,w,h);
    g.glass.locate(at.x, at.y, a);
    let drop = (1.0 - show) * (height + MARGIN + 6.0);
    let base = h as f32 / g.scale - MARGIN + drop;
    let glow = p.hover.x.clamp(0.0, 1.0);
    let (dock, flip) = (&mut s.dock, s.arrow.x);
    let whole = rect(0.0, 0.0, body, height);
    g.draw(surface, |g| {
        if i == DOCK {
            g.shift(w as f32 / g.scale / 2.0, base);
            return dock.paint(g, height);
        }
        g.shift(MARGIN, base - height);
        g.island(whole, glow);
        // Gözle görülmez ama tıklanır: fare ekranın en altındayken de çalışsın.
        g.fill(rect(0.0, height, body, MARGIN), 0.0, pal().text.alpha(0.012));
        if i == CLOCK && face.unread {
            g.fill(rect(body - 14.0, 8.0, 6.0, 6.0), 3.0, pal().accent);
        }
        match i {
            LEFT => {
                paint_gauges(g,gauges,height,face.metric);
                extras::paint(g,height,left_width,face.muted);
            }
            MUSIC => paint_music(g, face.music, face.hot, height, face.sources),
            SHELF => {
                let p = pal();
                if face.carrying {
                    g.fill(whole, theme::island_radius(height), p.accent.alpha(0.22));
                    return g.text("\u{E896}", &g.icons, whole, p.text);
                }
                g.text("\u{E7B8}", &g.icons, rect(9.0, 0.0, 24.0, height), p.faint.mix(p.text, glow));
                g.text(&face.shelf.to_string(), &g.value, rect(37.0, 0.0, 22.0, height - 1.0), p.text);
            }
            ARROW => {
                g.fill(rect(face.pins.width(), 10.0, 1.0, height - 20.0), 0.5, pal().faint.alpha(0.4));
                for (n, (label, icon)) in face.pins.items.iter().enumerate() {
                    let x = 8.0 + (n as f32 + 0.5) * pinned::CELL;
                    if let Some(b) = icon {
                        g.image(b, rect(x - 9.0, height / 2.0 - 9.0, 18.0, 18.0), 1.0);
                    } else {
                        g.text(&label.chars().take(1).collect::<String>(), &g.value, rect(x-10.0,0.0,20.0,height),pal().text);
                    }
                }
                g.text("\u{E767}", &g.icons, rect(face.pins.width() + 6.0, 0.0, 24.0, height), pal().text);
                // Uçları aşağı-yukarı kayınca ok yumuşakça ters döner
                let (cx, cy, d) = (body - 17.0, height / 2.0, 3.0 * (1.0 - 2.0 * flip));
                let color = pal().faint.mix(pal().text, glow);
                g.line((cx - 6.0, cy + d), (cx, cy - d), 1.8, color);
                g.line((cx, cy - d), (cx + 6.0, cy + d), 1.8, color);
            }
            _ if pal().style == ARCADE => {
                if height < 44. {
                    pixel_time(g,&time.0,34.,height/2.);
                    g.text(&time.1,&g.small,rect(60.,0.,body-66.,height),pal().faint);
                } else {
                    pixel_time(g,&time.0,body/2.,height/2.-7.);
                    g.text(&time.1,&g.small,rect(0.,height/2.+1.,body,16.),pal().faint);
                }
            }
            _ if height < 44.0 => {
                g.text(&time.0, &g.clock, rect(8.0, 0.0, 52.0, height - 1.0), pal().text);
                g.text(&time.1, &g.small, rect(60.0, 1.0, body - 68.0, height - 1.0), pal().faint);
            }
            _ => {
                let top = height / 2.0 - 19.0;
                g.text(&time.0, &g.clock, rect(0.0, top, body, 22.0), pal().text);
                g.text(&time.1, &g.small, rect(0.0, top + 21.0, body, 16.0), pal().faint);
            }
        }
    });
    g.push(p.hwnd, surface, at, show * 1.6);
    unsafe {
        if !IsWindowVisible(p.hwnd).as_bool() {
            p.put_on_top();
        }
    }
}

fn paint_gauges(g: &Gfx, gauges: &[Gauge; 3], height: f32, metric:usize) {
    let radius = 15f32.min((height - 9.0) / 2.0);
    for (i, item) in gauges.iter().enumerate() {
        let x = 11.0 + i as f32 * STAT;
        let v = item.value.x;
        let (part, color) = if item.heat && metric!=0 {
            let part=match metric{1|2=>v/100.,6=>v/4000.,_=> (v-25.)/65.};
            (part,hardware::color(metric,v as i32))
        }else if item.heat {
            // 30° boş, 90° dolu; ısındıkça yeşilden kırmızıya
            let hot = if v < 70.0 { pal().good.mix(pal().warn, (v - 50.0) / 20.0) } else { pal().warn.mix(pal().bad, (v - 70.0) / 13.0) };
            ((v - 30.0) / 60.0, hot)
        } else {
            (v / 100.0, if item.status & sensors::LOW_FLAG != 0 || v <= LOW as f32 { pal().bad } else if v < 30.0 { pal().warn } else { pal().good })
        };
        let (cx, cy) = (x + 16.0, height / 2.0);
        let amount = if item.known { part.clamp(0., 1.) } else { 0. };
        match pal().style {
            LINEN | PIXEL | ARCADE => {
                let y = cy + 9.;
                if matches!(pal().style, PIXEL | ARCADE) {
                    for k in 0..10 {
                        let c = if (k as f32) < (amount*10.).round() { color } else { pal().text.alpha(0.16) };
                        g.fill(rect(x+6.+k as f32*6., y, 4., 3.),0.,c);
                    }
                } else {
                    g.fill(rect(x+6.,y,57.,2.5),1.25,pal().text.alpha(0.13));
                    if amount > 0. { g.fill(rect(x+6.,y,57.*amount,2.5),1.25,color); }
                }
            }
            AURORA => {
                g.fill(rect(cx-radius,cy-radius,2.*radius,2.*radius),radius,pal().good.alpha(0.10));
                g.ring(cx,cy,radius,amount,color);
            }
            COPPER => {
                for n in 0..24 {
                    let a = (n as f32 / 24. - 0.25) * std::f32::consts::TAU;
                    let point = |r:f32| (cx + a.cos()*r, cy + a.sin()*r);
                    let c = if (n as f32) < (amount*24.).round() { color } else { pal().text.alpha(0.18) };
                    g.line(point(radius-2.5),point(radius),1.55,c);
                }
            }
            _ => g.ring(cx, cy, radius, amount, color),
        }
        let cy = if matches!(pal().style, LINEN | PIXEL | ARCADE) {cy - 3.} else {cy};
        if item.heat && metric!=0 {
            g.text(["GPU","CPU","RAM","CPU","RAM","SSD","Fan"][metric],&g.middle,rect(cx-17.,cy-11.,34.,22.),pal().text);
        }else if pal().style==ARCADE {
            let rows: &[&str] = match i {
                0 => &["..###..",".#.+.#.","#..+..#","#..+..#","#.....#","#.....#","#.....#",".#...#.","..###.."],
                1 => &["###########","#.........#","#.+.+.+.+.#","#.........#","#..+++++..#","#.........#","###########"],
                _ => &["..#.#.#..",".#######.","##.....##",".#.+++.#.","##.+.+.##",".#.+++.#.","##.....##",".#######.","..#.#.#.."]
            };
            sprite(g,cx,cy,1.8,rows);
        } else {
            g.text(item.glyph, &g.icons, rect(cx - 12.0, cy - 12.0, 24.0, 24.0), if item.known { pal().text } else { pal().faint });
        }
        let text = match (item.known, item.heat) {
            (false, _) => match item.status {
                sensors::ASLEEP => "Zz",
                sensors::OFFLINE => "×",
                _ => "–",
            }.to_string(),
            (_, true) if matches!(metric,1|2) => format!("%{v:.0}"),
            (_, true) if metric==6 => format!("{v:.0}"),
            (_, true) => format!("{v:.0}°"),
            _ => format!("%{v:.0}"),
        };
        g.text(&text, &g.value, rect(x + 38.0, cy - 10.0, 44.0, 20.0), if item.known { pal().text } else { pal().faint });
        if item.charging {
            g.text("\u{E945}", &g.bolt, rect(cx + 6.0, cy + if matches!(pal().style, LINEN | PIXEL | ARCADE) { -6.0 } else { 5.0 }, 12.0, 12.0), pal().warn);
        }
    }
}

fn paint_music(g: &Gfx, music: Option<&Music>, hot: Option<usize>, height: f32, sources: usize) {
    let Some(m) = music else { return };
    let p = pal();
    let side = (height - 12.0).min(38.0);
    let cover = rect(8.0, (height - side) / 2.0, side, side);
    match &m.art {
        Some(b) => g.image_round(b, cover, round(9.0, side)),
        None => {
            g.fill(cover, round(9.0, side), p.accent.alpha(0.18));
            g.text("\u{E8D6}", &g.icons, cover, p.accent);
        }
    }
    if sources > 1 {
        // Kaç kaynak var; tıklayınca seçilir
        let r = rect(cover.right - 10.0, cover.top - 3.0, 15.0, 15.0);
        g.fill(r, 7.5, p.accent);
        g.text(&sources.to_string(), &g.small, rect(r.left, r.top - 0.5, 15.0, 15.0), p.on_accent);
    }
    let x = side + 18.0;
    let from = MUSIC_WIDTH - 8.0 - BUTTON * 3.0;
    let wide = from - x - 6.0;
    let middle = height / 2.0;
    if m.artist.is_empty() || height < 40.0 {
        g.text(&m.title, &g.label, rect(x, middle - 10.0, wide, 19.0), p.text);
    } else {
        g.text(&m.title, &g.label, rect(x, middle - 17.0, wide, 17.0), p.text);
        g.text(&m.artist, &g.tiny, rect(x, middle, wide, 15.0), p.faint);
    }
    for (i, glyph) in ["\u{E892}", if m.playing { "\u{E769}" } else { "\u{E768}" }, "\u{E893}"].iter().enumerate() {
        let r = rect(from + i as f32 * BUTTON + 1.0, middle - 14.0, BUTTON - 2.0, 28.0);
        let on = hot == Some(i);
        hover_fill(g, r, 9.0, on as i32 as f32 * 1.5);
        g.text(glyph, if i == 1 { &g.icons } else { &g.bolt }, r, if on || i == 1 { p.text } else { p.faint });
    }
}

#[test]
fn design_preview() {
    let g = Gfx::new(2.0).unwrap();
    let s = Surface::new(1136,856).unwrap();
    let gauge = |glyph, v:i32, heat| Gauge { glyph, status:v, value:Spring::new(v as f32,45.,0.1), known:true, charging:v==100, heat };
    let gauges = [gauge("\u{E962}",48,false),gauge("\u{E765}",100,false),gauge("\u{E950}",46,true)];
    g.draw(&s, |g| {
        g.fill(rect(0.,0.,568.,428.),0.,Color(0.075,0.103,0.15,1.));
        for i in 4u8..10 {
            let mut look = Look::DEFAULT;
            theme::choose(&mut look,i);
            theme::apply(&look);
            assert_eq!(pal().style,i);
            let y = 21. + (i-4) as f32*68.;
            g.shift(0.,0.);
            g.text(THEMES[i as usize],&g.clock,rect(0.,y,104.,46.),Color(0.93,0.95,1.,1.));
            g.shift(104.,y);
            g.island(rect(0.,0.,264.,46.),0.);
            paint_gauges(g,&gauges,46.,0);
            g.shift(380.,y);
            g.island(rect(0.,0.,96.,46.),0.);
            if i==ARCADE {pixel_time(g,"18:42",48.,16.);} else {g.text("18:42",&g.clock,rect(0.,4.,96.,22.),pal().text);}
            g.text("31 Aralık",&g.small,rect(0.,25.,96.,16.),pal().faint);
            g.shift(488.,y);
            g.island(rect(0.,0.,58.,46.),0.);
            dock::start_logo(g,29.,23.,34.);
        }
    });
    if let Some(path) = std::env::var_os("ADALAR_PREVIEW") {
        let mut rgb = Vec::new();
        for y in 0..s.h { for x in 0..s.w { rgb.extend(s.pixel(x,y).unwrap()); } }
        std::fs::write(path,rgb).unwrap();
    }
}
