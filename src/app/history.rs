use crate::app::{App, Outcome};
use crate::history::{self, Action as HistoryAction, Entry, Pending, Status};

impl App {
    pub(super) fn pending_history(server: &str, resource: &str, action: HistoryAction) -> Pending {
        Pending {
            server: server.to_string(),
            resource: resource.to_string(),
            action,
            started_at: history::now_secs(),
        }
    }

    pub(super) fn record_history(&mut self, entry: Entry) {
        if let Err(err) = self.history.record(entry) {
            crate::log::warn(format!("history: {err}"));
        }
    }

    pub(super) fn record_history_error(&mut self, pending: Pending) {
        self.record_history(pending.finish(Status::Error, history::now_secs()));
    }

    pub(super) fn start_session_history(&mut self, id: u64, pending: Pending) {
        self.pending_sessions.insert(id, pending);
    }

    pub(super) fn start_tunnel_history(&mut self, id: u64, pending: Pending) {
        self.pending_tunnels.insert(id, pending);
    }

    pub(super) fn finish_session_history(&mut self, id: u64, status: Status) {
        if let Some(pending) = self.pending_sessions.remove(&id) {
            self.record_history(pending.finish(status, history::now_secs()));
        }
    }

    pub(super) fn finish_tunnel_history(&mut self, id: u64, status: Status) {
        if let Some(pending) = self.pending_tunnels.remove(&id) {
            self.record_history(pending.finish(status, history::now_secs()));
        }
    }

    pub(super) fn clear_history(&mut self) -> Outcome {
        if let Err(err) = self.history.clear() {
            crate::log::warn(format!("history: {err}"));
            crate::notify::error(&err);
        }
        Outcome::State
    }

    pub(super) fn finish_pending_history(&mut self) {
        let now = history::now_secs();
        let tunnels: Vec<u64> = self.pending_tunnels.keys().copied().collect();
        for id in tunnels {
            if let Some(pending) = self.pending_tunnels.remove(&id) {
                self.record_history(pending.finish(Status::Stopped, now));
            }
        }
        let sessions: Vec<u64> = self.pending_sessions.keys().copied().collect();
        for id in sessions {
            if let Some(pending) = self.pending_sessions.remove(&id) {
                self.record_history(pending.finish(Status::Stopped, now));
            }
        }
    }
}
