use std::fs;
use std::path::PathBuf;

use super::*;

fn temp(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("werbot-tray-history-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn entry(started_at: u64, status: Status) -> Entry {
    Entry {
        server: "https://w.example.com".into(),
        resource: format!("res-{started_at}"),
        action: Action::Tunnel,
        started_at,
        ended_at: started_at + 5,
        status,
    }
}

#[test]
fn records_newest_first_and_caps_at_limit() {
    let dir = temp("cap");
    let path = dir.join("history.json");
    let mut history = History::load(path.clone()).unwrap();
    for i in 1..=(LIMIT as u64 + 5) {
        history.record(entry(i, Status::Completed)).unwrap();
    }

    let entries = history.entries();
    assert_eq!(entries.len(), LIMIT);
    assert_eq!(entries[0].started_at, LIMIT as u64 + 5);
    assert_eq!(entries[entries.len() - 1].started_at, 6);

    let reloaded = History::load(path).unwrap();
    assert_eq!(reloaded.entries(), entries);
}

#[test]
fn persists_and_reloads() {
    let dir = temp("round-trip");
    let path = dir.join("history.json");
    let mut history = History::load(path.clone()).unwrap();
    let first = Pending {
        server: "https://w.example.com".into(),
        resource: "web".into(),
        action: Action::Open,
        started_at: 100,
    }
    .finish(Status::Completed, 160);
    let second = Pending {
        server: "https://werbot.net".into(),
        resource: "api".into(),
        action: Action::Request,
        started_at: 200,
    }
    .finish(Status::Error, 201);
    history.record(first).unwrap();
    history.record(second.clone()).unwrap();

    let loaded = History::load(path).unwrap();
    assert_eq!(loaded.entries().len(), 2);
    assert_eq!(loaded.entries()[0], second);
    assert_eq!(loaded.entries()[1].action, Action::Open);
    assert_eq!(loaded.entries()[1].status, Status::Completed);
}

#[test]
fn kube_action_serializes_and_labels() {
    let text = serde_json::to_string(&Action::Kube).unwrap();
    assert_eq!(text, "\"kube\"");
    assert_eq!(Action::Kube.as_str(), "kube");
    let parsed: Action = serde_json::from_str("\"kube\"").unwrap();
    assert_eq!(parsed, Action::Kube);
}

#[test]
fn load_missing_is_empty() {
    let dir = temp("missing");
    let history = History::load(dir.join("history.json")).unwrap();
    assert!(history.entries().is_empty());
}

#[test]
fn load_corrupt_file_returns_error() {
    let dir = temp("corrupt");
    let path = dir.join("history.json");
    fs::write(&path, "not json").unwrap();
    let err = History::load(path).unwrap_err();
    assert!(err.starts_with("history.json: "), "{err}");
}

#[test]
fn load_caps_oversized_file() {
    let dir = temp("load-cap");
    let path = dir.join("history.json");
    let entries: Vec<Entry> = (1..=(LIMIT as u64 + 1))
        .map(|i| entry(i, Status::Stopped))
        .collect();
    fs::write(&path, serde_json::to_vec(&entries).unwrap()).unwrap();

    let history = History::load(path).unwrap();
    assert_eq!(history.entries().len(), LIMIT);
    assert_eq!(history.entries()[0].started_at, 1);
    assert_eq!(history.entries()[LIMIT - 1].started_at, LIMIT as u64);
}

#[test]
fn clear_persists_empty_history() {
    let dir = temp("clear");
    let path = dir.join("history.json");
    let mut history = History::load(path.clone()).unwrap();
    history.record(entry(1, Status::Completed)).unwrap();

    history.clear().unwrap();
    assert!(history.entries().is_empty());
    assert_eq!(fs::read_to_string(&path).unwrap(), "[]");
    assert!(!dir.join("history.json.tmp").exists());
    assert!(History::load(path).unwrap().entries().is_empty());
}

#[test]
fn save_failure_reports_temp_path() {
    let dir = temp("save-error");
    fs::create_dir_all(dir.join("history.json.tmp")).unwrap();
    let mut history = History::load(dir.join("history.json")).unwrap();

    let err = history.record(entry(1, Status::Completed)).unwrap_err();
    assert!(err.contains("history.json.tmp"), "{err}");
    assert_eq!(history.entries().len(), 1);
}

#[cfg(unix)]
#[test]
fn saves_private_file() {
    use std::os::unix::fs::PermissionsExt;

    let dir = temp("private");
    let path = dir.join("history.json");
    let mut history = History::load(path.clone()).unwrap();
    history.record(entry(1, Status::Completed)).unwrap();

    let mode = fs::metadata(&path).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[test]
fn pending_finish_clamps_end_time_and_maps_status() {
    let pending = Pending {
        server: "https://w.example.com".into(),
        resource: "web".into(),
        action: Action::Open,
        started_at: 100,
    };
    let finished = pending.finish(Status::Stopped, 40);
    assert_eq!(finished.started_at, 100);
    assert_eq!(finished.ended_at, 100);
    assert_eq!(finished.status, Status::Stopped);

    assert_eq!(Action::Open.as_str(), "open");
    assert_eq!(Action::Request.as_str(), "request");
    assert_eq!(Action::Tunnel.as_str(), "tunnel");
    assert_eq!(Status::Completed.as_str(), "completed");
    assert_eq!(Status::Stopped.as_str(), "stopped");
    assert_eq!(Status::Error.as_str(), "error");
    assert_eq!(
        path(std::path::Path::new("/tmp/config")),
        PathBuf::from("/tmp/config/history.json")
    );
}
