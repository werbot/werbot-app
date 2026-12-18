#[cfg(any(windows, test))]
use std::ffi::OsString;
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
            for spec in WINDOWS_TERMINALS {
                if exists(spec.command) {
                    return prefix_for(spec.command, spec.args);
                }
            }
            Vec::new()
        }
        Os::Linux => {
            if let Some(terminal) = env_terminal.filter(|terminal| !terminal.is_empty()) {
                if let Some(spec) = linux_spec(terminal) {
                    return prefix_for(terminal, spec.args);
                }
                return vec![terminal.to_string(), "-e".to_string()];
            }
            for spec in LINUX_TERMINALS {
                if exists(spec.command) {
                    return prefix_for(spec.command, spec.args);
                }
            }
            Vec::new()
        }
    }
}

struct TerminalSpec {
    id: &'static str,
    label: &'static str,
    command: &'static str,
    args: &'static [&'static str],
}

const LINUX_TERMINALS: &[TerminalSpec] = &[
    TerminalSpec {
        id: "x-terminal-emulator",
        label: "x-terminal-emulator",
        command: "x-terminal-emulator",
        args: &["-e"],
    },
    TerminalSpec {
        id: "gnome-terminal",
        label: "GNOME Terminal",
        command: "gnome-terminal",
        args: &["--"],
    },
    TerminalSpec {
        id: "konsole",
        label: "Konsole",
        command: "konsole",
        args: &["-e"],
    },
    TerminalSpec {
        id: "xterm",
        label: "XTerm",
        command: "xterm",
        args: &["-e"],
    },
    TerminalSpec {
        id: "kitty",
        label: "kitty",
        command: "kitty",
        args: &[],
    },
    TerminalSpec {
        id: "alacritty",
        label: "Alacritty",
        command: "alacritty",
        args: &["-e"],
    },
    TerminalSpec {
        id: "wezterm",
        label: "WezTerm",
        command: "wezterm",
        args: &["start", "--"],
    },
    TerminalSpec {
        id: "foot",
        label: "foot",
        command: "foot",
        args: &["--"],
    },
    TerminalSpec {
        id: "ghostty",
        label: "Ghostty",
        command: "ghostty",
        args: &["-e"],
    },
    TerminalSpec {
        id: "xfce4-terminal",
        label: "Xfce Terminal",
        command: "xfce4-terminal",
        args: &["-x"],
    },
    TerminalSpec {
        id: "terminator",
        label: "Terminator",
        command: "terminator",
        args: &["-x"],
    },
];

const WINDOWS_TERMINALS: &[TerminalSpec] = &[
    TerminalSpec {
        id: "windows-terminal",
        label: "Windows Terminal",
        command: "wt.exe",
        args: &[],
    },
    TerminalSpec {
        id: "alacritty",
        label: "Alacritty",
        command: "alacritty.exe",
        args: &["-e"],
    },
    TerminalSpec {
        id: "wezterm",
        label: "WezTerm",
        command: "wezterm.exe",
        args: &["start", "--"],
    },
    TerminalSpec {
        id: "mintty",
        label: "Mintty",
        command: "mintty.exe",
        args: &["-h", "always", "-e"],
    },
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TerminalLaunch {
    Default,
    Prefix(Vec<String>),
    Iterm2,
    #[cfg(target_os = "macos")]
    MacScript {
        bundle_id: String,
    },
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
            #[cfg(target_os = "macos")]
            TerminalLaunch::MacScript { bundle_id } => Some(vec![format!("mac:{bundle_id}")]),
        }
    }
}

fn prefix_for(program: &str, args: &[&str]) -> Vec<String> {
    let mut prefix = vec![program.to_string()];
    prefix.extend(args.iter().map(|arg| arg.to_string()));
    prefix
}

fn prefixed(id: &str, label: &str, prefix: Vec<String>) -> TerminalChoice {
    TerminalChoice {
        id: id.to_string(),
        label: label.to_string(),
        launch: TerminalLaunch::Prefix(prefix),
    }
}

fn command_basename(command: &str) -> &str {
    let name = command.rsplit(['/', '\\']).next().unwrap_or(command);
    if name.is_empty() { command } else { name }
}

fn linux_spec(command: &str) -> Option<&'static TerminalSpec> {
    let name = command_basename(command);
    LINUX_TERMINALS.iter().find(|spec| spec.command == name)
}

