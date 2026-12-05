use std::time::Duration;

use super::*;
use crate::action::{Action, CopyPath};
use crate::term;

impl App {
    pub(super) fn exec(&mut self, action: Action) -> Outcome {
        match action {
            Action::OpenTerminal { server, resource } => {
                self.open_terminal(&server, &["ssh", &resource]);
                Outcome::HidePanel
            }
            Action::RequestAccess { server, resource } => {
                self.open_terminal(&server, &["request", &resource]);
                Outcome::HidePanel
            }
            Action::Connect { server, resource } => {
                let cli = self.cli().clone();
                if let Err(err) = self.tunnels_mut().start(&cli, &server, &resource) {
                    crate::log::error(format!("tunnel {resource}: {err}"));
                    crate::notify::show(&err);
                }
                Outcome::State
            }
            Action::CopyAddress { id } => {
                let addr = self
                    .tunnels
                    .list()
                    .into_iter()
                    .find(|tunnel| tunnel.id == id)
                    .and_then(|tunnel| tunnel.addr);
                match addr {
                    Some(addr) => self.copy(&addr, "Address copied"),
                    None => Outcome::None,
                }
            }
            Action::StopTunnel { id } => {
                crate::log::info(format!("stopping tunnel {id}"));
                self.tunnels.stop(id);
                Outcome::State
            }
            Action::CopyServerUrl { server } => self.copy(&server, "Server URL copied"),
            Action::OpenRequests { server } => {
                self.open_url(requests_url(&server));
                Outcome::None
            }
            Action::Relogin { server } => {
                self.auth(server, "login", "Logged in to");
                Outcome::None
            }
            Action::Logout { server } => {
                self.auth(server, "logout", "Logged out of");
                Outcome::None
            }
            Action::CopyPath { which } => {
                let path = match which {
                    CopyPath::Werbot => self.config().werbot_path.display().to_string(),
                    CopyPath::Config => config::path(self.dir()).display().to_string(),
                    CopyPath::Logs => match crate::log::path() {
                        Some(path) => path.display().to_string(),
                        None => {
                            crate::notify::show("Log file is not available");
                            return Outcome::None;
                        }
                    },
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
                    crate::log::error(&err);
                    crate::notify::show(&err);
                }
                Outcome::State
            }
            Action::AddServer => {
                if let Err(err) = term::open(
                    self.config().terminal.as_deref(),
                    &self.config().werbot_path,
                    None,
                    &["login"],
                ) {
                    crate::log::error(format!("login: {err}"));
                    crate::notify::show(&err);
                }
                Outcome::HidePanel
            }
            Action::Refresh => {
                self.set_refreshing();
                let _ = self.commands().send(PollCommand::Wake);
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
            Action::SetPollSeconds { value } => self.set_poll_seconds(value),
            Action::SetTheme { value } => self.set_theme(value),
            Action::OpenMain { page } => {
                self.leave_lightweight();
                Outcome::OpenMain(page)
            }
        }
    }

    fn set_poll_seconds(&mut self, value: u64) -> Outcome {
        let previous = self.config().poll_seconds;
        self.config_mut().poll_seconds = value;
        if let Err(err) = config::save(self.dir(), self.config()) {
            self.config_mut().poll_seconds = previous;
            crate::log::error(&err);
            crate::notify::show(&err);
            return Outcome::State;
        }
        let _ = self
            .commands()
            .send(PollCommand::SetInterval(Duration::from_secs(value)));
        Outcome::State
    }

    fn set_theme(&mut self, value: crate::config::Theme) -> Outcome {
        let previous = self.config().theme;
        self.config_mut().theme = value;
        if let Err(err) = config::save(self.dir(), self.config()) {
            self.config_mut().theme = previous;
            crate::log::error(&err);
            crate::notify::show(&err);
        }
        Outcome::State
    }

    fn apply_autostart(&self, enabled: bool) {
        let Some(launcher) = self.autostart() else {
            crate::notify::show("autostart is not available");
            crate::log::warn("autostart is not available");
            return;
        };
        let result = if enabled {
            launcher.enable()
        } else {
            launcher.disable()
        };
        if let Err(err) = result {
            crate::log::error(format!("autostart: {err}"));
            crate::notify::show(&err.to_string());
        }
    }

    fn open_terminal(&self, server: &str, args: &[&str]) {
        if let Err(err) = term::open(
            self.config().terminal.as_deref(),
            &self.config().werbot_path,
            Some(server),
            args,
        ) {
            crate::log::error(&err);
            crate::notify::show(&err);
        }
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

    fn auth(&self, server: String, command: &'static str, done: &'static str) {
        let cli = self.cli().clone();
        let send = self.send();
        let commands = self.commands().clone();
        std::thread::spawn(move || {
            let body = match cli.run_auth(Some(&server), &[command]) {
                Ok(_) => {
                    crate::log::info(format!("{done} {server}"));
                    format!("{done} {server}")
                }
                Err(err) => {
                    crate::log::warn(format!("{server}: {err}"));
                    format!("{server}: {err}")
                }
            };
            send(UserEvent::Done(body));
            let _ = commands.send(PollCommand::Wake);
        });
    }
}
