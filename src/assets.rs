use std::borrow::Cow;

use wry::http::{Response, StatusCode, header};

const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data:; font-src 'self'; connect-src 'none'; form-action 'none'; base-uri 'none'";

const PANEL_HTML: &[u8] = include_bytes!("../ui/panel.html");
const PANEL_CSS: &[u8] = include_bytes!("../ui/panel.css");
const PANEL_JS: &[u8] = include_bytes!("../ui/panel.js");
const PANEL_VIEW_JS: &[u8] = include_bytes!("../ui/panel-view.js");
const MAIN_HTML: &[u8] = include_bytes!("../ui/main.html");
const MAIN_CSS: &[u8] = include_bytes!("../ui/main.css");
const MAIN_JS: &[u8] = include_bytes!("../ui/main.js");
const MAIN_VIEW_JS: &[u8] = include_bytes!("../ui/main-view.js");
const BASE_CSS: &[u8] = include_bytes!("../ui/base.css");
const LIB_JS: &[u8] = include_bytes!("../ui/lib.js");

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

fn asset(path: &str) -> Option<(&'static [u8], &'static str)> {
    let (body, content_type) = match path {
        "panel.html" => (PANEL_HTML, "text/html; charset=utf-8"),
        "panel.css" => (PANEL_CSS, "text/css; charset=utf-8"),
        "panel.js" => (PANEL_JS, "text/javascript; charset=utf-8"),
        "panel-view.js" => (PANEL_VIEW_JS, "text/javascript; charset=utf-8"),
        "main.html" => (MAIN_HTML, "text/html; charset=utf-8"),
        "main.css" => (MAIN_CSS, "text/css; charset=utf-8"),
        "main.js" => (MAIN_JS, "text/javascript; charset=utf-8"),
        "main-view.js" => (MAIN_VIEW_JS, "text/javascript; charset=utf-8"),
        "base.css" => (BASE_CSS, "text/css; charset=utf-8"),
        "lib.js" => (LIB_JS, "text/javascript; charset=utf-8"),
        _ => return None,
    };
    Some((body, content_type))
}

#[cfg(test)]
#[path = "assets/tests.rs"]
mod tests;
