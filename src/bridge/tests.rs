use serde_json::json;

use super::*;
use crate::action::{CopyPath, Page};
use crate::cli::Resource;
use crate::config::Theme;
use crate::poll::ServerState;
use crate::sessions::{Session, SessionAction};
use crate::tunnels::Protocol;

fn server(state: &str) -> ServerState {
    ServerState {
        login: "alice".into(),
        organization: None,
        token_expires: None,
        certificate_expires: None,
        expired: state == "expired",
        error: (state == "error").then(|| "boom".into()),
        resources: vec![
            Resource {
                name: "web".into(),
                kinds: vec!["terminal".into(), "stream".into()],
                access: "yes".into(),
                requestable: false,
                resource_type: None,
                gateway: None,
            },
            Resource {
                name: "db".into(),
                kinds: vec!["terminal".into()],
                access: "yes".into(),
                requestable: false,
                resource_type: None,
                gateway: None,
            },
            Resource {
                name: "api".into(),
                kinds: vec![],
                access: "request".into(),
                requestable: true,
                resource_type: None,
                gateway: None,
            },
            Resource {
                name: "portal".into(),
                kinds: vec![],
                access: "yes".into(),
                requestable: false,
                resource_type: Some("site".into()),
                gateway: None,
            },
            Resource {
                name: "cluster".into(),
                kinds: vec![],
                access: "yes".into(),
                requestable: false,
                resource_type: Some("kubernetes".into()),
                gateway: None,
            },
            Resource {
                name: "console".into(),
                kinds: vec![],
                access: "yes".into(),
                requestable: false,
                resource_type: Some("gcp_console".into()),
                gateway: None,
            },
        ],
        to_approve: vec![],
    }
}

fn snapshot(state: &str) -> Snapshot {
    Snapshot::from([("https://w.example.com".into(), server(state))])
}

fn tunnel(id: u64, addr: Option<&str>) -> Tunnel {
    Tunnel {
        id,
        server: "https://w.example.com".into(),
        resource: "web".into(),
        addr: addr.map(str::to_string),
        protocol: Protocol::Tcp,
        command: None,
    }
}

fn session(id: u64) -> Session {
    Session {
        id,
        server: "https://w.example.com".into(),
        resource: "web".into(),
        action: SessionAction::Open,
        started_at: 1_700_000_000,
    }
}

