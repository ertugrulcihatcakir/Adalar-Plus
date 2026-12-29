//! Çalan müzik ya da video: adı, kapağı, duraklat ve geç. Windows'un ortam oturumlarını dinler;
//! değişiklik olmadıkça uyur. Aynı anda birkaç şey çalıyorsa en son başlayan gösterilir,
//! o durunca hâlâ çalan öbürüne dönülür; seçileni kullanıcı da değiştirebilir.
use crate::image::{self, Pixels};
use std::sync::mpsc::{channel, Sender};
use std::sync::Mutex;
use windows::core::*;
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::WinRT::CreateStreamOverRandomAccessStream;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

#[derive(Default)]
pub struct Track {
    pub title: String,
    pub artist: String,
    pub app: String,
    pub playing: bool,
    pub art: Option<Pixels>,
}

#[derive(Clone, Default)]
pub struct Source {
    pub title: String,
    pub app: String,
    pub playing: bool,
    pub shown: bool,
}

pub static NOW: Mutex<Option<Track>> = Mutex::new(None);
/// Ses çalabilen bütün oturumlar.
pub static SOURCES: Mutex<Vec<Source>> = Mutex::new(Vec::new());

pub enum Ask {
    Sessions, // uygulama geldi ya da gitti
    Track(u64),
    Status(u64),
    Pick(usize),
    Toggle,
    Next,
    Previous,
}

struct Entry {
    id: u64,
    session: Session,
    tokens: (i64, i64),
    app: String,
    title: String,
    playing: bool,
    began: u64, // en son ne zaman çalmaya başladı (sıra numarası)
}

fn newest(all: &[Entry]) -> Option<u64> {
    all.iter().filter(|e| e.playing).max_by_key(|e| e.began).or_else(|| all.iter().max_by_key(|e| e.began)).map(|e| e.id)
}

/// Değişince `target` penceresine `message` gelir.
pub fn start(target: HWND, message: u32) -> Sender<Ask> {
    let (tx, rx) = channel();
    let (out, target) = (tx.clone(), target.0 as isize);
    let _ = std::thread::Builder::new().stack_size(256 * 1024).spawn(move || {
        let run = || -> Result<()> {
            unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
            let manager = Manager::RequestAsync()?.join()?;
            let wake = tx.clone();
            manager.SessionsChanged(&TypedEventHandler::new(move |_, _| {
                let _ = wake.send(Ask::Sessions);
                Ok(())
            }))?;
            let _ = tx.send(Ask::Sessions);
            let mut all: Vec<Entry> = vec![];
            let (mut shown, mut count) = (None::<u64>, 0u64);
            while let Ok(ask) = rx.recv() {
                let before = shown;
                let mut reread = false;
                match ask {
                    Ask::Sessions => {
                        let mut old = std::mem::take(&mut all);
                        for e in &old {
                            let _ = e.session.RemoveMediaPropertiesChanged(e.tokens.0);
                            let _ = e.session.RemovePlaybackInfoChanged(e.tokens.1);
                        }
                        for s in manager.GetSessions()? {
                            let app = s.SourceAppUserModelId().unwrap_or_default().to_string();
                            // Aynı uygulamanın eski kaydı varsa sırası ve numarası korunur
                            let known = old.iter().position(|o| o.app == app).map(|i| old.remove(i));
                            count += 1;
                            let id = known.as_ref().map_or(count, |k| k.id);
                            let Ok(tokens) = listen(&s, id, &tx) else { continue };
                            let now = playing(&s);
                            let began = match &known {
                                Some(k) if k.playing || !now => k.began,
                                None if !now => 0,
                                _ => count,
                            };
                            let title = known.map(|k| k.title).unwrap_or_default();
                            all.push(Entry { id, session: s, tokens, app, title, playing: now, began });
                        }
                        for e in &mut all {
                            e.title = title(&e.session);
                        }
                        if !all.iter().any(|e| Some(e.id) == shown && e.playing) {
                            shown = newest(&all);
                        }
                        reread = true;
                    }
                    Ask::Track(id) => {
                        if let Some(e) = all.iter_mut().find(|e| e.id == id) {
                            e.title = title(&e.session);
                        }
                        reread = shown == Some(id);
                    }
                    Ask::Status(id) => {
                        let Some(e) = all.iter_mut().find(|e| e.id == id) else { continue };
                        let now = playing(&e.session);
                        if now == e.playing {
                            continue;
                        }
                        e.playing = now;
                        if now {
                            count += 1;
                            e.began = count;
                            shown = Some(id);
                        } else if shown == Some(id) && all.iter().any(|e| e.playing) {
                            shown = newest(&all);
                        }
                        if let (Some(t), true) = (NOW.lock().unwrap().as_mut(), shown == Some(id)) {
                            t.playing = now;
                        }
                    }
                    Ask::Pick(n) => {
                        let Some(e) = all.get_mut(n) else { continue };
                        count += 1;
                        e.began = count;
                        shown = Some(e.id);
                    }
                    button => {
                        if let Some(e) = all.iter().find(|e| Some(e.id) == shown) {
                            let _ = match button {
                                Ask::Toggle => e.session.TryTogglePlayPauseAsync(),
                                Ask::Next => e.session.TrySkipNextAsync(),
                                _ => e.session.TrySkipPreviousAsync(),
                            };
                        }
                        continue;
                    }
                }
                if reread || shown != before {
                    let track = all.iter().find(|e| Some(e.id) == shown).and_then(|e| read(&e.session).ok());
                    *NOW.lock().unwrap() = track;
                }
                *SOURCES.lock().unwrap() = all
                    .iter()
                    .map(|e| Source { title: e.title.clone(), app: e.app.clone(), playing: e.playing, shown: Some(e.id) == shown })
                    .collect();
                unsafe {
                    let _ = PostMessageW(Some(HWND(target as _)), message, WPARAM(0), LPARAM(0));
                }
            }
            Ok(())
        };
        let _ = run();
    });
    out
}

fn listen(s: &Session, id: u64, tx: &Sender<Ask>) -> Result<(i64, i64)> {
    let (track, status) = (tx.clone(), tx.clone());
    let a = s.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
        let _ = track.send(Ask::Track(id));
        Ok(())
    }))?;
    let b = s.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
        let _ = status.send(Ask::Status(id));
        Ok(())
    }))?;
    Ok((a, b))
}

fn playing(s: &Session) -> bool {
    s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).is_ok_and(|s| s == Status::Playing)
}

fn title(s: &Session) -> String {
    let read = || s.TryGetMediaPropertiesAsync()?.join()?.Title();
    read().unwrap_or_default().to_string()
}

fn read(s: &Session) -> Result<Track> {
    let info = s.TryGetMediaPropertiesAsync()?.join()?;
    let art = || -> Option<Pixels> {
        let stream = info.Thumbnail().ok()?.OpenReadAsync().ok()?.join().ok()?;
        image::from_stream(&unsafe { CreateStreamOverRandomAccessStream::<_, IStream>(&stream) }.ok()?, 96)
    };
    Ok(Track {
        title: info.Title()?.to_string(),
        artist: info.Artist().unwrap_or_default().to_string(),
        app: s.SourceAppUserModelId().unwrap_or_default().to_string(),
        playing: playing(s),
        art: art(),
    })
}
