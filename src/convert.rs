//! Raftaki dosyaları dönüştürür: resim, video, ses, belge, zip. Asıl dosyaya hiç dokunmaz, yanına yenisini koyar.
//! İş ayrı ve düşük öncelikli süreçtedir; iptal edilince ya da adalar kapanınca bütün alt süreçleriyle biter.
use crate::image;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::{MoveFileExW, MOVE_FILE_FLAGS};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::System::JobObjects::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

const HIDDEN: u32 = 0x0800_0000; // penceresiz
const IMAGES: &[&str] = &["jpg", "jpeg", "jfif", "png", "webp", "bmp", "tif", "tiff", "heic", "heif", "avif"];
const VIDEOS: &[&str] = &["mp4", "mkv", "mov", "avi", "webm", "wmv", "m4v", "flv", "mpg", "mpeg", "ts", "3gp"];
const SOUNDS: &[&str] = &["mp3", "wav", "flac", "m4a", "ogg", "opus", "wma", "aac", "aiff"];
const PAPERS: &[&str] = &["doc", "docx", "rtf", "odt", "xls", "xlsx", "ods", "ppt", "pptx", "odp"];

fn end_of(path: &str) -> String {
    Path::new(path).extension().map_or(String::new(), |e| e.to_string_lossy().to_lowercase())
}

/// Bu iş bu dosyaya uyar mı?
fn fits(id: &str, path: &str) -> bool {
    let end = end_of(path);
    let is = |l: &[&str]| l.contains(&end.as_str());
    match id {
        "zip" => true,
        _ if Path::new(path).is_dir() => false,
        "jpg" => is(IMAGES) && !["jpg", "jpeg", "jfif"].contains(&end.as_str()),
        "png" | "webp" => is(IMAGES) && end != id,
        "kucult" | "tekpdf" => is(IMAGES),
        "video" | "gif" => is(VIDEOS),
        "mp3" | "wav" => (is(VIDEOS) && id == "mp3") || (is(SOUNDS) && end != id),
        "belge" => is(PAPERS),
        _ => false,
    }
}

/// (kimlik, simge, yazı, kaç dosyaya uyar)
pub fn choices(paths: &[String]) -> Vec<(&'static str, &'static str, &'static str, usize)> {
    let tool = ffmpeg().is_some();
    [
        ("kucult", "\u{E740}", "Resmi küçült", false),
        ("jpg", "\u{EB9F}", "JPG yap", false),
        ("png", "\u{EB9F}", "PNG yap", false),
        ("webp", "\u{EB9F}", "WebP yap", true),
        ("tekpdf", "\u{EA90}", "Tek PDF'te topla", false),
        ("video", "\u{E714}", "Videoyu küçült", true),
        ("gif", "\u{E8B2}", "GIF yap (ilk 15 sn)", true),
        ("mp3", "\u{E8D6}", "MP3 yap", true),
        ("wav", "\u{E8D6}", "WAV yap", true),
        ("belge", "\u{EA90}", "PDF yap", false),
        ("zip", "\u{E7B8}", "Zip'le", false),
    ]
    .into_iter()
    .filter(|c| tool || !c.3)
    .map(|(id, glyph, text, _)| (id, glyph, text, paths.iter().filter(|p| fits(id, p)).count()))
    .filter(|c| c.3 > 0)
    .collect()
}

fn ffmpeg() -> Option<PathBuf> {
    let all = std::env::var_os("PATH")?;
    std::env::split_paths(&all).map(|d| d.join("ffmpeg.exe")).find(|p| p.is_absolute() && p.is_file())
}

// ---- Bizim taraf ----

#[derive(Default, Clone)]
pub struct State {
    run: u32,
    pub part: f32,
    pub made: Vec<String>,
    pub fails: Vec<String>,
    pub done: bool,
    half: String, // yarım kalan geçici dosya
}

static STATE: Mutex<State> = Mutex::new(State { run: 0, part: 0.0, made: vec![], fails: vec![], done: false, half: String::new() });
static RUNS: AtomicU32 = AtomicU32::new(0);

