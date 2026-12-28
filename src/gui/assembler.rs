use ax12::firmware::read_limited;
use std::{
    fs::{self, File},
    io,
    path::PathBuf,
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};
// Only serialize GPASM launch with tty close, never the build or serial I/O.
#[cfg(all(feature = "serial", target_os = "linux"))]
pub(super) static SPAWN_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub const LIMIT: usize = 4 * 1024 * 1024;
const MAX: usize = 1024 * 1024;

fn executable() -> io::Result<PathBuf> {
    let name = format!("gpasm{}", std::env::consts::EXE_SUFFIX);
    std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .filter(|p| p.is_absolute())
        .map(|p| p.join(&name))
        .find(|p| p.is_file())
        .ok_or_else(|| {
            io::Error::other("GPASM не найден в PATH. Установите gputils для сборки ASM.")
        })
}
#[derive(Debug)]
pub struct Product {
    pub hex: Vec<u8>,
    pub log: String,
    pub listing: String,
}
type BuildResult = io::Result<Product>;
pub struct Job {
    handle: Option<thread::JoinHandle<BuildResult>>,
    cancel: Arc<AtomicBool>,
}
impl Job {
    pub fn start(text: String) -> io::Result<Self> {
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        let handle = thread::Builder::new().spawn(move || build(&text, &flag))?;
        Ok(Self {
            handle: Some(handle),
            cancel,
        })
    }
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed)
    }
    pub fn poll(&mut self) -> Option<BuildResult> {
        if !self.handle.as_ref()?.is_finished() {
            return None;
        }
        let result = self
            .handle
            .take()?
            .join()
            .unwrap_or_else(|_| Err(io::Error::other("Сбой потока сборки")));
        Some(if self.cancel.load(Ordering::Relaxed) {
            Err(io::Error::other("Сборка отменена"))
        } else {
            result
        })
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        self.cancel();
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}
fn build(text: &str, cancel: &AtomicBool) -> BuildResult {
    if text.len() > LIMIT {
        return Err(io::Error::other("ASM больше 4 МиБ"));
    }
    let dir = tempfile::tempdir()?;
    let path = dir.path();
    fs::write(path.join("main.asm"), text)?;
    let log = path.join("log");
    let file = File::create(&log)?;
    let mut cmd = Command::new(executable()?);
    if let Some(include) = std::env::var_os("AX12_GPASM_INCLUDE") {
        cmd.arg("-I").arg(include);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    if cancel.load(Ordering::Relaxed) {
        return Err(io::Error::other("Сборка отменена"));
    }
    cmd.current_dir(path)
        .args(["-p12f675", "-o", "main.hex", "main.asm"])
        .stdin(Stdio::null())
        .stderr(file.try_clone()?)
        .stdout(file);
    let mut child = {
        #[cfg(all(feature = "serial", target_os = "linux"))]
        let _guard = SPAWN_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        cmd.spawn()?
    };
    let now = Instant::now();
    let status = loop {
        let error = if cancel.load(Ordering::Relaxed) {
            Some("Сборка отменена")
        } else if now.elapsed() >= Duration::from_secs(30) {
            Some("Сборка дольше 30 секунд")
        } else if log.metadata().is_ok_and(|m| m.len() > MAX as u64) {
            Some("Журнал больше 1 МиБ")
        } else {
            None
        };
        if let Some(e) = error {
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::other(e));
        }
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) => thread::sleep(Duration::from_millis(15)),
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(e);
            }
        }
    };
    let messages = String::from_utf8_lossy(&read_limited(&log, MAX)?).into_owned();
    if !status.success() {
        return Err(io::Error::other(format!("GPASM {status}\n{messages}")));
    }
    let listing = read_limited(&path.join("main.lst"), 4 * MAX)
        .ok()
        .and_then(|b| String::from_utf8(b).ok())
        .unwrap_or_default();
    Ok(Product {
        hex: read_limited(&path.join("main.hex"), MAX)?,
        log: messages,
        listing,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires gputils"]
    fn gpasm() {
        for entry in crate::demos::ALL {
            let (name, bytes, src) = (entry.hex_name, entry.hex, entry.asm);
            let Product { hex, listing, .. } = build(src, &AtomicBool::new(false)).unwrap();
            assert_eq!(hex, bytes, "{name}");
            let m = crate::Machine::load(name.into(), &hex).unwrap();
            let map = crate::source_map::SourceMap::parse(src, &listing, &m);
            if name == "piezo_shaft07.hex" {
                // Multi-word DT tables are not instruction lines.
                for (pc, _, _) in m.lines.iter().filter(|l| l.0 < 0x100) {
                    assert!(map.row(*pc).is_some(), "missing {pc:04X}");
                }
                assert_eq!(map.row(0x100), None);
            } else {
                assert_eq!(map.len(), m.lines.len(), "{name}");
            }
            assert!(build(src, &AtomicBool::new(true))
                .unwrap_err()
                .to_string()
                .contains("отменена"));
        }
        let node = build(
            include_str!("../../proteus/compim_node.asm"),
            &AtomicBool::new(false),
        )
        .unwrap();
        assert_eq!(node.hex, include_bytes!("../../proteus/compim_node.hex"));
        assert!(build("  bogus_opcode\n  end\n", &AtomicBool::new(false))
            .unwrap_err()
            .to_string()
            .contains("Error"));
    }
}
