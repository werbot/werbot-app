use super::*;

const SERVER: &str = "https://w.example.com";

fn resource(kinds: &[&str], access: &str, requestable: bool) -> Resource {
    Resource {
        name: "pg".into(),
        kinds: kinds.iter().map(|kind| kind.to_string()).collect(),
        access: access.into(),
        requestable,
    }
}

fn action(kind: &str) -> Action {
    match kind {
        "connect" => Action::Connect {
            server: SERVER.into(),
            resource: "pg".into(),
        },
        "terminal" => Action::OpenTerminal {
            server: SERVER.into(),
            resource: "pg".into(),
        },
        "request" => Action::RequestAccess {
            server: SERVER.into(),
            resource: "pg".into(),
        },
        other => panic!("unknown action {other}"),
    }
}

fn state(login: &str) -> ServerState {
    ServerState {
        login: login.into(),
        expired: false,
        error: None,
        resources: vec![],
        to_approve: vec![],
    }
}

#[test]
fn ssh_resource_gets_open_terminal_only() {
    assert_eq!(
        resource_actions(SERVER, &resource(&["terminal"], "yes", false)),
        vec![action("terminal")]
    );
}

#[test]
fn stream_gets_both() {
    assert_eq!(
        resource_actions(SERVER, &resource(&["stream"], "yes", false)),
        vec![action("connect"), action("terminal")]
    );
}

#[test]
fn datagram_gets_connect_only() {
    assert_eq!(
        resource_actions(SERVER, &resource(&["datagram"], "yes", false)),
        vec![action("connect")]
    );
}

#[test]
fn exec_gets_open_terminal() {
    assert_eq!(
        resource_actions(SERVER, &resource(&["exec"], "yes", false)),
        vec![action("terminal")]
    );
}

#[test]
fn request_requestable_gets_request_access() {
    assert_eq!(
        resource_actions(SERVER, &resource(&[], "request", true)),
        vec![action("request")]
    );
}

#[test]
fn request_not_requestable_gets_nothing() {
    assert_eq!(
        resource_actions(SERVER, &resource(&[], "request", false)),
        vec![]
    );
}

#[test]
fn bad_name_gets_nothing() {
    let mut bad = resource(&["terminal"], "yes", false);
    bad.name = "PG; rm -rf ~".into();
    assert_eq!(resource_actions(SERVER, &bad), vec![]);
    assert_eq!(
        resource_actions(
            "https://w.example.com/path",
            &resource(&["terminal"], "yes", false)
        ),
        vec![]
    );
}

#[test]
fn title_shows_state() {
    assert_eq!(title(SERVER, &state("alice")), "● w.example.com (alice)");

    let mut expired = state("alice");
    expired.expired = true;
    assert_eq!(title(SERVER, &expired), "● w.example.com — session expired");

    let mut failed = state("alice");
    failed.error = Some("connection refused".into());
    assert_eq!(
        title(SERVER, &failed),
        "● w.example.com — connection refused"
    );
}
