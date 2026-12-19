use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
#[cfg(unix)]
use std::path::Path;
use std::path::PathBuf;
#[cfg(unix)]
use std::sync::Barrier;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
#[cfg(unix)]
use std::time::Instant;

use serde_json::{Value, json};

use super::handler::{self, Shared};
use super::http::{self, MAX_BODY_BYTES, MAX_HEADER_BYTES, ReadError, Request, Response};
#[cfg(unix)]
use super::session::{self, RequestError};
use super::{McpServer, url};
use crate::cli::Cli;
use crate::state::McpState;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("werbot-tray-mcp-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[cfg(unix)]
fn fake_cli(dir: &Path) -> Cli {
    use std::os::unix::fs::PermissionsExt;

    let log = dir.join("events.log");
    let template = r#"#!/bin/sh
LOG=__LOG__
printf 'start %s %s\n' "$$" "$*" >> "$LOG"
while IFS= read -r line; do
  method=$(printf '%s' "$line" | sed -n 's/.*"method":"\([^"]*\)".*/\1/p')
  id=$(printf '%s' "$line" | sed -n 's/.*"id":\([^,}]*\).*/\1/p')
  case "$method" in
    initialize)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"protocolVersion":"2025-06-18","capabilities":{},"serverInfo":{"name":"fake","version":"1"}}}\n' "$id"
      ;;
    tools/list)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"tools":[]}}\n' "$id"
      ;;
    tools/call)
      case "$line" in
        *crash*) exit 7 ;;
        *silent*)
          printf 'silent-start\n' >> "$LOG"
          while IFS= read -r _; do :; done
          exit 0
          ;;
        *slow*)
          printf 'slow-start\n' >> "$LOG"
          sleep 0.5
          printf '{"jsonrpc":"2.0","id":%s,"result":{"content":[]}}\n' "$id"
          ;;
        *)
          printf '{"jsonrpc":"2.0","id":%s,"result":{"content":[]}}\n' "$id"
          ;;
      esac
      ;;
  esac
done
printf 'end %s\n' "$$" >> "$LOG"
"#;
    let script = template.replace("__LOG__", &crate::term::sh_quote(&log.to_string_lossy()));
    let path = dir.join("werbot");
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    Cli::new(path)
}

#[cfg(unix)]
fn paused_initialize_cli(dir: &Path) -> Cli {
    use std::os::unix::fs::PermissionsExt;

    let log = dir.join("events.log");
    let template = r#"#!/bin/sh
LOG=__LOG__
printf 'start %s %s\n' "$$" "$*" >> "$LOG"
while IFS= read -r line; do
  method=$(printf '%s' "$line" | sed -n 's/.*"method":"\([^"]*\)".*/\1/p')
  id=$(printf '%s' "$line" | sed -n 's/.*"id":\([^,}]*\).*/\1/p')
  case "$method" in
    initialize)
      printf 'init-paused\n' >> "$LOG"
      while :; do sleep 0.01; done
      ;;
    tools/list)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"tools":[]}}\n' "$id"
      ;;
  esac
done
printf 'end %s\n' "$$" >> "$LOG"
"#;
    let script = template.replace("__LOG__", &crate::term::sh_quote(&log.to_string_lossy()));
    let path = dir.join("werbot");
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    Cli::new(path)
}

#[cfg(unix)]
fn log_text(dir: &Path) -> String {
    std::fs::read_to_string(dir.join("events.log")).unwrap_or_default()
}

#[cfg(unix)]
fn starts(log: &str) -> Vec<(u32, String)> {
    log.lines()
        .filter_map(|line| line.strip_prefix("start "))
        .map(|rest| {
            let (pid, args) = rest.split_once(' ').unwrap_or((rest, ""));
            (pid.parse().unwrap(), args.to_string())
        })
        .collect()
}

#[cfg(unix)]
fn wait_for_log(dir: &Path, needle: &str) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if log_text(dir).contains(needle) {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("timed out waiting for {needle:?} in log");
}

#[cfg(unix)]
fn wait_for_pid_exit(pid: u32) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        let alive = std::process::Command::new("kill")
            .arg("-0")
            .arg(pid.to_string())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|status| status.success());
        if !alive {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("child {pid} still running");
}

struct SharedGuard(Arc<Shared>);

impl Drop for SharedGuard {
    fn drop(&mut self) {
        self.0.stop.store(true, Ordering::SeqCst);
        handler::stop_sessions(&self.0);
    }
}

fn test_shared(cli: Cli, port: u16) -> (Arc<Shared>, SharedGuard) {
    let shared = Arc::new(Shared {
        cli,
        port,
        sessions: Mutex::new(HashMap::new()),
        stop: AtomicBool::new(false),
    });
    (Arc::clone(&shared), SharedGuard(shared))
}

