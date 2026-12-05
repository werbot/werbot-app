use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub werbot_path: PathBuf,
    pub terminal: Option<Vec<String>>,
    pub poll_seconds: u64,
    pub theme: Theme,
    pub lightweight: bool,
    pub logging: bool,
    pub default_server: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileConfig {
    werbot_path: Option<PathBuf>,
    terminal: Option<Vec<String>>,
    poll_seconds: Option<u64>,
    theme: Option<Theme>,
    lightweight: Option<bool>,
    logging: Option<bool>,
    default_server: Option<String>,
}

#[derive(Serialize)]
struct SavedConfig<'a> {
    werbot_path: &'a Path,
    #[serde(skip_serializing_if = "Option::is_none")]
    terminal: Option<&'a Vec<String>>,
    poll_seconds: u64,
    theme: Theme,
    lightweight: bool,
    logging: bool,
    default_server: &'a str,
}

pub fn dir() -> Option<PathBuf> {
    dirs::config_dir().map(|dir| dir.join("werbot-tray"))
}

pub fn path(dir: &Path) -> PathBuf {
    dir.join("config.json")
}

pub fn load(dir: &Path, exe: &Path) -> Result<Config, String> {
    let path = path(dir);
    let file = match std::fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str(&text).map_err(|err| format!("config.json: {err}"))?,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => FileConfig {
            werbot_path: None,
            terminal: None,
            poll_seconds: None,
            theme: None,
            lightweight: None,
            logging: None,
            default_server: None,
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
    if poll_seconds > 3600 {
        return Err("poll_seconds must be at most 3600".to_string());
    }
    let default_server = match file.default_server {
        Some(server) => {
            crate::login::normalize(&server).map_err(|err| format!("default_server: {err}"))?
        }
        None => crate::login::CLOUD.to_string(),
    };
    Ok(Config {
        werbot_path,
        terminal: file.terminal,
        poll_seconds,
        theme: file.theme.unwrap_or_default(),
        lightweight: file.lightweight.unwrap_or(false),
        logging: file.logging.unwrap_or(true),
        default_server,
    })
}

pub fn save(dir: &Path, cfg: &Config) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|err| format!("{}: {err}", dir.display()))?;
    let target = path(dir);
    let tmp = dir.join("config.json.tmp");
    let body = SavedConfig {
        werbot_path: &cfg.werbot_path,
        terminal: cfg.terminal.as_ref(),
        poll_seconds: cfg.poll_seconds,
        theme: cfg.theme,
        lightweight: cfg.lightweight,
        logging: cfg.logging,
        default_server: &cfg.default_server,
    };
    let text = serde_json::to_vec_pretty(&body).map_err(|err| format!("config.json: {err}"))?;

    let mut options = std::fs::OpenOptions::new();
    options.create(true).truncate(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let written = options.open(&tmp).and_then(|mut file| {
        file.write_all(&text)?;
        file.sync_all()?;
        std::fs::rename(&tmp, &target)
    });
    if let Err(err) = written {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("{}: {err}", tmp.display()));
    }
    Ok(())
}

#[cfg(test)]
#[path = "config/tests.rs"]
mod tests;
