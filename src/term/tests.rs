use std::path::{Path, PathBuf};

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
    assert_eq!(
        detect(Os::Windows, None, |cmd| cmd == "alacritty.exe"),
        ["alacritty.exe", "-e"]
    );
    assert_eq!(
        detect(Os::Windows, None, |cmd| cmd == "wezterm.exe"),
        ["wezterm.exe", "start", "--"]
    );
    assert_eq!(
        detect(Os::Windows, None, |cmd| cmd == "mintty.exe"),
        ["mintty.exe", "-h", "always", "-e"]
    );
    assert_eq!(
        detect(Os::Windows, None, |cmd| cmd == "wt.exe"
            || cmd == "alacritty.exe"
            || cmd == "mintty.exe"),
        ["wt.exe"]
    );
    assert_eq!(detect(Os::Windows, None, |_| false), Vec::<String>::new());
}

#[test]
fn detect_linux_uses_flags_for_new_terminals() {
    assert_eq!(detect(Os::Linux, None, |cmd| cmd == "foot"), ["foot", "--"]);
    assert_eq!(
        detect(Os::Linux, None, |cmd| cmd == "wezterm"),
        ["wezterm", "start", "--"]
    );
    assert_eq!(
        detect(Os::Linux, Some("/usr/bin/kitty"), |_| true),
        ["/usr/bin/kitty"]
    );
    assert_eq!(
        detect(Os::Linux, Some("unknown-term"), |_| false),
        ["unknown-term", "-e"]
    );
}

#[test]
fn choices_on_mac_list_installed_terminals() {
    let list = choices(
        Os::Mac,
        None,
        |cmd| matches!(cmd, "kitty" | "wezterm").then(|| cmd.to_string()),
        |app| (app == "iTerm").then(|| "/Applications/iTerm.app".to_string()),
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
        choices(Os::Mac, None, |_| None, |_| None)
            .iter()
            .map(|choice| choice.id.as_str())
            .collect::<Vec<_>>(),
        vec!["default"]
    );
}

#[test]
fn choices_on_mac_detect_app_bundles_and_ghostty() {
    let list = choices(
        Os::Mac,
        None,
        |cmd| (cmd == "alacritty").then(|| cmd.to_string()),
        |app| match app {
            "iTerm" => Some("/Applications/iTerm.app".to_string()),
            "kitty" => Some("/Applications/kitty.app".to_string()),
            "Alacritty" => Some("/Applications/Alacritty.app".to_string()),
            "WezTerm" => Some("/Applications/WezTerm.app".to_string()),
            "Ghostty" => Some("/Applications/Ghostty.app".to_string()),
            _ => None,
        },
    );
    let ids: Vec<&str> = list.iter().map(|choice| choice.id.as_str()).collect();
    assert_eq!(
        ids,
        vec![
            "default",
            "iterm2",
            "kitty",
            "alacritty",
            "wezterm",
            "ghostty"
        ]
    );
    assert_eq!(
        list[2].config_value(),
        Some(vec!["/Applications/kitty.app/Contents/MacOS/kitty".into()])
    );
    assert_eq!(
        list[3].config_value(),
        Some(vec!["alacritty".into(), "-e".into()])
    );
    assert_eq!(
        list[4].config_value(),
        Some(vec![
            "/Applications/WezTerm.app/Contents/MacOS/wezterm".into(),
            "start".into(),
            "--".into()
        ])
    );
    assert_eq!(
        list[5].config_value(),
        Some(vec![
            "open".into(),
            "-na".into(),
            "Ghostty.app".into(),
            "--args".into(),
            "-e".into()
        ])
    );
    assert_eq!(
        argv(
            Os::Mac,
            &list[5].config_value().unwrap(),
            Path::new("/opt/werbot"),
            None,
            &["ssh", "pg"],
        )
        .unwrap(),
        vec![
            "open",
            "-na",
            "Ghostty.app",
            "--args",
            "-e",
            "/opt/werbot",
            "ssh",
            "pg"
        ]
    );
}

