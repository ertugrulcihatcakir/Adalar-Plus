//! Windows ile konuşan kısım: açık pencereler, sabitlenmiş uygulamalar, simgeler.
use crate::theme::{ACCENTS, SHAPES, THEMES};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::Storage::Packaging::Appx::*;
use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
use windows::Win32::System::Com::*;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::PropertiesSystem::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub struct AppWindow {
    pub hwnd: HWND,
    /// Aynı uygulamanın pencerelerini birleştiren ad: program yolu ya da mağaza kimliği.
    pub key: String,
}

#[derive(Clone)]
pub struct Pin {
    pub name: String,
    pub link: String,
    pub key: String,
}

/// Görev çubuğunda görünmesi gereken pencereler, en öndeki ilk sırada.
pub fn app_windows() -> Vec<AppWindow> {
    unsafe extern "system" fn each(h: HWND, p: LPARAM) -> BOOL {
        (*(p.0 as *mut Vec<HWND>)).push(h);
        TRUE
    }
    let mut all: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut all as *mut _ as isize));
    }
    all.into_iter().filter(|h| is_app(*h)).filter_map(|h| Some(AppWindow { hwnd: h, key: key_of(h)? })).collect()
}

fn is_app(h: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(h).as_bool() {
            return false;
        }
        if class_of(h) == ASKING {
            return true;
        }
        if GetWindowTextLengthW(h) == 0 {
            return false;
        }
        let style = WINDOW_EX_STYLE(GetWindowLongW(h, GWL_EXSTYLE) as u32);
        let owned = GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid());
        if style.contains(WS_EX_TOOLWINDOW) || (owned && !style.contains(WS_EX_APPWINDOW)) {
            return false;
        }
        // Askıdaki mağaza uygulamaları ve başka sanal masaüstündekiler "cloaked" olur.
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4);
        cloaked == 0
    }
}

/// Yönetici onayı arka plandan istenince Windows görev çubuğuna yanıp sönen bu pencereyi koyar.
const ASKING: &str = "$$$Secure UAP Dummy Window Class For Interim Dialog";
/// Sahibi sistem süreci olduğu için yolu okunamaz; kimliği elle verilir.
pub const CONSENT: &str = "c:\\windows\\system32\\consent.exe";

fn key_of(h: HWND) -> Option<String> {
    if class_of(h) == ASKING {
        return Some(CONSENT.into());
    }
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    let path = process_path(pid)?.to_lowercase();
    // Mağaza uygulamalarının penceresi ortak bir programa aittir; kimliğini kullan.
    if path.ends_with("\\applicationframehost.exe") {
        return unsafe {
            let store: IPropertyStore = SHGetPropertyStoreForWindow(h).ok()?;
            let id = PropVariantToStringAlloc(&store.GetValue(&PKEY_AppUserModel_ID).ok()?).ok()?;
            let text = id.to_string().ok();
            CoTaskMemFree(Some(id.0 as _));
            text.filter(|t| !t.is_empty())
        };
    }
    if path.contains(STORE) {
        // Klasöründe sürüm numarası var, güncellenince değişir; kimliği değişmez.
        return store_id(pid).or(Some(path));
    }
    Some(path)
}

const STORE: &str = "\\windowsapps\\";

fn store_id(pid: u32) -> Option<String> {
    unsafe {
        let p = Owned::new(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?);
        let mut id = [0u16; 256];
        let mut len = id.len() as u32;
        let ok = GetApplicationUserModelId(*p, &mut len, Some(PWSTR(id.as_mut_ptr()))) == ERROR_SUCCESS;
        ok.then(|| String::from_utf16_lossy(&id[..(len as usize).saturating_sub(1)])).filter(|t| !t.is_empty())
    }
}

/// "...\windowsapps\ad_sürüm_işlemci__yayıncı\..." → "ad_yayıncı"
fn store_family(path: &str) -> Option<String> {
    let folder = path.split_once(STORE)?.1.split('\\').next()?;
    let parts: Vec<&str> = folder.split('_').collect();
    (parts.len() == 5).then(|| format!("{}_{}", parts[0], parts[4]))
}

