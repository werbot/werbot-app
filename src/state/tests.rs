use serde_json::{Value, json};

use super::*;
use crate::cli::{Profile, Resource};
use crate::config::Theme;
use crate::poll::merge;
use crate::sessions::{Session, SessionAction};
use crate::setup::{Phase, WerbotView};
use crate::tunnels::{Protocol, Tunnel};
use crate::update::{UpdatePhase, UpdateView};

fn meta() -> Meta {
    Meta {
        app_version: "0.1.0".into(),
        werbot: WerbotView {
            state: Phase::Ready,
            path: Some("/opt/werbot".into()),
            version: Some("werbot 1.2.0 (commit x)".into()),
            message: None,
        },
        config_path: "/home/me/config.json".into(),
        log_path: Some("/home/me/werbot-tray.log".into()),
        logs: Vec::new(),
        history: Vec::new(),
        poll_seconds: 60,
        theme: Theme::System,
        terminal: "default".into(),
        terminal_options: vec![TerminalOptionView {
            id: "default".into(),
            label: "Terminal".into(),
        }],
        autostart: true,
        autostart_available: true,
        lightweight: false,
        logging: true,
        mcp: McpView {
            enabled: false,
            port: crate::config::DEFAULT_MCP_PORT,
            url: crate::mcp::url(crate::config::DEFAULT_MCP_PORT),
            state: McpState::Off,
            error: None,
        },
        auth: None,
        orgs: None,
        app_update: UpdateView {
            state: UpdatePhase::Idle,
            version: None,
            message: None,
        },
    }
}

fn profile(state: &str) -> Profile {
    Profile {
        server: "https://w.example.com".into(),
        login: "alice".into(),
        state: state.into(),
        error: None,
        organization: Some("acme".into()),
        token_expires: Some("2026-12-04T12:00:00Z".into()),
        certificate_expires: Some("2026-12-11T12:00:00Z".into()),
    }
}

fn resource() -> Resource {
    Resource {
        name: "web".into(),
        kinds: vec!["terminal".into(), "stream".into()],
        access: "yes".into(),
        requestable: false,
        resource_type: Some("ssh".into()),
        gateway: Some("gw.example.com:2222".into()),
    }
}

fn ok_server() -> ServerState {
    let p = profile("ok");
    merge(None, &p, Ok(vec![resource()]), Ok(vec![]))
}

fn state_json(meta: Meta, snap: Snapshot, tunnels: Vec<Tunnel>) -> Value {
    state_json_with_sessions(meta, snap, tunnels, Vec::new())
}

fn state_json_with_sessions(
    meta: Meta,
    snap: Snapshot,
    tunnels: Vec<Tunnel>,
    sessions: Vec<Session>,
) -> Value {
    serde_json::to_value(build(meta, &snap, &tunnels, &sessions)).unwrap()
}

#[test]
fn serializes_camel_case_keys() {
    let snap = Snapshot::from([("https://w.example.com".into(), ok_server())]);
    let state = state_json(meta(), snap, vec![]);

    assert_eq!(state["appVersion"], json!("0.1.0"));
    assert_eq!(state["pollError"], Value::Null);
    assert_eq!(state["pollSeconds"], json!(60));
    assert_eq!(state["autostartAvailable"], json!(true));
    assert_eq!(state["lightweight"], json!(false));
    assert_eq!(state["logging"], json!(true));
    assert_eq!(
        state["mcp"],
        json!({
            "enabled": false,
            "port": 43188,
            "url": "http://127.0.0.1:43188/mcp",
            "state": "off",
            "error": null
        })
    );
    assert!(state.get("defaultServer").is_none());
    assert_eq!(state["auth"], Value::Null);
    assert_eq!(state["orgs"], Value::Null);
    assert_eq!(state["werbot"]["state"], json!("ready"));
    assert_eq!(state["werbot"]["path"], json!("/opt/werbot"));
    assert_eq!(state["werbot"]["version"], json!("werbot 1.2.0 (commit x)"));
    assert_eq!(state["werbot"]["message"], Value::Null);
    let server = &state["servers"][0];
    assert_eq!(server["tokenExpires"], json!("2026-12-04T12:00:00Z"));
    assert_eq!(server["certificateExpires"], json!("2026-12-11T12:00:00Z"));
    assert_eq!(server["toApprove"], json!([]));
    assert_eq!(server["resources"][0]["type"], json!("ssh"));
    assert_eq!(
        server["resources"][0]["gateway"],
        json!("gw.example.com:2222")
    );
    assert_eq!(
        server["resources"][0]["actions"],
        json!(["connect", "terminal"])
    );
}

