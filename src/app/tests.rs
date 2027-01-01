use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use super::*;
use crate::action::{Action, Page};
use crate::config::{self, Theme};
use crate::detect::DetectPlan;
use crate::poll::{PollCommand, PollUpdate, ServerState, Snapshot};
use crate::setup::{DetectError, Detected, Phase, Setup, SetupEvent};
use crate::state::McpState;

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("werbot-tray-app-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn app(name: &str) -> (App, Receiver<PollCommand>, PathBuf) {
    let dir = temp(name);
    let setup = Setup::found(Detected {
        path: dir.join("werbot"),
        version: "werbot 1.2.0 (commit x)".into(),
    });
    build(dir, setup)
}

fn detecting(name: &str) -> (App, Receiver<PollCommand>, PathBuf) {
    build(temp(name), Setup::detecting())
}

fn build(dir: PathBuf, setup: Setup) -> (App, Receiver<PollCommand>, PathBuf) {
    build_with_terminal(dir, setup, None)
}

fn build_with_terminal(
    dir: PathBuf,
    setup: Setup,
    terminal: Option<Vec<String>>,
) -> (App, Receiver<PollCommand>, PathBuf) {
    build_with_mcp(dir, setup, terminal, false, config::DEFAULT_MCP_PORT)
}

fn build_with_mcp(
    dir: PathBuf,
    setup: Setup,
    terminal: Option<Vec<String>>,
    mcp_enabled: bool,
    mcp_port: u16,
) -> (App, Receiver<PollCommand>, PathBuf) {
    let cfg = Config {
        werbot_path: Some(dir.join("werbot")),
        terminal,
        poll_seconds: 60,
        theme: Theme::System,
        lightweight: false,
        logging: true,
        mcp_enabled,
        mcp_port,
    };
    let plan = DetectPlan {
        explicit: Some(dir.join("werbot")),
        sidecar: dir.join("werbot"),
        install_dir: dir.join("bin"),
        path_var: None,
        platform_dirs: Vec::new(),
    };
    let (commands, rx) = channel();
    let send: Arc<dyn Fn(UserEvent) + Send + Sync> = Arc::new(|_| {});
    let sessions = Sessions::new(dir.join("sessions"), |_| {});
    let app = App::new(
        dir.clone(),
        cfg,
        setup,
        plan,
        Tunnels::new(|_| {}),
        sessions,
        commands,
        send,
        None,
    );
    (app, rx, dir)
}

