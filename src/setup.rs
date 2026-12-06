use std::path::PathBuf;

use serde::Serialize;

use crate::cli::Cli;

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    Ready,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Detected {
    pub path: PathBuf,
    pub version: String,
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
    detected: Option<Detected>,
}

impl Setup {
    pub fn found(found: Detected) -> Self {
        Self {
            detected: Some(found),
        }
    }

    pub fn ready(&self) -> bool {
        self.detected.is_some()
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
                state: Phase::Ready,
                path: Some(found.path.display().to_string()),
                version: Some(found.version.clone()),
                message: None,
            },
            None => WerbotView {
                state: Phase::Ready,
                path: None,
                version: None,
                message: None,
            },
        }
    }
}

#[cfg(test)]
#[path = "setup/tests.rs"]
mod tests;
