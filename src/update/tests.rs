use std::path::PathBuf;

use sha2::{Digest, Sha256};

use super::install::*;
use super::*;
use crate::release::{Asset, Release, Target, test_agent};
use crate::test_http::{self, Server};

fn selection(os: &'static str, arch: &'static str) -> Selection {
    Selection {
        target: Target { os, arch },
        appimage: false,
    }
}

fn appimage_selection() -> Selection {
    Selection {
        target: Target {
            os: "linux",
            arch: "amd64",
        },
        appimage: true,
    }
}

fn built_release(tag: &str, names: &[&str]) -> Release {
    Release {
        tag: tag.to_string(),
        assets: names
            .iter()
            .map(|name| Asset {
                name: (*name).to_string(),
                url: format!("https://example.invalid/{name}"),
            })
            .collect(),
    }
}

#[test]
fn version_parses_prefixes_suffixes_and_missing_components() {
    for (input, expected) in [
        ("v0.1.0", (0, 1, 0)),
        ("0.1.0", (0, 1, 0)),
        ("v0.2", (0, 2, 0)),
        ("1", (1, 0, 0)),
        ("v0.2.0-beta.1", (0, 2, 0)),
        ("v0.2.0+build.7", (0, 2, 0)),
        ("10.20.30", (10, 20, 30)),
    ] {
        assert_eq!(parse_version(input), Some(expected), "{input}");
    }
}

#[test]
fn version_rejects_unparsable_values() {
    for input in ["", "v", "x.y.z", "0.1.2.3", "0..2", "v1.", ".1.2", "1.2.-3"] {
        assert_eq!(parse_version(input), None, "{input}");
    }
}

#[test]
fn version_compares_numerically() {
    assert!(!is_newer("v0.1.0", "0.1.0"));
    assert!(is_newer("v0.1.1", "0.1.0"));
    assert!(is_newer("v0.2.0", "0.1.9"));
    assert!(is_newer("v1.0.0", "0.9.9"));
    assert!(!is_newer("v0.1.0", "v0.1.1"));
    assert!(is_newer("v0.2", "0.1.9"));
    assert!(is_newer("v0.2.0-beta.1", "0.1.9"));
    assert!(is_newer("v0.2.1+build.7", "0.2.0"));
}

#[test]
fn version_unparsable_sides_are_never_newer() {
    assert!(!is_newer("x.y.z", "0.1.0"));
    assert!(!is_newer("v0.2.0", "x.y.z"));
    assert!(!is_newer("", "0.1.0"));
    assert!(!is_newer("0.1.2.3", "0.1.0"));
    assert!(!is_newer("0..2", "0.1.0"));
}

#[test]
fn asset_names_follow_the_release_contract() {
    assert_eq!(
        asset_name("v0.2.0", selection("darwin", "amd64")).unwrap(),
        "werbot-tray_0.2.0_macos_universal.zip"
    );
    assert_eq!(
        asset_name("v0.2.0", selection("darwin", "arm64")).unwrap(),
        "werbot-tray_0.2.0_macos_universal.zip"
    );
    assert_eq!(
        asset_name("v0.2.0", selection("windows", "amd64")).unwrap(),
        "werbot-tray_0.2.0_windows_x64.msi"
    );
    assert_eq!(
        asset_name("v0.2.0", selection("linux", "amd64")).unwrap(),
        "werbot-tray_0.2.0_linux_amd64.deb"
    );
    let image = asset_name("v0.2.0", appimage_selection()).unwrap();
    assert_eq!(image, "werbot-tray_0.2.0_linux_amd64.AppImage");
    assert!(image.contains("linux_amd64"));
    assert!(!image.contains("x86_64"));
}

#[test]
fn asset_name_rejects_bad_tags() {
    for tag in ["", "v", "0.2.0", "v0.2.0/evil", "v0.2.0 ", "v0 2"] {
        assert!(
            asset_name(tag, selection("linux", "amd64")).is_err(),
            "{tag:?}"
        );
    }
}