/// Program yolundan mağaza kimliği; uygulama o arada güncellenmiş olsa da bulur.
fn store_id_of(path: &str) -> Option<String> {
    let family = HSTRING::from(store_family(path)?);
    unsafe {
        let (mut count, mut len) = (0, 0);
        let _ = GetPackagesByPackageFamily(&family, &mut count, None, &mut len, None);
        if count == 0 {
            return None;
        }
        let mut names = vec![PWSTR::null(); count as usize];
        let mut text = vec![0u16; len as usize];
        GetPackagesByPackageFamily(&family, &mut count, Some(names.as_mut_ptr()), &mut len, Some(PWSTR(text.as_mut_ptr()))).ok().ok()?;
        let mut package = std::ptr::null_mut();
        OpenPackageInfoByFullName(PCWSTR(names[0].0), None, &mut package).ok().ok()?;
        let mut size = 0;
        let _ = GetPackageApplicationIds(package, &mut size, None, None);
        let mut ids = vec![0u64; size as usize / 8 + 1]; // başında adres tablosu var, hizalı olsun
        let got = GetPackageApplicationIds(package, &mut size, Some(ids.as_mut_ptr() as _), Some(&mut count));
        let _ = ClosePackageInfo(package);
        if got != ERROR_SUCCESS || count == 0 {
            return None;
        }
        PCWSTR(*(ids.as_ptr() as *const *const u16)).to_string().ok()
    }
}

/// `child` programını kendi kurulumundan başka bir program mı yönetiyor? (Steam'in penceresi yardımcısınındır)
fn leads(parent: &str, child: &str) -> bool {
    let Some((folder, name)) = parent.rsplit_once('\\') else { return false };
    let helper = ["update", "crash", "setup", "unins", "install"].iter().any(|w| name.contains(w));
    parent != child && !helper && !folder.starts_with("c:\\windows") && folder.len() > 3 && child.starts_with(&format!("{folder}\\"))
}

/// Pencerenin sahibi yardımcı bir programsa asıl program; çalışmıyorsa ya da kendisi asılsa yok.
fn leader(path: &str) -> Option<String> {
    let mut all: Vec<(u32, u32, String)> = vec![];
    let name = path.rsplit('\\').next()?;
    unsafe {
        let list = Owned::new(CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?);
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(*list, &mut e);
        while more.is_ok() {
            let end = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(260);
            all.push((e.th32ProcessID, e.th32ParentProcessID, String::from_utf16_lossy(&e.szExeFile[..end]).to_lowercase()));
            more = Process32NextW(*list, &mut e);
        }
    }
    let path_of = |pid: u32| process_path(pid).map(|p| p.to_lowercase());
    let mut now = all.iter().find(|p| p.2 == name && path_of(p.0).as_deref() == Some(path))?;
    let mut found = path.to_string();
    for _ in 0..8 {
        let Some(parent) = all.iter().find(|p| p.0 == now.1) else { break };
        let Some(above) = path_of(parent.0) else { break };
        if above != found && !leads(&above, &found) {
            break;
        }
        (now, found) = (parent, above);
    }
    (found != path).then_some(found)
}

/// Açık pencereden sabitlenmiş uygulamayı, sonradan gerçekten açılabilecek hale getirir. Değiştiyse true.
pub fn mend(p: &mut Pin) -> bool {
    if p.link != p.key || !p.key.contains(":\\") {
        return false;
    }
    if p.key.contains(STORE) {
        let Some(id) = store_id_of(&p.key) else { return false };
        (p.link, p.key) = (format!("shell:AppsFolder\\{id}"), id);
        return true;
    }
    let Some(main) = leader(&p.key) else { return false };
    p.name = program_name(&main); // eski ad pencere başlığıydı
    p.link = main;
    true
}

pub fn process_path(pid: u32) -> Option<String> {
    unsafe {
        let p = Owned::new(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?);
        let mut buffer = [0u16; 1024];
        let mut len = buffer.len() as u32;
        QueryFullProcessImageNameW(*p, PROCESS_NAME_WIN32, PWSTR(buffer.as_mut_ptr()), &mut len).ok()?;
        Some(String::from_utf16_lossy(&buffer[..len as usize]))
    }
}

pub fn title(h: HWND) -> String {
    let mut buffer = [0u16; 256];
    let n = unsafe { GetWindowTextW(h, &mut buffer) };
    String::from_utf16_lossy(&buffer[..n as usize])
}

pub const SETTINGS: PCWSTR = w!("Software\\Adalar");

/// Dock'a sabitlenenler; hiç değiştirilmediyse Windows çubuğundakiler.
pub fn pins() -> Vec<Pin> {
    let Some(text) = read_setting(SETTINGS, w!("Sabitler")) else { return windows_pins() };
    text.lines()
        .filter_map(|l| {
            let mut parts = l.split('\t').map(str::to_string);
            Some(Pin { name: parts.next()?, link: parts.next()?, key: parts.next()? })
        })
        .collect()
}

