use tao::event_loop::EventLoopProxy;
use tao::window::Window;
use wry::http::Request;
use wry::{NewWindowResponse, WebView, WebViewBuilder};

use crate::app::UserEvent;
use crate::assets;
use crate::ui::View;

#[cfg(any(
    target_os = "linux",
    target_os = "dragonfly",
    target_os = "freebsd",
    target_os = "netbsd",
    target_os = "openbsd",
))]
use tao::platform::unix::WindowExtUnix;
#[cfg(any(
    target_os = "linux",
    target_os = "dragonfly",
    target_os = "freebsd",
    target_os = "netbsd",
    target_os = "openbsd",
))]
use wry::WebViewBuilderExtUnix;

pub fn build(
    window: &Window,
    view: View,
    page: &str,
    proxy: EventLoopProxy<UserEvent>,
) -> Result<WebView, String> {
    let builder = WebViewBuilder::new()
        .with_url(assets::url(page))
        .with_custom_protocol("werbot".to_string(), |_, request: Request<Vec<u8>>| {
            assets::respond(&request.uri().to_string())
        })
        .with_navigation_handler(|url: String| assets::allowed(&url))
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .with_ipc_handler(move |request: Request<String>| {
            let _ = proxy.send_event(UserEvent::Ipc {
                view,
                body: request.body().clone(),
            });
        })
        .with_clipboard(true)
        .with_hotkeys_zoom(false)
        .with_devtools(cfg!(debug_assertions));

    #[cfg(target_os = "macos")]
    let builder = builder
        .with_transparent(true)
        .with_background_color((0, 0, 0, 0));
    #[cfg(not(target_os = "macos"))]
    let builder = builder.with_background_color((28, 28, 30, 255));

    #[cfg(any(
        target_os = "linux",
        target_os = "dragonfly",
        target_os = "freebsd",
        target_os = "netbsd",
        target_os = "openbsd",
    ))]
    {
        let container = window
            .default_vbox()
            .ok_or_else(|| "gtk container missing".to_string())?;
        builder.build_gtk(container).map_err(|err| err.to_string())
    }
    #[cfg(not(any(
        target_os = "linux",
        target_os = "dragonfly",
        target_os = "freebsd",
        target_os = "netbsd",
        target_os = "openbsd",
    )))]
    {
        builder.build(window).map_err(|err| err.to_string())
    }
}
