use super::*;

#[test]
fn parses_ls_fixture() {
    let doc: ResourcesDoc = parse(include_str!("../../tests/fixtures/ls.json")).unwrap();
    assert_eq!(
        doc.resources,
        vec![
            Resource {
                name: "pg".into(),
                kinds: vec!["stream".into()],
                access: "yes".into(),
                requestable: false,
                resource_type: Some("postgres".into()),
                gateway: Some("gw.example.com:2222".into()),
            },
            Resource {
                name: "web".into(),
                kinds: vec![],
                access: "request".into(),
                requestable: true,
                resource_type: Some("http".into()),
                gateway: Some("wss://gw.example.com/v1/ssh".into()),
            },
        ]
    );
}

#[test]
fn parses_1_3_ls_fixture() {
    let doc: ResourcesDoc = parse(include_str!("../../tests/fixtures/ls_1_3.json")).unwrap();
    let entry = |name: &str, kind: &str, kinds: &[&str], access: &str, gateway: &str| Resource {
        name: name.into(),
        kinds: kinds.iter().map(|k| k.to_string()).collect(),
        access: access.into(),
        requestable: false,
        resource_type: Some(kind.into()),
        gateway: Some(gateway.into()),
    };
    assert_eq!(
        doc.resources,
        vec![
            entry(
                "portal",
                "site",
                &["http", "stream"],
                "yes",
                "gw.example.com:443"
            ),
            entry(
                "prod",
                "kubernetes",
                &["http", "stream"],
                "yes",
                "gw.example.com:443"
            ),
            entry("gcp", "gcp_console", &[], "yes", ""),
            entry("azure", "azure_portal", &[], "yes", ""),
            entry("web", "site", &["http", "stream"], "no", ""),
        ]
    );
}

#[test]
fn parses_org_list_fixture() {
    let doc: Organizations = parse(include_str!("../../tests/fixtures/org_list.json")).unwrap();
    assert_eq!(
        doc,
        Organizations {
            organizations: vec![
                Organization {
                    id: "org-1".into(),
                    name: "Acme".into(),
                    role: "owner".into(),
                    state: "active".into(),
                    current: true,
                },
                Organization {
                    id: "org-2".into(),
                    name: "Beta".into(),
                    role: "member".into(),
                    state: "active".into(),
                    current: false,
                },
            ],
            restricted: false,
        }
    );
}

#[test]
fn parses_restricted_org_list_fixture() {
    let doc: Organizations = parse(include_str!(
        "../../tests/fixtures/org_list_restricted.json"
    ))
    .unwrap();
    assert!(doc.restricted);
    assert_eq!(doc.organizations.len(), 1);
    assert_eq!(doc.organizations[0].state, "suspended");
}

