use wry::http::{Response, StatusCode, header};

use super::*;

fn text(response: &Response<std::borrow::Cow<'static, [u8]>>) -> String {
    String::from_utf8_lossy(response.body()).into_owned()
}

fn header(
    response: &Response<std::borrow::Cow<'static, [u8]>>,
    name: header::HeaderName,
) -> String {
    response.headers()[name].to_str().unwrap().to_string()
}

fn normalize_newlines(source: &str) -> String {
    source.replace("\r\n", "\n")
}

#[test]
fn serves_both_pages_with_csp() {
    for page in ["panel.html", "main.html"] {
        let response = respond(&format!("werbot://localhost/{page}"));
        assert_eq!(response.status(), StatusCode::OK);
        assert!(text(&response).contains("<!doctype html>"));
        assert_eq!(
            header(&response, header::CONTENT_TYPE),
            "text/html; charset=utf-8"
        );
        assert_eq!(header(&response, header::CONTENT_SECURITY_POLICY), CSP);
        assert_eq!(header(&response, header::X_CONTENT_TYPE_OPTIONS), "nosniff");
        assert_eq!(header(&response, header::CACHE_CONTROL), "no-store");
    }
}

#[test]
fn serves_styles_and_scripts() {
    let css = respond("werbot://localhost/base.css");
    assert_eq!(css.status(), StatusCode::OK);
    assert_eq!(
        header(&css, header::CONTENT_TYPE),
        "text/css; charset=utf-8"
    );

    let js = respond("werbot://localhost/lib.js");
    assert_eq!(js.status(), StatusCode::OK);
    assert_eq!(
        header(&js, header::CONTENT_TYPE),
        "text/javascript; charset=utf-8"
    );
}

#[test]
fn serves_windows_origin() {
    let response = respond("http://werbot.localhost/main.js");
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        header(&response, header::CONTENT_TYPE),
        "text/javascript; charset=utf-8"
    );
}

fn ui_dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("ui")
}

#[test]
fn serves_every_ui_file() {
    for entry in std::fs::read_dir(ui_dir()).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap();
        let response = respond(&format!("werbot://localhost/{name}"));
        assert_eq!(response.status(), StatusCode::OK, "{name} is not served");
        assert_eq!(
            response.body().as_ref(),
            std::fs::read(&path).unwrap(),
            "{name} serves stale bytes"
        );
        let expected = match path.extension().and_then(|ext| ext.to_str()) {
            Some("html") => HTML,
            Some("css") => CSS,
            Some("js") => JS,
            other => panic!("{name} has an unexpected extension {other:?}"),
        };
        assert_eq!(header(&response, header::CONTENT_TYPE), expected, "{name}");
    }
}

fn quoted_after<'a>(source: &'a str, marker: &str) -> Vec<&'a str> {
    source
        .match_indices(marker)
        .filter_map(|(index, _)| {
            let rest = &source[index + marker.len()..];
            rest.find('"').map(|end| &rest[..end])
        })
        .collect()
}

#[test]
fn every_referenced_ui_file_is_served() {
    for entry in std::fs::read_dir(ui_dir()).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap().to_owned();
        let source = std::fs::read_to_string(&path).unwrap();
        let mut refs = quoted_after(&source, "href=\"");
        refs.extend(quoted_after(&source, "src=\""));
        refs.extend(quoted_after(&source, "from \"./"));
        for reference in refs {
            assert_eq!(
                respond(&format!("werbot://localhost/{reference}")).status(),
                StatusCode::OK,
                "{name} references {reference}, which is not served"
            );
        }
    }
}

#[test]
fn rejects_unknown_and_traversal_paths() {
    for uri in [
        "werbot://localhost/Cargo.toml",
        "werbot://localhost/../Cargo.toml",
        "werbot://localhost/%2e%2e/Cargo.toml",
        "werbot://localhost/../src/main.rs",
        "https://example.com/panel.html",
        "werbot://example.com/panel.html",
    ] {
        assert_eq!(respond(uri).status(), StatusCode::NOT_FOUND, "{uri}");
    }
}

#[test]
fn builds_urls() {
    assert_eq!(url("panel.html"), "werbot://localhost/panel.html");
    assert_eq!(url("main.html"), "werbot://localhost/main.html");
}

#[test]
fn allows_only_app_origins() {
    assert!(allowed("werbot://localhost/panel.html"));
    assert!(allowed("werbot://localhost/main.js?x=1"));
    assert!(allowed("http://werbot.localhost/main.html"));
    assert!(allowed("about:blank"));
    assert!(!allowed("https://example.com"));
    assert!(!allowed("file:///etc/passwd"));
    assert!(!allowed("werbot://localhost.evil/panel.html"));
    assert!(!allowed("javascript:alert(1)"));
}

#[test]
fn panel_keeps_server_management_in_the_main_window() {
    for (name, source) in [
        ("panel.html", PANEL_HTML),
        ("panel.js", PANEL_JS),
        ("panel-view.js", PANEL_VIEW_JS),
    ] {
        let source = std::str::from_utf8(source).unwrap();
        for needle in [
            "add_server",
            "copy_server_url",
            "relogin",
            "logout",
            "Add server",
            "Copy URL",
            "Re-login",
            "Log out",
        ] {
            assert!(!source.contains(needle), "{name} still contains {needle}");
        }
    }

    let main_html = std::str::from_utf8(MAIN_HTML).unwrap();
    let main_js = std::str::from_utf8(MAIN_JS).unwrap();
    let main_view = std::str::from_utf8(MAIN_VIEW_JS).unwrap();
    assert!(main_html.contains("add_server"));
    assert!(main_js.contains("add_server"));
    for needle in ["copy_server_url", "relogin", "logout"] {
        assert!(main_js.contains(needle), "main.js lost {needle}");
        assert!(main_view.contains(needle), "main-view.js lost {needle}");
    }
}

#[test]
fn panel_setup_hint_never_downloads() {
    for (name, source) in [
        ("panel.html", PANEL_HTML),
        ("panel.js", PANEL_JS),
        ("panel-view.js", PANEL_VIEW_JS),
    ] {
        let source = std::str::from_utf8(source).unwrap();
        for needle in [
            "download_werbot",
            "open_releases",
            "Add server",
            "Copy URL",
            "Re-login",
            "Log out",
        ] {
            assert!(!source.contains(needle), "{name} still contains {needle}");
        }
        assert_eq!(
            source.contains("state.werbot"),
            name == "panel.js",
            "{name} must only read setup state from panel.js"
        );
    }
}

#[test]
fn panel_list_renderers_skip_setup_phase() {
    let js = normalize_newlines(std::str::from_utf8(PANEL_JS).unwrap());
    for name in ["function renderServers()", "function renderTunnels()"] {
        let start = js
            .find(name)
            .unwrap_or_else(|| panic!("panel.js is missing {name}"));
        let body = &js[start..];
        let body = &body[..body.find("\n}\n").expect("unterminated function body")];
        assert!(
            body.contains("setupPhase() !== \"ready\""),
            "{name} must skip the setup phase"
        );
    }
}

#[test]
fn panel_measures_its_content_without_a_viewport_cap() {
    let css = std::str::from_utf8(PANEL_CSS).unwrap();
    let rule = css
        .split(".panel {")
        .nth(1)
        .and_then(|rest| rest.split('}').next())
        .expect("panel.css has no .panel rule");
    assert!(rule.contains("max-height: 620px"), "{rule}");
    assert!(!rule.contains("100vh"), "{rule}");
}

#[test]
fn panel_compact_height_keeps_lightweight_switch_visible() {
    let css = normalize_newlines(std::str::from_utf8(PANEL_CSS).unwrap());
    let compact = css
        .split_once("@media (max-height: 280px)")
        .map(|(_, rest)| rest)
        .expect("panel.css has no compact height layout");
    let hides_switch = compact
        .match_indices(".panel-switch")
        .filter_map(|(index, _)| compact[index..].split_once('}').map(|(rule, _)| rule))
        .any(|rule| rule.contains("display: none"));
    assert!(
        !hides_switch,
        "compact panel layout must keep the lightweight switch visible"
    );
}

