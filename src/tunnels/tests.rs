use std::collections::HashSet;
#[cfg(unix)]
use std::path::PathBuf;
#[cfg(unix)]
use std::sync::mpsc::{Receiver, channel};
#[cfg(unix)]
use std::time::{Duration, Instant};

use super::*;

#[test]
fn pick_port_maps_values_into_the_configured_range() {
    let used = HashSet::from([PORT_MIN]);
    let mut values = [0_u32, 1, 2].into_iter();
    let port = pick_port(
        &used,
        || Ok(values.next().unwrap()),
        |port| port != PORT_MIN + 1,
    )
    .unwrap();
    assert_eq!(port, PORT_MIN + 2);

    let mut values = [899_u32].into_iter();
    let port = pick_port(&HashSet::new(), || Ok(values.next().unwrap()), |_| true).unwrap();
    assert_eq!(port, PORT_MAX);
}

#[test]
fn pick_port_skips_out_of_range_random_values() {
    let mut values = [u32::MAX, 0].into_iter();
    let port = pick_port(&HashSet::new(), || Ok(values.next().unwrap()), |_| true).unwrap();
    assert_eq!(port, PORT_MIN);
}

#[test]
fn pick_port_fails_when_all_ports_are_used() {
    let used: HashSet<u16> = (PORT_MIN..=PORT_MAX).collect();
    let err = pick_port(&used, || Ok(0), |_| true).unwrap_err();
    assert!(
        err.contains("no free local port"),
        "unexpected error: {err}"
    );
}

#[test]
fn local_port_available_rejects_a_bound_port() {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    assert!(!local_port_available(port));
}

fn ready(resource: &str, addr: &str, protocol: Protocol) -> Ready {
    Ready {
        resource: resource.to_string(),
        addr: addr.to_string(),
        protocol,
        command: None,
    }
}

#[test]
fn parse_ready_tcp() {
    assert_eq!(
        parse_ready("pg → 127.0.0.1:5432 (tcp)"),
        Some(ready("pg", "127.0.0.1:5432", Protocol::Tcp))
    );
}

#[test]
fn parse_ready_udp() {
    assert_eq!(
        parse_ready("pg → 127.0.0.1:5432 (udp)"),
        Some(ready("pg", "127.0.0.1:5432", Protocol::Udp))
    );
}

#[test]
fn parse_ready_http() {
    assert_eq!(
        parse_ready("portal → http://127.0.0.1:46100 (http)"),
        Some(ready("portal", "http://127.0.0.1:46100", Protocol::Http))
    );
    assert_eq!(parse_ready("portal → 127.0.0.1:46100 (http)"), None);
}

#[test]
fn parse_ready_kubernetes() {
    assert_eq!(
        parse_ready("cluster → 127.0.0.1:46200 (kubernetes)"),
        Some(ready("cluster", "127.0.0.1:46200", Protocol::Kubernetes))
    );
}

#[test]
fn parse_ready_garbage() {
    assert_eq!(parse_ready("connecting to pg"), None);
}

