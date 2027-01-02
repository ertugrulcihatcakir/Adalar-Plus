//! Telefonla dosya alışverişi: karekodu okutan telefon ya seçtiği dosyaları seçilen klasöre gönderir
//! ya da raftan seçilmiş dosyaları indirir. İkisi ayrı kapıdır; biri açıkken öbürü olmaz.
//! Kapı yalnız pencere açıkken, yalnız ev ağına, her açılışta değişen gizli adresle açılır. Verirken yalnız
//! baştan söylenen dosyalar sıra numarasıyla istenebilir; klasör gezme, silme ve çalıştırma diye bir istek yoktur. Dinleyen ayrı süreçtir, bozuk istek adaları etkilemez.
use crate::find::size_text;
use crate::gfx::*;
use crate::theme::*;
use crate::views::*;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, TcpListener, TcpStream, UdpSocket};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;
use windows::Win32::Security::Cryptography::{BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG};
use windows::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, MoveFileExW, MOVE_FILE_FLAGS};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

#[derive(Default, Clone)]
struct State {
    run: u32,
    fingerprint:String,
    address: String,
    name: String, // şu an gelen
    part: f32,
    busy: bool,
    fresh: Vec<String>, // haber verilmemiş gelenler
    count: usize,
    failed: String,
}

static STATE: Mutex<State> =
    Mutex::new(State { run: 0, fingerprint:String::new(), address: String::new(), name: String::new(), part: 0.0, busy: false, fresh: vec![], count: 0, failed: String::new() });
static RUNS: AtomicU32 = AtomicU32::new(0);

const WIDTH: f32 = 312.0;
const CODE: f32 = 234.0;

pub fn progress()->Option<u8>{
    let s=STATE.lock().ok()?;
    s.busy.then(||(s.part*100.).round().clamp(0.,100.) as u8)
}

pub struct Phone {
    pub folder:String,
    door: Option<ChildStdin>, // bırakılınca dinleyen süreç kapanır
    seen: Instant,
    code: Option<(String, ID2D1Bitmap)>,
    hover: bool,
    send: Vec<String>, // telefona verilenler; boşsa telefondan alınıyor
}

impl Phone {
    pub fn new() -> Phone {
        Phone { folder:String::new(), door: None, seen: Instant::now(), code: None, hover: false, send: vec![] }
    }

    /// `send` boşsa telefondan alır, doluysa o dosyaları telefona verir.
    pub fn open(&mut self, target: HWND, message: u32, send: Vec<String>) {
        self.folder=folder_label();
        if self.send != send {
            self.stop();
            self.send = send;
        }
        self.seen = Instant::now();
        self.hover = false;
        if self.door.is_none() {
            self.door = start(target, message, &self.send);
            if self.door.is_none() {
                STATE.lock().unwrap().failed = "Açılamadı, bir daha dene.".into();
            }
        }
    }

    /// Pencere kapanınca boşta kalan bağlantıyı kısa sürede sonlandır.
    pub fn rest(&mut self, shown: bool) {
        if shown || STATE.lock().unwrap().busy {
            self.seen = Instant::now();
        } else if self.door.is_some() && self.seen.elapsed().as_secs() >= 15 {
            self.stop();
        }
    }

    fn stop(&mut self) {
        self.door = None;
        self.code = None;
        *STATE.lock().unwrap() = State::default();
    }

    /// Yeni gelen dosyalar; dinleyen süreç kapandıysa toparlanır.
    pub fn receive(&mut self) -> Vec<String> {
        let mut s = STATE.lock().unwrap();
        if s.run == 0 && self.door.is_some() {
            self.door = None;
        }
        std::mem::take(&mut s.fresh)
    }

    fn button(&self) -> D2D_RECT_F {
        rect(16.0, self.size().1 - 46.0, WIDTH - 32.0, 32.0)
    }
}

