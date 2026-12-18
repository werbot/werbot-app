use std::time::{Duration, Instant};

use tao::event::WindowEvent;
use tao::event_loop::{EventLoopProxy, EventLoopWindowTarget};
use tao::window::WindowId;

use crate::action::Page;
use crate::app::UserEvent;
use crate::state::UiState;

mod main_window;
pub mod panel;
mod webview;

pub use main_window::MainWindow;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Panel,
    Main,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayAction {
    Show,
    Hide,
    Ignore,
}

pub const HIDE_GUARD: Duration = Duration::from_millis(250);

pub fn tray_action(visible: bool, last_hide: Option<Instant>, now: Instant) -> TrayAction {
    if visible {
        TrayAction::Hide
    } else if last_hide.is_some_and(|last| now.duration_since(last) < HIDE_GUARD) {
        TrayAction::Ignore
    } else {
        TrayAction::Show
    }
}

pub fn panel_supported() -> bool {
    cfg!(any(target_os = "macos", target_os = "windows"))
}

fn render_targets(
    panel_ready: bool,
    panel_visible: bool,
    main_ready: bool,
    main_visible: bool,
) -> (bool, bool) {
    (panel_ready && panel_visible, main_ready && main_visible)
}

/// A setup event opens the main window only when detection resolved to a
/// non-ready phase and the window is not already visible.
pub fn setup_opens_main(ready: bool, main_visible: bool) -> bool {
    !ready && !main_visible
}

pub struct Ui {
    panel: Option<panel::Panel>,
    main: Option<MainWindow>,
    panel_ready: bool,
    main_ready: bool,
    last_hide: Option<Instant>,
    page: Page,
    proxy: EventLoopProxy<UserEvent>,
    lightweight: bool,
}

impl Ui {
    pub fn new(proxy: EventLoopProxy<UserEvent>, lightweight: bool) -> Self {
        Self {
            panel: None,
            main: None,
            panel_ready: false,
            main_ready: false,
            last_hide: None,
            page: Page::Servers,
            proxy,
            lightweight,
        }
    }

    fn targets(&self) -> (bool, bool) {
        render_targets(
            self.panel_ready,
            self.panel.as_ref().is_some_and(panel::Panel::is_visible),
            self.main_ready,
            self.main.as_ref().is_some_and(MainWindow::is_visible),
        )
    }

    pub fn has_visible_view(&self) -> bool {
        let (panel, main) = self.targets();
        panel || main
    }

    pub fn render(&self, state: &UiState) {
        let (panel, main) = self.targets();
        if !panel && !main {
            return;
        }
        let script = state_script(state);
        if panel {
            eval(self.panel.as_ref().map(panel::Panel::webview), &script);
        }
        if main {
            eval(self.main.as_ref().map(MainWindow::webview), &script);
        }
    }

    pub fn ready(&mut self, view: View, state: impl FnOnce() -> UiState) {
        match view {
            View::Panel => {
                self.panel_ready = true;
                if self.targets().0 {
                    eval(
                        self.panel.as_ref().map(panel::Panel::webview),
                        &state_script(&state()),
                    );
                }
            }
            View::Main => {
                self.main_ready = true;
                if self.targets().1 {
                    eval(
                        self.main.as_ref().map(MainWindow::webview),
                        &state_script(&state()),
                    );
                    self.open_page();
                }
            }
        }
    }

    pub fn activate(
        &mut self,
        target: &EventLoopWindowTarget<UserEvent>,
        anchor: panel::Area,
        monitor: panel::Area,
        scale: f64,
        state: &UiState,
    ) -> Result<(), String> {
        if !panel_supported() {
            return self.show_main(target, Page::Servers, state);
        }
        if self.panel.is_none() {
            self.panel = Some(panel::Panel::new(target, self.proxy.clone())?);
        }
        let Some(panel) = self.panel.as_mut() else {
            return Err("panel is unavailable".to_string());
        };
        panel.show(anchor, monitor, scale);
        if self.panel_ready {
            let script = format!("window.werbot.resetSearch();{}", state_script(state));
            eval(self.panel.as_ref().map(panel::Panel::webview), &script);
        }
        Ok(())
    }

    pub fn resize_panel(&mut self, height: u32) {
        if let Some(panel) = self.panel.as_mut() {
            panel.resize(height);
        }
    }