fn app_with_terminal(name: &str, terminal: Vec<String>) -> (App, Receiver<PollCommand>, PathBuf) {
    let dir = temp(name);
    let setup = Setup::found(Detected {
        path: dir.join("werbot"),
        version: "werbot 1.2.0 (commit x)".into(),
    });
    build_with_terminal(dir, setup, Some(terminal))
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
fn unchanged_poll_needs_no_render() {
    let (mut app, _, _) = app("poll-dirty");
    assert!(app.poll(ok_update()), "first poll clears loading");
    assert!(!app.poll(ok_update()), "identical poll changes nothing");
}

#[test]
fn changed_poll_needs_render() {
    let (mut app, _, _) = app("poll-changed");
    assert!(app.poll(ok_update()));
    assert!(
        app.poll(Ok((resource_snapshot(), Vec::new()))),
        "a new snapshot must render"
    );
}

#[test]
fn poll_error_always_needs_render() {
    let (mut app, _, _) = app("poll-error-dirty");
    assert!(app.poll(ok_update()));
    assert!(app.poll(Err("boom".into())), "errors may add log entries");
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
    assert_eq!(config::load(&dir).unwrap().poll_seconds, 120);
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
    assert_eq!(config::load(&dir).unwrap().theme, Theme::Dark);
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
fn set_terminal_persists_choice_and_default_clears_prefix() {
    let (mut app, _, dir) = app_with_terminal(
        "terminal-select",
        vec!["custom-terminal".into(), "-e".into()],
    );
    let state = app.state();
    assert_eq!(state.terminal, "custom");
    let custom = state.terminal_options.last().unwrap();
    assert_eq!(custom.id, "custom");
    assert_eq!(custom.label, "Custom: custom-terminal -e");

    assert_eq!(
        app.dispatch(Action::SetTerminal {
            value: "default".into()
        })
        .unwrap(),
        Outcome::State
    );
    assert_eq!(app.state().terminal, "default");
    assert_eq!(config::load(&dir).unwrap().terminal, None);
    assert!(
        !app.state()
            .terminal_options
            .iter()
            .any(|option| option.id == "custom")
    );
}

#[test]
fn unknown_terminal_is_ignored() {
    let (mut app, _, dir) = app_with_terminal(
        "terminal-unknown",
        vec!["custom-terminal".into(), "-e".into()],
    );
    assert_eq!(
        app.dispatch(Action::SetTerminal {
            value: "missing".into()
        })
        .unwrap(),
        Outcome::State
    );
    assert_eq!(app.state().terminal, "custom");
    assert!(!dir.join("config.json").exists());
}

#[test]
fn terminal_save_failure_keeps_old_choice() {
    let (mut app, _, dir) = app_with_terminal(
        "terminal-save-failure",
        vec!["custom-terminal".into(), "-e".into()],
    );
    config::save(&dir, &app.cfg).unwrap();
    let before = std::fs::read_to_string(dir.join("config.json")).unwrap();
    std::fs::create_dir_all(dir.join("config.json.tmp")).unwrap();
    assert_eq!(
        app.dispatch(Action::SetTerminal {
            value: "default".into()
        })
        .unwrap(),
        Outcome::State
    );
    assert_eq!(app.state().terminal, "custom");
    assert_eq!(
        std::fs::read_to_string(dir.join("config.json")).unwrap(),
        before
    );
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
    assert!(config::load(&dir).unwrap().lightweight);

    assert!(!app.set_lightweight(false));
    assert!(!app.lightweight());
    assert!(!config::load(&dir).unwrap().lightweight);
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
    assert!(!config::load(&dir).unwrap().lightweight);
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
    assert!(!config::load(&dir).unwrap().logging);

    assert_eq!(
        app.dispatch(Action::SetLogging { enabled: true }).unwrap(),
        Outcome::State
    );
    assert!(app.state().logging);
    assert!(config::load(&dir).unwrap().logging);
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

#[test]
fn add_server_opens_prefilled_cloud_form() {
    let (mut app, _, _) = app("add-server");
    assert_eq!(
        app.dispatch(Action::AddServer).unwrap(),
        Outcome::OpenMain(Page::Servers)
    );
    let auth = app.state().auth.unwrap();
    assert_eq!(auth.server, crate::login::CLOUD);
    assert_eq!(auth.phase, crate::login::Phase::Form);
    assert_eq!(auth.mode, crate::login::AuthMode::Add);
    assert_eq!(auth.org, None);
    assert!(auth.url.is_none());
}

#[test]
fn custom_server_opens_an_empty_form() {
    let (mut app, _, _) = app("add-server-custom");
    assert_eq!(
        app.dispatch(Action::AddServerCustom).unwrap(),
        Outcome::OpenMain(Page::Servers)
    );
    let auth = app.state().auth.unwrap();
    assert_eq!(auth.server, "");
    assert_eq!(auth.phase, crate::login::Phase::Form);
    assert_eq!(auth.mode, crate::login::AuthMode::Add);
}

#[test]
fn invalid_login_shows_an_error_in_the_dialog() {
    let (mut app, _, _) = app("login-invalid");
    assert_eq!(
        app.dispatch(Action::Login {
            server: "ftp://x".into(),
            org: None,
        })
        .unwrap(),
        Outcome::State
    );
    let auth = app.state().auth.unwrap();
    assert_eq!(auth.phase, crate::login::Phase::Error);
    assert!(auth.error.is_some());
    assert_eq!(auth.mode, crate::login::AuthMode::Add);
    assert_eq!(auth.org, None);
}

#[test]
fn relogin_opens_prefilled_form() {
    let (mut app, _, _) = app("relogin-form");
    assert_eq!(
        app.exec(Action::Relogin {
            server: "https://w.example.com".into(),
        }),
        Outcome::OpenMain(Page::Servers)
    );
    let auth = app.state().auth.unwrap();
    assert_eq!(auth.server, "https://w.example.com");
    assert_eq!(auth.phase, crate::login::Phase::Form);
    assert_eq!(auth.mode, crate::login::AuthMode::Relogin);
}

#[test]
fn form_submit_starts_login_with_org() {
    let (mut app, _, _) = app("login-submit");
    app.dispatch(Action::AddServer).unwrap();
    assert_eq!(
        app.dispatch(Action::Login {
            server: "https://self.example.com".into(),
            org: Some("acme".into()),
        })
        .unwrap(),
        Outcome::State
    );
    let auth = app.state().auth.unwrap();
    assert_eq!(auth.phase, crate::login::Phase::Waiting);
    assert_eq!(auth.mode, crate::login::AuthMode::Add);
    assert_eq!(auth.org.as_deref(), Some("acme"));
    assert_eq!(auth.server, "https://self.example.com");
}

#[test]
fn relogin_submit_keeps_relogin_mode() {
    let (mut app, _, _) = app("relogin-submit");
    app.auth = Some(
        crate::login::Auth::form("https://w.example.com")
            .with_mode(crate::login::AuthMode::Relogin, None),
    );
    assert_eq!(
        app.dispatch(Action::Login {
            server: "https://w.example.com".into(),
            org: Some("acme".into()),
        })
        .unwrap(),
        Outcome::State
    );
    let auth = app.state().auth.unwrap();
    assert_eq!(auth.phase, crate::login::Phase::Waiting);
    assert_eq!(auth.mode, crate::login::AuthMode::Relogin);
    assert_eq!(auth.org.as_deref(), Some("acme"));
}

#[test]
fn switch_organization_starts_a_switch_login() {
    let (mut app, _, _) = app("org-switch");
    app.orgs = Some(crate::orgs::OrgsView::loaded(
        "https://w.example.com",
        organizations(),
    ));
    app.orgs_seq = 4;
    assert_eq!(
        app.exec(Action::SwitchOrganization {
            server: "https://w.example.com".into(),
            org: "org-1".into(),
        }),
        Outcome::State
    );
    let auth = app.state().auth.unwrap();
    assert_eq!(auth.phase, crate::login::Phase::Waiting);
    assert_eq!(auth.mode, crate::login::AuthMode::Switch);
    assert_eq!(auth.server, "https://w.example.com");
    assert_eq!(auth.org.as_deref(), Some("org-1"));
    assert_eq!(auth.org_name.as_deref(), Some("Acme"));
    assert!(app.state().orgs.is_none());
    assert_eq!(app.orgs_seq, 5);
}

#[test]
fn successful_switch_reports_the_organization() {
    let (mut app, rx, _) = app("org-switch-ok");
    app.auth = Some(crate::login::Auth::switch(
        "https://w.example.com",
        "org-1",
        Some("Acme".into()),
    ));
    app.auth_seq = 9;

    assert_eq!(
        app.login_event(9, crate::login::Event::Done(Ok(()))),
        Some(Outcome::Toast("Switched to organization Acme".into()))
    );
    assert!(app.state().auth.is_none());
    assert_eq!(
        rx.recv_timeout(Duration::from_secs(1)).unwrap(),
        PollCommand::Wake
    );
}

#[test]
fn successful_switch_falls_back_to_the_org_id() {
    let (mut app, _, _) = app("org-switch-fallback");
    app.auth = Some(crate::login::Auth::switch(
        "https://w.example.com",
        "org-1",
        None,
    ));
    app.auth_seq = 10;

    assert_eq!(
        app.login_event(10, crate::login::Event::Done(Ok(()))),
        Some(Outcome::Toast("Switched to organization org-1".into()))
    );
}

#[test]
fn failed_switch_keeps_switch_mode() {
    let (mut app, _, _) = app("org-switch-fail");
    app.auth = Some(crate::login::Auth::switch(
        "https://w.example.com",
        "org-1",
        Some("Acme".into()),
    ));
    app.auth_seq = 3;

    assert_eq!(
        app.login_event(3, crate::login::Event::Done(Err("denied".into()))),
        Some(Outcome::State)
    );
    let auth = app.state().auth.unwrap();
    assert_eq!(auth.phase, crate::login::Phase::Error);
    assert_eq!(auth.mode, crate::login::AuthMode::Switch);
    assert_eq!(auth.org.as_deref(), Some("org-1"));
    assert_eq!(auth.org_name.as_deref(), Some("Acme"));
}

#[test]
fn retrying_failed_switch_keeps_the_organization_name() {
    let (mut app, _, _) = app("org-switch-retry");
    app.orgs = Some(crate::orgs::OrgsView::loaded(
        "https://w.example.com",
        organizations(),
    ));
    assert_eq!(
        app.exec(Action::SwitchOrganization {
            server: "https://w.example.com".into(),
            org: "org-1".into(),
        }),
        Outcome::State
    );
    let seq = app.auth_seq;
    assert_eq!(
        app.login_event(seq, crate::login::Event::Done(Err("denied".into()))),
        Some(Outcome::State)
    );

    assert_eq!(
        app.exec(Action::SwitchOrganization {
            server: "https://w.example.com".into(),
            org: "org-1".into(),
        }),
        Outcome::State
    );
    let auth = app.state().auth.unwrap();
    assert_eq!(auth.mode, crate::login::AuthMode::Switch);
    assert_eq!(auth.org.as_deref(), Some("org-1"));
    assert_eq!(auth.org_name.as_deref(), Some("Acme"));
}

fn organizations() -> crate::cli::Organizations {
    crate::cli::Organizations {
        organizations: vec![crate::cli::Organization {
            id: "org-1".into(),
            name: "Acme".into(),
            role: "owner".into(),
            state: "active".into(),
            current: true,
        }],
        restricted: false,
    }
}

#[test]
fn organizations_event_updates_view() {
    let (mut app, _, _) = app("orgs-loaded");
    app.orgs = Some(crate::orgs::OrgsView::loading("https://w.example.com"));
    app.orgs_seq = 3;

    assert_eq!(
        app.organizations_event(3, "https://w.example.com".into(), Ok(organizations())),
        Some(Outcome::State)
    );
    let view = app.state().orgs.unwrap();
    assert!(!view.loading);
    assert_eq!(view.server, "https://w.example.com");
    assert_eq!(
        view.organizations,
        vec![crate::orgs::OrgView {
            id: "org-1".into(),
            name: "Acme".into(),
            role: "owner".into(),
            current: true,
        }]
    );
    assert!(!view.restricted);
}

#[test]
fn organizations_event_failure_shows_error() {
    let (mut app, _, _) = app("orgs-error");
    app.orgs = Some(crate::orgs::OrgsView::loading("https://w.example.com"));
    app.orgs_seq = 2;

    assert_eq!(
        app.organizations_event(2, "https://w.example.com".into(), Err("denied".into())),
        Some(Outcome::State)
    );
    let view = app.state().orgs.unwrap();
    assert!(!view.loading);
    assert_eq!(view.error.as_deref(), Some("denied"));
    assert!(view.organizations.is_empty());
}

#[test]
fn stale_or_foreign_organizations_events_are_ignored() {
    let (mut app, _, _) = app("orgs-stale");
    app.orgs = Some(crate::orgs::OrgsView::loading("https://w.example.com"));
    app.orgs_seq = 5;

    assert_eq!(
        app.organizations_event(4, "https://w.example.com".into(), Ok(organizations())),
        None
    );
    assert_eq!(
        app.organizations_event(5, "https://other.example.com".into(), Ok(organizations())),
        None
    );
    assert!(app.state().orgs.unwrap().loading);
}

#[test]
fn open_organizations_shows_loading_and_closes_login() {
    let (mut app, _, _) = app("orgs-open");
    app.auth = Some(crate::login::Auth::waiting("https://w.example.com".into()));
    app.auth_seq = 2;
    let before = app.orgs_seq;

    assert_eq!(
        app.exec(Action::OpenOrganizations {
            server: "https://w.example.com".into(),
        }),
        Outcome::State
    );
    let view = app.state().orgs.unwrap();
    assert_eq!(view.server, "https://w.example.com");
    assert!(view.loading);
    assert!(view.organizations.is_empty());
    assert!(app.auth.is_none());
    assert!(app.orgs_seq > before);
}

#[test]
fn close_organizations_clears_view() {
    let (mut app, _, _) = app("orgs-close");
    app.orgs = Some(crate::orgs::OrgsView::loading("https://w.example.com"));
    app.orgs_seq = 1;

    assert_eq!(app.exec(Action::CloseOrganizations), Outcome::State);
    assert!(app.state().orgs.is_none());
    assert!(app.orgs_seq > 1);
}

#[test]
fn cancel_login_clears_the_dialog() {
    let (mut app, _, _) = app("cancel-login");
    app.dispatch(Action::AddServer).unwrap();
    assert_eq!(app.dispatch(Action::CancelLogin).unwrap(), Outcome::State);
    assert!(app.state().auth.is_none());
}

#[test]
fn login_events_update_the_dialog() {
    let (mut app, _, _) = app("login-url");
    app.auth = Some(crate::login::Auth::waiting(
        "https://self.example.com".into(),
    ));
    app.auth_seq = 4;

    assert_eq!(
        app.login_event(4, crate::login::Event::Url("https://id.example.com".into())),
        Some(Outcome::State)
    );
    assert_eq!(
        app.state().auth.unwrap().url.as_deref(),
        Some("https://id.example.com")
    );
}

#[test]
fn stale_login_events_are_ignored() {
    let (mut app, _, _) = app("login-stale");
    app.auth = Some(crate::login::Auth::waiting(
        "https://self.example.com".into(),
    ));
    app.auth_seq = 5;

    assert_eq!(app.login_event(4, crate::login::Event::Done(Ok(()))), None);
    assert!(app.state().auth.is_some());
}

#[test]
fn successful_login_refreshes() {
    let (mut app, rx, _) = app("login-success");
    app.auth = Some(crate::login::Auth::waiting(
        "https://self.example.com".into(),
    ));
    app.auth_seq = 7;

    assert_eq!(
        app.login_event(7, crate::login::Event::Done(Ok(()))),
        Some(Outcome::Toast(
            "Signed in to https://self.example.com".into()
        ))
    );
    assert!(app.state().auth.is_none());
    assert_eq!(
        rx.recv_timeout(Duration::from_secs(1)).unwrap(),
        PollCommand::Wake
    );
}

#[test]
fn failed_login_keeps_the_dialog() {
    let (mut app, _, _) = app("login-failed");
    app.auth = Some(crate::login::Auth::waiting(
        "https://self.example.com".into(),
    ));
    app.auth_seq = 3;

    assert_eq!(
        app.login_event(3, crate::login::Event::Done(Err("denied".into()))),
        Some(Outcome::State)
    );
    let auth = app.state().auth.unwrap();
    assert_eq!(auth.phase, crate::login::Phase::Error);
    assert_eq!(auth.error.as_deref(), Some("denied"));
}

#[test]
fn refresh_while_detecting_does_not_start_detection_again() {
    let (mut app, rx, _) = detecting("refresh-detecting");

    assert_eq!(app.dispatch(Action::Refresh).unwrap(), Outcome::State);
    assert_eq!(app.state().werbot.state, Phase::Detecting);
    assert!(!app.state().refreshing);
    assert!(rx.try_recv().is_err());
}

#[test]
fn refresh_after_a_failure_retries_detection() {
    let (mut app, _, dir) = detecting("refresh-retry");
    app.setup_event(SetupEvent::Detected(Err(DetectError::NotFound)));

    match app.dispatch(Action::Refresh).unwrap() {
        Outcome::Detect(plan) => assert_eq!(plan.explicit, Some(dir.join("werbot"))),
        other => panic!("unexpected outcome: {other:?}"),
    }
    assert_eq!(app.state().werbot.state, Phase::Detecting);
    assert_eq!(app.dispatch(Action::Refresh).unwrap(), Outcome::State);
}

#[test]
fn not_found_enters_missing_without_a_poll() {
    let (mut app, rx, _) = detecting("missing");

    assert!(!app.setup_event(SetupEvent::Detected(Err(DetectError::NotFound))));

    assert!(!app.ready());
    assert_eq!(app.state().werbot.state, Phase::Missing);
    assert!(app.cli().is_none());
    assert!(rx.try_recv().is_err());
}

#[test]
fn detected_cli_makes_the_app_ready() {
    let (mut app, _, dir) = detecting("found");
    let found = Detected {
        path: dir.join("werbot"),
        version: "werbot 1.2.0 (commit x)".into(),
    };

    assert!(app.setup_event(SetupEvent::Detected(Ok(found.clone()))));

    assert!(app.ready());
    let view = app.state().werbot;
    assert_eq!(view.state, Phase::Ready);
    assert_eq!(view.path, Some(found.path.display().to_string()));
    assert_eq!(view.version, Some(found.version));
    assert_eq!(app.cli().unwrap().path(), dir.join("werbot"));
}

#[test]
fn wake_poll_waits_until_ready() {
    let (mut app, rx, dir) = detecting("wake");

    app.wake_poll();
    assert!(rx.try_recv().is_err());

    app.setup_event(SetupEvent::Detected(Ok(Detected {
        path: dir.join("werbot"),
        version: "werbot 1.2.0 (commit x)".into(),
    })));
    app.wake_poll();
    assert_eq!(
        rx.recv_timeout(Duration::from_secs(1)).unwrap(),
        PollCommand::Wake
    );
}

#[test]
fn cli_actions_are_blocked_until_ready() {
    let (mut app, _, _) = detecting("cli-actions");
    let actions = [
        Action::OpenTerminal {
            server: "https://w.example.com".into(),
            resource: "db".into(),
        },
        Action::RequestAccess {
            server: "https://w.example.com".into(),
            resource: "db".into(),
        },
        Action::Connect {
            server: "https://w.example.com".into(),
            resource: "db".into(),
        },
        Action::Relogin {
            server: "https://w.example.com".into(),
        },
        Action::Logout {
            server: "https://w.example.com".into(),
        },
        Action::Login {
            server: "https://w.example.com".into(),
            org: None,
        },
        Action::SwitchOrganization {
            server: "https://w.example.com".into(),
            org: "org-1".into(),
        },
        Action::OpenOrganizations {
            server: "https://w.example.com".into(),
        },
    ];

    for action in actions {
        assert_eq!(app.exec(action), Outcome::State);
    }
    assert!(app.state().tunnels.is_empty());
    assert!(app.state().sessions.is_empty());
    assert!(app.state().auth.is_none());
}

#[test]
fn failed_terminal_launch_does_not_track_a_session() {
    let (mut app, _, dir) = app_with_terminal(
        "session-launch-failed",
        vec!["/nonexistent/werbot-tray-terminal".into()],
    );

    assert_eq!(
        app.exec(Action::OpenTerminal {
            server: "https://w.example.com".into(),
            resource: "web".into(),
        }),
        Outcome::StateAndHidePanel
    );
    assert!(app.state().sessions.is_empty());
    let leftovers = std::fs::read_dir(dir.join("sessions"))
        .map(|entries| entries.count())
        .unwrap_or(0);
    assert_eq!(leftovers, 0, "failed launch left session files behind");
}

fn resource_snapshot() -> Snapshot {
    let resource =
        |name: &str, kinds: &[&str], access: &str, requestable: bool| crate::cli::Resource {
            name: name.into(),
            kinds: kinds.iter().map(|kind| kind.to_string()).collect(),
            access: access.into(),
            requestable,
            resource_type: None,
            gateway: None,
        };
    let typed = |name: &str, kind: &str| crate::cli::Resource {
        name: name.into(),
        kinds: vec![],
        access: "yes".into(),
        requestable: false,
        resource_type: Some(kind.into()),
        gateway: None,
    };
    let state = ServerState {
        login: "alice".into(),
        organization: None,
        token_expires: None,
        certificate_expires: None,
        expired: false,
        error: None,
        resources: vec![
            resource("web", &["terminal", "stream"], "yes", false),
            resource("api", &[], "request", true),
            typed("portal", "site"),
            typed("cluster", "kubernetes"),
            typed("console", "gcp_console"),
        ],
        to_approve: vec![],
    };
    Snapshot::from([("https://w.example.com".into(), state)])
}

#[cfg(unix)]
fn ready_with_sessions(name: &str) -> (App, Receiver<PollCommand>, PathBuf) {
    let (mut app, rx, dir) = app_with_terminal(name, vec!["/usr/bin/true".into()]);
    app.poll(Ok((resource_snapshot(), Vec::new())));
    (app, rx, dir)
}

#[cfg(unix)]
#[test]
fn open_and_request_track_sessions_and_stop_closes_one() {
    let (mut app, _, _) = ready_with_sessions("sessions-open");

    assert_eq!(
        app.dispatch(Action::OpenTerminal {
            server: "https://w.example.com".into(),
            resource: "web".into(),
        })
        .unwrap(),
        Outcome::StateAndHidePanel
    );
    let state = app.state();
    assert_eq!(state.sessions.len(), 1);
    let first_id = state.sessions[0].id;
    assert_eq!(state.sessions[0].server, "https://w.example.com");
    assert_eq!(state.sessions[0].resource, "web");
    assert_eq!(state.sessions[0].action, "open");
    assert!(state.sessions[0].started_at > 0);

    assert_eq!(
        app.dispatch(Action::RequestAccess {
            server: "https://w.example.com".into(),
            resource: "api".into(),
        })
        .unwrap(),
        Outcome::StateAndHidePanel
    );
    let state = app.state();
    assert_eq!(state.sessions.len(), 2);
    assert_eq!(state.sessions[1].resource, "api");
    assert_eq!(state.sessions[1].action, "request");

    assert_eq!(
        app.dispatch(Action::StopSession { id: first_id }).unwrap(),
        Outcome::State
    );
    let state = app.state();
    assert_eq!(state.sessions.len(), 1);
    assert_ne!(state.sessions[0].id, first_id);
}

#[cfg(unix)]
#[test]
fn session_event_removes_the_row() {
    let (mut app, _, _) = ready_with_sessions("sessions-ended");
    app.dispatch(Action::OpenTerminal {
        server: "https://w.example.com".into(),
        resource: "web".into(),
    })
    .unwrap();
    let id = app.state().sessions[0].id;

    app.session(SessionEvent::Ended { id: id + 50 });
    assert_eq!(app.state().sessions.len(), 1);
    app.session(SessionEvent::Ended { id });
    assert!(app.state().sessions.is_empty());
}

#[cfg(unix)]
#[test]
fn quitting_keeps_sessions_running() {
    let (mut app, _, _) = ready_with_sessions("sessions-quit");
    app.dispatch(Action::OpenTerminal {
        server: "https://w.example.com".into(),
        resource: "web".into(),
    })
    .unwrap();

    assert_eq!(app.dispatch(Action::Quit).unwrap(), Outcome::Quit);
    assert_eq!(app.state().sessions.len(), 1);
}

#[test]
fn failed_terminal_launch_records_error_history() {
    let (mut app, _, _) = app_with_terminal(
        "history-session-error",
        vec!["/nonexistent/werbot-tray-terminal".into()],
    );

    app.exec(Action::OpenTerminal {
        server: "https://w.example.com".into(),
        resource: "web".into(),
    });

    let history = app.state().history;
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].server, "https://w.example.com");
    assert_eq!(history[0].resource, "web");
    assert_eq!(history[0].action, "open");
    assert_eq!(history[0].status, "error");
    assert!(history[0].started_at > 0);
    assert!(history[0].ended_at >= history[0].started_at);
}

#[test]
fn failed_tunnel_start_records_error_history() {
    let (mut app, _, _) = app("history-tunnel-error");

    app.exec(Action::Connect {
        server: "https://w.example.com".into(),
        resource: "web".into(),
    });

    let history = app.state().history;
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].server, "https://w.example.com");
    assert_eq!(history[0].resource, "web");
    assert_eq!(history[0].action, "tunnel");
    assert_eq!(history[0].status, "error");
    assert!(history[0].ended_at >= history[0].started_at);
}