impl View for Phone {
    fn size(&self) -> (f32, f32) {
        (WIDTH, if self.send.is_empty(){454.0}else{420.0})
    }
    fn moved(&mut self, _: f32, y: f32) -> bool {
        let now = y >= self.button().top;
        std::mem::replace(&mut self.hover, now) != now
    }
    fn left(&mut self) -> bool {
        std::mem::take(&mut self.hover)
    }
    fn click(&mut self, _: f32, y: f32) -> Option<Act> {
        if self.send.is_empty() && (366.0..401.0).contains(&y) {
            return Some(Act::PhoneFolder);
        }
        (y >= self.button().top).then(|| {
            let sent = !self.send.is_empty();
            self.stop();
            if sent { Act::Shelf } else { custom_folder().map(Act::Explorer).unwrap_or(Act::Files) }
        })
    }
    fn paint(&mut self, g: &Gfx) {
        let p = pal();
        let (w, h) = self.size();
        let s = STATE.lock().unwrap().clone();
        g.panel(rect(0.0, 0.0, w, h), 20.0);
        let send = !self.send.is_empty();
        g.text(if send { "Telefona gönder" } else { "Telefondan al" }, &g.value, rect(18.0, 10.0, w - 36.0, 28.0), p.text);
        let frame = rect((w - CODE) / 2.0, 46.0, CODE, CODE);
        g.fill(frame, 16.0, Color(1.0, 1.0, 1.0, 1.0));
        if self.code.as_ref().is_none_or(|c| c.0 != s.address) {
            self.code = crate::qr::picture(&s.address, 6).filter(|_| !s.address.is_empty()).and_then(|(b, w, h)| Some((s.address.clone(), g.bitmap(&b, w, h)?)));
        }
        if let Some((_, b)) = &self.code {
            g.image(b, rect(frame.left + 6.0, frame.top + 6.0, CODE - 12.0, CODE - 12.0), 1.0);
        }
        let line = |y: f32, t: &str, c: Color| g.text(t, &g.middle, rect(14.0, y, w - 28.0, 20.0), c);
        if !s.failed.is_empty() {
            line(290.0, &s.failed, p.bad);
        } else if s.busy {
            line(290.0, &s.name, p.text);
        } else if send && s.count > 0 {
            line(290.0, &format!("{} dosyanın {} tanesi gitti.", self.send.len(), s.count), p.text);
        } else if s.count > 0 {
            line(290.0, &format!("{} dosya kaydedildi.", s.count), p.text);
        } else if send {
            line(290.0, &format!("{} dosya hazır, kamerayla okut", self.send.len()), p.text);
        } else {
            line(290.0, "Telefonun kamerasıyla okut", p.text);
        }
        if s.busy {
            let bar = rect(40.0, 322.0, w - 80.0, 5.0);
            g.fill(bar, 2.5, p.text.alpha(0.12));
            g.fill(rect(bar.left, bar.top, (bar.right - bar.left) * s.part.clamp(0.02, 1.0), 5.0), 2.5, p.accent);
        } else {
            line(311.0, "HTTPS · SHA-256 değerini doğrula", p.faint);
        }
        if s.fingerprint.len()==64 && s.fingerprint.is_ascii(){
            for (i,part) in s.fingerprint.as_bytes().chunks(32).enumerate(){
                g.text(std::str::from_utf8(part).unwrap_or(""),&g.tiny,rect(6.,332.+i as f32*15.,w-12.,15.),p.faint);
            }
        }
        if !send {
            g.fill(rect(16.,366.,WIDTH-32.,34.),10.,p.text.alpha(0.08));
            g.text(&self.folder,&g.label,rect(26.,366.,185.,34.),p.text);
            g.text("Değiştir",&g.middle,rect(216.,366.,76.,34.),p.accent);
        }
        let b = self.button();
        g.fill(b, 11.0, p.accent.alpha(if self.hover { 0.26 } else { 0.12 }));
        g.text(if s.busy { "Yarıda kes" } else if send { "Bitir" } else { "Bitir ve klasörü aç" }, &g.middle, b, p.text);
    }
}

fn start(target: HWND, message: u32, send: &[String]) -> Option<ChildStdin> {
    let run = RUNS.fetch_add(1, Relaxed) + 1;
    *STATE.lock().unwrap() = State { run, ..Default::default() };
    let mut child = Command::new(std::env::current_exe().ok()?)
        .arg("--telefon")
        .creation_flags(0x0800_0000)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let (mut door, out) = (child.stdin.take()?, child.stdout.take()?);
    // Boş satır listenin bittiğini söyler; boru açık kaldıkça kapı da açık
    let list: String = send.iter().map(|p| format!("{p}\n")).collect();
    door.write_all(format!("{list}\n").as_bytes()).ok()?;
    let target = target.0 as isize;
    let _ = std::thread::Builder::new().stack_size(128 * 1024).spawn(move || {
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
                "f"=>s.fingerprint=rest.into(),
                "a" => s.address = rest.into(),
                "b" => (s.name, s.part, s.busy) = (rest.into(), 0.0, true),
                "p" => s.part = rest.parse().unwrap_or(0.0),
                "o" => {
                    s.busy = false;
                    s.count += 1;
                    s.fresh.push(rest.into());
                }
                // Aynı anda birkaç dosya inebilir: ad ve oran birlikte gelir
                "i" => {
                    let (part, name) = rest.split_once(' ').unwrap_or(("0", rest));
                    (s.name, s.part, s.busy) = (name.into(), part.parse().unwrap_or(0.0), true);
                }
                "s" => (s.count, s.busy) = (rest.parse().unwrap_or(s.count), false),
                "k" => s.busy = false,
                "x" => s.failed = rest.into(),
                _ => {}
            });
        }
        let _ = child.wait();
        tell(&mut |s| {
            (s.run, s.busy, s.address) = (0, false, String::new());
            if s.failed.is_empty() {
                s.failed = "Bağlantı kapandı.".into();
            }
        });
    });
    Some(door)
}

