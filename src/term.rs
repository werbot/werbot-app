use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(target_os = "macos")]
mod mac;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Os {
    Mac,
    Windows,
    Linux,
}

pub const OS: Os = if cfg!(target_os = "macos") {
    Os::Mac
} else if cfg!(target_os = "windows") {
    Os::Windows
} else {
    Os::Linux
};

pub fn valid_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 63
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

pub fn valid_server(s: &str) -> bool {
    let Some(rest) = s
        .strip_prefix("https://")
        .or_else(|| s.strip_prefix("http://"))
    else {
        return false;
    };
    let rest = rest.strip_suffix('/').unwrap_or(rest);
    let (host, port) = match rest.rsplit_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (rest, None),
    };
    if host.is_empty()
        || !host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
    {
        return false;
    }
    match port {
        None => true,
        Some(port) => {
            !port.is_empty()
                && port.bytes().all(|b| b.is_ascii_digit())
                && port.parse::<u16>().is_ok_and(|port| port > 0)
        }
    }
}

pub fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

pub fn applescript_quote(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

pub fn cmd_quote(s: &str) -> Option<String> {
    if s.chars().any(|c| c.is_control() || "\"%^&|<>!".contains(c)) {
        None
    } else {
        Some(format!("\"{s}\""))
    }
}

pub fn detect(os: Os, env_terminal: Option<&str>, exists: impl Fn(&str) -> bool) -> Vec<String> {
    match os {
        Os::Mac => Vec::new(),
        Os::Windows => {
            if exists("wt.exe") {
                vec!["wt.exe".to_string()]
            } else {
                Vec::new()
            }
        }
        Os::Linux => {
            if let Some(terminal) = env_terminal.filter(|terminal| !terminal.is_empty()) {
                return vec![terminal.to_string(), "-e".to_string()];
            }
            for (command, flag) in [
                ("x-terminal-emulator", "-e"),
                ("gnome-terminal", "--"),
                ("konsole", "-e"),
                ("xterm", "-e"),
            ] {
                if exists(command) {
                    return vec![command.to_string(), flag.to_string()];
                }
            }
            Vec::new()
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TerminalLaunch {
    Default,
    Prefix(Vec<String>),
    Iterm2,
    MacScript { bundle_id: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TerminalChoice {
    pub id: String,
    pub label: String,
    pub launch: TerminalLaunch,
}

impl TerminalChoice {
    pub fn config_value(&self) -> Option<Vec<String>> {
        match &self.launch {
            TerminalLaunch::Default => None,
            TerminalLaunch::Prefix(prefix) => Some(prefix.clone()),
            TerminalLaunch::Iterm2 => Some(vec!["iterm2".to_string()]),
            TerminalLaunch::MacScript { bundle_id } => Some(vec![format!("mac:{bundle_id}")]),
        }
    }
}

fn prefixed(id: &str, label: &str, prefix: &[&str]) -> TerminalChoice {
    TerminalChoice {
        id: id.to_string(),
        label: label.to_string(),
        launch: TerminalLaunch::Prefix(prefix.iter().map(|arg| arg.to_string()).collect()),
    }
}

pub fn choices(
    os: Os,
    env_terminal: Option<&str>,
    command_exists: impl Fn(&str) -> bool,
    app_exists: impl Fn(&str) -> bool,
) -> Vec<TerminalChoice> {
    match os {
        Os::Mac => {
            let mut list = vec![TerminalChoice {
                id: "default".to_string(),
                label: "Terminal".to_string(),
                launch: TerminalLaunch::Default,
            }];
            if app_exists("iTerm") {
                list.push(TerminalChoice {
                    id: "iterm2".to_string(),
                    label: "iTerm2".to_string(),
                    launch: TerminalLaunch::Iterm2,
                });
            }
            for (id, label, command, prefix) in [
                ("kitty", "kitty", "kitty", &["kitty"][..]),
                (
                    "alacritty",
                    "Alacritty",
                    "alacritty",
                    &["alacritty", "-e"][..],
                ),
                (
                    "wezterm",
                    "WezTerm",
                    "wezterm",
                    &["wezterm", "start", "--"][..],
                ),
            ] {
                if command_exists(command) {
                    list.push(prefixed(id, label, prefix));
                }
            }
            list
        }
        Os::Windows => {
            let mut list = vec![TerminalChoice {
                id: "default".to_string(),
                label: "System default".to_string(),
                launch: TerminalLaunch::Default,
            }];
            if command_exists("wt.exe") {
                list.push(prefixed(
                    "windows-terminal",
                    "Windows Terminal",
                    &["wt.exe"],
                ));
            }
            list
        }
        Os::Linux => {
            let mut list = vec![TerminalChoice {
                id: "default".to_string(),
                label: "System default".to_string(),
                launch: TerminalLaunch::Default,
            }];
            let mut seen = std::collections::HashSet::new();
            let mut add = |command: &str, flag: &str| {
                if seen.insert(command.to_string()) {
                    list.push(prefixed(command, command, &[command, flag]));
                }
            };
            if let Some(terminal) = env_terminal.filter(|terminal| !terminal.is_empty()) {
                add(terminal, "-e");
            }
            for (command, flag) in [
                ("x-terminal-emulator", "-e"),
                ("gnome-terminal", "--"),
                ("konsole", "-e"),
                ("xterm", "-e"),
            ] {
                if command_exists(command) {
                    add(command, flag);
                }
            }
            list
        }
    }
}

pub fn available_terminals() -> Vec<TerminalChoice> {
    let mut list = choices(
        OS,
        std::env::var("TERMINAL").ok().as_deref(),
        command_exists,
        mac_app_exists,
    );
    #[cfg(target_os = "macos")]
    for choice in mac::discovered() {
        let exists = list
            .iter()
            .any(|existing| existing.config_value() == choice.config_value());
        if !exists {
            list.push(choice);
        }
    }
    list
}

fn mac_app_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![
        PathBuf::from("/Applications"),
        PathBuf::from("/Applications/Utilities"),
        PathBuf::from("/System/Applications/Utilities"),
    ];
    if let Some(home) = dirs::home_dir() {
        dirs.push(home.join("Applications"));
    }
    dirs
}

fn mac_app_exists(app: &str) -> bool {
    let bundle = format!("{app}.app");
    mac_app_dirs().iter().any(|dir| dir.join(&bundle).exists())
}

pub fn selected_id(choices: &[TerminalChoice], configured: Option<&[String]>) -> String {
    let Some(configured) = configured else {
        return "default".to_string();
    };
    choices
        .iter()
        .find(|choice| choice.config_value().as_deref() == Some(configured))
        .map(|choice| choice.id.clone())
        .unwrap_or_else(|| "custom".to_string())
}

fn mac_command(werbot: &Path, server: Option<&str>, args: &[&str]) -> String {
    let mut line = String::new();
    if let Some(server) = server {
        line.push_str(&format!("env WERBOT_SERVER={} ", sh_quote(server)));
    }
    line.push_str(&sh_quote(&werbot.to_string_lossy()));
    for arg in args {
        line.push(' ');
        line.push_str(arg);
    }
    line
}

pub fn argv(
    os: Os,
    prefix: &[String],
    werbot: &Path,
    server: Option<&str>,
    args: &[&str],
) -> Option<Vec<String>> {
    if server.is_some_and(|server| !valid_server(server)) || args.iter().any(|arg| !valid_name(arg))
    {
        return None;
    }
    let werbot = werbot.to_string_lossy();
    match os {
        Os::Mac if prefix.len() == 1 && prefix[0] == "iterm2" => {
            let script = format!(
                "tell application \"iTerm\"\n  activate\n  set newWindow to (create window with default profile)\n  tell current session of newWindow\n    write text {}\n  end tell\nend tell",
                applescript_quote(&mac_command(Path::new(&*werbot), server, args))
            );
            Some(vec!["osascript".to_string(), "-e".to_string(), script])
        }
        Os::Mac if prefix.len() == 1 && prefix[0].starts_with("mac:") => {
            let bundle_id = prefix[0].strip_prefix("mac:")?;
            if !valid_bundle_id(bundle_id) {
                return None;
            }
            let script = format!(
                "tell application id {}\n  activate\n  do script {}\nend tell",
                applescript_quote(bundle_id),
                applescript_quote(&mac_command(Path::new(&*werbot), server, args))
            );
            Some(vec!["osascript".to_string(), "-e".to_string(), script])
        }
        Os::Mac if prefix.is_empty() => {
            let line = mac_command(Path::new(&*werbot), server, args);
            Some(vec![
                "osascript".to_string(),
                "-e".to_string(),
                format!(
                    "tell application \"Terminal\" to do script {}",
                    applescript_quote(&line)
                ),
                "-e".to_string(),
                "tell application \"Terminal\" to activate".to_string(),
            ])
        }
        Os::Mac | Os::Linux => {
            let mut argv = prefix.to_vec();
            if let Some(server) = server {
                argv.push("env".to_string());
                argv.push(format!("WERBOT_SERVER={server}"));
            }
            argv.push(werbot.into_owned());
            argv.extend(args.iter().map(|arg| arg.to_string()));
            Some(argv)
        }
        Os::Windows => {
            let mut line = String::new();
            if let Some(server) = server {
                line.push_str(&format!("set \"WERBOT_SERVER={server}\" && "));
            }
            line.push_str(&cmd_quote(&werbot)?);
            for arg in args {
                line.push(' ');
                line.push_str(arg);
            }
            let mut argv = prefix.to_vec();
            argv.push("cmd.exe".to_string());
            argv.push("/k".to_string());
            argv.push(line);
            Some(argv)
        }
    }
}

pub fn open(
    cfg: Option<&[String]>,
    werbot: &Path,
    server: Option<&str>,
    args: &[&str],
) -> Result<(), String> {
    let terminal = std::env::var("TERMINAL").ok();
    let prefix = match cfg {
        Some(prefix) => prefix.to_vec(),
        None => detect(OS, terminal.as_deref(), command_exists),
    };
    if OS == Os::Linux && prefix.is_empty() {
        return Err("no terminal found; set \"terminal\" in config.json".to_string());
    }
    let argv = argv(OS, &prefix, werbot, server, args)
        .ok_or_else(|| "refusing to open a terminal for an invalid name".to_string())?;
    spawn_detached(&argv)
}

fn valid_bundle_id(bundle_id: &str) -> bool {
    !bundle_id.is_empty()
        && bundle_id.len() <= 255
        && bundle_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
}

fn command_exists(command: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|path| {
        std::env::split_paths(&path).any(|dir| crate::detect::is_executable(&dir.join(command)))
    })
}

#[cfg(not(windows))]
fn spawn_detached(argv: &[String]) -> Result<(), String> {
    let mut command = Command::new(&argv[0]);
    command.args(&argv[1..]);
    let mut child = command.spawn().map_err(|err| err.to_string())?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg(windows)]
fn spawn_detached(argv: &[String]) -> Result<(), String> {
    use std::os::windows::process::CommandExt;

    let mut command = Command::new(&argv[0]);
    command.args(&argv[1..argv.len() - 1]);
    command.raw_arg(&argv[argv.len() - 1]);
    let mut child = command.spawn().map_err(|err| err.to_string())?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg(test)]
#[path = "term/tests.rs"]
mod tests;