#[cfg(unix)]
#[test]
fn session_stop_and_end_record_history_once() {
    let (mut app, _, _) = ready_with_sessions("history-sessions");
    app.dispatch(Action::OpenTerminal {
        server: "https://w.example.com".into(),
        resource: "web".into(),
    })
    .unwrap();
    app.dispatch(Action::RequestAccess {
        server: "https://w.example.com".into(),
        resource: "api".into(),
    })
    .unwrap();
    let state = app.state();
    let open_id = state.sessions[0].id;
    let request_id = state.sessions[1].id;
    assert!(state.history.is_empty(), "active runs are not recorded yet");

    app.dispatch(Action::StopSession { id: open_id }).unwrap();
    let state = app.state();
    assert_eq!(state.history.len(), 1);
    assert_eq!(state.history[0].resource, "web");
    assert_eq!(state.history[0].action, "open");
    assert_eq!(state.history[0].status, "stopped");
    assert_eq!(state.sessions.len(), 1);

    app.exec(Action::StopSession { id: open_id });
    app.session(SessionEvent::Ended { id: open_id });
    assert_eq!(app.state().history.len(), 1, "stop is recorded once");

    app.session(SessionEvent::Ended { id: request_id });
    app.session(SessionEvent::Ended { id: request_id });
    let state = app.state();
    assert_eq!(state.history.len(), 2);
    assert_eq!(state.history[0].resource, "api");
    assert_eq!(state.history[0].action, "request");
    assert_eq!(state.history[0].status, "completed");
    assert_eq!(state.history[1].action, "open");
    assert_eq!(state.history[1].status, "stopped");
}

