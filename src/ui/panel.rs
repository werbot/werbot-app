use tao::dpi::{LogicalSize, PhysicalPosition};
use tao::event_loop::{EventLoopProxy, EventLoopWindowTarget};
use tao::window::{Window, WindowBuilder};
use wry::WebView;

use crate::app::UserEvent;
use crate::ui::View;
use crate::ui::webview;

pub const WIDTH: f64 = 460.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

pub fn clamp_height(height: u32) -> u32 {
    height.clamp(180, 620)
}

pub fn area_from_tray(
    target: &EventLoopWindowTarget<UserEvent>,
    rect: tray_icon::Rect,
) -> Option<(Area, Area, f64)> {
    let raw = Area {
        x: rect.position.x,
        y: rect.position.y,
        width: rect.size.width as f64,
        height: rect.size.height as f64,
    };
    let has_icon = raw.width > 0.0 && raw.height > 0.0;
    let monitor = if has_icon {
        target.monitor_from_point(raw.x + raw.width / 2.0, raw.y + raw.height / 2.0)
    } else {
        None
    }
    .or_else(|| target.primary_monitor())?;
    let position = monitor.position();
    let size = monitor.size();
    let area = Area {
        x: position.x as f64,
        y: position.y as f64,
        width: size.width as f64,
        height: size.height as f64,
    };
    let anchor = if has_icon {
        raw
    } else {
        Area {
            x: area.x + area.width,
            y: area.y,
            width: 0.0,
            height: 0.0,
        }
    };
    Some((anchor, area, monitor.scale_factor()))
}

pub fn place(icon: Area, monitor: Area, scale: f64, height: f64) -> (i32, i32) {
    let panel_width = WIDTH * scale;
    let panel_height = height * scale;
    let margin = 8.0 * scale;
    let gap = 8.0 * scale;

    let right = icon.x + icon.width;
    let min_x = monitor.x + margin;
    let max_x = monitor.x + monitor.width - panel_width - margin;
    let x = (right - panel_width).clamp(min_x, max_x.max(min_x));

    let below = icon.y + icon.height + gap;
    let floor = monitor.y + monitor.height - margin;
    let y = if below + panel_height > floor {
        (icon.y - gap - panel_height).max(monitor.y + margin)
    } else {
        below
    };

    (x.round() as i32, y.round() as i32)
}

pub struct Panel {
    // Dropped before the window so the platform webview tears down first.
    webview: WebView,
    window: Window,
    height: f64,
    anchor: Option<Area>,
    monitor: Option<Area>,
    scale: f64,
}

impl Panel {
    pub fn new(
        target: &EventLoopWindowTarget<UserEvent>,
        proxy: EventLoopProxy<UserEvent>,
    ) -> Result<Self, String> {
        let builder = WindowBuilder::new()
            .with_title("werbot")
            .with_inner_size(LogicalSize::new(WIDTH, 360.0))
            .with_decorations(false)
            .with_resizable(false)
            .with_always_on_top(true)
            .with_visible(false)
            .with_focused(false)
            .with_transparent(cfg!(target_os = "macos"))
            .with_visible_on_all_workspaces(cfg!(target_os = "macos"));
        #[cfg(target_os = "linux")]
        let builder = {
            use tao::platform::unix::WindowBuilderExtUnix;
            builder.with_skip_taskbar(true)
        };
        #[cfg(target_os = "windows")]
        let builder = {
            use tao::platform::windows::WindowBuilderExtWindows;
            builder.with_skip_taskbar(true)
        };
        let window = builder.build(target).map_err(|err| err.to_string())?;
        let webview = webview::build(&window, View::Panel, "panel.html", proxy)?;
        let scale = window.scale_factor();
        Ok(Self {
            webview,
            window,
            height: 360.0,
            anchor: None,
            monitor: None,
            scale,
        })
    }

    pub fn webview(&self) -> &WebView {
        &self.webview
    }

    pub fn id(&self) -> tao::window::WindowId {
        self.window.id()
    }

    pub fn is_visible(&self) -> bool {
        self.window.is_visible()
    }

    pub fn show(&mut self, anchor: Area, monitor: Area, scale: f64) {
        self.anchor = Some(anchor);
        self.monitor = Some(monitor);
        self.scale = scale;
        self.window
            .set_inner_size(LogicalSize::new(WIDTH, self.height));
        self.position();
        self.window.set_visible(true);
        self.window.set_focus();
    }

    pub fn hide(&self) {
        self.window.set_visible(false);
    }

    pub fn resize(&mut self, height: u32) {
        self.height = clamp_height(height) as f64;
        self.window
            .set_inner_size(LogicalSize::new(WIDTH, self.height));
        if self.is_visible() {
            self.position();
        }
    }

    pub fn rescale(&mut self, scale: f64) {
        self.scale = scale;
        if self.is_visible() {
            self.position();
        }
    }

    fn position(&self) {
        let (Some(anchor), Some(monitor)) = (self.anchor, self.monitor) else {
            return;
        };
        let (x, y) = place(anchor, monitor, self.scale, self.height);
        self.window.set_outer_position(PhysicalPosition::new(x, y));
    }
}

#[cfg(test)]
#[path = "panel/tests.rs"]
mod tests;