pub fn save_pins(pins: &[Pin]) {
    let lines: Vec<String> = pins.iter().map(|p| format!("{}\t{}\t{}", p.name, p.link, p.key)).collect();
    write_setting(SETTINGS, w!("Sabitler"), &lines.join("\n"));
}

/// Adaların görünüşü; ayar menüsünden değişir.
#[derive(Clone, Copy, PartialEq)]
pub struct Look {
    pub size: f32,   // genel büyüklük çarpanı
    pub height: f32, // adaların kalınlığı
    pub grow: f32,   // dock simgelerinin büyümesi, 0: hiç
    pub opacity: f32,
    pub theme: u8,
    pub shape: u8,
    pub pet: u8,
    pub pet_size:u8,
    pub pet_speed:u8,
    pub snow: bool,
    pub accent: u8, // 0: duvar kâğıdından
    pub smart: bool,  // pencere değince gizlen
    pub toasts: bool, // bildirimleri biz gösterelim
}

impl Look {
    pub const DEFAULT: Look = Look {
        size: 0.9,
        height: 46.0,
        grow: 0.8,
        opacity: 0.93,
        theme: 0,
        shape: 0, pet: 2, snow: true, pet_size:1, pet_speed:1,
        accent: 1,
        smart: false,
        toasts: true,
    };
    const RANGES: [(f32, f32); 4] = [(0.6, 1.6), (36.0, 62.0), (0.0, 1.3), (0.25, 1.0)];

    /// 0..1 arası çubuk değeri.
    pub fn part(&self, n: usize) -> f32 {
        let (a, b) = Self::RANGES[n];
        ([self.size, self.height, self.grow, self.opacity][n] - a) / (b - a)
    }

    pub fn set_part(&mut self, n: usize, part: f32) {
        let (a, b) = Self::RANGES[n];
        *[&mut self.size, &mut self.height, &mut self.grow, &mut self.opacity][n] = a + (b - a) * part.clamp(0.0, 1.0);
    }

    pub fn load() -> Look {
        let text = read_setting(SETTINGS, w!("Gorunum")).unwrap_or_default();
        Self::parse(&text)
    }
    fn parse(text:&str)->Self{
        let all: Vec<f32> = text.split_whitespace().filter_map(|v| match v { "true" => Some(1.0), "false" => Some(0.0), _ => v.parse().ok() }).collect();
        let mut look = Self::DEFAULT;
        if all.iter().any(|v|!v.is_finite()){return look}
        if let [_,_,_,_,_,_,_,_,_,_,_,size,speed,..]=all[..] {
            look.pet_size=(size as u8).min(2);
            look.pet_speed=(speed as u8).min(2);
        }
        if let [size, height, grow, ref rest @ ..] = all[..] {
            look = Look { size, height, grow, ..look };
            if let [opacity, theme, shape, accent, smart, toasts, ref extras @ ..] = rest[..] {
                let pick = |v: f32, count: usize| (v as usize).min(count - 1) as u8;
                look.opacity = opacity;
                if let [pet, snow, ..] = extras[..] {
                    look.pet = pick(pet, crate::winter::PETS.len());
                    look.snow = snow > 0.0;
                }
                look.theme = pick(theme, THEMES.len());
                look.shape = pick(shape, SHAPES.len());
                look.accent = pick(accent, ACCENTS);
                (look.smart, look.toasts) = (smart > 0.0, toasts > 0.0);
            }
            (0..4).for_each(|n| look.set_part(n, look.part(n))); // bozuk değer sınırda kalsın
        }
        look
    }

    pub fn save(&self) {
        write_setting(SETTINGS,w!("Gorunum"),&self.encoded());
    }
    pub fn apply_design(&mut self,raw:&str){
        let saved=Self::parse(raw);
        *self=Self{smart:self.smart,toasts:self.toasts,pet:self.pet,snow:self.snow,pet_size:self.pet_size,pet_speed:self.pet_speed,..saved};
    }
    pub fn encoded(&self)->String{
        format!(
            "{:.3} {:.2} {:.3} {:.3} {} {} {} {} {} {} {} {} {}",
            self.size, self.height, self.grow, self.opacity, self.theme, self.shape, self.accent, self.smart as u8, self.toasts as u8, self.pet, self.snow as u8,self.pet_size,self.pet_speed
        )
    }
}