pub fn state() -> State {
    STATE.lock().unwrap().clone()
}

/// Bırakılınca iş biter: süreç ve başlattıkları kapanır.
pub struct Work {
    group: HANDLE,
}

impl Drop for Work {
    fn drop(&mut self) {
        let mut s = STATE.lock().unwrap();
        s.run = 0;
        let half = std::mem::take(&mut s.half);
        drop(s);
        unsafe {
            let _ = TerminateJobObject(self.group, 1);
            let _ = CloseHandle(self.group);
        }
        if !half.is_empty() {
            std::thread::spawn(move || {
                // Kapanan süreç dosyayı bırakana kadar biraz bekler; yalnız bizim geçici dosyamız
                (0..20).any(|_| {
                    std::thread::sleep(Duration::from_millis(100));
                    !Path::new(&half).exists() || std::fs::remove_file(&half).is_ok()
                })
            });
        }
    }
}

pub fn start(id: &str, paths: &[String], target: HWND, message: u32) -> Option<Work> {
    let files: Vec<&str> = paths.iter().filter(|p| fits(id, p)).map(String::as_str).collect();
    let group = unsafe {
        let group = CreateJobObjectW(None, None).ok()?;
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let _ = SetInformationJobObject(group, JobObjectExtendedLimitInformation, &limits as *const _ as _, size_of_val(&limits) as u32);
        group
    };
    let run = RUNS.fetch_add(1, Relaxed) + 1;
    *STATE.lock().unwrap() = State { run, ..Default::default() };
    let work = Work { group };
    let mut child = Command::new(std::env::current_exe().ok()?)
        .arg("--donustur")
        .creation_flags(HIDDEN)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    unsafe {
        if AssignProcessToJobObject(group, HANDLE(child.as_raw_handle())).is_err() {
            let _ = child.kill();
            return None;
        }
    }
    let (mut pipe, out) = (child.stdin.take()?, child.stdout.take()?);
    let ask = format!("{id}\n{}", files.join("\n"));
    let target = target.0 as isize;
    std::thread::Builder::new()
        .stack_size(128 * 1024)
        .spawn(move || {
            let _ = pipe.write_all(ask.as_bytes());
            drop(pipe); // iş listesi bitti, başlasın
            let tell = |change: &mut dyn FnMut(&mut State)| {
                let mut s = STATE.lock().unwrap();
                if s.run == run {
                    change(&mut s);
                    unsafe {
                        let _ = PostMessageW(Some(HWND(target as _)), message, WPARAM(0), LPARAM(0));
                    }
                }
            };
            for line in BufReader::new(out).lines().map_while(std::result::Result::ok) {
                let Some((what, rest)) = line.split_once(' ') else { continue };
                tell(&mut |s| match what {
                    "p" => s.part = rest.parse().unwrap_or(s.part),
                    "g" => s.half = rest.into(),
                    "o" => {
                        s.half.clear();
                        s.made.push(rest.into());
                    }
                    "x" => {
                        s.half.clear();
                        s.fails.push(rest.into());
                    }
                    _ => {}
                });
            }
            let _ = child.wait();
            tell(&mut |s| {
                s.done = true;
                if s.made.is_empty() && s.fails.is_empty() {
                    s.fails.push("İş yarıda kaldı.".into());
                }
            });
        })
        .ok()?;
    Some(work)
}

// ---- Çalışan süreç ----

type Done<T> = std::result::Result<T, String>;

fn say(what: &str, text: &str) {
    let mut out = std::io::stdout().lock();
    if writeln!(out, "{what} {text}").and_then(|_| out.flush()).is_err() {
        std::process::exit(0);
    }
}

