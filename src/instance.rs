use std::fs::{File, OpenOptions, TryLockError};
use std::path::Path;

pub fn lock(dir: &Path) -> Result<File, String> {
    std::fs::create_dir_all(dir).map_err(|err| format!("{}: {err}", dir.display()))?;
    let path = dir.join("werbot-tray.lock");
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(&path)
        .map_err(|err| format!("{}: {err}", path.display()))?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(TryLockError::WouldBlock) => Err("werbot-tray is already running".to_string()),
        Err(TryLockError::Error(err)) => Err(format!("{}: {err}", path.display())),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use super::*;

    #[test]
    fn second_lock_fails() {
        let dir: PathBuf =
            std::env::temp_dir().join(format!("werbot-tray-instance-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);

        let first = lock(&dir).unwrap();
        assert_eq!(
            lock(&dir).unwrap_err(),
            "werbot-tray is already running".to_string()
        );
        drop(first);
    }
}