#[test]
fn choices_on_linux_support_common_terminals_and_env_flags() {
    let installed = [
        "xterm",
        "kitty",
        "alacritty",
        "wezterm",
        "foot",
        "ghostty",
        "xfce4-terminal",
        "terminator",
    ];
    let list = choices(
        Os::Linux,
        None,
        |cmd| installed.contains(&cmd).then(|| cmd.to_string()),
        |_| None,
    );
    let ids: Vec<&str> = list.iter().map(|choice| choice.id.as_str()).collect();
    assert_eq!(
        ids,
        vec![
            "default",
            "xterm",
            "kitty",
            "alacritty",
            "wezterm",
            "foot",
            "ghostty",
            "xfce4-terminal",
            "terminator"
        ]
    );
    let prefix = |id: &str| {
        list.iter()
            .find(|choice| choice.id == id)
            .and_then(|choice| choice.config_value())
            .unwrap()
    };
    assert_eq!(prefix("kitty"), vec!["kitty"]);
    assert_eq!(prefix("alacritty"), vec!["alacritty", "-e"]);
    assert_eq!(prefix("wezterm"), vec!["wezterm", "start", "--"]);
    assert_eq!(prefix("foot"), vec!["foot", "--"]);
    assert_eq!(prefix("ghostty"), vec!["ghostty", "-e"]);
    assert_eq!(prefix("xfce4-terminal"), vec!["xfce4-terminal", "-x"]);
    assert_eq!(prefix("terminator"), vec!["terminator", "-x"]);

    let list = choices(
        Os::Linux,
        Some("/usr/bin/kitty"),
        |cmd| (cmd == "kitty").then(|| cmd.to_string()),
        |_| None,
    );
    let ids: Vec<&str> = list.iter().map(|choice| choice.id.as_str()).collect();
    assert_eq!(ids, vec!["default", "kitty"]);
    assert_eq!(
        list[1].config_value(),
        Some(vec!["/usr/bin/kitty".to_string()])
    );

    let list = choices(Os::Linux, Some("foo"), |_| None, |_| None);
    assert_eq!(
        list[1].config_value(),
        Some(vec!["foo".into(), "-e".into()])
    );

    let list = choices(
        Os::Linux,
        None,
        |cmd| matches!(cmd, "kitty" | "xterm").then(|| cmd.to_string()),
        |_| None,
    );
    let ids: Vec<&str> = list.iter().map(|choice| choice.id.as_str()).collect();
    assert_eq!(ids, vec!["default", "xterm", "kitty"]);
}

