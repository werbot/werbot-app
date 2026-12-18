use std::collections::HashSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::cli::{Cli, CliError, MIN_WERBOT, check_version};
use crate::setup::{DetectError, Detected};

pub const MAX_CANDIDATES: usize = 8;
pub const PROBE_TIMEOUT: Duration = Duration::from_secs(3);
pub const DETECT_BUDGET: Duration = Duration::from_secs(10);

#[derive(Clone, Debug, PartialEq)]
pub struct DetectPlan {
    pub explicit: Option<PathBuf>,
    pub sidecar: PathBuf,
    pub install_dir: PathBuf,
    pub path_var: Option<OsString>,
    pub platform_dirs: Vec<PathBuf>,
}

impl DetectPlan {
    pub fn host(explicit: Option<PathBuf>, exe: &Path, install_dir: PathBuf) -> Self {
        let sidecar = exe
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(binary_name());
        Self {
            explicit,
            sidecar,
            install_dir,
            path_var: std::env::var_os("PATH"),
            platform_dirs: platform_dirs(),
        }
    }
}

pub fn candidates(plan: &DetectPlan) -> Vec<PathBuf> {
    let mut all = Vec::new();
    if let Some(explicit) = &plan.explicit {
        all.push(explicit.clone());
    }
    all.push(plan.sidecar.clone());
    if let Some(path_var) = &plan.path_var {
        for dir in std::env::split_paths(path_var) {
            all.push(dir.join(binary_name()));
        }
    }
    for dir in &plan.platform_dirs {
        all.push(dir.join(binary_name()));
    }
    let install = plan.install_dir.join(binary_name());
    all.push(install.clone());

    let mut seen = HashSet::new();
    let mut unique = Vec::new();
    for path in all {
        let key = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
        if seen.insert(key) {
            unique.push(path);
        }
    }
    // The app owns an executable binary under its config directory, so keep
    // that within the probe cap even when the host PATH and platform dirs fill
    // every slot. A missing or non-executable install path keeps its place.
    if let Some(index) = unique
        .iter()
        .position(|path| path == &install)
        .filter(|&index| index >= MAX_CANDIDATES && is_executable(&install))
    {
        let path = unique.remove(index);
        unique.insert(MAX_CANDIDATES - 1, path);
    }
    unique.truncate(MAX_CANDIDATES);
    unique
}

pub fn detect(plan: DetectPlan) -> Result<Detected, DetectError> {
    select(&candidates(&plan), |path, timeout| {
        Cli::new(path.to_path_buf()).version_timeout(timeout)
    })
}

pub fn spawn(plan: DetectPlan, send: impl Fn(Result<Detected, DetectError>) + Send + 'static) {
    std::thread::spawn(move || send(detect(plan)));
}

pub(crate) fn select(
    candidates: &[PathBuf],
    probe: impl FnMut(&Path, Duration) -> Result<String, CliError>,
) -> Result<Detected, DetectError> {
    select_with_budget(candidates, probe, DETECT_BUDGET)
}

fn select_with_budget(
    candidates: &[PathBuf],
    mut probe: impl FnMut(&Path, Duration) -> Result<String, CliError>,
    budget: Duration,
) -> Result<Detected, DetectError> {
    let Some(first) = candidates.first() else {
        return Err(DetectError::NotFound);
    };
    let deadline = Instant::now() + budget;
    let mut first_failure: Option<DetectError> = None;
    let mut last = first.clone();

    for path in candidates.iter().take(MAX_CANDIDATES) {
        if Instant::now() >= deadline {
            break;
        }
        last = path.clone();
        if !path.exists() {
            first_failure.get_or_insert(DetectError::Missing { path: path.clone() });
            continue;
        }
        if !is_executable(path) {
            first_failure.get_or_insert(DetectError::NotExecutable { path: path.clone() });
            continue;
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            break;
        }
        let outcome = probe(path, PROBE_TIMEOUT.min(remaining));
        match outcome {
            Ok(out) => match check_version(&out, MIN_WERBOT, cfg!(debug_assertions)) {
                Ok(()) => {
                    return Ok(Detected {
                        path: path.clone(),
                        version: out,
                    });
                }
                Err(message) => {
                    // A version that parses but is below the minimum is `Old`;
                    // anything else (garbage, rejected `dev`) is a failed probe.
                    let failure = if check_version(&out, (0, 0, 0), cfg!(debug_assertions)).is_ok()
                    {
                        DetectError::Old {
                            path: path.clone(),
                            version: out,
                        }
                    } else {
                        DetectError::Failed {
                            path: path.clone(),
                            message,
                        }
                    };
                    first_failure.get_or_insert(failure);
                }
            },
            Err(err) => {
                first_failure.get_or_insert(DetectError::Failed {
                    path: path.clone(),
                    message: err.to_string(),
                });
            }
        }
    }

    match first_failure {
        Some(failure) => Err(failure),
        None => Err(DetectError::Failed {
            path: last,
            message: "detection timed out".to_string(),
        }),
    }
}

fn binary_name() -> &'static str {
    if cfg!(windows) {
        "werbot.exe"
    } else {
        "werbot"
    }
}

#[cfg(unix)]
pub(crate) fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;

    std::fs::metadata(path)
        .map(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

#[cfg(windows)]
pub(crate) fn is_executable(path: &Path) -> bool {
    path.is_file()
}

fn platform_dirs() -> Vec<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let mut dirs = vec![
            PathBuf::from("/opt/homebrew/bin"),
            PathBuf::from("/usr/local/bin"),
        ];
        if let Some(home) = dirs::home_dir() {
            dirs.push(home.join(".local/bin"));
        }
        dirs
    }
    #[cfg(target_os = "linux")]
    {
        let mut dirs = Vec::new();
        if let Some(home) = dirs::home_dir() {
            dirs.push(home.join(".local/bin"));
        }
        dirs.push(PathBuf::from("/usr/local/bin"));
        dirs.push(PathBuf::from("/usr/bin"));
        dirs
    }
    #[cfg(windows)]
    {
        let mut dirs = Vec::new();
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            dirs.push(PathBuf::from(local).join("Programs").join("werbot"));
        }
        if let Some(program_files) = std::env::var_os("ProgramFiles") {
            dirs.push(PathBuf::from(program_files).join("werbot"));
        }
        dirs
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
    {
        Vec::new()
    }
}

#[cfg(test)]
#[path = "detect/tests.rs"]
mod tests;