fn raw_post(path: &str, body: &[u8], headers: &[(&str, &str)]) -> Request {
    Request {
        method: "POST".into(),
        path: path.into(),
        headers: headers
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect(),
        body: body.to_vec(),
    }
}

fn post_json_headers(body: &Value, headers: &[(&str, &str)]) -> Request {
    let mut all = vec![("Content-Type", "application/json")];
    all.extend_from_slice(headers);
    let text = body.to_string();
    raw_post("/mcp", text.as_bytes(), &all)
}

fn json_post(body: &Value, session: Option<&str>) -> Request {
    match session {
        Some(id) => post_json_headers(body, &[("Mcp-Session-Id", id)]),
        None => post_json_headers(body, &[]),
    }
}

#[cfg(unix)]
fn delete_request(session: &str) -> Request {
    Request {
        method: "DELETE".into(),
        path: "/mcp".into(),
        headers: vec![("Mcp-Session-Id".into(), session.into())],
        body: Vec::new(),
    }
}

fn get_request(path: &str, headers: &[(&str, &str)]) -> Request {
    Request {
        method: "GET".into(),
        path: path.into(),
        headers: headers
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect(),
        body: Vec::new(),
    }
}

fn response_header<'a>(response: &'a Response, name: &str) -> Option<&'a str> {
    response
        .headers
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.as_str())
}

fn response_json(response: &Response) -> Value {
    serde_json::from_slice(&response.body).unwrap_or_else(|err| {
        panic!(
            "response body is not JSON: {err}: {}",
            String::from_utf8_lossy(&response.body)
        )
    })
}

#[cfg(unix)]
fn initialize_body() -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": {"name": "test", "version": "1"}
        }
    })
}

#[cfg(unix)]
fn initialize(shared: &Arc<Shared>) -> String {
    let response = handler::handle_request(&json_post(&initialize_body(), None), shared);
    assert_eq!(response.status, 200);
    let session = response_header(&response, "Mcp-Session-Id")
        .expect("missing session header")
        .to_string();
    assert_eq!(session.len(), 32);
    assert!(
        session
            .chars()
            .all(|ch| ch.is_ascii_digit() || ('a'..='f').contains(&ch))
    );
    session
}

#[test]
fn origin_check_rejects_remote_origin() {
    let dir = temp_dir("origin-remote");
    let (shared, _guard) = test_shared(Cli::new(dir.join("werbot")), 43188);

    for origin in [
        "http://evil.example",
        "http://127.0.0.1:43189",
        "https://localhost:43188",
    ] {
        let request = post_json_headers(&json!({}), &[("Origin", origin)]);
        let response = handler::handle_request(&request, &shared);
        assert_eq!(response.status, 403, "{origin}");
    }
}

#[test]
fn origin_check_allows_localhost_origin() {
    let dir = temp_dir("origin-local");
    let (shared, _guard) = test_shared(Cli::new(dir.join("werbot")), 43188);

    for origin in [
        "http://127.0.0.1:43188",
        "http://localhost:43188",
        "http://[::1]:43188",
    ] {
        let request = get_request("/mcp", &[("Origin", origin)]);
        let response = handler::handle_request(&request, &shared);
        assert_eq!(response.status, 405, "{origin}");
        assert_eq!(
            response_header(&response, "Allow"),
            Some("POST, DELETE"),
            "{origin}"
        );
    }
}

#[test]
fn routes_only_post_get_delete_on_mcp_path() {
    let dir = temp_dir("routes");
    let (shared, _guard) = test_shared(Cli::new(dir.join("werbot")), 43188);

    for path in ["/other", "/mcp?x=1"] {
        let request = raw_post(path, b"{}", &[("Content-Type", "application/json")]);
        let response = handler::handle_request(&request, &shared);
        assert_eq!(response.status, 404, "{path}");
    }

    let response = handler::handle_request(&get_request("/mcp", &[]), &shared);
    assert_eq!(response.status, 405);
    assert_eq!(response_header(&response, "Allow"), Some("POST, DELETE"));

    let put = Request {
        method: "PUT".into(),
        path: "/mcp".into(),
        headers: Vec::new(),
        body: Vec::new(),
    };
    assert_eq!(handler::handle_request(&put, &shared).status, 405);
}