pub fn choices(
    os: Os,
    env_terminal: Option<&str>,
    find_command: impl Fn(&str) -> Option<String>,
    find_app: impl Fn(&str) -> Option<String>,
) -> Vec<TerminalChoice> {
    match os {
        Os::Mac => mac_choices(find_command, find_app),
        Os::Windows => windows_choices(find_command),
        Os::Linux => linux_choices(env_terminal, find_command),
    }
}

fn default_choice(label: &str) -> TerminalChoice {
    TerminalChoice {
        id: "default".to_string(),
        label: label.to_string(),
        launch: TerminalLaunch::Default,
    }
}

fn mac_choices(
    find_command: impl Fn(&str) -> Option<String>,
    find_app: impl Fn(&str) -> Option<String>,
) -> Vec<TerminalChoice> {
    let mut list = vec![default_choice("Terminal")];
    if find_app("iTerm").is_some() {
        list.push(TerminalChoice {
            id: "iterm2".to_string(),
            label: "iTerm2".to_string(),
            launch: TerminalLaunch::Iterm2,
        });
    }
    for (id, label, command, app_name, binary, args) in [
        ("kitty", "kitty", "kitty", "kitty", "kitty", &[][..]),
        (
            "alacritty",
            "Alacritty",
            "alacritty",
            "Alacritty",
            "alacritty",
            &["-e"][..],
        ),
        (
            "wezterm",
            "WezTerm",
            "wezterm",
            "WezTerm",
            "wezterm",
            &["start", "--"][..],
        ),
    ] {
        if let Some(found) = find_command(command) {
            list.push(prefixed(id, label, prefix_for(&found, args)));
        } else if let Some(app) = find_app(app_name) {
            let program = Path::new(&app)
                .join("Contents")
                .join("MacOS")
                .join(binary)
                .to_string_lossy()
                .into_owned();
            list.push(prefixed(id, label, prefix_for(&program, args)));
        }
    }
    if find_app("Ghostty").is_some() {
        list.push(prefixed(
            "ghostty",
            "Ghostty",
            prefix_for("open", &["-na", "Ghostty.app", "--args", "-e"]),
        ));
    }
    list
}

fn windows_choices(find_command: impl Fn(&str) -> Option<String>) -> Vec<TerminalChoice> {
    let mut list = vec![default_choice("System default")];
    for spec in WINDOWS_TERMINALS {
        if let Some(found) = find_command(spec.command) {
            list.push(prefixed(spec.id, spec.label, prefix_for(&found, spec.args)));
        }
    }
    list
}

fn linux_choices(
    env_terminal: Option<&str>,
    find_command: impl Fn(&str) -> Option<String>,
) -> Vec<TerminalChoice> {
    let mut list = vec![default_choice("System default")];
    let mut seen = std::collections::HashSet::new();
    if let Some(terminal) = env_terminal.filter(|terminal| !terminal.is_empty()) {
        if let Some(spec) = linux_spec(terminal) {
            if seen.insert(spec.command.to_string()) {
                list.push(prefixed(
                    spec.id,
                    spec.label,
                    prefix_for(terminal, spec.args),
                ));
            }
        } else if seen.insert(terminal.to_string()) {
            list.push(prefixed(terminal, terminal, prefix_for(terminal, &["-e"])));
        }
    }
    for spec in LINUX_TERMINALS {
        if seen.contains(spec.command) {
            continue;
        }
        if let Some(found) = find_command(spec.command)
            && seen.insert(spec.command.to_string())
        {
            list.push(prefixed(spec.id, spec.label, prefix_for(&found, spec.args)));
        }
    }
    list
}

pub fn available_terminals() -> Vec<TerminalChoice> {
    let list = choices(
        OS,
        std::env::var("TERMINAL").ok().as_deref(),
        find_command,
        mac_app_lookup,
    );
    #[cfg(target_os = "macos")]
    {
        with_discovered(list)
    }
    #[cfg(not(target_os = "macos"))]
    {
        list
    }
}

