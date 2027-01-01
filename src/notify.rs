use crate::poll::Event;

pub fn text(ev: &Event) -> String {
    match ev {
        Event::Granted { resource, .. } => format!("Access to {resource} granted"),
        Event::Ended { resource, .. } => format!("Access to {resource} ended"),
        Event::ApprovalWanted {
            requester,
            resource,
            ..
        } => format!("{requester} asks for {resource}"),
        Event::SessionExpired { server } => {
            format!("Session on {server} expired; Re-login")
        }
    }
}

pub fn tunnel_closed(resource: &str, last: &str) -> String {
    let last = last.trim();
    if last.is_empty() {
        format!("Tunnel {resource} closed")
    } else {
        format!("Tunnel {resource} closed: {last}")
    }
}

fn is_open(response: &notify_rust::NotificationResponse) -> bool {
    response.is_default_action()
        || matches!(response, notify_rust::NotificationResponse::Action(action) if action == "default")
}

#[cfg(target_os = "macos")]
const MACOS_BUNDLE_ID: &str = "com.werbot.tray";

fn init() {
    #[cfg(target_os = "macos")]
    {
        use std::sync::Once;
        static INIT: Once = Once::new();
        // notify-rust otherwise resolves the default application with AppleScript
        // (`get id of application "use_default"`), which opens a blocking chooser.
        INIT.call_once(|| {
            let _ = notify_rust::set_application(MACOS_BUNDLE_ID);
        });
    }
}

pub fn show(body: &str) {
    init();
    if let Err(err) = notify_rust::Notification::new()
        .summary("werbot")
        .body(body)
        .show()
    {
        crate::log::warn(format!("notification: {err}"));
    }
}

/// Logs `message` as an error and shows it as a notification.
pub fn error(message: &str) {
    crate::log::error(message);
    show(message);
}

pub fn show_with_link(body: &str, url: String) {
    init();
    let body = body.to_string();
    std::thread::spawn(move || {
        let handle = notify_rust::Notification::new()
            .summary("werbot")
            .body(&body)
            .action("default", "Open")
            .show();
        match handle {
            Ok(handle) => {
                let _ = handle.wait_for_response(
                    move |response: &notify_rust::NotificationResponse| {
                        if is_open(response)
                            && let Err(err) = open::that_detached(&url)
                        {
                            show(&err.to_string());
                        }
                    },
                );
            }
            Err(err) => crate::log::warn(format!("notification: {err}")),
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_text() {
        assert_eq!(
            text(&Event::Granted {
                server: "https://w.example.com".into(),
                resource: "pg".into(),
            }),
            "Access to pg granted"
        );
        assert_eq!(
            text(&Event::Ended {
                server: "https://w.example.com".into(),
                resource: "pg".into(),
            }),
            "Access to pg ended"
        );
        assert_eq!(
            text(&Event::ApprovalWanted {
                server: "https://w.example.com".into(),
                requester: "bob".into(),
                resource: "pg".into(),
            }),
            "bob asks for pg"
        );
        assert_eq!(
            text(&Event::SessionExpired {
                server: "https://w.example.com".into(),
            }),
            "Session on https://w.example.com expired; Re-login"
        );
    }

    #[test]
    fn tunnel_closed_text() {
        assert_eq!(
            tunnel_closed("pg", "werbot: boom"),
            "Tunnel pg closed: werbot: boom"
        );
        assert_eq!(tunnel_closed("pg", ""), "Tunnel pg closed");
        let profile = "the saved profile now belongs to another organization or user (a login ran meanwhile); start the command again";
        assert_eq!(
            tunnel_closed("cluster", profile),
            format!("Tunnel cluster closed: {profile}")
        );
    }

    #[test]
    fn open_response_rules() {
        use notify_rust::NotificationResponse::{Action, Default};
        assert!(is_open(&Default));
        assert!(is_open(&Action("default".to_string())));
        assert!(!is_open(&Action("other".to_string())));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_bundle_id_matches_info_plist() {
        let plist = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/packaging/macos/Info.plist"
        ))
        .unwrap();
        let entry = format!("<key>CFBundleIdentifier</key>\n  <string>{MACOS_BUNDLE_ID}</string>");
        assert!(plist.contains(&entry));
    }
}