#[test]
fn rejects_missing_content_type_and_bad_json() {
    let dir = temp_dir("content-type");
    let (shared, _guard) = test_shared(Cli::new(dir.join("werbot")), 43188);

    let response = handler::handle_request(&raw_post("/mcp", b"{}", &[]), &shared);
    assert_eq!(response.status, 415);

    let response = handler::handle_request(
        &raw_post("/mcp", b"not json", &[("Content-Type", "application/json")]),
        &shared,
    );
    assert_eq!(response.status, 400);
    let value = response_json(&response);
    assert_eq!(value["jsonrpc"], json!("2.0"));
    assert!(value["error"].is_object());
    assert_eq!(value["id"], Value::Null);

    let response = handler::handle_request(
        &raw_post(
            "/mcp",
            b"[]",
            &[("Content-Type", "application/json; charset=utf-8")],
        ),
        &shared,
    );
    assert_eq!(response.status, 400);
    assert!(response_json(&response)["error"].is_object());
}

#[cfg(unix)]
#[test]
fn initialize_requires_no_session_header_and_spawns_child() {
    let dir = temp_dir("initialize");
    let cli = fake_cli(&dir);
    let (shared, _guard) = test_shared(cli, 43188);

    let request = post_json_headers(&initialize_body(), &[("Mcp-Session-Id", "abc")]);
    let response = handler::handle_request(&request, &shared);
    assert_eq!(response.status, 400);
    assert!(starts(&log_text(&dir)).is_empty(), "must not spawn a child");

    let response = handler::handle_request(&json_post(&initialize_body(), None), &shared);
    assert_eq!(response.status, 200);
    let body = response_json(&response);
    assert!(body.get("result").is_some());
    assert_eq!(body["id"], json!(1));
    let session = response_header(&response, "Mcp-Session-Id")
        .unwrap()
        .to_string();
    assert_eq!(session.len(), 32);
    assert!(
        session
            .chars()
            .all(|ch| ch.is_ascii_digit() || ('a'..='f').contains(&ch))
    );
    let log = log_text(&dir);
    let starts = starts(&log);
    assert_eq!(starts.len(), 1);
    assert_eq!(starts[0].1, "mcp");
}

#[cfg(unix)]
#[test]
fn session_request_goes_to_same_child_and_notification_gets_202() {
    let dir = temp_dir("session-request");
    let cli = fake_cli(&dir);
    let (shared, _guard) = test_shared(cli, 43188);
    let first = initialize(&shared);

    let list = json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"});
    let response = handler::handle_request(&json_post(&list, Some(&first)), &shared);
    assert_eq!(response.status, 200);
    let value = response_json(&response);
    assert_eq!(value["id"], json!(2));
    assert!(value.get("result").is_some());
    assert_eq!(starts(&log_text(&dir)).len(), 1, "same child");

    let notification = json!({"jsonrpc": "2.0", "method": "notifications/initialized"});
    let response = handler::handle_request(&json_post(&notification, Some(&first)), &shared);
    assert_eq!(response.status, 202);
    assert!(response.body.is_empty());

    let second = initialize(&shared);
    assert_ne!(first, second);
    let starts = starts(&log_text(&dir));
    assert_eq!(starts.len(), 2);
    assert_ne!(starts[0].0, starts[1].0);
}

#[test]
fn missing_or_unknown_session_returns_400_and_404() {
    let dir = temp_dir("missing-session");
    let (shared, _guard) = test_shared(Cli::new(dir.join("werbot")), 43188);
    let list = json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"});

    let response = handler::handle_request(&json_post(&list, None), &shared);
    assert_eq!(response.status, 400);

    let response = handler::handle_request(
        &json_post(&list, Some("00000000000000000000000000000000")),
        &shared,
    );
    assert_eq!(response.status, 404);
}

#[cfg(unix)]
#[test]
fn delete_session_ends_child_and_then_404() {
    let dir = temp_dir("delete-session");
    let cli = fake_cli(&dir);
    let (shared, _guard) = test_shared(cli, 43188);
    let session = initialize(&shared);
    let pid = starts(&log_text(&dir))[0].0;

    let response = handler::handle_request(&delete_request(&session), &shared);
    assert_eq!(response.status, 204);
    assert!(response.body.is_empty());
    wait_for_log(&dir, &format!("end {pid}"));

    let list = json!({"jsonrpc": "2.0", "id": 3, "method": "tools/list"});
    let response = handler::handle_request(&json_post(&list, Some(&session)), &shared);
    assert_eq!(response.status, 404);
}

