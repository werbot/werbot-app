use std::io::{BufRead, BufReader, Read};
use std::process::Stdio;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::cli::{Cli, classify, next_wait};
use crate::term;

pub const CLOUD: &str = "https://werbot.net";
pub const TIMEOUT: Duration = Duration::from_secs(10 * 60);
const WAIT_STEP: Duration = Duration::from_millis(25);
const WAIT_MAX: Duration = Duration::from_millis(500);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    Form,
    Waiting,
    Error,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum AuthMode {
    Add,
    Relogin,
    Switch,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mode {
    Login { org: Option<String> },
    Switch { org: String },
}

impl Mode {
    pub fn args(&self) -> Vec<&str> {
        match self {
            Self::Login { org: Some(org) } => vec!["login", "--org", org],
            Self::Login { org: None } => vec!["login"],
            Self::Switch { org } => vec!["org", "switch", org],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Auth {
    pub server: String,
    pub phase: Phase,
    pub url: Option<String>,
    pub error: Option<String>,
    pub mode: AuthMode,
    pub org: Option<String>,
    pub org_name: Option<String>,
}

impl Auth {
    pub fn form(server: impl Into<String>) -> Self {
        Self {
            server: server.into(),
            phase: Phase::Form,
            url: None,
            error: None,
            mode: AuthMode::Add,
            org: None,
            org_name: None,
        }
    }

    pub fn waiting(server: String) -> Self {
        Self {
            server,
            phase: Phase::Waiting,
            url: None,
            error: None,
            mode: AuthMode::Add,
            org: None,
            org_name: None,
        }
    }

    pub fn switch(
        server: impl Into<String>,
        org: impl Into<String>,
        org_name: Option<String>,
    ) -> Self {
        Self {
            server: server.into(),
            phase: Phase::Waiting,
            url: None,
            error: None,
            mode: AuthMode::Switch,
            org: Some(org.into()),
            org_name,
        }
    }

    pub fn with_mode(mut self, mode: AuthMode, org: Option<String>) -> Self {
        self.mode = mode;
        self.org = org
            .map(|org| org.trim().to_string())
            .filter(|org| !org.is_empty());
        self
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
    let server = server.trim_end_matches('/').to_string();
    if !term::valid_server(&server) || server.len() > 2048 {
        return Err("Enter a server URL like https://server.example.com".to_string());
    }
    Ok(server)
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Url(String),
    Done(Result<(), String>),
}

pub struct Job {
    cancel: Sender<()>,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl Drop for Job {
    fn drop(&mut self) {
        let _ = self.cancel.send(());
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

pub fn spawn<F>(cli: Cli, server: String, mode: Mode, send: F) -> Job
where
    F: Fn(Event) + Send + Sync + 'static,
{
    spawn_with_timeout(cli, server, mode, TIMEOUT, send)
}

fn spawn_with_timeout<F>(cli: Cli, server: String, mode: Mode, timeout: Duration, send: F) -> Job
where
    F: Fn(Event) + Send + Sync + 'static,
{
    let (cancel, cancelled) = mpsc::channel();
    let send = Arc::new(send);
    let worker = std::thread::spawn(move || run(cli, server, mode, cancelled, send, timeout));
    Job {
        cancel,
        worker: Some(worker),
    }
}

fn run<F>(
    cli: Cli,
    server: String,
    mode: Mode,
    cancelled: Receiver<()>,
    send: Arc<F>,
    timeout: Duration,
) where
    F: Fn(Event) + Send + Sync + 'static,
{
    let args = mode.args();
    let mut child = match cli
        .command(Some(&server), &args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(child) => child,
        Err(err) => {
            send(Event::Done(Err(format!(
                "cannot start werbot login: {err}"
            ))));
            return;
        }
    };

    if let Some(stdout) = child.stdout.take() {
        let send = Arc::clone(&send);
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if let Some(url) = parse_sign_in(&line) {
                    send(Event::Url(url));
                }
            }
        });
    }

    let stderr = child.stderr.take().map(|mut pipe| {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = pipe.read_to_end(&mut buf);
            buf
        })
    });

    let deadline = Instant::now() + timeout;
    let mut step = WAIT_STEP;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {}
            Err(err) => {
                let _ = child.kill();
                let _ = child.wait();
                send(Event::Done(Err(err.to_string())));
                return;
            }
        }
        let now = Instant::now();
        if now >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            send(Event::Done(Err("sign-in timed out".to_string())));
            return;
        }
        let wait = step.min(deadline - now);
        match cancelled.recv_timeout(wait) {
            Ok(()) | Err(RecvTimeoutError::Disconnected) => {
                let _ = child.kill();
                let _ = child.wait();
                return;
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
        step = next_wait(step, WAIT_MAX);
    };

    let stderr = stderr
        .and_then(|reader| reader.join().ok())
        .unwrap_or_default();
    if status.success() {
        send(Event::Done(Ok(())));
    } else {
        let message = classify(&String::from_utf8_lossy(&stderr)).to_string();
        let message = if message.is_empty() {
            "sign-in failed".to_string()
        } else {
            message
        };
        send(Event::Done(Err(message)));
    }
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
