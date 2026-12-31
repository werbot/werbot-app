use serde::Serialize;

use crate::action::{ResourceAction, resource_actions};
use crate::cli::{Request, Resource};
use crate::config::Theme;
use crate::poll::{ServerState, Snapshot};
use crate::sessions::Session;
use crate::setup::WerbotView;
use crate::tunnels::Tunnel;
use crate::update::UpdateView;

pub struct Meta {
    pub app_version: String,
    pub werbot: WerbotView,
    pub config_path: String,
    pub log_path: Option<String>,
    pub logs: Vec<crate::log::Entry>,
    pub history: Vec<crate::history::Entry>,
    pub poll_seconds: u64,
    pub theme: Theme,
    pub terminal: String,
    pub terminal_options: Vec<TerminalOptionView>,
    pub autostart: bool,
    pub autostart_available: bool,
    pub lightweight: bool,
    pub logging: bool,
    pub mcp: McpView,
    pub auth: Option<crate::login::Auth>,
    pub orgs: Option<crate::orgs::OrgsView>,
    pub app_update: UpdateView,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UiState {
    pub app_version: String,
    pub werbot: WerbotView,
    pub config_path: String,
    pub log_path: Option<String>,
    pub logs: Vec<crate::log::Entry>,
    pub loading: bool,
    pub poll_error: Option<String>,
    pub refreshing: bool,
    pub poll_seconds: u64,
    pub theme: Theme,
    pub terminal: String,
    pub terminal_options: Vec<TerminalOptionView>,
    pub autostart: bool,
    pub autostart_available: bool,
    pub lightweight: bool,
    pub logging: bool,
    pub mcp: McpView,
    pub auth: Option<crate::login::Auth>,
    pub orgs: Option<crate::orgs::OrgsView>,
    pub app_update: UpdateView,
    pub servers: Vec<ServerView>,
    pub tunnels: Vec<TunnelView>,
    pub sessions: Vec<SessionView>,
    pub history: Vec<HistoryEntryView>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntryView {
    pub server: String,
    pub resource: String,
    pub action: &'static str,
    pub started_at: u64,
    pub ended_at: u64,
    pub status: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum McpState {
    Off,
    Running,
    Error,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpView {
    pub enabled: bool,
    pub port: u16,
    pub url: String,
    pub state: McpState,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalOptionView {
    pub id: String,
    pub label: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerView {
    pub server: String,
    pub login: String,
    pub organization: Option<String>,
    pub state: &'static str,
    pub error: Option<String>,
    pub token_expires: Option<String>,
    pub certificate_expires: Option<String>,
    pub resources: Vec<ResourceView>,
    pub to_approve: Vec<RequestView>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResourceView {
    pub name: String,
    #[serde(rename = "type")]
    pub resource_type: Option<String>,
    pub kinds: Vec<String>,
    pub gateway: Option<String>,
    pub access: String,
    pub requestable: bool,
    pub connected: bool,
    pub actions: Vec<&'static str>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TunnelView {
    pub id: u64,
    pub server: String,
    pub resource: String,
    pub addr: Option<String>,
    pub protocol: String,
    pub command: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionView {
    pub id: u64,
    pub server: String,
    pub resource: String,
    pub action: &'static str,
    pub started_at: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RequestView {
    pub id: String,
    pub resource: String,
    pub requester: String,
    pub status: String,
}

pub fn build(meta: Meta, snap: &Snapshot, tunnels: &[Tunnel], sessions: &[Session]) -> UiState {
    UiState {
        app_version: meta.app_version,
        werbot: meta.werbot,
        config_path: meta.config_path,
        log_path: meta.log_path,
        logs: meta.logs,
        loading: false,
        poll_error: None,
        refreshing: false,
        poll_seconds: meta.poll_seconds,
        theme: meta.theme,
        terminal: meta.terminal,
        terminal_options: meta.terminal_options,
        autostart: meta.autostart,
        autostart_available: meta.autostart_available,
        lightweight: meta.lightweight,
        logging: meta.logging,
        mcp: meta.mcp,
        auth: meta.auth,
        orgs: meta.orgs,
        app_update: meta.app_update,
        servers: snap
            .iter()
            .map(|(server, state)| server_view(server, state, tunnels))
            .collect(),
        tunnels: tunnels
            .iter()
            .map(|tunnel| TunnelView {
                id: tunnel.id,
                server: tunnel.server.clone(),
                resource: tunnel.resource.clone(),
                addr: tunnel.addr.clone(),
                protocol: tunnel.protocol.as_str().to_string(),
                command: tunnel.command.clone(),
            })
            .collect(),
        sessions: sessions
            .iter()
            .map(|session| SessionView {
                id: session.id,
                server: session.server.clone(),
                resource: session.resource.clone(),
                action: session.action.as_str(),
                started_at: session.started_at,
            })
            .collect(),
        history: meta
            .history
            .into_iter()
            .map(|entry| HistoryEntryView {
                server: entry.server,
                resource: entry.resource,
                action: entry.action.as_str(),
                started_at: entry.started_at,
                ended_at: entry.ended_at,
                status: entry.status.as_str(),
            })
            .collect(),
    }
}

fn server_view(server: &str, state: &ServerState, tunnels: &[Tunnel]) -> ServerView {
    ServerView {
        server: server.to_string(),
        login: state.login.clone(),
        organization: state.organization.clone(),
        state: if state.expired {
            "expired"
        } else if state.error.is_some() {
            "error"
        } else {
            "ok"
        },
        error: state.error.clone(),
        token_expires: state.token_expires.clone(),
        certificate_expires: state.certificate_expires.clone(),
        resources: state
            .resources
            .iter()
            .map(|resource| resource_view(server, resource, tunnels))
            .collect(),
        to_approve: state.to_approve.iter().map(request_view).collect(),
    }
}

fn resource_view(server: &str, resource: &Resource, tunnels: &[Tunnel]) -> ResourceView {
    ResourceView {
        name: resource.name.clone(),
        resource_type: resource.resource_type.clone(),
        kinds: resource.kinds.clone(),
        gateway: resource.gateway.clone(),
        access: resource.access.clone(),
        requestable: resource.requestable,
        connected: tunnels
            .iter()
            .any(|tunnel| tunnel.server == server && tunnel.resource == resource.name),
        actions: resource_actions(resource)
            .into_iter()
            .map(ResourceAction::as_str)
            .collect(),
    }
}

fn request_view(request: &Request) -> RequestView {
    RequestView {
        id: request.id.clone(),
        resource: request.resource.clone(),
        requester: request.requester.clone(),
        status: request.status.clone(),
    }
}

#[cfg(test)]
#[path = "state/tests.rs"]
mod tests;
