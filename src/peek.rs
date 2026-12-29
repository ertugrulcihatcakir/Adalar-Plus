//! Dosyanın içini açmadan gösterir: resim, PDF sayfası, yazı, Office belgesi, zip ve klasör listesi.
use crate::image::{self, Pixels};
use crate::office::{self, Part, Zip};
use crate::shell;
use std::fs::File;
use std::io::{Read, Write};
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::mpsc::{channel, Sender};
use std::sync::Mutex;
use std::time::Duration;
use windows::core::*;
use windows::Data::Pdf::{PdfDocument, PdfPageRenderOptions};
use windows::Storage::StorageFile;
use windows::Storage::Streams::InMemoryRandomAccessStream;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::WinRT::CreateStreamOverRandomAccessStream;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

const TEXTS: [&str; 26] = [
    "txt", "md", "csv", "json", "log", "xml", "html", "htm", "css", "js", "ts", "py", "rs", "ini", "cfg", "yml", "yaml", "toml", "srt", "vtt", "bat", "ps1", "sh", "sql", "gcode", "url",
];
const MOST: u64 = 64 * 1024; // yazıdan okunan
const WRAP: usize = 128;
const LINES: usize = 900;

#[derive(Clone, PartialEq)]
pub struct Ask {
    pub path: String,
    pub page: u32,
    pub size: (u32, u32), // piksel
}

pub enum Inside {
    Picture(Pixels),
    Lines(Vec<String>),
    Paper(Vec<Part>),
    Model(std::sync::Arc<crate::model::Mesh>),
    Nothing,
}

pub struct Answer {
    pub ask: Ask,
    pub inside: Inside,
    pub pages: u32,
}

pub static ANSWER: Mutex<Option<Answer>> = Mutex::new(None);

pub fn start(target: HWND, message: u32) -> Sender<Ask> {
    let (jobs, inbox) = channel::<Ask>();
    let target = target.0 as isize;
    let _ = std::thread::Builder::new().stack_size(1024 * 1024).spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        while let Ok(ask) = inbox.recv() {
            let ask = inbox.try_iter().last().unwrap_or(ask); // hızlı gezinince yalnız sonuncusu
            let (inside, pages) = look(&ask);
            *ANSWER.lock().unwrap() = Some(Answer { ask, inside, pages });
            unsafe {
                let _ = PostMessageW(Some(HWND(target as _)), message, WPARAM(0), LPARAM(0));
            }
        }
    });
    jobs
}

fn look(a: &Ask) -> (Inside, u32) {
    let end = a.path.rsplit('\\').next().and_then(|n| n.rsplit_once('.')).map_or(String::new(), |n| n.1.to_lowercase());
    let lines = |l: Option<Vec<String>>| l.filter(|l| !l.is_empty()).map(|l| (Inside::Lines(l), 1));
    let found = match end.as_str() {
        _ if std::path::Path::new(&a.path).is_dir() => lines(folder(&a.path)),
        "pdf" => pdf(a).map(|(p, n)| (Inside::Picture(p), n)),
        "3mf" | "stl" => crate::model::load(&a.path).map(|m| (Inside::Model(m), 1)),
        "zip" => lines(File::open(&a.path).ok().and_then(Zip::open).map(|z| z.entries.into_iter().take(LINES).map(|e| e.name.replace('/', "\\")).collect())),
        "docx" | "docm" | "pptx" | "pptm" | "xlsx" | "xlsm" => office::read(&a.path, &end).map(|p| (Inside::Paper(p), 1)),
        "svg" => std::fs::read(&a.path).ok().and_then(|b| image::svg(&decode(&b), a.size)).map(|p| (Inside::Picture(p), 1)),
        // JPEG'i kabuk verir: telefonun yan çektiğini o döndürüyor
        "png" | "webp" | "bmp" | "gif" => image::fit_file(&a.path, a.size).map(|p| (Inside::Picture(p), 1)),
        e if TEXTS.contains(&e) => lines(text(&a.path)),
        _ => None,
    };
    found.unwrap_or_else(|| (shell::thumbnail(&a.path, a.size.0.max(a.size.1) as i32).map_or(Inside::Nothing, Inside::Picture), 1))
}

/// PDF'i ayrı süreç çizer: Windows'un çizicisi ~60 MB alıp geri vermiyor, bozuk dosyada da yalnız o düşer.
fn pdf(a: &Ask) -> Option<(Pixels, u32)> {
    let mut child = Command::new(std::env::current_exe().ok()?);
    child.args(["--pdf", &a.path, &a.page.to_string(), &a.size.0.to_string(), &a.size.1.to_string()]);
    let mut run = child.creation_flags(0x0800_0000).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?; // penceresiz
    let mut out = run.stdout.take()?;
    // Takılıp kalırsa beklemeyelim
    let (send, done) = channel();
    std::thread::spawn(move || {
        let mut b = vec![];
        let _ = out.read_to_end(&mut b);
        let _ = send.send(b);
    });
    let got = done.recv_timeout(Duration::from_secs(10));
    let _ = run.kill();
    let _ = run.wait();
    let mut b = got.ok()?;
    let n = |i: usize| Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?));
    let (w, h, pages) = (n(0)?, n(4)?, n(8)?);
    b.drain(..12);
    (w > 0 && b.len() as u64 == w as u64 * h as u64 * 4).then_some(((b, w, h), pages))
}