#[test]
fn decodes_every_action() {
    let cases = [
        (
            json!({"type":"open_terminal","server":"https://w.example.com","resource":"web"}),
            Action::OpenTerminal {
                server: "https://w.example.com".into(),
                resource: "web".into(),
            },
        ),
        (
            json!({"type":"connect","server":"https://w.example.com","resource":"web"}),
            Action::Connect {
                server: "https://w.example.com".into(),
                resource: "web".into(),
            },
        ),
        (
            json!({"type":"request_access","server":"https://w.example.com","resource":"api"}),
            Action::RequestAccess {
                server: "https://w.example.com".into(),
                resource: "api".into(),
            },
        ),
        (
            json!({"type":"copy_address","id":1}),
            Action::CopyAddress { id: 1 },
        ),
        (
            json!({"type":"stop_tunnel","id":1}),
            Action::StopTunnel { id: 1 },
        ),
        (
            json!({"type":"stop_session","id":1}),
            Action::StopSession { id: 1 },
        ),
        (
            json!({"type":"copy_server_url","server":"https://w.example.com"}),
            Action::CopyServerUrl {
                server: "https://w.example.com".into(),
            },
        ),
        (
            json!({"type":"open_web","server":"https://w.example.com","resource":"portal"}),
            Action::OpenWeb {
                server: "https://w.example.com".into(),
                resource: "portal".into(),
            },
        ),
        (
            json!({"type":"kube_login","server":"https://w.example.com","resource":"cluster"}),
            Action::KubeLogin {
                server: "https://w.example.com".into(),
                resource: "cluster".into(),
            },
        ),
        (
            json!({"type":"open_requests","server":"https://w.example.com"}),
            Action::OpenRequests {
                server: "https://w.example.com".into(),
            },
        ),
        (
            json!({"type":"relogin","server":"https://w.example.com"}),
            Action::Relogin {
                server: "https://w.example.com".into(),
            },
        ),
        (
            json!({"type":"logout","server":"https://w.example.com"}),
            Action::Logout {
                server: "https://w.example.com".into(),
            },
        ),
        (
            json!({"type":"copy_path","which":"werbot"}),
            Action::CopyPath {
                which: CopyPath::Werbot,
            },
        ),
        (
            json!({"type":"copy_path","which":"logs"}),
            Action::CopyPath {
                which: CopyPath::Logs,
            },
        ),
        (
            json!({"type":"copy_path","which":"mcp"}),
            Action::CopyPath {
                which: CopyPath::Mcp,
            },
        ),
        (json!({"type":"copy_logs"}), Action::CopyLogs),
        (json!({"type":"clear_logs"}), Action::ClearLogs),
        (json!({"type":"clear_history"}), Action::ClearHistory),
        (json!({"type":"add_server"}), Action::AddServer),
        (json!({"type":"add_server_custom"}), Action::AddServerCustom),
        (
            json!({"type":"login","server":"https://self.example.com"}),
            Action::Login {
                server: "https://self.example.com".into(),
                org: None,
            },
        ),
        (
            json!({"type":"login","server":"https://self.example.com","org":"acme"}),
            Action::Login {
                server: "https://self.example.com".into(),
                org: Some("acme".into()),
            },
        ),
        (
            json!({"type":"switch_organization","server":"https://w.example.com","org":"org-1"}),
            Action::SwitchOrganization {
                server: "https://w.example.com".into(),
                org: "org-1".into(),
            },
        ),
        (json!({"type":"cancel_login"}), Action::CancelLogin),
        (json!({"type":"open_login_url"}), Action::OpenLoginUrl),
        (
            json!({"type":"open_organizations","server":"https://w.example.com"}),
            Action::OpenOrganizations {
                server: "https://w.example.com".into(),
            },
        ),
        (
            json!({"type":"close_organizations"}),
            Action::CloseOrganizations,
        ),
        (json!({"type":"refresh"}), Action::Refresh),
        (json!({"type":"hide_panel"}), Action::HidePanel),
        (json!({"type":"quit"}), Action::Quit),
        (
            json!({"type":"set_autostart","enabled":true}),
            Action::SetAutostart { enabled: true },
        ),
        (
            json!({"type":"set_lightweight","enabled":true}),
            Action::SetLightweight { enabled: true },
        ),
        (
            json!({"type":"set_logging","enabled":false}),
            Action::SetLogging { enabled: false },
        ),
        (
            json!({"type":"set_mcp_enabled","enabled":true}),
            Action::SetMcpEnabled { enabled: true },
        ),
        (
            json!({"type":"set_mcp_port","value":43188}),
            Action::SetMcpPort { value: 43188 },
        ),
        (
            json!({"type":"set_poll_seconds","value":120}),
            Action::SetPollSeconds { value: 120 },
        ),
        (
            json!({"type":"set_theme","value":"dark"}),
            Action::SetTheme { value: Theme::Dark },
        ),
        (
            json!({"type":"set_terminal","value":"iterm2"}),
            Action::SetTerminal {
                value: "iterm2".into(),
            },
        ),
        (
            json!({"type":"open_main","page":"settings"}),
            Action::OpenMain {
                page: Page::Settings,
            },
        ),
    ];
    for (body, expected) in cases {
        assert_eq!(
            decode(&body.to_string()).unwrap(),
            Message::Action(expected),
            "{body}"
        );
    }
}