#[test]
fn saved_design(){
    let custom=Look{theme:3,shape:1,pet_size:2,pet_speed:0,..Look::DEFAULT};
    let raw=custom.encoded();
    assert!(Look::parse(&raw)==custom);
    let mut other=Look{pet:4,smart:true,..Look::DEFAULT};
    other.apply_design(&raw);
    assert!(other.theme==3 && other.shape==1 && other.smart && other.pet==4 && other.pet_size==1);
    assert_eq!(Look::parse("1 46 1 1 0 0 0 1 1 2 0").pet_speed,1);
}
/// Başlat'tan kaç kez açıldığı: (uygulama kimliği, sayı).
pub fn usage() -> Vec<(String, u32)> {
    let text = read_setting(SETTINGS, w!("Kullanim")).unwrap_or_default();
    text.lines().filter_map(|l| l.split_once('\t')).filter_map(|(id, n)| Some((id.to_string(), n.parse().ok()?))).collect()
}

pub fn save_usage(all: &[(String, u32)]) {
    let lines: Vec<String> = all.iter().map(|(id, n)| format!("{id}\t{n}")).collect();
    write_setting(SETTINGS, w!("Kullanim"), &lines.join("\n"));
}

/// Windows'un kendi tuttuğu kullanım: (uygulama kimliği, açılış, dakika). Yalnız okunur.
pub fn windows_usage() -> Vec<(String, u32, u32)> {
    let turn = |c: u16| match c as u8 as char {
        'a'..='z' if c < 128 => (c - 97 + 13) % 26 + 97,
        'A'..='Z' if c < 128 => (c - 65 + 13) % 26 + 65,
        _ => c,
    };
    let mut all = vec![];
    let path = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\UserAssist\\{CEBFF5CD-ACE2-4F4F-9178-9926F41749EA}\\Count");
    unsafe {
        let mut key = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, path, None, KEY_READ, &mut key).is_err() {
            return all;
        }
        for i in 0.. {
            let (mut name, mut data) = ([0u16; 1024], [0u8; 128]);
            let (mut len, mut size) = (name.len() as u32, data.len() as u32);
            let r = RegEnumValueW(key, i, Some(PWSTR(name.as_mut_ptr())), &mut len, None, None, Some(data.as_mut_ptr()), Some(&mut size));
            if r == ERROR_MORE_DATA {
                continue;
            }
            if r.is_err() {
                break;
            }
            let number = |at: usize| u32::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]]);
            if size >= 68 {
                let id: Vec<u16> = name[..len as usize].iter().map(|c| turn(*c)).collect();
                all.push((String::from_utf16_lossy(&id), number(4), number(12) / 60_000));
            }
        }
        let _ = RegCloseKey(key);
    }
    all
}

/// Kullanıcının değiştirdiği gruplar: (uygulama kimliği, grup).
pub fn groups() -> Vec<(String, usize)> {
    let text = read_setting(SETTINGS, w!("Gruplar")).unwrap_or_default();
    text.lines().filter_map(|l| l.split_once('\t')).filter_map(|(id, n)| Some((id.to_string(), n.parse().ok()?))).collect()
}

pub fn save_groups(all: &[(String, usize)]) {
    let lines: Vec<String> = all.iter().map(|(id, n)| format!("{id}\t{n}")).collect();
    write_setting(SETTINGS, w!("Gruplar"), &lines.join("\n"));
}

/// Program dosyasının içinde yazan adı ("Discord"), yoksa dosya adı.
pub fn program_name(path: &str) -> String {
    use windows::Win32::Storage::FileSystem::*;
    let read = || unsafe {
        let file = HSTRING::from(path);
        let size = GetFileVersionInfoSizeW(&file, None);
        let mut data = vec![0u8; size as usize];
        GetFileVersionInfoW(&file, None, size, data.as_mut_ptr() as _).ok()?;
        let (mut p, mut n) = (std::ptr::null_mut(), 0);
        VerQueryValueW(data.as_ptr() as _, w!("\\VarFileInfo\\Translation"), &mut p, &mut n).ok().ok()?;
        if n < 4 {
            return None;
        }
        let lang = *(p as *const [u16; 2]);
        let what = HSTRING::from(format!("\\StringFileInfo\\{:04x}{:04x}\\FileDescription", lang[0], lang[1]));
        VerQueryValueW(data.as_ptr() as _, &what, &mut p, &mut n).ok().ok()?;
        let text = std::slice::from_raw_parts(p as *const u16, n as usize);
        Some(String::from_utf16_lossy(text).trim_end_matches('\0').trim().to_string()).filter(|t| !t.is_empty())
    };
    let stem = || path.rsplit('\\').next().unwrap_or(path).trim_end_matches(".exe").to_string();
    read().unwrap_or_else(stem)
}

