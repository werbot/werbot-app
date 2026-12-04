use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde::de::DeserializeOwned;

pub const MIN_WERBOT: (u32, u32, u32) = (1, 2, 0);

const CALL_TIMEOUT: Duration = Duration::from_secs(60);
// `status --all` bounds each server to 15 s, so the total grows with the
// number of profiles; allow up to twenty servers instead of one call bound.
const STATUS_TIMEOUT: Duration = Duration::from_secs(5 * 60);
const AUTH_TIMEOUT: Duration = Duration::from_secs(10 * 60);
const WAIT_STEP: Duration = Duration::from_millis(25);

#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct Profile {
    pub server: String,
    pub login: String,
    pub state: String,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct Resource {
    pub name: String,
    pub kinds: Vec<String>,
    pub access: String,
    pub requestable: bool,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct Request {
    pub id: String,
    pub resource: String,
    pub requester: String,
    pub status: String,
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
        let mut child = self
            .command(server, args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|err| CliError::Spawn(err.to_string()))?;
        let stdout = child.stdout.take().map(read_all);
        let stderr = child.stderr.take().map(read_all);
        let deadline = Instant::now() + timeout;
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) if Instant::now() >= deadline => {
                    let _ = child.kill();
                    let _ = child.wait();
                    // Do not join the readers: a grandchild may hold the pipes open.
                    return Err(CliError::Failed("timed out".to_string()));
                }
                Ok(None) => std::thread::sleep(WAIT_STEP),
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

    pub fn to_approve(&self, server: &str) -> Result<Vec<Request>, CliError> {
        let out = self.run(Some(server), &["requests", "--to-approve", "--json"])?;
        Ok(parse::<RequestsDoc>(&out)?.requests)
    }

    pub fn version(&self) -> Result<String, CliError> {
        self.run(None, &["version"])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ls_fixture() {
        let doc: ResourcesDoc = parse(include_str!("../tests/fixtures/ls.json")).unwrap();
        assert_eq!(
            doc.resources,
            vec![
                Resource {
                    name: "pg".into(),
                    kinds: vec!["stream".into()],
                    access: "yes".into(),
                    requestable: false,
                },
                Resource {
                    name: "web".into(),
                    kinds: vec![],
                    access: "request".into(),
                    requestable: true,
                },
            ]
        );
    }

    #[test]
    fn parses_requests_fixture() {
        let doc: RequestsDoc = parse(include_str!("../tests/fixtures/requests.json")).unwrap();
        assert_eq!(
            doc.requests,
            vec![Request {
                id: "019a0000-0000-7000-8000-000000000001".into(),
                resource: "pg".into(),
                requester: "bob".into(),
                status: "pending".into(),
            }]
        );
    }

    #[test]
    fn parses_status_all_fixture() {
        let doc: ProfilesDoc = parse(include_str!("../tests/fixtures/status_all.json")).unwrap();
        let states: Vec<&str> = doc.profiles.iter().map(|p| p.state.as_str()).collect();
        assert_eq!(states, ["ok", "expired", "error"]);
        assert_eq!(doc.profiles[2].error.as_deref(), Some("connection refused"));
    }

    #[test]
    fn classify_session_expired() {
        assert_eq!(
            classify("werbot: session expired or revoked; run werbot login\n"),
            CliError::SessionExpired
        );
    }

    #[test]
    fn classify_last_line() {
        assert_eq!(
            classify("a\nwerbot: boom\n"),
            CliError::Failed("boom".to_string())
        );
    }

    #[test]
    fn check_version_rules() {
        let min = MIN_WERBOT;
        assert!(check_version("werbot 1.2.0 (commit x, built y)", min, false).is_ok());
        assert!(check_version("werbot v1.3.1 (commit x)", min, false).is_ok());
        assert!(check_version("werbot 1.2.0-rc.1 (commit x)", min, false).is_ok());
        let err = check_version("werbot 1.1.0 (commit x)", min, false).unwrap_err();
        assert!(err.contains("1.2.0"), "{err}");
        assert!(check_version("werbot dev (commit x)", min, true).is_ok());
        assert!(check_version("werbot dev (commit x)", min, false).is_err());
        assert!(check_version("garbage", min, false).is_err());
    }

    #[cfg(unix)]
    fn script(name: &str, body: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;

        let path =
            std::env::temp_dir().join(format!("werbot-tray-cli-{name}-{}.sh", std::process::id()));
        std::fs::write(&path, body).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    #[cfg(unix)]
    #[test]
    fn run_reports_failure() {
        let cli = Cli::new(script(
            "failure",
            "#!/bin/sh\necho \"werbot: boom\" >&2\nexit 1\n",
        ));
        assert_eq!(
            cli.run(None, &[]),
            Err(CliError::Failed("boom".to_string()))
        );
    }

    #[cfg(unix)]
    #[test]
    fn run_sets_server_env() {
        let cli = Cli::new(script("env", "#!/bin/sh\nprintf '%s' \"$WERBOT_SERVER\"\n"));
        assert_eq!(
            cli.run(Some("https://w.example.com"), &[]),
            Ok("https://w.example.com".to_string())
        );
    }

    #[cfg(unix)]
    #[test]
    fn run_times_out() {
        let cli = Cli::new(script("timeout", "#!/bin/sh\nexec sleep 5\n"));
        let started = std::time::Instant::now();
        assert_eq!(
            cli.run_with_timeout(None, &[], std::time::Duration::from_millis(100)),
            Err(CliError::Failed("timed out".to_string()))
        );
        assert!(started.elapsed() < std::time::Duration::from_secs(2));
    }

    #[test]
    fn auth_outlives_poll() {
        assert!(AUTH_TIMEOUT > CALL_TIMEOUT);
    }

    #[test]
    fn status_allows_many_servers() {
        assert!(STATUS_TIMEOUT >= Duration::from_secs(15 * 20));
    }
}