#[test]
fn asset_name_rejects_unsupported_hosts() {
    for selection in [selection("linux", "arm64"), selection("windows", "arm64")] {
        let err = asset_name("v0.2.0", selection).unwrap_err();
        assert!(err.contains("no update for this platform"), "{err}");
    }
    assert!(asset_name("v0.2.0", selection("freebsd", "amd64")).is_err());
    assert!(asset_name("v0.2.0", selection("linux", "mips64")).is_err());
}

#[test]
fn asset_picks_the_exact_release_asset() {
    let release = built_release(
        "v0.2.0",
        &[
            "werbot-tray_0.2.0_linux_amd64.deb",
            "werbot-tray_0.2.0_linux_amd64.AppImage",
        ],
    );
    let deb = pick_asset(&release, selection("linux", "amd64")).unwrap();
    assert_eq!(deb.name, "werbot-tray_0.2.0_linux_amd64.deb");
    assert_eq!(
        deb.url,
        "https://example.invalid/werbot-tray_0.2.0_linux_amd64.deb"
    );
    let image = pick_asset(&release, appimage_selection()).unwrap();
    assert_eq!(image.name, "werbot-tray_0.2.0_linux_amd64.AppImage");
}

#[test]
fn asset_prefers_the_platform_file_and_falls_back_on_linux() {
    let only_image = built_release("v0.2.0", &["werbot-tray_0.2.0_linux_amd64.AppImage"]);
    assert_eq!(
        pick_asset(&only_image, selection("linux", "amd64"))
            .unwrap()
            .name,
        "werbot-tray_0.2.0_linux_amd64.AppImage"
    );
    let only_deb = built_release("v0.2.0", &["werbot-tray_0.2.0_linux_amd64.deb"]);
    assert_eq!(
        pick_asset(&only_deb, appimage_selection()).unwrap().name,
        "werbot-tray_0.2.0_linux_amd64.deb"
    );
}

#[test]
fn asset_reports_a_missing_host_file() {
    let other_platforms = built_release(
        "v0.2.0",
        &[
            "werbot-tray_0.2.0_macos_universal.zip",
            "werbot-tray_0.2.0_windows_x64.msi",
        ],
    );
    assert!(pick_asset(&other_platforms, selection("linux", "amd64")).is_err());
    assert!(pick_asset(&built_release("v0.2.0", &[]), selection("darwin", "arm64")).is_err());
}

fn json_release(tag: &str, names: &[&str]) -> String {
    let assets: Vec<String> = names
        .iter()
        .map(|name| {
            format!(
                r#"{{"name":"{name}","browser_download_url":"https://example.invalid/{name}"}}"#
            )
        })
        .collect();
    format!(
        r#"{{"tag_name":"{tag}","draft":false,"prerelease":false,"assets":[{}]}}"#,
        assets.join(",")
    )
}

fn json_api(body: String) -> (Server, String) {
    let server = test_http::serve(move |_| (200, body.clone().into_bytes()));
    let api = format!("{}/releases/latest", server.base);
    (server, api)
}

#[test]
fn check_reports_a_newer_release() {
    let (_server, api) = json_api(json_release(
        "v9.9.9",
        &["werbot-tray_9.9.9_macos_universal.zip"],
    ));
    let result = check(&test_agent(), &api, "0.1.0", selection("darwin", "arm64")).unwrap();
    match result {
        CheckOutcome::Newer { release, asset } => {
            assert_eq!(release.tag, "v9.9.9");
            assert_eq!(asset.name, "werbot-tray_9.9.9_macos_universal.zip");
        }
        other => panic!("unexpected outcome: {other:?}"),
    }
}

