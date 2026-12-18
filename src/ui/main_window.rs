use tao::dpi::{LogicalSize, PhysicalPosition};
use tao::event_loop::{EventLoopProxy, EventLoopWindowTarget};
use tao::window::{Window, WindowBuilder};
use wry::WebView;

#[cfg(target_os = "macos")]
use tao::dpi::LogicalPosition;
#[cfg(target_os = "macos")]
use tao::platform::macos::WindowBuilderExtMacOS;

use crate::app::UserEvent;
use crate::icon;
use crate::ui::View;
use crate::ui::webview;

pub const WIDTH: f64 = 1180.0;
pub const HEIGHT: f64 = 780.0;
pub const MIN_WIDTH: f64 = 900.0;
pub const MIN_HEIGHT: f64 = 620.0;

pub fn center(origin: (i32, i32), monitor: (u32, u32), outer: (u32, u32)) -> (i32, i32) {
    let x = origin.0 + (monitor.0.saturating_sub(outer.0) / 2) as i32;
    let y = origin.1 + (monitor.1.saturating_sub(outer.1) / 2) as i32;
    (x, y)
}

pub struct MainWindow {
    // Dropped before the window so the platform webview tears down first.
    webview: WebView,
    window: Window,
}

impl MainWindow {
    pub fn new(
        target: &EventLoopWindowTarget<UserEvent>,
        proxy: EventLoopProxy<UserEvent>,
    ) -> Result<Self, String> {
        let builder = WindowBuilder::new()
            .with_inner_size(LogicalSize::new(WIDTH, HEIGHT))
            .with_min_inner_size(LogicalSize::new(MIN_WIDTH, MIN_HEIGHT))
            .with_visible(false)
            .with_window_icon(icon::window());
        #[cfg(target_os = "macos")]
        let builder = builder
            .with_title("")
            .with_titlebar_transparent(true)
            .with_title_hidden(true)
            .with_fullsize_content_view(true)
            .with_traffic_light_inset(LogicalPosition::new(14.0, 16.0));
        #[cfg(not(target_os = "macos"))]
        let builder = builder.with_title("werbot");
        let window = builder.build(target).map_err(|err| err.to_string())?;
        if let Some(monitor) = target.primary_monitor() {
            let position = monitor.position();
            let size = monitor.size();
            let outer = window.outer_size();
            let (x, y) = center(
                (position.x, position.y),
                (size.width, size.height),
                (outer.width, outer.height),
            );
            window.set_outer_position(PhysicalPosition::new(x, y));
        }
        let webview = webview::build(&window, View::Main, "main.html", proxy)?;
        Ok(Self { webview, window })
    }

    pub fn webview(&self) -> &WebView {
        &self.webview
    }

    pub fn id(&self) -> tao::window::WindowId {
        self.window.id()
    }

    pub fn show(&self) {
        self.window.set_visible(true);
        self.window.set_focus();
    }

    pub fn hide(&self) {
        self.window.set_visible(false);
    }

    pub fn is_visible(&self) -> bool {
        self.window.is_visible()
    }

    pub fn drag(&self) {
        if let Err(err) = self.window.drag_window() {
            crate::log::warn(format!("drag window: {err}"));
        }
    }

    pub fn toggle_maximize(&self) {
        self.window.set_maximized(!self.window.is_maximized());
    }
}
