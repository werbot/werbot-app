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
use crate::poll::{Event, PollCommand, PollUpdate, Snapshot};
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
    Setup(SetupEvent),
    Update(UpdateEvent),
    Login {
        seq: u64,
        event: login::Event,
    },
    Done(String),
    #[cfg(target_os = "macos")]
    Quit,
}

#[derive(Debug, PartialEq)]
pub enum Outcome {
    None,
    State,
    OpenMain(crate::action::Page),
    HidePanel,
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
    commands: Sender<PollCommand>,
    send: Arc<dyn Fn(UserEvent) + Send + Sync>,
    autostart: Option<AutoLaunch>,
    loading: bool,
    refreshing: bool,
    poll_error: Option<String>,
    auth: Option<login::Auth>,
    auth_job: Option<login::Job>,
    auth_seq: u64,
}

impl App {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        dir: PathBuf,
        cfg: Config,
        setup: Setup,
        plan: DetectPlan,
        tunnels: Tunnels,
        commands: Sender<PollCommand>,
        send: Arc<dyn Fn(UserEvent) + Send + Sync>,
        autostart: Option<AutoLaunch>,
    ) -> Self {
        let download = DownloadPlan::host(&dir);
        Self {
            dir,
            cfg,
            setup,
            plan,
            download,
            update: Update::default(),
            snap: Snapshot::new(),
            tunnels,
            commands,
            send,
            autostart,
            loading: true,
            refreshing: false,
            poll_error: None,
            auth: None,
            auth_job: None,
            auth_seq: 0,
        }
    }

    pub fn start_detection(&mut self) -> Option<DetectPlan> {
        self.setup = Setup::detecting();
        Some(self.plan.clone())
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
        match event {
            SetupEvent::Detected(result) => {
                if let Ok(found) = &result {
                    crate::log::info(format!(
                        "started werbot-tray {} with {}",
                        env!("CARGO_PKG_VERSION"),
                        found.version.trim()
                    ));
                }
                self.setup.set_detection(result);
            }
            SetupEvent::Downloaded(Ok(found)) => {
                if !self.setup.finish_download(Ok(found.clone())) {
                    return self.ready();
                }
                self.cfg.werbot_path = Some(found.path.clone());
                if let Err(err) = config::save(self.dir(), &self.cfg) {
                    crate::log::error(&err);
                    crate::notify::show(&err);
                }
                crate::log::info(format!(
                    "installed werbot {} at {}",
                    found.version.trim(),
                    found.path.display()
                ));
                return true;
            }
            SetupEvent::Downloaded(Err(message)) => {
                self.setup.finish_download(Err(message.clone()));
                crate::log::warn(format!("werbot download: {message}"));
                return false;
            }
        }
        self.ready()
    }

    pub fn ready(&self) -> bool {
        self.setup.ready()
    }

    pub fn state(&self) -> UiState {
        let mut ui = state::build(
            Meta {
                app_version: env!("CARGO_PKG_VERSION").to_string(),
                werbot: self.setup.view(),
                config_path: config::path(&self.dir).display().to_string(),
                log_path: crate::log::path().map(|path| path.display().to_string()),
                logs: crate::log::entries(),
                poll_seconds: self.cfg.poll_seconds,
                theme: self.cfg.theme,
                terminal: self.cfg.terminal.clone(),
                autostart: self.autostart_enabled(),
                autostart_available: self.autostart.is_some(),
                lightweight: self.cfg.lightweight,
                logging: self.cfg.logging,
                default_server: self.cfg.default_server.clone(),
                auth: self.auth.clone(),
                app_update: self.update.view(),
            },
            &self.snap,
            &self.tunnels.list(),
        );
        ui.loading = self.loading;
        ui.refreshing = self.refreshing;
        ui.poll_error = self.poll_error.clone();
        ui
    }

    pub fn dispatch(&mut self, action: Action) -> Result<Outcome, BridgeError> {
        let action = bridge::authorize(action, &self.snap, &self.tunnels.list())?;
        Ok(self.exec(action))
    }

    pub fn poll(&mut self, update: PollUpdate) {
        if !self.ready() {
            return;
        }
        self.loading = false;
        self.refreshing = false;
        let recovered = self.poll_error.is_some();
        match update {
            Ok((snapshot, events)) => {
                if recovered {
                    crate::log::info("poll recovered");
                }
                self.snap = snapshot;
                self.poll_error = None;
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
            }
            Err(err) => {
                crate::log::warn(format!("poll: {err}"));
                self.poll_error = Some(err);
            }
        }
    }

    pub fn tunnel(&mut self, event: TunnelEvent) {
        let closed = self.tunnels.on_event(&event);
        match &event {
            TunnelEvent::Ready { id, addr } => {
                crate::log::info(format!("tunnel {id} ready on {addr}"));
            }
            TunnelEvent::Closed { id, .. } => match closed {
                Some((resource, last)) => {
                    let text = crate::notify::tunnel_closed(&resource, &last);
                    crate::log::warn(&text);
                    crate::notify::show(&text);
                }
                None => crate::log::info(format!("tunnel {id} stopped")),
            },
        }
    }

    pub fn done(&self, body: String) {
        crate::notify::show(&body);
        self.wake_poll();
    }

    pub fn quit(&mut self) -> Outcome {
        crate::log::info("quit");
        self.tunnels.stop_all();
        Outcome::Quit
    }

    pub fn lightweight(&self) -> bool {
        self.cfg.lightweight
    }

    pub fn set_lightweight(&mut self, enabled: bool) -> bool {
        let previous = self.cfg.lightweight;
        self.cfg.lightweight = enabled;
        if let Err(err) = config::save(self.dir(), &self.cfg) {
            self.cfg.lightweight = previous;
            crate::log::error(&err);
            crate::notify::show(&err);
        } else if enabled != previous {
            crate::log::info(if enabled {
                "lightweight mode on"
            } else {
                "lightweight mode off"
            });
        }
        self.cfg.lightweight
    }

    pub fn leave_lightweight(&mut self) -> bool {
        if !self.cfg.lightweight {
            return false;
        }
        self.cfg.lightweight = false;
        crate::log::info("lightweight mode off");
        if let Err(err) = config::save(self.dir(), &self.cfg) {
            crate::log::error(&err);
            crate::notify::show(&err);
        }
        true
    }

    pub fn set_logging(&mut self, enabled: bool) -> bool {
        let previous = self.cfg.logging;
        self.cfg.logging = enabled;
        if let Err(err) = config::save(self.dir(), &self.cfg) {
            self.cfg.logging = previous;
            crate::log::error(&err);
            crate::notify::show(&err);
        } else if enabled != previous {
            if enabled {
                crate::log::set_enabled(true);
                crate::log::info("logging on");
            } else {
                crate::log::info("logging off");
                crate::log::set_enabled(false);
            }
        }
        self.cfg.logging
    }

    pub(super) fn autostart_enabled(&self) -> bool {
        self.autostart
            .as_ref()
            .and_then(|launcher| launcher.is_enabled().ok())
            .unwrap_or(false)
    }

    pub(super) fn config(&self) -> &Config {
        &self.cfg
    }

    pub(super) fn config_mut(&mut self) -> &mut Config {
        &mut self.cfg
    }

    pub(super) fn dir(&self) -> &PathBuf {
        &self.dir
    }

    pub(super) fn cli(&self) -> Option<Cli> {
        self.setup.cli()
    }

    pub(super) fn tunnels_mut(&mut self) -> &mut Tunnels {
        &mut self.tunnels
    }

    pub(super) fn commands(&self) -> &Sender<PollCommand> {
        &self.commands
    }

    pub(super) fn wake_poll(&self) {
        if self.ready() {
            let _ = self.commands.send(PollCommand::Wake);
        }
    }

    pub(super) fn send(&self) -> Arc<dyn Fn(UserEvent) + Send + Sync> {
        Arc::clone(&self.send)
    }

    pub(super) fn autostart(&self) -> Option<&AutoLaunch> {
        self.autostart.as_ref()
    }

    pub(super) fn set_refreshing(&mut self) {
        self.refreshing = true;
    }
}

fn requests_url(server: &str) -> String {
    format!("{}/requests", server.trim_end_matches('/'))
}

#[cfg(test)]
#[path = "app/tests.rs"]
mod tests;

mod exec;