#[test]
fn check_reports_up_to_date_for_equal_older_and_bad_remote_tags() {
    for tag in ["v0.1.0", "v0.0.9", "0.2.0", "nightly"] {
        let (_server, api) = json_api(json_release(
            tag,
            &["werbot-tray_9.9.9_macos_universal.zip"],
        ));
        assert_eq!(
            check(&test_agent(), &api, "0.1.0", selection("darwin", "arm64")).unwrap(),
            CheckOutcome::UpToDate,
            "{tag}"
        );
    }
}

#[test]
fn check_reports_no_releases_on_404() {
    let server = test_http::serve(|_| (404, Vec::new()));
    let api = format!("{}/releases/latest", server.base);
    assert_eq!(
        check(&test_agent(), &api, "0.1.0", selection("darwin", "arm64")).unwrap(),
        CheckOutcome::NoReleases
    );
}

#[test]
fn check_fails_on_a_server_error() {
    let server = test_http::serve(|_| (500, b"boom".to_vec()));
    let api = format!("{}/releases/latest", server.base);
    assert!(check(&test_agent(), &api, "0.1.0", selection("darwin", "arm64")).is_err());
}

#[test]
fn check_rejects_drafts_and_prereleases() {
    for (draft, prerelease) in [(true, false), (false, true)] {
        let body = format!(
            r#"{{"tag_name":"v9.9.9","draft":{draft},"prerelease":{prerelease},"assets":[{{"name":"werbot-tray_9.9.9_macos_universal.zip","browser_download_url":"https://example.invalid/x"}}]}}"#
        );
        let (_server, api) = json_api(body);
        assert!(
            check(&test_agent(), &api, "0.1.0", selection("darwin", "arm64")).is_err(),
            "draft={draft} prerelease={prerelease}"
        );
    }
}

#[test]
fn check_reports_an_unsupported_host() {
    let (_server, api) = json_api(json_release(
        "v9.9.9",
        &["werbot-tray_9.9.9_linux_amd64.deb"],
    ));
    assert_eq!(
        check(&test_agent(), &api, "0.1.0", selection("linux", "arm64")).unwrap(),
        CheckOutcome::Unsupported
    );

    let (_server, api) = json_api(json_release(
        "v9.9.9",
        &["werbot-tray_9.9.9_windows_x64.msi"],
    ));
    assert_eq!(
        check(&test_agent(), &api, "0.1.0", selection("darwin", "arm64")).unwrap(),
        CheckOutcome::Unsupported
    );
}

#[test]
fn check_rejects_an_invalid_local_version() {
    let err = check(
        &test_agent(),
        "http://127.0.0.1:9",
        "x.y.z",
        selection("darwin", "arm64"),
    )
    .unwrap_err();
    assert!(err.contains("invalid local version"), "{err}");
}

fn update_in(phase: UpdatePhase) -> Update {
    Update {
        phase,
        ..Update::default()
    }
}

#[test]
fn state_starts_idle_with_exactly_three_keys() {
    let view = Update::default().view();
    assert_eq!(view.state, UpdatePhase::Idle);
    assert_eq!(view.version, None);
    assert_eq!(view.message, None);

    let value = serde_json::to_value(view).unwrap();
    assert_eq!(
        value,
        serde_json::json!({"state": "idle", "version": null, "message": null})
    );
}

#[test]
fn state_begins_checks_from_idle_latest_and_error_only() {
    for phase in [UpdatePhase::Idle, UpdatePhase::Latest, UpdatePhase::Error] {
        let mut update = update_in(phase);
        assert!(update.begin_check(true), "{phase:?}");
        assert_eq!(update.view().state, UpdatePhase::Checking);
    }
    for phase in [
        UpdatePhase::Checking,
        UpdatePhase::Available,
        UpdatePhase::Downloading,
        UpdatePhase::Ready,
    ] {
        let mut update = update_in(phase);
        assert!(!update.begin_check(true), "{phase:?}");
        assert_eq!(update.view().state, phase);
    }
}