pub fn read_setting(key: PCWSTR, name: PCWSTR) -> Option<String> {
    unsafe {
        let mut size = 0u32;
        RegGetValueW(HKEY_CURRENT_USER, key, name, RRF_RT_REG_SZ, None, None, Some(&mut size)).ok().ok()?;
        let mut text = vec![0u16; size as usize / 2 + 1];
        size = (text.len() * 2) as u32;
        RegGetValueW(HKEY_CURRENT_USER, key, name, RRF_RT_REG_SZ, None, Some(text.as_mut_ptr() as _), Some(&mut size)).ok().ok()?;
        let end = text.iter().position(|c| *c == 0).unwrap_or(text.len());
        Some(String::from_utf16_lossy(&text[..end]))
    }
}

pub fn write_setting(key: PCWSTR, name: PCWSTR, value: &str) {
    let text: Vec<u16> = value.encode_utf16().chain([0]).collect();
    unsafe {
        let _ = RegSetKeyValueW(HKEY_CURRENT_USER, key, name, REG_SZ.0, Some(text.as_ptr() as _), (text.len() * 2) as u32);
    }
}

fn windows_pins() -> Vec<Pin> {
    let Ok(base) = std::env::var("APPDATA") else { return vec![] };
    let dir = format!("{base}\\Microsoft\\Internet Explorer\\Quick Launch\\User Pinned\\TaskBar");
    let Ok(entries) = std::fs::read_dir(dir) else { return vec![] };
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
    let mut result: Vec<Pin> = entries
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            let name = path.file_stem()?.to_str()?.to_string();
            let link = path.to_str()?.to_string();
            if !link.to_lowercase().ends_with(".lnk") {
                return None;
            }
            let mut key = link_target(&link).unwrap_or_default().to_lowercase();
            let explorer = key.is_empty() && name == "File Explorer";
            if explorer {
                key = format!("{windir}\\explorer.exe").to_lowercase();
            }
            let name = if explorer { "Dosya Gezgini".into() } else { name };
            (!key.is_empty()).then_some(Pin { name, link, key })
        })
        .collect();
    result.sort_by_key(|p| (!p.key.ends_with("\\explorer.exe"), p.name.to_lowercase()));
    result
}

fn link_target(link: &str) -> Option<String> {
    unsafe {
        let shell: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        shell.cast::<IPersistFile>().ok()?.Load(&HSTRING::from(link), STGM_READ).ok()?;
        let mut buffer = [0u16; 1024];
        shell.GetPath(&mut buffer, std::ptr::null_mut(), 0).ok()?;
        PCWSTR(buffer.as_ptr()).to_string().ok()
    }
}

/// Uygulama simgesi: önceden çarpılmış BGRA, genişlik, yükseklik.
pub fn icon(key: &str, size: i32) -> Option<(Vec<u8>, u32, u32)> {
    // Program dosyasından doğrudan okumak hafif; kabuk yolu ~7 MB kütüphane yükler, yalnızca gerekince.
    if key == CONSENT {
        // Onay programının kendi simgesi yok; kalkanı biz çiziyoruz
        const SHIELD: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><path fill="#F5A524" d="M32 4 8 13v17c0 15 10 25 24 30 14-5 24-15 24-30V13z"/><path fill="#1C1D20" d="M28 18h8l-1 21h-6zM28 43h8v8h-8z"/></svg>"##;
        crate::image::svg(SHIELD, (size as u32, size as u32))
    } else if key == crate::files::LINK {
        crate::image::svg(include_str!("indirilenler.svg"), (size as u32, size as u32))
    } else if key.contains(":\\") {
        icon_from_file(key, size).or_else(|| icon_from_shell(key, size))
    } else {
        icon_from_shell(&format!("shell:AppsFolder\\{key}"), size)
    }
}

