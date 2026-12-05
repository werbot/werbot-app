#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod action;
mod app;
mod assets;
mod autostart;
mod bridge;
mod cli;
mod config;
mod icon;
mod instance;
mod log;
mod notify;
mod poll;
mod state;
mod term;
mod tray_menu;
mod tunnels;
mod ui;

#[cfg(target_os = "macos")]
mod app_menu;

use std::sync::Arc;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use tao::event::{Event, StartCause};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopWindowTarget};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconEvent};

use crate::action::Page;
use crate::app::{App, Outcome, UserEvent};
use crate::bridge::Message;
use crate::cli::{Cli, MIN_WERBOT, check_version};
use crate::tunnels::Tunnels;
use crate::ui::panel;
use crate::ui::{TrayAction, Ui, View, tray_action};

fn main() {
    log::init(log::default_path());
    let Some(dir) = config::dir() else {
        fail("cannot find the config directory");
    };
    let _lock = match instance::lock(&dir) {
        Ok(file) => file,
        Err(err) => fail(&err),
    };
    let exe = std::env::current_exe().unwrap_or_default();
    let cfg = match config::load(&dir, &exe) {
        Ok(cfg) => cfg,
        Err(err) => fail(&err),
    };
    let cli = Cli::new(cfg.werbot_path.clone());
    let version = match cli.version() {
        Ok(out) => out,
        Err(err) => fail(&err.to_string()),
    };
    if let Err(err) = check_version(&version, MIN_WERBOT, cfg!(debug_assertions)) {
        fail(&err);
    }
    log::info(format!(
        "started werbot-tray {} with {}",
        env!("CARGO_PKG_VERSION"),
        version.trim()
    ));
    let autostart = autostart::launcher(&exe).ok();

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    #[cfg(target_os = "macos")]
    let mut event_loop = event_loop;
    #[cfg(target_os = "macos")]
    {
        use tao::platform::macos::{ActivationPolicy, EventLoopExtMacOS};
        event_loop.set_activation_policy(ActivationPolicy::Accessory);
    }
    let proxy = event_loop.create_proxy();
    tray_menu::install_handler(proxy.clone());

    TrayIconEvent::set_event_handler(Some({
        let proxy = proxy.clone();
        move |event| {
            if let TrayIconEvent::Click {
                rect,
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let _ = proxy.send_event(UserEvent::Tray(rect));
            }
        }
    }));

    #[cfg(target_os = "macos")]
    let app_menu = match app_menu::install() {
        Ok(menu) => Some(menu),
        Err(err) => {
            log::error(format!("app menu: {err}"));
            notify::show(&format!("app menu: {err}"));
            None
        }
    };

    let (commands, command_rx) = channel();
    poll::spawn(
        cli.clone(),
        Duration::from_secs(cfg.poll_seconds),
        command_rx,
        {
            let proxy = proxy.clone();
            move |update| {
                let _ = proxy.send_event(UserEvent::Poll(update));
            }
        },
    );
    let tunnels = Tunnels::new({
        let proxy = proxy.clone();
        move |event| {
            let _ = proxy.send_event(UserEvent::Tunnel(event));
        }
    });
    let send: Arc<dyn Fn(UserEvent) + Send + Sync> = Arc::new({
        let proxy = proxy.clone();
        move |event| {
            let _ = proxy.send_event(event);
        }
    });
    let mut app = App::new(dir, cfg, cli, version, tunnels, commands, send, autostart);

    let mut tray: Option<TrayIcon> = None;
    let mut tray_menu: Option<tray_menu::TrayMenu> = None;
    let mut ui: Option<Ui> = None;

    event_loop.run(move |event, target, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::NewEvents(StartCause::Init) => {
                #[cfg(target_os = "macos")]
                if let Some(menu) = &app_menu {
                    menu.init_for_nsapp();
                }
                let menu = if ui::panel_supported() {
                    match tray_menu::TrayMenu::new(app.lightweight()) {
                        Ok(menu) => Some(menu),
                        Err(err) => {
                            log::error(format!("tray menu: {err}"));
                            notify::show(&format!("tray menu: {err}"));
                            None
                        }
                    }
                } else {
                    None
                };
                match build_tray(
                    menu.as_ref().map(tray_menu::TrayMenu::context),
                    app.lightweight(),
                ) {
                    Ok(icon) => tray = Some(icon),
                    Err(err) => {
                        log::error(format!("tray icon: {err}"));
                        notify::show(&format!("tray icon: {err}"));
                        *control_flow = ControlFlow::Exit;
                        return;
                    }
                }
                tray_menu = menu;
                match Ui::new(target, proxy.clone(), app.lightweight()) {
                    Ok(created) => ui = Some(created),
                    Err(err) => {
                        log::error(format!("ui: {err}"));
                        notify::show(&format!("ui: {err}"));
                        *control_flow = ControlFlow::Exit;
                    }
                }
            }
            Event::WindowEvent {
                window_id, event, ..
            } => {
                if let Some(ui) = ui.as_mut() {
                    ui.window_event(window_id, &event);
                }
            }
            Event::UserEvent(UserEvent::Ipc { view, body }) => {
                handle_ipc(&mut app, ui.as_mut(), target, view, &body, control_flow);
            }
            Event::UserEvent(UserEvent::Tray(rect)) => {
                if app.lightweight() && ui::panel_supported() {
                    return;
                }
                let Some(ui) = ui.as_mut() else {
                    return;
                };
                let now = Instant::now();
                match tray_action(ui.panel_visible(), ui.last_hide(), now) {
                    TrayAction::Hide => ui.hide_panel(),
                    TrayAction::Ignore => {}
                    TrayAction::Show => {
                        let (anchor, monitor, scale) = match panel::area_from_tray(target, rect) {
                            Some((anchor, monitor, scale)) => (anchor, monitor, scale),
                            None => {
                                log::error("cannot locate the monitor");
                                notify::show("cannot locate the monitor");
                                return;
                            }
                        };
                        let state = app.state();
                        if let Err(err) = ui.activate(target, anchor, monitor, scale, &state) {
                            log::error(format!("panel: {err}"));
                            notify::show(&err);
                        }
                    }
                }
            }
            Event::UserEvent(UserEvent::Poll(update)) => {
                app.poll(update);
                if let Some(ui) = ui.as_ref() {
                    ui.render(&app.state());
                }
            }
            Event::UserEvent(UserEvent::Tunnel(event)) => {
                app.tunnel(event);
                if let Some(ui) = ui.as_ref() {
                    ui.render(&app.state());
                }
            }
            Event::UserEvent(UserEvent::Done(body)) => app.done(body),
            Event::UserEvent(UserEvent::Menu(action)) => match action {
                tray_menu::MenuAction::ToggleLightweight => {
                    let enabled = app.toggle_lightweight();
                    if let Some(menu) = &tray_menu {
                        menu.set_lightweight(enabled);
                    }
                    if let Some(icon) = &tray {
                        icon.set_show_menu_on_left_click(enabled);
                    }
                    if enabled && let Some(ui) = ui.as_mut() {
                        ui.drop_panel();
                    }
                }
                tray_menu::MenuAction::OpenMain => {
                    let Some(ui) = ui.as_mut() else {
                        return;
                    };
                    if let Err(err) = ui.show_main(target, Page::Servers, &app.state()) {
                        log::error(format!("main window: {err}"));
                        notify::show(&err);
                    }
                }
                tray_menu::MenuAction::Quit => {
                    app.quit();
                    *control_flow = ControlFlow::Exit;
                }
            },
            Event::LoopDestroyed => {
                drop(ui.take());
                drop(tray.take());
            }
            _ => {}
        }
    });
}