#[test]
fn find_in_dirs_returns_first_executable_match() {
    use std::fs;

    let root = std::env::temp_dir().join(format!("werbot-tray-term-dirs-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let first = root.join("first");
    let second = root.join("second");
    fs::create_dir_all(&first).unwrap();
    fs::create_dir_all(&second).unwrap();
    let found = second.join("my-terminal");
    fs::write(&found, "").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&found, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let result = find_in_dirs(&[first.clone(), second.clone()], "my-terminal");
    assert_eq!(result, Some(found.to_string_lossy().into_owned()));
    assert_eq!(find_in_dirs(&[first], "missing-terminal"), None);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let blocked = second.join("non-executable");
        fs::write(&blocked, "").unwrap();
        fs::set_permissions(&blocked, fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(find_in_dirs(&[second], "non-executable"), None);
    }
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn choices_on_linux_and_windows_use_detected_commands() {
    let list = choices(
        Os::Linux,
        Some("alacritty"),
        |cmd| (cmd == "xterm").then(|| cmd.to_string()),
        |_| None,
    );
    let ids: Vec<&str> = list.iter().map(|choice| choice.id.as_str()).collect();
    assert_eq!(ids, vec!["default", "alacritty", "xterm"]);
    let list = choices(
        Os::Linux,
        Some("xterm"),
        |cmd| (cmd == "xterm").then(|| cmd.to_string()),
        |_| None,
    );
    let ids: Vec<&str> = list.iter().map(|choice| choice.id.as_str()).collect();
    assert_eq!(ids, vec!["default", "xterm"]);
    let list = choices(Os::Linux, Some(""), |_| None, |_| None);
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].id, "default");

    let list = choices(
        Os::Windows,
        None,
        |cmd| (cmd == "wt.exe").then(|| cmd.to_string()),
        |_| None,
    );
    let ids: Vec<&str> = list.iter().map(|choice| choice.id.as_str()).collect();
    assert_eq!(ids, vec!["default", "windows-terminal"]);
}

#[test]
fn choices_on_windows_include_resolved_terminals() {
    let wt = r"C:\Users\Alice\AppData\Local\Microsoft\WindowsApps\wt.exe";
    let alacritty = r"C:\Users\Alice\AppData\Local\Programs\Alacritty\alacritty.exe";
    let mintty = r"C:\Program Files\Git\usr\bin\mintty.exe";
    let list = choices(
        Os::Windows,
        None,
        |cmd| match cmd {
            "wt.exe" => Some(wt.to_string()),
            "alacritty.exe" => Some(alacritty.to_string()),
            "wezterm.exe" => Some("wezterm.exe".to_string()),
            "mintty.exe" => Some(mintty.to_string()),
            _ => None,
        },
        |_| None,
    );
    let ids: Vec<&str> = list.iter().map(|choice| choice.id.as_str()).collect();
    assert_eq!(
        ids,
        vec![
            "default",
            "windows-terminal",
            "alacritty",
            "wezterm",
            "mintty"
        ]
    );
    assert_eq!(list[1].config_value(), Some(vec![wt.to_string()]));
    assert_eq!(
        list[2].config_value(),
        Some(vec![alacritty.to_string(), "-e".into()])
    );
    assert_eq!(
        list[3].config_value(),
        Some(vec!["wezterm.exe".into(), "start".into(), "--".into()])
    );
    assert_eq!(
        list[4].config_value(),
        Some(vec![
            mintty.to_string(),
            "-h".into(),
            "always".into(),
            "-e".into()
        ])
    );
    assert_eq!(
        selected_id(&list, Some(&["wt.exe".into()])),
        "windows-terminal"
    );
    assert_eq!(
        selected_id(&list, Some(&["alacritty.exe".into(), "-e".into()])),
        "alacritty"
    );

    let argv = argv(
        Os::Windows,
        &list[2].config_value().unwrap(),
        Path::new(r"C:\Program Files\werbot\werbot.exe"),
        Some("https://w.example.com"),
        &["ssh", "pg"],
    )
    .unwrap();
    assert_eq!(
        argv,
        vec![
            alacritty,
            "-e",
            "cmd.exe",
            "/k",
            "set \"WERBOT_SERVER=https://w.example.com\" && \"C:\\Program Files\\werbot\\werbot.exe\" ssh pg",
        ]
    );
}

#[test]
fn windows_install_dirs_cover_known_terminal_locations() {
    let env = |key: &str| -> Option<std::ffi::OsString> {
        match key {
            "LOCALAPPDATA" => Some("/local".into()),
            "ProgramFiles" => Some("/pf".into()),
            "ProgramFiles(x86)" => Some("/pf86".into()),
            _ => None,
        }
    };
    let dirs = windows_install_dirs(env);
    for expected in [
        PathBuf::from("/local")
            .join("Microsoft")
            .join("WindowsApps"),
        PathBuf::from("/local").join("Programs").join("Alacritty"),
        PathBuf::from("/local")
            .join("Programs")
            .join("Git")
            .join("usr")
            .join("bin"),
        PathBuf::from("/pf").join("WezTerm"),
        PathBuf::from("/pf86").join("Git").join("usr").join("bin"),
        PathBuf::from(r"C:\msys64\usr\bin"),
    ] {
        assert!(dirs.contains(&expected), "missing {}", expected.display());
    }
}

#[test]
fn selected_id_matches_prefix_or_custom() {
    let list = choices(
        Os::Mac,
        None,
        |cmd| matches!(cmd, "alacritty" | "kitty").then(|| cmd.to_string()),
        |app| (app == "iTerm").then(|| "/Applications/iTerm.app".to_string()),
    );
    assert_eq!(selected_id(&list, None), "default");
    assert_eq!(selected_id(&list, Some(&["iterm2".into()])), "iterm2");
    assert_eq!(
        selected_id(&list, Some(&["alacritty".into(), "-e".into()])),
        "alacritty"
    );
    assert_eq!(
        selected_id(
            &list,
            Some(&["/usr/local/bin/alacritty".into(), "-e".into()])
        ),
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
        "Ghostty",
        "com.mitchellh.ghostty",
        Some(("Ghostty.sdef", do_script)),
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
        vec![
            "mac-faketerm",
            "mac-ghostty",
            "mac-iterm",
            "mac-otty",
            "mac-terminal"
        ]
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
