use std::path::{Path, PathBuf};
#[cfg(unix)]
use std::sync::mpsc::{self, Receiver};
#[cfg(unix)]
use std::time::{Duration, Instant};

use super::*;
use crate::cli::Cli;

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "werbot-tray-sessions-{name}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[cfg(unix)]
fn fake_cli(path: &Path, body: &str) -> Cli {
    use std::os::unix::fs::PermissionsExt;

    std::fs::write(path, body).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    Cli::new(path.to_path_buf())
}

#[cfg(unix)]
fn recv(events: &Receiver<SessionEvent>) -> SessionEvent {
    events
        .recv_timeout(Duration::from_secs(5))
        .expect("session event")
}

#[cfg(unix)]
fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !done() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[cfg(unix)]
fn session_stem(root: &Path) -> String {
    let mut markers = std::fs::read_dir(root)
        .unwrap()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.ends_with(".marker"))
        });
    let marker = markers.next().expect("missing .marker file");
    assert!(
        markers.next().is_none(),
        "expected one .marker file in {}",
        root.display()
    );
    marker
        .file_stem()
        .and_then(|stem| stem.to_str())
        .expect("marker stem")
        .to_string()
}

#[test]
fn unix_script_quotes_and_traps() {
    let script = unix_script(
        Path::new("/tmp/marker file"),
        Path::new("/tmp/pid file"),
        Path::new("/opt/w bin/werbot"),
        "https://w.example.com",
        &["ssh", "pg"],
    );
    for needle in [
        "#!/bin/sh",
        "marker='/tmp/marker file'",
        "pidfile='/tmp/pid file'",
        "if [ ! -f \"$marker\" ]; then",
        "echo $$ > \"$pidfile\"",
        "cleanup() {",
        "kill \"$child\" 2>/dev/null",
        "rm -f \"$marker\" \"$pidfile\"",
        "trap 'cleanup; exit 143' TERM",
        "trap cleanup EXIT",
        "exec 3<&0",
        "env WERBOT_SERVER='https://w.example.com' '/opt/w bin/werbot' 'ssh' 'pg' <&3 3<&- &",
        "child=$!",
        "wait \"$child\"",
    ] {
        assert!(
            script.contains(needle),
            "unix script is missing {needle:?}:\n{script}"
        );
    }
    assert_eq!(
        script.matches("if [ ! -f \"$marker\" ]").count(),
        2,
        "the wrapper must re-check the marker after writing its pid"
    );
    let traps = script.find("trap cleanup EXIT").unwrap();
    let pid = script.find("echo $$ > \"$pidfile\"").unwrap();
    assert!(
        traps < pid,
        "the wrapper must install its traps before publishing its pid:\n{script}"
    );
}

#[test]
fn windows_scripts_run_cli_through_powershell() {
    let (cmd, ps1) = windows_scripts(
        Path::new(r"C:\data\sessions\1.marker"),
        Path::new(r"C:\data\sessions\1.pid"),
        Path::new(r"C:\data\sessions\1.ps1"),
        Path::new(r"C:\Program Files\werbot\werbot.exe"),
        "https://w.example.com",
        &["ssh", "pg"],
    );
    assert!(cmd.contains("powershell"));
    assert!(cmd.contains(r"C:\data\sessions\1.ps1"));
    for needle in [
        "Test-Path",
        "Set-Content",
        "$env:WERBOT_SERVER = 'https://w.example.com'",
        r"& 'C:\Program Files\werbot\werbot.exe' 'ssh' 'pg'",
        "finally",
        "Remove-Item",
    ] {
        assert!(
            ps1.contains(needle),
            "powershell wrapper is missing {needle:?}:\n{ps1}"
        );
    }
    assert_eq!(
        ps1.matches("Test-Path -LiteralPath $marker").count(),
        2,
        "the wrapper must re-check the marker after writing its pid"
    );
}

#[test]
fn new_clears_stale_files() {
    let dir = temp("stale");
    let root = dir.join("sessions");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("1.marker"), b"").unwrap();

    let sessions = Sessions::new(root.clone(), |_| {});

    assert!(sessions.list().is_empty());
    assert!(!root.join("1.marker").exists());
}

#[test]
fn start_uses_unique_hash_file_names() {
    let dir = temp("hash-names");
    let root = dir.join("sessions");
    let mut sessions = Sessions::new(root.clone(), |_| {});
    let cli = Cli::new(dir.join("werbot"));

    for resource in ["pg", "db"] {
        sessions
            .start_with(
                &cli,
                "https://w.example.com",
                resource,
                SessionAction::Open,
                |script| {
                    assert!(script.exists(), "script was not written");
                    Ok(())
                },
            )
            .unwrap();
    }

    let entries: Vec<_> = sessions.entries.values().collect();
    assert_eq!(entries.len(), 2);
    let mut stems = Vec::new();
    for entry in entries {
        let stem = entry
            .marker
            .file_stem()
            .and_then(|stem| stem.to_str())
            .expect("marker stem");
        assert_eq!(stem.len(), 32, "session file stem must be a hash: {stem}");
        assert!(
            stem.bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f')),
            "session file stem must be lowercase hex: {stem}"
        );
        assert!(entry.marker.exists());
        for path in &entry.files {
            assert_eq!(
                path.file_stem().and_then(|name| name.to_str()),
                Some(stem),
                "session files must share the hash stem"
            );
        }
        stems.push(stem.to_string());
    }
    assert_ne!(stems[0], stems[1]);

    for session in sessions.list() {
        sessions.stop(session.id);
    }
}

