#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod action;
mod app;
mod archive;
mod assets;
mod autostart;
mod bridge;
mod cli;
mod config;
mod detect;
mod download;
mod icon;
mod instance;
mod log;
mod login;
mod notify;
mod poll;
mod release;
mod setup;
mod state;
mod term;
mod tunnels;
mod ui;
mod update;

#[cfg(test)]
mod test_http;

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
use crate::detect::DetectPlan;
use crate::setup::{Setup, SetupEvent};
use crate::tunnels::Tunnels;
use crate::ui::panel;
use crate::ui::{TrayAction, Ui, View, panel_supported, setup_opens_main, tray_action};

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
    let cfg = match config::load(&dir) {
        Ok(cfg) => cfg,
        Err(err) => fail(&err),
    };
    log::set_enabled(cfg.logging);
    let plan = DetectPlan::host(cfg.werbot_path.clone(), &exe, dir.join("bin"));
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
    let app_menu = match app_menu::install(proxy.clone()) {
        Ok(menu) => Some(menu),
        Err(err) => {
            log::error(format!("app menu: {err}"));
            notify::show(&format!("app menu: {err}"));
            None
        }
    };

    let (commands, command_rx) = channel();
    let mut command_rx = Some(command_rx);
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
    let mut app = App::new(
        dir,
        cfg,
        Setup::detecting(),
        plan,
        tunnels,
        commands,
        Arc::clone(&send),
        autostart,
    );

    let mut tray: Option<TrayIcon> = None;
    let mut ui: Option<Ui> = None;

    event_loop.run(move |event, target, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::NewEvents(StartCause::Init) => {
                #[cfg(target_os = "macos")]
                if let Some(menu) = &app_menu {
                    menu.init_for_nsapp();
                }
                match build_tray() {
                    Ok(icon) => tray = Some(icon),
                    Err(err) => {
                        log::error(format!("tray icon: {err}"));
                        notify::show(&format!("tray icon: {err}"));
                        *control_flow = ControlFlow::Exit;
                        return;
                    }
                }
                match Ui::new(target, proxy.clone(), app.lightweight()) {
                    Ok(created) => ui = Some(created),
                    Err(err) => {
                        log::error(format!("ui: {err}"));
                        notify::show(&format!("ui: {err}"));
                        *control_flow = ControlFlow::Exit;
                        return;
                    }
                }
                if let Some(plan) = app.start_detection() {
                    spawn_detection(plan, &send);
                }
                if app.start_update_check(false) {
                    spawn_update_check(&send);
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
                handle_ipc(
                    &mut app,
                    ui.as_mut(),
                    target,
                    view,
                    &body,
                    control_flow,
                    &send,
                );
            }
            Event::UserEvent(UserEvent::Tray(rect)) => {
                let Some(ui) = ui.as_mut() else {
                    return;
                };
                let now = Instant::now();
                match tray_action(ui.panel_visible(), ui.last_hide(), now) {
                    TrayAction::Hide => ui.hide_panel(),
                    TrayAction::Ignore => {}
                    TrayAction::Show => {
                        if !panel_supported() {
                            app.leave_lightweight();
                            ui.set_lightweight(app.lightweight());
                        }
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
            Event::UserEvent(UserEvent::Setup(event)) => {
                let ready = app.setup_event(event);
                if ready
                    && let Some(cli) = app.cli()
                    && let Some(rx) = command_rx.take()
                {
                    let every = Duration::from_secs(app.config().poll_seconds);
                    poll::spawn(cli, every, rx, {
                        let send = Arc::clone(&send);
                        move |update| {
                            send(UserEvent::Poll(update));
                        }
                    });
                }
                let state = app.state();
                if let Some(ui) = ui.as_mut() {
                    ui.render(&state);
                    if setup_opens_main(app.ready(), ui.main_visible())
                        && let Err(err) = ui.show_main(target, Page::Servers, &state)
                    {
                        log::error(format!("main window: {err}"));
                        notify::show(&err);
                    }
                }
            }
            Event::UserEvent(UserEvent::Update(event)) => {
                app.update_event(event);
                if let Some(ui) = ui.as_ref() {
                    ui.render(&app.state());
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
            Event::UserEvent(UserEvent::Login { seq, event }) => {
                let outcome = app.login_event(seq, event);
                if let (Some(outcome), Some(ui)) = (outcome, ui.as_mut()) {
                    let state = app.state();
                    apply(outcome, View::Main, ui, target, &state, control_flow, &send);
                }
            }
            Event::UserEvent(UserEvent::Done(body)) => app.done(body),
            #[cfg(target_os = "macos")]
            Event::UserEvent(UserEvent::Quit) => {
                app.quit();
                *control_flow = ControlFlow::Exit;
            }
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
    send: &Arc<dyn Fn(UserEvent) + Send + Sync>,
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
                apply(outcome, view, ui, target, &state, control_flow, send);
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
    send: &Arc<dyn Fn(UserEvent) + Send + Sync>,
) {
    match outcome {
        Outcome::None => {}
        Outcome::State => ui.render(state),
        Outcome::OpenMain(page) => {
            ui.set_lightweight(state.lightweight);
            ui.hide_panel();
            if let Err(err) = ui.show_main(target, page, state) {
                notify::show(&err);
            }
        }
        Outcome::HidePanel => ui.hide_panel(),
        Outcome::Toast(message) => {
            ui.render(state);
            ui.toast(view, &message);
        }
        Outcome::Quit => *control_flow = ControlFlow::Exit,
        Outcome::Lightweight(enabled) => {
            ui.set_lightweight(enabled);
            ui.render(state);
        }
        Outcome::Detect(plan) => {
            ui.render(state);
            spawn_detection(plan, send);
        }
        Outcome::Download(plan) => {
            ui.render(state);
            spawn_download(plan, send);
        }
        Outcome::CheckUpdate => {
            ui.render(state);
            spawn_update_check(send);
        }
        Outcome::DownloadUpdate { release, asset } => {
            ui.render(state);
            spawn_update_download(release, asset, send);
        }
    }
}

fn spawn_detection(plan: DetectPlan, send: &Arc<dyn Fn(UserEvent) + Send + Sync>) {
    let send = Arc::clone(send);
    detect::spawn(plan, move |result| {
        send(UserEvent::Setup(SetupEvent::Detected(result)));
    });
}

fn spawn_download(plan: download::DownloadPlan, send: &Arc<dyn Fn(UserEvent) + Send + Sync>) {
    let send = Arc::clone(send);
    std::thread::spawn(move || {
        let agent = release::github_agent();
        let result = download::run(&plan, &agent, |path| {
            cli::Cli::new(path.to_path_buf()).version_timeout(detect::PROBE_TIMEOUT)
        });
        send(UserEvent::Setup(SetupEvent::Downloaded(result)));
    });
}

fn spawn_update_check(send: &Arc<dyn Fn(UserEvent) + Send + Sync>) {
    let send = Arc::clone(send);
    std::thread::spawn(move || {
        let result = match update::Selection::host() {
            Ok(selection) => {
                let agent = release::github_agent();
                update::check(
                    &agent,
                    release::APP_API_LATEST,
                    env!("CARGO_PKG_VERSION"),
                    selection,
                )
            }
            Err(message) => Err(message),
        };
        send(UserEvent::Update(update::UpdateEvent::Checked(result)));
    });
}

fn spawn_update_download(
    release: release::Release,
    asset: release::Asset,
    send: &Arc<dyn Fn(UserEvent) + Send + Sync>,
) {
    let send = Arc::clone(send);
    std::thread::spawn(move || {
        let agent = release::github_agent();
        let dir = update::download_dir();
        let result = update::save(&agent, &release, &asset, &dir).map(|saved| {
            let launch_error = update::launch(&saved).err();
            update::DownloadOutcome {
                saved,
                launch_error,
            }
        });
        send(UserEvent::Update(update::UpdateEvent::Downloaded(result)));
    });
}

fn build_tray() -> Result<TrayIcon, tray_icon::Error> {
    let builder = tray_icon::TrayIconBuilder::new().with_tooltip("werbot");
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
