use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use flate2::Compression;
use flate2::write::GzEncoder;
use sha2::{Digest, Sha256};
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use super::*;
use crate::archive;
use crate::release::{self, asset_name, host_target, test_agent};
use crate::test_http::{self, Server};

const PAYLOAD: &[u8] = b"#!/bin/sh\necho werbot 1.1.1\n";
const OLD: &[u8] = b"old binary";

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "werbot-tray-download-{name}-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn plan(dir: &Path, base: &str) -> DownloadPlan {
    DownloadPlan {
        install_dir: dir.join("bin"),
        temp_dir: dir.join("tmp"),
        target: host_target().unwrap(),
        api: format!("{base}/releases/latest"),
    }
}

fn temp_name() -> &'static str {
    if cfg!(windows) {
        ".werbot.exe.tmp"
    } else {
        ".werbot.tmp"
    }
}

fn tar_gz_bytes(member: &str, payload: &[u8]) -> Vec<u8> {
    let encoder = GzEncoder::new(Vec::new(), Compression::fast());
    let mut builder = tar::Builder::new(encoder);
    let mut header = tar::Header::new_gnu();
    header.set_entry_type(tar::EntryType::Regular);
    header.set_size(payload.len() as u64);
    header.set_mode(0o644);
    builder.append_data(&mut header, member, payload).unwrap();
    let encoder = builder.into_inner().unwrap();
    encoder.finish().unwrap()
}

fn zip_bytes(member: &str, payload: &[u8]) -> Vec<u8> {
    let mut writer = ZipWriter::new(std::io::Cursor::new(Vec::new()));
    writer
        .start_file(member, SimpleFileOptions::default())
        .unwrap();
    writer.write_all(payload).unwrap();
    writer.finish().unwrap().into_inner()
}

fn archive_bytes(target: Target, member: &str, payload: &[u8]) -> Vec<u8> {
    if target.os == "windows" {
        zip_bytes(member, payload)
    } else {
        tar_gz_bytes(member, payload)
    }
}

fn sha256(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn release_json(base: &str, names: &[&str]) -> Vec<u8> {
    let assets: Vec<_> = names
        .iter()
        .map(|name| {
            serde_json::json!({
                "name": name,
                "browser_download_url": format!("{base}/{name}"),
            })
        })
        .collect();
    serde_json::json!({
        "tag_name": "v1.1.1",
        "draft": false,
        "prerelease": false,
        "assets": assets,
    })
    .to_string()
    .into_bytes()
}

/// Starts a server whose routes know their own base URL once it is bound.
fn serve_release(route: impl Fn(&str, &str) -> (u16, Vec<u8>) + Send + Sync + 'static) -> Server {
    let base = std::sync::Arc::new(std::sync::OnceLock::<String>::new());
    let slot = std::sync::Arc::clone(&base);
    let server = test_http::serve(move |path| {
        let base = slot.get().expect("base set before requests");
        route(path, base)
    });
    base.set(server.base.clone()).unwrap();
    server
}

fn standard_server(name: &str, archive: &[u8], checksums: &str) -> Server {
    let name = name.to_string();
    let archive = archive.to_vec();
    let checksums = checksums.to_string();
    serve_release(move |path, base| {
        if path == "/releases/latest" {
            (200, release_json(base, &[name.as_str(), "checksums.txt"]))
        } else if path == "/checksums.txt" {
            (200, checksums.clone().into_bytes())
        } else if path == format!("/{name}") {
            (200, archive.clone())
        } else {
            (404, Vec::new())
        }
    })
}

fn archive_name() -> String {
    asset_name("v1.1.1", host_target().unwrap()).unwrap()
}

#[test]
fn host_plan_uses_the_config_directories() {
    let dir = temp("host-plan");
    let plan = DownloadPlan::host(&dir).unwrap();

    assert_eq!(plan.install_dir, dir.join("bin"));
    assert_eq!(plan.temp_dir, dir.join("tmp"));
    assert_eq!(plan.target, host_target().unwrap());
    assert_eq!(plan.api, release::API_LATEST);
}

#[test]
fn download_installs_a_verified_binary() {
    let dir = temp("success");
    let target = host_target().unwrap();
    let name = archive_name();
    let archive = archive_bytes(target, archive::expected_member(), PAYLOAD);
    let checksums = format!("{}  {name}\n", sha256(&archive));
    let server = standard_server(&name, &archive, &checksums);
    let plan = plan(&dir, &server.base);
    let final_path = plan.install_dir.join(archive::expected_member());
    let probe_path = plan.install_dir.join(temp_name());

    let found = run(&plan, &test_agent(), |path| {
        assert_eq!(path, probe_path);
        Ok("werbot 1.1.1 (commit x)".into())
    })
    .unwrap();

    assert_eq!(
        found,
        Detected {
            path: final_path.clone(),
            version: "werbot 1.1.1 (commit x)".into(),
        }
    );
    assert_eq!(fs::read(&final_path).unwrap(), PAYLOAD);
    assert!(!plan.temp_dir.exists());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(&final_path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o755);
    }
}

