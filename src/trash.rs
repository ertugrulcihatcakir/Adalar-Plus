//! Dosyayı Geri Dönüşüm Kutusu'na gönderir, istenince geri getirir. Kalıcı silme hiç yapılmaz.
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::sync::mpsc::{channel, Sender};
use std::sync::Mutex;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

pub enum Job {
    Delete(String),
    Undo,
}

pub enum Done {
    Deleted(String),
    Restored(String),
    Failed(String),
}

pub static DONE: Mutex<Vec<Done>> = Mutex::new(Vec::new());

struct Gone {
    bin: IShellItem, // kutudaki hali
    folder: String,
    name: String,
}

/// İş bitince `target` penceresine `message` gelir, sonucu `DONE`'dadır.
pub fn start(target: HWND, message: u32) -> Sender<Job> {
    let (jobs, inbox) = channel();
    let target = target.0 as isize;
    let _ = std::thread::Builder::new().stack_size(1024 * 1024).spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let mut gone: Vec<Gone> = vec![];
        while let Ok(job) = inbox.recv() {
            let done = match job {
                Job::Delete(path) => {
                    let (folder, name) = path.rsplit_once('\\').map_or((String::new(), path.clone()), |p| (p.0.into(), p.1.into()));
                    match delete(&path) {
                        Ok(bin) if !Path::new(&path).exists() => {
                            gone.push(Gone { bin, folder, name: name.clone() });
                            Done::Deleted(name)
                        }
                        _ => Done::Failed(format!("{name} silinemedi, bir programda açık olabilir")),
                    }
                }
                Job::Undo => {
                    let Some(g) = gone.pop() else { continue };
                    match restore(&g) {
                        Ok(()) if Path::new(&g.folder).join(&g.name).exists() => Done::Restored(g.name),
                        _ => Done::Failed(format!("{} geri gelmedi, Geri Dönüşüm Kutusu'na bak", g.name)),
                    }
                }
            };
            DONE.lock().unwrap().push(done);
            unsafe {
                let _ = PostMessageW(Some(HWND(target as _)), message, WPARAM(0), LPARAM(0));
            }
        }
    });
    jobs
}

const QUIET: FILEOPERATION_FLAGS = FILEOPERATION_FLAGS(FOF_NOCONFIRMATION.0 | FOF_NOERRORUI.0 | FOF_SILENT.0 | FOFX_EARLYFAILURE.0);

fn delete(path: &str) -> Result<IShellItem> {
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None)?;
        let run: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
        run.SetOperationFlags(QUIET | FOF_ALLOWUNDO | FOFX_RECYCLEONDELETE | FOFX_ADDUNDORECORD)?;
        let bin = Rc::new(RefCell::new(None));
        let sink: IFileOperationProgressSink = Watch(bin.clone()).into();
        run.DeleteItem(&item, &sink)?;
        run.PerformOperations()?;
        let found = bin.borrow_mut().take();
        found.ok_or_else(|| E_FAIL.into())
    }
}

fn restore(g: &Gone) -> Result<()> {
    unsafe {
        let folder: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(g.folder.as_str()), None)?;
        let run: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
        run.SetOperationFlags(QUIET | FOF_RENAMEONCOLLISION)?;
        run.MoveItem(&g.bin, &folder, &HSTRING::from(g.name.as_str()), None)?;
        run.PerformOperations()
    }
}

/// Kutuya sığmayan ya da kutusu olmayan diskteki dosyayı Windows kalıcı siler; ona izin vermez.
#[implement(IFileOperationProgressSink)]
struct Watch(Rc<RefCell<Option<IShellItem>>>);

type Item<'a> = Ref<'a, IShellItem>;

impl IFileOperationProgressSink_Impl for Watch_Impl {
    fn PreDeleteItem(&self, flags: u32, _: Item) -> Result<()> {
        if flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 == 0 { Err(E_ABORT.into()) } else { Ok(()) }
    }
    fn PostDeleteItem(&self, _: u32, _: Item, result: HRESULT, bin: Item) -> Result<()> {
        if result.is_ok() {
            *self.0.borrow_mut() = bin.cloned();
        }
        Ok(())
    }
    fn StartOperations(&self) -> Result<()> {
        Ok(())
    }
    fn FinishOperations(&self, _: HRESULT) -> Result<()> {
        Ok(())
    }
    fn PreRenameItem(&self, _: u32, _: Item, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PostRenameItem(&self, _: u32, _: Item, _: &PCWSTR, _: HRESULT, _: Item) -> Result<()> {
        Ok(())
    }
    fn PreMoveItem(&self, _: u32, _: Item, _: Item, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PostMoveItem(&self, _: u32, _: Item, _: Item, _: &PCWSTR, _: HRESULT, _: Item) -> Result<()> {
        Ok(())
    }
    fn PreCopyItem(&self, _: u32, _: Item, _: Item, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PostCopyItem(&self, _: u32, _: Item, _: Item, _: &PCWSTR, _: HRESULT, _: Item) -> Result<()> {
        Ok(())
    }
    fn PreNewItem(&self, _: u32, _: Item, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PostNewItem(&self, _: u32, _: Item, _: &PCWSTR, _: &PCWSTR, _: u32, _: HRESULT, _: Item) -> Result<()> {
        Ok(())
    }
    fn UpdateProgress(&self, _: u32, _: u32) -> Result<()> {
        Ok(())
    }
    fn ResetTimer(&self) -> Result<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> Result<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> Result<()> {
        Ok(())
    }
}
