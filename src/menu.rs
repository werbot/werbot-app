use std::collections::HashMap;

use tray_icon::menu::{CheckMenuItem, Menu, MenuId, MenuItem, Submenu};

use crate::cli::Resource;
use crate::poll::{ServerState, Snapshot};
use crate::term;
use crate::tunnels::Tunnel;

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    OpenTerminal { server: String, resource: String },
    Connect { server: String, resource: String },
    RequestAccess { server: String, resource: String },
    CopyAddress(String),
    StopTunnel(u64),
    OpenRequests(String),
    Relogin(String),
    Logout(String),
    AddServer,
    ToggleAutostart,
    Quit,
}

pub fn resource_actions(server: &str, r: &Resource) -> Vec<Action> {
    if !term::valid_server(server) || !term::valid_name(&r.name) {
        return Vec::new();
    }
    match r.access.as_str() {
        "yes" => {
            let mut actions = Vec::new();
            if has_kind(r, &["stream", "datagram"]) {
                actions.push(Action::Connect {
                    server: server.to_string(),
                    resource: r.name.clone(),
                });
            }
            if has_kind(r, &["terminal", "exec", "stream"]) {
                actions.push(Action::OpenTerminal {
                    server: server.to_string(),
                    resource: r.name.clone(),
                });
            }
            actions
        }
        "request" if r.requestable => vec![Action::RequestAccess {
            server: server.to_string(),
            resource: r.name.clone(),
        }],
        _ => Vec::new(),
    }
}

fn has_kind(r: &Resource, kinds: &[&str]) -> bool {
    r.kinds.iter().any(|kind| kinds.contains(&kind.as_str()))
}

pub fn title(server: &str, s: &ServerState) -> String {
    if s.expired {
        format!("● {} — session expired", host(server))
    } else if let Some(error) = &s.error {
        format!("● {} — {error}", host(server))
    } else {
        format!("● {} ({})", host(server), s.login)
    }
}

fn host(server: &str) -> &str {
    let rest = server
        .strip_prefix("https://")
        .or_else(|| server.strip_prefix("http://"))
        .unwrap_or(server);
    rest.strip_suffix('/').unwrap_or(rest)
}

fn action_label(action: &Action) -> &'static str {
    match action {
        Action::Connect { .. } => "Connect",
        Action::OpenTerminal { .. } => "Open terminal",
        Action::RequestAccess { .. } => "Request access…",
        _ => "",
    }
}

fn row_label(r: &Resource) -> String {
    let kind = r.kinds.first().map(String::as_str).unwrap_or("request");
    format!("{}  {kind}", r.name)
}

pub fn build(
    snap: &Snapshot,
    tunnels: &[Tunnel],
    autostart: bool,
) -> (Menu, HashMap<MenuId, Action>) {
    let menu = Menu::new();
    let mut actions = HashMap::new();

    for (server, state) in snap {
        let submenu = Submenu::new(title(server, state), true);
        let enabled = !state.expired && state.error.is_none();

        for resource in &state.resources {
            let row = row_label(resource);
            let choices = resource_actions(server, resource);
            if !enabled || choices.is_empty() {
                let item = MenuItem::new(row, false, None);
                let _ = submenu.append(&item);
                continue;
            }
            let choices_menu = Submenu::new(row, true);
            for choice in choices {
                let item = MenuItem::new(action_label(&choice), true, None);
                actions.insert(item.id().clone(), choice);
                let _ = choices_menu.append(&item);
            }
            let _ = submenu.append(&choices_menu);
        }

        for tunnel in tunnels.iter().filter(|tunnel| tunnel.server == *server) {
            let Some(addr) = &tunnel.addr else {
                continue;
            };
            let row = Submenu::new(format!("Tunnels: {} → {addr}", tunnel.resource), true);
            let copy = MenuItem::new("Copy address", true, None);
            actions.insert(copy.id().clone(), Action::CopyAddress(addr.clone()));
            let _ = row.append(&copy);
            let stop = MenuItem::new("Stop", true, None);
            actions.insert(stop.id().clone(), Action::StopTunnel(tunnel.id));
            let _ = row.append(&stop);
            let _ = submenu.append(&row);
        }

        if !state.to_approve.is_empty() {
            let item = MenuItem::new(
                format!("{} requests to approve", state.to_approve.len()),
                true,
                None,
            );
            actions.insert(item.id().clone(), Action::OpenRequests(server.clone()));
            let _ = submenu.append(&item);
        }

        let relogin = MenuItem::new("Re-login", true, None);
        actions.insert(relogin.id().clone(), Action::Relogin(server.clone()));
        let _ = submenu.append(&relogin);
        let logout = MenuItem::new("Logout", true, None);
        actions.insert(logout.id().clone(), Action::Logout(server.clone()));
        let _ = submenu.append(&logout);

        let _ = menu.append(&submenu);
    }

    let add = MenuItem::new("Add server…", true, None);
    actions.insert(add.id().clone(), Action::AddServer);
    let _ = menu.append(&add);
    let start = CheckMenuItem::new("Start at login", true, autostart, None);
    actions.insert(start.id().clone(), Action::ToggleAutostart);
    let _ = menu.append(&start);
    let quit = MenuItem::new("Quit", true, None);
    actions.insert(quit.id().clone(), Action::Quit);
    let _ = menu.append(&quit);

    (menu, actions)
}

#[cfg(test)]
#[path = "menu/tests.rs"]
mod tests;