fn icon_from_file(path: &str, size: i32) -> Option<(Vec<u8>, u32, u32)> {
    let mut name = [0u16; 260];
    let text: Vec<u16> = path.encode_utf16().collect();
    name.get_mut(..text.len()).filter(|n| n.len() < 260)?.copy_from_slice(&text);
    unsafe {
        let mut icons = [HICON::default()];
        if PrivateExtractIconsW(&name, 0, size, size, Some(&mut icons), None, 0) != 1 || icons[0].is_invalid() {
            return None;
        }
        let mut info = ICONINFO::default();
        let ok = GetIconInfo(icons[0], &mut info).is_ok();
        let _ = DestroyIcon(icons[0]);
        if !ok {
            return None;
        }
        let _mask = Owned::new(info.hbmMask);
        let color = Owned::new(info.hbmColor);
        let (mut pixels, w, h) = pixels_of(*color)?;
        if pixels.chunks(4).all(|p| p[3] == 0) {
            return None; // saydamlık bilgisi olmayan eski simge
        }
        premultiply(&mut pixels);
        Some((pixels, w, h))
    }
}

/// Bildirim alanı simgesini `size` x `size` olarak çizer (önceden çarpılmış BGRA).
pub fn icon_pixels(icon: HICON, size: i32) -> Option<Vec<u8>> {
    unsafe {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size,
                biHeight: -size,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let bitmap = Owned::new(CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).ok()?);
        let dc = CreateCompatibleDC(None);
        let old = SelectObject(dc, (*bitmap).into());
        let ok = DrawIconEx(dc, 0, 0, icon, size, size, 0, None, DI_NORMAL).is_ok();
        let _ = GdiFlush();
        let mut pixels = std::slice::from_raw_parts(bits as *const u8, (size * size * 4) as usize).to_vec();
        SelectObject(dc, old);
        let _ = DeleteDC(dc);
        if pixels.chunks(4).all(|p| p[3] == 0) {
            // saydamlık bilgisi olmayan eski simge: boyanan noktalar opak
            pixels.chunks_mut(4).filter(|p| p[..3] != [0, 0, 0]).for_each(|p| p[3] = 255);
        }
        (ok && pixels.iter().any(|b| *b != 0)).then_some(pixels)
    }
}

pub struct Monitor {
    pub handle: HMONITOR,
    pub device: String,
    pub area: RECT,
    pub work: RECT,
    pub scale: f32,
}

// Tutamaç yalnızca sayı; pencere gibi iş parçacığına bağlı değil.
unsafe impl Send for Monitor {}

fn describe(handle: HMONITOR) -> Monitor {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    let mut dpi = (96, 96);
    unsafe {
        let _ = GetMonitorInfoW(handle, &mut info as *mut _ as _);
        let _ = GetDpiForMonitor(handle, MDT_EFFECTIVE_DPI, &mut dpi.0, &mut dpi.1);
    }
    let name = &info.szDevice;
    Monitor {
        handle,
        device: String::from_utf16_lossy(&name[..name.iter().position(|c| *c == 0).unwrap_or(name.len())]),
        area: info.monitorInfo.rcMonitor,
        work: info.monitorInfo.rcWork,
        scale: dpi.0 as f32 / 96.0,
    }
}

/// Bütün ekranlar, Windows'taki numara sırasıyla.
pub fn monitors() -> Vec<Monitor> {
    unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, p: LPARAM) -> BOOL {
        (*(p.0 as *mut Vec<Monitor>)).push(describe(m));
        TRUE
    }
    let mut all: Vec<Monitor> = vec![];
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut all as *mut _ as isize));
    }
    all.sort_by_key(|m| (m.device.len(), m.device.clone()));
    all
}

pub fn monitor_of(h: HWND) -> HMONITOR {
    unsafe { MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) }
}

pub fn device_of(h: HWND) -> String {
    describe(monitor_of(h)).device
}

/// Pencereyi sıradaki ekrana taşır ve öne getirir.
pub fn to_next_screen(h: HWND) {
    let screens = monitors();
    let now = monitor_of(h);
    if let Some(i) = screens.iter().position(|m| m.handle == now).filter(|_| screens.len() > 1) {
        to_screen(h, &screens[(i + 1) % screens.len()]);
    }
    activate(h);
}

