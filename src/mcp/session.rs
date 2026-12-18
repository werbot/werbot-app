use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, SyncSender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::cli::Cli;

const REQUEST_TIMEOUT: Duration = Duration::from_secs(620);
const SHUTDOWN_WAIT: Duration = Duration::from_secs(2);
const WAIT_STEP: Duration = Duration::from_millis(10);
const MAX_IGNORED: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum RequestError {
    Cancelled,
    Closed,
    TimedOut,
    Duplicate,
    Write(String),
}

struct Pending {
    waiters: HashMap<String, SyncSender<Result<Value, RequestError>>>,
    ignored: VecDeque<String>,
}

pub(super) struct Session {
    stdin: Mutex<Option<ChildStdin>>,
    child: Mutex<Option<Child>>,
    pending: Mutex<Pending>,
    closed: AtomicBool,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|err| err.into_inner())
}

pub(super) fn spawn(
    cli: &Cli,
    on_exit: impl Fn() + Send + Sync + 'static,
) -> Result<Arc<Session>, String> {
    let mut command = cli.command(None, &["mcp"]);
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = Cli::spawn(&mut command).map_err(|err| err.to_string())?;
    let stdin = child.stdin.take();
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let session = Arc::new(Session {
        stdin: Mutex::new(stdin),
        child: Mutex::new(Some(child)),
        pending: Mutex::new(Pending {
            waiters: HashMap::new(),
            ignored: VecDeque::new(),
        }),
        closed: AtomicBool::new(false),
    });

    if let Some(stderr) = stderr {
        std::thread::spawn(move || for _ in BufReader::new(stderr).lines() {});
    }
    let reader = Arc::clone(&session);
    std::thread::spawn(move || {
        if let Some(stdout) = stdout {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                let Ok(value) = serde_json::from_str::<Value>(&line) else {
                    continue;
                };
                if value.get("method").is_some() {
                    continue;
                }
                let Some(id) = value.get("id") else { continue };
                let Ok(key) = serde_json::to_string(id) else {
                    continue;
                };
                let sender = {
                    let mut pending = lock(&reader.pending);
                    if let Some(index) = pending.ignored.iter().position(|ignored| ignored == &key)
                    {
                        pending.ignored.remove(index);
                        continue;
                    }
                    pending.waiters.remove(&key)
                };
                if let Some(sender) = sender {
                    let _ = sender.send(Ok(value));
                }
            }
        }
        reader.closed.store(true, Ordering::SeqCst);
        reader.fail_pending(RequestError::Closed);
        if let Ok(mut stdin) = reader.stdin.try_lock() {
            let _ = stdin.take();
        }
        let child = lock(&reader.child).take();
        if let Some(mut child) = child {
            if !wait_child(&mut child, SHUTDOWN_WAIT) {
                let _ = child.kill();
            }
            let _ = child.wait();
        }
        crate::log::info("mcp session ended");
        on_exit();
    });
    Ok(session)
}