#[cfg(unix)]
fn ready_with_werbot(name: &str, body: &str) -> (App, Receiver<PollCommand>, PathBuf) {
    use std::os::unix::fs::PermissionsExt;

    let (mut app, rx, dir) = app_with_terminal(name, vec!["/usr/bin/true".into()]);
    let path = dir.join("werbot");
    std::fs::write(&path, body).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    app.poll(Ok((resource_snapshot(), Vec::new())));
    (app, rx, dir)
}

#[cfg(unix)]
const TUNNEL_STAYS: &str = "#!/bin/sh\ntrap 'exit 0' INT\nwhile true; do sleep 0.1; done\n";

#[cfg(unix)]
#[test]
fn tunnel_stop_records_stopped_history_once() {
    let (mut app, _, _) = ready_with_werbot("history-tunnel-stop", TUNNEL_STAYS);
    app.dispatch(Action::Connect {
        server: "https://w.example.com".into(),
        resource: "web".into(),
    })
    .unwrap();
    let state = app.state();
    assert_eq!(state.tunnels.len(), 1);
    assert!(state.history.is_empty(), "active runs are not recorded yet");
    let id = state.tunnels[0].id;

    app.dispatch(Action::StopTunnel { id }).unwrap();
    let state = app.state();
    assert_eq!(state.history.len(), 1);
    assert_eq!(state.history[0].resource, "web");
    assert_eq!(state.history[0].action, "tunnel");
    assert_eq!(state.history[0].status, "stopped");

    app.tunnel(TunnelEvent::Closed {
        id,
        last_stderr: String::new(),
    });
    assert_eq!(app.state().history.len(), 1, "stop is recorded once");
    assert!(app.state().tunnels.is_empty());
}