#[test]
fn brand_is_lowercase_and_the_version_lives_in_settings() {
    for (name, text) in [
        ("ui/main.html", std::str::from_utf8(MAIN_HTML).unwrap()),
        ("ui/panel.html", std::str::from_utf8(PANEL_HTML).unwrap()),
        (
            "ui/panel-view.js",
            std::str::from_utf8(PANEL_VIEW_JS).unwrap(),
        ),
        (
            "src/ui/main_window.rs",
            include_str!("../ui/main_window.rs"),
        ),
        ("src/ui/panel.rs", include_str!("../ui/panel.rs")),
        ("src/app_menu.rs", include_str!("../app_menu.rs")),
        ("README.md", include_str!("../../README.md")),
    ] {
        assert!(
            !text.contains("Werbot"),
            "{name} still capitalizes the brand"
        );
    }
    let main = std::str::from_utf8(MAIN_HTML).unwrap();
    assert!(!main.contains("id=\"app-version\""));
    assert!(main.contains("id=\"settings-app-version\""));
}

#[test]
fn brand_mark_keeps_its_gold_icon_and_size() {
    let base = normalize_newlines(std::str::from_utf8(BASE_CSS).unwrap());
    let tile = base
        .split(".brand-mark {")
        .nth(1)
        .and_then(|rest| rest.split('}').next())
        .expect("base.css has no .brand-mark rule");
    for needle in [
        "width: 26px;",
        "height: 26px;",
        "border-radius: 8px;",
        "background: #f7c618;",
        "color: #1d1d1f;",
    ] {
        assert!(tile.contains(needle), "brand-mark tile is missing {needle}");
    }
    let icon = base
        .split(".brand-mark .icon {")
        .nth(1)
        .and_then(|rest| rest.split('}').next())
        .expect("base.css has no .brand-mark icon rule");
    assert!(icon.contains("width: 22px;") && icon.contains("height: 22px;"));
    let main = normalize_newlines(std::str::from_utf8(MAIN_CSS).unwrap());
    assert!(
        !main.contains(".is-mac .sidebar-brand .brand-mark"),
        "macOS sidebar must keep the shared brand mark size"
    );
}

