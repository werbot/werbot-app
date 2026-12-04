use super::*;

const SERVER: &str = "https://w.example.com";

fn profile(state: &str) -> Profile {
    Profile {
        server: SERVER.into(),
        login: "alice".into(),
        state: state.into(),
        error: None,
    }
}

fn resource(name: &str, access: &str) -> Resource {
    Resource {
        name: name.into(),
        kinds: vec!["stream".into()],
        access: access.into(),
        requestable: false,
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
