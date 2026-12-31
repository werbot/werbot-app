use super::*;
use crate::action::{Action, CopyPath};

impl App {
    pub(super) fn exec(&mut self, action: Action) -> Outcome {
        match action {
            Action::OpenTerminal { server, resource } => {
                let Some(cli) = self.require_cli() else {
                    return Outcome::State;
                };
                self.open_session(&cli, &server, &resource, SessionAction::Open);
                Outcome::StateAndHidePanel
            }
            Action::RequestAccess { server, resource } => {
                let Some(cli) = self.require_cli() else {
                    return Outcome::State;
                };
                self.open_session(&cli, &server, &resource, SessionAction::Request);
                Outcome::StateAndHidePanel
            }
            Action::OpenWeb { server, resource } => {
                let kind = self
                    .snap
                    .get(&server)
                    .and_then(|state| state.resources.iter().find(|r| r.name == resource))
                    .and_then(|r| r.resource_type.as_deref());
                if matches!(kind, Some("gcp_console" | "azure_portal")) {
                    return Outcome::Toast(
                        "Cloud consoles open only in the web interface".to_string(),
                    );
                }
                self.open_url(format!("{}/resources", server.trim_end_matches('/')));
                Outcome::None
            }
            Action::KubeLogin { server, resource } => {
                let Some(cli) = self.require_cli() else {
                    return Outcome::State;
                };
                self.open_session(&cli, &server, &resource, SessionAction::KubeLogin);
                Outcome::StateAndHidePanel
            }
            Action::Connect { server, resource } => {
                let Some(cli) = self.require_cli() else {
                    return Outcome::State;
                };
                let pending =
                    Self::pending_history(&server, &resource, crate::history::Action::Tunnel);
                match self.tunnels.start(&cli, &server, &resource) {
                    Ok(id) => self.start_tunnel_history(id, pending),
                    Err(err) => {
                        self.record_history_error(pending);
                        crate::log::error(format!("tunnel {resource}: {err}"));
                        crate::notify::show(&err);
                    }
                }
                Outcome::State
            }
            Action::CopyAddress { id } => {
                let tunnel = self
                    .tunnels
                    .list()
                    .into_iter()
                    .find(|tunnel| tunnel.id == id);
                let Some(tunnel) = tunnel else {
                    return Outcome::None;
                };
                if let Some(command) = tunnel.command {
                    self.copy(&command, "Command copied")
                } else if let Some(addr) = tunnel.addr {
                    self.copy(&addr, "Address copied")
                } else {
                    Outcome::None
                }
            }
            Action::StopTunnel { id } => {
                crate::log::info(format!("stopping tunnel {id}"));
                self.tunnels.stop(id);
                self.finish_tunnel_history(id, crate::history::Status::Stopped);
                Outcome::State
            }
            Action::StopSession { id } => {
                crate::log::info(format!("stopping session {id}"));
                if self.sessions.stop(id).is_some() {
                    self.finish_session_history(id, crate::history::Status::Stopped);
                }
                Outcome::State
            }
            Action::CopyServerUrl { server } => self.copy(&server, "Server URL copied"),
            Action::OpenRequests { server } => {
                self.open_url(requests_url(&server));
                Outcome::None
            }
            Action::OpenOrganizations { server } => {
                let Some(cli) = self.require_cli() else {
                    return Outcome::State;
                };
                self.open_organizations(&cli, &server)
            }
            Action::CloseOrganizations => self.close_organizations(),
            Action::Relogin { server } => {
                if self.require_cli().is_none() {
                    return Outcome::State;
                }
                self.open_login(&server, login::AuthMode::Relogin, None)
            }
            Action::Logout { server } => {
                let Some(cli) = self.require_cli() else {
                    return Outcome::State;
                };
                self.auth(&cli, server, "logout", "Logged out of");
                Outcome::None
            }
            Action::CopyPath { which } => {
                let path = match which {
                    CopyPath::Werbot => match self.cli() {
                        Some(cli) => cli.path().display().to_string(),
                        None => {
                            return Outcome::Toast("werbot is not available".to_string());
                        }
                    },
                    CopyPath::Config => config::path(&self.dir).display().to_string(),
                    CopyPath::Logs => match crate::log::path() {
                        Some(path) => path.display().to_string(),
                        None => {
                            crate::notify::show("Log file is not available");
                            return Outcome::None;
                        }
                    },
                    CopyPath::Mcp => {
                        return self.copy(&crate::mcp::url(self.cfg.mcp_port), "MCP URL copied");
                    }
                };
                self.copy(&path, "Path copied")
            }
            Action::CopyLogs => {
                let text = crate::log::text();
                if text.is_empty() {
                    Outcome::Toast("Logs are empty".to_string())
                } else {
                    self.copy(&text, "Logs copied")
                }
            }
            Action::ClearLogs => {
                if let Err(err) = crate::log::clear() {
                    crate::notify::error(&err);
                }
                Outcome::State
            }
            Action::ClearHistory => self.clear_history(),
            Action::AddServer => {
                if self.require_cli().is_none() {
                    return Outcome::State;
                }
                self.open_login(crate::login::CLOUD, login::AuthMode::Add, None)
            }
            Action::AddServerCustom => self.open_login("", login::AuthMode::Add, None),
            Action::DownloadWerbot => self.start_download(),
            Action::CheckAppUpdate => {
                if self.start_update_check(true) {
                    Outcome::CheckUpdate
                } else {
                    Outcome::State
                }
            }
            Action::DownloadAppUpdate => match self.start_update_download() {
                Some((release, asset)) => Outcome::DownloadUpdate { release, asset },
                None => Outcome::State,
            },
            Action::OpenReleases => {
                self.open_url(crate::release::RELEASES_PAGE.to_string());
                Outcome::None
            }
            Action::Login { server, org } => {
                let Some(cli) = self.require_cli() else {
                    return Outcome::State;
                };
                self.start_login(&cli, &server, org)
            }
            Action::SwitchOrganization { server, org } => {
                let Some(cli) = self.require_cli() else {
                    return Outcome::State;
                };
                self.start_switch(&cli, &server, &org)
            }
            Action::CancelLogin => self.cancel_login(),
            Action::OpenLoginUrl => {
                if let Some(url) = self.auth.as_ref().and_then(|auth| auth.url.clone()) {
                    self.open_url(url);
                }
                Outcome::None
            }
            Action::Refresh => {
                if !self.ready() {
                    return match self.retry_detection() {
                        Some(plan) => Outcome::Detect(plan),
                        None => Outcome::State,
                    };
                }
                self.refreshing = true;
                self.wake_poll();
                Outcome::State
            }
            Action::HidePanel => Outcome::HidePanel,
            Action::Quit => self.quit(),
            Action::SetAutostart { enabled } => {
                self.apply_autostart(enabled);
                Outcome::State
            }
            Action::SetLightweight { enabled } => {
                Outcome::Lightweight(self.set_lightweight(enabled))
            }
            Action::SetLogging { enabled } => {
                self.set_logging(enabled);
                Outcome::State
            }
            Action::SetMcpEnabled { enabled } => self.set_mcp_enabled(enabled),
            Action::SetMcpPort { value } => self.set_mcp_port(value),
            Action::SetPollSeconds { value } => self.set_poll_seconds(value),
            Action::SetTheme { value } => self.set_theme(value),
            Action::SetTerminal { value } => self.set_terminal(&value),
            Action::OpenMain { page } => {
                self.leave_lightweight();
                Outcome::OpenMain(page)
            }
        }
    }