/// `--donustur`: ilk satır iş, sonrakiler dosyalar.
pub fn run() {
    let mut ask = String::new();
    let _ = std::io::stdin().read_to_string(&mut ask);
    let mut lines = ask.lines();
    let id = lines.next().unwrap_or("").to_string();
    let files: Vec<String> = lines.map(String::from).collect();
    if files.is_empty() {
        return;
    }
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let _ = SetPriorityClass(GetCurrentProcess(), BELOW_NORMAL_PRIORITY_CLASS);
    }
    if id == "zip" || id == "tekpdf" {
        let one = if id == "zip" { zip(&files) } else { one_pdf(&files) };
        return match one {
            Ok(p) => say("o", &p),
            Err(e) => say("x", &e),
        };
    }
    let count = files.len() as f32;
    for (n, f) in files.iter().enumerate() {
        say("p", &format!("{:.3}", n as f32 / count));
        let part = |p: f32| say("p", &format!("{:.3}", (n as f32 + p.clamp(0.0, 1.0)) / count));
        let name = f.rsplit('\\').next().unwrap_or(f);
        match one(&id, f, &part) {
            Ok(p) => say("o", &p),
            Err(e) => say("x", &format!("{name}: {e}")),
        }
    }
}

/// Aynı klasörde geçici bir dosya; yazılamıyorsa İndirilenler'de.
struct Draft {
    temp: PathBuf,
    want: PathBuf,
}

impl Draft {
    fn new(source: &str, stem: &str, end: &str) -> Done<Draft> {
        let own = Path::new(source).parent().map(Path::to_path_buf);
        let other = crate::files::folder().map(PathBuf::from);
        for dir in own.into_iter().chain(other) {
            if let Ok((temp, _)) = crate::security::reserve(&dir,end) {
                say("g", &temp.to_string_lossy());
                return Ok(Draft { temp, want: dir.join(format!("{stem}.{end}")) });
            }
        }
        Err("yazacak yer yok".into())
    }

    /// Var olan hiçbir dosyanın üstüne yazmaz.
    fn keep(self) -> Done<String> {
        let (stem, end) = (self.want.file_stem().unwrap_or_default().to_string_lossy().into_owned(), end_of(&self.want.to_string_lossy()));
        for n in 1..1000 {
            let to = if n == 1 { self.want.clone() } else { self.want.with_file_name(format!("{stem} ({n}).{end}")) };
            let moved = unsafe { MoveFileExW(&HSTRING::from(self.temp.as_path()), &HSTRING::from(to.as_path()), MOVE_FILE_FLAGS(0)) };
            if moved.is_ok() {
                return Ok(to.to_string_lossy().into());
            }
            if !to.exists() {
                break;
            }
        }
        Err("kaydedilemedi".into())
    }
}

impl Drop for Draft {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.temp); // taşındıysa zaten yok
    }
}

fn size(p: &Path) -> u64 {
    std::fs::metadata(p).map_or(0, |m| m.len())
}