#[test]
fn a_checksum_mismatch_keeps_the_old_binary_and_cleans_up() {
    let dir = temp("checksum-mismatch");
    let target = host_target().unwrap();
    let name = archive_name();
    let archive = archive_bytes(target, archive::expected_member(), PAYLOAD);
    let checksums = format!("{}  {name}\n", "0".repeat(64));
    let server = standard_server(&name, &archive, &checksums);
    let plan = plan(&dir, &server.base);
    let final_path = plan.install_dir.join(archive::expected_member());
    fs::create_dir_all(&plan.install_dir).unwrap();
    fs::write(&final_path, OLD).unwrap();

    let err = run(&plan, &test_agent(), |_| unreachable!()).unwrap_err();

    assert!(err.contains("checksum"), "unexpected error: {err}");
    assert_eq!(fs::read(&final_path).unwrap(), OLD);
    assert!(!plan.temp_dir.exists());
}

#[test]
fn a_missing_checksum_entry_is_an_error() {
    let dir = temp("checksum-missing");
    let target = host_target().unwrap();
    let name = archive_name();
    let archive = archive_bytes(target, archive::expected_member(), PAYLOAD);
    let checksums = format!("{}  other.tar.gz\n", sha256(&archive));
    let server = standard_server(&name, &archive, &checksums);
    let plan = plan(&dir, &server.base);

    let err = run(&plan, &test_agent(), |_| unreachable!()).unwrap_err();

    assert!(err.contains("checksum"), "unexpected error: {err}");
    assert!(!plan.install_dir.join(archive::expected_member()).exists());
    assert!(!plan.temp_dir.exists());
}

#[test]
fn a_missing_archive_asset_is_an_error() {
    let dir = temp("asset-missing");
    let target = host_target().unwrap();
    let name = archive_name();
    let archive = archive_bytes(target, archive::expected_member(), PAYLOAD);
    let checksums = format!("{}  {name}\n", sha256(&archive));
    let checksums = checksums.clone();
    let server = serve_release(move |path, base| match path {
        "/releases/latest" => (200, release_json(base, &["checksums.txt"])),
        "/checksums.txt" => (200, checksums.clone().into_bytes()),
        _ => (404, Vec::new()),
    });
    let plan = plan(&dir, &server.base);

    let err = run(&plan, &test_agent(), |_| unreachable!()).unwrap_err();

    assert!(err.contains(&name), "unexpected error: {err}");
    assert!(!plan.temp_dir.exists());
}

#[test]
fn a_missing_checksums_asset_is_an_error() {
    let dir = temp("checksums-asset-missing");
    let target = host_target().unwrap();
    let name = archive_name();
    let archive = archive_bytes(target, archive::expected_member(), PAYLOAD);
    let archive_copy = archive.clone();
    let name_copy = name.clone();
    let server = serve_release(move |path, base| {
        if path == "/releases/latest" {
            (200, release_json(base, &[name_copy.as_str()]))
        } else if path == format!("/{name_copy}") {
            (200, archive_copy.clone())
        } else {
            (404, Vec::new())
        }
    });
    let plan = plan(&dir, &server.base);

    let err = run(&plan, &test_agent(), |_| unreachable!()).unwrap_err();

    assert!(err.contains("checksums"), "unexpected error: {err}");
    assert!(!plan.temp_dir.exists());
}

#[test]
fn an_archive_404_is_an_error() {
    let dir = temp("archive-404");
    let target = host_target().unwrap();
    let name = archive_name();
    let archive = archive_bytes(target, archive::expected_member(), PAYLOAD);
    let checksums = format!("{}  {name}\n", sha256(&archive));
    let name_copy = name.clone();
    let checksums = checksums.clone();
    let server = serve_release(move |path, base| {
        if path == "/releases/latest" {
            (
                200,
                release_json(base, &[name_copy.as_str(), "checksums.txt"]),
            )
        } else if path == "/checksums.txt" {
            (200, checksums.clone().into_bytes())
        } else {
            (404, Vec::new())
        }
    });
    let plan = plan(&dir, &server.base);

    let err = run(&plan, &test_agent(), |_| unreachable!()).unwrap_err();

    assert!(err.contains("404"), "unexpected error: {err}");
    assert!(!plan.temp_dir.exists());
}

#[test]
fn an_archive_without_the_member_is_an_error() {
    let dir = temp("archive-member");
    let target = host_target().unwrap();
    let name = archive_name();
    let archive = archive_bytes(target, "LICENSE", PAYLOAD);
    let checksums = format!("{}  {name}\n", sha256(&archive));
    let server = standard_server(&name, &archive, &checksums);
    let plan = plan(&dir, &server.base);

    let err = run(&plan, &test_agent(), |_| unreachable!()).unwrap_err();

    assert!(err.contains("expected member"), "unexpected error: {err}");
    assert!(!plan.install_dir.join(archive::expected_member()).exists());
    assert!(!plan.temp_dir.exists());
}