    fn start_download(&mut self) -> Outcome {
        if self.ready() || !self.setup.begin_download() {
            return Outcome::State;
        }
        match &self.download {
            Ok(plan) => Outcome::Download(plan.clone()),
            Err(message) => {
                let message = message.clone();
                crate::log::warn(format!("download plan: {message}"));
                self.setup.finish_download(Err(message));
                Outcome::State
            }
        }
    }

    fn open_session(&mut self, cli: &Cli, server: &str, resource: &str, action: SessionAction) {
        let history_action = match action {
            SessionAction::Open => crate::history::Action::Open,
            SessionAction::Request => crate::history::Action::Request,
            SessionAction::KubeLogin => crate::history::Action::Kube,
        };
        let pending = Self::pending_history(server, resource, history_action);
        match self
            .sessions
            .start(self.cfg.terminal.as_deref(), cli, server, resource, action)
        {
            Ok(id) => {
                self.start_session_history(id, pending);
                crate::log::info(format!(
                    "session {id} started: {} {resource}",
                    action.as_str()
                ));
            }
            Err(err) => {
                self.record_history_error(pending);
                crate::notify::error(&err);
            }
        }
    }

    fn require_cli(&self) -> Option<Cli> {
        let cli = self.cli();
        if cli.is_none() {
            crate::notify::show("werbot is not available");
        }
        cli
    }

    fn open_url(&self, url: String) {
        if let Err(err) = open::that_detached(url) {
            crate::log::error(format!("open url: {err}"));
            crate::notify::show(&err.to_string());
        }
    }

    fn copy(&self, text: &str, message: &str) -> Outcome {
        let copied = arboard::Clipboard::new()
            .and_then(|mut clipboard| clipboard.set_text(text.to_string()));
        match copied {
            Ok(()) => Outcome::Toast(message.to_string()),
            Err(err) => {
                crate::log::warn(format!("clipboard: {err}"));
                crate::notify::show(&err.to_string());
                Outcome::None
            }
        }
    }
}