#[test]
fn state_finish_check_applies_only_while_checking() {
    let mut update = update_in(UpdatePhase::Idle);
    update.finish_check(Ok(CheckOutcome::UpToDate));
    assert_eq!(update.view().state, UpdatePhase::Idle);

    let mut update = Update::default();
    assert!(update.begin_check(true));
    update.finish_check(Ok(CheckOutcome::UpToDate));
    assert_eq!(update.view().state, UpdatePhase::Latest);
}

#[test]
fn state_newer_release_becomes_available_with_the_version() {
    let mut update = Update::default();
    assert!(update.begin_check(true));
    let release = built_release("v0.2.0", &["werbot-tray_0.2.0_macos_universal.zip"]);
    update.finish_check(Ok(CheckOutcome::Newer {
        asset: release.assets[0].clone(),
        release,
    }));
    let view = update.view();
    assert_eq!(view.state, UpdatePhase::Available);
    assert_eq!(view.version.as_deref(), Some("0.2.0"));
    assert_eq!(view.message, None);
}

#[test]
fn state_no_releases_is_manual_error_and_silent_auto_idle() {
    let mut update = Update::default();
    assert!(update.begin_check(true));
    update.finish_check(Ok(CheckOutcome::NoReleases));
    let view = update.view();
    assert_eq!(view.state, UpdatePhase::Error);
    assert_eq!(
        view.message.as_deref(),
        Some("No releases have been published yet.")
    );
    assert_eq!(view.version, None);

    let mut update = Update::default();
    assert!(update.begin_check(false));
    update.finish_check(Ok(CheckOutcome::NoReleases));
    assert_eq!(
        update.view(),
        UpdateView {
            state: UpdatePhase::Idle,
            version: None,
            message: None,
        }
    );
}

#[test]
fn state_unsupported_host_is_latest_with_a_message() {
    for manual in [true, false] {
        let mut update = Update::default();
        assert!(update.begin_check(manual));
        update.finish_check(Ok(CheckOutcome::Unsupported));
        let view = update.view();
        assert_eq!(view.state, UpdatePhase::Latest);
        assert_eq!(
            view.message.as_deref(),
            Some("No update for this platform.")
        );
        assert_eq!(view.version, None);
    }
}

#[test]
fn state_errors_are_manual_only() {
    let mut update = Update::default();
    assert!(update.begin_check(true));
    update.finish_check(Err("network down".into()));
    let view = update.view();
    assert_eq!(view.state, UpdatePhase::Error);
    assert_eq!(view.message.as_deref(), Some("network down"));

    let mut update = Update::default();
    assert!(update.begin_check(false));
    update.finish_check(Err("network down".into()));
    let view = update.view();
    assert_eq!(view.state, UpdatePhase::Idle);
    assert_eq!(view.message, None);
}

#[test]
fn state_serializes_each_phase() {
    for (phase, name) in [
        (UpdatePhase::Idle, "idle"),
        (UpdatePhase::Checking, "checking"),
        (UpdatePhase::Latest, "latest"),
        (UpdatePhase::Available, "available"),
        (UpdatePhase::Downloading, "downloading"),
        (UpdatePhase::Ready, "ready"),
        (UpdatePhase::Error, "error"),
    ] {
        let value = serde_json::to_value(update_in(phase).view()).unwrap();
        assert_eq!(value["state"], serde_json::json!(name));
    }
}

fn available_update() -> (Update, Release, Asset) {
    let release = built_release("v0.2.0", &[UPDATE_ASSET]);
    let asset = release.assets[0].clone();
    let mut update = Update::default();
    assert!(update.begin_check(true));
    update.finish_check(Ok(CheckOutcome::Newer {
        release: release.clone(),
        asset: asset.clone(),
    }));
    (update, release, asset)
}

fn download_outcome(saved: Saved, launch_error: Option<&str>) -> DownloadOutcome {
    DownloadOutcome {
        saved,
        launch_error: launch_error.map(str::to_string),
    }
}

