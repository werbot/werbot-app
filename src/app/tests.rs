use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use super::*;
use crate::action::{Action, Page};
use crate::config::{self, Theme};
use crate::poll::{PollCommand, PollUpdate, ServerState, Snapshot};

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("werbot-tray-app-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn app(name: &str) -> (App, Receiver<PollCommand>, PathBuf) {
    let dir = temp(name);
    let cfg = Config {
        werbot_path: dir.join("werbot"),
        terminal: None,
        poll_seconds: 60,
        theme: Theme::System,
        lightweight: false,
        logging: true,
    };
    let (commands, rx) = channel();
    let send: Arc<dyn Fn(UserEvent) + Send + Sync> = Arc::new(|_| {});
    let app = App::new(
        dir.clone(),
        cfg,
        Cli::new(dir.join("werbot")),
        "werbot 1.1.1 (commit x)".into(),
        Tunnels::new(|_| {}),
        commands,
        send,
        None,
    );
    (app, rx, dir)
}

fn snapshot() -> Snapshot {
    Snapshot::from([("https://w.example.com".into(), ServerState::default())])
}

fn ok_update() -> PollUpdate {
    Ok((snapshot(), Vec::new()))
}

#[test]
fn poll_error_clears_loading_and_refreshing() {
    let (mut app, _, _) = app("poll-error");
    assert!(app.state().loading);

    app.dispatch(Action::Refresh).unwrap();
    assert!(app.state().refreshing);

    app.poll(Err("boom".into()));
    let state = app.state();
    assert!(!state.loading);
    assert!(!state.refreshing);
    assert_eq!(state.poll_error.as_deref(), Some("boom"));
    assert!(state.servers.is_empty());
}

#[test]
fn success_clears_poll_error() {
    let (mut app, _, _) = app("poll-success");
    app.poll(Err("boom".into()));
    app.poll(ok_update());

    let state = app.state();
    assert!(!state.loading);
    assert_eq!(state.poll_error, None);
    assert_eq!(state.servers.len(), 1);
}

#[test]
fn refresh_requests_wake() {
    let (mut app, rx, _) = app("refresh");
    assert_eq!(app.dispatch(Action::Refresh).unwrap(), Outcome::State);
    assert_eq!(
        rx.recv_timeout(Duration::from_secs(1)).unwrap(),
        PollCommand::Wake
    );
    assert!(app.state().refreshing);
}

#[test]
fn set_poll_seconds_saves_and_reschedules() {
    let (mut app, rx, dir) = app("poll-save");
    assert_eq!(
        app.dispatch(Action::SetPollSeconds { value: 120 }).unwrap(),
        Outcome::State
    );
    assert_eq!(
        rx.recv_timeout(Duration::from_secs(1)).unwrap(),
        PollCommand::SetInterval(Duration::from_secs(120))
    );
    assert_eq!(app.state().poll_seconds, 120);
    assert_eq!(
        config::load(&dir, &dir.join("werbot-tray"))
            .unwrap()
            .poll_seconds,
        120
    );
}

#[test]
fn invalid_poll_seconds_is_rejected() {
    let (mut app, _, _) = app("poll-invalid");
    assert!(app.dispatch(Action::SetPollSeconds { value: 9 }).is_err());
    assert_eq!(app.state().poll_seconds, 60);
}

#[test]
fn theme_saves() {
    let (mut app, _, dir) = app("theme-save");
    assert_eq!(
        app.dispatch(Action::SetTheme { value: Theme::Dark })
            .unwrap(),
        Outcome::State
    );
    assert_eq!(app.state().theme, Theme::Dark);
    assert_eq!(
        config::load(&dir, &dir.join("werbot-tray")).unwrap().theme,
        Theme::Dark
    );
}

#[test]
fn save_failure_keeps_old_poll() {
    let (mut app, rx, dir) = app("poll-save-failure");
    std::fs::create_dir_all(dir.join("config.json.tmp")).unwrap();

    assert_eq!(
        app.dispatch(Action::SetPollSeconds { value: 120 }).unwrap(),
        Outcome::State
    );
    assert_eq!(app.state().poll_seconds, 60);
    assert!(rx.try_recv().is_err());
}