#[cfg(unix)]
#[test]
fn kube_login_starts_a_session_and_records_kube_history() {
    let (mut app, _, _) = ready_with_sessions("kube-login");
    assert_eq!(
        app.dispatch(Action::KubeLogin {
            server: "https://w.example.com".into(),
            resource: "cluster".into(),
        })
        .unwrap(),
        Outcome::StateAndHidePanel
    );
    let state = app.state();
    assert_eq!(state.sessions.len(), 1);
    assert_eq!(state.sessions[0].action, "kube_login");
    assert_eq!(state.sessions[0].resource, "cluster");
    assert!(state.history.is_empty());
    let id = state.sessions[0].id;

    app.session(SessionEvent::Ended { id });
    let state = app.state();
    assert_eq!(state.history.len(), 1);
    assert_eq!(state.history[0].resource, "cluster");
    assert_eq!(state.history[0].action, "kube");
    assert_eq!(state.history[0].status, "completed");
}

#[cfg(unix)]
#[test]
fn open_web_console_shows_a_toast_without_history() {
    let (mut app, _, _) = ready_with_sessions("open-web-console");
    assert_eq!(
        app.dispatch(Action::OpenWeb {
            server: "https://w.example.com".into(),
            resource: "console".into(),
        })
        .unwrap(),
        Outcome::Toast("Cloud consoles open only in the web interface".into())
    );
    assert!(app.state().history.is_empty());
}

#[cfg(unix)]
#[test]
fn tunnel_ready_event_stores_protocol_and_command() {
    let (mut app, _, _) = ready_with_werbot("tunnel-ready-command", TUNNEL_STAYS);
    app.dispatch(Action::Connect {
        server: "https://w.example.com".into(),
        resource: "web".into(),
    })
    .unwrap();
    let id = app.state().tunnels[0].id;
    let command = "curl -H \"X-Werbot-Session: x\" http://127.0.0.1:46100";

    app.tunnel(TunnelEvent::Ready {
        id,
        addr: "http://127.0.0.1:46100".into(),
        protocol: crate::tunnels::Protocol::Http,
        command: Some(command.into()),
    });
    let state = app.state();
    assert_eq!(
        state.tunnels[0].addr.as_deref(),
        Some("http://127.0.0.1:46100")
    );
    assert_eq!(state.tunnels[0].protocol, "http");
    assert_eq!(state.tunnels[0].command.as_deref(), Some(command));
}

#[cfg(unix)]
#[test]
fn unexpected_tunnel_close_records_error() {
    let (mut app, _, _) = ready_with_werbot("history-tunnel-close", "#!/bin/sh\nexit 1\n");
    app.dispatch(Action::Connect {
        server: "https://w.example.com".into(),
        resource: "web".into(),
    })
    .unwrap();
    let id = app.state().tunnels[0].id;

    app.tunnel(TunnelEvent::Closed {
        id,
        last_stderr: "boom".into(),
    });
    let state = app.state();
    assert_eq!(state.history.len(), 1);
    assert_eq!(state.history[0].action, "tunnel");
    assert_eq!(state.history[0].status, "error");
    assert!(state.tunnels.is_empty());
}