#[cfg(unix)]
#[test]
fn cancelled_notification_unblocks_pending_request() {
    let dir = temp_dir("cancel");
    let cli = fake_cli(&dir);
    let (shared, _guard) = test_shared(cli, 43188);
    let session = initialize(&shared);

    let pending_shared = Arc::clone(&shared);
    let pending_session = session.clone();
    let pending = std::thread::spawn(move || {
        let call = json!({
            "jsonrpc": "2.0",
            "id": 7,
            "method": "tools/call",
            "params": {"name": "slow", "arguments": {}}
        });
        handler::handle_request(&json_post(&call, Some(&pending_session)), &pending_shared)
    });
    wait_for_log(&dir, "slow-start");

    let cancel = json!({
        "jsonrpc": "2.0",
        "method": "notifications/cancelled",
        "params": {"requestId": 7, "reason": "test"}
    });
    let response = handler::handle_request(&json_post(&cancel, Some(&session)), &shared);
    assert_eq!(response.status, 202);

    let response = pending.join().unwrap();
    assert_eq!(response.status, 200);
    let value = response_json(&response);
    assert_eq!(value["id"], json!(7));
    assert_eq!(value["error"]["code"], json!(-32800));
    assert_eq!(value["error"]["message"], json!("Request cancelled"));

    // Reusing the id must be rejected while the late response tombstone exists.
    let list = json!({"jsonrpc": "2.0", "id": 7, "method": "tools/list"});
    let response = handler::handle_request(&json_post(&list, Some(&session)), &shared);
    assert_eq!(response.status, 200);
    let value = response_json(&response);
    assert_eq!(value["id"], json!(7));
    assert_eq!(value["error"]["code"], json!(-32603));
    assert_eq!(value["error"]["message"], json!("duplicate request id"));

    // Once the late response is consumed, the id can be used again.
    let mut result = None;
    for _ in 0..150 {
        let response = handler::handle_request(&json_post(&list, Some(&session)), &shared);
        assert_eq!(response.status, 200);
        let value = response_json(&response);
        assert_eq!(value["id"], json!(7));
        if value.get("result").is_some() {
            result = Some(value);
            break;
        }
        assert_eq!(value["error"]["message"], json!("duplicate request id"));
        std::thread::sleep(Duration::from_millis(20));
    }
    let value = result.expect("late response never cleared the id tombstone");
    assert!(
        value["result"].get("tools").is_some(),
        "late response was not ignored: {value}"
    );
}

#[cfg(unix)]
#[test]
fn cancelled_id_reuse_is_rejected_for_silent_child() {
    let dir = temp_dir("cancel-silent");
    let cli = fake_cli(&dir);
    let (shared, _guard) = test_shared(cli, 43188);
    let session = initialize(&shared);

    let pending_shared = Arc::clone(&shared);
    let pending_session = session.clone();
    let pending = std::thread::spawn(move || {
        let call = json!({
            "jsonrpc": "2.0",
            "id": 11,
            "method": "tools/call",
            "params": {"name": "silent", "arguments": {}}
        });
        handler::handle_request(&json_post(&call, Some(&pending_session)), &pending_shared)
    });
    wait_for_log(&dir, "silent-start");

    let cancel = json!({
        "jsonrpc": "2.0",
        "method": "notifications/cancelled",
        "params": {"requestId": 11}
    });
    let response = handler::handle_request(&json_post(&cancel, Some(&session)), &shared);
    assert_eq!(response.status, 202);
    let response = pending.join().unwrap();
    assert_eq!(response.status, 200);
    let value = response_json(&response);
    assert_eq!(value["id"], json!(11));
    assert_eq!(value["error"]["code"], json!(-32800));

    let list = json!({"jsonrpc": "2.0", "id": 11, "method": "tools/list"});
    let response = handler::handle_request(&json_post(&list, Some(&session)), &shared);
    assert_eq!(response.status, 200);
    let value = response_json(&response);
    assert_eq!(value["id"], json!(11));
    assert_eq!(value["error"]["code"], json!(-32603));
    assert_eq!(value["error"]["message"], json!("duplicate request id"));
}

#[cfg(unix)]
#[test]
fn stop_sessions_ends_initialized_children() {
    let dir = temp_dir("stop-sessions");
    let cli = fake_cli(&dir);
    let (shared, _guard) = test_shared(cli, 43188);
    let _session = initialize(&shared);
    let pid = starts(&log_text(&dir))[0].0;

    shared.stop.store(true, Ordering::SeqCst);
    handler::stop_sessions(&shared);
    assert!(shared.sessions.lock().unwrap().is_empty());
    wait_for_log(&dir, &format!("end {pid}"));
}

#[cfg(unix)]
#[test]
fn stop_during_initialize_ends_child_without_release() {
    let dir = temp_dir("stop-during-init");
    let cli = paused_initialize_cli(&dir);
    let (shared, _guard) = test_shared(cli, 43188);
    let worker_shared = Arc::clone(&shared);
    let request = json_post(&initialize_body(), None);
    let worker = std::thread::spawn(move || handler::handle_request(&request, &worker_shared));
    wait_for_log(&dir, "init-paused");
    let pid = starts(&log_text(&dir))[0].0;
    assert_eq!(shared.sessions.lock().unwrap().len(), 1);

    shared.stop.store(true, Ordering::SeqCst);
    handler::stop_sessions(&shared);
    wait_for_pid_exit(pid);
    let response = worker.join().unwrap();
    assert_eq!(response.status, 500);
    assert!(response_header(&response, "Mcp-Session-Id").is_none());
    assert!(shared.sessions.lock().unwrap().is_empty());
}