#[test]
fn decodes_control_messages() {
    assert_eq!(decode(r#"{"type":"ready"}"#).unwrap(), Message::Ready);
    assert_eq!(
        decode(r#"{"type":"resize","height":320}"#).unwrap(),
        Message::Resize { height: 320 }
    );
    assert_eq!(
        decode(r#"{"type":"drag_window"}"#).unwrap(),
        Message::DragWindow
    );
    assert_eq!(
        decode(r#"{"type":"toggle_maximize"}"#).unwrap(),
        Message::ToggleMaximize
    );
}

#[test]
fn rejects_unknown_type() {
    assert!(decode(r#"{"type":"nope"}"#).is_err());
}

#[test]
fn rejects_unknown_or_missing_fields() {
    assert!(decode(r#"{"type":"quit","extra":1}"#).is_err());
    assert!(decode(r#"{"type":"ready","extra":1}"#).is_err());
    assert!(decode(r#"{"type":"drag_window","extra":1}"#).is_err());
    assert!(decode(r#"{"type":"toggle_maximize","extra":1}"#).is_err());
    assert!(decode(r#"{"type":"resize","height":300,"extra":1}"#).is_err());
    assert!(decode(r#"{"type":"open_main","page":"nope"}"#).is_err());
    assert!(decode(r#"{"type":"set_theme","value":"sepia"}"#).is_err());
    assert!(decode(r#"{"type":"reset_default_server"}"#).is_err());
    assert!(decode(r#"{"type":"login","server":"x","org":null}"#).is_err());
    assert!(decode(r#"{"type":"quit"#).is_err());
    assert!(decode(r#"[]"#).is_err());
}

#[test]
fn enforces_resize_bounds() {
    assert!(decode(r#"{"type":"resize","height":180}"#).is_ok());
    assert!(decode(r#"{"type":"resize","height":620}"#).is_ok());
    assert!(decode(r#"{"type":"resize","height":179}"#).is_err());
    assert!(decode(r#"{"type":"resize","height":621}"#).is_err());
}

#[test]
fn enforces_poll_bounds() {
    let snap = snapshot("ok");
    for value in [10, 3600] {
        assert!(authorize(Action::SetPollSeconds { value }, &snap, &[], &[]).is_ok());
    }
    for value in [9, 3601] {
        assert!(authorize(Action::SetPollSeconds { value }, &snap, &[], &[]).is_err());
    }
}

#[test]
fn enforces_mcp_port_bounds() {
    let snap = snapshot("ok");
    assert!(authorize(Action::SetMcpEnabled { enabled: true }, &snap, &[], &[]).is_ok());
    for value in [1024, 43188, 65535] {
        assert!(authorize(Action::SetMcpPort { value }, &snap, &[], &[]).is_ok());
    }
    for value in [0, 1023] {
        let err = authorize(Action::SetMcpPort { value }, &snap, &[], &[]).unwrap_err();
        assert_eq!(err.to_string(), "mcp port must be between 1024 and 65535");
    }
}

#[test]
fn accepts_tunnels_and_resources_that_exist() {
    let snap = snapshot("ok");
    let tunnels = [tunnel(1, Some("127.0.0.1:3999")), tunnel(2, None)];
    let sessions = [session(1)];

    for action in [
        Action::OpenTerminal {
            server: "https://w.example.com".into(),
            resource: "web".into(),
        },
        Action::Connect {
            server: "https://w.example.com".into(),
            resource: "web".into(),
        },
        Action::RequestAccess {
            server: "https://w.example.com".into(),
            resource: "api".into(),
        },
        Action::CopyServerUrl {
            server: "https://w.example.com".into(),
        },
        Action::Relogin {
            server: "https://w.example.com".into(),
        },
        Action::Logout {
            server: "https://w.example.com".into(),
        },
        Action::CancelLogin,
        Action::OpenLoginUrl,
        Action::AddServer,
        Action::AddServerCustom,
        Action::Login {
            server: "https://self.example.com".into(),
            org: None,
        },
        Action::Login {
            server: "https://self.example.com".into(),
            org: Some("acme".into()),
        },
        Action::SwitchOrganization {
            server: "https://w.example.com".into(),
            org: "org-1".into(),
        },
        Action::OpenRequests {
            server: "https://w.example.com".into(),
        },
        Action::OpenOrganizations {
            server: "https://w.example.com".into(),
        },
        Action::CloseOrganizations,
        Action::CopyAddress { id: 1 },
        Action::StopTunnel { id: 2 },
        Action::StopSession { id: 1 },
        Action::ClearHistory,
    ] {
        assert_eq!(
            authorize(action.clone(), &snap, &tunnels, &sessions).unwrap(),
            action
        );
    }
}

#[test]
fn authorizes_stop_session_only_for_active_sessions() {
    let snap = snapshot("ok");
    let sessions = [session(4)];
    let action = Action::StopSession { id: 4 };
    assert_eq!(
        authorize(action.clone(), &snap, &[], &sessions).unwrap(),
        action
    );
    assert!(authorize(Action::StopSession { id: 5 }, &snap, &[], &sessions).is_err());
    assert!(authorize(Action::StopSession { id: 4 }, &snap, &[], &[]).is_err());
}

#[test]
fn authorizes_web_and_kube_actions_only_for_matching_resources() {
    let snap = snapshot("ok");
    for action in [
        Action::OpenWeb {
            server: "https://w.example.com".into(),
            resource: "portal".into(),
        },
        Action::KubeLogin {
            server: "https://w.example.com".into(),
            resource: "cluster".into(),
        },
    ] {
        assert_eq!(authorize(action.clone(), &snap, &[], &[]).unwrap(), action);
    }
    for action in [
        Action::OpenWeb {
            server: "https://w.example.com".into(),
            resource: "db".into(),
        },
        Action::KubeLogin {
            server: "https://w.example.com".into(),
            resource: "db".into(),
        },
        Action::OpenWeb {
            server: "https://w.example.com".into(),
            resource: "cluster".into(),
        },
        Action::KubeLogin {
            server: "https://w.example.com".into(),
            resource: "portal".into(),
        },
        Action::OpenWeb {
            server: "https://other.example.com".into(),
            resource: "portal".into(),
        },
    ] {
        assert!(
            authorize(action.clone(), &snap, &[], &[]).is_err(),
            "{action:?}"
        );
    }
}

#[test]
fn rejects_connect_on_terminal_only_resource() {
    let snap = snapshot("ok");
    assert!(
        authorize(
            Action::Connect {
                server: "https://w.example.com".into(),
                resource: "db".into(),
            },
            &snap,
            &[],
            &[]
        )
        .is_err()
    );
}

#[test]
fn rejects_unavailable_server_states() {
    for state in ["expired", "error"] {
        let snap = snapshot(state);
        assert!(
            authorize(
                Action::OpenTerminal {
                    server: "https://w.example.com".into(),
                    resource: "web".into(),
                },
                &snap,
                &[],
                &[]
            )
            .is_err()
        );
    }
}

#[test]
fn rejects_empty_organization_switch() {
    let snap = snapshot("ok");
    for org in ["", "   "] {
        let err = authorize(
            Action::SwitchOrganization {
                server: "https://w.example.com".into(),
                org: org.into(),
            },
            &snap,
            &[],
            &[],
        )
        .unwrap_err();
        assert_eq!(err.to_string(), "invalid organization");
    }
}

#[test]
fn rejects_unknown_targets() {
    let snap = snapshot("ok");
    let tunnels = [tunnel(1, Some("127.0.0.1:3999")), tunnel(2, None)];
    let sessions = [session(1)];
    for action in [
        Action::OpenTerminal {
            server: "https://other.example.com".into(),
            resource: "web".into(),
        },
        Action::OpenTerminal {
            server: "https://w.example.com".into(),
            resource: "missing".into(),
        },
        Action::CopyServerUrl {
            server: "https://other.example.com".into(),
        },
        Action::OpenOrganizations {
            server: "https://other.example.com".into(),
        },
        Action::SwitchOrganization {
            server: "https://other.example.com".into(),
            org: "org-1".into(),
        },
        Action::StopTunnel { id: 9 },
        Action::StopSession { id: 9 },
        Action::CopyAddress { id: 9 },
        Action::CopyAddress { id: 2 },
    ] {
        assert!(
            authorize(action.clone(), &snap, &tunnels, &sessions).is_err(),
            "{action:?}"
        );
    }
}
