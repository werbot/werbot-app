use super::*;

fn resource(name: &str, kinds: &[&str], access: &str, requestable: bool) -> Resource {
    typed(name, None, kinds, access, requestable)
}

fn typed(
    name: &str,
    resource_type: Option<&str>,
    kinds: &[&str],
    access: &str,
    requestable: bool,
) -> Resource {
    Resource {
        name: name.into(),
        kinds: kinds.iter().map(|kind| kind.to_string()).collect(),
        access: access.into(),
        requestable,
        resource_type: resource_type.map(str::to_string),
        gateway: None,
    }
}

#[test]
fn site_gets_connect_then_open_web() {
    assert_eq!(
        resource_actions(&typed(
            "portal",
            Some("site"),
            &["http", "stream"],
            "yes",
            false
        )),
        vec![ResourceAction::Connect, ResourceAction::OpenWeb]
    );
}

#[test]
fn kubernetes_gets_connect_then_kube_login() {
    assert_eq!(
        resource_actions(&typed(
            "prod",
            Some("kubernetes"),
            &["http", "stream"],
            "yes",
            false
        )),
        vec![ResourceAction::Connect, ResourceAction::KubeLogin]
    );
}

#[test]
fn cloud_consoles_get_open_web_only() {
    for kind in ["gcp_console", "azure_portal"] {
        assert_eq!(
            resource_actions(&typed("console", Some(kind), &[], "yes", false)),
            vec![ResourceAction::OpenWeb]
        );
    }
}

#[test]
fn site_without_access_gets_nothing() {
    assert_eq!(
        resource_actions(&typed(
            "web",
            Some("site"),
            &["http", "stream"],
            "no",
            false
        )),
        vec![]
    );
}

#[test]
fn terminal_only_gets_terminal() {
    assert_eq!(
        resource_actions(&resource("pg", &["terminal"], "yes", false)),
        vec![ResourceAction::Terminal]
    );
}

#[test]
fn stream_gets_connect_then_terminal() {
    assert_eq!(
        resource_actions(&resource("pg", &["stream"], "yes", false)),
        vec![ResourceAction::Connect, ResourceAction::Terminal]
    );
}

#[test]
fn datagram_gets_connect_only() {
    assert_eq!(
        resource_actions(&resource("pg", &["datagram"], "yes", false)),
        vec![ResourceAction::Connect]
    );
}

#[test]
fn exec_gets_terminal() {
    assert_eq!(
        resource_actions(&resource("pg", &["exec"], "yes", false)),
        vec![ResourceAction::Terminal]
    );
}

#[test]
fn requestable_request_gets_request() {
    assert_eq!(
        resource_actions(&resource("pg", &[], "request", true)),
        vec![ResourceAction::Request]
    );
}

#[test]
fn non_requestable_request_gets_nothing() {
    assert_eq!(
        resource_actions(&resource("pg", &[], "request", false)),
        vec![]
    );
}

#[test]
fn no_access_gets_nothing() {
    assert_eq!(
        resource_actions(&resource("pg", &["terminal"], "no", false)),
        vec![]
    );
}

#[test]
fn invalid_name_gets_nothing() {
    assert_eq!(
        resource_actions(&resource("PG; rm -rf ~", &["terminal"], "yes", false)),
        vec![]
    );
    assert_eq!(
        resource_actions(&resource("", &["terminal"], "yes", false)),
        vec![]
    );
}

#[test]
fn download_actions_use_snake_case_tags() {
    for (action, tag) in [
        (Action::DownloadWerbot, "download_werbot"),
        (Action::OpenReleases, "open_releases"),
    ] {
        assert_eq!(
            serde_json::to_value(&action).unwrap(),
            serde_json::json!({ "type": tag })
        );
        assert_eq!(
            serde_json::from_str::<Action>(&format!(r#"{{"type":"{tag}"}}"#)).unwrap(),
            action
        );
    }
}

#[test]
fn action_names_are_stable() {
    assert_eq!(ResourceAction::Terminal.as_str(), "terminal");
    assert_eq!(ResourceAction::Connect.as_str(), "connect");
    assert_eq!(ResourceAction::Request.as_str(), "request");
    assert_eq!(ResourceAction::OpenWeb.as_str(), "open_web");
    assert_eq!(ResourceAction::KubeLogin.as_str(), "kube_login");
    assert_eq!(Page::Servers.as_str(), "servers");
    assert_eq!(Page::Tunnels.as_str(), "tunnels");
    assert_eq!(Page::History.as_str(), "history");
    assert_eq!(Page::Logs.as_str(), "logs");
    assert_eq!(Page::Settings.as_str(), "settings");
}

#[test]
fn clear_history_action_decodes_and_authorizes() {
    let body = r#"{"type":"clear_history"}"#;
    assert_eq!(
        serde_json::from_str::<Action>(body).unwrap(),
        Action::ClearHistory
    );
    assert_eq!(
        serde_json::to_value(Action::ClearHistory).unwrap(),
        serde_json::json!({"type": "clear_history"})
    );
    assert!(
        crate::bridge::authorize(
            Action::ClearHistory,
            &crate::poll::Snapshot::new(),
            &[],
            &[]
        )
        .is_ok()
    );
}

#[test]
fn check_update_action_decodes_and_authorizes() {
    let body = r#"{"type":"check_app_update"}"#;
    assert_eq!(
        serde_json::from_str::<Action>(body).unwrap(),
        Action::CheckAppUpdate
    );
    assert_eq!(
        serde_json::to_value(Action::CheckAppUpdate).unwrap(),
        serde_json::json!({"type": "check_app_update"})
    );
    assert!(
        crate::bridge::authorize(
            Action::CheckAppUpdate,
            &crate::poll::Snapshot::new(),
            &[],
            &[]
        )
        .is_ok()
    );
    assert!(serde_json::from_str::<Action>(r#"{"type":"nope"}"#).is_err());
}

#[test]
fn download_update_action_decodes_and_authorizes() {
    let body = r#"{"type":"download_app_update"}"#;
    assert_eq!(
        serde_json::from_str::<Action>(body).unwrap(),
        Action::DownloadAppUpdate
    );
    assert_eq!(
        serde_json::to_value(Action::DownloadAppUpdate).unwrap(),
        serde_json::json!({"type": "download_app_update"})
    );
    assert!(
        crate::bridge::authorize(
            Action::DownloadAppUpdate,
            &crate::poll::Snapshot::new(),
            &[],
            &[]
        )
        .is_ok()
    );
}
