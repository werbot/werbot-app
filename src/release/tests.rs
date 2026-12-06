use std::path::PathBuf;

use super::*;
use crate::test_http::{self, Server};

const SHA256: &str = "3467185b85e53595f0bcb4f3b09a146acb97cef5c50f5e100b848ebb47ed94aa";
const CONTENT: &[u8] = b"hello release archive\n";

fn temp(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("werbot-tray-release-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn body_server(body: String) -> Server {
    test_http::serve(move |_| (200, body.clone().into_bytes()))
}

fn json_server(draft: bool, prerelease: bool) -> Server {
    body_server(format!(
        r#"{{"tag_name":"v1.1.1","draft":{draft},"prerelease":{prerelease},"assets":[{{"name":"werbot_1.1.1_darwin_arm64.tar.gz","browser_download_url":"https://example.invalid/werbot_1.1.1_darwin_arm64.tar.gz"}}]}}"#
    ))
}

#[test]
fn host_target_matches_the_build() {
    let target = host_target().unwrap();
    let os = if cfg!(target_os = "macos") {
        "darwin"
    } else if cfg!(target_os = "linux") {
        "linux"
    } else {
        "windows"
    };
    let arch = if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "amd64"
    };
    assert_eq!(target, Target { os, arch });
}

#[test]
fn asset_name_covers_every_target() {
    let cases = [
        (
            Target {
                os: "darwin",
                arch: "arm64",
            },
            "werbot_1.1.1_darwin_arm64.tar.gz",
        ),
        (
            Target {
                os: "darwin",
                arch: "amd64",
            },
            "werbot_1.1.1_darwin_amd64.tar.gz",
        ),
        (
            Target {
                os: "linux",
                arch: "arm64",
            },
            "werbot_1.1.1_linux_arm64.tar.gz",
        ),
        (
            Target {
                os: "linux",
                arch: "amd64",
            },
            "werbot_1.1.1_linux_amd64.tar.gz",
        ),
        (
            Target {
                os: "windows",
                arch: "arm64",
            },
            "werbot_1.1.1_windows_arm64.zip",
        ),
        (
            Target {
                os: "windows",
                arch: "amd64",
            },
            "werbot_1.1.1_windows_amd64.zip",
        ),
    ];
    for (target, expected) in cases {
        assert_eq!(asset_name("v1.1.1", target).unwrap(), expected);
    }
}

#[test]
fn asset_name_rejects_wrong_tags() {
    let target = Target {
        os: "linux",
        arch: "amd64",
    };
    for tag in ["", "v", "1.1.1", "v1.1.1/evil", "v1.1.1 ", "v1 1.1"] {
        assert!(
            asset_name(tag, target).is_err(),
            "tag {tag:?} must be rejected"
        );
    }
}

#[test]
fn asset_name_rejects_unsupported_targets() {
    let unsupported_arch = Target {
        os: "linux",
        arch: "mips64",
    };
    let unsupported_os = Target {
        os: "freebsd",
        arch: "amd64",
    };
    assert!(asset_name("v1.1.1", unsupported_arch).is_err());
    assert!(asset_name("v1.1.1", unsupported_os).is_err());
}

#[test]
fn checksum_for_matches_names_and_normalizes_hex() {
    let text = format!(
        "{SHA256}  werbot_plain.tar.gz\n{SHA256} *werbot_star.tar.gz\n",
        SHA256 = SHA256.to_uppercase()
    );
    assert_eq!(
        checksum_for(&text, "werbot_plain.tar.gz"),
        Some(SHA256.to_string())
    );
    assert_eq!(
        checksum_for(&text, "werbot_star.tar.gz"),
        Some(SHA256.to_string())
    );
    assert_eq!(checksum_for(&text, "werbot_missing.tar.gz"), None);
    assert_eq!(checksum_for(&text, "werbot_plain.tar.gz.bak"), None);
    assert_eq!(
        checksum_for("not-a-hash  werbot_plain.tar.gz", "werbot_plain.tar.gz"),
        None
    );
}

