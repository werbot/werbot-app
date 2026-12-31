use std::fmt;

use serde::Deserialize;
use serde_json::Value;

use crate::action::{Action, ResourceAction, resource_actions};
use crate::config::{MAX_MCP_PORT, MIN_MCP_PORT};
use crate::poll::Snapshot;
use crate::sessions::Session;
use crate::tunnels::Tunnel;

#[derive(Debug, PartialEq, Eq)]
pub struct BridgeError(String);

impl BridgeError {
    fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl fmt::Display for BridgeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Debug, PartialEq)]
pub enum Message {
    Action(Action),
    Ready,
    Resize { height: u32 },
    DragWindow,
    ToggleMaximize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Empty {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Resize {
    height: u32,
}

pub fn decode(body: &str) -> Result<Message, BridgeError> {
    let mut value: Value =
        serde_json::from_str(body).map_err(|err| BridgeError::new(err.to_string()))?;
    let tag = value
        .get("type")
        .and_then(Value::as_str)
        .ok_or_else(|| BridgeError::new("message type is missing"))?
        .to_string();
    match tag.as_str() {
        "ready" | "drag_window" | "toggle_maximize" => {
            value.as_object_mut().expect("object").remove("type");
            serde_json::from_value::<Empty>(value)
                .map_err(|err| BridgeError::new(err.to_string()))?;
            Ok(match tag.as_str() {
                "ready" => Message::Ready,
                "drag_window" => Message::DragWindow,
                _ => Message::ToggleMaximize,
            })
        }
        "resize" => {
            value.as_object_mut().expect("object").remove("type");
            let resize: Resize =
                serde_json::from_value(value).map_err(|err| BridgeError::new(err.to_string()))?;
            if !(180..=620).contains(&resize.height) {
                return Err(BridgeError::new("resize height is out of range"));
            }
            Ok(Message::Resize {
                height: resize.height,
            })
        }
        _ => {
            let action: Action = serde_json::from_value(value.clone())
                .map_err(|err| BridgeError::new(err.to_string()))?;
            let canonical =
                serde_json::to_value(&action).map_err(|err| BridgeError::new(err.to_string()))?;
            if canonical != value {
                return Err(BridgeError::new("unknown fields"));
            }
            Ok(Message::Action(action))
        }
    }
}

pub fn authorize(
    action: Action,
    snap: &Snapshot,
    tunnels: &[Tunnel],
    sessions: &[Session],
) -> Result<Action, BridgeError> {
    match &action {
        Action::OpenTerminal { server, resource } => {
            check_resource(snap, server, resource, ResourceAction::Terminal)?;
        }
        Action::Connect { server, resource } => {
            check_resource(snap, server, resource, ResourceAction::Connect)?;
        }
        Action::RequestAccess { server, resource } => {
            check_resource(snap, server, resource, ResourceAction::Request)?;
        }
        Action::OpenWeb { server, resource } => {
            check_resource(snap, server, resource, ResourceAction::OpenWeb)?;
        }
        Action::KubeLogin { server, resource } => {
            check_resource(snap, server, resource, ResourceAction::KubeLogin)?;
        }
        Action::CopyServerUrl { server }
        | Action::OpenRequests { server }
        | Action::OpenOrganizations { server }
        | Action::Relogin { server }
        | Action::Logout { server } => check_server(snap, server)?,
        Action::SwitchOrganization { server, org } => {
            check_server(snap, server)?;
            if org.trim().is_empty() {
                return Err(BridgeError::new("invalid organization"));
            }
        }
        Action::CopyAddress { id } => {
            let tunnel = tunnels
                .iter()
                .find(|tunnel| tunnel.id == *id)
                .ok_or_else(|| BridgeError::new("unknown tunnel"))?;
            if tunnel.addr.is_none() {
                return Err(BridgeError::new("tunnel has no address yet"));
            }
        }
        Action::StopTunnel { id } => {
            if !tunnels.iter().any(|tunnel| tunnel.id == *id) {
                return Err(BridgeError::new("unknown tunnel"));
            }
        }
        Action::StopSession { id } => {
            if !sessions.iter().any(|session| session.id == *id) {
                return Err(BridgeError::new("unknown session"));
            }
        }
        Action::SetPollSeconds { value } if !(10..=3600).contains(value) => {
            return Err(BridgeError::new("poll seconds must be between 10 and 3600"));
        }
        Action::SetMcpPort { value } if !(MIN_MCP_PORT..=MAX_MCP_PORT).contains(value) => {
            return Err(BridgeError::new("mcp port must be between 1024 and 65535"));
        }
        _ => {}
    }
    Ok(action)
}

fn check_server(snap: &Snapshot, server: &str) -> Result<(), BridgeError> {
    if snap.contains_key(server) {
        Ok(())
    } else {
        Err(BridgeError::new("unknown server"))
    }
}

fn check_resource(
    snap: &Snapshot,
    server: &str,
    name: &str,
    required: ResourceAction,
) -> Result<(), BridgeError> {
    let state = snap
        .get(server)
        .ok_or_else(|| BridgeError::new("unknown server"))?;
    if state.expired || state.error.is_some() {
        return Err(BridgeError::new("server is not available"));
    }
    let resource = state
        .resources
        .iter()
        .find(|resource| resource.name == name)
        .ok_or_else(|| BridgeError::new("unknown resource"))?;
    if !resource_actions(resource).contains(&required) {
        return Err(BridgeError::new(
            "action is not available for this resource",
        ));
    }
    Ok(())
}

#[cfg(test)]
#[path = "bridge/tests.rs"]
mod tests;
