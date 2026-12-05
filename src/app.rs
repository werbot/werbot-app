use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::Sender;

use auto_launch::AutoLaunch;

use crate::action::Action;
use crate::bridge::{self, BridgeError};
use crate::cli::Cli;
use crate::config::{self, Config};
use crate::login;
use crate::poll::{Event, PollCommand, PollUpdate, Snapshot};
use crate::state::{self, Meta, UiState};
use crate::tunnels::{TunnelEvent, Tunnels};
use crate::ui::View;

pub enum UserEvent {
    Tray(tray_icon::Rect),
    Ipc {
        view: View,
        body: String,
    },
    Poll(PollUpdate),
    Tunnel(TunnelEvent),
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
}

pub struct App {
    dir: PathBuf,
    cfg: Config,
    cli: Cli,
    werbot_version: String,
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
        cli: Cli,
        werbot_version: String,
        tunnels: Tunnels,
        commands: Sender<PollCommand>,
        send: Arc<dyn Fn(UserEvent) + Send + Sync>,
        autostart: Option<AutoLaunch>,
    ) -> Self {
        Self {
            dir,
            cfg,
            cli,
            werbot_version,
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

    pub fn state(&self) -> UiState {
        let mut ui = state::build(
            Meta {
                app_version: env!("CARGO_PKG_VERSION").to_string(),
                werbot_version: self.werbot_version.clone(),
                werbot_path: self.cfg.werbot_path.display().to_string(),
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

    pub(super) fn cli(&self) -> &Cli {
        &self.cli
    }

    pub(super) fn tunnels_mut(&mut self) -> &mut Tunnels {
        &mut self.tunnels
    }

    pub(super) fn commands(&self) -> &Sender<PollCommand> {
        &self.commands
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