fn one(id: &str, source: &str, part: &dyn Fn(f32)) -> Done<String> {
    let stem = Path::new(source).file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let bad = |_: Error| "bu dosya okunamadı".to_string();
    match id {
        "jpg" | "png" => {
            let d = Draft::new(source, &stem, id)?;
            image::save(source, &d.temp, id == "png", None, 0.92).map_err(bad)?;
            d.keep()
        }
        "kucult" => {
            let clear = end_of(source) == "png" && image::has_holes(source); // saydamlık kaybolmasın
            let d = Draft::new(source, &format!("{stem} (küçük)"), if clear { "png" } else { "jpg" })?;
            image::save(source, &d.temp, clear, Some(1920), 0.8).map_err(bad)?;
            if size(&d.temp) >= size(Path::new(source)) {
                return Err("zaten küçük".into());
            }
            d.keep()
        }
        "webp" => {
            let scratch=crate::security::Scratch::new("png").map_err(|_|"ara dosya açılamadı")?;
            let middle=&scratch.0;
            image::save(source, &middle, true, None, 1.0).map_err(bad)?;
            let d = Draft::new(source, &stem, "webp")?;
            let made = film(&middle.to_string_lossy(), &["-c:v", "libwebp", "-quality", "85"], &d.temp, part);
            made?;
            d.keep()
        }
        "video" => {
            let d = Draft::new(source, &format!("{stem} (küçük)"), "mp4")?;
            let common = |codec: &[&'static str]| -> Vec<&'static str> {
                let mut a = vec!["-map", "0:v:0", "-map", "0:a:0?", "-vf", "scale='min(1920,iw)':'min(1920,ih)':force_original_aspect_ratio=decrease:force_divisible_by=2"];
                a.extend(codec);
                a.extend(["-pix_fmt", "yuv420p", "-c:a", "aac", "-b:a", "128k", "-movflags", "+faststart"]);
                a
            };
            // Önce ekran kartı; olmazsa işlemci
            if film(source, &common(&["-c:v", "h264_nvenc", "-preset", "p5", "-cq", "29", "-b:v", "0"]), &d.temp, part).is_err() {
                film(source, &common(&["-c:v", "libx264", "-preset", "medium", "-crf", "26"]), &d.temp, part)?;
            }
            if size(&d.temp) >= size(Path::new(source)) {
                return Err("zaten küçük".into());
            }
            d.keep()
        }
        "gif" => {
            let d = Draft::new(source, &stem, "gif")?;
            let look = "fps=12,scale='min(480,iw)':-2:flags=lanczos,split[a][b];[a]palettegen[p];[b][p]paletteuse";
            film(source, &["-t", "15", "-an", "-vf", look], &d.temp, part)?;
            d.keep()
        }
        "mp3" | "wav" => {
            let d = Draft::new(source, &stem, id)?;
            film(source, if id == "mp3" { &["-vn", "-c:a", "libmp3lame", "-q:a", "2"] } else { &["-vn"] }, &d.temp, part)?;
            d.keep()
        }
        "belge" => {
            let d = Draft::new(source, &stem, "pdf")?;
            office(source, &d.temp)?;
            d.keep()
        }
        _ => Err("bilinmeyen iş".into()),
    }
}

/// ffmpeg'i çalıştırır, ilerlemeyi okur. Yalnız diskteki dosyayı açabilir, internete çıkamaz.
fn film(source: &str, args: &[&str], out: &Path, part: &dyn Fn(f32)) -> Done<()> {
    let tool = ffmpeg().ok_or("ffmpeg bulunamadı")?;
    let mut run = Command::new(tool)
        .args(["-hide_banner", "-nostdin", "-y", "-nostats", "-progress", "pipe:1", "-protocol_whitelist", "file,pipe", "-i", source])
        .args(args)
        .arg(out)
        .creation_flags(HIDDEN)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| "ffmpeg açılmadı")?;
    let (news, errors) = (run.stdout.take().ok_or("ffmpeg")?, run.stderr.take().ok_or("ffmpeg")?);
    let length = Arc::new(AtomicU64::new(0)); // mikrosaniye
    let found = length.clone();
    let reader = std::thread::spawn(move || {
        for line in BufReader::new(errors).split(b'\n').map_while(std::result::Result::ok) {
            let line = String::from_utf8_lossy(&line);
            if let Some(t) = line.trim_start().strip_prefix("Duration: ").and_then(|t| t.split(',').next()) {
                let s = t.split(':').try_fold(0.0, |s, n| n.trim().parse::<f64>().ok().map(|n| s * 60.0 + n));
                found.store((s.unwrap_or(0.0) * 1e6) as u64, Relaxed);
            }
        }
    });
    let mut told = Instant::now();
    for line in BufReader::new(news).lines().map_while(std::result::Result::ok) {
        let all = length.load(Relaxed);
        if let (Some(t), true) = (line.strip_prefix("out_time_us=").and_then(|t| t.parse::<u64>().ok()), all > 0) {
            if told.elapsed() > Duration::from_millis(150) {
                told = Instant::now();
                part(t as f32 / all as f32);
            }
        }
    }
    let ok = run.wait().is_ok_and(|s| s.success());
    let _ = reader.join();
    if ok && size(out) > 0 { Ok(()) } else { Err("dönüştürülemedi".into()) }
}

