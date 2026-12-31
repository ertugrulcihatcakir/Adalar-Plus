//! Ses çıkışı seçimi ve ses seviyesi.
use crate::shell;
use windows::core::*;
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
use windows::Win32::System::Com::*;

pub struct Output {
    pub id: String,
    pub name: String,
    pub current: bool,
}

const FRIENDLY_NAME: PROPERTYKEY =
    PROPERTYKEY { fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0), pid: 14 };

fn devices() -> Result<IMMDeviceEnumerator> {
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}

fn take(p: PWSTR) -> Option<String> {
    unsafe {
        let text = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        text
    }
}

/// Yalnızca SteelSeries (Arctis dahil) ve Realtek çıkışları.
pub fn outputs() -> Vec<Output> {
    let now = default_id();
    let list = || -> Result<Vec<Output>> {
        unsafe {
            let all = devices()?.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
            let mut result = vec![];
            for i in 0..all.GetCount()? {
                let device = all.Item(i)?;
                let Some(id) = take(device.GetId()?) else { continue };
                let value = device.OpenPropertyStore(STGM_READ)?.GetValue(&FRIENDLY_NAME)?;
                let Some(name) = take(PropVariantToStringAlloc(&value)?) else { continue };
                let wanted = ["SteelSeries", "Arctis", "Realtek"].iter().any(|w| name.contains(w));
                if wanted && !name.contains("Microphone") {
                    result.push(Output { current: now.as_ref() == Some(&id), id, name: short(&name) });
                }
            }
            Ok(result)
        }
    };
    list().unwrap_or_default()
}

/// "SteelSeries Sonar - Gaming (...)": baş kısım; "Kulaklıklar (Arctis ...)": parantez içi.
fn short(name: &str) -> String {
    match name.strip_suffix(')').and_then(|n| n.split_once(" (")) {
        Some((head, _)) if head.contains("SteelSeries") || head.contains("Realtek") => head.into(),
        Some((_, inner)) => inner.into(),
        None => name.into(),
    }
}

pub fn default_id() -> Option<String> {
    unsafe { take(devices().ok()?.GetDefaultAudioEndpoint(eRender, eMultimedia).ok()?.GetId().ok()?) }
}

/// "İletişim" cihazına (Discord vb.) dokunmaz. Windows'un belgelenmemiş ama yıllardır sabit arayüzü.
pub fn set_default(id: &str) -> bool {
    const CLIENT: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
    const POLICY: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);
    type SetDefault = unsafe extern "system" fn(*mut std::ffi::c_void, PCWSTR, i32) -> HRESULT;
    unsafe {
        let Ok(unknown) = CoCreateInstance::<_, IUnknown>(&CLIENT, None, CLSCTX_ALL) else { return false };
        let mut raw = std::ptr::null_mut();
        if unknown.query(&POLICY, &mut raw).is_err() || raw.is_null() {
            return false;
        }
        let policy = IUnknown::from_raw(raw);
        let table = *(policy.as_raw() as *const *const SetDefault);
        let set = *table.add(13); // IUnknown'un 3 + kullanmadığımız 10 metottan sonra
        let id = HSTRING::from(id);
        [eConsole, eMultimedia].iter().all(|r| set(policy.as_raw(), PCWSTR(id.as_ptr()), r.0).is_ok())
    }
}

pub fn microphone(toggle:bool)->Result<bool>{
    unsafe{
        let v:IAudioEndpointVolume=devices()?.GetDefaultAudioEndpoint(eCapture,eMultimedia)?.Activate(CLSCTX_ALL,None)?;
        if toggle {v.SetMute(!v.GetMute()?.as_bool(),std::ptr::null())?;}
        Ok(v.GetMute()?.as_bool())
    }
}

fn endpoint() -> Result<IAudioEndpointVolume> {
    unsafe { devices()?.GetDefaultAudioEndpoint(eRender, eMultimedia)?.Activate(CLSCTX_ALL, None) }
}

/// 0..1; sessizdeyse 0.
pub fn volume() -> f32 {
    let read = || unsafe {
        let v = endpoint()?;
        Result::Ok(if v.GetMute()?.as_bool() { 0.0 } else { v.GetMasterVolumeLevelScalar()? })
    };
    read().unwrap_or(0.0)
}