#[cfg(unix)]
#[test]
fn quit_records_active_session_and_tunnel_as_stopped() {
    let (mut app, _, _) = ready_with_werbot("history-quit", TUNNEL_STAYS);
    app.dispatch(Action::OpenTerminal {
        server: "https://w.example.com".into(),
        resource: "web".into(),
    })
    .unwrap();
    app.dispatch(Action::Connect {
        server: "https://w.example.com".into(),
        resource: "web".into(),
    })
    .unwrap();
    assert!(app.state().history.is_empty());

    assert_eq!(app.dispatch(Action::Quit).unwrap(), Outcome::Quit);
    let state = app.state();
    assert_eq!(state.history.len(), 2);
    assert!(state.history.iter().all(|entry| entry.status == "stopped"));
    assert!(state.history.iter().any(|entry| entry.action == "open"));
    assert!(state.history.iter().any(|entry| entry.action == "tunnel"));
    assert_eq!(state.sessions.len(), 1, "sessions stay open on quit");
}

#[test]
fn history_survives_restart() {
    let terminal = vec!["/nonexistent/werbot-tray-terminal".to_string()];
    let (mut app, _, dir) = app_with_terminal("history-restart", terminal.clone());
    app.exec(Action::OpenTerminal {
        server: "https://w.example.com".into(),
        resource: "web".into(),
    });
    let before = app.state().history;
    assert_eq!(before.len(), 1);
    assert!(dir.join("history.json").exists());

    let setup = Setup::found(Detected {
        path: dir.join("werbot"),
        version: "werbot 1.2.0 (commit x)".into(),
    });
    let (reopened, _, _) = build_with_terminal(dir, setup, Some(terminal));
    assert_eq!(reopened.state().history, before);
}

#[test]
fn clear_history_empties_state_and_file() {
    let terminal = vec!["/nonexistent/werbot-tray-terminal".to_string()];
    let (mut app, _, dir) = app_with_terminal("history-clear", terminal);
    app.exec(Action::OpenTerminal {
        server: "https://w.example.com".into(),
        resource: "web".into(),
    });
    assert_eq!(app.state().history.len(), 1);

    assert_eq!(app.dispatch(Action::ClearHistory).unwrap(), Outcome::State);
    assert!(app.state().history.is_empty());
    assert_eq!(
        std::fs::read_to_string(dir.join("history.json")).unwrap(),
        "[]"
    );

    let setup = Setup::found(Detected {
        path: dir.join("werbot"),
        version: "werbot 1.2.0 (commit x)".into(),
    });
    let (reopened, _, _) = build(dir, setup);
    assert!(reopened.state().history.is_empty());
}

#[test]
fn poll_is_ignored_until_ready() {
    let (mut app, _, _) = detecting("poll-ignored");

    app.poll(ok_update());

    let state = app.state();
    assert!(state.servers.is_empty());
    assert!(state.loading);
}

fn missing(name: &str) -> (App, Receiver<PollCommand>, PathBuf) {
    let (mut app, rx, dir) = detecting(name);
    assert!(!app.setup_event(SetupEvent::Detected(Err(DetectError::NotFound))));
    (app, rx, dir)
}

fn downloaded(dir: &Path) -> Detected {
    Detected {
        path: dir.join("bin").join(if cfg!(windows) {
            "werbot.exe"
        } else {
            "werbot"
        }),
        version: "werbot 1.2.0 (commit x)".into(),
    }
}

#[test]
fn downloading_from_missing_returns_a_plan_and_enters_downloading() {
    let (mut app, _, dir) = missing("download-plan");

    match app.dispatch(Action::DownloadWerbot).unwrap() {
        Outcome::Download(plan) => {
            assert_eq!(plan.install_dir, dir.join("bin"));
            assert_eq!(plan.temp_dir, dir.join("tmp"));
            assert_eq!(plan.target, crate::release::host_target().unwrap());
        }
        other => panic!("unexpected outcome: {other:?}"),
    }
    assert_eq!(app.state().werbot.state, Phase::Downloading);
    assert!(!app.ready());
    assert!(app.cli().is_none());
}

#[test]
fn a_second_download_is_ignored() {
    let (mut app, _, _) = missing("download-second");
    assert!(matches!(
        app.dispatch(Action::DownloadWerbot).unwrap(),
        Outcome::Download(_)
    ));

    assert_eq!(
        app.dispatch(Action::DownloadWerbot).unwrap(),
        Outcome::State
    );
    assert_eq!(app.state().werbot.state, Phase::Downloading);
}

#[test]
fn download_while_detecting_is_ignored() {
    let (mut app, _, _) = detecting("download-detecting");

    assert_eq!(
        app.dispatch(Action::DownloadWerbot).unwrap(),
        Outcome::State
    );
    assert_eq!(app.state().werbot.state, Phase::Detecting);
}

#[test]
fn download_while_ready_is_ignored() {
    let (mut app, _, _) = app("download-ready");

    assert_eq!(
        app.dispatch(Action::DownloadWerbot).unwrap(),
        Outcome::State
    );
    assert!(app.ready());
}

#[test]
fn a_download_plan_failure_restores_the_previous_phase() {
    let (mut app, _, _) = missing("download-plan-failure");
    app.download = Err("unsupported architecture".into());

    assert_eq!(
        app.dispatch(Action::DownloadWerbot).unwrap(),
        Outcome::State
    );

    let view = app.state().werbot;
    assert_eq!(view.state, Phase::Missing);
    assert_eq!(view.message.as_deref(), Some("unsupported architecture"));
}

#[test]
fn refresh_during_a_download_is_ignored() {
    let (mut app, rx, _) = missing("download-refresh");
    assert!(matches!(
        app.dispatch(Action::DownloadWerbot).unwrap(),
        Outcome::Download(_)
    ));

    assert_eq!(app.dispatch(Action::Refresh).unwrap(), Outcome::State);
    assert_eq!(app.state().werbot.state, Phase::Downloading);
    assert!(rx.try_recv().is_err());
}

#[test]
fn a_downloaded_binary_becomes_ready_and_saves_the_path() {
    let (mut app, _, dir) = missing("downloaded-ok");
    assert!(matches!(
        app.dispatch(Action::DownloadWerbot).unwrap(),
        Outcome::Download(_)
    ));
    let found = downloaded(&dir);

    assert!(app.setup_event(SetupEvent::Downloaded(Ok(found.clone()))));

    assert!(app.ready());
    let view = app.state().werbot;
    assert_eq!(view.state, Phase::Ready);
    assert_eq!(view.path, Some(found.path.display().to_string()));
    assert_eq!(view.version, Some(found.version.clone()));
    assert_eq!(app.cli().unwrap().path(), found.path);
    assert_eq!(
        config::load(&dir).unwrap().werbot_path,
        Some(found.path.clone())
    );
}

#[test]
fn a_failed_config_save_keeps_the_downloaded_state_ready() {
    let (mut app, _, dir) = missing("downloaded-save-failure");
    assert!(matches!(
        app.dispatch(Action::DownloadWerbot).unwrap(),
        Outcome::Download(_)
    ));
    std::fs::create_dir_all(dir.join("config.json.tmp")).unwrap();
    let found = downloaded(&dir);

    assert!(app.setup_event(SetupEvent::Downloaded(Ok(found))));

    assert!(app.ready());
    assert_eq!(app.state().werbot.state, Phase::Ready);
}

