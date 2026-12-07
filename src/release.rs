use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;
use std::time::Duration;

use serde::Deserialize;
use sha2::{Digest, Sha256};

pub const API_LATEST: &str = "https://api.github.com/repos/werbot/werbot/releases/latest";
pub const APP_API_LATEST: &str = "https://api.github.com/repos/werbot/werbot-app/releases/latest";
pub const RELEASES_PAGE: &str = "https://github.com/werbot/werbot/releases/latest";
pub const USER_AGENT: &str = concat!("werbot-tray/", env!("CARGO_PKG_VERSION"));
pub const MAX_API_BODY: u64 = 1 << 20;
pub const MAX_CHECKSUMS_BODY: u64 = 1 << 20;
pub const MAX_ARCHIVE_BODY: u64 = 128 << 20;

const METADATA_TIMEOUT: Duration = Duration::from_secs(15);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(5 * 60);
const AGENT_TIMEOUT: Duration = Duration::from_secs(30);
const CHUNK: usize = 64 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target {
    pub os: &'static str,
    pub arch: &'static str,
}

pub fn host_target() -> Result<Target, String> {
    let os = if cfg!(target_os = "macos") {
        "darwin"
    } else if cfg!(target_os = "linux") {
        "linux"
    } else if cfg!(windows) {
        "windows"
    } else {
        return Err("unsupported operating system".to_string());
    };
    let arch = if cfg!(target_arch = "aarch64") {
        "arm64"
    } else if cfg!(target_arch = "x86_64") {
        "amd64"
    } else {
        return Err("unsupported architecture".to_string());
    };
    Ok(Target { os, arch })
}

pub fn asset_name(tag: &str, target: Target) -> Result<String, String> {
    if !matches!(target.os, "darwin" | "linux" | "windows") {
        return Err(format!("unsupported operating system: {}", target.os));
    }
    if !matches!(target.arch, "arm64" | "amd64") {
        return Err(format!("unsupported architecture: {}", target.arch));
    }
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
    let extension = if target.os == "windows" {
        "zip"
    } else {
        "tar.gz"
    };
    Ok(format!(
        "werbot_{version}_{}_{}.{extension}",
        target.os, target.arch
    ))
}

pub fn checksum_for(text: &str, asset: &str) -> Option<String> {
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let Some(hash) = parts.next() else {
            continue;
        };
        let Some(name) = parts.next() else {
            continue;
        };
        if parts.next().is_some() {
            continue;
        }
        if name.strip_prefix('*').unwrap_or(name) != asset {
            continue;
        }
        if hash.len() != 64 || !hash.chars().all(|c| c.is_ascii_hexdigit()) {
            continue;
        }
        return Some(hash.to_ascii_lowercase());
    }
    None
}

#[derive(Clone, Debug, PartialEq)]
pub struct Asset {
    pub name: String,
    pub url: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub tag: String,
    pub assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct ReleaseJson {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<AssetJson>,
}

#[derive(Deserialize)]
struct AssetJson {
    name: String,
    browser_download_url: String,
}

pub fn fetch_latest(agent: &ureq::Agent, api: &str) -> Result<Release, String> {
    fetch_latest_optional(agent, api)?
        .ok_or_else(|| format!("release request failed: http status: 404 for {api}"))
}

pub fn fetch_latest_optional(agent: &ureq::Agent, api: &str) -> Result<Option<Release>, String> {
    let mut response = match agent
        .get(api)
        .header("User-Agent", USER_AGENT)
        .header("Accept", "application/vnd.github+json")
        .config()
        .timeout_global(Some(METADATA_TIMEOUT))
        .build()
        .call()
    {
        Ok(response) => response,
        Err(ureq::Error::StatusCode(404)) => return Ok(None),
        Err(err) => return Err(format!("release request failed: {err}")),
    };
    let text = response
        .body_mut()
        .with_config()
        .limit(MAX_API_BODY)
        .read_to_string()
        .map_err(|err| format!("release response failed: {err}"))?;
    let json: ReleaseJson =
        serde_json::from_str(&text).map_err(|err| format!("release json failed: {err}"))?;
    if json.draft {
        return Err("the latest release is a draft".to_string());
    }
    if json.prerelease {
        return Err("the latest release is a prerelease".to_string());
    }
    let tag = json.tag_name.trim().to_string();
    if tag.is_empty() {
        return Err("the latest release has an empty tag".to_string());
    }
    if json.assets.is_empty() {
        return Err("the latest release has no assets".to_string());
    }
    let assets = json
        .assets
        .into_iter()
        .map(|asset| Asset {
            name: asset.name,
            url: asset.browser_download_url,
        })
        .collect();
    Ok(Some(Release { tag, assets }))
}

pub fn fetch_text(agent: &ureq::Agent, url: &str, max: u64) -> Result<String, String> {
    let mut response = agent
        .get(url)
        .header("User-Agent", USER_AGENT)
        .config()
        .timeout_global(Some(METADATA_TIMEOUT))
        .build()
        .call()
        .map_err(|err| format!("request to {url} failed: {err}"))?;
    response
        .body_mut()
        .with_config()
        .limit(max)
        .read_to_string()
        .map_err(|err| format!("response from {url} failed: {err}"))
}

pub fn download(agent: &ureq::Agent, url: &str, dest: &Path, max: u64) -> Result<String, String> {
    let result = download_inner(agent, url, dest, max);
    if result.is_err() {
        let _ = std::fs::remove_file(dest);
    }
    result
}

fn download_inner(agent: &ureq::Agent, url: &str, dest: &Path, max: u64) -> Result<String, String> {
    let mut response = agent
        .get(url)
        .header("User-Agent", USER_AGENT)
        .config()
        .timeout_global(Some(DOWNLOAD_TIMEOUT))
        .build()
        .call()
        .map_err(|err| format!("download request failed: {err}"))?;
    let mut reader = response.body_mut().as_reader();
    let mut file = File::create(dest).map_err(|err| format!("create {}: {err}", dest.display()))?;
    let mut hasher = Sha256::new();
    let mut total: u64 = 0;
    let mut buffer = [0_u8; CHUNK];
    loop {
        let read = reader
            .read(&mut buffer)
            .map_err(|err| format!("download body failed: {err}"))?;
        if read == 0 {
            break;
        }
        total += read as u64;
        if total > max {
            return Err(format!("download exceeds the {max} byte limit"));
        }
        hasher.update(&buffer[..read]);
        file.write_all(&buffer[..read])
            .map_err(|err| format!("write {}: {err}", dest.display()))?;
    }
    file.sync_all()
        .map_err(|err| format!("sync {}: {err}", dest.display()))?;
    Ok(hex(&hasher.finalize()))
}

fn hex(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        text.push_str(&format!("{byte:02x}"));
    }
    text
}

pub fn github_agent() -> ureq::Agent {
    agent(true)
}

#[cfg(test)]
pub fn test_agent() -> ureq::Agent {
    agent(false)
}

fn agent(https_only: bool) -> ureq::Agent {
    ureq::Agent::config_builder()
        .https_only(https_only)
        .timeout_global(Some(AGENT_TIMEOUT))
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .provider(ureq::tls::TlsProvider::NativeTls)
                .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                .build(),
        )
        .build()
        .into()
}

#[cfg(test)]
#[path = "release/tests.rs"]
mod tests;