#[cfg(unix)]
#[test]
fn child_exit_fails_pending_request_and_removes_session() {
    let dir = temp_dir("child-exit");
    let cli = fake_cli(&dir);
    let (shared, _guard) = test_shared(cli, 43188);
    let session = initialize(&shared);

    let call = json!({
        "jsonrpc": "2.0",
        "id": 9,
        "method": "tools/call",
        "params": {"name": "crash", "arguments": {}}
    });
    let response = handler::handle_request(&json_post(&call, Some(&session)), &shared);
    assert_eq!(response.status, 200);
    let value = response_json(&response);
    assert_eq!(value["id"], json!(9));
    assert_eq!(value["error"]["code"], json!(-32603));
    assert!(value["error"]["message"].as_str().is_some());

    let list = json!({"jsonrpc": "2.0", "id": 10, "method": "tools/list"});
    let response = handler::handle_request(&json_post(&list, Some(&session)), &shared);
    assert_eq!(response.status, 404);
}

#[cfg(unix)]
#[test]
fn protocol_version_header_validation() {
    let dir = temp_dir("protocol-version");
    let cli = fake_cli(&dir);
    let (shared, _guard) = test_shared(cli, 43188);
    let session = initialize(&shared);

    for version in [
        "2024-11-05",
        "2025-03-26",
        "2025-06-18",
        "2025-11-25",
        "2026-07-28",
    ] {
        let list = json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"});
        let request = post_json_headers(
            &list,
            &[
                ("Mcp-Session-Id", &session),
                ("MCP-Protocol-Version", version),
            ],
        );
        let response = handler::handle_request(&request, &shared);
        assert_eq!(response.status, 200, "{version}");
    }

    let list = json!({"jsonrpc": "2.0", "id": 3, "method": "tools/list"});
    let request = post_json_headers(
        &list,
        &[
            ("Mcp-Session-Id", &session),
            ("MCP-Protocol-Version", "2099-01-01"),
        ],
    );
    assert_eq!(handler::handle_request(&request, &shared).status, 400);
}

fn raw_exchange(port: u16, bytes: &[u8]) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    stream.write_all(bytes).unwrap();
    stream.flush().unwrap();
    let mut output = Vec::new();
    stream.read_to_end(&mut output).unwrap();
    String::from_utf8_lossy(&output).into_owned()
}

fn raw_status(raw: &str) -> u16 {
    raw.lines()
        .next()
        .unwrap()
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse()
        .unwrap()
}

fn raw_header<'a>(raw: &'a str, name: &str) -> Option<&'a str> {
    let head = raw.split("\r\n\r\n").next()?;
    head.lines().skip(1).find_map(|line| {
        let (key, value) = line.split_once(':')?;
        key.trim().eq_ignore_ascii_case(name).then(|| value.trim())
    })
}

#[cfg(unix)]
#[test]
fn oversized_body_returns_413_and_chunked_body_is_accepted() {
    let dir = temp_dir("chunked");
    let cli = fake_cli(&dir);
    let mut server = McpServer::new();
    let port = server.start(&cli, 0).unwrap();

    let huge = format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
        MAX_BODY_BYTES + 1
    );
    let raw = raw_exchange(port, huge.as_bytes());
    assert_eq!(raw_status(&raw), 413);

    let body = initialize_body().to_string();
    let (first, second) = body.split_at(body.len() / 2);
    let chunked = format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n{}\r\n{:x}\r\n{}\r\n0\r\n\r\n",
        first.len(),
        first,
        second.len(),
        second
    );
    let raw = raw_exchange(port, chunked.as_bytes());
    assert_eq!(raw_status(&raw), 200);
    let session = raw_header(&raw, "Mcp-Session-Id").unwrap().to_string();
    assert_eq!(session.len(), 32);
    let response_body = raw.split("\r\n\r\n").nth(1).unwrap();
    let value: Value = serde_json::from_str(response_body).unwrap();
    assert!(value.get("result").is_some());

    let notification = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
    let chunked = format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nTransfer-Encoding: chunked\r\nMcp-Session-Id: {session}\r\n\r\n{:x}\r\n{}\r\n0\r\n\r\n",
        notification.len(),
        notification
    );
    let raw = raw_exchange(port, chunked.as_bytes());
    assert_eq!(raw_status(&raw), 202);
}

