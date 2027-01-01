use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use sha2::{Digest, Sha256};

use crate::cli::Cli;
use crate::term;

const WATCH_INTERVAL: Duration = Duration::from_secs(1);
const TOKEN_BYTES: usize = 16;
const TOKEN_ATTEMPTS: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionAction {
    Open,
    Request,
    KubeLogin,
}

impl SessionAction {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Request => "request",
            Self::KubeLogin => "kube_login",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    pub id: u64,
    pub server: String,
    pub resource: String,
    pub action: SessionAction,
    pub started_at: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SessionEvent {
    Ended { id: u64 },
}

struct Entry {
    session: Session,
    marker: PathBuf,
    pid: PathBuf,
    files: Vec<PathBuf>,
}

pub struct Sessions {
    root: PathBuf,
    next_id: u64,
    entries: HashMap<u64, Entry>,
    watch: Option<Sender<(u64, PathBuf)>>,
    send: Arc<dyn Fn(SessionEvent) + Send + Sync>,
}

impl Sessions {
    pub fn new(root: PathBuf, send: impl Fn(SessionEvent) + Send + Sync + 'static) -> Self {
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::create_dir_all(&root);
        Self {
            root,
            next_id: 1,
            entries: HashMap::new(),
            watch: None,
            send: Arc::new(send),
        }
    }

    pub fn start(
        &mut self,
        terminal: Option<&[String]>,
        cli: &Cli,
        server: &str,
        resource: &str,
        action: SessionAction,
    ) -> Result<u64, String> {
        self.start_with(cli, server, resource, action, |script| {
            term::open(terminal, script, None, &[])
        })
    }

    fn start_with(
        &mut self,
        cli: &Cli,
        server: &str,
        resource: &str,
        action: SessionAction,
        spawn: impl FnOnce(&Path) -> Result<(), String>,
    ) -> Result<u64, String> {
        if !term::valid_server(server) {
            return Err("invalid server".to_string());
        }
        if !term::valid_name(resource) {
            return Err("invalid resource name".to_string());
        }
        std::fs::create_dir_all(&self.root).map_err(|err| err.to_string())?;

        let id = self.next_id;
        let token = session_token(&self.root)?;
        let marker = self.root.join(format!("{token}.marker"));
        let pid = self.root.join(format!("{token}.pid"));
        let args: Vec<&str> = match action {
            SessionAction::Open => vec!["ssh", resource],
            SessionAction::Request => vec!["request", resource],
            SessionAction::KubeLogin => vec!["kube", "login", resource],
        };

        let (script, extra, written) = if cfg!(windows) {
            let script = self.root.join(format!("{token}.cmd"));
            let ps1 = self.root.join(format!("{token}.ps1"));
            let (cmd, powershell) = windows_scripts(&marker, &pid, &ps1, cli.path(), server, &args);
            let written =
                std::fs::write(&script, cmd).and_then(|_| std::fs::write(&ps1, powershell));
            (script, Some(ps1), written)
        } else {
            let script = self.root.join(format!("{token}.sh"));
            let content = unix_script(&marker, &pid, cli.path(), server, &args);
            let written = std::fs::write(&script, content).and_then(|_| set_exec(&script));
            (script, None, written)
        };

        let mut files = vec![script.clone(), marker.clone(), pid.clone()];
        if let Some(extra) = &extra {
            files.push(extra.clone());
        }
        let cleanup = || {
            for path in &files {
                let _ = std::fs::remove_file(path);
            }
        };

        if let Err(err) = written {
            cleanup();
            return Err(err.to_string());
        }
        if let Err(err) = std::fs::write(&marker, b"") {
            cleanup();
            return Err(err.to_string());
        }
        if let Err(err) = spawn(&script) {
            cleanup();
            return Err(err);
        }

        let session = Session {
            id,
            server: server.to_string(),
            resource: resource.to_string(),
            action,
            started_at: now_secs(),
        };
        self.next_id = id + 1;
        self.entries.insert(
            id,
            Entry {
                session: session.clone(),
                marker: marker.clone(),
                pid,
                files,
            },
        );
        self.watch(id, marker);
        Ok(id)
    }

    fn watch(&mut self, id: u64, marker: PathBuf) {
        if self.watch.is_none() {
            let (tx, rx) = mpsc::channel();
            let send = Arc::clone(&self.send);
            std::thread::spawn(move || watch_sessions(rx, send));
            self.watch = Some(tx);
        }
        if let Some(tx) = &self.watch {
            let _ = tx.send((id, marker));
        }
    }

    pub fn stop(&mut self, id: u64) -> Option<Session> {
        let entry = self.entries.remove(&id)?;
        stop_process(&entry.pid);
        let _ = std::fs::remove_file(&entry.marker);
        remove_files(&entry);
        Some(entry.session)
    }

    pub fn on_event(&mut self, event: &SessionEvent) -> Option<Session> {
        match event {
            SessionEvent::Ended { id } => {
                let entry = self.entries.remove(id)?;
                remove_files(&entry);
                Some(entry.session)
            }
        }
    }

