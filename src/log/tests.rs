use super::*;

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("werbot-tray-log-{name}-{}", std::process::id()));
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