/// `--pdf yol sayfa en boy`: sayfayı çizip çıktıya yazar.
pub fn print_page(args: &[String]) {
    let from = args.iter().position(|a| a == "--pdf").map_or(0, |i| i + 1);
    let n = |i: usize| args.get(from + i).and_then(|a| a.parse().ok()).unwrap_or(0);
    let Some(path) = args.get(from) else { return };
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    if let Ok(((pixels, w, h), pages)) = render(&Ask { path: path.clone(), page: n(1), size: (n(2), n(3)) }) {
        let mut out = std::io::stdout().lock();
        let _ = [w, h, pages].iter().try_for_each(|v| out.write_all(&v.to_le_bytes())).and_then(|_| out.write_all(&pixels)).and_then(|_| out.flush());
    }
}

fn render(a: &Ask) -> Result<(Pixels, u32)> {
    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(a.path.as_str()))?.join()?;
    let doc = PdfDocument::LoadFromFileAsync(&file)?.join()?;
    let pages = doc.PageCount()?;
    let page = doc.GetPage(a.page.min(pages.saturating_sub(1)))?;
    let size = page.Size()?;
    // Dik sayfa genişliğe yayılır, aşağısı kaydırılır; yatay sayfa (slayt) tümüyle sığar
    let k = a.size.0 as f32 / size.Width.max(1.0);
    let k = if size.Width > size.Height { k.min(a.size.1 as f32 / size.Height.max(1.0)) } else { k.min(4.0 * a.size.0 as f32 / size.Height.max(1.0)) };
    let options = PdfPageRenderOptions::new()?;
    options.SetDestinationWidth((size.Width * k) as u32)?;
    options.SetDestinationHeight((size.Height * k) as u32)?;
    let memory = InMemoryRandomAccessStream::new()?;
    page.RenderWithOptionsToStreamAsync(&memory, &options)?.join()?;
    memory.Seek(0)?;
    let stream: IStream = unsafe { CreateStreamOverRandomAccessStream(&memory)? };
    Ok((image::whole(&stream)?, pages))
}

fn folder(path: &str) -> Option<Vec<String>> {
    let mut all: Vec<(bool, String)> = std::fs::read_dir(path)
        .ok()?
        .flatten()
        .take(LINES)
        .map(|e| (!e.file_type().is_ok_and(|t| t.is_dir()), e.file_name().to_string_lossy().into_owned()))
        .collect();
    all.sort_by_key(|(file, name)| (*file, name.to_lowercase()));
    Some(all.into_iter().map(|(file, name)| if file { name } else { format!("{name}\\") }).collect())
}

fn text(path: &str) -> Option<Vec<String>> {
    let mut bytes = vec![];
    File::open(path).ok()?.take(MOST).read_to_end(&mut bytes).ok()?;
    let mut out = vec![];
    for line in decode(&bytes).lines() {
        let line = line.replace('\t', "    ");
        out.extend(wrap(&line));
        if out.len() >= LINES {
            break;
        }
    }
    Some(out)
}

/// UTF-8, UTF-16 ya da eski Türkçe Windows yazısı.
fn decode(b: &[u8]) -> String {
    if let Some(rest) = b.strip_prefix(&[0xFF, 0xFE]) {
        return String::from_utf16_lossy(&rest.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>());
    }
    let b = b.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(b);
    match std::str::from_utf8(b) {
        Ok(s) => s.into(),
        Err(e) if e.error_len().is_none() => String::from_utf8_lossy(&b[..e.valid_up_to()]).into(), // son harf yarım okunmuş
        Err(_) => b
            .iter()
            .map(|c| match c {
                0xD0 => 'Ğ',
                0xDD => 'İ',
                0xDE => 'Ş',
                0xF0 => 'ğ',
                0xFD => 'ı',
                0xFE => 'ş',
                c => *c as char,
            })
            .collect(),
    }
}

/// Uzun satırı kelime arasından böler.
fn wrap(line: &str) -> Vec<String> {
    let mut out = vec![];
    let mut rest: Vec<char> = line.chars().collect();
    while rest.len() > WRAP && out.len() < LINES {
        let cut = rest[..WRAP].iter().rposition(|c| *c == ' ').filter(|c| *c > WRAP / 2).map_or(WRAP, |c| c + 1);
        out.push(rest.drain(..cut).collect());
    }
    out.push(rest.into_iter().collect());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_kinds() {
        assert_eq!(decode("ışık".as_bytes()), "ışık");
        assert_eq!(decode(&[0xFD, 0xFE, 0xFD, b'k']), "ışık");
        assert_eq!(decode(&[0xFF, 0xFE, b'a', 0, 0x31, 1]), "aı");
        assert_eq!(decode(&"aş".as_bytes()[..2]), "a");
        let long = "kelime ".repeat(50);
        let parts = wrap(&long);
        assert!(parts.len() > 2 && parts.iter().all(|p| p.chars().count() <= WRAP) && parts.concat() == long);
        assert_eq!(wrap(""), [""]);
    }
}
