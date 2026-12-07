//! Saving a downloaded app update and handing it to the platform installer.

use std::path::{Path, PathBuf};

use super::{find_asset, release_version};
use crate::release;

const MAX_UPDATE_BODY: u64 = 512 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handoff {
    Reveal,
    Msi,
    Package,
    AppImage,
}

pub(super) fn handoff(asset_name: &str) -> Result<Handoff, String> {
    match Path::new(asset_name)
        .extension()
        .and_then(|extension| extension.to_str())
    {
        Some("zip") => Ok(Handoff::Reveal),
        Some("msi") => Ok(Handoff::Msi),
        Some("deb") => Ok(Handoff::Package),
        Some("AppImage") => Ok(Handoff::AppImage),
        _ => Err(format!("unsupported update asset: {asset_name}")),
    }
}

pub fn ready_message(saved: &Saved) -> String {
    match saved.handoff {
        Handoff::Reveal => format!("Update saved to {}. Finder is open.", saved.path.display()),
        Handoff::Msi | Handoff::Package => {
            format!("Installer launched from {}.", saved.path.display())
        }
        Handoff::AppImage => format!(
            "Update saved to {}. The download folder is open.",
            saved.path.display()
        ),
    }
}

pub(super) fn launch_failure_message(saved: &Saved, error: &str) -> String {
    format!(
        "Update saved to {}. Open it to finish installing. {error}",
        saved.path.display()
    )
}

pub fn launch(saved: &Saved) -> Result<(), String> {
    match saved.handoff {
        Handoff::Reveal => {
            let mut command = std::process::Command::new("open");
            command.arg("-R").arg(&saved.path);
            spawn(command, &saved.path)
        }
        Handoff::Msi => {
            let mut command = std::process::Command::new("msiexec");
            command.arg("/i").arg(&saved.path);
            spawn(command, &saved.path)
        }
        Handoff::Package => {
            open::that(&saved.path).map_err(|err| format!("open {}: {err}", saved.path.display()))
        }
        Handoff::AppImage => {
            make_executable(&saved.path)?;
            let dir = saved.path.parent().unwrap_or(Path::new("."));
            open::that(dir).map_err(|err| format!("open {}: {err}", dir.display()))
        }
    }
}

fn spawn(mut command: std::process::Command, path: &Path) -> Result<(), String> {
    command
        .spawn()
        .map(|_| ())
        .map_err(|err| format!("launch {}: {err}", path.display()))
}

fn make_executable(path: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
            .map_err(|err| format!("make {} executable: {err}", path.display()))
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        Ok(())
    }
}

pub fn download_dir() -> PathBuf {
    dirs::download_dir().unwrap_or_else(std::env::temp_dir)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Saved {
    pub version: String,
    pub path: PathBuf,
    pub handoff: Handoff,
}

pub fn save(
    agent: &ureq::Agent,
    release: &release::Release,
    asset: &release::Asset,
    dir: &Path,
) -> Result<Saved, String> {
    save_with_limit(agent, release, asset, dir, MAX_UPDATE_BODY)
}

pub(super) fn save_with_limit(
    agent: &ureq::Agent,
    release: &release::Release,
    asset: &release::Asset,
    dir: &Path,
    limit: u64,
) -> Result<Saved, String> {
    std::fs::create_dir_all(dir).map_err(|err| format!("create {}: {err}", dir.display()))?;
    let part = dir.join(format!("{}.part", asset.name));
    let _ = std::fs::remove_file(&part);
    let checksums = find_asset(release, "checksums.txt").ok_or_else(|| {
        format!(
            "release {} does not provide checksums.txt for {}",
            release.tag, asset.name
        )
    })?;
    let text = release::fetch_text(agent, &checksums.url, release::MAX_CHECKSUMS_BODY)
        .map_err(|err| format!("cannot download checksums.txt: {err}"))?;
    let expected = release::checksum_for(&text, &asset.name).ok_or_else(|| {
        let message = format!("checksums.txt has no entry for {}", asset.name);
        crate::log::error(format!("app update: {message}"));
        message
    })?;

    let downloaded = release::download(agent, &asset.url, &part, limit);
    let digest = match downloaded {
        Ok(digest) => digest,
        Err(err) => {
            let message = format!("cannot download {}: {err}", asset.name);
            crate::log::error(format!("app update: {message}"));
            return Err(message);
        }
    };
    if !digest.eq_ignore_ascii_case(&expected) {
        let _ = std::fs::remove_file(&part);
        let message = format!("checksum mismatch for {}", asset.name);
        crate::log::error(format!("app update: {message}"));
        return Err(message);
    }

    let handoff = match handoff(&asset.name) {
        Ok(handoff) => handoff,
        Err(message) => {
            let _ = std::fs::remove_file(&part);
            crate::log::error(format!("app update: {message}"));
            return Err(message);
        }
    };

    let final_path = dir.join(&asset.name);
    let old_path = dir.join(format!("{}.old", asset.name));
    let _ = std::fs::remove_file(&old_path);
    let existed = final_path.exists();
    if existed && let Err(err) = std::fs::rename(&final_path, &old_path) {
        let _ = std::fs::remove_file(&part);
        return Err(format!("move {} aside: {err}", final_path.display()));
    }
    if let Err(err) = std::fs::rename(&part, &final_path) {
        if existed && let Err(restore) = std::fs::rename(&old_path, &final_path) {
            crate::log::error(format!(
                "app update: cannot restore {}: {restore}",
                old_path.display()
            ));
        }
        let _ = std::fs::remove_file(&part);
        return Err(format!("install {}: {err}", final_path.display()));
    }
    if existed {
        let _ = std::fs::remove_file(&old_path);
    }

    crate::log::info(format!("app update: saved {}", final_path.display()));
    Ok(Saved {
        version: release_version(&release.tag),
        path: final_path,
        handoff,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DownloadOutcome {
    pub saved: Saved,
    pub launch_error: Option<String>,
}
