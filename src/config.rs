use std::path::{Path, PathBuf};

use serde::Deserialize;

#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub werbot_path: PathBuf,
    pub terminal: Option<Vec<String>>,
    pub poll_seconds: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileConfig {
    werbot_path: Option<PathBuf>,
    terminal: Option<Vec<String>>,
    poll_seconds: Option<u64>,
}

pub fn dir() -> Option<PathBuf> {
    dirs::config_dir().map(|dir| dir.join("werbot-tray"))
}

pub fn load(dir: &Path, exe: &Path) -> Result<Config, String> {
    let path = dir.join("config.json");
    let file = match std::fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str(&text).map_err(|err| format!("config.json: {err}"))?,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => FileConfig {
            werbot_path: None,
            terminal: None,
            poll_seconds: None,
        },
        Err(err) => return Err(format!("config.json: {err}")),
    };

    let bundled = exe
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join(if cfg!(windows) {
            "werbot.exe"
        } else {
            "werbot"
        });
    let werbot_path = file.werbot_path.unwrap_or(bundled);
    if !werbot_path.is_absolute() {
        return Err("werbot_path must be absolute".to_string());
    }
    if let Some(terminal) = &file.terminal
        && terminal.is_empty()
    {
        return Err("terminal must not be empty".to_string());
    }
    let poll_seconds = file.poll_seconds.unwrap_or(60);
    if poll_seconds < 10 {
        return Err("poll_seconds must be at least 10".to_string());
    }
    Ok(Config {
        werbot_path,
        terminal: file.terminal,
        poll_seconds,
    })
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("werbot-tray-config-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn load_defaults_when_missing() {
        let dir = temp("defaults");
        let exe = dir.join("bin").join("werbot-tray");
        let cfg = load(&dir.join("config"), &exe).unwrap();
        assert_eq!(
            cfg.werbot_path,
            dir.join("bin").join(if cfg!(windows) {
                "werbot.exe"
            } else {
                "werbot"
            })
        );
        assert_eq!(cfg.terminal, None);
        assert_eq!(cfg.poll_seconds, 60);
    }

    #[test]
    fn load_full_file() {
        let dir = temp("full");
        let werbot = dir.join("werbot");
        let file = serde_json::json!({
            "werbot_path": werbot,
            "terminal": ["alacritty", "-e"],
            "poll_seconds": 30,
        });
        fs::write(dir.join("config.json"), file.to_string()).unwrap();
        let cfg = load(&dir, Path::new("/Applications/werbot-tray")).unwrap();
        assert_eq!(cfg.werbot_path, werbot);
        assert_eq!(
            cfg.terminal,
            Some(vec!["alacritty".to_string(), "-e".to_string()])
        );
        assert_eq!(cfg.poll_seconds, 30);
    }

    #[test]
    fn rejects_relative_path() {
        let dir = temp("relative");
        fs::write(dir.join("config.json"), r#"{"werbot_path":"bin/werbot"}"#).unwrap();
        assert_eq!(
            load(&dir, Path::new("/opt/werbot-tray")),
            Err("werbot_path must be absolute".to_string())
        );
    }

    #[test]
    fn rejects_empty_terminal() {
        let dir = temp("empty-terminal");
        fs::write(dir.join("config.json"), r#"{"terminal":[]}"#).unwrap();
        assert_eq!(
            load(&dir, Path::new("/opt/werbot-tray")),
            Err("terminal must not be empty".to_string())
        );
    }

    #[test]
    fn rejects_short_poll() {
        let dir = temp("short-poll");
        fs::write(dir.join("config.json"), r#"{"poll_seconds":9}"#).unwrap();
        assert_eq!(
            load(&dir, Path::new("/opt/werbot-tray")),
            Err("poll_seconds must be at least 10".to_string())
        );
    }

    #[test]
    fn rejects_unknown_field() {
        let dir = temp("unknown");
        fs::write(dir.join("config.json"), r#"{"nope":true}"#).unwrap();
        let err = load(&dir, Path::new("/opt/werbot-tray")).unwrap_err();
        assert!(err.starts_with("config.json: "), "{err}");
    }
}
