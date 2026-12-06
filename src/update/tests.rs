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
        CheckOutcome::Newer { release } => assert_eq!(release.tag, "v9.9.9"),
        other => panic!("unexpected outcome: {other:?}"),
    }
}

#[test]
fn check_reports_up_to_date_for_equal_older_and_bad_remote_tags() {
    for tag in ["v0.1.0", "v0.0.9", "nightly"] {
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
    for phase in [UpdatePhase::Checking, UpdatePhase::Available] {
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
    update.finish_check(Ok(CheckOutcome::Newer {
        release: built_release("v0.2.0", &["werbot-tray_0.2.0_macos_universal.zip"]),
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
        (UpdatePhase::Error, "error"),
    ] {
        let value = serde_json::to_value(update_in(phase).view()).unwrap();
        assert_eq!(value["state"], serde_json::json!(name));
    }
}