#[test]
fn oversized_body_with_full_payload_returns_complete_413() {
    let dir = temp_dir("oversized-full-payload");
    let cli = Cli::new(dir.join("werbot"));
    let mut server = McpServer::new();
    let port = server.start(&cli, 0).unwrap();

    let body_len = MAX_BODY_BYTES + 1;
    let mut request = format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {body_len}\r\n\r\n"
    )
    .into_bytes();
    request.resize(request.len() + body_len, b'a');
    let raw = raw_exchange(port, &request);
    assert_eq!(raw_status(&raw), 413);
    assert_eq!(raw_header(&raw, "Content-Length"), Some("22"));
    let (head, body) = raw.split_once("\r\n\r\n").unwrap();
    assert!(head.starts_with("HTTP/1.1 413 Payload Too Large\r\n"));
    assert_eq!(body, "request body too large");
}

#[cfg(unix)]
#[test]
fn delete_response_omits_content_length() {
    let dir = temp_dir("no-content-length");
    let cli = fake_cli(&dir);
    let mut server = McpServer::new();
    let port = server.start(&cli, 0).unwrap();

    let body = initialize_body().to_string();
    let raw = raw_exchange(
        port,
        format!(
            "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            body.len(),
            body
        )
        .as_bytes(),
    );
    let session = raw_header(&raw, "Mcp-Session-Id").unwrap().to_string();
    let raw = raw_exchange(
        port,
        format!("DELETE /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nMcp-Session-Id: {session}\r\n\r\n")
            .as_bytes(),
    );
    assert_eq!(raw_status(&raw), 204);
    assert!(raw_header(&raw, "Content-Length").is_none());
}

#[cfg(unix)]
#[test]
fn expect_100_continue_is_answered() {
    let dir = temp_dir("expect");
    let cli = fake_cli(&dir);
    let mut server = McpServer::new();
    let port = server.start(&cli, 0).unwrap();
    let body = initialize_body().to_string();
    let headers = format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\nExpect: 100-continue\r\n\r\n",
        body.len()
    );

    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    stream.write_all(headers.as_bytes()).unwrap();
    stream.flush().unwrap();
    let mut interim = [0u8; 25];
    stream.read_exact(&mut interim).unwrap();
    assert_eq!(&interim, b"HTTP/1.1 100 Continue\r\n\r\n");

    stream.write_all(body.as_bytes()).unwrap();
    stream.flush().unwrap();
    let mut rest = String::new();
    stream.read_to_string(&mut rest).unwrap();
    assert!(rest.starts_with("HTTP/1.1 200 "), "{rest}");
}

#[cfg(unix)]
#[test]
fn two_clients_run_concurrently_and_one_child_crash_is_isolated() {
    let dir = temp_dir("concurrent");
    let cli = fake_cli(&dir);
    let (shared, _guard) = test_shared(cli, 43188);
    let barrier = Arc::new(Barrier::new(2));

    let mut workers = Vec::new();
    for _ in 0..2 {
        let worker_shared = Arc::clone(&shared);
        let worker_barrier = Arc::clone(&barrier);
        workers.push(std::thread::spawn(move || {
            worker_barrier.wait();
            let session = initialize(&worker_shared);
            let list = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"});
            let response =
                handler::handle_request(&json_post(&list, Some(&session)), &worker_shared);
            assert_eq!(response.status, 200);
            (session, response_json(&response))
        }));
    }
    let results: Vec<_> = workers
        .into_iter()
        .map(|worker| worker.join().unwrap())
        .collect();
    let session_a = results[0].0.clone();
    let session_b = results[1].0.clone();
    assert_ne!(session_a, session_b);
    let starts = starts(&log_text(&dir));
    assert_eq!(starts.len(), 2);
    assert_ne!(starts[0].0, starts[1].0);

    let crash = json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "tools/call",
        "params": {"name": "crash", "arguments": {}}
    });
    let response = handler::handle_request(&json_post(&crash, Some(&session_a)), &shared);
    assert_eq!(response.status, 200);
    let value = response_json(&response);
    assert_eq!(value["id"], json!(2));
    assert!(value["error"].is_object());

    let list = json!({"jsonrpc": "2.0", "id": 3, "method": "tools/list"});
    let response = handler::handle_request(&json_post(&list, Some(&session_a)), &shared);
    assert_eq!(response.status, 404);

    let response = handler::handle_request(&json_post(&list, Some(&session_b)), &shared);
    assert_eq!(response.status, 200);
    assert!(response_json(&response).get("result").is_some());
}

#[test]
fn controller_start_binds_ephemeral_port_and_views_running() {
    let dir = temp_dir("controller-start");
    let cli = Cli::new(dir.join("werbot"));
    let mut server = McpServer::new();
    assert_eq!(server.view(false, 43188).state, McpState::Off);

    let port = server.start(&cli, 0).unwrap();
    assert!(port > 0);
    assert!(server.is_running(&cli, port));
    let view = server.view(true, port);
    assert!(view.enabled);
    assert_eq!(view.state, McpState::Running);
    assert_eq!(view.port, port);
    assert_eq!(view.url, url(port));
    assert_eq!(view.error, None);
}