fn script(text: &str, source: &str, out: &Path, wait: u64) -> Done<()> {
    let dir=crate::security::system_dir().ok_or("Windows sistem klasörü bulunamadı")?;
    let mut run = Command::new(dir.join(r"WindowsPowerShell\v1.0\powershell.exe"))
        .current_dir(&dir)
        .args(["-NoProfile", "-NonInteractive", "-Command", text])
        .env("SRC", source)
        .env("OUT", out)
        .creation_flags(HIDDEN)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "başlatılamadı")?;
    let begin = Instant::now();
    loop {
        match run.try_wait() {
            Ok(Some(s)) if s.success() && size(out) > 0 => return Ok(()),
            Ok(None) if begin.elapsed().as_secs() < wait => std::thread::sleep(Duration::from_millis(100)),
            _ => {
                let _ = run.kill();
                return Err("dönüştürülemedi".into());
            }
        }
    }
}

/// Kurulu Office ile PDF. Makrolar kapalı; şifreli dosya sormadan geçilir. Office zaten açıksa kapatılmaz.
fn office(source: &str, out: &Path) -> Done<()> {
    let text = match end_of(source).as_str() {
        "xls" | "xlsx" | "ods" => {
            "$a=New-Object -ComObject Excel.Application;$a.DisplayAlerts=$false;$a.AutomationSecurity=3;\
             try{$b=$a.Workbooks.Open($env:SRC,0,$true,5,'x');$b.ExportAsFixedFormat(0,$env:OUT);$b.Close($false)}\
             finally{if($a.Workbooks.Count -eq 0){$a.Quit()}}"
        }
        "ppt" | "pptx" | "odp" => {
            "$a=New-Object -ComObject PowerPoint.Application;$old=$a.AutomationSecurity;$a.AutomationSecurity=3;\
             try{$b=$a.Presentations.Open($env:SRC,-1,0,0);$b.SaveAs($env:OUT,32);$b.Close()}\
             finally{$a.AutomationSecurity=$old;if($a.Presentations.Count -eq 0){$a.Quit()}}"
        }
        _ => {
            "$a=New-Object -ComObject Word.Application;$a.DisplayAlerts=0;$a.AutomationSecurity=3;\
             try{$b=$a.Documents.Open($env:SRC,$false,$true,$false,'x');$b.SaveAs2($env:OUT,17);$b.Close(0)}\
             finally{if($a.Documents.Count -eq 0){$a.Quit()}}"
        }
    };
    script(&format!("$ErrorActionPreference='Stop';{text}"), source, out, 120)
}

fn zip(files: &[String]) -> Done<String> {
    let first = &files[0];
    let stem = match files {
        [one] => Path::new(one).file_stem().unwrap_or_default().to_string_lossy().into_owned(),
        _ => "Raf".into(),
    };
    let all = files.join("|"); // dosya adında olamayan harf
    if all.encode_utf16().count() > 30_000 {
        return Err("çok fazla dosya var; birkaç seferde dene".into());
    }
    let d = Draft::new(first, &stem, "zip")?;
    let _ = std::fs::remove_file(&d.temp); // kendisi oluşturacak
    let text = "$ErrorActionPreference='Stop';Add-Type -A System.IO.Compression,System.IO.Compression.FileSystem;\
        $z=[IO.Compression.ZipFile]::Open($env:OUT,'Create');$seen=@{};\
        function Add($f,$n){[void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile($z,$f,$n.Replace('\\','/'),'Optimal')}\
        try{foreach($p in $env:SRC.Split('|')){$i=Get-Item -LiteralPath $p -Force;$n=$i.Name;$k=2;\
        while($seen[$n]){$n=$i.BaseName+' ('+$k+')'+$i.Extension;$k++};$seen[$n]=1;\
        if($i.Attributes -band [IO.FileAttributes]::ReparsePoint){throw 'Bağlantı arşivlenemez'};\
        if($i.PSIsContainer){$r=$i.FullName.TrimEnd('\\');$dirs=New-Object System.Collections.Stack;$dirs.Push($i.FullName);\
        while($dirs.Count){$dir=$dirs.Pop();foreach($f in [IO.Directory]::EnumerateFileSystemEntries($dir)){\
        $attr=[IO.File]::GetAttributes($f);if(($attr -band [IO.FileAttributes]::ReparsePoint) -or ($f -eq $env:OUT)){continue};\
        if($attr -band [IO.FileAttributes]::Directory){$dirs.Push($f)}else{Add $f ($n+$f.Substring($r.Length))}}}}\
        else{Add $i.FullName $n}}}finally{$z.Dispose()}";
    script(text, &all, &d.temp, 3600)?;
    d.keep()
}

