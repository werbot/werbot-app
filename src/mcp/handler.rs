use std::collections::HashMap;
use std::io::ErrorKind;
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use serde_json::{Value, json};

use super::http::{self, ReadError, Request, Response};
use super::session::{self, RequestError, Session};
use crate::cli::Cli;

const READ_TIMEOUT: Duration = Duration::from_secs(30);
const ACCEPT_STEP: Duration = Duration::from_millis(5);
const PROTOCOL_VERSIONS: [&str; 5] = [
    "2024-11-05",
    "2025-03-26",
    "2025-06-18",
    "2025-11-25",
    "2026-07-28",
];

pub(super) struct Shared {
    pub cli: Cli,
    pub port: u16,
    pub sessions: Mutex<HashMap<String, Arc<Session>>>,
    pub stop: AtomicBool,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|err| err.into_inner())
}

#[cfg(test)]
pub(super) fn serve(listener: TcpListener, shared: Arc<Shared>) {
    serve_with(listener, shared, |_| {});
}

pub(super) fn serve_with(
    listener: TcpListener,
    shared: Arc<Shared>,
    mut on_fatal: impl FnMut(String),
) {
    let _ = listener.set_nonblocking(true);
    while !shared.stop.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok((stream, _)) => {
                let shared = Arc::clone(&shared);
                std::thread::spawn(move || handle_connection(stream, shared));
            }
            Err(err) => {
                let kind = err.kind();
                if accept_error_is_transient(kind) {
                    if kind == ErrorKind::WouldBlock {
                        std::thread::sleep(ACCEPT_STEP);
                    }
                    continue;
                }
                if !shared.stop.load(Ordering::SeqCst) {
                    on_fatal(err.to_string());
                }
                break;
            }
        }
    }
}

pub(super) fn accept_error_is_transient(kind: ErrorKind) -> bool {
    matches!(
        kind,
        ErrorKind::WouldBlock
            | ErrorKind::Interrupted
            | ErrorKind::ConnectionAborted
            | ErrorKind::ConnectionReset
    )
}

fn handle_connection(mut stream: TcpStream, shared: Arc<Shared>) {
    // Accepted sockets may inherit nonblocking mode on some platforms.
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(READ_TIMEOUT));
    let response = match http::read_request(&mut stream) {
        Ok(request) => handle_request(&request, &shared),
        Err(ReadError::Closed | ReadError::Io) => return,
        Err(ReadError::BadRequest(message)) => Response::text(400, message),
        Err(ReadError::PayloadTooLarge(message)) => Response::text(413, message),
    };
    let _ = http::write_response(&mut stream, &response);
    let _ = stream.shutdown(Shutdown::Write);
    http::drain_remaining(&mut stream);
}

pub(super) fn stop_sessions(shared: &Shared) {
    shared.stop.store(true, Ordering::SeqCst);
    let sessions: Vec<Arc<Session>> = lock(&shared.sessions)
        .drain()
        .map(|(_, session)| session)
        .collect();
    for session in sessions {
        session.shutdown();
    }
}

pub(super) fn handle_request(request: &Request, shared: &Arc<Shared>) -> Response {
    if let Some(origin) = request.header("origin")
        && !origin_allowed(origin, shared.port)
    {
        return Response::text(403, "forbidden origin");
    }
    if request.path != "/mcp" {
        return Response::text(404, "not found");
    }
    match request.method.as_str() {
        "POST" => handle_post(request, shared),
        "DELETE" => handle_delete(request, shared),
        _ => Response::empty(405).header("Allow", "POST, DELETE"),
    }
}

fn origin_allowed(origin: &str, port: u16) -> bool {
    let allowed = [
        format!("http://127.0.0.1:{port}"),
        format!("http://localhost:{port}"),
        format!("http://[::1]:{port}"),
    ];
    allowed.iter().any(|candidate| candidate == origin)
}

fn handle_post(request: &Request, shared: &Arc<Shared>) -> Response {
    if !json_content_type(request) {
        return Response::text(415, "Content-Type must be application/json");
    }
    let value: Value = match serde_json::from_slice(&request.body) {
        Ok(value) => value,
        Err(_) => {
            return Response::json(400, &rpc_error(Value::Null, -32700, "Parse error"));
        }
    };
    let Some(object) = value.as_object() else {
        return Response::json(400, &rpc_error(Value::Null, -32600, "Invalid Request"));
    };
    let id = object.get("id").cloned().unwrap_or(Value::Null);
    let method = object.get("method").and_then(Value::as_str);
    if method == Some("initialize") {
        if !object.contains_key("id") {
            return Response::json(
                400,
                &rpc_error(Value::Null, -32600, "initialize requires an id"),
            );
        }
        return handle_initialize(request, &value, &id, shared);
    }
    if !protocol_version_ok(request) {
        return Response::json(
            400,
            &rpc_error(id, -32600, "unsupported MCP protocol version"),
        );
    }
    let Some(session_id) = request.header("mcp-session-id").filter(|id| !id.is_empty()) else {
        return Response::json(400, &rpc_error(id, -32600, "missing Mcp-Session-Id"));
    };
    let Some(session) = find_session(shared, session_id) else {
        return Response::json(404, &rpc_error(id, -32600, "unknown MCP session"));
    };
    if method == Some("notifications/cancelled")
        && let Some(request_id) = object
            .get("params")
            .and_then(|params| params.get("requestId"))
    {
        session.cancel(request_id);
    }
    if object.contains_key("id") && method.is_some() {
        let request_id = &object["id"];
        return match session.request(request_id, &value) {
            Ok(response) => Response::json(200, &response),
            Err(err) => {
                let (code, message) = request_error(&err);
                Response::json(200, &rpc_error(request_id.clone(), code, message))
            }
        };
    }
    match session.notify(&value) {
        Ok(()) => Response::empty(202),
        Err(_) => Response::json(500, &rpc_error(id, -32603, "session is not available")),
    }
}

