use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::Sender;

use auto_launch::AutoLaunch;

use crate::action::Action;
use crate::bridge::{self, BridgeError};
use crate::cli::Cli;
use crate::config::{self, Config};
use crate::detect::DetectPlan;
use crate::download::DownloadPlan;
use crate::login;
use crate::mcp::McpServer;
use crate::poll::{Event, PollCommand, PollUpdate, Snapshot};
use crate::sessions::{SessionAction, SessionEvent, Sessions};
use crate::setup::{Phase, Setup, SetupEvent};
use crate::state::{self, Meta, UiState};
use crate::tunnels::{TunnelEvent, Tunnels};
use crate::ui::View;
use crate::update::{Update, UpdateEvent};

pub enum UserEvent {
    Tray(tray_icon::Rect),
    Ipc {
        view: View,
        body: String,
    },
    Poll(PollUpdate),
    Tunnel(TunnelEvent),
    Session(SessionEvent),
    Setup(SetupEvent),
    Update(UpdateEvent),
    Login {
        seq: u64,
        event: login::Event,
    },
    Organizations {
        seq: u64,
        server: String,
        result: Result<crate::cli::Organizations, String>,
    },
    Done(String),
    #[cfg(target_os = "macos")]
    Quit,
}

/// Delivers a `UserEvent` to the event loop from any thread.
pub type EventSink = Arc<dyn Fn(UserEvent) + Send + Sync>;

#[derive(Debug, PartialEq)]
pub enum Outcome {
    None,
    State,
    OpenMain(crate::action::Page),
    HidePanel,
    StateAndHidePanel,
    Toast(String),
    Quit,
    Lightweight(bool),
    Detect(DetectPlan),
    Download(DownloadPlan),
    CheckUpdate,
    DownloadUpdate {
        release: crate::release::Release,
        asset: crate::release::Asset,
    },
}

pub struct App {
    dir: PathBuf,
    cfg: Config,
    setup: Setup,
    plan: DetectPlan,
    download: Result<DownloadPlan, String>,
    update: Update,
    snap: Snapshot,
    tunnels: Tunnels,
    sessions: Sessions,
    mcp: McpServer,
    history: crate::history::History,
    pending_sessions: HashMap<u64, crate::history::Pending>,
    pending_tunnels: HashMap<u64, crate::history::Pending>,
    commands: Sender<PollCommand>,
    send: EventSink,
    autostart: Option<AutoLaunch>,
    loading: bool,
    refreshing: bool,
    poll_error: Option<String>,
    auth: Option<login::Auth>,
    auth_job: Option<login::Job>,
    auth_seq: u64,
    orgs: Option<crate::orgs::OrgsView>,
    orgs_seq: u64,
}

