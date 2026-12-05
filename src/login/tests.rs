#[cfg(unix)]
use std::path::Path;

use super::*;

#[cfg(unix)]
fn stub(dir: &Path, body: &str) -> Cli {
    use std::os::unix::fs::PermissionsExt;

    let path = dir.join("werbot");
    std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    Cli::new(path)
}

#[cfg(unix)]
fn temp(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("werbot-login-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn normalize_adds_https_and_strips_trailing_slashes() {
    assert_eq!(normalize("werbot.net"), Ok(CLOUD.to_string()));
    assert_eq!(normalize(" https://werbot.net/ "), Ok(CLOUD.to_string()));
    assert_eq!(normalize("https://werbot.net//"), Ok(CLOUD.to_string()));
    assert_eq!(
        normalize("http://127.0.0.1:8080"),
        Ok("http://127.0.0.1:8080".to_string())
    );
}

#[test]
fn normalize_rejects_bad_servers() {
    for input in [
        "",
        "ftp://werbot.net",
        "https://werbot.net/api",
        "https://werbot.net?x=1",
    ] {
        assert!(normalize(input).is_err(), "{input}");
    }
}

#[test]
fn parses_both_sign_in_lines() {
    assert_eq!(
        parse_sign_in("Opening the browser to log in: https://w.example.com/oauth/authorize?a=1"),
        Some("https://w.example.com/oauth/authorize?a=1".to_string())
    );
    assert_eq!(
        parse_sign_in("Open this URL in a browser: http://127.0.0.1:8080/oauth/authorize"),
        Some("http://127.0.0.1:8080/oauth/authorize".to_string())
    );
    assert_eq!(parse_sign_in("Logged in to https://w.example.com"), None);
    assert_eq!(parse_sign_in("Opening the browser to log in: nope"), None);
}

#[test]
fn auth_transitions() {
    let mut auth = Auth::form(CLOUD);
    assert_eq!(auth.phase, Phase::Form);
    auth.fail("denied");
    assert_eq!(auth.phase, Phase::Error);
    assert_eq!(auth.error.as_deref(), Some("denied"));

    let auth = Auth::waiting("https://w.example.com".into());
    assert_eq!(auth.phase, Phase::Waiting);
    assert_eq!(auth.server, "https://w.example.com");
}

#[cfg(unix)]
#[test]
fn reports_url_then_success() {
    let dir = temp("url");
    let cli = stub(
        &dir,
        "echo 'Opening the browser to log in: https://w.example.com/oauth/authorize?x=1'",
    );
    let (tx, rx) = mpsc::channel();
    let job = spawn(cli, "https://w.example.com".into(), move |event| {
        tx.send(event).unwrap();
    });
    assert_eq!(
        rx.recv_timeout(Duration::from_secs(5)).unwrap(),
        Event::Url("https://w.example.com/oauth/authorize?x=1".into())
    );
    assert_eq!(
        rx.recv_timeout(Duration::from_secs(5)).unwrap(),
        Event::Done(Ok(()))
    );
    drop(job);
}

#[cfg(unix)]
#[test]
fn reports_cli_failure() {
    let dir = temp("fail");
    let cli = stub(&dir, "echo 'werbot: login failed: denied' >&2; exit 1");
    let (tx, rx) = mpsc::channel();
    let job = spawn(cli, "https://w.example.com".into(), move |event| {
        tx.send(event).unwrap();
    });
    assert_eq!(
        rx.recv_timeout(Duration::from_secs(5)).unwrap(),
        Event::Done(Err("login failed: denied".into()))
    );
    drop(job);
}

#[cfg(unix)]
#[test]
fn cancel_stops_the_child_without_done() {
    let dir = temp("cancel");
    let cli = stub(&dir, "sleep 10");
    let (tx, rx) = mpsc::channel();
    let job = spawn(cli, "https://w.example.com".into(), move |event| {
        tx.send(event).unwrap();
    });
    std::thread::sleep(Duration::from_millis(150));
    drop(job);
    assert!(rx.recv_timeout(Duration::from_millis(500)).is_err());
}

#[cfg(unix)]
#[test]
fn timeout_kills_the_child_and_reports() {
    let dir = temp("timeout");
    let cli = stub(&dir, "sleep 10");
    let (tx, rx) = mpsc::channel();
    let job = spawn_with_timeout(
        cli,
        "https://w.example.com".into(),
        Duration::from_millis(150),
        move |event| {
            tx.send(event).unwrap();
        },
    );
    assert_eq!(
        rx.recv_timeout(Duration::from_secs(5)).unwrap(),
        Event::Done(Err("sign-in timed out".into()))
    );
    drop(job);
}