// ---- Dinleyen süreç ----

const PAGE: &str = include_str!("telefon.html");
static HALVES: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new()); // yarım dosyalar; kapanırken silinir
static GUESTS: AtomicUsize = AtomicUsize::new(0);

fn say(what: &str, text: &str) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{what} {text}").and_then(|_| out.flush());
}

fn leave() -> ! {
    for p in HALVES.lock().unwrap().iter() {
        let _ = std::fs::remove_file(p);
    }
    std::process::exit(0)
}

/// Yönlendiricinin olduğu ağdaki adresimiz. Hiçbir şey gönderilmez, yalnız Windows'a hangi yolu seçeceği sorulur.
fn own_address() -> Option<Ipv4Addr> {
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("10.255.255.255:1").ok()?;
    match s.local_addr().ok()?.ip() {
        IpAddr::V4(a) if a.is_private() => Some(a),
        _ => None,
    }
}

/// `--telefon`: sınamada ADA_DENEME varsa yalnız bu bilgisayardan erişilir.
type Secure=rustls::StreamOwned<rustls::ServerConnection,TcpStream>;
fn config(ip:Ipv4Addr)->Option<(std::sync::Arc<rustls::ServerConfig>,String,rustls::pki_types::CertificateDer<'static>)>{
    let pair=rcgen::generate_simple_self_signed(vec![ip.to_string()]).ok()?;
    let der=pair.cert.der().clone();
    let fingerprint=ring::digest::digest(&ring::digest::SHA256,der.as_ref()).as_ref().iter().map(|v|format!("{v:02X}")).collect();
    let key=rustls::pki_types::PrivatePkcs8KeyDer::from(pair.signing_key.serialize_der());
    let server=rustls::ServerConfig::builder_with_provider(rustls::crypto::ring::default_provider().into()).with_safe_default_protocol_versions().ok()?.with_no_client_auth().with_single_cert(vec![der.clone()],key.into()).ok()?;
    Some((std::sync::Arc::new(server),fingerprint,der))
}
pub fn serve() {
    let test = std::env::var_os("ADA_DENEME").is_some();
    let mut send = vec![];
    for line in std::io::stdin().lines().map_while(std::result::Result::ok) {
        if line.is_empty() {
            break;
        }
        send.push(line);
    }
    let send: &'static [String] = send.leak();
    std::thread::spawn(|| {
        let _ = std::io::stdin().read_to_end(&mut vec![]);
        leave() // adalar bıraktı ya da kapandı
    });
    let own = if test { Some(Ipv4Addr::LOCALHOST) } else { own_address() };
    let mut random = [0u8; 16];
    let safe = unsafe { BCryptGenRandom(None, &mut random, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.is_ok();
    let (Some(own), true) = (own, safe) else { return say("x", "Ev ağına bağlı değilsin.") };
    let Ok(door) = TcpListener::bind((own, 0)) else { return say("x", "Bağlantı açılamadı.") };
    let Ok(port) = door.local_addr().map(|a| a.port()) else { return };
    let key: String = random.iter().map(|b| format!("{b:02x}")).collect();
    let Some((tls,fp,_))=config(own) else{return say("x","TLS başlatılamadı")};
    say("f",&fp);
    say("a", &format!("https://{own}:{port}/{key}/"));
    for guest in door.incoming().flatten() {
        let near = guest.peer_addr().is_ok_and(|a| matches!(a.ip(), IpAddr::V4(a) if a.is_private() || (test && a.is_loopback())));
        if !near || GUESTS.load(Relaxed) >= 8 {
            continue; // ev ağından değil ya da çok kalabalık
        }
        GUESTS.fetch_add(1, Relaxed);
        let key = key.clone();
        struct Guest;
        impl Drop for Guest { fn drop(&mut self){ GUESTS.fetch_sub(1,Relaxed); } }
        let slot=Guest;
        let tls=tls.clone();
        let _ = std::thread::Builder::new().stack_size(512 * 1024).spawn(move || {
            let _slot=slot;
            if let Ok(conn)=rustls::ServerConnection::new(tls){
                let mut stream=Secure::new(conn,guest);
                let _=answer(&mut stream,&key,send);
                stream.conn.send_close_notify();
                let _=stream.flush();
            }
        });
    }
}

fn reply(s: &mut Secure, code: &str, body: &str) -> std::io::Result<()> {
    let head = format!(
        "HTTP/1.1 {code}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\
         Referrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\n\
         Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; connect-src 'self'\r\n\r\n",
        body.len()
    );
    s.write_all(head.as_bytes())?;
    s.write_all(body.as_bytes())?;
    s.flush()
}

// QR bağlantısındaki yerel sunucuyla aynı kaynaktan gelen tarayıcı istekleri.
fn valid_headers(head:&str,host:&str,upload:bool)->bool{
    let mut host_seen=false;
    let mut origin_seen=false;
    let mut length_seen=false;
    let mut marker=false;
    for line in head.split("\r\n").skip(1){
        if line.is_empty(){break}
        let Some((k,v))=line.split_once(':')else{return false};
        if k.is_empty()||!k.bytes().all(|c|c.is_ascii_alphanumeric()||c==b'-')||v.contains(['\r','\n','\0']){return false}
        let v=v.trim();
        if k.eq_ignore_ascii_case("host"){
            if host_seen||v!=host{return false}
            host_seen=true;
        }else if k.eq_ignore_ascii_case("origin"){
            if origin_seen||v.strip_prefix("https://")!=Some(host){return false}
            origin_seen=true;
        }else if k.eq_ignore_ascii_case("content-length"){
            if length_seen||v.is_empty()||!v.bytes().all(|c|c.is_ascii_digit()){return false}
            length_seen=true;
        }else if k.eq_ignore_ascii_case("transfer-encoding"){return false}
        else if k.eq_ignore_ascii_case("x-adalar-upload"){
            if marker||v!="1"{return false}
            marker=true;
        }
    }
    host_seen&&(!upload||(marker&&origin_seen))
}

fn allowed_name(name:&str)->bool{
    let lower=name.to_ascii_lowercase();
    let ext=lower.rsplit('.').next().unwrap_or("").trim();
    !matches!(lower.as_str(),"desktop.ini"|"autorun.inf")&&
    !matches!(ext,"exe"|"com"|"scr"|"bat"|"cmd"|"ps1"|"psm1"|"psd1"|"msi"|"msp"|"mst"|"msix"|"appx"|"appinstaller"|"vbs"|"vbe"|"js"|"jse"|"wsf"|"wsh"|"hta"|"lnk"|"url"|"scf"|"reg"|"dll"|"cpl"|"pif"|"chm"|"jar"|"sys"|"inf"|"msc"|"library-ms"|"search-ms"|"settingcontent-ms")
}

fn answer(mut s: &mut Secure, key: &str, send: &[String]) -> std::io::Result<()> {
    s.sock.set_read_timeout(Some(Duration::from_secs(20)))?;
    s.sock.set_write_timeout(Some(Duration::from_secs(20)))?;
    let begin = Instant::now();
    let mut got = vec![];
    let mut part = [0u8; 4096];
    let end = loop {
        if let Some(i) = got.windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
        let n = s.read(&mut part)?;
        if n == 0 || got.len() > 16_384 || begin.elapsed().as_secs() > 20 {
            return Ok(());
        }
        got.extend_from_slice(&part[..n]);
    };
    if end>16_384||begin.elapsed()>Duration::from_secs(20){return reply(&mut s,"431 Request Header Fields Too Large","")}
    let Ok(head)=std::str::from_utf8(&got[..end]) else{return reply(&mut s,"400 Bad Request","")};
    let mut first = head.lines().next().unwrap_or("").split(' ');
    let (how, path) = (first.next().unwrap_or(""), first.next().unwrap_or(""));
    let Some(path) = path.strip_prefix('/').and_then(|p| p.strip_prefix(key)) else { return reply(&mut s, "404 Not Found", "") };
    if !valid_headers(head,&s.sock.local_addr()?.to_string(),how=="POST"){
        return reply(&mut s,"403 Forbidden","")
    }
    match (how, path) {
        ("GET", "/") if send.is_empty() => reply(&mut s, "200 OK", PAGE),
        ("GET", "/") => reply(&mut s, "200 OK", &list_page(send)),
        ("GET", p) if !send.is_empty() => {
            let (view, n) = match p.strip_prefix("/bak/") {
                Some(n) => (true, n),
                None => (false, p.strip_prefix("/al/").unwrap_or("")),
            };
            let Some((n, path)) = n.parse::<usize>().ok().and_then(|n| Some((n, send.get(n)?))) else { return reply(&mut s, "404 Not Found", "") };
            let range = head.lines().find_map(|l| l.split_once(':').filter(|l| l.0.eq_ignore_ascii_case("range"))).map(|l| l.1.trim().to_string());
            give(&mut s, n, path, view, range.as_deref())
        }
        ("POST", p) if send.is_empty() && p.starts_with("/yukle?ad=") => {
            let field = |n: &str| head.lines().find_map(|l| l.split_once(':').filter(|l| l.0.eq_ignore_ascii_case(n)).map(|l| l.1.trim()));
            let Some(length) = field("content-length").and_then(|l| l.parse::<u64>().ok()) else { return reply(&mut s, "411 Length Required", "") };
            static UPLOAD:Mutex<()>=Mutex::new(());
            let Ok(_slot)=UPLOAD.try_lock()else{return reply(&mut s,"409 Conflict","")};
            let name = clean(&decode(&p["/yukle?ad=".len()..]));
            if !allowed_name(&name){return reply(&mut s,"415 Unsupported Media Type","")}
            if field("expect").is_some() {
                s.write_all(b"HTTP/1.1 100 Continue\r\n\r\n")?;
            }
            let code = match store(&mut s, &got[end..], length, &name) {
                Ok(p) => {
                    say("o", &p);
                    "200 OK"
                }
                Err(e) => {
                    say("k", "-");
                    e
                }
            };
            reply(&mut s, code, "")
        }
        _ => reply(&mut s, "404 Not Found", ""),
    }
}

/// Telefonun tarayıcıda gösterebildikleri. Listede olmayan (html, svg...) yalnız indirilir.
fn kind(path: &str) -> Option<&'static str> {
    Some(match path.rsplit('.').next()?.to_lowercase().as_str() {
        "jpg" | "jpeg" | "jfif" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "heic" => "image/heic",
        "mp4" | "m4v" => "video/mp4",
        "mov" => "video/quicktime",
        "webm" => "video/webm",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "pdf" => "application/pdf",
        _ => return None,
    })
}

fn name_of(path: &str) -> &str {
    path.rsplit('\\').next().unwrap_or(path)
}

fn list_page(send: &[String]) -> String {
    let style = PAGE.split_once("<style>").and_then(|p| p.1.split_once("</style>")).map_or("", |p| p.0);
    let mut rows = String::new();
    for (n, p) in send.iter().enumerate() {
        let name = name_of(p).replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
        let kb = std::fs::metadata(p).map_or(0, |m| m.len()) / 1024;
        let size = size_text(kb.clamp(1, u32::MAX as u64) as u32);
        let view = if kind(p).is_some() { format!("<a href=\"bak/{n}\" target=\"_blank\">Aç</a>") } else { String::new() };
        rows += &format!("<li><div><span>{name}</span><span>{size}</span></div><nav>{view}<a class=\"al\" href=\"al/{n}\">İndir</a></nav></li>");
    }
    format!(
        "<!DOCTYPE html><html lang=\"tr\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
         <title>Bilgisayardan gelenler</title><style>{style}\
         nav{{display:flex;gap:9px;margin-top:12px}}a{{flex:1;text-align:center;text-decoration:none;color:#f4f3ef;background:#3a3d42;border-radius:11px;padding:11px;font-weight:600}}\
         a.al{{background:#f4f3ef;color:#1b1c1f}}a:active{{opacity:.8}}</style></head><body><h1>Bilgisayardan gelenler</h1>\
         <p>Fotoğrafı galeriye koymak için Aç'a bas, sonra üstüne basılı tut.</p><ul>{rows}</ul></body></html>"
    )
}

/// `bytes=a-b` isteğinin (baş, son) karşılığı; anlaşılmayan istek yok sayılır.
fn span(range: &str, length: u64) -> Option<(u64, u64)> {
    let (a, b) = range.strip_prefix("bytes=")?.split_once('-')?;
    let last = length.checked_sub(1)?;
    let (from, to) = match (a.parse::<u64>(), b.parse::<u64>()) {
        (Ok(a), Ok(b)) => (a, b.min(last)),
        (Ok(a), Err(_)) if b.is_empty() => (a, last),
        (Err(_), Ok(n)) if a.is_empty() && n > 0 => (length.saturating_sub(n), last),
        _ => return None,
    };
    (from <= to).then_some((from, to))
}

/// Dosyayı (ya da istenen parçasını; video oynatıcılar parça ister) yollar.
fn give(s: &mut Secure, n: usize, path: &str, view: bool, range: Option<&str>) -> std::io::Result<()> {
    static GONE: Mutex<Vec<usize>> = Mutex::new(Vec::new()); // sonuna kadar inenler
    let file = std::fs::File::open(path).and_then(|f| Ok((f.metadata()?.len(), f)));
    let Ok((length, mut file)) = file else { return reply(s, "404 Not Found", "") };
    s.sock.set_write_timeout(Some(Duration::from_secs(60)))?;
    let part = range.and_then(|r| span(r, length));
    let (from, to) = part.map_or((0, length), |(a, b)| (a, b + 1));
    let name = name_of(path);
    let safe: String = name.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
    let (kind, how) = match kind(path).filter(|_| view) {
        Some(k) => (k, "inline"),
        None => ("application/octet-stream", "attachment"),
    };
    let code = if part.is_some() { format!("206 Partial Content\r\nContent-Range: bytes {from}-{}/{length}", to - 1) } else { "200 OK".into() };
    s.write_all(
        format!(
            "HTTP/1.1 {code}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nContent-Disposition: {how}; filename*=UTF-8''{safe}\r\nAccept-Ranges: bytes\r\n\
             Connection: close\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\n\r\n",
            to - from
        )
        .as_bytes(),
    )?;
    std::io::Seek::seek(&mut file, std::io::SeekFrom::Start(from))?;
    let mut buffer = vec![0u8; 256 * 1024];
    let (mut at, mut told) = (from, Instant::now());
    let mut send = || -> std::io::Result<()> {
        while at < to {
            let room = buffer.len().min((to - at) as usize);
            let n = file.read(&mut buffer[..room])?;
            if n == 0 {
                return Err(std::io::ErrorKind::UnexpectedEof.into()); // dosya bu arada kısaldı
            }
            s.write_all(&buffer[..n])?;
            at += n as u64;
            if told.elapsed().as_millis() > 150 {
                told = Instant::now();
                say("i", &format!("{:.3} {name}", at as f64 / length as f64));
            }
        }
        s.flush()
    };
    let sent = send();
    if sent.is_ok() && !view && to == length {
        let mut gone = GONE.lock().unwrap();
        if !gone.contains(&n) {
            gone.push(n);
        }
        say("s", &gone.len().to_string());
    } else {
        say("k", "-");
    }
    sent
}

fn store(s: &mut Secure, first: &[u8], length: u64, name: &str) -> std::result::Result<String, &'static str> {
    const BROKEN: &str = "500 Internal Server Error";
    let folder = PathBuf::from(custom_folder().or_else(crate::files::folder).ok_or(BROKEN)?);
    store_in(folder,s,first,length,name)
}

fn store_in(folder: PathBuf,s:&mut impl Read,first:&[u8],length:u64,name:&str)->std::result::Result<String,&'static str>{
    const BROKEN: &str = "500 Internal Server Error";
    if !folder.is_absolute() || !folder.is_dir(){return Err(BROKEN)}
    let mut free = 0u64;
    let asked = unsafe { GetDiskFreeSpaceExW(&HSTRING::from(folder.as_path()), Some(&mut free), None, None) };
    if asked.is_err() || length.saturating_add(500 << 20) > free {
        return Err("507 Insufficient Storage"); // diski ağzına kadar doldurma
    }
    if !allowed_name(name) || name!=clean(name) {return Err("415 Unsupported Media Type")}
    // Önceden var olan hiçbir yolu temizleme listesine alma.
    let (half,mut f)={
        let mut active=HALVES.lock().unwrap();
        let result=crate::security::reserve(&folder,"yarim").map_err(|_|BROKEN)?;
        active.push(result.0.clone());
        result
    };
    say("b", &format!("{name}  ({})", size_text((length / 1024).max(1).min(u32::MAX as u64) as u32)));
    let mut write = || -> std::io::Result<bool> {
        let started=Instant::now();
        let mut done = first.len().min(length as usize) as u64;
        f.write_all(&first[..done as usize])?;
        let mut part = vec![0u8; 256 * 1024];
        let mut told = Instant::now();
        while done < length {
            if started.elapsed()>Duration::from_secs(60*60*2){return Ok(false)}
            let room = part.len().min((length - done) as usize);
            let n = s.read(&mut part[..room])?;
            if n == 0 {
                return Ok(false); // telefon vazgeçti
            }
            f.write_all(&part[..n])?;
            done += n as u64;
            if told.elapsed().as_millis() > 150 {
                told = Instant::now();
                say("p", &format!("{:.3}", done as f64 / length as f64));
            }
        }
        Ok(true)
    };
    let complete=matches!(write(), Ok(true));
    drop(f);
    let mut kept = None;
    // İşaretlenmemiş dosyayı son adıyla görünür yapma.
    let mut zone=half.as_os_str().to_owned();
    zone.push(":Zone.Identifier");
    let marked=complete&&std::fs::write(&zone,"[ZoneTransfer]\r\nZoneId=3\r\n").is_ok();
    if marked {
        let (stem, end) = name.rsplit_once('.').map_or((name, String::new()), |(s, e)| (s, format!(".{e}")));
        for n in 1..1000 {
            let to = folder.join(if n == 1 { name.to_string() } else { format!("{stem} ({n}){end}") });
            // Var olanın üstüne yazmaz
            if unsafe { MoveFileExW(&HSTRING::from(half.as_path()), &HSTRING::from(to.as_path()), MOVE_FILE_FLAGS(0)) }.is_ok() {

                kept = Some(to.to_string_lossy().into_owned());
                break;
            }
            if !to.exists() {
                break;
            }
        }
    }
    if kept.is_none() {
        let _ = std::fs::remove_file(&half);
    }
    HALVES.lock().unwrap().retain(|p| *p != half);
    kept.ok_or(if complete&&!marked{"422 Unprocessable Content"}else{BROKEN})
}

fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| b.get(i + 1..i + 3)).flatten().and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok());
        out.push(hex.unwrap_or(b[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Yalnız dosya adı kalır: klasör, sürücü, akış ve aygıt adı olamaz.
fn clean(name: &str) -> String {
    let name = name.rsplit(['/', '\\']).next().unwrap_or("");
    let turns = |c: char| matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'); // uzantıyı ters gösteren harfler
    let kept: String = name.chars().filter(|c| !c.is_control() && !turns(*c) && !"<>:\"|?*".contains(*c)).collect();
    let kept = kept.trim().trim_end_matches(['.', ' ']);
    let (stem, end) = kept.rsplit_once('.').unwrap_or((kept, ""));
    let stem: String = stem.chars().take(100).collect();
    let stem=stem.trim_end_matches([' ','.']).to_owned();
    let end: String = end.chars().take(12).collect();
    let end=end.trim_end_matches([' ','.']);
    let device = stem.split('.').next().unwrap_or("").trim().to_uppercase();
    let numbered = |p: &str| device.strip_prefix(p).is_some_and(|n| n.chars().count() == 1);
    let stem = match () {
        _ if stem.is_empty() => "dosya".to_string(),
        _ if ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"].contains(&device.as_str()) || numbered("COM") || numbered("LPT") => format!("_{stem}"),
        _ => stem,
    };
    if end.is_empty() { stem } else { format!("{stem}.{end}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spans() {
        for (r, want) in [
            ("bytes=0-1", Some((0, 1))),
            ("bytes=5-", Some((5, 9))),
            ("bytes=-3", Some((7, 9))),
            ("bytes=0-999", Some((0, 9))),
            ("bytes=10-", None),
            ("bytes=5-2", None),
            ("bytes=-0", None),
            ("bytes=a-b", None),
        ] {
            assert_eq!(span(r, 10), want, "{r}");
        }
        assert_eq!(span("bytes=0-", 0), None);
    }

    #[test]
    fn names() {
        for (from, to) in [
            ("foto.jpg", "foto.jpg"),
            ("..\\..\\Windows\\a.exe", "a.exe"),
            ("/etc/şişe.png", "şişe.png"),
            ("C:kaçak.txt", "Ckaçak.txt"),
            ("a.txt:gizli", "a.txtgizli"),
            ("..", "dosya"),
            ("", "dosya"),
            ("con.txt", "_con.txt"),
            ("COM1", "_COM1"),
            ("nokta. . .", "nokta"),
            ("fotogpj\u{202E}.exe", "fotogpj.exe"),
            (".gitignore", "dosya.gitignore"),
        ] {
            assert_eq!(clean(from), to, "{from}");
        }
        assert!(clean(&"ş".repeat(900)).chars().count() < 140);
        assert_eq!(decode("%C5%9Fi%20e%"), "şi e%");
    }
}

fn custom_folder() -> Option<String> {
    crate::shell::read_setting(crate::shell::SETTINGS,w!("PhoneFolder")).filter(|v| !v.is_empty())
}

pub fn folder_label() -> String {
    custom_folder().unwrap_or_else(||"İndirilenler".into())
}

pub fn save_folder(path:&str)->bool{
    crate::shell::write_setting(crate::shell::SETTINGS,w!("PhoneFolder"),path);
    crate::shell::read_setting(crate::shell::SETTINGS,w!("PhoneFolder")).as_deref()==Some(path)
}

fn pick_directory() -> Result<String> {
    use windows::Win32::{System::Com::*,UI::Shell::*};
    unsafe {
        let dialog:IFileOpenDialog=CoCreateInstance(&FileOpenDialog,None,CLSCTX_INPROC_SERVER)?;
        dialog.SetOptions(dialog.GetOptions()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST | FOS_DONTADDTORECENT)?;
        dialog.SetTitle(w!("Adalar · Telefondan gelen dosyaların klasörünü seç"))?;
        dialog.Show(None)?;
        let path=dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let value=path.to_string();
        CoTaskMemFree(Some(path.as_ptr() as _));
        Ok(value?)
    }
}

pub fn choose(target:HWND,message:u32){
    use windows::Win32::System::Com::*;
    static OPEN:std::sync::atomic::AtomicBool=std::sync::atomic::AtomicBool::new(false);
    if OPEN.swap(true,Relaxed){return}
    let target=target.0 as isize;
    std::thread::spawn(move ||unsafe{
        let result=CoInitializeEx(None,COINIT_APARTMENTTHREADED).ok().and_then(|_|{
            let picked=pick_directory();
            CoUninitialize();
            picked
        });
        OPEN.store(false,Relaxed);
        let ok=match result {
            Err(e) if e.code()==HRESULT::from_win32(ERROR_CANCELLED.0)=>return,
            Ok(path)=>std::path::Path::new(&path).is_dir() && save_folder(&path),
            _=>false,
        };
        let _=PostMessageW(Some(HWND(target as _)),message,WPARAM(ok as usize),LPARAM(0));
    });
}

#[test]
fn local_https(){
    let (tls,_,cert)=config(Ipv4Addr::LOCALHOST).unwrap();
    let listener=TcpListener::bind("127.0.0.1:0").unwrap();
    let host=listener.local_addr().unwrap();
    let thread=std::thread::spawn(move||{
        let (socket,_)=listener.accept().unwrap();
        let mut s=Secure::new(rustls::ServerConnection::new(tls).unwrap(),socket);
        answer(&mut s,"test",&[]).unwrap();
        s.conn.send_close_notify();
        s.flush().unwrap();
    });
    let mut roots=rustls::RootCertStore::empty();
    roots.add(cert).unwrap();
    let client=rustls::ClientConfig::builder_with_provider(rustls::crypto::ring::default_provider().into()).with_safe_default_protocol_versions().unwrap().with_root_certificates(roots).with_no_client_auth();
    let conn=rustls::ClientConnection::new(client.into(),host.ip().into()).unwrap();
    let mut peer=rustls::StreamOwned::new(conn,TcpStream::connect(host).unwrap());
    write!(peer,"GET /test/ HTTP/1.1\r\nHost: {host}\r\n\r\n").unwrap();
    let mut out=String::new();
    peer.read_to_string(&mut out).unwrap();
    thread.join().unwrap();
    assert!(out.starts_with("HTTP/1.1 200")&&out.contains("X-Adalar-Upload"));
}
#[test]
fn transfer_policy() {
    assert_eq!(config(Ipv4Addr::LOCALHOST).unwrap().1.len(),64);
    let host = "192.168.1.3:5000";
    let base = format!("POST / HTTP/1.1\r\nHost: {host}\r\nOrigin: https://{host}\r\nContent-Length: 3\r\n");
    let post = format!("{base}X-Adalar-Upload: 1\r\n");
    assert!(valid_headers(&post, host, true));
    assert!(valid_headers(&format!("GET / HTTP/1.1\r\nHost: {host}\r\n"), host, false));
    assert!(!valid_headers(&base,host,true));
    assert!(!valid_headers(&post,"localhost",true));
    assert!(!valid_headers(&post.replace("https://","https://other."),host,true));
    for extra in ["Host: localhost","Content-Length: 3","Transfer-Encoding: chunked"] {
        assert!(!valid_headers(&format!("{post}{extra}\r\n"), host, true));
    }
    assert!(PAGE.contains("setRequestHeader('X-Adalar-Upload','1')"));
    assert!(allowed_name("Çiçek.jpg"));
    for name in ["desktop.INI","a.LNK","a.txt.EXE","a.ps1"] {
        assert!(!allowed_name(name));
    }
}
#[test]
fn phone_custom_store(){
    let dir=std::env::temp_dir().join(format!("adalar-telefon-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    let listener=TcpListener::bind("127.0.0.1:0").unwrap();
    let mut socket=TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    assert!(store_in(dir.clone(),&mut socket,b"abc",3,"ç.txt").is_err());
    std::fs::create_dir(&dir).unwrap();
    for (data,name) in [(b"abc","ç.txt"),(b"xyz","ç (2).txt")] {
        let saved=store_in(dir.clone(),&mut socket,data,3,"ç.txt").unwrap();
        assert_eq!(PathBuf::from(saved),dir.join(name));
        assert_eq!(std::fs::read(dir.join(name)).unwrap(),data);
        let zone=dir.join(format!("{name}:Zone.Identifier"));
        assert!(std::fs::read_to_string(zone).unwrap().contains("ZoneId=3"));
    }
    drop(listener.accept().unwrap());
    assert!(store_in(dir.clone(),&mut socket,b"",3,"eksik.txt").is_err());
    for name in ["ç.txt","ç (2).txt"] {std::fs::remove_file(dir.join(name)).unwrap();}
    std::fs::remove_dir(dir).unwrap();
}
