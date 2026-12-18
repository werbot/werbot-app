use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const DEFAULT_MCP_PORT: u16 = 43188;
pub const MIN_MCP_PORT: u16 = 1024;
pub const MAX_MCP_PORT: u16 = 65535;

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
    pub werbot_path: Option<PathBuf>,
    pub terminal: Option<Vec<String>>,
    pub poll_seconds: u64,
    pub theme: Theme,
    pub lightweight: bool,
    pub logging: bool,
    pub mcp_enabled: bool,
    pub mcp_port: u16,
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
    mcp_enabled: Option<bool>,
    mcp_port: Option<u32>,
    // Older releases stored the default server here. Keep accepting the field
    // so existing config files still load, but do not use or save it anymore.
    #[serde(rename = "default_server")]
    _default_server: Option<serde_json::Value>,
}

#[derive(Serialize)]
struct SavedConfig<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    werbot_path: Option<&'a Path>,
    #[serde(skip_serializing_if = "Option::is_none")]
    terminal: Option<&'a Vec<String>>,
    poll_seconds: u64,
    theme: Theme,
    lightweight: bool,
    logging: bool,
    mcp_enabled: bool,
    mcp_port: u16,
}

pub fn dir() -> Option<PathBuf> {
    dirs::config_dir().map(|dir| dir.join("werbot-tray"))
}

pub fn path(dir: &Path) -> PathBuf {
    dir.join("config.json")
}

pub fn load(dir: &Path) -> Result<Config, String> {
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
            mcp_enabled: None,
            mcp_port: None,
            _default_server: None,
        },
        Err(err) => return Err(format!("config.json: {err}")),
    };

    if let Some(werbot_path) = &file.werbot_path
        && !werbot_path.is_absolute()
    {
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
    let mcp_port = file.mcp_port.unwrap_or(u32::from(DEFAULT_MCP_PORT));
    if mcp_port < u32::from(MIN_MCP_PORT) {
        return Err(format!("mcp_port must be at least {MIN_MCP_PORT}"));
    }
    if mcp_port > u32::from(MAX_MCP_PORT) {
        return Err(format!("mcp_port must be at most {MAX_MCP_PORT}"));
    }
    Ok(Config {
        werbot_path: file.werbot_path,
        terminal: file.terminal,
        poll_seconds,
        theme: file.theme.unwrap_or_default(),
        lightweight: file.lightweight.unwrap_or(false),
        logging: file.logging.unwrap_or(true),
        mcp_enabled: file.mcp_enabled.unwrap_or(false),
        mcp_port: mcp_port as u16,
    })
}

pub fn save(dir: &Path, cfg: &Config) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|err| format!("{}: {err}", dir.display()))?;
    let target = path(dir);
    let tmp = dir.join("config.json.tmp");
    let body = SavedConfig {
        werbot_path: cfg.werbot_path.as_deref(),
        terminal: cfg.terminal.as_ref(),
        poll_seconds: cfg.poll_seconds,
        theme: cfg.theme,
        lightweight: cfg.lightweight,
        logging: cfg.logging,
        mcp_enabled: cfg.mcp_enabled,
        mcp_port: cfg.mcp_port,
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