#[test]
fn controller_stop_allows_rebinding_same_port() {
    let dir = temp_dir("controller-stop");
    let cli = Cli::new(dir.join("werbot"));
    let mut server = McpServer::new();
    let port = server.start(&cli, 0).unwrap();

    server.stop();
    assert_eq!(server.view(true, port).state, McpState::Off);
    assert!(!server.is_running(&cli, port));
    let listener = TcpListener::bind(("127.0.0.1", port)).unwrap();
    drop(listener);
}

#[test]
fn controller_drop_stops_listener() {
    let dir = temp_dir("controller-drop");
    let cli = Cli::new(dir.join("werbot"));
    let port = {
        let mut server = McpServer::new();
        server.start(&cli, 0).unwrap()
    };
    let listener = TcpListener::bind(("127.0.0.1", port)).unwrap();
    drop(listener);
}

#[test]
fn controller_bind_conflict_sets_error_view() {
    let dir = temp_dir("controller-conflict");
    let cli = Cli::new(dir.join("werbot"));
    let occupied = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = occupied.local_addr().unwrap().port();
    let mut server = McpServer::new();

    assert!(server.start(&cli, port).is_err());
    assert!(!server.is_running(&cli, port));
    let view = server.view(true, port);
    assert_eq!(view.state, McpState::Error);
    assert!(view.error.is_some());
    drop(occupied);
}

#[test]
fn controller_fail_sets_error_state() {
    let dir = temp_dir("controller-fail");
    let cli = Cli::new(dir.join("werbot"));
    let mut server = McpServer::new();
    let port = server.start(&cli, 0).unwrap();
    server.fail("boom");
    assert!(!server.is_running(&cli, port));
    let view = server.view(true, port);
    assert_eq!(view.state, McpState::Error);
    assert_eq!(view.error.as_deref(), Some("boom"));
    let listener = TcpListener::bind(("127.0.0.1", port)).unwrap();
    drop(listener);
}

#[test]
fn controller_fatal_accept_error_blocks_running_and_allows_restart() {
    let dir = temp_dir("controller-fatal");
    let cli = Cli::new(dir.join("werbot"));
    let mut server = McpServer::new();
    let port = server.start(&cli, 0).unwrap();
    {
        let running = server.running.as_ref().unwrap();
        *running.fatal.lock().unwrap() = Some("accept failed".into());
    }

    assert!(!server.is_running(&cli, port));
    let view = server.view(true, port);
    assert_eq!(view.state, McpState::Error);
    assert_eq!(view.error.as_deref(), Some("accept failed"));

    let restarted = server.start(&cli, port).unwrap();
    assert_eq!(restarted, port);
    assert!(server.is_running(&cli, port));
    let view = server.view(true, port);
    assert_eq!(view.state, McpState::Running);
    assert_eq!(view.error, None);
}

#[test]
fn serve_accepts_and_stops_with_flag() {
    let dir = temp_dir("serve-stop");
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let (shared, _guard) = test_shared(Cli::new(dir.join("werbot")), port);
    let thread_shared = Arc::clone(&shared);
    let handle = std::thread::spawn(move || handler::serve(listener, thread_shared));

    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    stream
        .write_all(b"GET /mcp HTTP/1.1\r\nHost: localhost\r\n\r\n")
        .unwrap();
    stream.flush().unwrap();
    let mut raw = String::new();
    stream.read_to_string(&mut raw).unwrap();
    assert!(raw.starts_with("HTTP/1.1 405 "), "{raw}");

    shared.stop.store(true, Ordering::SeqCst);
    handle.join().unwrap();
}

#[test]
fn accept_errors_are_classified() {
    use std::io::ErrorKind;
    for kind in [
        ErrorKind::WouldBlock,
        ErrorKind::Interrupted,
        ErrorKind::ConnectionAborted,
        ErrorKind::ConnectionReset,
    ] {
        assert!(handler::accept_error_is_transient(kind), "{kind:?}");
    }
    for kind in [
        ErrorKind::PermissionDenied,
        ErrorKind::InvalidInput,
        ErrorKind::Other,
    ] {
        assert!(!handler::accept_error_is_transient(kind), "{kind:?}");
    }
}

