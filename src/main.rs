#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod autostart;
mod cli;
mod config;
mod icon;
mod instance;
mod menu;
mod notify;
mod poll;
mod term;
mod tunnels;

use std::sync::mpsc::channel;
use std::time::Duration;

use tao::event::{Event, StartCause};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tray_icon::TrayIcon;
use tray_icon::menu::{Menu, MenuEvent};

use crate::app::{App, UserEvent};
use crate::cli::{Cli, MIN_WERBOT, check_version};
use crate::tunnels::Tunnels;

fn main() {
    let Some(dir) = config::dir() else {
        fail("cannot find the config directory");
    };
    let _lock = match instance::lock(&dir) {
        Ok(file) => file,
        Err(err) => fail(&err),
    };
    let exe = std::env::current_exe().unwrap_or_default();
    let cfg = match config::load(&dir, &exe) {
        Ok(cfg) => cfg,
        Err(err) => fail(&err),
    };
    let cli = Cli::new(cfg.werbot_path.clone());
    let version = match cli.version() {
        Ok(out) => out,
        Err(err) => fail(&err.to_string()),
    };
    if let Err(err) = check_version(&version, MIN_WERBOT, cfg!(debug_assertions)) {
        fail(&err);
    }
    let autostart = autostart::launcher(&exe).ok();

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    #[cfg(target_os = "macos")]
    let mut event_loop = event_loop;
    #[cfg(target_os = "macos")]
    {
        use tao::platform::macos::{ActivationPolicy, EventLoopExtMacOS};
        event_loop.set_activation_policy(ActivationPolicy::Accessory);
    }
    let proxy = event_loop.create_proxy();
    MenuEvent::set_event_handler(Some({
        let proxy = proxy.clone();
        move |event| {
            let _ = proxy.send_event(UserEvent::Menu(event));
        }
    }));

    let (wake, wake_rx) = channel();
    poll::spawn(
        cli.clone(),
        Duration::from_secs(cfg.poll_seconds),
        wake_rx,
        {
            let proxy = proxy.clone();
            move |snapshot, events| {
                let _ = proxy.send_event(UserEvent::Poll(snapshot, events));
            }
        },
    );
    let tunnels = Tunnels::new({
        let proxy = proxy.clone();
        move |event| {
            let _ = proxy.send_event(UserEvent::Tunnel(event));
        }
    });
    let mut app = App::new(cfg, cli, tunnels, wake, proxy, autostart);
    let mut tray: Option<TrayIcon> = None;

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::NewEvents(StartCause::Init) => match build_tray(app.menu()) {
                Ok(icon) => tray = Some(icon),
                Err(err) => {
                    notify::show(&format!("tray icon: {err}"));
                    *control_flow = ControlFlow::Exit;
                }
            },
            Event::UserEvent(event) => {
                if let Some((menu, quit)) = app.handle(event) {
                    if let Some(tray) = &tray {
                        tray.set_menu(Some(Box::new(menu)));
                    }
                    if quit {
                        *control_flow = ControlFlow::Exit;
                    }
                }
            }
            _ => {}
        }
    });
}

fn build_tray(menu: Menu) -> Result<TrayIcon, tray_icon::Error> {
    let builder = tray_icon::TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip("werbot");
    #[cfg(target_os = "macos")]
    let builder = builder.with_icon_templated(icon::icon());
    #[cfg(not(target_os = "macos"))]
    let builder = builder.with_icon(icon::icon());
    builder.build()
}

fn fail(message: &str) -> ! {
    notify::show(message);
    eprintln!("werbot-tray: {message}");
    std::process::exit(1);
}