#[test]
fn session_actions_use_expected_args_and_labels() {
    let dir = temp("kube-args");
    let root = dir.join("sessions");
    let mut sessions = Sessions::new(root.clone(), |_| {});
    let cli = Cli::new(dir.join("werbot"));

    assert_eq!(SessionAction::Open.as_str(), "open");
    assert_eq!(SessionAction::Request.as_str(), "request");
    assert_eq!(SessionAction::KubeLogin.as_str(), "kube_login");

    let id = sessions
        .start_with(
            &cli,
            "https://w.example.com",
            "cluster",
            SessionAction::KubeLogin,
            |_| Ok(()),
        )
        .unwrap();
    let entry = sessions.entries.get(&id).unwrap();
    let script = entry
        .files
        .iter()
        .find(|path| {
            matches!(
                path.extension().and_then(|ext| ext.to_str()),
                Some("sh" | "ps1")
            )
        })
        .expect("session script");
    let text = std::fs::read_to_string(script).unwrap();
    assert!(
        text.contains("'kube' 'login' 'cluster'"),
        "kube login args missing:\n{text}"
    );
    assert_eq!(sessions.list()[0].action, SessionAction::KubeLogin);
    sessions.stop(id);
}

#[test]
fn start_rejects_invalid_server_and_resource() {
    let dir = temp("invalid");
    let mut sessions = Sessions::new(dir.join("sessions"), |_| {});
    let cli = Cli::new(dir.join("werbot"));
    for (server, resource, expected) in [
        ("ftp://x", "pg", "invalid server"),
        ("https://w.example.com", "PG", "invalid resource name"),
    ] {
        let err = sessions
            .start_with(&cli, server, resource, SessionAction::Open, |_| Ok(()))
            .unwrap_err();
        assert_eq!(err, expected);
    }
    assert!(sessions.list().is_empty());
}

#[test]
fn launch_error_cleans_files_and_keeps_no_session() {
    let dir = temp("launch-error");
    let root = dir.join("sessions");
    let mut sessions = Sessions::new(root.clone(), |_| {});
    let cli = Cli::new(dir.join("werbot"));

    let err = sessions
        .start_with(
            &cli,
            "https://w.example.com",
            "pg",
            SessionAction::Open,
            |_| Err("boom".into()),
        )
        .unwrap_err();

    assert_eq!(err, "boom");
    assert!(sessions.list().is_empty());
    assert_eq!(std::fs::read_dir(&root).unwrap().count(), 0);
}