#[test]
fn orgs_state_serializes_camel_case() {
    let mut base = meta();
    base.orgs = Some(crate::orgs::OrgsView::loaded(
        "https://w.example.com",
        crate::cli::Organizations {
            organizations: vec![crate::cli::Organization {
                id: "org-1".into(),
                name: "Acme".into(),
                role: "owner".into(),
                state: "active".into(),
                current: true,
            }],
            restricted: true,
        },
    ));
    let state = state_json(base, Snapshot::new(), vec![]);
    assert_eq!(
        state["orgs"],
        json!({
            "server": "https://w.example.com",
            "loading": false,
            "restricted": true,
            "error": null,
            "organizations": [
                {"id": "org-1", "name": "Acme", "role": "owner", "current": true}
            ]
        })
    );
}

#[test]
fn auth_state_serializes_camel_case_with_mode_and_org() {
    let mut base = meta();
    base.auth = Some(crate::login::Auth::switch(
        "https://w.example.com",
        "org-1",
        Some("Acme".into()),
    ));
    let state = state_json(base, Snapshot::new(), vec![]);
    assert_eq!(
        state["auth"],
        json!({
            "server": "https://w.example.com",
            "phase": "waiting",
            "url": null,
            "error": null,
            "mode": "switch",
            "org": "org-1",
            "orgName": "Acme"
        })
    );
}