#[test]
fn a_probe_below_the_minimum_version_is_an_error() {
    let dir = temp("probe-old");
    let target = host_target().unwrap();
    let name = archive_name();
    let archive = archive_bytes(target, archive::expected_member(), PAYLOAD);
    let checksums = format!("{}  {name}\n", sha256(&archive));
    let server = standard_server(&name, &archive, &checksums);
    let plan = plan(&dir, &server.base);

    let err = run(&plan, &test_agent(), |_| {
        Ok("werbot 1.0.0 (commit x)".into())
    })
    .unwrap_err();

    assert!(
        err.contains("older than required"),
        "unexpected error: {err}"
    );
    assert!(!plan.install_dir.join(archive::expected_member()).exists());
    assert!(!plan.temp_dir.exists());
}

#[test]
fn a_failed_probe_is_an_error() {
    let dir = temp("probe-failed");
    let target = host_target().unwrap();
    let name = archive_name();
    let archive = archive_bytes(target, archive::expected_member(), PAYLOAD);
    let checksums = format!("{}  {name}\n", sha256(&archive));
    let server = standard_server(&name, &archive, &checksums);
    let plan = plan(&dir, &server.base);

    let err = run(&plan, &test_agent(), |_| {
        Err(CliError::Failed("boom".into()))
    })
    .unwrap_err();

    assert!(err.contains("boom"), "unexpected error: {err}");
    assert!(!plan.install_dir.join(archive::expected_member()).exists());
    assert!(!plan.temp_dir.exists());
}

#[test]
fn an_asset_with_a_similar_name_is_rejected() {
    let dir = temp("asset-similar");
    let target = host_target().unwrap();
    let name = archive_name();
    let similar = format!("{name}.sig");
    let archive = archive_bytes(target, archive::expected_member(), PAYLOAD);
    let checksums = format!("{}  {name}\n", sha256(&archive));
    let similar_copy = similar.clone();
    let checksums = checksums.clone();
    let server = serve_release(move |path, base| {
        if path == "/releases/latest" {
            (
                200,
                release_json(base, &[similar_copy.as_str(), "checksums.txt"]),
            )
        } else if path == "/checksums.txt" {
            (200, checksums.clone().into_bytes())
        } else {
            (404, Vec::new())
        }
    });
    let plan = plan(&dir, &server.base);

    let err = run(&plan, &test_agent(), |_| unreachable!()).unwrap_err();

    assert!(err.contains(&name), "unexpected error: {err}");
    assert!(!plan.temp_dir.exists());
}

#[cfg(unix)]
mod install {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    fn mode(path: &Path) -> u32 {
        fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn install_binary_replaces_the_binary_and_sets_the_mode() {
        let dir = temp("install-replace");
        let final_path = dir.join("werbot");
        fs::write(&final_path, OLD).unwrap();
        fs::set_permissions(&final_path, fs::Permissions::from_mode(0o644)).unwrap();
        let temp_path = dir.join(".werbot.tmp");
        fs::write(&temp_path, PAYLOAD).unwrap();
        fs::set_permissions(&temp_path, fs::Permissions::from_mode(0o600)).unwrap();

        install_binary(&temp_path, &final_path).unwrap();

        assert_eq!(fs::read(&final_path).unwrap(), PAYLOAD);
        assert_eq!(mode(&final_path), 0o755);
        assert!(!temp_path.exists());
    }

    #[test]
    fn install_binary_keeps_the_old_binary_when_the_mode_fails() {
        let dir = temp("install-mode-failure");
        let final_path = dir.join("werbot");
        fs::write(&final_path, OLD).unwrap();
        let temp_path = dir.join(".werbot.tmp");
        fs::write(&temp_path, PAYLOAD).unwrap();

        let err = install_unix(
            &temp_path,
            &final_path,
            |_| Err("chmod denied".into()),
            |_, _| Ok(()),
        )
        .unwrap_err();

        assert!(err.contains("chmod denied"), "unexpected error: {err}");
        assert_eq!(fs::read(&final_path).unwrap(), OLD);
        assert!(!temp_path.exists());
    }

    #[test]
    fn install_binary_keeps_the_old_binary_when_the_rename_fails() {
        let dir = temp("install-rename-failure");
        let final_path = dir.join("werbot");
        fs::write(&final_path, OLD).unwrap();
        let temp_path = dir.join(".werbot.tmp");
        fs::write(&temp_path, PAYLOAD).unwrap();

        let err = install_unix(
            &temp_path,
            &final_path,
            |path| {
                fs::set_permissions(path, fs::Permissions::from_mode(0o755))
                    .map_err(|error| error.to_string())
            },
            |_, _| Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied)),
        )
        .unwrap_err();

        assert!(!err.is_empty());
        assert_eq!(fs::read(&final_path).unwrap(), OLD);
        assert!(!temp_path.exists());
    }
}