#[test]
fn fetch_latest_parses_the_release() {
    let server = json_server(false, false);
    let api = format!("{}/releases/latest", server.base);
    let release = fetch_latest(&test_agent(), &api).unwrap();
    assert_eq!(release.tag, "v1.1.1");
    assert_eq!(
        release.assets,
        vec![Asset {
            name: "werbot_1.1.1_darwin_arm64.tar.gz".to_string(),
            url: "https://example.invalid/werbot_1.1.1_darwin_arm64.tar.gz".to_string(),
        }]
    );
}

#[test]
fn fetch_latest_rejects_drafts_and_prereleases() {
    for (draft, prerelease) in [(true, false), (false, true)] {
        let server = json_server(draft, prerelease);
        let api = format!("{}/releases/latest", server.base);
        assert!(
            fetch_latest(&test_agent(), &api).is_err(),
            "draft={draft} prerelease={prerelease} must be rejected"
        );
    }
}

#[test]
fn fetch_latest_rejects_an_empty_tag() {
    let server = body_server(r#"{"tag_name":"","draft":false,"prerelease":false,"assets":[{"name":"werbot_1.1.1_darwin_arm64.tar.gz","browser_download_url":"https://example.invalid/werbot_1.1.1_darwin_arm64.tar.gz"}]}"#.to_string());
    let api = format!("{}/releases/latest", server.base);
    assert!(fetch_latest(&test_agent(), &api).is_err());
}

#[test]
fn fetch_latest_rejects_empty_assets() {
    let server = body_server(
        r#"{"tag_name":"v1.1.1","draft":false,"prerelease":false,"assets":[]}"#.to_string(),
    );
    let api = format!("{}/releases/latest", server.base);
    assert!(fetch_latest(&test_agent(), &api).is_err());
}

#[test]
fn fetch_latest_rejects_malformed_json() {
    let server = body_server("not json".to_string());
    let api = format!("{}/releases/latest", server.base);
    assert!(fetch_latest(&test_agent(), &api).is_err());
}

#[test]
fn fetch_latest_rejects_an_over_limit_body() {
    let body = vec![b'x'; (MAX_API_BODY + 1) as usize];
    let server = test_http::serve(move |_| (200, body.clone()));
    let api = format!("{}/releases/latest", server.base);
    let err = fetch_latest(&test_agent(), &api).unwrap_err();
    assert!(err.contains("limit"), "unexpected error: {err}");
}

#[test]
fn fetch_text_reads_the_body() {
    let server = body_server("checksums".to_string());
    let url = format!("{}/checksums.txt", server.base);
    assert_eq!(fetch_text(&test_agent(), &url, 64).unwrap(), "checksums");
}

#[test]
fn fetch_text_enforces_the_limit() {
    let server = body_server("0123456789".to_string());
    let url = format!("{}/checksums.txt", server.base);
    let err = fetch_text(&test_agent(), &url, 5).unwrap_err();
    assert!(err.contains("limit"), "unexpected error: {err}");
}

#[test]
fn download_writes_bytes_and_returns_the_sha256() {
    let server = body_server(String::from_utf8(CONTENT.to_vec()).unwrap());
    let url = format!("{}/archive.tar.gz", server.base);
    let dest = temp("download").join("archive.tar.gz");
    let digest = download(&test_agent(), &url, &dest, MAX_ARCHIVE_BODY).unwrap();
    assert_eq!(std::fs::read(&dest).unwrap(), CONTENT);
    assert_eq!(digest, SHA256);
    assert_eq!(digest.len(), 64);
    assert!(
        digest
            .chars()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
    );
}

#[test]
fn download_removes_the_partial_file_over_the_limit() {
    let body = vec![0_u8; 32];
    let server = test_http::serve(move |_| (200, body.clone()));
    let url = format!("{}/archive.tar.gz", server.base);
    let dest = temp("over-limit").join("archive.tar.gz");
    let err = download(&test_agent(), &url, &dest, 16).unwrap_err();
    assert!(err.contains("limit"), "unexpected error: {err}");
    assert!(!dest.exists());
}

#[test]
fn fetch_latest_optional_maps_404_to_none() {
    let server = test_http::serve(|_| (404, Vec::new()));
    let api = format!("{}/releases/latest", server.base);
    assert_eq!(fetch_latest_optional(&test_agent(), &api).unwrap(), None);
    let err = fetch_latest(&test_agent(), &api).unwrap_err();
    assert!(err.contains("404"), "unexpected error: {err}");
}