#[test]
fn state_download_starts_only_from_a_pinned_available_release() {
    let (mut update, release, asset) = available_update();
    assert_eq!(update.begin_download(), Some((release, asset)));
    assert_eq!(update.view().state, UpdatePhase::Downloading);
    assert_eq!(update.begin_download(), None);

    for phase in [
        UpdatePhase::Idle,
        UpdatePhase::Checking,
        UpdatePhase::Latest,
        UpdatePhase::Downloading,
        UpdatePhase::Ready,
        UpdatePhase::Error,
    ] {
        let mut update = update_in(phase);
        assert_eq!(update.begin_download(), None, "{phase:?}");
    }
    let mut unpinned = update_in(UpdatePhase::Available);
    assert_eq!(unpinned.begin_download(), None);
}

#[test]
fn state_a_late_check_never_overwrites_a_download() {
    let (mut update, release, asset) = available_update();
    assert_eq!(update.begin_download(), Some((release, asset)));

    let newer = built_release("v9.9.9", &["werbot-tray_9.9.9_linux_amd64.deb"]);
    update.finish_check(Ok(CheckOutcome::Newer {
        asset: newer.assets[0].clone(),
        release: newer,
    }));

    assert_eq!(update.view().state, UpdatePhase::Downloading);
    assert_eq!(update.view().version.as_deref(), Some("0.2.0"));
    assert_eq!(update.begin_download(), None);

    let saved = saved_for(Handoff::Package, UPDATE_ASSET);
    let message = ready_message(&saved);
    update.finish_download(Ok(download_outcome(saved, None)));
    let view = update.view();
    assert_eq!(view.state, UpdatePhase::Ready);
    assert_eq!(view.version.as_deref(), Some("0.2.0"));
    assert_eq!(view.message.as_deref(), Some(message.as_str()));
}

#[test]
fn state_download_success_becomes_ready_with_the_message() {
    let (mut update, ..) = available_update();
    assert!(update.begin_download().is_some());
    let saved = saved_for(Handoff::Reveal, "werbot-tray_0.2.0_macos_universal.zip");
    let message = ready_message(&saved);
    update.finish_download(Ok(download_outcome(saved, None)));

    let view = update.view();
    assert_eq!(view.state, UpdatePhase::Ready);
    assert_eq!(view.version.as_deref(), Some("0.2.0"));
    assert_eq!(view.message.as_deref(), Some(message.as_str()));
}

#[test]
fn state_launch_failure_is_error_with_the_saved_path() {
    let (mut update, ..) = available_update();
    assert!(update.begin_download().is_some());
    let saved = saved_for(Handoff::Package, UPDATE_ASSET);
    let message = launch_failure_message(&saved, "permission denied");
    update.finish_download(Ok(download_outcome(saved, Some("permission denied"))));

    let view = update.view();
    assert_eq!(view.state, UpdatePhase::Error);
    assert_eq!(view.version.as_deref(), Some("0.2.0"));
    assert_eq!(view.message.as_deref(), Some(message.as_str()));
}

#[test]
fn state_save_failure_is_error_with_the_version_kept() {
    let (mut update, ..) = available_update();
    assert!(update.begin_download().is_some());
    update.finish_download(Err(format!("checksum mismatch for {UPDATE_ASSET}")));

    let view = update.view();
    assert_eq!(view.state, UpdatePhase::Error);
    assert_eq!(view.version.as_deref(), Some("0.2.0"));
    assert_eq!(
        view.message.as_deref(),
        Some(format!("checksum mismatch for {UPDATE_ASSET}").as_str())
    );
}

#[test]
fn state_finish_download_applies_only_while_downloading() {
    for phase in [
        UpdatePhase::Idle,
        UpdatePhase::Checking,
        UpdatePhase::Latest,
        UpdatePhase::Available,
        UpdatePhase::Ready,
        UpdatePhase::Error,
    ] {
        let mut update = update_in(phase);
        update.finish_download(Ok(download_outcome(
            saved_for(Handoff::Package, UPDATE_ASSET),
            None,
        )));
        assert_eq!(update.view().state, phase, "{phase:?}");
    }
}

