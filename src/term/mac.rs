use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use serde_json::Value;

use super::{TerminalChoice, TerminalLaunch, mac_app_dirs, valid_bundle_id};

const KNOWN_BUNDLE_IDS: &[&str] = &[
    "com.apple.Terminal",
    "com.googlecode.iterm2",
    "com.mitchellh.ghostty",
];

pub(super) fn discovered() -> Vec<TerminalChoice> {
    static DISCOVERED: OnceLock<Vec<TerminalChoice>> = OnceLock::new();
    DISCOVERED
        .get_or_init(|| discovered_in(&mac_app_dirs()))
        .clone()
}

pub(super) fn discovered_in(dirs: &[PathBuf]) -> Vec<TerminalChoice> {
    let mut choices = discover_in(dirs);
    choices.retain(|choice| match &choice.launch {
        TerminalLaunch::MacScript { bundle_id } => !KNOWN_BUNDLE_IDS.contains(&bundle_id.as_str()),
        _ => true,
    });
    choices
}

pub(super) fn discover_in(dirs: &[PathBuf]) -> Vec<TerminalChoice> {
    let mut apps = Vec::new();
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) == Some("app") && path.is_dir() {
                apps.push(path);
            }
        }
    }
    apps.sort();

    let mut ids = HashSet::new();
    let mut bundles = HashSet::new();
    let mut list = Vec::new();
    for app in apps {
        let Some((label, bundle_id)) = app_metadata(&app) else {
            continue;
        };
        if !bundles.insert(bundle_id.clone()) {
            continue;
        }
        let base_id = format!("mac-{}", slug(&label));
        let mut id = base_id.clone();
        let mut suffix = 2;
        while !ids.insert(id.clone()) {
            id = format!("{base_id}-{suffix}");
            suffix += 1;
        }
        list.push(TerminalChoice {
            id,
            label,
            launch: TerminalLaunch::MacScript { bundle_id },
        });
    }
    list.sort_by(|a, b| {
        a.label
            .to_ascii_lowercase()
            .cmp(&b.label.to_ascii_lowercase())
    });
    list
}

fn app_metadata(app: &Path) -> Option<(String, String)> {
    let contents = app.join("Contents");
    let info = read_plist(&contents.join("Info.plist"))?;
    if info.get("NSAppleScriptEnabled").and_then(Value::as_bool) != Some(true) {
        return None;
    }
    let bundle_id = info.get("CFBundleIdentifier")?.as_str()?.trim();
    if !valid_bundle_id(bundle_id) {
        return None;
    }
    let script_name = info.get("OSAScriptingDefinition")?.as_str()?.trim();
    let script = std::fs::read_to_string(contents.join("Resources").join(script_name)).ok()?;
    if !script.contains("name=\"do script\"") && !script.contains("name='do script'") {
        return None;
    }
    let label = info
        .get("CFBundleDisplayName")
        .and_then(Value::as_str)
        .or_else(|| info.get("CFBundleName").and_then(Value::as_str))
        .or_else(|| app.file_stem().and_then(|name| name.to_str()))?
        .trim();
    if label.is_empty() {
        return None;
    }
    Some((label.to_string(), bundle_id.to_string()))
}

fn read_plist(path: &Path) -> Option<Value> {
    let output = Command::new("/usr/bin/plutil")
        .args(["-convert", "json", "-o", "-"])
        .arg(path)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    serde_json::from_slice(&output.stdout).ok()
}

fn slug(label: &str) -> String {
    let mut out = String::new();
    for ch in label.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    let trimmed = out.trim_matches('-');
    if trimmed.is_empty() {
        "terminal".to_string()
    } else {
        trimmed.to_string()
    }
}