#[cfg(target_os = "macos")]
fn with_discovered(mut list: Vec<TerminalChoice>) -> Vec<TerminalChoice> {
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

fn mac_app_lookup(app: &str) -> Option<String> {
    let bundle = format!("{app}.app");
    mac_app_dirs()
        .into_iter()
        .map(|dir| dir.join(&bundle))
        .find(|path| path.is_dir())
        .map(|path| path.to_string_lossy().into_owned())
}

pub fn selected_id(choices: &[TerminalChoice], configured: Option<&[String]>) -> String {
    let Some(configured) = configured else {
        return "default".to_string();
    };
    choices
        .iter()
        .find(|choice| matches_config(choice, configured))
        .map(|choice| choice.id.clone())
        .unwrap_or_else(|| "custom".to_string())
}

fn matches_config(choice: &TerminalChoice, configured: &[String]) -> bool {
    if choice.config_value().as_deref() == Some(configured) {
        return true;
    }
    match &choice.launch {
        TerminalLaunch::Prefix(prefix) => same_prefix(prefix, configured),
        _ => false,
    }
}

fn same_prefix(choice: &[String], configured: &[String]) -> bool {
    !choice.is_empty()
        && choice.len() == configured.len()
        && command_name(&choice[0]) == command_name(&configured[0])
        && choice.get(1..) == configured.get(1..)
}

fn command_name(program: &str) -> String {
    let base = command_basename(program).to_ascii_lowercase();
    base.strip_suffix(".exe")
        .map(str::to_string)
        .unwrap_or(base)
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
        None => {
            let mut prefix = detect(OS, terminal.as_deref(), command_exists);
            if let Some(first) = prefix.first_mut()
                && let Some(found) = find_command(first)
            {
                *first = found;
            }
            prefix
        }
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

fn find_command(command: &str) -> Option<String> {
    let path = std::env::var_os("PATH");
    let mut dirs: Vec<PathBuf> = path
        .as_deref()
        .map(std::env::split_paths)
        .into_iter()
        .flatten()
        .collect();
    #[cfg(target_os = "macos")]
    dirs.extend(mac_command_dirs());
    #[cfg(target_os = "linux")]
    dirs.extend(linux_command_dirs());
    #[cfg(windows)]
    dirs.extend(windows_install_dirs(|key| std::env::var_os(key)));
    find_in_dirs(&dirs, command)
}

fn find_in_dirs(dirs: &[PathBuf], command: &str) -> Option<String> {
    dirs.iter()
        .map(|dir| dir.join(command))
        .find(|path| crate::detect::is_executable(path))
        .map(|path| path.to_string_lossy().into_owned())
}

fn command_exists(command: &str) -> bool {
    find_command(command).is_some()
}

#[cfg(target_os = "macos")]
fn mac_command_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![
        PathBuf::from("/opt/homebrew/bin"),
        PathBuf::from("/usr/local/bin"),
        PathBuf::from("/opt/local/bin"),
    ];
    if let Some(home) = dirs::home_dir() {
        dirs.push(home.join(".local").join("bin"));
    }
    dirs
}

#[cfg(target_os = "linux")]
fn linux_command_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![
        PathBuf::from("/usr/local/bin"),
        PathBuf::from("/usr/bin"),
        PathBuf::from("/snap/bin"),
    ];
    if let Some(home) = dirs::home_dir() {
        dirs.push(home.join(".local").join("bin"));
    }
    dirs
}

#[cfg(any(windows, test))]
fn windows_install_dirs(env: impl Fn(&str) -> Option<OsString>) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(local) = env("LOCALAPPDATA") {
        let local = PathBuf::from(local);
        dirs.push(local.join("Microsoft").join("WindowsApps"));
        dirs.push(local.join("Programs").join("Alacritty"));
        dirs.push(local.join("Programs").join("WezTerm"));
        dirs.push(local.join("Programs").join("Git").join("usr").join("bin"));
    }
    if let Some(program_files) = env("ProgramFiles") {
        let program_files = PathBuf::from(program_files);
        dirs.push(program_files.join("WezTerm"));
        dirs.push(program_files.join("Alacritty"));
        dirs.push(program_files.join("Git").join("usr").join("bin"));
    }
    if let Some(program_files) = env("ProgramFiles(x86)") {
        dirs.push(
            PathBuf::from(program_files)
                .join("Git")
                .join("usr")
                .join("bin"),
        );
    }
    dirs.push(PathBuf::from(r"C:\msys64\usr\bin"));
    dirs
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
