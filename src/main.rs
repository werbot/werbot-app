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
mod handlers;
mod history;
mod icon;
mod instance;
mod jobs;
mod log;
mod login;
mod mcp;
mod notify;
mod orgs;
mod poll;
mod release;
mod sessions;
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

use tao::event::{Event, StartCause};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconEvent};

use crate::app::{App, EventSink, UserEvent};
use crate::detect::DetectPlan;
use crate::handlers::{apply, handle_ipc, on_setup_changed, on_tray_click, render, start_polling};
use crate::sessions::Sessions;
use crate::setup::Setup;
use crate::tunnels::Tunnels;
use crate::ui::{Ui, View};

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
            notify::error(&format!("app menu: {err}"));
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
    let sessions = Sessions::new(dir.join("sessions"), {
        let proxy = proxy.clone();
        move |event| {
            let _ = proxy.send_event(UserEvent::Session(event));
        }
    });
    let send: EventSink = Arc::new({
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
        sessions,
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
                        notify::error(&format!("tray icon: {err}"));
                        *control_flow = ControlFlow::Exit;
                        return;
                    }
                }
                ui = Some(Ui::new(proxy.clone(), app.lightweight()));
                jobs::detect(app.start_detection(), &send);
                if app.start_update_check(false) {
                    jobs::check_update(&send);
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
                if let Some(ui) = ui.as_mut() {
                    on_tray_click(&mut app, ui, target, rect);
                }
            }
            Event::UserEvent(UserEvent::Setup(event)) => {
                if app.setup_event(event) {
                    start_polling(&app, &mut command_rx, &send);
                }
                if let Some(ui) = ui.as_mut() {
                    on_setup_changed(&app, ui, target);
                }
            }
            Event::UserEvent(UserEvent::Update(event)) => {
                app.update_event(event);
                render(&app, ui.as_ref());
            }
            Event::UserEvent(UserEvent::Poll(update)) => {
                if app.poll(update) {
                    render(&app, ui.as_ref());
                }
            }
            Event::UserEvent(UserEvent::Tunnel(event)) => {
                app.tunnel(event);
                render(&app, ui.as_ref());
            }
            Event::UserEvent(UserEvent::Session(event)) => {
                app.session(event);
                render(&app, ui.as_ref());
            }
            Event::UserEvent(UserEvent::Login { seq, event }) => {
                let outcome = app.login_event(seq, event);
                if let (Some(outcome), Some(ui)) = (outcome, ui.as_mut()) {
                    apply(
                        outcome,
                        View::Main,
                        ui,
                        target,
                        || app.state(),
                        control_flow,
                        &send,
                    );
                }
            }
            Event::UserEvent(UserEvent::Organizations {
                seq,
                server,
                result,
            }) => {
                let outcome = app.organizations_event(seq, server, result);
                if let (Some(outcome), Some(ui)) = (outcome, ui.as_mut()) {
                    apply(
                        outcome,
                        View::Main,
                        ui,
                        target,
                        || app.state(),
                        control_flow,
                        &send,
                    );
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

fn build_tray() -> Result<TrayIcon, tray_icon::Error> {
    let builder = tray_icon::TrayIconBuilder::new().with_tooltip("werbot");
    #[cfg(target_os = "macos")]
    let builder = builder.with_icon_templated(icon::tray());
    #[cfg(not(target_os = "macos"))]
    let builder = builder.with_icon(icon::tray());
    builder.build()
}

fn fail(message: &str) -> ! {
    notify::error(message);
    eprintln!("werbot-tray: {message}");
    std::process::exit(1);
}
