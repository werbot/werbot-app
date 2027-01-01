use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde::de::DeserializeOwned;

pub const MIN_WERBOT: (u32, u32, u32) = (1, 3, 0);

const CALL_TIMEOUT: Duration = Duration::from_secs(60);
// `status --all` bounds each server to 15 s, so the total grows with the
// number of profiles; allow up to twenty servers instead of one call bound.
const STATUS_TIMEOUT: Duration = Duration::from_secs(5 * 60);
const AUTH_TIMEOUT: Duration = Duration::from_secs(10 * 60);
const WAIT_STEP: Duration = Duration::from_millis(25);
const WAIT_MAX: Duration = Duration::from_millis(250);
// A script being rewritten can be briefly busy; another thread's fork may
// also inherit the write handle, so retry instead of surfacing ETXTBSY.
const BUSY_RETRIES: u32 = 20;
const BUSY_STEP: Duration = Duration::from_millis(10);

pub(crate) fn next_wait(step: Duration, max: Duration) -> Duration {
    step.saturating_mul(2).min(max)
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct Profile {
    pub server: String,
    pub login: String,
    pub state: String,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub organization: Option<String>,
    #[serde(default)]
    pub token_expires: Option<String>,
    #[serde(default)]
    pub certificate_expires: Option<String>,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct Resource {
    pub name: String,
    pub kinds: Vec<String>,
    pub access: String,
    pub requestable: bool,
    #[serde(default, rename = "type")]
    pub resource_type: Option<String>,
    #[serde(default)]
    pub gateway: Option<String>,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct Request {
    pub id: String,
    pub resource: String,
    pub requester: String,
    pub status: String,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct Organization {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub current: bool,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct Organizations {
    pub organizations: Vec<Organization>,
    #[serde(default)]
    pub restricted: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum CliError {
    SessionExpired,
    Failed(String),
    Spawn(String),
    Json(String),
}

impl std::fmt::Display for CliError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SessionExpired => f.write_str("session expired or revoked; run werbot login"),
            Self::Failed(text) | Self::Spawn(text) | Self::Json(text) => f.write_str(text),
        }
    }
}

#[derive(Deserialize)]
struct ProfilesDoc {
    profiles: Vec<Profile>,
}

#[derive(Deserialize)]
struct ResourcesDoc {
    resources: Vec<Resource>,
}

#[derive(Deserialize)]
struct RequestsDoc {
    requests: Vec<Request>,
}

fn parse<T: DeserializeOwned>(doc: &str) -> Result<T, CliError> {
    serde_json::from_str(doc).map_err(|err| CliError::Json(err.to_string()))
}

pub fn classify(stderr: &str) -> CliError {
    if stderr.contains("session expired or revoked") {
        return CliError::SessionExpired;
    }
    let line = stderr
        .lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("")
        .trim();
    CliError::Failed(line.strip_prefix("werbot: ").unwrap_or(line).to_string())
}

pub fn check_version(out: &str, min: (u32, u32, u32), allow_dev: bool) -> Result<(), String> {
    let word = out
        .split_whitespace()
        .nth(1)
        .ok_or_else(|| "unexpected werbot version output".to_string())?;
    if word == "dev" {
        return if allow_dev {
            Ok(())
        } else {
            Err("werbot dev is not accepted by a release build".to_string())
        };
    }
    let version = word.strip_prefix('v').unwrap_or(word);
    let core = version.split('-').next().unwrap_or(version);
    let mut parts = core.split('.');
    let parsed = (|| {
        Some((
            parts.next()?.parse().ok()?,
            parts.next()?.parse().ok()?,
            parts.next()?.parse().ok()?,
        ))
    })();
    match parsed {
        Some(v) if v >= min => Ok(()),
        Some(v) => Err(format!(
            "werbot {}.{}.{} is older than required {}.{}.{}",
            v.0, v.1, v.2, min.0, min.1, min.2
        )),
        None => Err(format!("unexpected werbot version: {word}")),
    }
}

fn read_all(mut pipe: impl Read + Send + 'static) -> std::thread::JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = pipe.read_to_end(&mut buf);
        buf
    })
}

#[derive(Clone)]
pub struct Cli {
    path: PathBuf,
}

impl Cli {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn command(&self, server: Option<&str>, args: &[&str]) -> Command {
        let mut cmd = Command::new(&self.path);
        cmd.args(args).stdin(Stdio::null());
        if let Some(server) = server {
            cmd.env("WERBOT_SERVER", server);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        cmd
    }

    pub(crate) fn spawn(cmd: &mut Command) -> Result<Child, CliError> {
        for _ in 0..BUSY_RETRIES {
            match cmd.spawn() {
                Err(err) if err.kind() == ErrorKind::ExecutableFileBusy => {
                    std::thread::sleep(BUSY_STEP);
                }
                other => return other.map_err(|err| CliError::Spawn(err.to_string())),
            }
        }
        cmd.spawn().map_err(|err| CliError::Spawn(err.to_string()))
    }

    pub fn run(&self, server: Option<&str>, args: &[&str]) -> Result<String, CliError> {
        self.run_with_timeout(server, args, CALL_TIMEOUT)
    }

    pub fn run_auth(&self, server: Option<&str>, args: &[&str]) -> Result<String, CliError> {
        self.run_with_timeout(server, args, AUTH_TIMEOUT)
    }

    fn run_with_timeout(
        &self,
        server: Option<&str>,
        args: &[&str],
        timeout: Duration,
    ) -> Result<String, CliError> {
        let mut child = Self::spawn(
            self.command(server, args)
                .stdout(Stdio::piped())
                .stderr(Stdio::piped()),
        )?;
        let stdout = child.stdout.take().map(read_all);
        let stderr = child.stderr.take().map(read_all);
        let deadline = Instant::now() + timeout;
        let mut step = WAIT_STEP;
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => {
                    let now = Instant::now();
                    if now >= deadline {
                        let _ = child.kill();
                        let _ = child.wait();
                        // Do not join the readers: a grandchild may hold the pipes open.
                        return Err(CliError::Failed("timed out".to_string()));
                    }
                    std::thread::sleep(step.min(deadline - now));
                    step = next_wait(step, WAIT_MAX);
                }
                Err(err) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(CliError::Failed(err.to_string()));
                }
            }
        };
        let out = stdout
            .and_then(|reader| reader.join().ok())
            .unwrap_or_default();
        let err = stderr
            .and_then(|reader| reader.join().ok())
            .unwrap_or_default();
        if status.success() {
            Ok(String::from_utf8_lossy(&out).into_owned())
        } else {
            Err(classify(&String::from_utf8_lossy(&err)))
        }
    }

    pub fn profiles(&self) -> Result<Vec<Profile>, CliError> {
        let out = self.run_with_timeout(None, &["status", "--all", "--json"], STATUS_TIMEOUT)?;
        Ok(parse::<ProfilesDoc>(&out)?.profiles)
    }

    pub fn resources(&self, server: &str) -> Result<Vec<Resource>, CliError> {
        let out = self.run(Some(server), &["ls", "--json"])?;
        Ok(parse::<ResourcesDoc>(&out)?.resources)
    }

    pub fn organizations(&self, server: &str) -> Result<Organizations, CliError> {
        let out = self.run(Some(server), &["org", "list", "--json"])?;
        parse::<Organizations>(&out)
    }

    pub fn to_approve(&self, server: &str) -> Result<Vec<Request>, CliError> {
        let out = self.run(Some(server), &["requests", "--to-approve", "--json"])?;
        Ok(parse::<RequestsDoc>(&out)?.requests)
    }

    pub fn version_timeout(&self, timeout: Duration) -> Result<String, CliError> {
        self.run_with_timeout(None, &["version"], timeout)
    }
}

#[cfg(test)]
#[path = "cli/tests.rs"]
mod tests;