#[test]
fn theme_save_failure_keeps_old_theme() {
    let (mut app, _, dir) = app("theme-save-failure");
    std::fs::create_dir_all(dir.join("config.json.tmp")).unwrap();

    assert_eq!(
        app.dispatch(Action::SetTheme { value: Theme::Dark })
            .unwrap(),
        Outcome::State
    );
    assert_eq!(app.state().theme, Theme::System);
}

#[test]
fn quit_returns_quit() {
    let (mut app, _, _) = app("quit");
    assert_eq!(app.dispatch(Action::Quit).unwrap(), Outcome::Quit);
}

#[test]
fn clear_logs_returns_state() {
    let (mut app, _, _) = app("clear-logs");
    assert_eq!(app.dispatch(Action::ClearLogs).unwrap(), Outcome::State);
}

#[test]
fn lightweight_setting_saves() {
    let (mut app, _, dir) = app("lightweight");
    assert!(!app.lightweight());

    assert!(app.set_lightweight(true));
    assert!(app.lightweight());
    assert!(
        config::load(&dir, &dir.join("werbot-tray"))
            .unwrap()
            .lightweight
    );

    assert!(!app.set_lightweight(false));
    assert!(!app.lightweight());
    assert!(
        !config::load(&dir, &dir.join("werbot-tray"))
            .unwrap()
            .lightweight
    );
}

#[test]
fn set_lightweight_returns_outcome() {
    let (mut app, _, _) = app("set-lightweight");
    assert_eq!(
        app.dispatch(Action::SetLightweight { enabled: true })
            .unwrap(),
        Outcome::Lightweight(true)
    );
    assert!(app.lightweight());
    assert_eq!(
        app.dispatch(Action::SetLightweight { enabled: false })
            .unwrap(),
        Outcome::Lightweight(false)
    );
    assert!(!app.lightweight());
}

#[test]
fn opening_main_leaves_lightweight() {
    let (mut app, _, dir) = app("open-main-lightweight");
    assert!(app.set_lightweight(true));

    assert_eq!(
        app.dispatch(Action::OpenMain {
            page: Page::Settings
        })
        .unwrap(),
        Outcome::OpenMain(Page::Settings)
    );
    assert!(!app.lightweight());
    assert!(
        !config::load(&dir, &dir.join("werbot-tray"))
            .unwrap()
            .lightweight
    );
}

#[test]
fn opening_main_leaves_lightweight_when_save_fails() {
    let (mut app, _, dir) = app("open-main-lightweight-failure");
    assert!(app.set_lightweight(true));
    std::fs::create_dir_all(dir.join("config.json.tmp")).unwrap();

    assert_eq!(
        app.dispatch(Action::OpenMain {
            page: Page::Settings
        })
        .unwrap(),
        Outcome::OpenMain(Page::Settings)
    );
    assert!(!app.lightweight());
}

#[test]
fn logging_setting_saves() {
    let (mut app, _, dir) = app("logging");
    assert_eq!(
        app.dispatch(Action::SetLogging { enabled: false }).unwrap(),
        Outcome::State
    );
    assert!(!app.state().logging);
    assert!(
        !config::load(&dir, &dir.join("werbot-tray"))
            .unwrap()
            .logging
    );

    assert_eq!(
        app.dispatch(Action::SetLogging { enabled: true }).unwrap(),
        Outcome::State
    );
    assert!(app.state().logging);
    assert!(
        config::load(&dir, &dir.join("werbot-tray"))
            .unwrap()
            .logging
    );
}

#[test]
fn logging_save_failure_keeps_state() {
    let (mut app, _, dir) = app("logging-failure");
    std::fs::create_dir_all(dir.join("config.json.tmp")).unwrap();

    assert_eq!(
        app.dispatch(Action::SetLogging { enabled: false }).unwrap(),
        Outcome::State
    );
    assert!(app.state().logging);
}

#[test]
fn lightweight_save_failure_keeps_state() {
    let (mut app, _, dir) = app("lightweight-failure");
    std::fs::create_dir_all(dir.join("config.json.tmp")).unwrap();

    assert!(!app.set_lightweight(true));
    assert!(!app.lightweight());
    assert!(!dir.join("config.json.tmp").is_file());
}
