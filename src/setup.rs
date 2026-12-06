use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::cli::Cli;

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    Detecting,
    Missing,
    Old,
    Error,
    Ready,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Detected {
    pub path: PathBuf,
    pub version: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum DetectError {
    NotFound,
    Missing { path: PathBuf },
    NotExecutable { path: PathBuf },
    Old { path: PathBuf, version: String },
    Failed { path: PathBuf, message: String },
}

impl DetectError {
    pub fn phase(&self) -> Phase {
        match self {
            Self::NotFound | Self::Missing { .. } => Phase::Missing,
            Self::Old { .. } => Phase::Old,
            Self::NotExecutable { .. } | Self::Failed { .. } => Phase::Error,
        }
    }

    pub fn path(&self) -> Option<&Path> {
        match self {
            Self::NotFound => None,
            Self::Missing { path }
            | Self::NotExecutable { path }
            | Self::Old { path, .. }
            | Self::Failed { path, .. } => Some(path),
        }
    }

    pub fn version(&self) -> Option<&str> {
        match self {
            Self::Old { version, .. } => Some(version),
            _ => None,
        }
    }

    pub fn message(&self) -> String {
        match self {
            Self::NotFound => "werbot was not found".to_string(),
            Self::Missing { path } => format!("werbot was not found at {}", path.display()),
            Self::NotExecutable { path } => format!("{} is not executable", path.display()),
            Self::Old { path, .. } => format!(
                "{} is older than required: {}",
                path.display(),
                self.version().unwrap_or_default().trim()
            ),
            Self::Failed { path, message } => format!("{}: {message}", path.display()),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum SetupEvent {
    Detected(Result<Detected, DetectError>),
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WerbotView {
    pub state: Phase,
    pub path: Option<String>,
    pub version: Option<String>,
    pub message: Option<String>,
}

pub struct Setup {
    phase: Phase,
    detected: Option<Detected>,
    path: Option<PathBuf>,
    message: Option<String>,
}

impl Setup {
    pub fn found(found: Detected) -> Self {
        Self {
            phase: Phase::Ready,
            path: Some(found.path.clone()),
            detected: Some(found),
            message: None,
        }
    }

    pub fn detecting() -> Self {
        Self {
            phase: Phase::Detecting,
            detected: None,
            path: None,
            message: None,
        }
    }

    pub fn set_detection(&mut self, result: Result<Detected, DetectError>) {
        match result {
            Ok(found) => *self = Self::found(found),
            Err(error) => {
                self.phase = error.phase();
                self.detected = None;
                self.path = error.path().map(Path::to_path_buf);
                self.message = Some(error.message());
            }
        }
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn ready(&self) -> bool {
        self.phase == Phase::Ready
    }

    pub fn cli(&self) -> Option<Cli> {
        if !self.ready() {
            return None;
        }
        self.detected
            .as_ref()
            .map(|found| Cli::new(found.path.clone()))
    }

    pub fn view(&self) -> WerbotView {
        match &self.detected {
            Some(found) => WerbotView {
                state: self.phase,
                path: Some(found.path.display().to_string()),
                version: Some(found.version.clone()),
                message: None,
            },
            None => WerbotView {
                state: self.phase,
                path: self.path.as_ref().map(|path| path.display().to_string()),
                version: None,
                message: self.message.clone(),
            },
        }
    }
}

#[cfg(test)]
#[path = "setup/tests.rs"]
mod tests;