fn handle_ipc(
    app: &mut App,
    ui: Option<&mut Ui>,
    target: &EventLoopWindowTarget<UserEvent>,
    view: View,
    body: &str,
    control_flow: &mut ControlFlow,
) {
    let Some(ui) = ui else {
        return;
    };
    match bridge::decode(body) {
        Ok(Message::Ready) => ui.ready(view, &app.state()),
        Ok(Message::Resize { height }) => {
            if view == View::Panel {
                ui.resize_panel(height);
            }
        }
        Ok(Message::Action(action)) => match app.dispatch(action) {
            Ok(outcome) => {
                let state = app.state();
                apply(outcome, view, ui, target, &state, control_flow);
            }
            Err(err) => debug_log(&format!("action: {err}")),
        },
        Err(err) => debug_log(&format!("ipc: {err}")),
    }
}

fn apply(
    outcome: Outcome,
    view: View,
    ui: &mut Ui,
    target: &EventLoopWindowTarget<UserEvent>,
    state: &crate::state::UiState,
    control_flow: &mut ControlFlow,
) {
    match outcome {
        Outcome::None => {}
        Outcome::State => ui.render(state),
        Outcome::OpenMain(page) => {
            ui.hide_panel();
            if let Err(err) = ui.show_main(target, page, state) {
                notify::show(&err);
            }
        }
        Outcome::HidePanel => ui.hide_panel(),
        Outcome::Toast(message) => ui.toast(view, &message),
        Outcome::Quit => *control_flow = ControlFlow::Exit,
    }
}

fn build_tray(
    menu: Option<Box<dyn tray_icon::menu::ContextMenu>>,
    lightweight: bool,
) -> Result<TrayIcon, tray_icon::Error> {
    let mut builder = tray_icon::TrayIconBuilder::new().with_tooltip("werbot");
    builder = match menu {
        Some(menu) => builder.with_menu(menu).with_menu_on_left_click(lightweight),
        None => builder.with_menu_on_left_click(false),
    };
    #[cfg(target_os = "macos")]
    let builder = builder.with_icon_templated(icon::tray());
    #[cfg(not(target_os = "macos"))]
    let builder = builder.with_icon(icon::tray());
    builder.build()
}

fn debug_log(message: &str) {
    crate::log::warn(message);
    #[cfg(debug_assertions)]
    eprintln!("werbot-tray: {message}");
    #[cfg(not(debug_assertions))]
    let _ = message;
}

fn fail(message: &str) -> ! {
    crate::log::error(message);
    notify::show(message);
    eprintln!("werbot-tray: {message}");
    std::process::exit(1);
}