impl Session {
    pub(super) fn request(&self, id: &Value, message: &Value) -> Result<Value, RequestError> {
        if self.closed.load(Ordering::SeqCst) {
            return Err(RequestError::Closed);
        }
        let key = serde_json::to_string(id).map_err(|err| RequestError::Write(err.to_string()))?;
        let (sender, receiver) = mpsc::sync_channel(1);
        {
            let mut pending = lock(&self.pending);
            if pending.waiters.contains_key(&key) || pending.ignored.contains(&key) {
                return Err(RequestError::Duplicate);
            }
            pending.waiters.insert(key.clone(), sender);
        }
        if self.closed.load(Ordering::SeqCst) {
            let _ = lock(&self.pending).waiters.remove(&key);
            return Err(RequestError::Closed);
        }
        let line = match serde_json::to_string(message) {
            Ok(line) => line,
            Err(err) => {
                let _ = lock(&self.pending).waiters.remove(&key);
                return Err(RequestError::Write(err.to_string()));
            }
        };
        let written = {
            let mut stdin = lock(&self.stdin);
            match stdin.as_mut() {
                Some(pipe) => pipe
                    .write_all(line.as_bytes())
                    .and_then(|()| pipe.write_all(b"\n"))
                    .and_then(|()| pipe.flush()),
                None => Err(std::io::Error::new(
                    std::io::ErrorKind::NotConnected,
                    "stdin is closed",
                )),
            }
        };
        if let Err(err) = written {
            let _ = lock(&self.pending).waiters.remove(&key);
            if self.closed.load(Ordering::SeqCst) {
                return Err(RequestError::Closed);
            }
            return Err(RequestError::Write(err.to_string()));
        }
        match receiver.recv_timeout(REQUEST_TIMEOUT) {
            Ok(result) => result,
            Err(RecvTimeoutError::Timeout) => {
                let mut pending = lock(&self.pending);
                if pending.waiters.remove(&key).is_some() {
                    remember_ignored(&mut pending.ignored, key);
                }
                Err(RequestError::TimedOut)
            }
            Err(RecvTimeoutError::Disconnected) => {
                let _ = lock(&self.pending).waiters.remove(&key);
                Err(RequestError::Closed)
            }
        }
    }

    pub(super) fn notify(&self, message: &Value) -> Result<(), String> {
        if self.closed.load(Ordering::SeqCst) {
            return Err("session is closed".to_string());
        }
        let line = serde_json::to_string(message).map_err(|err| err.to_string())?;
        let mut stdin = lock(&self.stdin);
        let pipe = stdin
            .as_mut()
            .ok_or_else(|| "session is closed".to_string())?;
        pipe.write_all(line.as_bytes())
            .and_then(|()| pipe.write_all(b"\n"))
            .and_then(|()| pipe.flush())
            .map_err(|err| err.to_string())
    }

    pub(super) fn cancel(&self, id: &Value) {
        let Ok(key) = serde_json::to_string(id) else {
            return;
        };
        let sender = {
            let mut pending = lock(&self.pending);
            let Some(sender) = pending.waiters.remove(&key) else {
                return;
            };
            remember_ignored(&mut pending.ignored, key);
            sender
        };
        let _ = sender.send(Err(RequestError::Cancelled));
    }

    pub(super) fn shutdown(&self) {
        self.closed.store(true, Ordering::SeqCst);
        // A blocked writer may hold stdin; killing the child below unblocks it.
        if let Ok(mut stdin) = self.stdin.try_lock() {
            let _ = stdin.take();
        }
        self.fail_pending(RequestError::Closed);
        let child = lock(&self.child).take();
        if let Some(mut child) = child
            && !wait_child(&mut child, SHUTDOWN_WAIT)
        {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    pub(super) fn is_closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }

    fn fail_pending(&self, error: RequestError) {
        let waiters = {
            let mut pending = lock(&self.pending);
            pending.ignored.clear();
            pending
                .waiters
                .drain()
                .map(|(_, sender)| sender)
                .collect::<Vec<_>>()
        };
        for sender in waiters {
            let _ = sender.send(Err(error.clone()));
        }
    }
}

fn remember_ignored(ignored: &mut VecDeque<String>, key: String) {
    if ignored.contains(&key) {
        return;
    }
    if ignored.len() >= MAX_IGNORED {
        ignored.pop_front();
    }
    ignored.push_back(key);
}

fn wait_child(child: &mut Child, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return true,
            Ok(None) if Instant::now() >= deadline => return false,
            Ok(None) => std::thread::sleep(WAIT_STEP),
            Err(_) => return false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignored_tombstones_are_bounded() {
        let mut ignored = VecDeque::new();
        for index in 0..MAX_IGNORED {
            remember_ignored(&mut ignored, index.to_string());
        }
        remember_ignored(&mut ignored, "new".to_string());
        assert_eq!(ignored.len(), MAX_IGNORED);
        assert!(!ignored.contains(&"0".to_string()));
        assert!(ignored.contains(&"new".to_string()));
    }
}
