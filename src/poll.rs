use std::collections::BTreeMap;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

use crate::cli::{Cli, CliError, Profile, Request, Resource};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ServerState {
    pub login: String,
    pub organization: Option<String>,
    pub token_expires: Option<String>,
    pub certificate_expires: Option<String>,
    pub expired: bool,
    pub error: Option<String>,
    pub resources: Vec<Resource>,
    pub to_approve: Vec<Request>,
}

pub type Snapshot = BTreeMap<String, ServerState>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PollCommand {
    Wake,
    SetInterval(Duration),
}

pub type PollUpdate = Result<(Snapshot, Vec<Event>), String>;

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Granted {
        server: String,
        resource: String,
    },
    Ended {
        server: String,
        resource: String,
    },
    ApprovalWanted {
        server: String,
        requester: String,
        resource: String,
    },
    SessionExpired {
        server: String,
    },
}

pub fn merge(
    prev: Option<&ServerState>,
    p: &Profile,
    ls: Result<Vec<Resource>, CliError>,
    reqs: Result<Vec<Request>, CliError>,
) -> ServerState {
    let expired = p.state == "expired" || matches!(&ls, Err(CliError::SessionExpired));
    let unknown = !matches!(p.state.as_str(), "ok" | "expired" | "error");
    let error = if expired {
        None
    } else if unknown {
        Some(format!("unknown state {:?}", p.state))
    } else if p.state == "error" || ls.is_err() || reqs.is_err() {
        Some(
            p.error
                .clone()
                .or_else(|| ls.as_ref().err().map(ToString::to_string))
                .or_else(|| reqs.as_ref().err().map(ToString::to_string))
                .unwrap_or_else(|| "unknown error".to_string()),
        )
    } else {
        None
    };
    if expired || error.is_some() {
        let prev = prev.cloned().unwrap_or_default();
        ServerState {
            login: p.login.clone(),
            organization: p.organization.clone(),
            token_expires: p.token_expires.clone(),
            certificate_expires: p.certificate_expires.clone(),
            expired,
            error,
            resources: prev.resources,
            to_approve: prev.to_approve,
        }
    } else {
        ServerState {
            login: p.login.clone(),
            organization: p.organization.clone(),
            token_expires: p.token_expires.clone(),
            certificate_expires: p.certificate_expires.clone(),
            expired: false,
            error: None,
            resources: ls.unwrap_or_default(),
            to_approve: reqs.unwrap_or_default(),
        }
    }
}

pub fn diff(old: Option<&Snapshot>, new: &Snapshot) -> Vec<Event> {
    let Some(old) = old else {
        return Vec::new();
    };
    let mut events = Vec::new();
    for (server, new_state) in new {
        let Some(old_state) = old.get(server) else {
            continue;
        };
        if !old_state.expired && new_state.expired {
            events.push(Event::SessionExpired {
                server: server.clone(),
            });
        }
        if new_state.error.is_some() || new_state.expired {
            continue;
        }
        let present: Vec<&str> = new_state
            .resources
            .iter()
            .map(|r| r.name.as_str())
            .collect();
        for resource in &new_state.resources {
            match (
                old_access(old_state, &resource.name),
                resource.access.as_str(),
            ) {
                (Some("request"), "yes") => events.push(Event::Granted {
                    server: server.clone(),
                    resource: resource.name.clone(),
                }),
                (Some("yes"), "request") => events.push(Event::Ended {
                    server: server.clone(),
                    resource: resource.name.clone(),
                }),
                _ => {}
            }
        }
        for resource in &old_state.resources {
            if resource.access == "yes" && !present.contains(&resource.name.as_str()) {
                events.push(Event::Ended {
                    server: server.clone(),
                    resource: resource.name.clone(),
                });
            }
        }
        for request in &new_state.to_approve {
            let known = old_state.to_approve.iter().any(|r| r.id == request.id);
            if !known {
                events.push(Event::ApprovalWanted {
                    server: server.clone(),
                    requester: request.requester.clone(),
                    resource: request.resource.clone(),
                });
            }
        }
    }
    events
}

fn old_access<'a>(state: &'a ServerState, name: &str) -> Option<&'a str> {
    state
        .resources
        .iter()
        .find(|resource| resource.name == name)
        .map(|resource| resource.access.as_str())
}

pub fn poll_once(cli: &Cli, prev: &Snapshot) -> Result<Snapshot, CliError> {
    let profiles = cli.profiles()?;
    let mut snapshot = Snapshot::new();
    for profile in profiles {
        let (ls, reqs) = if profile.state == "expired" {
            (Ok(Vec::new()), Ok(Vec::new()))
        } else {
            (
                cli.resources(&profile.server),
                cli.to_approve(&profile.server),
            )
        };
        let state = merge(prev.get(&profile.server), &profile, ls, reqs);
        snapshot.insert(profile.server.clone(), state);
    }
    Ok(snapshot)
}

fn drain_commands(commands: &Receiver<PollCommand>, every: &mut Duration) {
    loop {
        match commands.try_recv() {
            Ok(PollCommand::Wake) => {}
            Ok(PollCommand::SetInterval(interval)) => *every = interval,
            Err(
                std::sync::mpsc::TryRecvError::Empty | std::sync::mpsc::TryRecvError::Disconnected,
            ) => break,
        }
    }
}

pub fn run_with(
    mut poll: impl FnMut(Option<&Snapshot>) -> Result<Snapshot, CliError>,
    mut every: Duration,
    commands: Receiver<PollCommand>,
    mut send: impl FnMut(PollUpdate),
) {
    let mut prev: Option<Snapshot> = None;
    loop {
        match poll(prev.as_ref()) {
            Ok(snapshot) => {
                let events = diff(prev.as_ref(), &snapshot);
                prev = Some(snapshot.clone());
                send(Ok((snapshot, events)));
            }
            Err(err) => send(Err(err.to_string())),
        }
        match commands.recv_timeout(every) {
            Ok(PollCommand::Wake) => drain_commands(&commands, &mut every),
            Ok(PollCommand::SetInterval(interval)) => {
                every = interval;
                drain_commands(&commands, &mut every);
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
}

pub fn spawn(
    cli: Cli,
    every: Duration,
    commands: Receiver<PollCommand>,
    send: impl Fn(PollUpdate) + Send + 'static,
) {
    std::thread::spawn(move || {
        run_with(
            |prev| poll_once(&cli, prev.unwrap_or(&Snapshot::new())),
            every,
            commands,
            send,
        );
    });
}

#[cfg(test)]
#[path = "poll/tests.rs"]
mod tests;