pub fn set_volume(level: f32) {
    let level = (level.clamp(0.0, 1.0) * 100.0).round() / 100.0;
    unsafe {
        if let Ok(v) = endpoint() {
            let _ = v.SetMasterVolumeLevelScalar(level, std::ptr::null());
            if level > 0.0 {
                let _ = v.SetMute(false, std::ptr::null());
            }
        }
    }
}

// Konsol modunda seçilen cihaz; EkranTasi ile aynı yerde durur.
const CONSOLE_KEY: PCWSTR = w!("Software\\EkranTasi");

pub fn console_output() -> Option<String> {
    let id = shell::read_setting(CONSOLE_KEY, w!("Ps5Ses"))?;
    outputs().iter().any(|o| o.id == id).then_some(id)
}

pub fn remember_console_output(id: &str) {
    shell::write_setting(CONSOLE_KEY, w!("Ps5Ses"), id);
}

// ---- Uygulama başına ses ----

pub struct AppSound {
    pub key: String, // program yolu; Windows seslerinde boş
    pub level: f32,
    parts: Vec<ISimpleAudioVolume>, // bir uygulamanın birden çok sesi olabilir
}

impl AppSound {
    /// Sustur ya da eski sesine döndür.
    pub fn mute(&mut self) {
        let quiet = self.level > 0.005;
        for v in &self.parts {
            unsafe {
                let _ = v.SetMute(quiet, std::ptr::null());
            }
        }
        let own = self.parts.first().and_then(|v| unsafe { v.GetMasterVolume() }.ok()).unwrap_or(1.0);
        match own {
            _ if quiet => self.level = 0.0,
            o if o < 0.01 => self.set(0.5), // kısılarak susturulmuş
            o => self.level = o,
        }
    }

    pub fn set(&mut self, level: f32) {
        self.level = level.clamp(0.0, 1.0);
        for v in &self.parts {
            unsafe {
                let _ = v.SetMasterVolume(self.level, std::ptr::null());
                let _ = v.SetMute(self.level < 0.005, std::ptr::null());
            }
        }
    }
}

/// Şu an ses açmış uygulamalar, bütün çıkışlarda (Sonar her uygulamayı ayrı çıkışa verebiliyor).
pub fn apps() -> Vec<AppSound> {
    let mut all: Vec<AppSound> = vec![];
    let mut read = || -> Result<()> {
        unsafe {
            let outputs = devices()?.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
            for i in 0..outputs.GetCount()? {
                let Ok(manager) = outputs.Item(i)?.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else { continue };
                let sessions = manager.GetSessionEnumerator()?;
                for n in 0..sessions.GetCount()? {
                    let Ok(s) = sessions.GetSession(n).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
                    if s.GetState().is_ok_and(|s| s == AudioSessionStateExpired) {
                        continue;
                    }
                    let Ok(volume) = s.cast::<ISimpleAudioVolume>() else { continue };
                    let key = if s.IsSystemSoundsSession() == windows::Win32::Foundation::S_OK {
                        String::new()
                    } else {
                        let Some(path) = shell::process_path(s.GetProcessId().unwrap_or(0)) else { continue };
                        path
                    };
                    if key.contains("SteelSeries") || key.ends_with("audiodg.exe") {
                        continue; // Sonar'ın ve Windows'un ses motoru: bütün sesler zaten onların içinden geçiyor
                    }
                    let muted = volume.GetMute().is_ok_and(|m| m.as_bool());
                    let level = if muted { 0.0 } else { volume.GetMasterVolume().unwrap_or(1.0) };
                    match all.iter_mut().find(|a| a.key == key) {
                        Some(a) => a.parts.push(volume),
                        None => all.push(AppSound { key, level, parts: vec![volume] }),
                    }
                }
            }
            Ok(())
        }
    };
    let _ = read();
    all.sort_by_key(|a| (a.key.is_empty(), a.key.rsplit('\\').next().map(str::to_lowercase)));
    all.truncate(12);
    all
}