const UPDATE_BYTES: &[u8] = b"installer bytes v0.2.0";
const UPDATE_ASSET: &str = "werbot-tray_0.2.0_linux_amd64.deb";

fn update_temp(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("werbot-tray-update-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn sha256(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

struct UpdateServer {
    _server: Server,
    release: Release,
    asset: Asset,
}

fn update_server(name: &str, body: Vec<u8>, checksums: String) -> UpdateServer {
    let route_name = name.to_string();
    let server = test_http::serve(move |path| {
        if path == "/checksums.txt" {
            (200, checksums.clone().into_bytes())
        } else if path == format!("/{route_name}") {
            (200, body.clone())
        } else {
            (404, Vec::new())
        }
    });
    let asset = Asset {
        name: name.to_string(),
        url: format!("{}/{name}", server.base),
    };
    let release = Release {
        tag: "v0.2.0".to_string(),
        assets: vec![
            asset.clone(),
            Asset {
                name: "checksums.txt".to_string(),
                url: format!("{}/checksums.txt", server.base),
            },
        ],
    };
    UpdateServer {
        _server: server,
        release,
        asset,
    }
}

fn valid_checksums(name: &str, body: &[u8]) -> String {
    format!("{}  {name}\n", sha256(body))
}

#[test]
fn save_downloads_and_verifies_the_asset() {
    let dir = update_temp("save-success");
    let server = update_server(
        UPDATE_ASSET,
        UPDATE_BYTES.to_vec(),
        valid_checksums(UPDATE_ASSET, UPDATE_BYTES),
    );
    let saved = save(&test_agent(), &server.release, &server.asset, &dir).unwrap();

    assert_eq!(std::fs::read(&saved.path).unwrap(), UPDATE_BYTES);
    assert_eq!(saved.path, dir.join(UPDATE_ASSET));
    assert_eq!(
        saved.path.file_name().unwrap().to_str().unwrap(),
        UPDATE_ASSET
    );
    assert_eq!(saved.version, "0.2.0");
    assert_eq!(saved.handoff, Handoff::Package);
    assert!(!dir.join(format!("{UPDATE_ASSET}.part")).exists());
}

#[test]
fn save_rejects_a_checksum_mismatch_and_removes_the_partial_file() {
    let dir = update_temp("save-mismatch");
    let server = update_server(
        UPDATE_ASSET,
        UPDATE_BYTES.to_vec(),
        valid_checksums(UPDATE_ASSET, b"tampered"),
    );
    let err = save(&test_agent(), &server.release, &server.asset, &dir).unwrap_err();

    assert!(err.contains(UPDATE_ASSET), "{err}");
    assert!(!dir.join(format!("{UPDATE_ASSET}.part")).exists());
    assert!(!dir.join(UPDATE_ASSET).exists());
}

#[test]
fn save_reports_a_missing_checksum_entry_and_leaves_no_file() {
    let dir = update_temp("save-no-entry");
    let server = update_server(
        UPDATE_ASSET,
        UPDATE_BYTES.to_vec(),
        valid_checksums("werbot-tray_0.2.0_windows_x64.msi", b"other"),
    );
    let err = save(&test_agent(), &server.release, &server.asset, &dir).unwrap_err();

    assert!(err.contains(UPDATE_ASSET), "{err}");
    assert!(!dir.join(format!("{UPDATE_ASSET}.part")).exists());
    assert!(!dir.join(UPDATE_ASSET).exists());
}

#[test]
fn save_names_the_asset_when_checksums_txt_is_missing() {
    let dir = update_temp("save-no-checksums");
    let mut server = update_server(UPDATE_ASSET, UPDATE_BYTES.to_vec(), String::new());
    server
        .release
        .assets
        .retain(|asset| asset.name != "checksums.txt");
    let err = save(&test_agent(), &server.release, &server.asset, &dir).unwrap_err();

    assert!(err.contains(UPDATE_ASSET), "{err}");
}

#[test]
fn save_reports_why_checksums_txt_failed() {
    let dir = update_temp("save-checksums-error");
    let mut server = update_server(UPDATE_ASSET, UPDATE_BYTES.to_vec(), String::new());
    for asset in &mut server.release.assets {
        if asset.name == "checksums.txt" {
            asset.url = asset.url.replace("/checksums.txt", "/missing.txt");
        }
    }
    let err = save(&test_agent(), &server.release, &server.asset, &dir).unwrap_err();

    assert!(err.starts_with("cannot download checksums.txt"), "{err}");
    assert!(err.len() > "cannot download checksums.txt".len(), "{err}");
}

#[test]
fn save_removes_a_stale_partial_file_before_starting() {
    let dir = update_temp("save-stale-part");
    std::fs::write(dir.join(format!("{UPDATE_ASSET}.part")), b"stale").unwrap();
    let server = update_server(
        UPDATE_ASSET,
        UPDATE_BYTES.to_vec(),
        valid_checksums("werbot-tray_0.2.0_windows_x64.msi", b"other"),
    );
    assert!(save(&test_agent(), &server.release, &server.asset, &dir).is_err());

    assert!(!dir.join(format!("{UPDATE_ASSET}.part")).exists());
}

#[test]
fn save_enforces_the_injected_body_limit() {
    let dir = update_temp("save-limit");
    let server = update_server(
        UPDATE_ASSET,
        UPDATE_BYTES.to_vec(),
        valid_checksums(UPDATE_ASSET, UPDATE_BYTES),
    );
    let err = save_with_limit(&test_agent(), &server.release, &server.asset, &dir, 4).unwrap_err();

    assert!(err.contains("limit"), "{err}");
    assert!(!dir.join(format!("{UPDATE_ASSET}.part")).exists());
    assert!(!dir.join(UPDATE_ASSET).exists());
}

#[test]
fn save_keeps_an_existing_file_when_the_checksum_fails() {
    let dir = update_temp("save-keeps-old");
    let old = b"previous verified download";
    std::fs::write(dir.join(UPDATE_ASSET), old).unwrap();
    let server = update_server(
        UPDATE_ASSET,
        UPDATE_BYTES.to_vec(),
        valid_checksums(UPDATE_ASSET, b"tampered"),
    );
    assert!(save(&test_agent(), &server.release, &server.asset, &dir).is_err());

    assert_eq!(std::fs::read(dir.join(UPDATE_ASSET)).unwrap(), old);
    assert!(!dir.join(format!("{UPDATE_ASSET}.part")).exists());
}

#[test]
fn save_replaces_an_existing_file_after_verification() {
    let dir = update_temp("save-replaces");
    std::fs::write(dir.join(UPDATE_ASSET), b"previous").unwrap();
    let server = update_server(
        UPDATE_ASSET,
        UPDATE_BYTES.to_vec(),
        valid_checksums(UPDATE_ASSET, UPDATE_BYTES),
    );
    let saved = save(&test_agent(), &server.release, &server.asset, &dir).unwrap();

    assert_eq!(saved.path, dir.join(UPDATE_ASSET));
    assert_eq!(std::fs::read(&saved.path).unwrap(), UPDATE_BYTES);
    assert!(!dir.join(format!("{UPDATE_ASSET}.old")).exists());
}

#[test]
fn save_removes_a_stale_old_file_from_an_earlier_crash() {
    let dir = update_temp("save-stale-old");
    std::fs::write(dir.join(format!("{UPDATE_ASSET}.old")), b"crashed").unwrap();
    let server = update_server(
        UPDATE_ASSET,
        UPDATE_BYTES.to_vec(),
        valid_checksums(UPDATE_ASSET, UPDATE_BYTES),
    );
    let saved = save(&test_agent(), &server.release, &server.asset, &dir).unwrap();

    assert_eq!(std::fs::read(&saved.path).unwrap(), UPDATE_BYTES);
    assert!(!dir.join(format!("{UPDATE_ASSET}.old")).exists());
}

#[test]
fn save_creates_a_missing_destination_parent() {
    let root = update_temp("save-missing-parent");
    let dir = root.join("nested/downloads");
    let server = update_server(
        UPDATE_ASSET,
        UPDATE_BYTES.to_vec(),
        valid_checksums(UPDATE_ASSET, UPDATE_BYTES),
    );
    let saved = save(&test_agent(), &server.release, &server.asset, &dir).unwrap();

    assert_eq!(std::fs::read(&saved.path).unwrap(), UPDATE_BYTES);
    assert!(dir.is_dir());
}

#[test]
fn save_fails_when_the_destination_is_a_regular_file() {
    let root = update_temp("save-file-destination");
    let dir = root.join("downloads");
    std::fs::write(&dir, b"not a directory").unwrap();
    let server = update_server(
        UPDATE_ASSET,
        UPDATE_BYTES.to_vec(),
        valid_checksums(UPDATE_ASSET, UPDATE_BYTES),
    );
    let err = save(&test_agent(), &server.release, &server.asset, &dir).unwrap_err();

    assert!(!err.is_empty());
    assert!(dir.is_file());
    assert!(!root.join(format!("{UPDATE_ASSET}.part")).exists());
}

fn saved_for(handoff: Handoff, name: &str) -> Saved {
    Saved {
        version: "0.2.0".to_string(),
        path: PathBuf::from("downloads").join(name),
        handoff,
    }
}

#[test]
fn handoff_follows_the_asset_extension() {
    for (name, expected) in [
        ("werbot-tray_0.2.0_macos_universal.zip", Handoff::Reveal),
        ("werbot-tray_0.2.0_windows_x64.msi", Handoff::Msi),
        ("werbot-tray_0.2.0_linux_amd64.deb", Handoff::Package),
        ("werbot-tray_0.2.0_linux_amd64.AppImage", Handoff::AppImage),
    ] {
        assert_eq!(handoff(name).unwrap(), expected, "{name}");
    }
}

#[test]
fn handoff_rejects_an_unknown_extension() {
    assert!(handoff("werbot-tray_0.2.0_linux_amd64.rpm").is_err());
    assert!(handoff("werbot-tray_0.2.0_linux_amd64").is_err());
}

#[test]
fn ready_messages_name_the_handoff() {
    let reveal = saved_for(Handoff::Reveal, "werbot-tray_0.2.0_macos_universal.zip");
    assert_eq!(
        ready_message(&reveal),
        format!("Update saved to {}. Finder is open.", reveal.path.display())
    );

    for (handoff, name) in [
        (Handoff::Msi, "werbot-tray_0.2.0_windows_x64.msi"),
        (Handoff::Package, "werbot-tray_0.2.0_linux_amd64.deb"),
    ] {
        let saved = saved_for(handoff, name);
        assert_eq!(
            ready_message(&saved),
            format!("Installer launched from {}.", saved.path.display())
        );
    }

    let image = saved_for(Handoff::AppImage, "werbot-tray_0.2.0_linux_amd64.AppImage");
    assert_eq!(
        ready_message(&image),
        format!(
            "Update saved to {}. The download folder is open.",
            image.path.display()
        )
    );
}

#[test]
fn launch_failure_message_keeps_the_path_and_the_error() {
    let saved = saved_for(Handoff::Package, "werbot-tray_0.2.0_linux_amd64.deb");
    assert_eq!(
        launch_failure_message(&saved, "permission denied"),
        format!(
            "Update saved to {}. Open it to finish installing. permission denied",
            saved.path.display()
        )
    );
}
