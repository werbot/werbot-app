//! Sign-in flow: the login form, the `werbot login` job and logout.

use super::*;

impl App {
    pub(super) fn open_login(
        &mut self,
        server: &str,
        mode: login::AuthMode,
        org: Option<&str>,
    ) -> Outcome {
        self.cancel_login();
        self.orgs = None;
        self.orgs_seq += 1;
        self.auth = Some(login::Auth::form(server).with_mode(mode, org.map(str::to_string)));
        Outcome::OpenMain(crate::action::Page::Servers)
    }

    pub(super) fn start_login(&mut self, cli: &Cli, input: &str, org: Option<String>) -> Outcome {
        let server = match login::normalize(input) {
            Ok(server) => server,
            Err(err) => {
                self.auth
                    .get_or_insert_with(|| {
                        login::Auth::form(input).with_mode(login::AuthMode::Add, org.clone())
                    })
                    .fail(err);
                return Outcome::State;
            }
        };
        let mode = match self.auth.as_ref().map(|auth| auth.mode) {
            Some(login::AuthMode::Relogin) => login::AuthMode::Relogin,
            _ => login::AuthMode::Add,
        };
        self.auth_job = None;
        self.auth_seq += 1;
        let seq = self.auth_seq;
        self.auth = Some(login::Auth::waiting(server.clone()).with_mode(mode, org.clone()));
        let send = Arc::clone(&self.send);
        let login_mode = login::Mode::Login { org };
        self.auth_job = Some(login::spawn(
            cli.clone(),
            server,
            login_mode,
            move |event| {
                send(UserEvent::Login { seq, event });
            },
        ));
        Outcome::State
    }

    pub(super) fn start_switch(&mut self, cli: &Cli, server: &str, org: &str) -> Outcome {
        let org_name = self
            .orgs
            .as_ref()
            .and_then(|view| {
                view.organizations
                    .iter()
                    .find(|org_view| org_view.id == org)
            })
            .map(|org_view| org_view.name.clone())
            .or_else(|| {
                self.auth
                    .as_ref()
                    .filter(|auth| auth.org.as_deref() == Some(org))
                    .and_then(|auth| auth.org_name.clone())
            });
        self.orgs = None;
        self.orgs_seq += 1;
        self.auth_job = None;
        self.auth_seq += 1;
        let seq = self.auth_seq;
        self.auth = Some(login::Auth::switch(server, org, org_name));
        let send = Arc::clone(&self.send);
        self.auth_job = Some(login::spawn(
            cli.clone(),
            server.to_string(),
            login::Mode::Switch {
                org: org.to_string(),
            },
            move |event| {
                send(UserEvent::Login { seq, event });
            },
        ));
        Outcome::State
    }

    pub(super) fn cancel_login(&mut self) -> Outcome {
        self.auth_seq += 1;
        self.auth_job = None;
        self.auth = None;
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
                if auth.mode == login::AuthMode::Switch {
                    let name = auth.org_name.or(auth.org).unwrap_or_default();
                    crate::log::info(format!("switched to organization {name}"));
                    self.wake_poll();
                    return Some(Outcome::Toast(format!("Switched to organization {name}")));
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

    pub(super) fn auth(
        &self,
        cli: &Cli,
        server: String,
        command: &'static str,
        done: &'static str,
    ) {
        let cli = cli.clone();
        let send = Arc::clone(&self.send);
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