#[test]
fn organization_fields_default() {
    let doc: Organizations = parse(r#"{"organizations":[{"id":"o","name":"N"}]}"#).unwrap();
    assert_eq!(
        doc,
        Organizations {
            organizations: vec![Organization {
                id: "o".into(),
                name: "N".into(),
                role: String::new(),
                state: String::new(),
                current: false,
            }],
            restricted: false,
        }
    );
}

#[cfg(unix)]
#[test]
fn organizations_runs_org_list() {
    let path = script(
        "organizations",
        "#!/bin/sh\n\
if [ \"$1\" = org ] && [ \"$2\" = list ] && [ \"$3\" = --json ] && [ \"$WERBOT_SERVER\" = https://w.example.com ]; then\n\
  printf '%s' '{\"organizations\":[{\"id\":\"org-1\",\"name\":\"Acme\",\"role\":\"owner\",\"state\":\"active\",\"current\":true}],\"restricted\":false}'\n\
else\n\
  echo 'werbot: bad args' >&2\n\
  exit 1\n\
fi\n",
    );
    let orgs = Cli::new(path)
        .organizations("https://w.example.com")
        .unwrap();
    assert_eq!(orgs.organizations[0].name, "Acme");
    assert!(orgs.organizations[0].current);
}

#[test]
fn parses_requests_fixture() {
    let doc: RequestsDoc = parse(include_str!("../../tests/fixtures/requests.json")).unwrap();
    assert_eq!(
        doc.requests,
        vec![Request {
            id: "019a0000-0000-7000-8000-000000000001".into(),
            resource: "pg".into(),
            requester: "bob".into(),
            status: "pending".into(),
        }]
    );
}

#[test]
fn parses_status_all_fixture() {
    let doc: ProfilesDoc = parse(include_str!("../../tests/fixtures/status_all.json")).unwrap();
    let states: Vec<&str> = doc.profiles.iter().map(|p| p.state.as_str()).collect();
    assert_eq!(states, ["ok", "expired", "error"]);
    assert_eq!(doc.profiles[2].error.as_deref(), Some("connection refused"));
}

#[test]
fn parses_profile_metadata() {
    let doc: ProfilesDoc = parse(include_str!("../../tests/fixtures/status_all.json")).unwrap();
    assert_eq!(doc.profiles[0].organization.as_deref(), Some("acme"));
    assert_eq!(
        doc.profiles[0].token_expires.as_deref(),
        Some("2026-12-04T12:00:00Z")
    );
    assert_eq!(doc.profiles[1].organization, None);
}

#[test]
fn parses_resource_metadata() {
    let doc: ResourcesDoc = parse(include_str!("../../tests/fixtures/ls.json")).unwrap();
    assert_eq!(doc.resources[0].resource_type.as_deref(), Some("postgres"));
    assert_eq!(
        doc.resources[0].gateway.as_deref(),
        Some("gw.example.com:2222")
    );
    assert_eq!(doc.resources[1].resource_type.as_deref(), Some("http"));
}

#[test]
fn classify_session_expired() {
    assert_eq!(
        classify("werbot: session expired or revoked; run werbot login\n"),
        CliError::SessionExpired
    );
}

#[test]
fn classify_last_line() {
    assert_eq!(
        classify("a\nwerbot: boom\n"),
        CliError::Failed("boom".to_string())
    );
}

#[test]
fn classify_profile_changed() {
    assert_eq!(
        classify(
            "werbot: the saved profile now belongs to another organization or user (a login ran meanwhile); start the command again\n"
        ),
        CliError::Failed(
            "the saved profile now belongs to another organization or user (a login ran meanwhile); start the command again"
                .to_string()
        )
    );
}

#[test]
fn classify_relay_error() {
    assert_eq!(
        classify("werbot: relay: connection refused\n"),
        CliError::Failed("relay: connection refused".to_string())
    );
}

#[test]
fn check_version_rules() {
    let min = MIN_WERBOT;
    assert!(check_version("werbot 1.3.0 (commit x, built y)", min, false).is_ok());
    assert!(check_version("werbot v1.3.1 (commit x)", min, false).is_ok());
    assert!(check_version("werbot 1.3.0-rc.1 (commit x)", min, false).is_ok());
    let err = check_version("werbot 1.2.0 (commit x)", min, false).unwrap_err();
    assert!(err.contains("1.3.0"), "{err}");
    let err = check_version("werbot 1.1.1 (commit x)", min, false).unwrap_err();
    assert!(err.contains("1.3.0"), "{err}");
    assert!(check_version("werbot dev (commit x)", min, true).is_ok());
    assert!(check_version("werbot dev (commit x)", min, false).is_err());
    assert!(check_version("garbage", min, false).is_err());
}

#[cfg(unix)]
fn script(name: &str, body: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;

    let path =
        std::env::temp_dir().join(format!("werbot-tray-cli-{name}-{}.sh", std::process::id()));
    std::fs::write(&path, body).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[cfg(unix)]
#[test]
fn run_reports_failure() {
    let cli = Cli::new(script(
        "failure",
        "#!/bin/sh\necho \"werbot: boom\" >&2\nexit 1\n",
    ));
    assert_eq!(
        cli.run(None, &[]),
        Err(CliError::Failed("boom".to_string()))
    );
}

#[cfg(unix)]
#[test]
fn run_sets_server_env() {
    let cli = Cli::new(script("env", "#!/bin/sh\nprintf '%s' \"$WERBOT_SERVER\"\n"));
    assert_eq!(
        cli.run(Some("https://w.example.com"), &[]),
        Ok("https://w.example.com".to_string())
    );
}

#[cfg(unix)]
#[test]
fn run_times_out() {
    let cli = Cli::new(script("timeout", "#!/bin/sh\nexec sleep 5\n"));
    let started = std::time::Instant::now();
    assert_eq!(
        cli.run_with_timeout(None, &[], std::time::Duration::from_millis(100)),
        Err(CliError::Failed("timed out".to_string()))
    );
    assert!(started.elapsed() < std::time::Duration::from_secs(2));
}

// Linux refuses to exec a script while a process still holds it open for
// writing (ETXTBSY); the retry lets a just-written helper settle.
#[cfg(target_os = "linux")]
#[test]
fn spawn_retries_a_busy_script() {
    let path = script("busy", "#!/bin/sh\nexit 0\n");
    let file = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
    let release = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(60));
        drop(file);
    });
    assert_eq!(Cli::new(path).run(None, &[]), Ok(String::new()));
    release.join().unwrap();
}

#[test]
fn auth_outlives_poll() {
    assert!(AUTH_TIMEOUT > CALL_TIMEOUT);
}

#[test]
fn wait_backoff_grows_and_caps() {
    let step = Duration::from_millis(25);
    assert_eq!(next_wait(step, WAIT_MAX), Duration::from_millis(50));
    assert_eq!(
        next_wait(Duration::from_millis(200), WAIT_MAX),
        Duration::from_millis(250)
    );
    assert_eq!(next_wait(WAIT_MAX, WAIT_MAX), WAIT_MAX);
}

#[test]
fn status_allows_many_servers() {
    assert!(STATUS_TIMEOUT >= Duration::from_secs(15 * 20));
}
