use serde::Serialize;

use crate::release;

pub mod install;

use install::{DownloadOutcome, launch_failure_message, ready_message};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    pub target: release::Target,
    pub appimage: bool,
}

impl Selection {
    pub fn host() -> Result<Self, String> {
        Ok(Self {
            target: release::host_target()?,
            appimage: std::env::var_os("APPIMAGE").is_some(),
        })
    }
}

pub fn asset_name(tag: &str, selection: Selection) -> Result<String, String> {
    let version = tag_version(tag)?;
    let (platform, extension) = match (selection.target.os, selection.target.arch) {
        ("darwin", "amd64" | "arm64") => ("macos_universal", "zip"),
        ("windows", "amd64") => ("windows_x64", "msi"),
        ("linux", "amd64") if selection.appimage => ("linux_amd64", "AppImage"),
        ("linux", "amd64") => ("linux_amd64", "deb"),
        ("linux" | "windows", "arm64") => {
            return Err("no update for this platform".to_string());
        }
        (os, _) if !matches!(os, "darwin" | "linux" | "windows") => {
            return Err(format!("unsupported operating system: {os}"));
        }
        (_, arch) => return Err(format!("unsupported architecture: {arch}")),
    };
    Ok(format!("werbot-tray_{version}_{platform}.{extension}"))
}

fn tag_version(tag: &str) -> Result<&str, String> {
    let version = tag
        .strip_prefix('v')
        .ok_or_else(|| format!("release tag must start with 'v': {tag}"))?;
    if version.is_empty() {
        return Err("release tag has an empty version".to_string());
    }
    if !version
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+'))
    {
        return Err(format!("invalid release tag: {tag}"));
    }
    Ok(version)
}

pub fn pick_asset(
    release: &release::Release,
    selection: Selection,
) -> Result<release::Asset, String> {
    let preferred = asset_name(&release.tag, selection)?;
    if let Some(asset) = find_asset(release, &preferred) {
        return Ok(asset.clone());
    }
    if selection.target.os == "linux" && selection.target.arch == "amd64" {
        let other = asset_name(
            &release.tag,
            Selection {
                appimage: !selection.appimage,
                ..selection
            },
        )?;
        if let Some(asset) = find_asset(release, &other) {
            return Ok(asset.clone());
        }
    }
    Err(format!(
        "release {} has no asset for this platform",
        release.tag
    ))
}

pub(super) fn find_asset<'a>(
    release: &'a release::Release,
    name: &str,
) -> Option<&'a release::Asset> {
    release.assets.iter().find(|asset| asset.name == name)
}

#[derive(Debug, PartialEq)]
pub enum CheckOutcome {
    Newer {
        release: release::Release,
        asset: release::Asset,
    },
    UpToDate,
    NoReleases,
    Unsupported,
}

pub fn check(
    agent: &ureq::Agent,
    api: &str,
    current: &str,
    selection: Selection,
) -> Result<CheckOutcome, String> {
    if parse_version(current).is_none() {
        return Err(format!("invalid local version: {current}"));
    }
    let Some(release) = release::fetch_latest_optional(agent, api)? else {
        return Ok(CheckOutcome::NoReleases);
    };
    if parse_version(&release.tag).is_none() {
        crate::log::warn(format!(
            "app update: ignoring release with an unparsable tag: {}",
            release.tag
        ));
        return Ok(CheckOutcome::UpToDate);
    }
    if let Err(err) = tag_version(&release.tag) {
        crate::log::warn(format!(
            "app update: ignoring release with an invalid tag: {err}"
        ));
        return Ok(CheckOutcome::UpToDate);
    }
    if !is_newer(&release.tag, current) {
        return Ok(CheckOutcome::UpToDate);
    }
    let asset = match pick_asset(&release, selection) {
        Ok(asset) => asset,
        Err(err) => {
            crate::log::warn(format!("app update: {err}"));
            return Ok(CheckOutcome::Unsupported);
        }
    };
    Ok(CheckOutcome::Newer { release, asset })
}

/// The release tag without its leading `v`.
fn release_version(tag: &str) -> String {
    tag.strip_prefix('v').unwrap_or(tag).to_string()
}

pub fn parse_version(value: &str) -> Option<(u64, u64, u64)> {
    let value = value.strip_prefix('v').unwrap_or(value);
    let core = value.split(['-', '+']).next()?;
    let parts: Vec<&str> = core.split('.').collect();
    if parts.len() > 3 {
        return None;
    }
    let mut numbers = [0_u64; 3];
    for (index, part) in parts.iter().enumerate() {
        let digits: String = part.chars().take_while(char::is_ascii_digit).collect();
        if digits.is_empty() {
            return None;
        }
        numbers[index] = digits.parse().ok()?;
    }
    Some((numbers[0], numbers[1], numbers[2]))
}