#[test]
fn parse_ready_rejects_bad_ports_and_protocols() {
    assert_eq!(parse_ready("pg → 127.0.0.1 (tcp)"), None);
    assert_eq!(parse_ready("pg → 127.0.0.1:0 (tcp)"), None);
    assert_eq!(parse_ready("portal → http://127.0.0.1:0 (http)"), None);
    assert_eq!(parse_ready("pg → 127.0.0.1:5432 (sctp)"), None);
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
fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !done() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[cfg(unix)]
#[test]
fn starts_tunnels_on_random_ports_in_range() {
    let log = std::env::temp_dir().join(format!(
        "werbot-tray-tunnel-ports-{}.log",
        std::process::id()
    ));
    let _ = std::fs::remove_file(&log);
    let cli = cli(
        "ports",
        &format!(
            "#!/bin/sh\necho \"$2\" >> '{}'\ntrap 'exit 0' INT\nwhile true; do sleep 0.1; done\n",
            log.display()
        ),
    );
    let (sender, _events) = channel();
    let mut tunnels = Tunnels::new(move |event| sender.send(event).unwrap());

    tunnels.start(&cli, "https://a.example.com", "pg").unwrap();
    tunnels.start(&cli, "https://b.example.com", "web").unwrap();
    wait_until("cli args", || {
        std::fs::read_to_string(&log).is_ok_and(|text| text.lines().count() == 2)
    });
    let text = std::fs::read_to_string(&log).unwrap();
    let mut ports = Vec::new();
    let mut resources = Vec::new();
    for line in text.lines() {
        let (port, resource) = line.split_once(':').expect("local_port:resource target");
        let port: u16 = port.parse().expect("numeric local port");
        assert!(
            (PORT_MIN..=PORT_MAX).contains(&port),
            "port out of range: {port}"
        );
        ports.push(port);
        resources.push(resource.to_string());
    }
    tunnels.stop_all();
    let _ = std::fs::remove_file(&log);

    resources.sort();
    assert_eq!(resources, ["pg", "web"]);
    assert_ne!(ports[0], ports[1]);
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
        TunnelEvent::Ready {
            id: ready_id,
            addr,
            protocol,
            command,
        } => {
            assert_eq!(ready_id, id);
            assert_eq!(addr, "127.0.0.1:5432");
            assert_eq!(protocol, Protocol::Tcp);
            assert_eq!(command, None);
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
fn rejects_duplicate_tunnel() {
    let marker = std::env::temp_dir().join(format!(
        "werbot-tray-tunnel-duplicate-{}.log",
        std::process::id()
    ));
    let _ = std::fs::remove_file(&marker);
    let cli = cli(
        "duplicate",
        &format!(
            "#!/bin/sh\necho started >> '{}'\ntrap 'exit 0' INT\nwhile true; do sleep 0.1; done\n",
            marker.display()
        ),
    );
    let (sender, _events) = channel();
    let mut tunnels = Tunnels::new(move |event| sender.send(event).unwrap());

    tunnels.start(&cli, "https://w.example.com", "pg").unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while !marker.exists() {
        assert!(
            std::time::Instant::now() < deadline,
            "first tunnel did not start"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    let err = tunnels
        .start(&cli, "https://w.example.com", "pg")
        .unwrap_err();

    assert_eq!(err, "tunnel pg is already running");
    assert_eq!(tunnels.list().len(), 1);
    tunnels.stop_all();
    assert_eq!(std::fs::read_to_string(&marker).unwrap().lines().count(), 1);
    let _ = std::fs::remove_file(&marker);
}

#[cfg(unix)]
#[test]
fn allows_distinct_tunnels() {
    let cli = cli(
        "distinct",
        "#!/bin/sh\ntrap 'exit 0' INT\nwhile true; do sleep 0.1; done\n",
    );
    let (sender, _events) = channel();
    let mut tunnels = Tunnels::new(move |event| sender.send(event).unwrap());

    tunnels.start(&cli, "https://a.example.com", "pg").unwrap();
    tunnels.start(&cli, "https://b.example.com", "pg").unwrap();
    tunnels.start(&cli, "https://a.example.com", "web").unwrap();

    assert_eq!(tunnels.list().len(), 3);
    tunnels.stop_all();
}

#[cfg(unix)]
#[test]
fn http_tunnel_captures_the_curl_command() {
    let cli = cli(
        "http",
        "#!/bin/sh\necho 'portal → http://127.0.0.1:46100 (http)'\necho 'curl -H \"X-Werbot-Session: abc\" http://127.0.0.1:46100'\ntrap 'exit 0' INT\nwhile true; do sleep 0.1; done\n",
    );
    let (sender, events) = channel();
    let mut tunnels = Tunnels::new(move |event| sender.send(event).unwrap());

    tunnels
        .start(&cli, "https://w.example.com", "portal")
        .unwrap();
    let event = recv(&events);
    match &event {
        TunnelEvent::Ready {
            addr,
            protocol,
            command,
            ..
        } => {
            assert_eq!(addr, "http://127.0.0.1:46100");
            assert_eq!(*protocol, Protocol::Http);
            assert_eq!(
                command.as_deref(),
                Some("curl -H \"X-Werbot-Session: abc\" http://127.0.0.1:46100")
            );
        }
        other => panic!("expected Ready, got {other:?}"),
    }
    assert_eq!(tunnels.on_event(&event), None);
    let tunnel = tunnels.list().pop().unwrap();
    assert_eq!(tunnel.protocol, Protocol::Http);
    assert_eq!(
        tunnel.command.as_deref(),
        Some("curl -H \"X-Werbot-Session: abc\" http://127.0.0.1:46100")
    );
    tunnels.stop_all();
}

#[cfg(unix)]
#[test]
fn kubernetes_tunnel_captures_the_kubectl_command() {
    let cli = cli(
        "k8s",
        "#!/bin/sh\necho 'cluster → 127.0.0.1:46200 (kubernetes)'\necho 'kubectl --kubeconfig \"/tmp/werbot.kubeconfig\" get pods'\ntrap 'exit 0' INT\nwhile true; do sleep 0.1; done\n",
    );
    let (sender, events) = channel();
    let mut tunnels = Tunnels::new(move |event| sender.send(event).unwrap());

    tunnels
        .start(&cli, "https://w.example.com", "cluster")
        .unwrap();
    match recv(&events) {
        TunnelEvent::Ready {
            addr,
            protocol,
            command,
            ..
        } => {
            assert_eq!(addr, "127.0.0.1:46200");
            assert_eq!(protocol, Protocol::Kubernetes);
            assert_eq!(
                command.as_deref(),
                Some("kubectl --kubeconfig \"/tmp/werbot.kubeconfig\" get pods")
            );
        }
        other => panic!("expected Ready, got {other:?}"),
    }
    tunnels.stop_all();
}

#[cfg(unix)]
#[test]
fn http_tunnel_ignores_a_later_or_unrelated_command_line() {
    let cli = cli(
        "http-later",
        "#!/bin/sh\necho 'portal → http://127.0.0.1:46100 (http)'\necho 'not a command'\necho 'curl -H \"X-Werbot-Session: abc\" http://127.0.0.1:46100'\ntrap 'exit 0' INT\nwhile true; do sleep 0.1; done\n",
    );
    let (sender, events) = channel();
    let mut tunnels = Tunnels::new(move |event| sender.send(event).unwrap());

    tunnels
        .start(&cli, "https://w.example.com", "portal")
        .unwrap();
    match recv(&events) {
        TunnelEvent::Ready { command, .. } => assert_eq!(command, None),
        other => panic!("expected Ready, got {other:?}"),
    }
    tunnels.stop_all();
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
