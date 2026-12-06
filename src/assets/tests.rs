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
fn panel_exposes_servers_and_tunnels_tabs() {
    let html = std::str::from_utf8(PANEL_HTML).unwrap();
    for needle in [
        "role=\"tablist\"",
        "data-tab=\"servers\"",
        "data-tab=\"tunnels\"",
        "id=\"servers-panel\"",
        "id=\"tunnels-panel\"",
        "id=\"tunnel-count\"",
        "id=\"tunnels-empty\"",
        "id=\"servers-hint\"",
    ] {
        assert!(html.contains(needle), "panel.html is missing {needle}");
    }
}
