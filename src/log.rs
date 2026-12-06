use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock};

use serde::Serialize;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

const MAX_ENTRIES: usize = 500;
const MAX_BYTES: u64 = 512 * 1024;
const BACKUP: &str = "werbot-tray.log.1";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Info,
    Warn,
    Error,
}

impl Level {
    fn label(self) -> &'static str {
        match self {
            Self::Info => "INFO",
            Self::Warn => "WARN",
            Self::Error => "ERROR",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Entry {
    pub ts: i64,
    pub level: Level,
    pub message: String,
}

struct Inner {
    file: Option<File>,
    bytes: u64,
    entries: Vec<Entry>,
}

pub struct Logger {
    path: PathBuf,
    enabled: AtomicBool,
    inner: Mutex<Inner>,
}

impl Logger {
    fn new(path: PathBuf) -> Self {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let mut bytes = fs::metadata(&path).map(|meta| meta.len()).unwrap_or(0);
        if bytes >= MAX_BYTES {
            rotate_files(&path);
            bytes = 0;
        }
        let file = open_file(&path);
        if file.is_none() {
            debug(&format!("cannot open {}", path.display()));
        }
        Self {
            path,
            enabled: AtomicBool::new(true),
            inner: Mutex::new(Inner {
                file,
                bytes,
                entries: Vec::new(),
            }),
        }
    }

    fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::Release);
    }

    fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Acquire)
    }

    fn write(&self, level: Level, message: String) {
        if !self.is_enabled() {
            return;
        }
        let message = message.replace(['\r', '\n'], " ");
        let ts = OffsetDateTime::now_utc().unix_timestamp();
        let entry = Entry { ts, level, message };
        let mut inner = self.lock();
        if inner.entries.len() == MAX_ENTRIES {
            inner.entries.remove(0);
        }
        inner.entries.push(entry.clone());

        if inner.file.is_none() {
            return;
        }
        let line = format_line(&entry);
        if inner.bytes + line.len() as u64 > MAX_BYTES {
            drop(inner);
            self.rotate();
            inner = self.lock();
        }
        let Some(file) = inner.file.as_mut() else {
            return;
        };
        if let Err(err) = file.write_all(line.as_bytes()) {
            debug(&format!("write: {err}"));
            inner.file = None;
            return;
        }
        inner.bytes += line.len() as u64;
    }

    fn rotate(&self) {
        let mut inner = self.lock();
        inner.file = None;
        rotate_files(&self.path);
        inner.file = open_file(&self.path);
        inner.bytes = 0;
    }

    fn entries(&self) -> Vec<Entry> {
        self.lock().entries.clone()
    }

    fn text(&self) -> String {
        self.lock()
            .entries
            .iter()
            .map(format_line)
            .collect::<String>()
    }

    fn clear(&self) -> Result<(), String> {
        let mut inner = self.lock();
        // Append mode on Windows does not grant truncation rights, so the
        // handle is dropped and the file reopened with write access.
        inner.file = None;
        truncate_file(&self.path).map_err(|err| format!("{}: {err}", self.path.display()))?;
        inner.entries.clear();
        inner.bytes = 0;
        inner.file = open_file(&self.path);
        Ok(())
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|err| err.into_inner())
    }
}

#[cfg(unix)]
fn open_options() -> OpenOptions {
    use std::os::unix::fs::OpenOptionsExt;

    let mut options = OpenOptions::new();
    options.mode(0o600);
    options
}

#[cfg(not(unix))]
fn open_options() -> OpenOptions {
    OpenOptions::new()
}

fn open_file(path: &Path) -> Option<File> {
    open_options().create(true).append(true).open(path).ok()
}

fn truncate_file(path: &Path) -> std::io::Result<()> {
    open_options()
        .create(true)
        .write(true)
        .truncate(true)
        .open(path)
        .map(|_| ())
}

fn format_line(entry: &Entry) -> String {
    let stamp = OffsetDateTime::from_unix_timestamp(entry.ts)
        .ok()
        .and_then(|time| time.format(&Rfc3339).ok())
        .unwrap_or_else(|| entry.ts.to_string());
    format!("{stamp} [{}] {}\n", entry.level.label(), entry.message)
}

fn rotate_files(path: &Path) {
    let backup = path.with_file_name(BACKUP);
    let _ = fs::remove_file(&backup);
    if fs::rename(path, &backup).is_err() {
        debug(&format!("cannot rotate {}", path.display()));
    }
}

fn debug(message: &str) {
    #[cfg(debug_assertions)]
    eprintln!("werbot-tray log: {message}");
    #[cfg(not(debug_assertions))]
    let _ = message;
}

static GLOBAL: OnceLock<Logger> = OnceLock::new();

pub fn default_path() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        dirs::home_dir().map(|home| home.join("Library/Logs/werbot-tray.log"))
    }
    #[cfg(target_os = "windows")]
    {
        dirs::data_local_dir()
            .map(|dir| dir.join("werbot-tray").join("logs").join("werbot-tray.log"))
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        dirs::state_dir()
            .or_else(dirs::data_local_dir)
            .map(|dir| dir.join("werbot-tray").join("werbot-tray.log"))
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", unix)))]
    {
        None
    }
}

