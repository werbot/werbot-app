use std::fs;
use std::path::PathBuf;

use super::*;

fn temp(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("werbot-tray-config-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn base(dir: &Path) -> Config {
    Config {
        werbot_path: Some(dir.join("werbot")),
        terminal: None,
        poll_seconds: 60,
        theme: Theme::System,
        lightweight: false,
        logging: true,
        default_server: crate::login::CLOUD.into(),
    }
}

#[test]
fn load_defaults_when_missing() {
    let dir = temp("defaults");
    let cfg = load(&dir.join("config")).unwrap();
    assert_eq!(cfg.werbot_path, None);
    assert_eq!(cfg.terminal, None);
    assert_eq!(cfg.poll_seconds, 60);
    assert_eq!(cfg.theme, Theme::System);
    assert!(!cfg.lightweight);
    assert!(cfg.logging);
    assert_eq!(cfg.default_server, crate::login::CLOUD);
}

#[test]
fn load_full_file() {
    let dir = temp("full");
    let werbot = dir.join("werbot");
    let file = serde_json::json!({
        "werbot_path": werbot,
        "terminal": ["alacritty", "-e"],
        "poll_seconds": 30,
        "theme": "dark",
        "lightweight": true,
        "logging": false,
        "default_server": "https://self.example.com",
    });
    fs::write(dir.join("config.json"), file.to_string()).unwrap();
    let cfg = load(&dir).unwrap();
    assert_eq!(cfg.werbot_path, Some(werbot));
    assert_eq!(
        cfg.terminal,
        Some(vec!["alacritty".to_string(), "-e".to_string()])
    );
    assert_eq!(cfg.poll_seconds, 30);
    assert_eq!(cfg.theme, Theme::Dark);
    assert!(cfg.lightweight);
    assert!(!cfg.logging);
    assert_eq!(cfg.default_server, "https://self.example.com");
}

#[test]
fn save_omits_werbot_path_when_none() {
    let dir = temp("save-no-werbot");
    let mut cfg = base(&dir);
    cfg.werbot_path = None;
    save(&dir, &cfg).unwrap();
    let text = fs::read_to_string(dir.join("config.json")).unwrap();
    assert!(!text.contains("\"werbot_path\""), "{text}");
    assert_eq!(load(&dir).unwrap().werbot_path, None);
}

#[test]
fn save_keeps_explicit_werbot_path() {
    let dir = temp("save-werbot");
    let cfg = base(&dir);
    save(&dir, &cfg).unwrap();
    assert_eq!(load(&dir).unwrap().werbot_path, cfg.werbot_path);
}

#[test]
fn normalizes_default_server() {
    let dir = temp("default-server-normalized");
    fs::write(
        dir.join("config.json"),
        r#"{"default_server":"werbot.net/"}"#,
    )
    .unwrap();
    let cfg = load(&dir).unwrap();
    assert_eq!(cfg.default_server, crate::login::CLOUD);
}

#[test]
fn rejects_invalid_default_server() {
    let dir = temp("default-server-invalid");
    fs::write(dir.join("config.json"), r#"{"default_server":"ftp://x"}"#).unwrap();
    let err = load(&dir).unwrap_err();
    assert!(err.starts_with("default_server: "), "{err}");
}

#[test]
fn rejects_relative_path() {
    let dir = temp("relative");
    fs::write(dir.join("config.json"), r#"{"werbot_path":"bin/werbot"}"#).unwrap();
    assert_eq!(load(&dir), Err("werbot_path must be absolute".to_string()));
}

#[test]
fn rejects_empty_terminal() {
    let dir = temp("empty-terminal");
    fs::write(dir.join("config.json"), r#"{"terminal":[]}"#).unwrap();
    assert_eq!(load(&dir), Err("terminal must not be empty".to_string()));
}

#[test]
fn rejects_short_poll() {
    let dir = temp("short-poll");
    fs::write(dir.join("config.json"), r#"{"poll_seconds":9}"#).unwrap();
    assert_eq!(
        load(&dir),
        Err("poll_seconds must be at least 10".to_string())
    );
}

#[test]
fn rejects_long_poll() {
    let dir = temp("long-poll");
    fs::write(dir.join("config.json"), r#"{"poll_seconds":3601}"#).unwrap();
    assert_eq!(
        load(&dir),
        Err("poll_seconds must be at most 3600".to_string())
    );
}

#[test]
fn rejects_unknown_theme() {
    let dir = temp("unknown-theme");
    fs::write(dir.join("config.json"), r#"{"theme":"sepia"}"#).unwrap();
    let err = load(&dir).unwrap_err();
    assert!(err.starts_with("config.json: "), "{err}");
}

#[test]
fn rejects_unknown_field() {
    let dir = temp("unknown");
    fs::write(dir.join("config.json"), r#"{"nope":true}"#).unwrap();
    let err = load(&dir).unwrap_err();
    assert!(err.starts_with("config.json: "), "{err}");
}

#[test]
fn theme_round_trip() {
    let dir = temp("theme-round-trip");
    let mut cfg = base(&dir);
    cfg.theme = Theme::Light;
    save(&dir, &cfg).unwrap();
    let loaded = load(&dir).unwrap();
    assert_eq!(loaded.theme, Theme::Light);
    assert_eq!(loaded.poll_seconds, 60);
}

#[test]
fn saves_full_file() {
    let dir = temp("save-full");
    let mut cfg = base(&dir);
    cfg.terminal = Some(vec!["alacritty".into(), "-e".into()]);
    cfg.poll_seconds = 120;
    cfg.lightweight = true;
    cfg.logging = false;
    cfg.default_server = "https://self.example.com".into();
    save(&dir, &cfg).unwrap();
    let loaded = load(&dir).unwrap();
    assert_eq!(loaded, cfg);
    assert_eq!(path(&dir), dir.join("config.json"));
    assert!(!dir.join("config.json.tmp").exists());
}

#[cfg(unix)]
#[test]
fn saves_private_file() {
    use std::os::unix::fs::PermissionsExt;

    let dir = temp("private");
    save(&dir, &base(&dir)).unwrap();
    let mode = fs::metadata(dir.join("config.json"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[test]
fn save_reports_directory_errors() {
    let dir = temp("save-error");
    fs::create_dir_all(dir.join("config.json.tmp")).unwrap();
    let err = save(&dir, &base(&dir)).unwrap_err();
    assert!(err.contains("config.json.tmp"), "{err}");
}
