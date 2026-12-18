//! Event-loop handlers: turn app outcomes and UI events into window and job actions.

use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use tao::event_loop::{ControlFlow, EventLoopWindowTarget};

use crate::action::Page;
use crate::app::{App, EventSink, Outcome, UserEvent};
use crate::bridge::{self, Message};
use crate::poll::{self, PollCommand};
use crate::ui::panel;
use crate::ui::{TrayAction, Ui, View, panel_supported, setup_opens_main, tray_action};
use crate::{jobs, log, notify};

pub fn render(app: &App, ui: Option<&Ui>) {
    if let Some(ui) = ui
        && ui.has_visible_view()
    {
        ui.render(&app.state());
    }
}

pub fn on_tray_click(
    app: &mut App,
    ui: &mut Ui,
    target: &EventLoopWindowTarget<UserEvent>,
    rect: tray_icon::Rect,
) {
    match tray_action(ui.panel_visible(), ui.last_hide(), Instant::now()) {
        TrayAction::Hide => ui.hide_panel(),
        TrayAction::Ignore => {}
        TrayAction::Show => {
            if !panel_supported() {
                app.leave_lightweight();
                ui.set_lightweight(app.lightweight());
            }
            let Some((anchor, monitor, scale)) = panel::area_from_tray(target, rect) else {
                notify::error("cannot locate the monitor");
                return;
            };
            if let Err(err) = ui.activate(target, anchor, monitor, scale, &app.state()) {
                log::error(format!("panel: {err}"));
                notify::show(&err);
            }
        }
    }
}

/// Starts the poll loop once; later calls find the receiver taken and do nothing.
pub fn start_polling(app: &App, command_rx: &mut Option<Receiver<PollCommand>>, send: &EventSink) {
    let Some(cli) = app.cli() else {
        return;
    };
    let Some(rx) = command_rx.take() else {
        return;
    };
    let every = Duration::from_secs(app.config().poll_seconds);
    let send = Arc::clone(send);
    poll::spawn(cli, every, rx, move |update| send(UserEvent::Poll(update)));
}

pub fn on_setup_changed(app: &App, ui: &mut Ui, target: &EventLoopWindowTarget<UserEvent>) {
    let state = app.state();
    ui.render(&state);
    if setup_opens_main(app.ready(), ui.main_visible())
        && let Err(err) = ui.show_main(target, Page::Servers, &state)
    {
        log::error(format!("main window: {err}"));
        notify::show(&err);
    }
}

pub fn handle_ipc(
    app: &mut App,
    ui: Option<&mut Ui>,
    target: &EventLoopWindowTarget<UserEvent>,
    view: View,
    body: &str,
    control_flow: &mut ControlFlow,
    send: &EventSink,
) {
    let Some(ui) = ui else {
        return;
    };
    match bridge::decode(body) {
        Ok(Message::Ready) => ui.ready(view, || app.state()),
        Ok(Message::Resize { height }) => {
            if view == View::Panel {
                ui.resize_panel(height);
            }
        }
        Ok(Message::DragWindow) => {
            if view == View::Main {
                ui.drag_main_window();
            }
        }
        Ok(Message::ToggleMaximize) => {
            if view == View::Main {
                ui.toggle_maximize_main_window();
            }
        }
        Ok(Message::Action(action)) => match app.dispatch(action) {
            Ok(outcome) => apply(
                outcome,
                view,
                ui,
                target,
                || app.state(),
                control_flow,
                send,
            ),
            Err(err) => debug_log(&format!("action: {err}")),
        },
        Err(err) => debug_log(&format!("ipc: {err}")),
    }
}

pub fn apply(
    outcome: Outcome,
    view: View,
    ui: &mut Ui,
    target: &EventLoopWindowTarget<UserEvent>,
    state: impl FnOnce() -> crate::state::UiState,
    control_flow: &mut ControlFlow,
    send: &EventSink,
) {
    match outcome {
        Outcome::None => {}
        Outcome::State => ui.render(&state()),
        Outcome::OpenMain(page) => {
            let state = state();
            ui.set_lightweight(state.lightweight);
            ui.hide_panel();
            if let Err(err) = ui.show_main(target, page, &state) {
                notify::show(&err);
            }
        }
        Outcome::HidePanel => ui.hide_panel(),
        Outcome::StateAndHidePanel => {
            ui.render(&state());
            ui.hide_panel();
        }
        Outcome::Toast(message) => {
            ui.render(&state());
            ui.toast(view, &message);
        }
        Outcome::Quit => *control_flow = ControlFlow::Exit,
        Outcome::Lightweight(enabled) => {
            ui.set_lightweight(enabled);
            ui.render(&state());
        }
        Outcome::Detect(plan) => {
            ui.render(&state());
            jobs::detect(plan, send);
        }
        Outcome::Download(plan) => {
            ui.render(&state());
            jobs::download_werbot(plan, send);
        }
        Outcome::CheckUpdate => {
            ui.render(&state());
            jobs::check_update(send);
        }
        Outcome::DownloadUpdate { release, asset } => {
            ui.render(&state());
            jobs::download_update(release, asset, send);
        }
    }
}

fn debug_log(message: &str) {
    crate::log::warn(message);
    #[cfg(debug_assertions)]
    eprintln!("werbot-tray: {message}");
    #[cfg(not(debug_assertions))]
    let _ = message;
}