    pub fn list(&self) -> Vec<Session> {
        let mut sessions: Vec<Session> = self
            .entries
            .values()
            .map(|entry| entry.session.clone())
            .collect();
        sessions.sort_by_key(|session| session.id);
        sessions
    }
}

fn remove_files(entry: &Entry) {
    for path in &entry.files {
        let _ = std::fs::remove_file(path);
    }
}

fn watch_sessions(rx: Receiver<(u64, PathBuf)>, send: Arc<dyn Fn(SessionEvent) + Send + Sync>) {
    let mut markers: Vec<(u64, PathBuf)> = Vec::new();
    loop {
        if markers.is_empty() {
            match rx.recv() {
                Ok(entry) => markers.push(entry),
                Err(_) => break,
            }
        } else {
            match rx.recv_timeout(WATCH_INTERVAL) {
                Ok(entry) => markers.push(entry),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        let mut ended = Vec::new();
        markers.retain(|(id, marker)| {
            if marker.exists() {
                true
            } else {
                ended.push(*id);
                false
            }
        });
        for id in ended {
            send(SessionEvent::Ended { id });
        }
    }
}

fn session_token(root: &Path) -> Result<String, String> {
    for _ in 0..TOKEN_ATTEMPTS {
        let mut seed = [0_u8; TOKEN_BYTES];
        getrandom::fill(&mut seed).map_err(|err| format!("session token: {err}"))?;
        let mut hasher = Sha256::new();
        hasher.update(seed);
        let digest = hasher.finalize();
        let token = hex(&digest[..TOKEN_BYTES]);
        if !root.join(format!("{token}.marker")).exists() {
            return Ok(token);
        }
    }
    Err("could not allocate a unique session file name".to_string())
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;

    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(text, "{byte:02x}");
    }
    text
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or_default()
}

#[cfg(unix)]
fn set_exec(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;

    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))
}

#[cfg(not(unix))]
fn set_exec(_path: &Path) -> std::io::Result<()> {
    Ok(())
}

#[cfg(unix)]
fn stop_process(pidfile: &Path) {
    let Ok(text) = std::fs::read_to_string(pidfile) else {
        return;
    };
    let Ok(pid) = text.trim().parse::<i32>() else {
        return;
    };
    if pid > 1 {
        // SAFETY: kill with a parsed positive pid and SIGTERM has no memory side effects.
        unsafe {
            libc::kill(pid, libc::SIGTERM);
        }
    }
}

#[cfg(windows)]
fn stop_process(pidfile: &Path) {
    let Ok(text) = std::fs::read_to_string(pidfile) else {
        return;
    };
    let Ok(pid) = text.trim().parse::<u32>() else {
        return;
    };
    let _ = std::process::Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/T", "/F"])
        .status();
}

fn unix_script(marker: &Path, pid: &Path, cli: &Path, server: &str, args: &[&str]) -> String {
    let marker = term::sh_quote(&marker.to_string_lossy());
    let pid = term::sh_quote(&pid.to_string_lossy());
    let cli = term::sh_quote(&cli.to_string_lossy());
    let server = term::sh_quote(server);
    let args = args
        .iter()
        .map(|arg| format!(" {}", term::sh_quote(arg)))
        .collect::<String>();
    format!(
        "#!/bin/sh\n\
marker={marker}\n\
pidfile={pid}\n\
if [ ! -f \"$marker\" ]; then\n\
  exit 0\n\
fi\n\
child=\n\
cleanup() {{\n\
  if [ -n \"$child\" ]; then\n\
    kill \"$child\" 2>/dev/null\n\
    child=\n\
  fi\n\
  rm -f \"$marker\" \"$pidfile\"\n\
}}\n\
trap 'cleanup; exit 143' TERM\n\
trap 'cleanup; exit 130' INT\n\
trap 'cleanup; exit 129' HUP\n\
trap cleanup EXIT\n\
echo $$ > \"$pidfile\"\n\
if [ ! -f \"$marker\" ]; then\n\
  rm -f \"$pidfile\"\n\
  exit 0\n\
fi\n\
exec 3<&0\n\
env WERBOT_SERVER={server} {cli}{args} <&3 3<&- &\n\
child=$!\n\
wait \"$child\"\n"
    )
}

#[allow(clippy::too_many_arguments)]
fn windows_scripts(
    marker: &Path,
    pid: &Path,
    ps1: &Path,
    cli: &Path,
    server: &str,
    args: &[&str],
) -> (String, String) {
    let cmd = format!(
        "@echo off\r\npowershell -NoProfile -ExecutionPolicy Bypass -File \"{}\"\r\n",
        ps1.to_string_lossy().replace('%', "%%")
    );
    let args = args
        .iter()
        .map(|arg| format!(" {}", ps_quote(arg)))
        .collect::<String>();
    let powershell = format!(
        "$marker = {marker}\r\n\
$pidFile = {pid}\r\n\
if (-not (Test-Path -LiteralPath $marker)) {{ exit 0 }}\r\n\
Set-Content -LiteralPath $pidFile -Value $PID\r\n\
if (-not (Test-Path -LiteralPath $marker)) {{\r\n\
  Remove-Item -LiteralPath $pidFile -Force -ErrorAction SilentlyContinue\r\n\
  exit 0\r\n\
}}\r\n\
try {{\r\n\
  $env:WERBOT_SERVER = {server}\r\n\
  & {cli}{args}\r\n\
}} finally {{\r\n\
  Remove-Item -LiteralPath $marker, $pidFile -Force -ErrorAction SilentlyContinue\r\n\
}}\r\n",
        marker = ps_quote(&marker.to_string_lossy()),
        pid = ps_quote(&pid.to_string_lossy()),
        server = ps_quote(server),
        cli = ps_quote(&cli.to_string_lossy()),
    );
    (cmd, powershell)
}

fn ps_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

#[cfg(test)]
#[path = "sessions/tests.rs"]
mod tests;