#[test]
fn a_download_error_restores_every_previous_phase() {
    let cases = [
        (DetectError::NotFound, Phase::Missing),
        (
            DetectError::Old {
                path: PathBuf::from("/x/werbot"),
                version: "werbot 1.1.0 (commit x)".into(),
            },
            Phase::Old,
        ),
        (
            DetectError::Failed {
                path: PathBuf::from("/x/werbot"),
                message: "boom".into(),
            },
            Phase::Error,
        ),
    ];
    for (index, (error, phase)) in cases.into_iter().enumerate() {
        let name = format!("downloaded-error-{index}");
        let (mut app, _, _) = detecting(&name);
        app.setup_event(SetupEvent::Detected(Err(error)));
        assert!(matches!(
            app.dispatch(Action::DownloadWerbot).unwrap(),
            Outcome::Download(_)
        ));

        assert!(!app.setup_event(SetupEvent::Downloaded(Err("network down".into()))));

        let view = app.state().werbot;
        assert_eq!(view.state, phase);
        assert_eq!(view.message.as_deref(), Some("network down"));
        assert!(!app.ready());
    }
}

#[test]
fn a_detection_during_a_download_is_ignored() {
    let (mut app, _, dir) = missing("download-late-detection");
    assert!(matches!(
        app.dispatch(Action::DownloadWerbot).unwrap(),
        Outcome::Download(_)
    ));

    assert!(!app.setup_event(SetupEvent::Detected(Ok(downloaded(&dir)))));
    assert_eq!(app.state().werbot.state, Phase::Downloading);

    assert!(app.setup_event(SetupEvent::Downloaded(Ok(downloaded(&dir)))));
    assert!(app.ready());
}

#[test]
fn update_check_starts_once() {
    let (mut app, _, _) = app("update-start");
    assert!(app.start_update_check(true));
    assert_eq!(
        app.state().app_update.state,
        crate::update::UpdatePhase::Checking
    );
    assert!(!app.start_update_check(true));
}

#[test]
fn update_action_returns_check_outcome_once() {
    let (mut app, _, _) = app("update-action");
    assert_eq!(
        app.dispatch(Action::CheckAppUpdate).unwrap(),
        Outcome::CheckUpdate
    );
    assert_eq!(
        app.dispatch(Action::CheckAppUpdate).unwrap(),
        Outcome::State
    );
}

fn update_release() -> (crate::release::Release, crate::release::Asset) {
    let asset = crate::release::Asset {
        name: "werbot-tray_0.2.0_macos_universal.zip".into(),
        url: "https://example.invalid/werbot-tray_0.2.0_macos_universal.zip".into(),
    };
    (
        crate::release::Release {
            tag: "v0.2.0".into(),
            assets: vec![asset.clone()],
        },
        asset,
    )
}

fn make_available(app: &mut App) {
    assert!(app.start_update_check(false));
    let (release, asset) = update_release();
    app.update_event(crate::update::UpdateEvent::Checked(Ok(
        crate::update::CheckOutcome::Newer { release, asset },
    )));
}

#[test]
fn update_newer_event_becomes_available() {
    let (mut app, _, _) = app("update-newer");
    make_available(&mut app);
    let view = app.state().app_update;
    assert_eq!(view.state, crate::update::UpdatePhase::Available);
    assert_eq!(view.version.as_deref(), Some("0.2.0"));
}

#[test]
fn update_automatic_failure_stays_idle() {
    let (mut app, _, _) = app("update-silent");
    assert!(app.start_update_check(false));
    app.update_event(crate::update::UpdateEvent::Checked(Err("offline".into())));
    let view = app.state().app_update;
    assert_eq!(view.state, crate::update::UpdatePhase::Idle);
    assert_eq!(view.message, None);
}

#[test]
fn update_download_starts_only_with_a_pinned_pair() {
    let (mut app, _, _) = app("update-download-start");
    assert_eq!(app.start_update_download(), None);
    make_available(&mut app);
    let (release, asset) = update_release();

    assert_eq!(app.start_update_download(), Some((release, asset)));
    assert_eq!(
        app.state().app_update.state,
        crate::update::UpdatePhase::Downloading
    );
    assert_eq!(app.start_update_download(), None);
}

#[test]
fn update_download_action_returns_the_pinned_pair() {
    let (mut app, _, _) = app("update-download-action");
    assert_eq!(
        app.dispatch(Action::DownloadAppUpdate).unwrap(),
        Outcome::State
    );
    make_available(&mut app);
    let (release, asset) = update_release();
    assert_eq!(
        app.dispatch(Action::DownloadAppUpdate).unwrap(),
        Outcome::DownloadUpdate { release, asset }
    );
    assert_eq!(
        app.dispatch(Action::DownloadAppUpdate).unwrap(),
        Outcome::State
    );
}

#[test]
fn update_downloaded_event_becomes_ready() {
    let (mut app, _, _) = app("update-ready");
    make_available(&mut app);
    assert!(app.start_update_download().is_some());
    let saved = crate::update::install::Saved {
        version: "0.2.0".into(),
        path: PathBuf::from("downloads").join("werbot-tray_0.2.0_macos_universal.zip"),
        handoff: crate::update::install::Handoff::Reveal,
    };
    let message = crate::update::install::ready_message(&saved);
    app.update_event(crate::update::UpdateEvent::Downloaded(Ok(
        crate::update::install::DownloadOutcome {
            saved,
            launch_error: None,
        },
    )));

    let view = app.state().app_update;
    assert_eq!(view.state, crate::update::UpdatePhase::Ready);
    assert_eq!(view.version.as_deref(), Some("0.2.0"));
    assert_eq!(view.message.as_deref(), Some(message.as_str()));
}

#[test]
fn update_download_failure_moves_to_error_with_the_version() {
    let (mut app, _, _) = app("update-download-error");
    make_available(&mut app);
    assert!(app.start_update_download().is_some());
    app.update_event(crate::update::UpdateEvent::Downloaded(Err(
        "checksum mismatch".into(),
    )));

    let view = app.state().app_update;
    assert_eq!(view.state, crate::update::UpdatePhase::Error);
    assert_eq!(view.version.as_deref(), Some("0.2.0"));
    assert_eq!(view.message.as_deref(), Some("checksum mismatch"));
}

fn app_mcp(name: &str, enabled: bool, port: u16) -> (App, Receiver<PollCommand>, PathBuf) {
    let dir = temp(name);
    let setup = Setup::found(Detected {
        path: dir.join("werbot"),
        version: "werbot 1.2.0 (commit x)".into(),
    });
    build_with_mcp(dir, setup, None, enabled, port)
}

fn free_port() -> u16 {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    port
}

fn distinct_ports() -> (u16, u16) {
    loop {
        let first = free_port();
        let second = free_port();
        if first != second {
            return (first, second);
        }
    }
}

