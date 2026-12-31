use std::borrow::Cow;

use wry::http::{Response, StatusCode, header};

const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data:; font-src 'self'; connect-src 'none'; form-action 'none'; base-uri 'none'";

const PANEL_HTML: &[u8] = include_bytes!("../ui/panel.html");
const PANEL_CSS: &[u8] = include_bytes!("../ui/panel.css");
const PANEL_LISTS_CSS: &[u8] = include_bytes!("../ui/panel-lists.css");
const PANEL_JS: &[u8] = include_bytes!("../ui/panel.js");
const PANEL_VIEW_JS: &[u8] = include_bytes!("../ui/panel-view.js");
const MAIN_HTML: &[u8] = include_bytes!("../ui/main.html");
const MAIN_CSS: &[u8] = include_bytes!("../ui/main.css");
const MAIN_SERVERS_CSS: &[u8] = include_bytes!("../ui/main-servers.css");
const MAIN_LISTS_CSS: &[u8] = include_bytes!("../ui/main-lists.css");
const MAIN_SETTINGS_CSS: &[u8] = include_bytes!("../ui/main-settings.css");
const MAIN_SETUP_CSS: &[u8] = include_bytes!("../ui/main-setup.css");
const MAIN_LOGIN_CSS: &[u8] = include_bytes!("../ui/main-login.css");
const MAIN_JS: &[u8] = include_bytes!("../ui/main.js");
const MAIN_VIEW_JS: &[u8] = include_bytes!("../ui/main-view.js");
const MAIN_SETTINGS_JS: &[u8] = include_bytes!("../ui/main-settings.js");
const MAIN_SETUP_JS: &[u8] = include_bytes!("../ui/main-setup.js");
const MAIN_AUTH_JS: &[u8] = include_bytes!("../ui/main-auth.js");
const MAIN_ORGS_JS: &[u8] = include_bytes!("../ui/main-orgs.js");
const THEME_CSS: &[u8] = include_bytes!("../ui/theme.css");
const BASE_CSS: &[u8] = include_bytes!("../ui/base.css");
const COMPONENTS_CSS: &[u8] = include_bytes!("../ui/components.css");
const LIB_JS: &[u8] = include_bytes!("../ui/lib.js");
const ICONS_JS: &[u8] = include_bytes!("../ui/icons.js");
const VIEW_JS: &[u8] = include_bytes!("../ui/view.js");

pub fn url(page: &str) -> String {
    format!("werbot://localhost/{page}")
}

pub fn allowed(url: &str) -> bool {
    url == "about:blank"
        || url.starts_with("werbot://localhost/")
        || url.starts_with("http://werbot.localhost/")
}

pub fn respond(uri: &str) -> Response<Cow<'static, [u8]>> {
    let path = uri
        .strip_prefix("werbot://localhost/")
        .or_else(|| uri.strip_prefix("http://werbot.localhost/"))
        .map(|path| path.split(['?', '#']).next().unwrap_or(path));
    match path.and_then(asset) {
        Some((body, content_type)) => Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, content_type)
            .header(header::CONTENT_SECURITY_POLICY, CSP)
            .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
            .header(header::CACHE_CONTROL, "no-store")
            .body(Cow::Borrowed(body))
            .expect("static asset response"),
        None => not_found(),
    }
}

fn not_found() -> Response<Cow<'static, [u8]>> {
    Response::builder()
        .status(StatusCode::NOT_FOUND)
        .header(header::CONTENT_TYPE, "text/plain; charset=utf-8")
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(header::CACHE_CONTROL, "no-store")
        .body(Cow::Borrowed(&b"not found"[..]))
        .expect("not found response")
}

const HTML: &str = "text/html; charset=utf-8";
const CSS: &str = "text/css; charset=utf-8";
const JS: &str = "text/javascript; charset=utf-8";

fn asset(path: &str) -> Option<(&'static [u8], &'static str)> {
    let (body, content_type) = match path {
        "panel.html" => (PANEL_HTML, HTML),
        "panel.css" => (PANEL_CSS, CSS),
        "panel-lists.css" => (PANEL_LISTS_CSS, CSS),
        "panel.js" => (PANEL_JS, JS),
        "panel-view.js" => (PANEL_VIEW_JS, JS),
        "main.html" => (MAIN_HTML, HTML),
        "main.css" => (MAIN_CSS, CSS),
        "main-servers.css" => (MAIN_SERVERS_CSS, CSS),
        "main-lists.css" => (MAIN_LISTS_CSS, CSS),
        "main-settings.css" => (MAIN_SETTINGS_CSS, CSS),
        "main-setup.css" => (MAIN_SETUP_CSS, CSS),
        "main-login.css" => (MAIN_LOGIN_CSS, CSS),
        "main.js" => (MAIN_JS, JS),
        "main-view.js" => (MAIN_VIEW_JS, JS),
        "main-settings.js" => (MAIN_SETTINGS_JS, JS),
        "main-setup.js" => (MAIN_SETUP_JS, JS),
        "main-auth.js" => (MAIN_AUTH_JS, JS),
        "main-orgs.js" => (MAIN_ORGS_JS, JS),
        "theme.css" => (THEME_CSS, CSS),
        "base.css" => (BASE_CSS, CSS),
        "components.css" => (COMPONENTS_CSS, CSS),
        "lib.js" => (LIB_JS, JS),
        "icons.js" => (ICONS_JS, JS),
        "view.js" => (VIEW_JS, JS),
        _ => return None,
    };
    Some((body, content_type))
}

#[cfg(test)]
#[path = "assets/tests.rs"]
mod tests;