impl App {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        dir: PathBuf,
        cfg: Config,
        setup: Setup,
        plan: DetectPlan,
        tunnels: Tunnels,
        sessions: Sessions,
        commands: Sender<PollCommand>,
        send: EventSink,
        autostart: Option<AutoLaunch>,
    ) -> Self {
        let download = DownloadPlan::host(&dir);
        let history_path = crate::history::path(&dir);
        let history = match crate::history::History::load(history_path.clone()) {
            Ok(history) => history,
            Err(err) => {
                crate::log::warn(format!("history: {err}"));
                crate::history::History::empty(history_path)
            }
        };
        let mut app = Self {
            dir,
            cfg,
            setup,
            plan,
            download,
            update: Update::default(),
            snap: Snapshot::new(),
            tunnels,
            sessions,
            mcp: McpServer::new(),
            history,
            pending_sessions: HashMap::new(),
            pending_tunnels: HashMap::new(),
            commands,
            send,
            autostart,
            loading: true,
            refreshing: false,
            poll_error: None,
            auth: None,
            auth_job: None,
            auth_seq: 0,
            orgs: None,
            orgs_seq: 0,
        };
        app.sync_mcp();
        app
    }

    pub fn start_detection(&mut self) -> DetectPlan {
        self.setup = Setup::detecting();
        self.plan.clone()
    }

    pub fn retry_detection(&mut self) -> Option<DetectPlan> {
        match self.setup.phase() {
            Phase::Missing | Phase::Old | Phase::Error => {
                self.setup = Setup::detecting();
                Some(self.plan.clone())
            }
            _ => None,
        }
    }

    pub fn start_update_check(&mut self, manual: bool) -> bool {
        self.update.begin_check(manual)
    }

    pub fn start_update_download(
        &mut self,
    ) -> Option<(crate::release::Release, crate::release::Asset)> {
        self.update.begin_download()
    }

    pub fn update_event(&mut self, event: UpdateEvent) {
        match event {
            UpdateEvent::Checked(result) => self.update.finish_check(result),
            UpdateEvent::Downloaded(result) => self.update.finish_download(result),
        }
    }

    pub fn setup_event(&mut self, event: SetupEvent) -> bool {
        let ready = match event {
            SetupEvent::Detected(result) => {
                if let Ok(found) = &result {
                    crate::log::info(format!(
                        "started werbot-tray {} with {}",
                        env!("CARGO_PKG_VERSION"),
                        found.version.trim()
                    ));
                }
                self.setup.set_detection(result);
                self.ready()
            }
            SetupEvent::Downloaded(Ok(found)) => {
                if !self.setup.finish_download(Ok(found.clone())) {
                    self.ready()
                } else {
                    self.cfg.werbot_path = Some(found.path.clone());
                    self.persist_config();
                    crate::log::info(format!(
                        "installed werbot {} at {}",
                        found.version.trim(),
                        found.path.display()
                    ));
                    true
                }
            }
            SetupEvent::Downloaded(Err(message)) => {
                self.setup.finish_download(Err(message.clone()));
                crate::log::warn(format!("werbot download: {message}"));
                false
            }
        };
        self.sync_mcp();
        ready
    }

    pub fn ready(&self) -> bool {
        self.setup.ready()
    }

    pub fn state(&self) -> UiState {
        let (terminal, terminal_options) = self.terminal_state();
        let mut ui = state::build(
            Meta {
                app_version: env!("CARGO_PKG_VERSION").to_string(),
                werbot: self.setup.view(),
                config_path: config::path(&self.dir).display().to_string(),
                log_path: crate::log::path().map(|path| path.display().to_string()),
                logs: crate::log::entries(),
                history: self.history.entries().to_vec(),
                poll_seconds: self.cfg.poll_seconds,
                theme: self.cfg.theme,
                terminal,
                terminal_options,
                autostart: self.autostart_enabled(),
                autostart_available: self.autostart.is_some(),
                lightweight: self.cfg.lightweight,
                logging: self.cfg.logging,
                mcp: self.mcp.view(self.cfg.mcp_enabled, self.cfg.mcp_port),
                auth: self.auth.clone(),
                orgs: self.orgs.clone(),
                app_update: self.update.view(),
            },
            &self.snap,
            &self.tunnels.list(),
            &self.sessions.list(),
        );
        ui.loading = self.loading;
        ui.refreshing = self.refreshing;
        ui.poll_error = self.poll_error.clone();
        ui
    }

    pub fn dispatch(&mut self, action: Action) -> Result<Outcome, BridgeError> {
        let action = bridge::authorize(
            action,
            &self.snap,
            &self.tunnels.list(),
            &self.sessions.list(),
        )?;
        Ok(self.exec(action))
    }

    /// Applies a poll result and returns whether the rendered state changed.
    pub fn poll(&mut self, update: PollUpdate) -> bool {
        if !self.ready() {
            return false;
        }
        let was_loading = self.loading;
        let was_refreshing = self.refreshing;
        self.loading = false;
        self.refreshing = false;
        let recovered = self.poll_error.is_some();
        match update {
            Ok((snapshot, events)) => {
                if recovered {
                    crate::log::info("poll recovered");
                }
                let snapshot_changed = self.snap != snapshot;
                self.snap = snapshot;
                let error_changed = self.poll_error.take().is_some();
                for event in &events {
                    let text = crate::notify::text(event);
                    crate::log::info(&text);
                    match event {
                        Event::ApprovalWanted { server, .. } => {
                            crate::notify::show_with_link(&text, requests_url(server));
                        }
                        _ => crate::notify::show(&text),
                    }
                }
                was_loading || was_refreshing || error_changed || snapshot_changed
            }
            Err(err) => {
                crate::log::warn(format!("poll: {err}"));
                self.poll_error = Some(err);
                true
            }
        }
    }

    pub fn tunnel(&mut self, event: TunnelEvent) {
        let closed = self.tunnels.on_event(&event);
        match &event {
            TunnelEvent::Ready { id, addr, .. } => {
                crate::log::info(format!("tunnel {id} ready on {addr}"));
            }
            TunnelEvent::Closed { id, .. } => match closed {
                Some((resource, last)) => {
                    self.finish_tunnel_history(*id, crate::history::Status::Error);
                    let text = crate::notify::tunnel_closed(&resource, &last);
                    crate::log::warn(&text);
                    crate::notify::show(&text);
                }
                None => {
                    self.finish_tunnel_history(*id, crate::history::Status::Stopped);
                    crate::log::info(format!("tunnel {id} stopped"));
                }
            },
        }
    }

    pub fn session(&mut self, event: SessionEvent) {
        let ended = self.sessions.on_event(&event);
        if let SessionEvent::Ended { id } = event
            && ended.is_some()
        {
            self.finish_session_history(id, crate::history::Status::Completed);
            crate::log::info(format!("session {id} ended"));
        }
    }

    pub fn done(&self, body: String) {
        crate::notify::show(&body);
        self.wake_poll();
    }

    pub fn quit(&mut self) -> Outcome {
        crate::log::info("quit");
        self.tunnels.stop_all();
        self.mcp.stop();
        self.finish_pending_history();
        Outcome::Quit
    }

    pub(super) fn sync_mcp(&mut self) {
        if !self.cfg.mcp_enabled {
            self.mcp.stop();
            return;
        }
        let Some(cli) = self.cli() else {
            self.mcp.fail("werbot is not available");
            return;
        };
        if !self.mcp.is_running(&cli, self.cfg.mcp_port) {
            match self.mcp.start(&cli, self.cfg.mcp_port) {
                Ok(port) => {
                    crate::log::info(format!(
                        "mcp server listening on http://127.0.0.1:{port}/mcp"
                    ));
                }
                Err(err) => {
                    crate::log::error(format!("mcp server: {err}"));
                }
            }
        }
    }

    pub(super) fn config(&self) -> &Config {
        &self.cfg
    }

    pub(super) fn cli(&self) -> Option<Cli> {
        self.setup.cli()
    }

    fn wake_poll(&self) {
        if self.ready() {
            let _ = self.commands.send(PollCommand::Wake);
        }
    }
}

fn requests_url(server: &str) -> String {
    format!("{}/requests", server.trim_end_matches('/'))
}

#[cfg(test)]
#[path = "app/tests.rs"]
mod tests;

mod exec;
mod history;
mod orgs;
mod settings;
mod signin;
