//! Organizations dialog: `werbot org list --json` and switching.

use super::*;
use crate::orgs::OrgsView;

impl App {
    pub(super) fn open_organizations(&mut self, cli: &Cli, server: &str) -> Outcome {
        self.cancel_login();
        self.orgs = Some(OrgsView::loading(server));
        self.orgs_seq += 1;
        let seq = self.orgs_seq;
        let cli = cli.clone();
        let server = server.to_string();
        let send = Arc::clone(&self.send);
        std::thread::spawn(move || {
            let result = cli.organizations(&server).map_err(|err| err.to_string());
            send(UserEvent::Organizations {
                seq,
                server,
                result,
            });
        });
        Outcome::State
    }

    pub(super) fn close_organizations(&mut self) -> Outcome {
        self.orgs = None;
        self.orgs_seq += 1;
        Outcome::State
    }

    pub fn organizations_event(
        &mut self,
        seq: u64,
        server: String,
        result: Result<crate::cli::Organizations, String>,
    ) -> Option<Outcome> {
        if seq != self.orgs_seq {
            return None;
        }
        if self.orgs.as_ref()?.server != server {
            return None;
        }
        match result {
            Ok(organizations) => {
                self.orgs = Some(OrgsView::loaded(server, organizations));
            }
            Err(err) => {
                crate::log::warn(format!("organizations {server}: {err}"));
                self.orgs.as_mut()?.fail(err);
            }
        }
        Some(Outcome::State)
    }
}
