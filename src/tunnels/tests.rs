#[cfg(unix)]
use std::path::PathBuf;
#[cfg(unix)]
use std::sync::mpsc::{Receiver, channel};
#[cfg(unix)]
use std::time::Duration;

use super::*;

#[test]
fn parse_ready_tcp() {
    assert_eq!(
        parse_ready("pg → 127.0.0.1:5432 (tcp)"),
        Some(("pg".to_string(), "127.0.0.1:5432".to_string()))
    );
}

#[test]
fn parse_ready_udp() {
    assert_eq!(
        parse_ready("pg → 127.0.0.1:5432 (udp)"),
        Some(("pg".to_string(), "127.0.0.1:5432".to_string()))
    );
}

#[test]
fn parse_ready_garbage() {
    assert_eq!(parse_ready("connecting to pg"), None);
}

#[test]
fn parse_ready_missing_port() {
    assert_eq!(parse_ready("pg → 127.0.0.1 (tcp)"), None);
}

#[cfg(unix)]
fn script(name: &str, body: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;

    let path = std::env::temp_dir().join(format!(
        "werbot-tray-tunnel-{name}-{}.sh",
        std::process::id()
    ));
    std::fs::write(&path, body).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[cfg(unix)]
fn recv(events: &Receiver<TunnelEvent>) -> TunnelEvent {
    events
        .recv_timeout(Duration::from_secs(5))
        .expect("tunnel event")
}

#[cfg(unix)]
fn cli(name: &str, body: &str) -> Cli {
    Cli::new(script(name, body))
}

#[cfg(unix)]
#[test]
fn ready_then_stop() {
    let cli = cli(
        "ready",
        "#!/bin/sh\necho 'pg → 127.0.0.1:5432 (tcp)'\ntrap 'exit 0' INT\nwhile true; do sleep 0.1; done\n",
    );
    let (sender, events) = channel();
    let mut tunnels = Tunnels::new(move |event| sender.send(event).unwrap());

    let id = tunnels.start(&cli, "https://w.example.com", "pg").unwrap();
    match recv(&events) {
        TunnelEvent::Ready { id: ready_id, addr } => {
            assert_eq!(ready_id, id);
            assert_eq!(addr, "127.0.0.1:5432");
        }
        other => panic!("expected Ready, got {other:?}"),
    }
    assert_eq!(tunnels.list().len(), 1);

    tunnels.stop(id);
    let closed = recv(&events);
    assert!(matches!(closed, TunnelEvent::Closed { id: closed_id, .. } if closed_id == id));
    assert_eq!(tunnels.on_event(&closed), None);
    assert!(tunnels.list().is_empty());
}

#[cfg(unix)]
#[test]
fn exits_before_ready() {
    let cli = cli(
        "early-exit",
        "#!/bin/sh\necho 'werbot: pg: refused by the gateway' >&2\nexit 1\n",
    );
    let (sender, events) = channel();
    let mut tunnels = Tunnels::new(move |event| sender.send(event).unwrap());

    let id = tunnels.start(&cli, "https://w.example.com", "pg").unwrap();
    let closed = recv(&events);
    let TunnelEvent::Closed {
        id: closed_id,
        last_stderr,
    } = &closed
    else {
        panic!("expected Closed, got {closed:?}");
    };
    assert_eq!(*closed_id, id);
    assert_eq!(last_stderr, "werbot: pg: refused by the gateway");
    assert_eq!(
        tunnels.on_event(&closed),
        Some((
            "pg".to_string(),
            "werbot: pg: refused by the gateway".to_string()
        ))
    );
    assert!(tunnels.list().is_empty());
}
