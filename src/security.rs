//! Windows'un kendi dizininden başlatılan araçlar ve çakışmasız geçici dosyalar.
use std::{
    ffi::OsString,
    fs::File,
    io,
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
};
use windows::Win32::{
    Security::Cryptography::{BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG},
    System::SystemInformation::GetSystemDirectoryW,
};

pub fn system_dir() -> Option<PathBuf> {
    let mut buf = [0u16; 32768];
    let n = unsafe { GetSystemDirectoryW(Some(&mut buf)) } as usize;
    if n == 0 || n >= buf.len() {
        return None;
    }
    Some(PathBuf::from(OsString::from_wide(&buf[..n])))
}
pub fn reserve(dir: &Path, ext: &str) -> io::Result<(PathBuf, File)> {
    if ext.is_empty() || !ext.bytes().all(|c| c.is_ascii_alphanumeric()) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut id = [0u8; 16];
    unsafe { BCryptGenRandom(None, &mut id, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }
        .ok()
        .map_err(io::Error::other)?;
    let p = dir.join(format!("~ada-{:032x}.{ext}", u128::from_le_bytes(id)));
    let f = File::create_new(&p)?;
    Ok((p, f))
}

pub struct Scratch(pub PathBuf);
impl Scratch {
    pub fn new(ext: &str) -> io::Result<Self> {
        let (path, _) = reserve(&std::env::temp_dir(), ext)?;
        Ok(Self(path))
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}
#[test]
fn temp_lifetime() {
    let a = Scratch::new("png").unwrap();
    let b = Scratch::new("png").unwrap();
    assert_ne!(a.0, b.0);
    let p = a.0.clone();
    drop(a);
    assert!(!p.exists() && b.0.exists());
    assert!(reserve(&std::env::temp_dir(), "../invalid").is_err());
    assert!(system_dir()
        .unwrap()
        .join(r"WindowsPowerShell\v1.0\powershell.exe")
        .is_file());
}
