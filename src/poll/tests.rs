use super::*;

const SERVER: &str = "https://w.example.com";

fn profile(state: &str) -> Profile {
    Profile {
        server: SERVER.into(),
        login: "alice".into(),
        state: state.into(),
        error: None,
        organization: Some("acme".into()),
        token_expires: Some("2026-12-04T12:00:00Z".into()),
        certificate_expires: Some("2026-12-11T12:00:00Z".into()),
    }
}

fn resource(name: &str, access: &str) -> Resource {
    Resource {
        name: name.into(),
        kinds: vec!["stream".into()],
        access: access.into(),
        requestable: false,
        resource_type: None,
        gateway: None,
    }
}

fn request(id: &str, name: &str) -> Request {
    Request {
        id: id.into(),
        resource: name.into(),
        requester: "bob".into(),
        status: "pending".into(),
    }
}

fn state(resources: Vec<Resource>, to_approve: Vec<Request>) -> ServerState {
    ServerState {
        login: "alice".into(),
        organization: Some("acme".into()),
        token_expires: Some("2026-12-04T12:00:00Z".into()),
        certificate_expires: Some("2026-12-11T12:00:00Z".into()),
        expired: false,
        error: None,
        resources,
        to_approve,
    }
}

fn snapshot(s: ServerState) -> Snapshot {
    Snapshot::from([(SERVER.to_string(), s)])
}

#[test]
fn baseline_sends_nothing() {
    let new = snapshot(state(vec![resource("pg", "yes")], vec![request("1", "pg")]));
    assert_eq!(diff(None, &new), vec![]);
}

#[test]
fn request_to_yes_is_granted() {
    let old = snapshot(state(vec![resource("pg", "request")], vec![]));
    let new = snapshot(state(vec![resource("pg", "yes")], vec![]));
    assert_eq!(
        diff(Some(&old), &new),
        vec![Event::Granted {
            server: SERVER.into(),
            resource: "pg".into(),
        }]
    );
}

#[test]
fn yes_to_request_is_ended() {
    let old = snapshot(state(vec![resource("pg", "yes")], vec![]));
    let new = snapshot(state(vec![resource("pg", "request")], vec![]));
    assert_eq!(
        diff(Some(&old), &new),
        vec![Event::Ended {
            server: SERVER.into(),
            resource: "pg".into(),
        }]
    );
}

#[test]
fn vanished_yes_is_ended() {
    let old = snapshot(state(vec![resource("pg", "yes")], vec![]));
    let new = snapshot(state(vec![], vec![]));
    assert_eq!(
        diff(Some(&old), &new),
        vec![Event::Ended {
            server: SERVER.into(),
            resource: "pg".into(),
        }]
    );
}

#[test]
fn new_approval_id() {
    let old = snapshot(state(vec![], vec![]));
    let new = snapshot(state(vec![], vec![request("2", "pg")]));
    assert_eq!(
        diff(Some(&old), &new),
        vec![Event::ApprovalWanted {
            server: SERVER.into(),
            requester: "bob".into(),
            resource: "pg".into(),
        }]
    );
}

#[test]
fn known_approval_id_is_silent() {
    let old = snapshot(state(vec![], vec![request("2", "pg")]));
    let new = snapshot(state(vec![], vec![request("2", "pg")]));
    assert_eq!(diff(Some(&old), &new), vec![]);
}

#[test]
fn session_expired_once() {
    let old = snapshot(state(vec![], vec![]));
    let mut expired = state(vec![], vec![]);
    expired.expired = true;
    let new = snapshot(expired.clone());
    assert_eq!(
        diff(Some(&old), &new),
        vec![Event::SessionExpired {
            server: SERVER.into(),
        }]
    );
    assert_eq!(diff(Some(&new), &new), vec![]);
}

#[test]
fn new_server_is_baseline() {
    let old = snapshot(state(vec![], vec![]));
    let mut new = old.clone();
    new.insert(
        "https://new.example.com".into(),
        state(vec![resource("pg", "yes")], vec![request("1", "pg")]),
    );
    assert_eq!(diff(Some(&old), &new), vec![]);
}

#[test]
fn merge_keeps_lists_on_error() {
    let prev = state(vec![resource("pg", "yes")], vec![request("1", "pg")]);
    let merged = merge(
        Some(&prev),
        &profile("ok"),
        Err(CliError::Failed("boom".into())),
        Ok(vec![]),
    );
    assert_eq!(merged.error.as_deref(), Some("boom"));
    assert!(!merged.expired);
    assert_eq!(merged.resources, prev.resources);
    assert_eq!(merged.to_approve, prev.to_approve);
    assert_eq!(diff(Some(&snapshot(prev)), &snapshot(merged)), vec![]);
}

#[test]
fn merge_session_expired_from_ls() {
    let prev = state(vec![resource("pg", "yes")], vec![request("1", "pg")]);
    let merged = merge(
        Some(&prev),
        &profile("ok"),
        Err(CliError::SessionExpired),
        Ok(vec![]),
    );
    assert!(merged.expired);
    assert_eq!(merged.error, None);
    assert_eq!(merged.resources, prev.resources);
    assert_eq!(merged.to_approve, prev.to_approve);
}