/// Göreli yerini koruyarak taşır.
pub fn to_screen(h: HWND, target: &Monitor) {
    unsafe {
        if IsIconic(h).as_bool() {
            let _ = ShowWindow(h, SW_RESTORE);
        }
        let (from, to) = (describe(monitor_of(h)).work, target.work);
        let maximized = IsZoomed(h).as_bool();
        if maximized {
            let _ = ShowWindow(h, SW_RESTORE);
        }
        let r = window_rect(h);
        let axis = |a: i32, b: i32, f0: i32, f1: i32, t0: i32, t1: i32| {
            let size = (b - a).min(t1 - t0);
            let free = (f1 - f0) - (b - a);
            let part = if free > 0 { ((a - f0) as f32 / free as f32).clamp(0.0, 1.0) } else { 0.5 };
            (t0 + (part * (t1 - t0 - size) as f32) as i32, size)
        };
        let (x, w) = axis(r.left, r.right, from.left, from.right, to.left, to.right);
        let (y, height) = axis(r.top, r.bottom, from.top, from.bottom, to.top, to.bottom);
        // İki kez: farklı ölçekli ekrana geçerken uygulama kendi boyutunu değiştirebiliyor.
        for _ in 0..2 {
            let _ = SetWindowPos(h, None, x, y, w, height, SWP_NOZORDER | SWP_NOACTIVATE);
        }
        if maximized {
            let _ = ShowWindow(h, SW_MAXIMIZE);
        }
    }
}

const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");

pub fn autostart() -> bool {
    unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN, w!("Adalar"), RRF_RT_REG_SZ, None, None, None).is_ok() }
}

pub fn set_autostart(on: bool) {
    unsafe {
        if !on {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, w!("Adalar"));
        } else if let Ok(exe) = std::env::current_exe() {
            let text: Vec<u16> = format!("\"{}\"\0", exe.display()).encode_utf16().collect();
            let size = (text.len() * 2) as u32;
            let _ = RegSetKeyValueW(HKEY_CURRENT_USER, RUN, w!("Adalar"), REG_SZ.0, Some(text.as_ptr() as _), size);
        }
    }
}

pub fn icon_from_shell(name: &str, size: i32) -> Option<(Vec<u8>, u32, u32)> {
    unsafe {
        let item: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(name), None).ok()?;
        // Mağaza uygulamaları ("...!App"): renkli karosuz simge; 48'den büyüğü ortada küçücük kalıyor.
        let store = name.contains('!');
        let (size, kind) = if store { (size.min(48), SIIGBF_RESIZETOFIT) } else { (size, SIIGBF_ICONONLY) };
        picture(&item, size, kind)
    }
}

/// Dosyanın küçük resmi; yoksa simgesi.
pub fn thumbnail(path: &str, size: i32) -> Option<(Vec<u8>, u32, u32)> {
    unsafe {
        let item: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(path), None).ok()?;
        picture(&item, size, SIIGBF_RESIZETOFIT)
    }
}

fn picture(item: &IShellItemImageFactory, size: i32, kind: SIIGBF) -> Option<(Vec<u8>, u32, u32)> {
    unsafe {
        let bitmap = Owned::new(item.GetImage(SIZE { cx: size, cy: size }, kind).ok()?);
        let (mut pixels, w, h) = pixels_of(*bitmap)?;
        if pixels.chunks(4).all(|p| p[3] == 0) {
            pixels.chunks_mut(4).for_each(|p| p[3] = 255);
        } else if pixels.chunks(4).any(|p| p[..3].iter().any(|c| *c > p[3])) {
            premultiply(&mut pixels); // kabuk kimi zaman çarpılmış, kimi zaman ham verir
        }
        Some((pixels, w, h))
    }
}

fn premultiply(pixels: &mut [u8]) {
    for p in pixels.chunks_mut(4) {
        let a = p[3] as u32;
        p[..3].iter_mut().for_each(|c| *c = (*c as u32 * a / 255) as u8);
    }
}

unsafe fn pixels_of(bitmap: HBITMAP) -> Option<(Vec<u8>, u32, u32)> {
    let mut b = BITMAP::default();
    GetObjectW(bitmap.into(), size_of::<BITMAP>() as i32, Some(&mut b as *mut _ as _));
    let (w, h) = (b.bmWidth, b.bmHeight.abs());
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut pixels = vec![0u8; (w * h * 4) as usize];
    let dc = CreateCompatibleDC(None);
    let rows = GetDIBits(dc, bitmap, 0, h as u32, Some(pixels.as_mut_ptr() as _), &mut info, DIB_RGB_COLORS);
    let _ = DeleteDC(dc);
    (rows > 0).then_some((pixels, w as u32, h as u32))
}

