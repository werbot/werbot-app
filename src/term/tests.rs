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

#[test]
fn choices_on_mac_list_installed_terminals() {
    let list = choices(
        Os::Mac,
        None,
        |cmd| cmd == "kitty" || cmd == "wezterm",
        |app| app == "iTerm",
    );
    let ids: Vec<&str> = list.iter().map(|choice| choice.id.as_str()).collect();
    assert_eq!(ids, vec!["default", "iterm2", "kitty", "wezterm"]);
    assert_eq!(list[0].label, "Terminal");
    assert_eq!(list[1].launch, TerminalLaunch::Iterm2);
    assert_eq!(list[2].launch, TerminalLaunch::Prefix(vec!["kitty".into()]));
    assert_eq!(
        list[3].launch,
        TerminalLaunch::Prefix(vec!["wezterm".into(), "start".into(), "--".into()])
    );
    assert_eq!(list[1].config_value(), Some(vec!["iterm2".into()]));
    assert_eq!(list[0].config_value(), None);
    assert_eq!(
        choices(Os::Mac, None, |_| false, |_| false)
            .iter()
            .map(|choice| choice.id.as_str())
            .collect::<Vec<_>>(),
        vec!["default"]
    );
}

#[test]
fn choices_on_linux_and_windows_use_detected_commands() {
    let list = choices(
        Os::Linux,
        Some("alacritty"),
        |cmd| cmd == "xterm",
        |_| false,
    );
    let ids: Vec<&str> = list.iter().map(|choice| choice.id.as_str()).collect();
    assert_eq!(ids, vec!["default", "alacritty", "xterm"]);
    let list = choices(Os::Linux, Some("xterm"), |cmd| cmd == "xterm", |_| false);
    let ids: Vec<&str> = list.iter().map(|choice| choice.id.as_str()).collect();
    assert_eq!(ids, vec!["default", "xterm"]);
    let list = choices(Os::Linux, Some(""), |_| false, |_| false);
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].id, "default");

    let list = choices(Os::Windows, None, |cmd| cmd == "wt.exe", |_| false);
    let ids: Vec<&str> = list.iter().map(|choice| choice.id.as_str()).collect();
    assert_eq!(ids, vec!["default", "windows-terminal"]);
}

#[test]
fn selected_id_matches_prefix_or_custom() {
    let list = choices(
        Os::Mac,
        None,
        |cmd| cmd == "alacritty" || cmd == "kitty",
        |app| app == "iTerm",
    );
    assert_eq!(selected_id(&list, None), "default");
    assert_eq!(selected_id(&list, Some(&["iterm2".into()])), "iterm2");
    assert_eq!(
        selected_id(&list, Some(&["alacritty".into(), "-e".into()])),
        "alacritty"
    );
    assert_eq!(
        selected_id(&list, Some(&["kitty".into(), "--single-instance".into()])),
        "custom"
    );
}