pub fn init(path: Option<PathBuf>) {
    if let Some(path) = path {
        let _ = GLOBAL.set(Logger::new(path));
    }
}

pub fn set_enabled(enabled: bool) {
    if let Some(logger) = logger() {
        logger.set_enabled(enabled);
    }
}

fn logger() -> Option<&'static Logger> {
    GLOBAL.get()
}

pub fn info(message: impl AsRef<str>) {
    if let Some(logger) = logger() {
        logger.write(Level::Info, message.as_ref().to_string());
    }
}

pub fn warn(message: impl AsRef<str>) {
    if let Some(logger) = logger() {
        logger.write(Level::Warn, message.as_ref().to_string());
    }
}

pub fn error(message: impl AsRef<str>) {
    if let Some(logger) = logger() {
        logger.write(Level::Error, message.as_ref().to_string());
    }
}

pub fn entries() -> Vec<Entry> {
    logger().map(Logger::entries).unwrap_or_default()
}

pub fn text() -> String {
    logger().map(Logger::text).unwrap_or_default()
}

pub fn path() -> Option<PathBuf> {
    logger().map(|logger| logger.path.clone())
}

pub fn clear() -> Result<(), String> {
    logger().map(Logger::clear).unwrap_or(Ok(()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("werbot-tray-log-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir.join("werbot-tray.log")
    }

    #[test]
    fn writes_line_and_entry() {
        let path = temp("write");
        let logger = Logger::new(path.clone());
        logger.write(Level::Info, "started".into());

        let text = fs::read_to_string(&path).unwrap();
        assert!(text.ends_with(" [INFO] started\n"), "{text}");
        let entries = logger.entries();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].level, Level::Info);
        assert_eq!(entries[0].message, "started");
        assert!(entries[0].ts > 0);
    }

    #[test]
    fn disabled_logger_skips_writes() {
        let path = temp("disabled");
        let logger = Logger::new(path.clone());
        logger.set_enabled(false);
        logger.write(Level::Info, "hidden".into());

        assert!(logger.entries().is_empty());
        assert_eq!(fs::metadata(&path).unwrap().len(), 0);

        logger.set_enabled(true);
        logger.write(Level::Info, "visible".into());
        assert_eq!(logger.entries().len(), 1);
        assert!(fs::read_to_string(&path).unwrap().contains("visible"));
    }

    #[test]
    fn caps_buffer() {
        let path = temp("cap");
        let logger = Logger::new(path);
        for index in 0..MAX_ENTRIES + 10 {
            logger.write(Level::Info, format!("entry {index}"));
        }
        let entries = logger.entries();
        assert_eq!(entries.len(), MAX_ENTRIES);
        assert_eq!(entries[0].message, "entry 10");
    }

    #[test]
    fn rotates_at_limit() {
        let path = temp("rotate");
        fs::write(&path, vec![b'x'; MAX_BYTES as usize]).unwrap();
        let logger = Logger::new(path.clone());
        logger.write(Level::Info, "after".into());

        let backup = path.with_file_name(BACKUP);
        assert!(backup.exists());
        assert!(fs::metadata(&backup).unwrap().len() >= MAX_BYTES);
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("[INFO] after"), "{text}");
        assert!(!text.contains('x'), "{text}");
    }

    #[test]
    fn clear_empties_file_and_buffer() {
        let path = temp("clear");
        let logger = Logger::new(path.clone());
        logger.write(Level::Info, "one".into());
        logger.clear().unwrap();

        assert_eq!(fs::metadata(&path).unwrap().len(), 0);
        assert!(logger.entries().is_empty());

        logger.write(Level::Warn, "two".into());
        let text = fs::read_to_string(&path).unwrap();
        assert_eq!(text.lines().count(), 1, "{text}");
        assert!(text.ends_with("[WARN] two\n"), "{text}");
    }

    #[test]
    fn text_is_readable() {
        let path = temp("text");
        let logger = Logger::new(path);
        logger.write(Level::Info, "one".into());
        logger.write(Level::Warn, "two".into());

        let text = logger.text();
        assert!(text.contains("[INFO] one\n"), "{text}");
        assert!(text.ends_with("[WARN] two\n"), "{text}");
        assert_eq!(text.lines().count(), 2);
    }

    #[test]
    fn newlines_are_flattened() {
        let path = temp("newlines");
        let logger = Logger::new(path);
        logger.write(Level::Warn, "first\nsecond".into());

        let entries = logger.entries();
        assert_eq!(entries[0].message, "first second");
    }

    #[cfg(unix)]
    #[test]
    fn log_file_is_private() {
        use std::os::unix::fs::PermissionsExt;

        let path = temp("private");
        let logger = Logger::new(path.clone());
        logger.write(Level::Info, "one".into());

        let mode = fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn unwritable_path_keeps_memory() {
        let path = temp("unwritable").join("missing");
        fs::write(path.parent().unwrap(), b"file").unwrap();
        let logger = Logger::new(path);
        logger.write(Level::Info, "memory only".into());

        let entries = logger.entries();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].message, "memory only");
    }
}
