use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::archive;
use crate::cli::{CliError, MIN_WERBOT, check_version};
use crate::release::{self, Asset, Release, Target};
use crate::setup::Detected;

const SCRATCH_TEMP_NAME: &str = ".werbot.tmp";
const SCRATCH_TEMP_NAME_WINDOWS: &str = ".werbot.exe.tmp";

#[derive(Clone, Debug, PartialEq)]
pub struct DownloadPlan {
    pub install_dir: PathBuf,
    pub temp_dir: PathBuf,
    pub target: Target,
    pub api: String,
}

impl DownloadPlan {
    pub fn host(dir: &Path) -> Result<Self, String> {
        Ok(Self {
            install_dir: dir.join("bin"),
            temp_dir: dir.join("tmp"),
            target: release::host_target()?,
            api: release::API_LATEST.to_string(),
        })
    }
}

pub fn run(
    plan: &DownloadPlan,
    agent: &ureq::Agent,
    probe: impl Fn(&Path) -> Result<String, CliError>,
) -> Result<Detected, String> {
    let release = release::fetch_latest(agent, &plan.api)?;
    let name = release::asset_name(&release.tag, plan.target)?;
    let archive_asset = asset(&release, &name)?;
    let checksums_asset = asset(&release, "checksums.txt")?;

    let text = release::fetch_text(agent, &checksums_asset.url, release::MAX_CHECKSUMS_BODY)?;
    let expected = release::checksum_for(&text, &name)
        .ok_or_else(|| format!("checksums.txt has no entry for {name}"))?;

    let scratch = Scratch::create(&plan.temp_dir)?;
    let archive_path = scratch.dir.join(&name);
    let digest = release::download(
        agent,
        &archive_asset.url,
        &archive_path,
        release::MAX_ARCHIVE_BODY,
    )?;
    if !digest.eq_ignore_ascii_case(&expected) {
        return Err(format!("checksum mismatch for {name}"));
    }

    std::fs::create_dir_all(&plan.install_dir)
        .map_err(|err| format!("create {}: {err}", plan.install_dir.display()))?;
    let final_path = plan.install_dir.join(archive::expected_member());
    let temp_path = plan.install_dir.join(scratch_temp_name());
    if let Err(err) = archive::extract(&archive_path, &temp_path) {
        let _ = std::fs::remove_file(&temp_path);
        return Err(err);
    }

    let version = match probe(&temp_path) {
        Ok(version) => version,
        Err(err) => {
            let _ = std::fs::remove_file(&temp_path);
            return Err(format!("{}: {err}", temp_path.display()));
        }
    };
    if let Err(message) = check_version(&version, MIN_WERBOT, cfg!(debug_assertions)) {
        let _ = std::fs::remove_file(&temp_path);
        return Err(message);
    }

    if let Err(err) = install_binary(&temp_path, &final_path) {
        let _ = std::fs::remove_file(&temp_path);
        return Err(err);
    }

    Ok(Detected {
        path: final_path,
        version,
    })
}

fn asset<'a>(release: &'a Release, name: &str) -> Result<&'a Asset, String> {
    release
        .assets
        .iter()
        .find(|asset| asset.name == name)
        .ok_or_else(|| format!("release does not provide {name}"))
}

fn scratch_temp_name() -> &'static str {
    if cfg!(windows) {
        SCRATCH_TEMP_NAME_WINDOWS
    } else {
        SCRATCH_TEMP_NAME
    }
}

/// A unique per-run directory under the plan's temp directory. It removes
/// itself, and the now-empty temp directory, on every exit path.
struct Scratch {
    dir: PathBuf,
    parent: PathBuf,
}

impl Scratch {
    fn create(parent: &Path) -> Result<Self, String> {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        std::fs::create_dir_all(parent)
            .map_err(|err| format!("create {}: {err}", parent.display()))?;
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|elapsed| elapsed.as_nanos())
            .unwrap_or(0);
        let seq = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = parent.join(format!("werbot-{}-{nanos}-{seq}", std::process::id()));
        std::fs::create_dir(&dir).map_err(|err| format!("create {}: {err}", dir.display()))?;
        Ok(Self {
            dir,
            parent: parent.to_path_buf(),
        })
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
        let _ = std::fs::remove_dir(&self.parent);
    }
}

#[cfg(unix)]
pub(crate) fn install_binary(temp: &Path, final_path: &Path) -> Result<(), String> {
    install_unix(temp, final_path, set_mode, |from, to| {
        std::fs::rename(from, to)
    })
}

#[cfg(unix)]
fn install_unix(
    temp: &Path,
    final_path: &Path,
    set_mode: impl Fn(&Path) -> Result<(), String>,
    rename: impl Fn(&Path, &Path) -> std::io::Result<()>,
) -> Result<(), String> {
    if let Err(err) = set_mode(temp) {
        let _ = std::fs::remove_file(temp);
        return Err(err);
    }
    if let Err(err) = rename(temp, final_path) {
        let _ = std::fs::remove_file(temp);
        return Err(format!("install {}: {err}", final_path.display()));
    }
    Ok(())
}

#[cfg(unix)]
fn set_mode(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
        .map_err(|err| format!("set the mode of {}: {err}", path.display()))
}

#[cfg(windows)]
pub(crate) fn install_binary(temp: &Path, final_path: &Path) -> Result<(), String> {
    let mut old_name = final_path.as_os_str().to_os_string();
    old_name.push(".old");
    let old_path = PathBuf::from(old_name);
    let _ = std::fs::remove_file(&old_path);

    let existed = final_path.exists();
    if existed && let Err(err) = std::fs::rename(final_path, &old_path) {
        let _ = std::fs::remove_file(temp);
        return Err(format!("move {} aside: {err}", final_path.display()));
    }
    match std::fs::rename(temp, final_path) {
        Ok(()) => {
            if existed {
                let _ = std::fs::remove_file(&old_path);
            }
            Ok(())
        }
        Err(err) => {
            if existed {
                let _ = std::fs::rename(&old_path, final_path);
            }
            let _ = std::fs::remove_file(temp);
            Err(format!("install {}: {err}", final_path.display()))
        }
    }
}

#[cfg(test)]
#[path = "download/tests.rs"]
mod tests;
