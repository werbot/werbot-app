mod handler;
mod http;
mod session;

use std::collections::HashMap;
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use crate::cli::Cli;
use crate::state::{McpState, McpView};

struct Running {
    port: u16,
    requested_port: u16,
    cli_path: PathBuf,
    shared: Arc<handler::Shared>,
    handle: Option<JoinHandle<()>>,
    fatal: Arc<Mutex<Option<String>>>,
}

fn fatal_error(running: &Running) -> Option<String> {
    running
        .fatal
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .clone()
}

pub struct McpServer {
    error: Option<String>,
    running: Option<Running>,
}

pub fn url(port: u16) -> String {
    format!("http://127.0.0.1:{port}/mcp")
}

impl McpServer {
    pub fn new() -> Self {
        Self {
            error: None,
            running: None,
        }
    }

    pub fn start(&mut self, cli: &Cli, port: u16) -> Result<u16, String> {
        self.stop();
        let listener = TcpListener::bind(("127.0.0.1", port))
            .and_then(|listener| listener.set_nonblocking(true).map(|()| listener));
        let listener = match listener {
            Ok(listener) => listener,
            Err(err) => {
                let message = err.to_string();
                self.error = Some(message.clone());
                return Err(message);
            }
        };
        let actual_port = match listener.local_addr() {
            Ok(addr) => addr.port(),
            Err(err) => {
                let message = err.to_string();
                self.error = Some(message.clone());
                return Err(message);
            }
        };
        let shared = Arc::new(handler::Shared {
            cli: cli.clone(),
            port: actual_port,
            sessions: Mutex::new(HashMap::new()),
            stop: AtomicBool::new(false),
        });
        let thread_shared = Arc::clone(&shared);
        let fatal = Arc::new(Mutex::new(None));
        let thread_fatal = Arc::clone(&fatal);
        let handle = std::thread::spawn(move || {
            handler::serve_with(listener, thread_shared, move |message| {
                crate::log::error(format!("mcp server: {message}"));
                *thread_fatal.lock().unwrap_or_else(|err| err.into_inner()) = Some(message);
            });
        });
        self.running = Some(Running {
            port: actual_port,
            requested_port: port,
            cli_path: cli.path().to_path_buf(),
            shared,
            handle: Some(handle),
            fatal,
        });
        self.error = None;
        Ok(actual_port)
    }

    pub fn stop(&mut self) {
        if let Some(mut running) = self.running.take() {
            running.shared.stop.store(true, Ordering::SeqCst);
            if let Some(handle) = running.handle.take() {
                let _ = handle.join();
            }
            handler::stop_sessions(&running.shared);
        }
        self.error = None;
    }

    pub fn fail(&mut self, message: impl Into<String>) {
        self.stop();
        self.error = Some(message.into());
    }

    pub fn is_running(&self, cli: &Cli, port: u16) -> bool {
        self.running.as_ref().is_some_and(|running| {
            running.cli_path == cli.path()
                && (running.port == port || running.requested_port == port)
                && fatal_error(running).is_none()
        })
    }

    pub fn view(&self, enabled: bool, port: u16) -> McpView {
        let fatal = self.running.as_ref().and_then(fatal_error);
        let recorded = self.error.clone().or(fatal);
        let state = if !enabled {
            McpState::Off
        } else if recorded.is_some() {
            McpState::Error
        } else if self.running.is_some() {
            McpState::Running
        } else {
            McpState::Off
        };
        McpView {
            enabled,
            port,
            url: url(port),
            state,
            error: if state == McpState::Error {
                recorded
            } else {
                None
            },
        }
    }
}

impl Drop for McpServer {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
#[path = "mcp/tests.rs"]
mod tests;