#[cfg(unix)]
#[test]
fn executable_check_rejects_non_executable_files() {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    let dir = std::env::temp_dir().join(format!("werbot-tray-term-exec-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("kitty");
    fs::write(&file, b"#!/bin/sh\n").unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
    assert!(!crate::detect::is_executable(&file));
    fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(crate::detect::is_executable(&file));
    assert!(!crate::detect::is_executable(&dir));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn argv_mac_otty_bundle_uses_applescript() {
    let argv = argv(
        Os::Mac,
        &["mac:io.appmakes.otty".to_string()],
        Path::new("/opt/w's bin/werbot"),
        Some("https://w.example.com"),
        &["ssh", "pg"],
    )
    .unwrap();
    assert_eq!(argv.len(), 3);
    assert_eq!(argv[0], "osascript");
    assert_eq!(argv[1], "-e");
    for needle in [
        "tell application id \"io.appmakes.otty\"",
        "activate",
        "do script",
        "env WERBOT_SERVER='https://w.example.com' '/opt/w'\\\\''s bin/werbot' ssh pg",
    ] {
        assert!(argv[2].contains(needle), "missing {needle:?}: {}", argv[2]);
    }
}

#[test]
fn argv_mac_discovered_app_uses_bundle_id() {
    let argv = argv(
        Os::Mac,
        &["mac:com.example.Term".to_string()],
        Path::new("/opt/werbot"),
        None,
        &["ssh", "pg"],
    )
    .unwrap();
    assert_eq!(argv[0], "osascript");
    for needle in [
        "tell application id \"com.example.Term\"",
        "activate",
        "do script",
        "'/opt/werbot' ssh pg",
    ] {
        assert!(argv[2].contains(needle), "missing {needle:?}: {}", argv[2]);
    }
    assert_eq!(
        super::argv(
            Os::Mac,
            &["mac:com.example.Bad\\\"ID".to_string()],
            Path::new("/opt/werbot"),
            None,
            &["ssh", "pg"],
        ),
        None
    );
}

#[cfg(target_os = "macos")]
#[test]
fn discovers_installed_scriptable_terminal_apps() {
    use std::fs;

    let root = std::env::temp_dir().join(format!("werbot-tray-term-apps-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let do_script =
        "<dictionary><suite name=\"Terminal\"><command name=\"do script\"/></suite></dictionary>";
    let no_script =
        "<dictionary><suite name=\"Other\"><command name=\"reflect\"/></suite></dictionary>";
    let make_app = |name: &str, bundle_id: &str, sdef: Option<(&str, &str)>| {
        let contents = root.join(format!("{name}.app")).join("Contents");
        let resources = contents.join("Resources");
        fs::create_dir_all(&resources).unwrap();
        let scripting = sdef
            .map(|(file, _)| format!("<key>OSAScriptingDefinition</key><string>{file}</string>"))
            .unwrap_or_default();
        let plist = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\"><dict><key>CFBundleIdentifier</key><string>{bundle_id}</string><key>CFBundleName</key><string>{name}</string><key>NSAppleScriptEnabled</key><true/>{scripting}</dict></plist>"
        );
        fs::write(contents.join("Info.plist"), plist).unwrap();
        if let Some((file, body)) = sdef {
            fs::write(resources.join(file), body).unwrap();
        }
    };
    make_app("Otty", "io.appmakes.otty", Some(("Otty.sdef", do_script)));
    make_app(
        "FakeTerm",
        "com.example.FakeTerm",
        Some(("FakeTerm.sdef", do_script)),
    );
    make_app(
        "FakeTermCopy",
        "com.example.FakeTerm",
        Some(("FakeTermCopy.sdef", do_script)),
    );
    make_app(
        "iTerm",
        "com.googlecode.iterm2",
        Some(("iTerm.sdef", do_script)),
    );
    make_app(
        "Terminal",
        "com.apple.Terminal",
        Some(("Terminal.sdef", do_script)),
    );
    make_app(
        "NotTerm",
        "com.example.NotTerm",
        Some(("NotTerm.sdef", no_script)),
    );
    make_app("NoScript", "com.example.NoScript", None);

    let dirs = std::slice::from_ref(&root);
    let list = mac::discover_in(dirs);
    assert_eq!(
        list.iter()
            .map(|choice| choice.id.as_str())
            .collect::<Vec<_>>(),
        vec!["mac-faketerm", "mac-iterm", "mac-otty", "mac-terminal"]
    );
    let list = mac::discovered_in(dirs);
    let _ = fs::remove_dir_all(&root);
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].id, "mac-faketerm");
    assert_eq!(list[0].label, "FakeTerm");
    assert_eq!(
        list[0].launch,
        TerminalLaunch::MacScript {
            bundle_id: "com.example.FakeTerm".into()
        }
    );
    assert_eq!(
        list[0].config_value(),
        Some(vec!["mac:com.example.FakeTerm".into()])
    );
    assert_eq!(list[1].id, "mac-otty");
}

#[test]
fn argv_mac_iterm_uses_applescript() {
    let argv = argv(
        Os::Mac,
        &["iterm2".to_string()],
        Path::new("/opt/w bin/werbot"),
        None,
        &[],
    )
    .unwrap();
    assert_eq!(argv.len(), 3);
    assert_eq!(argv[0], "osascript");
    assert_eq!(argv[1], "-e");
    for needle in [
        "tell application \"iTerm\"",
        "activate",
        "set newWindow to (create window with default profile)",
        "tell current session of newWindow",
        "write text \"'/opt/w bin/werbot'\"",
    ] {
        assert!(argv[2].contains(needle), "missing {needle:?}: {}", argv[2]);
    }
    assert!(!argv[2].contains("current window"), "{}", argv[2]);
}

#[test]
fn argv_mac_iterm_quotes_path_server_and_args() {
    let argv = argv(
        Os::Mac,
        &["iterm2".to_string()],
        Path::new("/opt/w's \"bin\"\\werbot"),
        Some("https://w.example.com"),
        &["ssh", "pg"],
    )
    .unwrap();
    let script = &argv[2];
    let expected = "write text \"env WERBOT_SERVER='https://w.example.com' '/opt/w'\\\\''s \\\"bin\\\"\\\\werbot' ssh pg\"";
    assert!(script.contains(expected), "missing {expected:?}: {script}");
}
