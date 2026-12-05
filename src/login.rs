use serde::Serialize;

use crate::term;

pub const CLOUD: &str = "https://werbot.net";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    Form,
    Waiting,
    Error,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Auth {
    pub server: String,
    pub phase: Phase,
    pub url: Option<String>,
    pub error: Option<String>,
}

impl Auth {
    pub fn form(server: impl Into<String>) -> Self {
        Self {
            server: server.into(),
            phase: Phase::Form,
            url: None,
            error: None,
        }
    }

    pub fn waiting(server: String) -> Self {
        Self {
            server,
            phase: Phase::Waiting,
            url: None,
            error: None,
        }
    }

    pub fn fail(&mut self, error: impl Into<String>) {
        self.phase = Phase::Error;
        self.url = None;
        self.error = Some(error.into());
    }
}

pub fn normalize(input: &str) -> Result<String, String> {
    let input = input.trim();
    if input.is_empty() {
        return Err("Enter a server URL".to_string());
    }
    let server = if input.contains("://") {
        input.to_string()
    } else {
        format!("https://{input}")
    };
    let server = server.strip_suffix('/').unwrap_or(&server).to_string();
    if !term::valid_server(&server) || server.len() > 2048 {
        return Err("Enter a server URL like https://werbot.net".to_string());
    }
    Ok(server)
}

pub fn parse_sign_in(line: &str) -> Option<String> {
    let line = line.trim();
    for prefix in [
        "Opening the browser to log in: ",
        "Open this URL in a browser: ",
    ] {
        if let Some(url) = line.strip_prefix(prefix) {
            let url = url.trim();
            if url.starts_with("https://") || url.starts_with("http://") {
                return Some(url.to_string());
            }
        }
    }
    None
}

#[cfg(test)]
#[path = "login/tests.rs"]
mod tests;