#[test]
fn merge_keeps_profile_metadata() {
    let prev = state(vec![resource("pg", "yes")], vec![]);
    let mut expired_profile = profile("expired");
    expired_profile.organization = Some("beta".into());
    let merged = merge(Some(&prev), &expired_profile, Ok(vec![]), Ok(vec![]));
    assert!(merged.expired);
    assert_eq!(merged.login, "alice");
    assert_eq!(merged.organization.as_deref(), Some("beta"));
    assert_eq!(
        merged.token_expires.as_deref(),
        Some("2026-12-04T12:00:00Z")
    );
    assert_eq!(
        merged.certificate_expires.as_deref(),
        Some("2026-12-11T12:00:00Z")
    );
    assert_eq!(merged.resources, prev.resources);

    let error_profile = profile("error");
    let merged = merge(
        None,
        &error_profile,
        Err(CliError::Failed("boom".into())),
        Ok(vec![]),
    );
    assert_eq!(merged.organization.as_deref(), Some("acme"));
    assert_eq!(
        merged.certificate_expires.as_deref(),
        Some("2026-12-11T12:00:00Z")
    );
}

#[test]
fn merge_unknown_state_is_error() {
    let prev = state(vec![resource("pg", "yes")], vec![request("1", "pg")]);
    let merged = merge(
        Some(&prev),
        &profile("renamed"),
        Ok(vec![resource("db", "yes")]),
        Ok(vec![]),
    );
    assert!(!merged.expired);
    assert_eq!(merged.error.as_deref(), Some(r#"unknown state "renamed""#));
    assert_eq!(merged.resources, prev.resources);
    assert_eq!(merged.to_approve, prev.to_approve);
    assert_eq!(diff(Some(&snapshot(prev)), &snapshot(merged)), vec![]);
}

struct Harness {
    updates: Receiver<PollUpdate>,
    commands: std::sync::mpsc::Sender<PollCommand>,
    thread: std::thread::JoinHandle<()>,
}

fn harness(
    poll: impl FnMut(Option<&Snapshot>) -> Result<Snapshot, CliError> + Send + 'static,
) -> Harness {
    let (updates_tx, updates) = std::sync::mpsc::channel();
    let (commands, command_rx) = std::sync::mpsc::channel();
    let thread = std::thread::spawn(move || {
        run_with(poll, Duration::from_secs(60), command_rx, move |update| {
            let _ = updates_tx.send(update);
        });
    });
    Harness {
        updates,
        commands,
        thread,
    }
}

fn ok_update() -> PollUpdate {
    Ok((Snapshot::new(), Vec::new()))
}

#[test]
fn wake_polls_without_waiting() {
    let harness = harness(|_| Ok(Snapshot::new()));
    assert_eq!(
        harness
            .updates
            .recv_timeout(Duration::from_secs(1))
            .unwrap(),
        ok_update()
    );
    harness.commands.send(PollCommand::Wake).unwrap();
    assert_eq!(
        harness
            .updates
            .recv_timeout(Duration::from_secs(1))
            .unwrap(),
        ok_update()
    );
    drop(harness.commands);
    harness.thread.join().unwrap();
}

#[test]
fn interval_change_polls_immediately() {
    let harness = harness(|_| Ok(Snapshot::new()));
    assert_eq!(
        harness
            .updates
            .recv_timeout(Duration::from_secs(1))
            .unwrap(),
        ok_update()
    );
    harness
        .commands
        .send(PollCommand::SetInterval(Duration::from_millis(50)))
        .unwrap();
    assert_eq!(
        harness
            .updates
            .recv_timeout(Duration::from_secs(1))
            .unwrap(),
        ok_update()
    );
    assert_eq!(
        harness
            .updates
            .recv_timeout(Duration::from_secs(1))
            .unwrap(),
        ok_update()
    );
    drop(harness.commands);
    harness.thread.join().unwrap();
}

#[test]
fn queued_wakes_poll_once() {
    use std::sync::mpsc::channel;

    let (updates_tx, updates) = channel();
    let (commands, command_rx) = channel();
    let (entered_tx, entered_rx) = channel();
    let (release_tx, release_rx) = channel();
    let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let poll_calls = std::sync::Arc::clone(&calls);
    let thread = std::thread::spawn(move || {
        let mut first = true;
        run_with(
            move |_| {
                poll_calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                if first {
                    first = false;
                    let _ = entered_tx.send(());
                    let _ = release_rx.recv();
                }
                Ok(Snapshot::new())
            },
            Duration::from_secs(60),
            command_rx,
            move |update| {
                let _ = updates_tx.send(update);
            },
        );
    });

    entered_rx.recv_timeout(Duration::from_secs(1)).unwrap();
    commands.send(PollCommand::Wake).unwrap();
    commands.send(PollCommand::Wake).unwrap();
    release_tx.send(()).unwrap();

    let _ = updates.recv_timeout(Duration::from_secs(1)).unwrap();
    let _ = updates.recv_timeout(Duration::from_secs(1)).unwrap();
    assert!(
        updates.recv_timeout(Duration::from_millis(200)).is_err(),
        "two queued wakes must collapse into one poll"
    );
    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 2);
    drop(commands);
    thread.join().unwrap();
}

#[test]
fn failure_is_delivered() {
    let mut calls = 0;
    let harness = harness(move |_| {
        calls += 1;
        if calls == 1 {
            Err(CliError::Failed("boom".into()))
        } else {
            Ok(Snapshot::new())
        }
    });
    assert_eq!(
        harness
            .updates
            .recv_timeout(Duration::from_secs(1))
            .unwrap(),
        Err("boom".to_string())
    );
    harness.commands.send(PollCommand::Wake).unwrap();
    assert_eq!(
        harness
            .updates
            .recv_timeout(Duration::from_secs(1))
            .unwrap(),
        ok_update()
    );
    drop(harness.commands);
    harness.thread.join().unwrap();
}

#[test]
fn disconnect_stops_thread() {
    let harness = harness(|_| Ok(Snapshot::new()));
    let _ = harness
        .updates
        .recv_timeout(Duration::from_secs(1))
        .unwrap();
    drop(harness.commands);
    harness.thread.join().unwrap();
}
