use std::time::Duration;

use super::*;
use crate::action::{Action, CopyPath};
use crate::term;

impl App {
    pub(super) fn exec(&mut self, action: Action) -> Outcome {
        match action {
            Action::OpenTerminal { server, resource } => {
                let Some(cli) = self.cli() else {
                    crate::notify::show("werbot is not available");
                    return Outcome::State;
                };
                self.open_terminal(&cli, &server, &["ssh", &resource]);
                Outcome::HidePanel
            }
            Action::RequestAccess { server, resource } => {
                let Some(cli) = self.cli() else {
                    crate::notify::show("werbot is not available");
                    return Outcome::State;
                };
                self.open_terminal(&cli, &server, &["request", &resource]);
                Outcome::HidePanel
            }
            Action::Connect { server, resource } => {
                let Some(cli) = self.cli() else {
                    crate::notify::show("werbot is not available");
                    return Outcome::State;
                };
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
                let Some(cli) = self.cli() else {
                    crate::notify::show("werbot is not available");
                    return Outcome::State;
                };
                self.start_login(&cli, &server);
                Outcome::OpenMain(crate::action::Page::Servers)
            }
            Action::Logout { server } => {
                let Some(cli) = self.cli() else {
                    crate::notify::show("werbot is not available");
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
            Action::AddServer => self.open_login(),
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
            Action::Login { server } => {
                let Some(cli) = self.cli() else {
                    crate::notify::show("werbot is not available");
                    return Outcome::State;
                };
                self.start_login(&cli, &server)
            }
            Action::CancelLogin => self.cancel_login(),
            Action::OpenLoginUrl => {
                if let Some(url) = self.auth.as_ref().and_then(|auth| auth.url.clone()) {
                    self.open_url(url);
                }
                Outcome::None
            }
            Action::ResetDefaultServer => self.reset_default_server(),
            Action::Refresh => {
                if !self.ready() {
                    return match self.retry_detection() {
                        Some(plan) => Outcome::Detect(plan),
                        None => Outcome::State,
                    };
                }
                self.set_refreshing();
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
            Action::SetPollSeconds { value } => self.set_poll_seconds(value),
            Action::SetTheme { value } => self.set_theme(value),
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

    fn open_terminal(&self, cli: &Cli, server: &str, args: &[&str]) {
        if let Err(err) = term::open(
            self.config().terminal.as_deref(),
            cli.path(),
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

    fn open_login(&mut self) -> Outcome {
        self.cancel_login();
        self.auth = Some(login::Auth::form(self.config().default_server.clone()));
        Outcome::OpenMain(crate::action::Page::Servers)
    }

    fn start_login(&mut self, cli: &Cli, input: &str) -> Outcome {
        let server = match login::normalize(input) {
            Ok(server) => server,
            Err(err) => {
                if self.auth.is_none() {
                    self.auth = Some(login::Auth::form(input));
                }
                if let Some(auth) = self.auth.as_mut() {
                    auth.fail(err);
                }
                return Outcome::State;
            }
        };
        self.auth_job = None;
        self.auth_seq += 1;
        let seq = self.auth_seq;
        self.auth = Some(login::Auth::waiting(server.clone()));
        let send = self.send();
        self.auth_job = Some(login::spawn(cli.clone(), server, move |event| {
            send(UserEvent::Login { seq, event });
        }));
        Outcome::State
    }

    fn cancel_login(&mut self) -> Outcome {
        self.auth_seq += 1;
        self.auth_job = None;
        self.auth = None;
        Outcome::State
    }

    fn reset_default_server(&mut self) -> Outcome {
        let previous = std::mem::replace(
            &mut self.config_mut().default_server,
            login::CLOUD.to_string(),
        );
        if let Err(err) = config::save(self.dir(), self.config()) {
            self.config_mut().default_server = previous;
            crate::log::error(&err);
            crate::notify::show(&err);
        }
        Outcome::State
    }

    pub fn login_event(&mut self, seq: u64, event: login::Event) -> Option<Outcome> {
        if seq != self.auth_seq {
            return None;
        }
        match event {
            login::Event::Url(url) => {
                self.auth.as_mut()?.url = Some(url);
                Some(Outcome::State)
            }
            login::Event::Done(Ok(())) => {
                let auth = self.auth.take()?;
                self.auth_job = None;
                self.cfg.default_server = auth.server.clone();
                if let Err(err) = config::save(self.dir(), &self.cfg) {
                    crate::log::error(&err);
                    crate::notify::show(&err);
                }
                crate::log::info(format!("signed in to {}", auth.server));
                self.wake_poll();
                Some(Outcome::Toast(format!("Signed in to {}", auth.server)))
            }
            login::Event::Done(Err(error)) => {
                self.auth.as_mut()?.fail(error);
                self.auth_job = None;
                Some(Outcome::State)
            }
        }
    }

    fn auth(&self, cli: &Cli, server: String, command: &'static str, done: &'static str) {
        let cli = cli.clone();
        let send = self.send();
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
        });
    }
}
