use serde::{Deserialize, Serialize};

use crate::cli::Resource;
use crate::config::Theme;
use crate::term;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Page {
    Servers,
    Tunnels,
    History,
    Logs,
    Settings,
}

impl Page {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Servers => "servers",
            Self::Tunnels => "tunnels",
            Self::History => "history",
            Self::Logs => "logs",
            Self::Settings => "settings",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CopyPath {
    Werbot,
    Config,
    Logs,
    Mcp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResourceAction {
    Terminal,
    Connect,
    Request,
    OpenWeb,
    KubeLogin,
}

impl ResourceAction {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Terminal => "terminal",
            Self::Connect => "connect",
            Self::Request => "request",
            Self::OpenWeb => "open_web",
            Self::KubeLogin => "kube_login",
        }
    }
}

pub fn resource_actions(resource: &Resource) -> Vec<ResourceAction> {
    if !term::valid_name(&resource.name) {
        return Vec::new();
    }
    match resource.access.as_str() {
        "yes" => {
            if let Some(kind) = resource.resource_type.as_deref() {
                match kind {
                    "site" => return vec![ResourceAction::Connect, ResourceAction::OpenWeb],
                    "kubernetes" => {
                        return vec![ResourceAction::Connect, ResourceAction::KubeLogin];
                    }
                    "gcp_console" | "azure_portal" => return vec![ResourceAction::OpenWeb],
                    _ => {}
                }
            }
            let mut actions = Vec::new();
            if has_kind(resource, &["stream", "datagram"]) {
                actions.push(ResourceAction::Connect);
            }
            if has_kind(resource, &["terminal", "exec", "stream"]) {
                actions.push(ResourceAction::Terminal);
            }
            actions
        }
        "request" if resource.requestable => vec![ResourceAction::Request],
        _ => Vec::new(),
    }
}

fn has_kind(resource: &Resource, kinds: &[&str]) -> bool {
    resource
        .kinds
        .iter()
        .any(|kind| kinds.contains(&kind.as_str()))
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Action {
    OpenTerminal {
        server: String,
        resource: String,
    },
    Connect {
        server: String,
        resource: String,
    },
    RequestAccess {
        server: String,
        resource: String,
    },
    OpenWeb {
        server: String,
        resource: String,
    },
    KubeLogin {
        server: String,
        resource: String,
    },
    CopyAddress {
        id: u64,
    },
    StopTunnel {
        id: u64,
    },
    StopSession {
        id: u64,
    },
    CopyServerUrl {
        server: String,
    },
    OpenRequests {
        server: String,
    },
    OpenOrganizations {
        server: String,
    },
    CloseOrganizations,
    Login {
        server: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        org: Option<String>,
    },
    SwitchOrganization {
        server: String,
        org: String,
    },
    CancelLogin,
    OpenLoginUrl,
    Relogin {
        server: String,
    },
    Logout {
        server: String,
    },
    CopyPath {
        which: CopyPath,
    },
    CopyLogs,
    ClearLogs,
    ClearHistory,
    AddServer,
    AddServerCustom,
    DownloadWerbot,
    CheckAppUpdate,
    DownloadAppUpdate,
    OpenReleases,
    Refresh,
    HidePanel,
    Quit,
    SetAutostart {
        enabled: bool,
    },
    SetLightweight {
        enabled: bool,
    },
    SetLogging {
        enabled: bool,
    },
    SetMcpEnabled {
        enabled: bool,
    },
    SetMcpPort {
        value: u16,
    },
    SetPollSeconds {
        value: u64,
    },
    SetTheme {
        value: Theme,
    },
    SetTerminal {
        value: String,
    },
    OpenMain {
        page: Page,
    },
}

#[cfg(test)]
#[path = "action/tests.rs"]
mod tests;
