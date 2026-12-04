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
    format!("Tunnel {resource} closed: {last}")
}

pub fn show(body: &str) {
    let _ = notify_rust::Notification::new()
        .summary("werbot")
        .body(body)
        .show();
}

pub fn show_with_link(body: &str, url: String) {
    let body = body.to_string();
    std::thread::spawn(move || {
        let handle = notify_rust::Notification::new()
            .summary("werbot")
            .body(&body)
            .action("default", "Open")
            .show();
        if let Ok(handle) = handle {
            let _ =
                handle.wait_for_response(move |response: &notify_rust::NotificationResponse| {
                    if response.is_default_action() {
                        let _ = open::that_detached(&url);
                    }
                });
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
    }
}
