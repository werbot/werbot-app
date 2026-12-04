use std::path::Path;

use super::*;

#[test]
fn valid_name_rules() {
    assert!(valid_name("pg"));
    assert!(valid_name("a-1"));
    assert!(valid_name(&"a".repeat(63)));
    assert!(!valid_name(""));
    assert!(!valid_name(&"a".repeat(64)));
    assert!(!valid_name("Pg"));
    assert!(!valid_name("pg\"; rm -rf ~"));
    assert!(!valid_name("pg_1"));
}

#[test]
fn valid_server_rules() {
    assert!(valid_server("https://w.example.com"));
    assert!(valid_server("http://10.0.0.1:8080/"));
    assert!(!valid_server("ftp://x"));
    assert!(!valid_server("https://x/path"));
    assert!(!valid_server("https://x?q"));
    assert!(!valid_server("https://user@x"));
    assert!(!valid_server("https://x:0"));
    assert!(!valid_server("https://x:99999"));
    assert!(!valid_server("https://[::1]"));
    assert!(!valid_server("https://x'"));
}

#[test]
fn quoting_rules() {
    assert_eq!(sh_quote("a'b"), "'a'\\''b'");
    assert_eq!(applescript_quote("a\"b\\c"), "\"a\\\"b\\\\c\"");
    assert_eq!(
        cmd_quote("C:\\Program Files\\w.exe"),
        Some("\"C:\\Program Files\\w.exe\"".to_string())
    );
    assert_eq!(cmd_quote("C:\\100%\\w.exe"), None);
}

#[test]
fn argv_mac_golden() {
    let argv = argv(
        Os::Mac,
        &[],
        Path::new("/opt/w bin/werbot"),
        Some("https://w.example.com"),
        &["ssh", "pg"],
    )
    .unwrap();
    assert_eq!(
        argv,
        vec![
            "osascript",
            "-e",
            "tell application \"Terminal\" to do script \"env WERBOT_SERVER='https://w.example.com' '/opt/w bin/werbot' ssh pg\"",
            "-e",
            "tell application \"Terminal\" to activate",
        ]
    );
}

#[test]
fn argv_linux_golden() {
    let argv = argv(
        Os::Linux,
        &["alacritty".to_string(), "-e".to_string()],
        Path::new("/opt/w bin/werbot"),
        Some("https://w.example.com"),
        &["ssh", "pg"],
    )
    .unwrap();
    assert_eq!(
        argv,
        vec![
            "alacritty",
            "-e",
            "env",
            "WERBOT_SERVER=https://w.example.com",
            "/opt/w bin/werbot",
            "ssh",
            "pg",
        ]
    );
}

#[test]
fn argv_windows_golden() {
    let argv = argv(
        Os::Windows,
        &[],
        Path::new("C:\\Program Files\\werbot\\werbot.exe"),
        Some("https://w.example.com"),
        &["ssh", "pg"],
    )
    .unwrap();
    assert_eq!(
        argv,
        vec![
            "cmd.exe",
            "/k",
            "set \"WERBOT_SERVER=https://w.example.com\" && \"C:\\Program Files\\werbot\\werbot.exe\" ssh pg",
        ]
    );
}

#[test]
fn argv_rejects_bad_resource() {
    assert_eq!(
        argv(
            Os::Linux,
            &["xterm".to_string(), "-e".to_string()],
            Path::new("/opt/werbot"),
            Some("https://w.example.com"),
            &["ssh", "PG"],
        ),
        None
    );
}

#[test]
fn argv_rejects_bad_server() {
    assert_eq!(
        argv(
            Os::Linux,
            &["xterm".to_string(), "-e".to_string()],
            Path::new("/opt/werbot"),
            Some("https://x/path"),
            &["ssh", "pg"],
        ),
        None
    );
}

#[test]
fn argv_login_without_server() {
    let argv = argv(
        Os::Linux,
        &["xterm".to_string(), "-e".to_string()],
        Path::new("/opt/werbot"),
        None,
        &["login"],
    )
    .unwrap();
    assert!(!argv.iter().any(|arg| arg.contains("WERBOT_SERVER")));
}

#[test]
fn detect_order_on_linux() {
    assert_eq!(
        detect(Os::Linux, None, |cmd| cmd == "xterm"),
        vec!["xterm", "-e"]
    );
    assert_eq!(
        detect(Os::Linux, None, |cmd| cmd == "konsole" || cmd == "xterm"),
        vec!["konsole", "-e"]
    );
    assert_eq!(
        detect(Os::Linux, Some("alacritty"), |_| false),
        vec!["alacritty", "-e"]
    );
    assert_eq!(detect(Os::Linux, None, |_| false), Vec::<String>::new());
}

#[test]
fn detect_on_other_platforms() {
    assert_eq!(detect(Os::Mac, None, |_| true), Vec::<String>::new());
    assert_eq!(detect(Os::Windows, None, |cmd| cmd == "wt.exe"), ["wt.exe"]);
    assert_eq!(detect(Os::Windows, None, |_| false), Vec::<String>::new());
}