    pub fn show_main(
        &mut self,
        target: &EventLoopWindowTarget<UserEvent>,
        page: Page,
        state: &UiState,
    ) -> Result<(), String> {
        self.page = page;
        if self.main.is_none() {
            self.main = Some(MainWindow::new(target, self.proxy.clone())?);
        }
        let Some(main) = self.main.as_ref() else {
            return Ok(());
        };
        main.show();
        if self.main_ready {
            eval(Some(main.webview()), &state_script(state));
            self.open_page();
        }
        Ok(())
    }

    pub fn hide_panel(&mut self) {
        if self.lightweight {
            self.drop_panel();
            return;
        }
        if let Some(panel) = self.panel.as_ref() {
            panel.hide();
            self.last_hide = Some(Instant::now());
        }
    }

    pub fn set_lightweight(&mut self, enabled: bool) {
        self.lightweight = enabled;
        if !enabled {
            return;
        }
        self.drop_main();
        if !self.panel_visible() {
            self.drop_panel();
        }
    }

    pub fn drop_main(&mut self) {
        if let Some(main) = self.main.take() {
            main.hide();
            drop(main);
        }
        self.main_ready = false;
    }

    pub fn drop_panel(&mut self) {
        if let Some(panel) = self.panel.take() {
            panel.hide();
            self.last_hide = Some(Instant::now());
            drop(panel);
        }
        self.panel_ready = false;
    }

    pub fn panel_visible(&self) -> bool {
        self.panel.as_ref().is_some_and(panel::Panel::is_visible)
    }

    pub fn main_visible(&self) -> bool {
        self.main.as_ref().is_some_and(MainWindow::is_visible)
    }

    pub fn last_hide(&self) -> Option<Instant> {
        self.last_hide
    }

    pub fn toast(&self, view: View, message: &str) {
        let message = serde_json::to_string(message).unwrap_or_else(|_| "\"\"".to_string());
        let script = format!("window.werbot.toast({message});");
        match view {
            View::Panel if self.panel_ready => {
                eval(self.panel.as_ref().map(panel::Panel::webview), &script);
            }
            View::Main if self.main_ready => {
                eval(self.main.as_ref().map(MainWindow::webview), &script);
            }
            _ => {}
        }
    }

    pub fn drag_main_window(&self) {
        if let Some(main) = self.main.as_ref() {
            main.drag();
        }
    }

    pub fn toggle_maximize_main_window(&self) {
        if let Some(main) = self.main.as_ref() {
            main.toggle_maximize();
        }
    }

    pub fn window_event(&mut self, id: WindowId, event: &WindowEvent<'_>) {
        match event {
            WindowEvent::CloseRequested => {
                if self.is_panel(Some(id)) {
                    self.hide_panel();
                } else if self.is_main(Some(id))
                    && let Some(main) = self.main.as_ref()
                {
                    main.hide();
                }
            }
            WindowEvent::Focused(false) => {
                if self.is_panel(Some(id))
                    && self.panel.as_ref().is_some_and(panel::Panel::is_visible)
                {
                    self.hide_panel();
                }
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                if self.is_panel(Some(id))
                    && let Some(panel) = self.panel.as_mut()
                {
                    panel.rescale(*scale_factor);
                }
            }
            _ => {}
        }
    }

    fn open_page(&self) {
        let page =
            serde_json::to_string(self.page.as_str()).unwrap_or_else(|_| "\"servers\"".into());
        let script = format!("window.werbot.openPage({page});");
        eval(self.main.as_ref().map(MainWindow::webview), &script);
    }

    fn is_panel(&self, id: Option<WindowId>) -> bool {
        id.is_some_and(|id| self.panel.as_ref().is_some_and(|panel| panel.id() == id))
    }

    fn is_main(&self, id: Option<WindowId>) -> bool {
        id.is_some_and(|id| self.main.as_ref().is_some_and(|main| main.id() == id))
    }
}

fn state_script(state: &UiState) -> String {
    let json = serde_json::to_string(state).unwrap_or_else(|_| "null".into());
    format!("window.werbot.setState({json});")
}

fn eval(webview: Option<&wry::WebView>, script: &str) {
    if let Some(webview) = webview
        && let Err(err) = webview.evaluate_script(script)
    {
        #[cfg(debug_assertions)]
        eprintln!("werbot-tray: script: {err}");
        #[cfg(not(debug_assertions))]
        let _ = err;
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