/// Her resim bir sayfa; resimler JPEG olarak içine konur.
fn one_pdf(files: &[String]) -> Done<String> {
    let stem = Path::new(&files[0]).file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let d = Draft::new(&files[0], &stem, "pdf")?;
    let scratch=crate::security::Scratch::new("jpg").map_err(|_|"ara dosya açılamadı")?;
    let middle=&scratch.0;
    let mut pages = vec![];
    for (n, f) in files.iter().enumerate() {
        say("p", &format!("{:.3}", n as f32 / files.len() as f32));
        let made = image::save(f, &middle, false, Some(3508), 0.88);
        let read = made.ok().and_then(|s| Some((std::fs::read(&middle).ok()?, s)));
        let (b, (w, h)) = read.ok_or_else(|| format!("{}: okunamadı", f.rsplit('\\').next().unwrap_or(f)))?;
        pages.push((b, w, h));
    }
    std::fs::write(&d.temp, pdf(&pages)).map_err(|_| "yazılamadı")?;
    d.keep()
}

fn pdf(pages: &[(Vec<u8>, u32, u32)]) -> Vec<u8> {
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut places = vec![];
    let mut add = |out: &mut Vec<u8>, parts: &[&[u8]]| {
        places.push(out.len());
        out.extend(format!("{} 0 obj\n", places.len()).bytes());
        parts.iter().for_each(|p| out.extend_from_slice(p));
        out.extend_from_slice(b"\nendobj\n");
    };
    let kids: Vec<String> = (0..pages.len()).map(|n| format!("{} 0 R", 3 + n * 3)).collect();
    add(&mut out, &[b"<</Type/Catalog/Pages 2 0 R>>"]);
    add(&mut out, &[format!("<</Type/Pages/Count {}/Kids[{}]>>", pages.len(), kids.join(" ")).as_bytes()]);
    for (n, (b, w, h)) in pages.iter().enumerate() {
        let k = 842.0 / *w.max(h) as f32; // uzun kenar A4 boyu
        let (pw, ph, me) = (*w as f32 * k, *h as f32 * k, 3 + n * 3);
        let page = format!("<</Type/Page/Parent 2 0 R/MediaBox[0 0 {pw:.2} {ph:.2}]/Contents {} 0 R/Resources<</XObject<</I {} 0 R>>>>>>", me + 1, me + 2);
        let draw = format!("q {pw:.2} 0 0 {ph:.2} 0 0 cm /I Do Q");
        add(&mut out, &[page.as_bytes()]);
        add(&mut out, &[format!("<</Length {}>>stream\n{draw}\nendstream", draw.len()).as_bytes()]);
        let head = format!("<</Type/XObject/Subtype/Image/Width {w}/Height {h}/ColorSpace/DeviceRGB/BitsPerComponent 8/Filter/DCTDecode/Length {}>>stream\n", b.len());
        add(&mut out, &[head.as_bytes(), b, b"\nendstream"]);
    }
    let table = out.len();
    out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", places.len() + 1).bytes());
    places.iter().for_each(|p| out.extend(format!("{p:010} 00000 n \n").bytes()));
    out.extend(format!("trailer<</Size {}/Root 1 0 R>>\nstartxref\n{table}\n%%EOF", places.len() + 1).bytes());
    out
}
