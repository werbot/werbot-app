//! Sign-in flow: the login form, the `werbot login` job and logout.

use super::*;

impl App {
    pub(super) fn open_login(&mut self) -> Outcome {
        self.cancel_login();
        self.auth = Some(login::Auth::form(self.cfg.default_server.clone()));
        Outcome::OpenMain(crate::action::Page::Servers)
    }

    pub(super) fn start_login(&mut self, cli: &Cli, input: &str) -> Outcome {
        let server = match login::normalize(input) {
            Ok(server) => server,
            Err(err) => {
                self.auth
                    .get_or_insert_with(|| login::Auth::form(input))
                    .fail(err);
                return Outcome::State;
            }
        };
        self.auth_job = None;
        self.auth_seq += 1;
        let seq = self.auth_seq;
        self.auth = Some(login::Auth::waiting(server.clone()));
        let send = Arc::clone(&self.send);
        self.auth_job = Some(login::spawn(cli.clone(), server, move |event| {
            send(UserEvent::Login { seq, event });
        }));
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
                self.cfg.default_server = auth.server.clone();
                self.persist_config();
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