#[test]
fn main_setup_screen_covers_every_phase() {
    let html = std::str::from_utf8(MAIN_HTML).unwrap();
    let js = [MAIN_JS, MAIN_SETUP_JS]
        .map(|source| std::str::from_utf8(source).unwrap())
        .concat();

    assert!(html.contains(r#"<section class="page setup-page" id="setup" hidden>"#));
    for id in [
        "setup-title",
        "setup-message",
        "setup-spinner",
        "setup-status-title",
        "setup-path",
        "setup-version",
        "setup-download",
        "setup-error",
    ] {
        assert!(
            html.contains(&format!("id=\"{id}\"")),
            "main.html is missing {id}"
        );
    }
    for action in ["download_werbot", "open_releases", "refresh"] {
        assert!(
            html.contains(&format!("data-action=\"{action}\"")),
            "main.html is missing {action}"
        );
    }
    assert!(
        !html.contains(r#"id="setup" data-page"#),
        "the setup section must not be a page section"
    );

    for needle in [
        "renderSetup",
        "setupPhase",
        "Looking for werbot…",
        "werbot is not installed",
        "werbot needs an update",
        "werbot could not be started",
        "Downloading werbot…",
        "Checking common install locations and your PATH.",
        "Fetching the latest release from GitHub and verifying its checksum.",
        "download_werbot",
        "open_releases",
    ] {
        assert!(
            js.contains(needle),
            "main.js + main-setup.js are missing {needle}"
        );
    }
}

#[test]
fn styles_use_cc_switch_v7_tokens() {
    let theme = std::str::from_utf8(THEME_CSS).unwrap();
    for needle in [
        "--bg-app: #ffffff",
        "--bg-sidebar: #f5f5f7",
        "--bg-subtle: #efeff2",
        "--bg-selected: #e4e4ea",
        "--bg-card: #ffffff",
        "--border: #e4e4e9",
        "--border-strong: #cfcfd6",
        "--text-1: #18181b",
        "--action-bg: #f97316",
        "--action-fg: #ffffff",
        "--action-hover: #ea620a",
        "--action-text: #c2410c",
        "--action-soft: #fff1e6",
        "--ring: #f97316",
        "--inverse-bg: #18181b",
        "--control-off: #888890",
        "--success-soft: #e8f7ee",
        "--warning-soft: #fef3c7",
        "--danger-soft: #fee2e2",
        "--shadow-sm:",
        "--shadow-md:",
        "--shadow-lg:",
        "--radius-control: 6px",
        "--radius-panel: 10px",
        "--radius-dialog: 14px",
        "--h-control: 32px",
        "--h-control-sm: 28px",
        "--h-nav-row: 28px",
    ] {
        assert!(theme.contains(needle), "theme.css is missing {needle}");
    }
    for needle in [
        ":root[data-theme=\"dark\"]",
        ":root[data-theme=\"system\"]",
        "--bg-app: #1c1c1e",
        "--bg-sidebar: #161618",
        "--bg-card: #2e2e33",
        "--action-bg: #ea580c",
        "--action-text: #fb923c",
        "--ring: #d77a3c",
    ] {
        assert!(theme.contains(needle), "theme.css is missing {needle}");
    }
    for legacy in ["--error-soft", "--error-text", "--surface-3"] {
        assert!(
            !theme.contains(legacy),
            "theme.css must not keep legacy token {legacy}"
        );
    }

    let base = std::str::from_utf8(BASE_CSS).unwrap();
    for needle in [
        "height: var(--h-control)",
        "border-radius: var(--radius-control)",
        "scale: 0.96",
        "background: var(--action-bg)",
        "background: var(--action-hover)",
        "background: var(--inverse-bg)",
    ] {
        assert!(base.contains(needle), "base.css is missing {needle}");
    }
    let components = std::str::from_utf8(COMPONENTS_CSS).unwrap();
    for needle in [
        "width: 30px",
        "height: 18px",
        "border-radius: var(--radius-panel)",
    ] {
        assert!(
            components.contains(needle),
            "components.css is missing {needle}"
        );
    }
}

#[test]
fn menu_items_darken_on_hover() {
    let main = normalize_newlines(std::str::from_utf8(MAIN_CSS).unwrap());
    let servers = normalize_newlines(std::str::from_utf8(MAIN_SERVERS_CSS).unwrap());
    let panel = normalize_newlines(std::str::from_utf8(PANEL_CSS).unwrap());
    for (name, css, block) in [
        (
            "main.css",
            main,
            ".nav-item:hover {\n  background: var(--bg-selected);",
        ),
        (
            "main-servers.css",
            servers,
            ".menu-item:hover {\n  background: var(--bg-selected);",
        ),
        (
            "panel.css",
            panel,
            ".panel-row:hover:not(:disabled) {\n  background: var(--bg-selected);",
        ),
    ] {
        assert!(
            css.contains(block),
            "{name} hover must use the darker background"
        );
    }
}

#[test]
fn main_setup_styles_use_existing_tokens() {
    let css = std::str::from_utf8(MAIN_SETUP_CSS).unwrap();
    for needle in [
        ".setup-page",
        ".setup-card",
        ".setup-status",
        ".setup-spinner",
        ".setup-actions",
        ".setup-status-text",
        ".callout",
        "var(--danger-soft)",
        "var(--danger-text)",
        "var(--bg-subtle)",
    ] {
        assert!(css.contains(needle), "main-setup.css is missing {needle}");
    }
}

fn copies_cli_binary(source: &str) -> bool {
    source
        .match_indices("Contents/MacOS/werbot")
        .any(|(i, _)| !source[i + "Contents/MacOS/werbot".len()..].starts_with("-tray"))
}

#[test]
fn copies_cli_binary_only_matches_the_cli_path() {
    assert!(copies_cli_binary(r#"cp bin "$app/Contents/MacOS/werbot""#));
    assert!(!copies_cli_binary(
        r#"cp bin "$app/Contents/MacOS/werbot-tray""#
    ));
    assert!(!copies_cli_binary(""));
}

#[test]
fn installers_no_longer_bundle_the_cli() {
    let bundle_sh = include_str!("../../packaging/macos/bundle.sh");
    let main_wxs = include_str!("../../packaging/windows/main.wxs");
    let appimage_sh = include_str!("../../packaging/linux/appimage.sh");
    let cargo_toml = include_str!("../../Cargo.toml");
    let release_yml = include_str!("../../.github/workflows/release.yml");

    for (name, source) in [
        ("packaging/macos/bundle.sh", bundle_sh),
        ("packaging/windows/main.wxs", main_wxs),
        ("packaging/linux/appimage.sh", appimage_sh),
        ("Cargo.toml", cargo_toml),
        (".github/workflows/release.yml", release_yml),
    ] {
        for needle in [
            "WERBOT_BIN",
            "WERBOT_ARM64",
            "WERBOT_X86_64",
            "WERBOT_VERSION",
            "CliComponent",
            "werbot.exe",
            "Fetch werbot",
        ] {
            assert!(!source.contains(needle), "{name} still contains {needle}");
        }
    }
    assert!(
        !copies_cli_binary(bundle_sh),
        "packaging/macos/bundle.sh still copies the CLI into Contents/MacOS"
    );
    assert!(
        !cargo_toml.contains("\"usr/bin/werbot\""),
        "Cargo.toml still installs usr/bin/werbot"
    );
    assert!(
        !appimage_sh.contains("usr/bin/werbot\""),
        "packaging/linux/appimage.sh still copies usr/bin/werbot"
    );
    assert!(
        !release_yml.contains("github.com/werbot/werbot/releases/download"),
        ".github/workflows/release.yml still fetches the CLI release"
    );
}

#[test]
fn macos_bundle_strips_before_signing() {
    let bundle_sh = include_str!("../../packaging/macos/bundle.sh");
    let lipo = bundle_sh
        .find("lipo -create")
        .expect("bundle.sh must build the universal binary with lipo");
    let strip = bundle_sh
        .find(r#"strip "$app/Contents/MacOS/werbot-tray""#)
        .expect("bundle.sh must strip debug symbols from the universal binary");
    let sign = bundle_sh
        .find(r#"codesign --force --sign - "$app""#)
        .expect("bundle.sh must ad-hoc sign the app without a signing identity");
    assert!(
        lipo < strip && strip < sign,
        "bundle.sh must strip the universal binary before signing"
    );
}

// light.exe resolves relative paths against the repository root, not against wix/.
#[test]
fn msi_icon_path_matches_the_copied_icon() {
    let main_wxs = include_str!("../../packaging/windows/main.wxs");
    let release_yml = include_str!("../../.github/workflows/release.yml");
    assert!(main_wxs.contains(r#"SourceFile="wix\werbot-tray.ico""#));
    assert!(release_yml.contains(r"copy packaging\windows\werbot-tray.ico wix\werbot-tray.ico"));
}

fn workflow_job<'a>(workflow: &'a str, name: &str) -> &'a str {
    let marker = format!("\n  {name}:\n");
    let start = workflow
        .find(&marker)
        .unwrap_or_else(|| panic!("release.yml is missing the {name} job"));
    let body = &workflow[start + marker.len()..];
    body.find("\n\n  ").map_or(body, |end| &body[..end])
}

#[test]
fn release_assets() {
    let release_yml = normalize_newlines(include_str!("../../.github/workflows/release.yml"));
    let bundle_sh = include_str!("../../packaging/macos/bundle.sh");
    let appimage_sh = include_str!("../../packaging/linux/appimage.sh");
    let readme = include_str!("../../README.md");

    let release = workflow_job(&release_yml, "release");
    for needle in [
        "runs-on: ubuntu-latest",
        "contents: write",
        "actions/checkout@v4",
        "GH_TOKEN: ${{ github.token }}",
        r#"gh release view "$GITHUB_REF_NAME""#,
        r#"gh release create "$GITHUB_REF_NAME" --draft"#,
    ] {
        assert!(
            release.contains(needle),
            "the release job is missing {needle}"
        );
    }
    assert!(
        !release.contains("--draft=false"),
        "the release job must only create a draft"
    );
    for needle in ["--json isDraft", "exit 1"] {
        assert!(
            release.contains(needle),
            "the release job must refuse to rebuild a published release: {needle}"
        );
    }

    let macos = workflow_job(&release_yml, "macos");
    assert!(macos.contains("needs: release"));
    let set_version = macos
        .find("Set package version")
        .expect("the macOS job must pin the package version");
    let macos_sed = macos
        .find(r#"sed -i '' "s/^version = \".*\"/version = \"$version\"/" Cargo.toml"#)
        .expect("the macOS job must set the version with sed -i ''");
    let macos_check = macos
        .find(r#"grep -Fq "version = \"$version\"" Cargo.toml"#)
        .expect("the macOS job must verify the pinned version");
    let bundle = macos
        .find("bash packaging/macos/bundle.sh")
        .expect("the macOS job must run bundle.sh");
    assert!(
        set_version < macos_sed && macos_sed < macos_check && macos_check < bundle,
        "the macOS job must pin and verify Cargo.toml before bundling"
    );
    assert!(
        macos.contains(
            r#"gh release upload "$GITHUB_REF_NAME" "werbot-tray_${GITHUB_REF_NAME#v}_macos_universal.zip" --clobber"#
        ),
        "the macOS job must upload the literal universal zip"
    );

    let windows = workflow_job(&release_yml, "windows");
    assert!(windows.contains("needs: release"));
    let pin = windows
        .find("Select-String -Path Cargo.toml -SimpleMatch -Quiet")
        .expect("the Windows job must verify the pinned version");
    assert!(
        windows.contains("throw"),
        "the Windows version check must fail the step"
    );
    let sign = windows
        .find("signtool sign")
        .expect("the Windows job must keep signing the MSI");
    let rename = windows
        .find(r#"Move-Item $msi "werbot-tray_${version}_windows_x64.msi""#)
        .expect("the Windows job must rename the signed MSI");
    assert!(
        pin < sign && sign < rename,
        "the Windows job must verify the version before signing and renaming"
    );
    assert!(
        windows.contains(
            r#"gh release upload "$env:GITHUB_REF_NAME" "werbot-tray_$($env:GITHUB_REF_NAME.TrimStart('v'))_windows_x64.msi" --clobber"#
        ),
        "the Windows job must upload the literal MSI"
    );

    let linux = workflow_job(&release_yml, "linux");
    assert!(linux.contains("needs: release"));
    assert!(
        linux.contains(r#"grep -Fq "version = \"$version\"" Cargo.toml"#),
        "the Linux job must verify the pinned version"
    );
    assert!(
        linux.contains(
            r#"(cd target/debian && mv ./*.deb "../../werbot-tray_${version}_linux_amd64.deb")"#
        ),
        "the Linux job must rename the deb before upload"
    );
    assert!(
        linux.contains(
            r#"gh release upload "$GITHUB_REF_NAME" "werbot-tray_${GITHUB_REF_NAME#v}_linux_amd64.deb" "werbot-tray_${GITHUB_REF_NAME#v}_linux_amd64.AppImage" --clobber"#
        ),
        "the Linux job must upload the literal deb and AppImage"
    );

    assert!(
        appimage_sh.contains("arch=${ARCH:-x86_64}"),
        "appimage.sh must keep x86_64 for the tool"
    );
    assert!(
        appimage_sh.contains(r#"ARCH="$arch""#),
        "appimage.sh must pass the tool arch to appimagetool"
    );
    assert!(
        appimage_sh.contains(r#"output="$root/werbot-tray_${version}_linux_amd64.AppImage""#),
        "appimage.sh must emit the linux_amd64 asset name"
    );

    let checksums = workflow_job(&release_yml, "checksums");
    for needle in [
        "needs: [macos, windows, linux]",
        "runs-on: ubuntu-latest",
        "contents: write",
        "actions/checkout@v4",
        "GH_TOKEN: ${{ github.token }}",
        r#"gh release download "$GITHUB_REF_NAME" --dir dist --pattern 'werbot-tray_*'"#,
        r#"(cd dist && sha256sum werbot-tray_* > checksums.txt)"#,
        r#"gh release upload "$GITHUB_REF_NAME" dist/checksums.txt --clobber"#,
    ] {
        assert!(
            checksums.contains(needle),
            "the checksums job is missing {needle}"
        );
    }
    for name in [
        "werbot-tray_${version}_macos_universal.zip",
        "werbot-tray_${version}_windows_x64.msi",
        "werbot-tray_${version}_linux_amd64.deb",
        "werbot-tray_${version}_linux_amd64.AppImage",
    ] {
        assert!(
            checksums.contains(name),
            "the checksums job must assert {name}"
        );
    }

    let upload = checksums
        .find(r#"gh release upload "$GITHUB_REF_NAME" dist/checksums.txt --clobber"#)
        .expect("the checksums job must upload checksums.txt");
    let publish = checksums
        .find(r#"gh release edit "$GITHUB_REF_NAME" --draft=false"#)
        .expect("the checksums job must publish the release");
    assert!(
        upload < publish,
        "checksums.txt must be uploaded before the release is published"
    );

    assert!(
        !release_yml.contains("softprops/action-gh-release"),
        "assets must upload to the draft release with gh"
    );
    assert!(
        !release_yml.contains("target/debian/*.deb"),
        "release.yml must not upload from target/debian"
    );
    assert!(
        !release_yml.contains("target/wix/*.msi"),
        "release.yml must not upload from target/wix"
    );
    assert!(
        !release_yml.contains("_x86_64.AppImage"),
        "release.yml still uploads the old AppImage name"
    );

    let staple = bundle_sh
        .find("xcrun stapler staple")
        .expect("bundle.sh must keep stapling the app");
    let assess = bundle_sh
        .find(r#"spctl --assess --type execute --verbose=4 "$app""#)
        .expect("bundle.sh must assess the stapled app with spctl");
    let final_zip = bundle_sh
        .rfind("ditto -c -k --keepParent")
        .expect("bundle.sh must build the final zip");
    assert!(
        staple < assess && assess < final_zip,
        "spctl must run after stapling and before the final zip"
    );

    assert!(
        readme.contains("## Updates"),
        "README.md is missing the Updates section"
    );
    for name in [
        "werbot-tray_<version>_macos_universal.zip",
        "werbot-tray_<version>_windows_x64.msi",
        "werbot-tray_<version>_linux_amd64.deb",
        "werbot-tray_<version>_linux_amd64.AppImage",
        "checksums.txt",
    ] {
        assert!(readme.contains(name), "README.md is missing {name}");
    }
}

fn has_inline_script(source: &str) -> bool {
    source.match_indices("<script").any(|(index, _)| {
        let rest = &source[index..];
        let tag = rest.split('>').next().unwrap_or(rest);
        !tag.contains("src=")
    })
}

fn has_inline_style(source: &str) -> bool {
    source.match_indices("style").any(|(index, _)| {
        let preceded_by_word = index > 0 && source.as_bytes()[index - 1].is_ascii_alphanumeric();
        !preceded_by_word && source[index + 5..].trim_start().starts_with('=')
    })
}

fn has_inline_handler(source: &str) -> bool {
    source.match_indices(" on").any(|(index, _)| {
        let rest = &source[index + 3..];
        let name: String = rest.chars().take_while(char::is_ascii_alphabetic).collect();
        !name.is_empty() && rest[name.len()..].trim_start().starts_with('=')
    })
}

#[test]
fn settings_update_row_covers_every_phase() {
    let html = std::str::from_utf8(MAIN_HTML).unwrap();
    let js = std::str::from_utf8(MAIN_JS).unwrap();
    let settings = std::str::from_utf8(MAIN_SETTINGS_JS).unwrap();

    for id in [
        "settings-update-status",
        "settings-update-check",
        "settings-update-download",
    ] {
        assert_eq!(
            html.matches(&format!("id=\"{id}\"")).count(),
            1,
            "main.html must contain {id} exactly once"
        );
    }
    for action in ["check_app_update", "download_app_update"] {
        assert_eq!(
            html.matches(&format!("data-action=\"{action}\"")).count(),
            1,
            "main.html must contain {action} exactly once"
        );
    }

    let app_version = html.find("id=\"settings-app-version\"").unwrap();
    let update_row = html.find("id=\"settings-update-status\"").unwrap();
    let werbot_version = html.find("id=\"werbot-version\"").unwrap();
    assert!(
        app_version < update_row && update_row < werbot_version,
        "the Updates row must sit between App version and werbot version"
    );

    for (id, action) in [
        ("settings-update-check", "check_app_update"),
        ("settings-update-download", "download_app_update"),
    ] {
        let id_at = html.find(&format!("id=\"{id}\"")).unwrap();
        let start = html[..id_at].rfind('<').unwrap();
        let end = id_at + html[id_at..].find('>').unwrap();
        let tag = &html[start..end];
        assert!(
            tag.contains(&format!("data-action=\"{action}\"")),
            "{id} must carry data-action=\"{action}\": {tag}"
        );
    }

    for needle in [
        "role=\"status\"",
        "aria-live=\"polite\"",
        "tabindex=\"-1\"",
        "Updates",
    ] {
        assert!(html.contains(needle), "main.html is missing {needle}");
    }

    assert!(
        settings.contains("state.appUpdate"),
        "main-settings.js must render state.appUpdate"
    );
    let render_update = settings
        .split_once("function renderUpdate()")
        .and_then(|(_, rest)| rest.split_once("function renderSettings()"))
        .map(|(body, _)| body)
        .expect("main-settings.js must define renderUpdate before renderSettings");
    for phase in [
        "idle",
        "checking",
        "latest",
        "available",
        "downloading",
        "ready",
        "error",
    ] {
        assert!(
            render_update.contains(&format!("case \"{phase}\":")),
            "renderUpdate is missing the {phase} phase"
        );
    }
    for action in ["check_app_update", "download_app_update"] {
        assert_eq!(
            js.matches(&format!("case \"{action}\":")).count(),
            1,
            "the click switch must handle {action} exactly once"
        );
    }
    for copy in [
        "Not checked yet.",
        "Checking…",
        "You're up to date.",
        "werbot-tray${version} is available.",
        "Downloading the update…",
    ] {
        assert!(
            render_update.contains(copy),
            "renderUpdate is missing the copy {copy}"
        );
    }
    assert!(
        render_update.contains("updateStatus.textContent !== status"),
        "renderUpdate must not rewrite an unchanged live status"
    );

    for (name, source) in [
        ("ui/main.html", html),
        ("ui/panel.html", std::str::from_utf8(PANEL_HTML).unwrap()),
    ] {
        assert!(
            !has_inline_script(source),
            "{name} contains an inline script"
        );
        assert!(!source.contains("<style"), "{name} contains a style block");
        assert!(!has_inline_style(source), "{name} contains an inline style");
        assert!(
            !has_inline_handler(source),
            "{name} contains an inline event handler"
        );
    }
}

#[test]
fn settings_terminal_select_uses_detected_options() {
    let html = std::str::from_utf8(MAIN_HTML).unwrap();
    let settings = std::str::from_utf8(MAIN_SETTINGS_JS).unwrap();
    let css = std::str::from_utf8(MAIN_SETTINGS_CSS).unwrap();
    let readme = include_str!("../../README.md");

    for needle in [r#"id="terminal-select""#, r#"class="terminal-select""#] {
        assert!(html.contains(needle), "main.html is missing {needle}");
    }
    for needle in [
        r#"getElementById("terminal-select")"#,
        "state.terminalOptions",
        "state.terminal",
        "terminalSelect.dataset.options",
        "terminalSelect.replaceChildren",
        r#"document.createElement("option")"#,
        "terminalSelect.disabled = pending.terminal",
        "pending.terminal = true",
        "terminalSelect.disabled = true",
        r#"post({ type: "set_terminal", value: terminalSelect.value })"#,
        "pending.terminal",
    ] {
        assert!(
            settings.contains(needle),
            "main-settings.js is missing {needle}"
        );
    }
    assert!(
        css.contains(".terminal-select"),
        "main-settings.css is missing .terminal-select"
    );
    let terminal_help = readme
        .lines()
        .find(|line| line.contains("`Terminal`"))
        .expect("README.md must describe the Terminal setting");
    assert!(terminal_help.contains("Settings"));
    assert!(terminal_help.contains("iTerm2"));
}

#[test]
fn inline_guards_reject_variants() {
    assert!(has_inline_script("<script type=\"module\">x()</script>"));
    assert!(!has_inline_script(
        "<script type=\"module\" src=\"main.js\"></script>"
    ));
    assert!(has_inline_style("<div style=\"color:red\"></div>"));
    assert!(has_inline_style("<div style = \"color:red\"></div>"));
    assert!(!has_inline_style(
        "<link rel=\"stylesheet\" href=\"main.css\" />"
    ));
    assert!(has_inline_handler("<button onclick=\"go()\">x</button>"));
    assert!(has_inline_handler("<button onclick = \"go()\">x</button>"));
    assert!(!has_inline_handler("<p>go on = record</p>"));
}

#[test]
fn panel_exposes_servers_and_tunnels_tabs() {
    let html = std::str::from_utf8(PANEL_HTML).unwrap();
    for needle in [
        "role=\"tablist\"",
        "id=\"search-row\"",
        "id=\"tabs\"",
        "data-tab=\"servers\"",
        "data-tab=\"tunnels\"",
        "id=\"servers-panel\"",
        "id=\"tunnels-panel\"",
        "id=\"tunnel-count\"",
        "id=\"tunnels-empty\"",
    ] {
        assert!(html.contains(needle), "panel.html is missing {needle}");
    }
    assert!(
        !html.contains("Manage servers and accounts"),
        "panel.html must not show the accounts hint"
    );
}

#[test]
fn sidebar_puts_logs_before_settings() {
    let html = std::str::from_utf8(MAIN_HTML).unwrap();
    let nav = html
        .split_once(r#"<nav class="nav""#)
        .and_then(|(_, rest)| rest.split_once("</nav>"))
        .map(|(nav, _)| nav)
        .expect("main.html has no nav");
    assert!(nav.contains(r#"data-page="servers""#));
    assert!(nav.contains(r#"data-page="tunnels""#));
    assert!(!nav.contains(r#"data-page="logs""#));

    let footer = html
        .split_once(r#"<div class="sidebar-footer">"#)
        .and_then(|(_, rest)| rest.split_once("</div>"))
        .map(|(footer, _)| footer)
        .expect("main.html has no sidebar footer");
    let logs = footer
        .find(r#"data-page="logs""#)
        .expect("footer has no Logs");
    let settings = footer
        .find(r#"data-page="settings""#)
        .expect("footer has no Settings");
    assert!(logs < settings, "Logs must come before Settings");
}

#[test]
fn servers_menu_shows_available_server_count() {
    let html = std::str::from_utf8(MAIN_HTML).unwrap();
    let js = std::str::from_utf8(MAIN_JS).unwrap();
    let nav = html
        .split_once(r#"<nav class="nav""#)
        .and_then(|(_, rest)| rest.split_once("</nav>"))
        .map(|(nav, _)| nav)
        .expect("main.html has no nav");
    let servers = nav
        .split_once(r#"data-page="servers""#)
        .and_then(|(_, rest)| rest.split_once("</button>"))
        .map(|(button, _)| button)
        .expect("main.html has no Servers menu item");
    assert!(servers.contains(r#"id="server-count""#));
    assert!(servers.contains(r#"class="nav-count""#));
    for needle in [
        r#"document.getElementById("server-count")"#,
        r#"server.state === "ok""#,
        "serverCount.hidden = availableServers === 0",
        "serverCount.textContent = String(availableServers)",
    ] {
        assert!(js.contains(needle), "main.js is missing {needle}");
    }
}

#[test]
fn logs_menu_item_hides_when_logging_is_off() {
    let html = std::str::from_utf8(MAIN_HTML).unwrap();
    let js = std::str::from_utf8(MAIN_JS).unwrap();
    assert!(
        html.contains(r#"id="logs-nav""#),
        "main.html must identify the Logs menu item"
    );
    for needle in [
        r#"document.getElementById("logs-nav")"#,
        "logsNav.hidden = !state.logging",
        r#"if (!state.logging && page === "logs") page = "servers";"#,
    ] {
        assert!(js.contains(needle), "main.js is missing {needle}");
    }
}

#[test]
fn sessions_page_lists_local_sessions_with_a_close_button() {
    let html = std::str::from_utf8(MAIN_HTML).unwrap();
    let js = std::str::from_utf8(MAIN_JS).unwrap();
    let view = std::str::from_utf8(MAIN_VIEW_JS).unwrap();
    let lib = std::str::from_utf8(LIB_JS).unwrap();
    let css = std::str::from_utf8(MAIN_LISTS_CSS).unwrap();
    let icons = std::str::from_utf8(ICONS_JS).unwrap();
    let readme = include_str!("../../README.md");

    let nav = html
        .split_once(r#"<nav class="nav""#)
        .and_then(|(_, rest)| rest.split_once("</nav>"))
        .map(|(nav, _)| nav)
        .expect("main.html has no nav");
    let servers = nav.find(r#"data-page="servers""#).expect("servers nav");
    let sessions = nav.find(r#"data-page="sessions""#).expect("sessions nav");
    let tunnels = nav.find(r#"data-page="tunnels""#).expect("tunnels nav");
    assert!(
        servers < sessions && sessions < tunnels,
        "Sessions must sit between Servers and Tunnels"
    );
    for needle in [
        r#"id="session-count""#,
        r#"id="session-list""#,
        r#"id="sessions-empty""#,
        r#"id="sessions-subtitle""#,
        r#"data-icon="terminal""#,
        "No active sessions",
        "Open a resource to start a terminal session.",
    ] {
        assert!(html.contains(needle), "main.html is missing {needle}");
    }
    for needle in [
        r#"const PAGES = ["servers", "sessions", "tunnels", "history", "logs", "settings"];"#,
        "sessionRows",
        "state.sessions",
        "renderSessions",
    ] {
        assert!(js.contains(needle), "main.js is missing {needle}");
    }
    for needle in [
        "sessionRows",
        "Close session",
        "stop_session",
        "serverLabel",
        "terminal",
    ] {
        assert!(view.contains(needle), "main-view.js is missing {needle}");
    }
    assert!(
        lib.contains(r#"case "stop_session":"#),
        "lib.js must send stop_session actions"
    );
    for needle in [".session-list", ".session-row"] {
        assert!(css.contains(needle), "main-lists.css is missing {needle}");
    }
    assert!(
        icons.contains("terminal:"),
        "icons.js is missing the terminal icon"
    );
    assert!(
        readme.contains("**Sessions:**") && readme.contains("close button"),
        "README.md must describe the Sessions page and close button"
    );
}

#[test]
fn history_page_lists_local_actions_with_search_filters_and_clear() {
    let html = std::str::from_utf8(MAIN_HTML).unwrap();
    let js = std::str::from_utf8(MAIN_JS).unwrap();
    let view = std::str::from_utf8(MAIN_VIEW_JS).unwrap();
    let css = std::str::from_utf8(MAIN_LISTS_CSS).unwrap();
    let icons = std::str::from_utf8(ICONS_JS).unwrap();
    let readme = include_str!("../../README.md");

    let nav = html
        .split_once(r#"<nav class="nav""#)
        .and_then(|(_, rest)| rest.split_once("</nav>"))
        .map(|(nav, _)| nav)
        .expect("main.html has no nav");
    let tunnels = nav.find(r#"data-page="tunnels""#).expect("tunnels nav");
    let history = nav.find(r#"data-page="history""#).expect("history nav");
    assert!(
        tunnels < history,
        "History must follow Tunnels in the sidebar"
    );

    for needle in [
        r#"data-page="history""#,
        r#"id="history-list""#,
        r#"id="history-empty""#,
        r#"id="history-empty-title""#,
        r#"id="history-empty-text""#,
        r#"id="history-subtitle""#,
        r#"id="history-search""#,
        r#"id="history-action""#,
        r#"id="history-status""#,
        r#"id="history-clear""#,
        r#"data-action="clear_history""#,
        r#"data-icon="history""#,
        "Clear",
        "No history yet",
    ] {
        assert!(html.contains(needle), "main.html is missing {needle}");
    }
    for needle in [
        "historyRows",
        "renderHistory",
        "state.history",
        "clear_history",
        "history-search",
        "history-action",
        "history-status",
    ] {
        assert!(js.contains(needle), "main.js is missing {needle}");
    }
    for needle in [
        "historyRows",
        "historyRow",
        "history-status",
        "Start",
        "End",
    ] {
        assert!(view.contains(needle), "main-view.js is missing {needle}");
    }
    for needle in [
        ".history-list",
        ".history-row",
        ".history-toolbar",
        ".history-filter",
        ".history-status.completed",
        ".history-action.tunnel",
    ] {
        assert!(css.contains(needle), "main-lists.css is missing {needle}");
    }
    assert!(
        icons.contains("history:"),
        "icons.js is missing the history icon"
    );
    assert!(
        readme.contains("**History:**") && readme.contains("history.json"),
        "README.md must describe the History page and history.json"
    );
}

#[test]
fn resource_rows_hide_the_gateway() {
    let view = std::str::from_utf8(MAIN_VIEW_JS).unwrap();
    assert!(view.contains(r#"class: "resource-name""#));
    for needle in ["resource-gateway", "resource.gateway"] {
        assert!(
            !view.contains(needle),
            "main-view.js must not show {needle}"
        );
    }
    let css = std::str::from_utf8(MAIN_SERVERS_CSS).unwrap();
    assert!(
        !css.contains("resource-gateway"),
        "main-servers.css must not keep gateway styles"
    );
}

#[test]
fn panel_footer_rows_round_hover_and_match_cc_switch_toggle() {
    let html = std::str::from_utf8(PANEL_HTML).unwrap();
    for needle in [
        r#"class="panel-row panel-switch""#,
        r#"id="lightweight-toggle""#,
        r#"role="switch""#,
        r#"class="panel-switch-track""#,
        r#"class="panel-switch-thumb""#,
        r#"data-icon="feather""#,
        r#"data-icon="external-link""#,
        r#"data-icon="power""#,
    ] {
        assert!(html.contains(needle), "panel.html is missing {needle}");
    }
    let css = std::str::from_utf8(PANEL_CSS).unwrap();
    for needle in [
        ".panel-row {",
        "border-radius: 8px;",
        "width: 32px;",
        "height: 18px;",
        "background: var(--switch-off);",
        "left: 16px;",
    ] {
        assert!(css.contains(needle), "panel.css is missing {needle}");
    }
    let theme = std::str::from_utf8(THEME_CSS).unwrap();
    for needle in [
        "--switch-off: rgba(0, 0, 0, 0.15);",
        "--switch-off: rgba(255, 255, 255, 0.2);",
    ] {
        assert!(theme.contains(needle), "theme.css is missing {needle}");
    }
    let icons = std::str::from_utf8(ICONS_JS).unwrap();
    for needle in ["feather:", "\"external-link\":", "power:"] {
        assert!(icons.contains(needle), "icons.js is missing {needle}");
    }
}

#[test]
fn panel_tab_indicator_slides() {
    let html = std::str::from_utf8(PANEL_HTML).unwrap();
    for needle in ["class=\"tab-thumb\"", "data-active=\"servers\""] {
        assert!(html.contains(needle), "panel.html is missing {needle}");
    }
    let js = std::str::from_utf8(PANEL_JS).unwrap();
    assert!(
        js.contains("tabsElement.dataset.active = tab"),
        "panel.js must update the active tab for the indicator"
    );
    let css = std::str::from_utf8(PANEL_CSS).unwrap();
    for needle in [".tab-thumb", ".tabs[data-active=\"tunnels\"]", "translateX"] {
        assert!(css.contains(needle), "panel.css is missing {needle}");
    }
}

#[test]
fn connected_resources_disconnect_inline() {
    let view = std::str::from_utf8(VIEW_JS).unwrap();
    for needle in [
        "Disconnect",
        "btn-disconnect",
        "stop_tunnel",
        "resource.connected",
    ] {
        assert!(view.contains(needle), "view.js is missing {needle}");
    }
    for (name, source) in [
        ("panel-view.js", PANEL_VIEW_JS),
        ("main-view.js", MAIN_VIEW_JS),
    ] {
        let source = std::str::from_utf8(source).unwrap();
        assert!(
            source.contains("actionButtons(resource, server.server, disabled, tunnels)"),
            "{name} must pass tunnels to actionButtons"
        );
    }
    let main = std::str::from_utf8(MAIN_JS).unwrap();
    assert!(
        main.contains("state.tunnels"),
        "main.js must pass tunnels to serverCards"
    );
    let base = std::str::from_utf8(BASE_CSS).unwrap();
    for needle in [
        ".btn-disconnect",
        "var(--danger-soft)",
        "var(--danger-text)",
    ] {
        assert!(base.contains(needle), "base.css is missing {needle}");
    }
    let lib = std::str::from_utf8(LIB_JS).unwrap();
    assert!(
        lib.contains("case \"stop_tunnel\":"),
        "lib.js must send stop_tunnel actions"
    );
}

#[test]
fn connect_action_is_labeled_tunnel() {
    let view = std::str::from_utf8(VIEW_JS).unwrap();
    assert!(
        view.contains(r#"connect: "Tunnel""#),
        "view.js must label the connect action as Tunnel"
    );
    assert!(
        !view.contains(r#"connect: "Connect""#),
        "view.js must not label the connect action as Connect"
    );
}

#[test]
fn organizations_dialog_lists_and_switches() {
    let html = std::str::from_utf8(MAIN_HTML).unwrap();
    for needle in [
        r#"id="orgs-backdrop""#,
        r#"id="orgs-title""#,
        r#"id="orgs-server""#,
        r#"id="orgs-wait""#,
        r#"id="orgs-error""#,
        r#"id="orgs-note""#,
        r#"id="orgs-list""#,
        r#"id="orgs-close""#,
        r#"aria-labelledby="orgs-title""#,
        r#"data-action="close_organizations""#,
    ] {
        assert!(html.contains(needle), "main.html is missing {needle}");
    }

    let orgs_js =
        std::fs::read_to_string(ui_dir().join("main-orgs.js")).expect("ui/main-orgs.js must exist");
    for needle in [
        "export function orgsIsOpen()",
        "export function renderOrgs(",
        "switch_org",
        "org-row",
        "org-main",
        "org-name",
        "org-meta",
        "org-current",
        "orgs-list",
        "serverLabel",
        "restricted",
    ] {
        assert!(orgs_js.contains(needle), "main-orgs.js is missing {needle}");
    }

    let view_js = std::str::from_utf8(MAIN_VIEW_JS).unwrap();
    for needle in ["Organizations…", "open_organizations"] {
        assert!(view_js.contains(needle), "main-view.js is missing {needle}");
    }

    let main_js = std::str::from_utf8(MAIN_JS).unwrap();
    for needle in [
        r#"from "./main-orgs.js""#,
        "renderOrgs(state.orgs)",
        r#"case "open_organizations":"#,
        r#"post({ type: "open_organizations", server });"#,
        r#"case "close_organizations":"#,
        r#"post({ type: "close_organizations" });"#,
        "orgsIsOpen()",
    ] {
        assert!(main_js.contains(needle), "main.js is missing {needle}");
    }

    let css = std::str::from_utf8(MAIN_LOGIN_CSS).unwrap();
    for needle in [
        ".orgs-list",
        ".org-row",
        ".org-main",
        ".org-name",
        ".org-meta",
        ".org-current",
        ".orgs-note",
    ] {
        assert!(css.contains(needle), "main-login.css is missing {needle}");
    }
}

#[test]
fn modal_focus_stays_inside_and_returns_cleanly() {
    let main_js = std::str::from_utf8(MAIN_JS).unwrap();
    let orgs_at = main_js
        .find("renderOrgs(state.orgs);")
        .expect("main.js must render orgs");
    let auth_at = main_js
        .find("renderAuth(state.auth);")
        .expect("main.js must render auth");
    assert!(
        orgs_at < auth_at,
        "main.js must render orgs before auth so auth captures a visible return target"
    );
    for needle in [
        "const hadModal = authIsOpen() || orgsIsOpen();",
        "if (!hadModal && !authIsOpen() && !orgsIsOpen()) restoreFocus(key);",
        "Tunnel, Open, Request and Kubectl login actions will appear here.",
    ] {
        assert!(main_js.contains(needle), "main.js is missing {needle}");
    }

    let orgs_js = std::fs::read_to_string(ui_dir().join("main-orgs.js")).unwrap();
    for needle in [
        "orgsList.replaceChildren();",
        "closest(\"[hidden]\")",
        "wasInList",
        "active === orgsClose || wasInList",
    ] {
        assert!(orgs_js.contains(needle), "main-orgs.js is missing {needle}");
    }

    let auth_js = std::fs::read_to_string(ui_dir().join("main-auth.js")).unwrap();
    assert!(
        auth_js.contains("!authReturnFocus.closest(\"[hidden]\")"),
        "main-auth.js must skip hidden return targets"
    );
}

#[test]
fn web_and_kube_actions_are_posted() {
    let lib = std::str::from_utf8(LIB_JS).unwrap();
    for needle in [r#"case "open_web":"#, r#"case "kube_login":"#] {
        assert!(lib.contains(needle), "lib.js is missing {needle}");
    }
}

#[test]
fn web_and_kube_actions_are_wired() {
    let view = std::str::from_utf8(VIEW_JS).unwrap();
    for needle in [
        r#"open_web: "Open""#,
        r#"kube_login: "kubectl login""#,
        r#"open_web: "open_web""#,
        r#"kube_login: "kube_login""#,
    ] {
        assert!(view.contains(needle), "view.js is missing {needle}");
    }
    let main_view = std::str::from_utf8(MAIN_VIEW_JS).unwrap();
    for needle in [
        r#"kube_login: "Kubectl login""#,
        "Kubectl login",
        r#"kube: { label: "Kubectl login", icon: "terminal" }"#,
    ] {
        assert!(
            main_view.contains(needle),
            "main-view.js is missing {needle}"
        );
    }
    let main_js = std::str::from_utf8(MAIN_JS).unwrap();
    assert!(
        main_js.contains(r#"kube: "Kubectl login""#),
        "main.js is missing the kube history label"
    );
    let html = std::str::from_utf8(MAIN_HTML).unwrap();
    assert!(
        html.contains(r#"<option value="kube">Kubectl login</option>"#),
        "main.html is missing the kube history filter"
    );
    let lists_css = std::str::from_utf8(MAIN_LISTS_CSS).unwrap();
    assert!(
        lists_css.contains(".history-action.kube"),
        "main-lists.css is missing .history-action.kube"
    );
}

#[test]
fn tunnel_rows_show_commands_and_copy_them() {
    let view = std::str::from_utf8(VIEW_JS).unwrap();
    for needle in [
        "tunnel-command",
        "Copy command",
        "Copy address",
        "tunnel.command",
    ] {
        assert!(view.contains(needle), "view.js is missing {needle}");
    }
    let css = std::str::from_utf8(COMPONENTS_CSS).unwrap();
    assert!(
        css.contains(".tunnel-command"),
        "components.css is missing .tunnel-command"
    );
}

#[test]
fn login_modal_supports_org_and_modes() {
    let html = std::str::from_utf8(MAIN_HTML).unwrap();
    for needle in [
        r#"id="login-title""#,
        r#"id="login-description""#,
        r#"id="login-org""#,
        r#"id="login-org-field""#,
        r#"id="login-wait-text""#,
        "Organization (optional)",
    ] {
        assert!(html.contains(needle), "main.html is missing {needle}");
    }

    let auth_js =
        std::fs::read_to_string(ui_dir().join("main-auth.js")).expect("ui/main-auth.js must exist");
    for needle in [
        "loginTitle",
        "loginDescription",
        "loginOrg",
        "loginOrgField",
        "loginWaitText",
        "Add server",
        "Re-login",
        "Switch organization",
        "switch_organization",
        r#"auth.mode || "add""#,
        r#"auth?.mode === "switch""#,
        "loginOrg.value",
    ] {
        assert!(auth_js.contains(needle), "main-auth.js is missing {needle}");
    }

    let main_js = std::str::from_utf8(MAIN_JS).unwrap();
    for needle in ["switch_org", "switch_organization"] {
        assert!(main_js.contains(needle), "main.js is missing {needle}");
    }

    let css = std::str::from_utf8(MAIN_LOGIN_CSS).unwrap();
    assert!(css.contains(".modal-field + .modal-field"));
}

#[test]
fn cloud_server_shows_the_saas_label() {
    let lib = std::str::from_utf8(LIB_JS).unwrap();
    for needle in [
        r#"const CLOUD_LABEL = "SaaS werbot";"#,
        r#"CLOUD_HOSTS.has(host.toLowerCase()) ? CLOUD_LABEL : host"#,
    ] {
        assert!(lib.contains(needle), "lib.js is missing {needle}");
    }
    let html = std::str::from_utf8(MAIN_HTML).unwrap();
    assert!(
        !html.contains("werbot.net"),
        "main.html must not show the cloud domain"
    );
}

#[test]
fn add_server_menu_offers_cloud_and_custom() {
    let html = std::str::from_utf8(MAIN_HTML).unwrap();
    let js = std::str::from_utf8(MAIN_JS).unwrap();
    let settings_js = std::str::from_utf8(MAIN_SETTINGS_JS).unwrap();
    let servers_css = std::str::from_utf8(MAIN_SERVERS_CSS).unwrap();

    for needle in [
        r#"data-menu="header""#,
        r#"data-menu="empty""#,
        r#"aria-controls="add-menu-header""#,
        r#"aria-controls="add-menu-empty""#,
        r#"aria-haspopup="menu""#,
        "SaaS werbot",
        "Custom server",
    ] {
        assert!(html.contains(needle), "main.html is missing {needle}");
    }
    for needle in [
        r#"data-action="toggle_add_menu""#,
        r#"data-action="add_server""#,
        r#"data-action="add_server_custom""#,
    ] {
        assert_eq!(
            html.matches(needle).count(),
            2,
            "main.html must contain {needle} once per Add server button"
        );
    }
    assert!(html.contains(r#"<div class="menu" id="add-menu-header" role="menu" hidden>"#));
    assert!(html.contains(r#"<div class="menu" id="add-menu-empty" role="menu" hidden>"#));

    for needle in [
        "setAddMenu",
        r#"case "add_server":"#,
        r#"case "add_server_custom":"#,
    ] {
        assert!(js.contains(needle), "main.js is missing {needle}");
    }
    assert!(servers_css.contains(".add-menu .menu"));

    for (name, source) in [
        ("main.html", html),
        ("main.js", js),
        ("main-settings.js", settings_js),
    ] {
        for needle in ["defaultServer", "default_server", "reset_default_server"] {
            assert!(!source.contains(needle), "{name} still references {needle}");
        }
    }
}

#[test]
fn main_window_uses_mac_titlebar_overlay_and_drag_regions() {
    let window = include_str!("../ui/main_window.rs");
    for needle in [
        r#"#[cfg(target_os = "macos")]"#,
        ".with_titlebar_transparent(true)",
        ".with_title_hidden(true)",
        ".with_fullsize_content_view(true)",
        ".with_traffic_light_inset(LogicalPosition::new(14.0, 16.0))",
    ] {
        assert!(
            window.contains(needle),
            "main_window.rs is missing {needle}"
        );
    }
    assert!(window.contains(".with_title(\"werbot\")"));

    let html = std::str::from_utf8(MAIN_HTML).unwrap();
    for needle in [
        r#"class="sidebar-titlebar""#,
        r#"class="page-header" data-drag-region"#,
        r#"class="modal-drag-strip""#,
    ] {
        assert!(html.contains(needle), "main.html is missing {needle}");
    }
    assert_eq!(
        html.matches(r#"class="page-header" data-drag-region"#)
            .count(),
        7,
        "every page header must be a drag region"
    );
    assert!(html.contains("data-no-drag"));

    let js = std::str::from_utf8(MAIN_JS).unwrap();
    for needle in [
        "is-mac",
        "dragRegion",
        r#"post({ type: "drag_window" })"#,
        r#"post({ type: "toggle_maximize" })"#,
    ] {
        assert!(js.contains(needle), "main.js is missing {needle}");
    }

    let css = std::str::from_utf8(MAIN_CSS).unwrap();
    for needle in [
        ".sidebar-titlebar",
        ".is-mac .sidebar",
        ".is-mac .sidebar-titlebar",
        ".is-mac .sidebar-brand",
        "-webkit-app-region: drag",
        "height: 52px",
        "border-bottom: 1px solid var(--border)",
    ] {
        assert!(css.contains(needle), "main.css is missing {needle}");
    }
}

#[test]
fn switching_pages_does_not_animate() {
    let base = std::str::from_utf8(BASE_CSS).unwrap();
    assert!(
        base.contains("@keyframes view-enter"),
        "base.css is missing the view-enter animation"
    );
    let panel = std::str::from_utf8(PANEL_CSS).unwrap();
    assert!(
        panel.contains(".tab-panel") && panel.contains("animation: view-enter"),
        "panel.css must animate tab panels"
    );
    let main = std::str::from_utf8(MAIN_CSS).unwrap();
    assert!(
        !main.contains(".page:not([hidden])") || !main.contains("animation: view-enter"),
        "main.css must not animate page switches"
    );
    assert!(
        base.contains("prefers-reduced-motion"),
        "base.css must respect reduced motion"
    );
}

#[test]
fn panel_search_toggles_from_header() {
    let html = std::str::from_utf8(PANEL_HTML).unwrap();
    let js = std::str::from_utf8(PANEL_JS).unwrap();
    let components = std::str::from_utf8(COMPONENTS_CSS).unwrap();

    for needle in [
        r#"id="search-row""#,
        r#"<div class="search-row" id="search-row" hidden>"#,
        r#"id="search-toggle""#,
        r#"class="icon-btn search-toggle""#,
        r#"data-action="toggle_search""#,
        r#"aria-controls="search-row""#,
        r#"aria-expanded="false""#,
        r#"data-icon="search""#,
    ] {
        assert!(html.contains(needle), "panel.html is missing {needle}");
    }
    let header_actions = html
        .split_once(r#"<div class="header-actions">"#)
        .and_then(|(_, rest)| rest.split_once("</div>"))
        .map(|(actions, _)| actions)
        .expect("panel.html has no header actions");
    let search = header_actions
        .find(r#"data-action="toggle_search""#)
        .expect("header actions have no search toggle");
    let refresh = header_actions
        .find(r#"data-action="refresh""#)
        .expect("header actions have no refresh button");
    let settings = header_actions
        .find(r#"data-action="open_main""#)
        .expect("header actions have no settings button");
    assert!(
        search < refresh && refresh < settings,
        "search must sit next to Refresh and Settings"
    );

    for needle in [
        r#"getElementById("search-toggle")"#,
        "let searchOpen = false;",
        r#"case "toggle_search":"#,
        "function setSearch(open)",
        "function resetSearch()",
        "renderSearchToggle",
        "searchToggle.setAttribute",
        "searchRow.hidden = !open",
        "searchInput.focus()",
        "searchInput.value = \"\"",
        "resetSearch,",
        "post({ type: \"hide_panel\" })",
    ] {
        assert!(js.contains(needle), "panel.js is missing {needle}");
    }
    assert!(
        include_str!("../ui/mod.rs").contains("window.werbot.resetSearch()"),
        "ui/mod.rs must reset the panel search when the panel opens"
    );
    assert!(
        components.contains(".icon-btn.search-toggle[aria-expanded=\"true\"]")
            && components.contains("var(--bg-selected)"),
        "components.css must darken the active search toggle"
    );
}

#[test]
fn history_search_toggles_from_page_actions() {
    let html = std::str::from_utf8(MAIN_HTML).unwrap();
    let js = std::str::from_utf8(MAIN_JS).unwrap();
    let css = std::str::from_utf8(MAIN_CSS).unwrap();

    let history = html
        .split_once(r#"<section class="page" data-page="history""#)
        .and_then(|(_, rest)| rest.split_once("</section>"))
        .map(|(section, _)| section)
        .expect("main.html has no History page");
    for needle in [
        r#"<div class="history-toolbar" id="history-toolbar" data-no-drag hidden>"#,
        r#"id="history-search-toggle""#,
        r#"class="icon-btn search-toggle""#,
        r#"data-action="toggle_history_search""#,
        r#"aria-controls="history-toolbar""#,
        r#"aria-expanded="false""#,
    ] {
        assert!(history.contains(needle), "History page is missing {needle}");
    }
    let toggle = history
        .find(r#"id="history-search-toggle""#)
        .expect("History page has no search toggle");
    let clear = history
        .find(r#"id="history-clear""#)
        .expect("History page has no Clear button");
    assert!(
        toggle < clear,
        "History search toggle must appear before Clear"
    );

    for needle in [
        r#"getElementById("history-toolbar")"#,
        r#"getElementById("history-search-toggle")"#,
        "let historySearchOpen = false;",
        r#"case "toggle_history_search":"#,
        "function setHistorySearch(open)",
        "historyToolbar.hidden = !historySearchOpen",
        "historySearchToggle.setAttribute",
        "historySearch.value = \"\"",
        "historyAction.value = \"\"",
        "historyStatus.value = \"\"",
        "historySearch.focus()",
    ] {
        assert!(js.contains(needle), "main.js is missing {needle}");
    }
    assert!(
        css.contains(".page-actions .icon-btn"),
        "main.css must size the History search toggle in the page actions"
    );
}