#[test]
fn maps_server_states() {
    let mut expired = ok_server();
    expired.expired = true;
    let mut failed = ok_server();
    failed.error = Some("boom".into());

    let snap = Snapshot::from([
        ("https://a.example.com".into(), ok_server()),
        ("https://b.example.com".into(), expired),
        ("https://c.example.com".into(), failed),
    ]);
    let state = state_json(meta(), snap, vec![]);
    let states: Vec<&str> = state["servers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|server| server["state"].as_str().unwrap())
        .collect();
    assert_eq!(states, ["ok", "expired", "error"]);
    assert_eq!(state["servers"][0]["organization"], json!("acme"));
}

#[test]
fn serializes_terminal_selection_and_options() {
    let mut base = meta();
    base.terminal = "iterm2".into();
    base.terminal_options = vec![
        TerminalOptionView {
            id: "default".into(),
            label: "Terminal".into(),
        },
        TerminalOptionView {
            id: "iterm2".into(),
            label: "iTerm2".into(),
        },
    ];
    let state = state_json(base, Snapshot::new(), vec![]);
    assert_eq!(state["terminal"], json!("iterm2"));
    assert_eq!(
        state["terminalOptions"],
        json!([
            {"id": "default", "label": "Terminal"},
            {"id": "iterm2", "label": "iTerm2"}
        ])
    );
}

#[test]
fn marks_resources_with_running_tunnels() {
    let snap = Snapshot::from([("https://w.example.com".into(), ok_server())]);
    let tunnels = vec![Tunnel {
        id: 1,
        server: "https://w.example.com".into(),
        resource: "web".into(),
        addr: Some("127.0.0.1:3999".into()),
        protocol: Protocol::Tcp,
        command: None,
    }];
    let state = state_json(meta(), snap, tunnels);
    assert_eq!(
        state["servers"][0]["resources"][0]["connected"],
        json!(true)
    );
}

#[test]
fn ignores_tunnels_on_other_servers() {
    let snap = Snapshot::from([("https://w.example.com".into(), ok_server())]);
    let tunnels = vec![Tunnel {
        id: 1,
        server: "https://other.example.com".into(),
        resource: "web".into(),
        addr: None,
        protocol: Protocol::Tcp,
        command: None,
    }];
    let state = state_json(meta(), snap, tunnels);
    assert_eq!(
        state["servers"][0]["resources"][0]["connected"],
        json!(false)
    );
}

#[test]
fn ignores_tunnels_for_other_resources() {
    let snap = Snapshot::from([("https://w.example.com".into(), ok_server())]);
    let tunnels = vec![Tunnel {
        id: 1,
        server: "https://w.example.com".into(),
        resource: "pg".into(),
        addr: None,
        protocol: Protocol::Tcp,
        command: None,
    }];
    let state = state_json(meta(), snap, tunnels);
    assert_eq!(
        state["servers"][0]["resources"][0]["connected"],
        json!(false)
    );
}

#[test]
fn tunnels_keep_null_addresses() {
    let tunnels = vec![
        Tunnel {
            id: 1,
            server: "https://w.example.com".into(),
            resource: "pg".into(),
            addr: None,
            protocol: Protocol::Tcp,
            command: None,
        },
        Tunnel {
            id: 2,
            server: "https://w.example.com".into(),
            resource: "web".into(),
            addr: Some("127.0.0.1:3999".into()),
            protocol: Protocol::Tcp,
            command: None,
        },
    ];
    let state = state_json(meta(), Snapshot::new(), tunnels);
    assert_eq!(state["tunnels"][0]["addr"], Value::Null);
    assert_eq!(state["tunnels"][1]["addr"], json!("127.0.0.1:3999"));
}

#[test]
fn tunnels_serialize_protocol_and_command() {
    let tunnels = vec![
        Tunnel {
            id: 1,
            server: "https://w.example.com".into(),
            resource: "pg".into(),
            addr: None,
            protocol: Protocol::Tcp,
            command: None,
        },
        Tunnel {
            id: 2,
            server: "https://w.example.com".into(),
            resource: "portal".into(),
            addr: Some("http://127.0.0.1:46100".into()),
            protocol: Protocol::Http,
            command: Some("curl -H \"X-Werbot-Session: abc\" http://127.0.0.1:46100".into()),
        },
    ];
    let state = state_json(meta(), Snapshot::new(), tunnels);
    assert_eq!(state["tunnels"][0]["protocol"], json!("tcp"));
    assert_eq!(state["tunnels"][0]["command"], Value::Null);
    assert_eq!(state["tunnels"][1]["protocol"], json!("http"));
    assert_eq!(
        state["tunnels"][1]["command"],
        json!("curl -H \"X-Werbot-Session: abc\" http://127.0.0.1:46100")
    );
}

#[test]
fn empty_lists_serialize_as_arrays() {
    let state = state_json(meta(), Snapshot::new(), vec![]);
    assert_eq!(state["servers"], json!([]));
    assert_eq!(state["tunnels"], json!([]));
    assert_eq!(state["sessions"], json!([]));
    assert_eq!(state["history"], json!([]));
    assert_eq!(state["loading"], json!(false));
    assert_eq!(state["refreshing"], json!(false));
}

#[test]
fn serializes_history_with_camel_case_times() {
    let mut meta = meta();
    meta.history = vec![
        crate::history::Entry {
            server: "https://w.example.com".into(),
            resource: "web".into(),
            action: crate::history::Action::Open,
            started_at: 1_700_000_000,
            ended_at: 1_700_000_030,
            status: crate::history::Status::Completed,
        },
        crate::history::Entry {
            server: "https://werbot.net".into(),
            resource: "api".into(),
            action: crate::history::Action::Tunnel,
            started_at: 1_700_000_100,
            ended_at: 1_700_000_090,
            status: crate::history::Status::Error,
        },
        crate::history::Entry {
            server: "https://w.example.com".into(),
            resource: "cluster".into(),
            action: crate::history::Action::Kube,
            started_at: 1_700_000_200,
            ended_at: 1_700_000_260,
            status: crate::history::Status::Completed,
        },
    ];
    let state = state_json(meta, Snapshot::new(), vec![]);
    assert_eq!(
        state["history"][0],
        json!({
            "server": "https://w.example.com",
            "resource": "web",
            "action": "open",
            "startedAt": 1_700_000_000,
            "endedAt": 1_700_000_030,
            "status": "completed"
        })
    );
    assert_eq!(state["history"][1]["action"], json!("tunnel"));
    assert_eq!(state["history"][1]["status"], json!("error"));
    assert_eq!(state["history"][1]["endedAt"], json!(1_700_000_090));
    assert_eq!(state["history"][2]["action"], json!("kube"));
    assert_eq!(state["history"][2]["resource"], json!("cluster"));
}

#[test]
fn serializes_sessions_with_camel_case_start_time() {
    let sessions = vec![
        Session {
            id: 1,
            server: "https://w.example.com".into(),
            resource: "web".into(),
            action: SessionAction::Open,
            started_at: 1_700_000_000,
        },
        Session {
            id: 2,
            server: "https://werbot.net".into(),
            resource: "api".into(),
            action: SessionAction::Request,
            started_at: 1_700_000_060,
        },
        Session {
            id: 3,
            server: "https://w.example.com".into(),
            resource: "cluster".into(),
            action: SessionAction::KubeLogin,
            started_at: 1_700_000_120,
        },
    ];

    let state = state_json_with_sessions(meta(), Snapshot::new(), vec![], sessions);
    assert_eq!(
        state["sessions"][0],
        json!({
            "id": 1,
            "server": "https://w.example.com",
            "resource": "web",
            "action": "open",
            "startedAt": 1_700_000_000
        })
    );
    assert_eq!(state["sessions"][1]["action"], json!("request"));
    assert_eq!(state["sessions"][1]["startedAt"], json!(1_700_000_060));
    assert_eq!(state["sessions"][2]["action"], json!("kube_login"));
    assert_eq!(state["sessions"][2]["resource"], json!("cluster"));
}

#[test]
fn theme_is_lowercase() {
    let mut meta = meta();
    meta.theme = Theme::Dark;
    assert_eq!(
        state_json(meta, Snapshot::new(), vec![])["theme"],
        json!("dark")
    );
}

#[test]
fn serializes_logs() {
    let mut meta = meta();
    meta.log_path = Some("/tmp/werbot-tray.log".into());
    meta.logs = vec![crate::log::Entry {
        ts: 1_700_000_000,
        level: crate::log::Level::Warn,
        message: "poll failed".into(),
    }];

    let state = state_json(meta, Snapshot::new(), vec![]);
    assert_eq!(state["logPath"], json!("/tmp/werbot-tray.log"));
    assert_eq!(
        state["logs"][0],
        json!({"ts": 1_700_000_000, "level": "warn", "message": "poll failed"})
    );
}

#[test]
fn serializes_mcp_states() {
    for (mcp_state, label) in [
        (McpState::Off, "off"),
        (McpState::Running, "running"),
        (McpState::Error, "error"),
    ] {
        let mut meta = meta();
        meta.mcp.enabled = true;
        meta.mcp.state = mcp_state;
        meta.mcp.error = (mcp_state == McpState::Error).then(|| "boom".into());
        let state = state_json(meta, Snapshot::new(), vec![]);
        assert_eq!(state["mcp"]["state"], json!(label));
        assert_eq!(state["mcp"]["enabled"], json!(true));
        assert_eq!(state["mcp"]["port"], json!(43188));
        assert_eq!(state["mcp"]["url"], json!("http://127.0.0.1:43188/mcp"));
        assert_eq!(
            state["mcp"]["error"],
            if mcp_state == McpState::Error {
                json!("boom")
            } else {
                Value::Null
            }
        );
    }
}

#[test]
fn app_update_serializes_exactly_three_keys() {
    let state = state_json(meta(), Snapshot::new(), vec![]);
    let update = &state["appUpdate"];
    assert_eq!(update["state"], json!("idle"));
    assert_eq!(update["version"], Value::Null);
    assert_eq!(update["message"], Value::Null);
    assert_eq!(update.as_object().unwrap().len(), 3);
}