pub fn is_newer(remote: &str, local: &str) -> bool {
    match (parse_version(remote), parse_version(local)) {
        (Some(remote), Some(local)) => remote > local,
        _ => false,
    }
}

#[derive(Debug)]
pub enum UpdateEvent {
    Checked(Result<CheckOutcome, String>),
    Downloaded(Result<DownloadOutcome, String>),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum UpdatePhase {
    #[default]
    Idle,
    Checking,
    Latest,
    Available,
    Downloading,
    Ready,
    Error,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct UpdateView {
    pub state: UpdatePhase,
    pub version: Option<String>,
    pub message: Option<String>,
}

#[derive(Default)]
pub struct Update {
    phase: UpdatePhase,
    manual: bool,
    version: Option<String>,
    message: Option<String>,
    pinned: Option<(release::Release, release::Asset)>,
}

impl Update {
    pub fn begin_check(&mut self, manual: bool) -> bool {
        if !matches!(
            self.phase,
            UpdatePhase::Idle | UpdatePhase::Latest | UpdatePhase::Error
        ) {
            return false;
        }
        self.phase = UpdatePhase::Checking;
        self.manual = manual;
        self.version = None;
        self.message = None;
        self.pinned = None;
        crate::log::info(if manual {
            "app update: checking (manual)"
        } else {
            "app update: checking"
        });
        true
    }

    pub fn finish_check(&mut self, result: Result<CheckOutcome, String>) {
        if self.phase != UpdatePhase::Checking {
            return;
        }
        match result {
            Ok(CheckOutcome::Newer { release, asset }) => {
                let version = release_version(&release.tag);
                crate::log::info(format!("app update: {version} is available"));
                self.phase = UpdatePhase::Available;
                self.version = Some(version);
                self.message = None;
                self.pinned = Some((release, asset));
            }
            Ok(CheckOutcome::UpToDate) => {
                crate::log::info("app update: up to date");
                self.phase = UpdatePhase::Latest;
                self.version = None;
                self.message = None;
            }
            Ok(CheckOutcome::NoReleases) => {
                if self.manual {
                    crate::log::warn("app update: no releases published yet");
                    self.phase = UpdatePhase::Error;
                    self.message = Some("No releases have been published yet.".to_string());
                } else {
                    crate::log::info("app update: no releases yet");
                    self.phase = UpdatePhase::Idle;
                    self.message = None;
                }
                self.version = None;
            }
            Ok(CheckOutcome::Unsupported) => {
                crate::log::warn("app update: no update for this platform");
                self.phase = UpdatePhase::Latest;
                self.version = None;
                self.message = Some("No update for this platform.".to_string());
            }
            Err(message) => {
                if self.manual {
                    crate::log::error(format!("app update check: {message}"));
                    self.phase = UpdatePhase::Error;
                    self.message = Some(message);
                } else {
                    crate::log::warn(format!("app update check: {message}"));
                    self.phase = UpdatePhase::Idle;
                    self.message = None;
                }
                self.version = None;
            }
        }
    }

    pub fn begin_download(&mut self) -> Option<(release::Release, release::Asset)> {
        if self.phase != UpdatePhase::Available {
            return None;
        }
        let (release, asset) = self.pinned.clone()?;
        crate::log::info(format!("app update: downloading {}", asset.name));
        self.phase = UpdatePhase::Downloading;
        Some((release, asset))
    }

    pub fn finish_download(&mut self, result: Result<DownloadOutcome, String>) {
        if self.phase != UpdatePhase::Downloading {
            return;
        }
        match result {
            Ok(outcome) => {
                self.version = Some(outcome.saved.version.clone());
                match outcome.launch_error {
                    Some(err) => {
                        let message = launch_failure_message(&outcome.saved, &err);
                        crate::log::error("app update: installer launch failed");
                        self.phase = UpdatePhase::Error;
                        self.message = Some(message);
                    }
                    None => {
                        crate::log::info("app update: update downloaded");
                        self.phase = UpdatePhase::Ready;
                        self.message = Some(ready_message(&outcome.saved));
                    }
                }
            }
            Err(message) => {
                crate::log::error(format!("app update download: {message}"));
                self.phase = UpdatePhase::Error;
                self.message = Some(message);
            }
        }
    }

    pub fn view(&self) -> UpdateView {
        UpdateView {
            state: self.phase,
            version: self.version.clone(),
            message: self.message.clone(),
        }
    }
}

#[cfg(test)]
#[path = "update/tests.rs"]
mod tests;
