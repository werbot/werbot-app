use std::collections::HashMap;
use std::sync::mpsc::Sender;

use auto_launch::AutoLaunch;
use tao::event_loop::EventLoopProxy;
use tray_icon::menu::{Menu, MenuEvent, MenuId};

use crate::cli::Cli;
use crate::config::Config;
use crate::menu::{self, Action};
use crate::notify;
use crate::poll::{Event, Snapshot};
use crate::term;
use crate::tunnels::{TunnelEvent, Tunnels};

#[derive(Debug)]
pub enum UserEvent {
    Menu(MenuEvent),
    Poll(Snapshot, Vec<Event>),
    Tunnel(TunnelEvent),
    Done(String),
}

pub struct App {
    cfg: Config,
    cli: Cli,
    snap: Snapshot,
    tunnels: Tunnels,
    actions: HashMap<MenuId, Action>,
    wake: Sender<()>,
    proxy: EventLoopProxy<UserEvent>,
    autostart: Option<AutoLaunch>,
}

impl App {
    pub fn new(
        cfg: Config,
        cli: Cli,
        tunnels: Tunnels,
        wake: Sender<()>,
        proxy: EventLoopProxy<UserEvent>,
        autostart: Option<AutoLaunch>,
    ) -> Self {
        Self {
            cfg,
            cli,
            snap: Snapshot::new(),
            tunnels,
            actions: HashMap::new(),
            wake,
            proxy,
            autostart,
        }
    }

    pub fn menu(&mut self) -> Menu {
        let autostart = self
            .autostart
            .as_ref()
            .and_then(|launcher| launcher.is_enabled().ok())
            .unwrap_or(false);
        let (menu, actions) = menu::build(&self.snap, &self.tunnels.list(), autostart);
        self.actions = actions;
        menu
    }

    pub fn handle(&mut self, ev: UserEvent) -> Option<(Menu, bool)> {
        match ev {
            UserEvent::Menu(event) => {
                let action = self.actions.get(event.id()).cloned()?;
                match action {
                    Action::OpenTerminal { server, resource } => {
                        self.open_terminal(&server, &["ssh", &resource]);
                    }
                    Action::RequestAccess { server, resource } => {
                        self.open_terminal(&server, &["request", &resource]);
                    }
                    Action::Connect { server, resource } => {
                        if let Err(err) = self.tunnels.start(&self.cli, &server, &resource) {
                            notify::show(&err);
                        }
                        return None;
                    }
                    Action::CopyAddress(addr) => self.copy(&addr),
                    Action::StopTunnel(id) => {
                        self.tunnels.stop(id);
                        return None;
                    }
                    Action::OpenRequests(server) => self.open_url(requests_url(&server)),
                    Action::Relogin(server) => {
                        self.auth(server, "login", "Logged in to");
                        return None;
                    }
                    Action::Logout(server) => {
                        self.auth(server, "logout", "Logged out of");
                        return None;
                    }
                    Action::AddServer => {
                        if let Err(err) = term::open(
                            self.cfg.terminal.as_deref(),
                            &self.cfg.werbot_path,
                            None,
                            &["login"],
                        ) {
                            notify::show(&err);
                        }
                    }
                    Action::ToggleAutostart => {
                        self.toggle_autostart();
                        return Some((self.menu(), false));
                    }
                    Action::Quit => {
                        self.tunnels.stop_all();
                        return Some((self.menu(), true));
                    }
                }
            }
            UserEvent::Poll(snapshot, events) => {
                self.snap = snapshot;
                for event in &events {
                    match event {
                        Event::ApprovalWanted { server, .. } => {
                            notify::show_with_link(&notify::text(event), requests_url(server));
                        }
                        _ => notify::show(&notify::text(event)),
                    }
                }
                return Some((self.menu(), false));
            }
            UserEvent::Tunnel(event) => {
                if let Some((resource, last)) = self.tunnels.on_event(&event) {
                    notify::show(&notify::tunnel_closed(&resource, &last));
                }
                return Some((self.menu(), false));
            }
            UserEvent::Done(body) => notify::show(&body),
        }
        None
    }

    fn open_terminal(&self, server: &str, args: &[&str]) {
        if let Err(err) = term::open(
            self.cfg.terminal.as_deref(),
            &self.cfg.werbot_path,
            Some(server),
            args,
        ) {
            notify::show(&err);
        }
    }

    fn open_url(&self, url: String) {
        if let Err(err) = open::that_detached(url) {
            notify::show(&err.to_string());
        }
    }

    fn copy(&self, addr: &str) {
        let copied = arboard::Clipboard::new()
            .and_then(|mut clipboard| clipboard.set_text(addr.to_string()));
        if let Err(err) = copied {
            notify::show(&err.to_string());
        }
    }

    fn auth(&self, server: String, command: &'static str, done: &'static str) {
        let cli = self.cli.clone();
        let proxy = self.proxy.clone();
        let wake = self.wake.clone();
        std::thread::spawn(move || {
            let body = match cli.run_auth(Some(&server), &[command]) {
                Ok(_) => format!("{done} {server}"),
                Err(err) => format!("{server}: {err}"),
            };
            let _ = proxy.send_event(UserEvent::Done(body));
            let _ = wake.send(());
        });
    }

    fn toggle_autostart(&self) {
        let Some(launcher) = &self.autostart else {
            return;
        };
        let enabled = launcher.is_enabled().unwrap_or(false);
        let toggled = if enabled {
            launcher.disable()
        } else {
            launcher.enable()
        };
        if let Err(err) = toggled {
            notify::show(&err.to_string());
        }
    }
}

fn requests_url(server: &str) -> String {
    format!("{}/requests", server.trim_end_matches('/'))
}