fn http_status(url: &str, method: &str) -> String {
    let rest = url.strip_prefix("http://").unwrap();
    let (addr, path) = rest
        .split_once('/')
        .map(|(addr, path)| (addr, format!("/{path}")))
        .unwrap();
    let mut stream = TcpStream::connect(addr).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    write!(
        stream,
        "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    stream.flush().unwrap();
    let mut output = String::new();
    stream.read_to_string(&mut output).unwrap();
    output
}

#[test]
fn mcp_url_uses_loopback_and_port() {
    assert_eq!(crate::mcp::url(43188), "http://127.0.0.1:43188/mcp");
}

#[test]
fn mcp_toggle_persists_and_serves_endpoint() {
    let port = free_port();
    let (mut app, _, dir) = app_mcp("mcp-toggle", false, port);
    let initial = app.state().mcp;
    assert!(!initial.enabled);
    assert_eq!(initial.state, McpState::Off);
    assert_eq!(initial.port, port);
    assert_eq!(initial.url, crate::mcp::url(port));

    assert_eq!(
        app.dispatch(Action::SetMcpEnabled { enabled: true })
            .unwrap(),
        Outcome::State
    );
    let mcp = app.state().mcp;
    assert!(mcp.enabled);
    assert_eq!(mcp.state, McpState::Running);
    assert_eq!(mcp.error, None);
    assert!(config::load(&dir).unwrap().mcp_enabled);
    let raw = http_status(&mcp.url, "GET");
    assert!(raw.starts_with("HTTP/1.1 405 "), "{raw}");
}

#[test]
fn mcp_toggle_off_releases_port() {
    let port = free_port();
    let (mut app, _, dir) = app_mcp("mcp-off", true, port);
    assert_eq!(app.state().mcp.state, McpState::Running);

    assert_eq!(
        app.dispatch(Action::SetMcpEnabled { enabled: false })
            .unwrap(),
        Outcome::State
    );
    let mcp = app.state().mcp;
    assert!(!mcp.enabled);
    assert_eq!(mcp.state, McpState::Off);
    assert!(!config::load(&dir).unwrap().mcp_enabled);
    let listener = TcpListener::bind(("127.0.0.1", port)).unwrap();
    drop(listener);
}

#[test]
fn mcp_port_change_restarts() {
    let (first, second) = distinct_ports();
    let (mut app, _, dir) = app_mcp("mcp-port", true, first);
    assert_eq!(app.state().mcp.state, McpState::Running);

    assert_eq!(
        app.dispatch(Action::SetMcpPort { value: second }).unwrap(),
        Outcome::State
    );
    let mcp = app.state().mcp;
    assert_eq!(mcp.port, second);
    assert_eq!(mcp.url, crate::mcp::url(second));
    assert_eq!(mcp.state, McpState::Running);
    assert_eq!(config::load(&dir).unwrap().mcp_port, second);
    let raw = http_status(&mcp.url, "GET");
    assert!(raw.starts_with("HTTP/1.1 405 "), "{raw}");
    let listener = TcpListener::bind(("127.0.0.1", first)).unwrap();
    drop(listener);
}

#[test]
fn mcp_invalid_port_is_rejected() {
    let (mut app, _, dir) = app("mcp-invalid");
    let err = app
        .dispatch(Action::SetMcpPort { value: 1023 })
        .unwrap_err();
    assert_eq!(err.to_string(), "mcp port must be between 1024 and 65535");
    assert_eq!(app.state().mcp.port, config::DEFAULT_MCP_PORT);
    assert!(!dir.join("config.json").exists());
}

#[test]
fn mcp_save_failure_keeps_state() {
    let port = free_port();
    let (mut app, _, dir) = app_mcp("mcp-save-failure", true, port);
    assert_eq!(app.state().mcp.state, McpState::Running);
    std::fs::create_dir_all(dir.join("config.json.tmp")).unwrap();

    assert_eq!(
        app.dispatch(Action::SetMcpEnabled { enabled: false })
            .unwrap(),
        Outcome::State
    );
    let mcp = app.state().mcp;
    assert!(mcp.enabled);
    assert_eq!(mcp.state, McpState::Running);

    let other = free_port();
    assert_eq!(
        app.dispatch(Action::SetMcpPort { value: other }).unwrap(),
        Outcome::State
    );
    let mcp = app.state().mcp;
    assert_eq!(mcp.port, port);
    assert_eq!(mcp.state, McpState::Running);
    let raw = http_status(&mcp.url, "GET");
    assert!(raw.starts_with("HTTP/1.1 405 "), "{raw}");
}

#[test]
fn mcp_bind_conflict_shows_error() {
    let occupied = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = occupied.local_addr().unwrap().port();
    let (mut app, _, dir) = app_mcp("mcp-conflict", false, port);

    assert_eq!(
        app.dispatch(Action::SetMcpEnabled { enabled: true })
            .unwrap(),
        Outcome::State
    );
    let mcp = app.state().mcp;
    assert!(mcp.enabled);
    assert_eq!(mcp.state, McpState::Error);
    assert!(mcp.error.is_some());
    assert!(config::load(&dir).unwrap().mcp_enabled);
    drop(occupied);
}

#[test]
fn mcp_quit_stops_listener() {
    let port = free_port();
    let (mut app, _, _) = app_mcp("mcp-quit", true, port);
    assert_eq!(app.state().mcp.state, McpState::Running);

    assert_eq!(app.dispatch(Action::Quit).unwrap(), Outcome::Quit);
    let listener = TcpListener::bind(("127.0.0.1", port)).unwrap();
    drop(listener);
}

#[test]
fn mcp_lightweight_mode_leaves_endpoint_running() {
    let port = free_port();
    let (mut app, _, _) = app_mcp("mcp-lightweight", true, port);

    assert_eq!(
        app.dispatch(Action::SetLightweight { enabled: true })
            .unwrap(),
        Outcome::Lightweight(true)
    );
    assert!(app.lightweight());
    let mcp = app.state().mcp;
    assert_eq!(mcp.state, McpState::Running);
    let raw = http_status(&mcp.url, "GET");
    assert!(raw.starts_with("HTTP/1.1 405 "), "{raw}");
}

#[test]
fn mcp_startup_starts_after_setup_is_ready() {
    let dir = temp("mcp-startup");
    let port = free_port();
    let (mut app, _, dir) = build_with_mcp(dir, Setup::detecting(), None, true, port);
    let initial = app.state().mcp;
    assert_eq!(initial.state, McpState::Error);
    assert_eq!(initial.error.as_deref(), Some("werbot is not available"));

    let found = Detected {
        path: dir.join("werbot"),
        version: "werbot 1.2.0 (commit x)".into(),
    };
    assert!(app.setup_event(SetupEvent::Detected(Ok(found))));
    let mcp = app.state().mcp;
    assert_eq!(mcp.state, McpState::Running);
    assert_eq!(mcp.error, None);
    let raw = http_status(&mcp.url, "GET");
    assert!(raw.starts_with("HTTP/1.1 405 "), "{raw}");
}