#[cfg(unix)]
#[test]
fn fatal_accept_error_reports_and_exits() {
    use std::os::unix::io::{FromRawFd, IntoRawFd};

    let dir = temp_dir("fatal-accept");
    let (shared, _guard) = test_shared(Cli::new(dir.join("werbot")), 43188);
    let fd = std::fs::File::open("/dev/null").unwrap().into_raw_fd();
    // SAFETY: The descriptor is valid and ownership moves into TcpListener, whose
    // accept call reports a fatal error on the non-socket descriptor.
    let listener = unsafe { TcpListener::from_raw_fd(fd) };
    let errors = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&errors);
    let thread = std::thread::spawn(move || {
        handler::serve_with(listener, shared, move |message| {
            sink.lock().unwrap().push(message);
        });
    });
    thread.join().unwrap();
    let errors = errors.lock().unwrap();
    assert_eq!(errors.len(), 1);
    assert!(!errors[0].is_empty());
}

fn parse_raw(bytes: &[u8]) -> Result<Request, ReadError> {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let addr = listener.local_addr().unwrap();
    let bytes = bytes.to_vec();
    let writer = std::thread::spawn(move || {
        if let Ok(mut stream) = TcpStream::connect(addr) {
            let _ = stream.write_all(&bytes);
            let _ = stream.flush();
        }
    });
    let (mut server, _) = listener.accept().unwrap();
    let result = http::read_request(&mut server);
    writer.join().unwrap();
    result
}

#[test]
fn header_lookup_is_case_insensitive() {
    let request = parse_raw(
        b"GET /mcp HTTP/1.1\r\nHost: localhost\r\nX-Mixed-Case: Value\r\nContent-Type: application/json\r\n\r\n",
    )
    .unwrap();
    assert_eq!(request.method, "GET");
    assert_eq!(request.path, "/mcp");
    assert_eq!(request.header("x-mixed-case"), Some("Value"));
    assert_eq!(request.header("X-MIXED-CASE"), Some("Value"));
    assert_eq!(request.header("content-type"), Some("application/json"));
    assert_eq!(request.header("missing"), None);
}

#[test]
fn malformed_request_line_is_bad_request() {
    for raw in [
        b"BAD\r\n\r\n".as_slice(),
        b"GET /mcp\r\n\r\n".as_slice(),
        b"GET /mcp HTTP/1.1\r\nBadHeader\r\n\r\n".as_slice(),
        b"GET /mcp HTTP/2\r\n\r\n".as_slice(),
    ] {
        assert!(matches!(parse_raw(raw), Err(ReadError::BadRequest(_))));
    }
}

#[test]
fn header_limit_is_enforced() {
    let mut raw = b"GET /mcp HTTP/1.1\r\nX-Pad: ".to_vec();
    raw.extend(std::iter::repeat_n(b'a', MAX_HEADER_BYTES));
    raw.extend_from_slice(b"\r\n\r\n");
    assert!(matches!(
        parse_raw(&raw),
        Err(ReadError::PayloadTooLarge(_))
    ));
}

#[test]
fn content_length_is_enforced() {
    let request = parse_raw(b"POST /mcp HTTP/1.1\r\nContent-Length: 5\r\n\r\nhello").unwrap();
    assert_eq!(request.body, b"hello");

    assert!(matches!(
        parse_raw(b"POST /mcp HTTP/1.1\r\nContent-Length: nope\r\n\r\n"),
        Err(ReadError::BadRequest(_))
    ));

    let raw = format!(
        "POST /mcp HTTP/1.1\r\nContent-Length: {}\r\n\r\n",
        MAX_BODY_BYTES + 1
    );
    assert!(matches!(
        parse_raw(raw.as_bytes()),
        Err(ReadError::PayloadTooLarge(_))
    ));
}

#[test]
fn chunked_body_is_decoded() {
    let request = parse_raw(
        b"POST /mcp HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n5;ext=1\r\nhello\r\n6\r\n world\r\n0\r\nX-Trailer: 1\r\n\r\n",
    )
    .unwrap();
    assert_eq!(request.body, b"hello world");
}

#[cfg(unix)]
#[test]
fn session_duplicate_and_cancel_errors() {
    let dir = temp_dir("session-errors");
    let cli = fake_cli(&dir);
    let session = session::spawn(&cli, || {}).unwrap();
    let init = initialize_body();
    assert!(session.request(&json!(1), &init).is_ok());
    let slow = json!({
        "jsonrpc": "2.0",
        "id": 4,
        "method": "tools/call",
        "params": {"name": "slow", "arguments": {}}
    });
    let pending_session = Arc::clone(&session);
    let pending = std::thread::spawn(move || pending_session.request(&json!(4), &slow));
    wait_for_log(&dir, "slow-start");
    assert!(matches!(
        session.request(
            &json!(4),
            &json!({"jsonrpc":"2.0","id":4,"method":"tools/list"})
        ),
        Err(RequestError::Duplicate)
    ));
    session.cancel(&json!(4));
    assert!(matches!(
        pending.join().unwrap(),
        Err(RequestError::Cancelled)
    ));
    session.shutdown();
    assert!(session.is_closed());
}