pub fn activate(h: HWND) {
    unsafe {
        if IsIconic(h).as_bool() {
            let _ = ShowWindowAsync(h, SW_RESTORE);
        }
        let _ = SetForegroundWindow(h);
    }
}

pub fn minimize(h: HWND) {
    unsafe {
        let _ = ShowWindowAsync(h, SW_MINIMIZE);
    }
}

pub fn close(h: HWND) {
    unsafe {
        let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
    }
}

pub const EXPLORER: &str = "\\windows\\explorer.exe";

/// Kısayolu yeniden açmak çoğu programda var olan pencereyi öne getirir; yenisini isteyerek açar.
pub fn new_window(key: &str, link: &str) {
    let name = key.rsplit('\\').next().unwrap_or("");
    match name {
        "explorer.exe" => run(w!("open"), "explorer.exe", ""),
        "code.exe" => run(w!("open"), key, "--new-window"),
        "opera.exe" | "chrome.exe" | "msedge.exe" | "brave.exe" | "vivaldi.exe" => run(w!("open"), key, "--new-window"),
        "firefox.exe" => run(w!("open"), key, "-new-window"),
        _ => launch(link),
    }
}

pub fn launch(link: &str) {
    run(w!("open"), link, "");
}

/// `verb`: "open" ya da yönetici olarak açmak için "runas".
pub fn run(verb: PCWSTR, file: &str, args: &str) {
    unsafe {
        ShellExecuteW(None, verb, &HSTRING::from(file), &HSTRING::from(args), None, SW_SHOWNORMAL);
    }
}

/// Tuşlara sırayla basıp ters sırada bırakır.
pub fn press(keys: &[VIRTUAL_KEY]) {
    let key = |k: VIRTUAL_KEY, flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: k, dwFlags: flags, ..Default::default() } },
    };
    let mut all: Vec<INPUT> = keys.iter().map(|k| key(*k, KEYBD_EVENT_FLAGS(0))).collect();
    all.extend(keys.iter().rev().map(|k| key(*k, KEYEVENTF_KEYUP)));
    unsafe {
        SendInput(&all, size_of::<INPUT>() as i32);
    }
}

pub fn window_rect(h: HWND) -> RECT {
    let mut r = RECT::default();
    unsafe {
        let _ = GetWindowRect(h, &mut r);
    }
    r
}

pub fn class_of(h: HWND) -> String {
    let mut name = [0u16; 64];
    let n = unsafe { GetClassNameW(h, &mut name) };
    String::from_utf16_lossy(&name[..n as usize])
}

/// Pencerenin gözle görülen sınırı (kenarındaki görünmez pay hariç).
pub fn frame(h: HWND) -> RECT {
    let mut r = RECT::default();
    let ok = unsafe { DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, size_of::<RECT>() as u32) };
    if ok.is_ok() { r } else { window_rect(h) }
}

/// Pencere ekranı tamamen kaplıyor mu (oyun, video)? Masaüstü sayılmaz.
pub fn covers(h: HWND, screen: &RECT) -> bool {
    if h.is_invalid() || matches!(class_of(h).as_str(), "Progman" | "WorkerW" | "Ada") {
        return false;
    }
    // Büyütülmüş sıradan pencere de ekranı kaplar; tam ekran olanın çerçevesi yoktur.
    let style = WINDOW_STYLE(unsafe { GetWindowLongW(h, GWL_STYLE) } as u32);
    if unsafe { IsZoomed(h).as_bool() } && (style.contains(WS_CAPTION) || style.contains(WS_THICKFRAME)) {
        return false;
    }
    let r = window_rect(h);
    r.left <= screen.left && r.top <= screen.top && r.right >= screen.right && r.bottom >= screen.bottom
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn real_program() {
        let helper = r"c:\program files (x86)\steam\bin\cef\cef.win64\steamwebhelper.exe";
        assert!(leads(r"c:\program files (x86)\steam\steam.exe", helper));
        assert!(!leads(r"c:\windows\explorer.exe", r"c:\windows\system32\notepad.exe"));
        assert!(!leads(r"c:\app\update.exe", r"c:\app\1.0\app.exe"));
        assert!(!leads(r"c:\other\a.exe", helper) && !leads(helper, helper));
        let path = r"c:\program files\windowsapps\claude_19.56994.1.0_x64__pzs8sxrjxfjjc\app\claude.exe";
        assert_eq!(store_family(path).as_deref(), Some("claude_pzs8sxrjxfjjc"));
        assert_eq!(store_family(helper), None);
    }
}