#[cfg(unix)]
#[test]
fn unix_script_keeps_terminal_stdin_for_cli() {
    use std::fs::File;
    use std::os::fd::FromRawFd;
    use std::process::Stdio;

    let dir = temp("tty");
    let root = dir.join("sessions");
    let log = dir.join("tty.log");
    let cli = fake_cli(
        &dir.join("werbot"),
        &format!(
            "#!/bin/sh\nif [ -t 0 ]; then echo tty > '{}'; else echo notty > '{}'; fi\nexit 0\n",
            log.display(),
            log.display()
        ),
    );
    let (sender, events) = mpsc::channel();
    let mut sessions = Sessions::new(root, move |event| sender.send(event).unwrap());

    let mut master = -1;
    let mut slave = -1;
    // SAFETY: openpty initializes both file descriptors on success.
    let rc = unsafe {
        libc::openpty(
            &mut master,
            &mut slave,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    assert_eq!(rc, 0, "openpty failed");
    // SAFETY: fds were just opened by openpty and are owned here.
    let master = unsafe { File::from_raw_fd(master) };
    let slave = unsafe { File::from_raw_fd(slave) };

    let id = sessions
        .start_with(
            &cli,
            "https://w.example.com",
            "pg",
            SessionAction::Open,
            |script| {
                std::process::Command::new(script)
                    .stdin(Stdio::from(slave))
                    .spawn()
                    .map(|_| ())
                    .map_err(|err| err.to_string())
            },
        )
        .unwrap();
    let event = recv(&events);
    drop(master);
    assert_eq!(event, SessionEvent::Ended { id });
    assert_eq!(std::fs::read_to_string(&log).unwrap().trim(), "tty");
}

#[cfg(unix)]
#[test]
fn normal_exit_removes_marker_and_emits_ended() {
    let dir = temp("normal-exit");
    let root = dir.join("sessions");
    let cli = fake_cli(&dir.join("werbot"), "#!/bin/sh\nexit 0\n");
    let (sender, events) = mpsc::channel();
    let mut sessions = Sessions::new(root.clone(), move |event| sender.send(event).unwrap());

    let id = sessions
        .start_with(
            &cli,
            "https://w.example.com",
            "pg",
            SessionAction::Open,
            |script| {
                std::process::Command::new(script)
                    .spawn()
                    .map(|_| ())
                    .map_err(|err| err.to_string())
            },
        )
        .unwrap();
    assert_eq!(sessions.list().len(), 1);

    let event = recv(&events);
    assert_eq!(event, SessionEvent::Ended { id });
    let ended = sessions.on_event(&event).expect("ended session");
    assert_eq!(ended.id, id);
    assert_eq!(ended.server, "https://w.example.com");
    assert_eq!(ended.resource, "pg");
    assert_eq!(ended.action, SessionAction::Open);
    assert!(sessions.list().is_empty());
    assert_eq!(std::fs::read_dir(&root).unwrap().count(), 0);
}

#[cfg(unix)]
#[test]
fn multiple_sessions_end_on_the_shared_watcher() {
    let dir = temp("multi");
    let root = dir.join("sessions");
    let cli = fake_cli(&dir.join("werbot"), "#!/bin/sh\nexit 0\n");
    let (sender, events) = mpsc::channel();
    let mut sessions = Sessions::new(root, move |event| sender.send(event).unwrap());

    let mut ids = Vec::new();
    for resource in ["pg", "db"] {
        let id = sessions
            .start_with(
                &cli,
                "https://w.example.com",
                resource,
                SessionAction::Open,
                |script| {
                    std::process::Command::new(script)
                        .spawn()
                        .map(|_| ())
                        .map_err(|err| err.to_string())
                },
            )
            .unwrap();
        ids.push(id);
    }

    let mut ended = Vec::new();
    for _ in 0..2 {
        let event = recv(&events);
        let session = sessions.on_event(&event).expect("session");
        ended.push(session.id);
    }
    ended.sort_unstable();
    assert_eq!(ended, ids);
    assert!(sessions.list().is_empty());
}

#[cfg(unix)]
#[test]
fn start_then_stop_kills_wrapper_and_cleans_marker() {
    let dir = temp("stop");
    let root = dir.join("sessions");
    let log = dir.join("args.log");
    let cli = fake_cli(
        &dir.join("werbot"),
        &format!(
            "#!/bin/sh\necho \"$@\" > '{}'\ntrap 'exit 0' TERM\nwhile true; do sleep 0.1; done\n",
            log.display()
        ),
    );
    let (sender, events) = mpsc::channel();
    let mut sessions = Sessions::new(root.clone(), move |event| sender.send(event).unwrap());

    let id = sessions
        .start_with(
            &cli,
            "https://w.example.com",
            "db",
            SessionAction::Request,
            |script| {
                let mut child = std::process::Command::new(script)
                    .spawn()
                    .map_err(|err| err.to_string())?;
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
                Ok(())
            },
        )
        .unwrap();
    let stem = session_stem(&root);
    let marker = root.join(format!("{stem}.marker"));
    let pidfile = root.join(format!("{stem}.pid"));
    wait_until("wrapper start", || marker.exists() && pidfile.exists());
    wait_until("cli start", || {
        std::fs::read_to_string(&log).is_ok_and(|text| !text.trim().is_empty())
    });
    assert_eq!(std::fs::read_to_string(&log).unwrap().trim(), "request db");

    let pid: i32 = std::fs::read_to_string(&pidfile)
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    let stopped = sessions.stop(id).expect("stopped session");
    assert_eq!(stopped.action, SessionAction::Request);
    assert!(sessions.list().is_empty());
    wait_until("marker removal", || !marker.exists());
    wait_until("wrapper exit", || unsafe { libc::kill(pid, 0) != 0 });

    let event = recv(&events);
    assert_eq!(event, SessionEvent::Ended { id });
    assert!(sessions.on_event(&event).is_none());
}

#[cfg(unix)]
#[test]
fn closed_terminal_emits_ended() {
    let dir = temp("closed");
    let root = dir.join("sessions");
    let cli = fake_cli(
        &dir.join("werbot"),
        "#!/bin/sh\ntrap 'exit 0' TERM\nwhile true; do sleep 0.1; done\n",
    );
    let (sender, events) = mpsc::channel();
    let mut sessions = Sessions::new(root.clone(), move |event| sender.send(event).unwrap());

    let id = sessions
        .start_with(
            &cli,
            "https://w.example.com",
            "pg",
            SessionAction::Open,
            |script| {
                std::process::Command::new(script)
                    .spawn()
                    .map(|_| ())
                    .map_err(|err| err.to_string())
            },
        )
        .unwrap();
    let stem = session_stem(&root);
    let pidfile = root.join(format!("{stem}.pid"));
    wait_until("wrapper start", || pidfile.exists());
    let pid: i32 = std::fs::read_to_string(&pidfile)
        .unwrap()
        .trim()
        .parse()
        .unwrap();

    // Closing a terminal sends SIGHUP/SIGTERM to the wrapper.
    unsafe {
        libc::kill(pid, libc::SIGTERM);
    }

    let event = recv(&events);
    assert_eq!(event, SessionEvent::Ended { id });
    assert!(sessions.on_event(&event).is_some());
    assert!(sessions.list().is_empty());
}
