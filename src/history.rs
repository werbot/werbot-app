use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

pub const LIMIT: usize = 500;
pub const FILE: &str = "history.json";
const TEMP_FILE: &str = "history.json.tmp";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Open,
    Request,
    Tunnel,
    Kube,
}

impl Action {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Request => "request",
            Self::Tunnel => "tunnel",
            Self::Kube => "kube",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Completed,
    Stopped,
    Error,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Completed => "completed",
            Self::Stopped => "stopped",
            Self::Error => "error",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub server: String,
    pub resource: String,
    pub action: Action,
    pub started_at: u64,
    pub ended_at: u64,
    pub status: Status,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pending {
    pub server: String,
    pub resource: String,
    pub action: Action,
    pub started_at: u64,
}

impl Pending {
    pub fn finish(self, status: Status, ended_at: u64) -> Entry {
        Entry {
            server: self.server,
            resource: self.resource,
            action: self.action,
            started_at: self.started_at,
            ended_at: ended_at.max(self.started_at),
            status,
        }
    }
}

#[derive(Debug)]
pub struct History {
    path: PathBuf,
    entries: Vec<Entry>,
}

impl History {
    pub fn load(path: PathBuf) -> Result<Self, String> {
        let entries = match std::fs::read_to_string(&path) {
            Ok(text) => {
                let mut entries: Vec<Entry> =
                    serde_json::from_str(&text).map_err(|err| format!("{FILE}: {err}"))?;
                entries.truncate(LIMIT);
                entries
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(err) => return Err(format!("{}: {err}", path.display())),
        };
        Ok(Self { path, entries })
    }

    pub fn empty(path: PathBuf) -> Self {
        Self {
            path,
            entries: Vec::new(),
        }
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn record(&mut self, entry: Entry) -> Result<(), String> {
        self.entries.insert(0, entry);
        self.entries.truncate(LIMIT);
        self.save()
    }

    pub fn clear(&mut self) -> Result<(), String> {
        self.entries.clear();
        self.save()
    }

    fn save(&self) -> Result<(), String> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|err| format!("{}: {err}", parent.display()))?;
        }
        let tmp = self.path.with_file_name(TEMP_FILE);
        let text =
            serde_json::to_vec_pretty(&self.entries).map_err(|err| format!("{FILE}: {err}"))?;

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
            std::fs::rename(&tmp, &self.path)
        });
        if let Err(err) = written {
            let _ = std::fs::remove_file(&tmp);
            return Err(format!("{}: {err}", tmp.display()));
        }
        Ok(())
    }
}

pub fn path(dir: &Path) -> PathBuf {
    dir.join(FILE)
}

pub fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or_default()
}

#[cfg(test)]
#[path = "history/tests.rs"]
mod tests;