fn handle_initialize(
    request: &Request,
    message: &Value,
    id: &Value,
    shared: &Arc<Shared>,
) -> Response {
    if request.header("mcp-session-id").is_some() {
        return Response::json(
            400,
            &rpc_error(
                id.clone(),
                -32600,
                "Mcp-Session-Id is not allowed on initialize",
            ),
        );
    }
    if shared.stop.load(Ordering::SeqCst) {
        return Response::json(
            500,
            &rpc_error(id.clone(), -32603, "MCP server is stopping"),
        );
    }
    let session_id = match new_session_id() {
        Ok(session_id) => session_id,
        Err(_) => {
            return Response::json(
                500,
                &rpc_error(id.clone(), -32603, "failed to create MCP session"),
            );
        }
    };
    let on_exit = {
        let shared = Arc::clone(shared);
        let session_id = session_id.clone();
        move || {
            lock(&shared.sessions).remove(&session_id);
        }
    };
    let session = match session::spawn(&shared.cli, on_exit) {
        Ok(session) => session,
        Err(_) => {
            return Response::json(
                500,
                &rpc_error(id.clone(), -32603, "failed to start MCP session"),
            );
        }
    };
    {
        let mut sessions = lock(&shared.sessions);
        if shared.stop.load(Ordering::SeqCst) || session.is_closed() {
            drop(sessions);
            session.shutdown();
            return Response::json(
                500,
                &rpc_error(id.clone(), -32603, "MCP server is stopping"),
            );
        }
        sessions.insert(session_id.clone(), Arc::clone(&session));
    }
    crate::log::info("mcp session started");
    match session.request(id, message) {
        Ok(response) if response.get("result").is_some() => {
            let active = {
                let sessions = lock(&shared.sessions);
                sessions
                    .get(&session_id)
                    .is_some_and(|current| Arc::ptr_eq(current, &session))
                    && !session.is_closed()
                    && !shared.stop.load(Ordering::SeqCst)
            };
            if !active {
                return Response::json(
                    500,
                    &rpc_error(id.clone(), -32603, "MCP session closed during initialize"),
                );
            }
            Response::json(200, &response).header("Mcp-Session-Id", &session_id)
        }
        Ok(response) => {
            discard_failed_session(shared, &session_id, &session);
            Response::json(500, &response)
        }
        Err(err) => {
            discard_failed_session(shared, &session_id, &session);
            let (code, message) = request_error(&err);
            Response::json(500, &rpc_error(id.clone(), code, message))
        }
    }
}

fn discard_failed_session(shared: &Shared, session_id: &str, session: &Arc<Session>) {
    // During stop, stop_sessions owns shutdown for every registered session.
    if shared.stop.load(Ordering::SeqCst) {
        return;
    }
    if lock(&shared.sessions).remove(session_id).is_some() {
        session.shutdown();
    }
}

fn handle_delete(request: &Request, shared: &Arc<Shared>) -> Response {
    if !protocol_version_ok(request) {
        return Response::text(400, "unsupported MCP protocol version");
    }
    let Some(session_id) = request.header("mcp-session-id").filter(|id| !id.is_empty()) else {
        return Response::text(400, "missing Mcp-Session-Id");
    };
    let session = lock(&shared.sessions).remove(session_id);
    match session {
        Some(session) if !session.is_closed() => {
            session.shutdown();
            Response::empty(204)
        }
        Some(session) => {
            session.shutdown();
            Response::text(404, "unknown MCP session")
        }
        None => Response::text(404, "unknown MCP session"),
    }
}

fn find_session(shared: &Shared, session_id: &str) -> Option<Arc<Session>> {
    let mut sessions = lock(&shared.sessions);
    let session = sessions.get(session_id).cloned()?;
    if session.is_closed() {
        sessions.remove(session_id);
        drop(sessions);
        session.shutdown();
        return None;
    }
    Some(session)
}

fn json_content_type(request: &Request) -> bool {
    request
        .header("content-type")
        .and_then(|value| value.split(';').next())
        .is_some_and(|media| media.trim().eq_ignore_ascii_case("application/json"))
}

fn protocol_version_ok(request: &Request) -> bool {
    request
        .header("mcp-protocol-version")
        .is_none_or(|version| PROTOCOL_VERSIONS.contains(&version.trim()))
}

fn rpc_error(id: Value, code: i64, message: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {"code": code, "message": message}
    })
}

fn request_error(err: &RequestError) -> (i64, &'static str) {
    match err {
        RequestError::Cancelled => (-32800, "Request cancelled"),
        RequestError::Closed => (-32603, "session closed"),
        RequestError::TimedOut => (-32603, "request timed out"),
        RequestError::Duplicate => (-32603, "duplicate request id"),
        RequestError::Write(_) => (-32603, "failed to write request"),
    }
}

fn new_session_id() -> Result<String, String> {
    let mut bytes = [0_u8; 16];
    getrandom::fill(&mut bytes).map_err(|err| err.to_string())?;
    use std::fmt::Write as _;
    let mut text = String::with_capacity(32);
    for byte in bytes {
        let _ = write!(text, "{byte:02x}");
    }
    Ok(text)
}
