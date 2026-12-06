#![allow(dead_code)] // TODO(Task 5): remove when download.rs uses this module.

use std::fs::File;
use std::io::Read;
use std::path::{Component, Path};

use flate2::read::GzDecoder;
use tar::{Archive, EntryType};
use zip::ZipArchive;

pub const MAX_BINARY: u64 = 64 << 20;

pub fn expected_member() -> &'static str {
    if cfg!(windows) {
        "werbot.exe"
    } else {
        "werbot"
    }
}

pub fn extract(archive: &Path, dest: &Path) -> Result<(), String> {
    let name = archive
        .to_str()
        .ok_or_else(|| format!("archive path is not valid UTF-8: {}", archive.display()))?;
    if name.ends_with(".tar.gz") {
        extract_tar_gz(archive, dest)
    } else if name.ends_with(".zip") {
        extract_zip(archive, dest)
    } else {
        Err(format!(
            "unsupported archive extension: {}",
            archive.display()
        ))
    }
}

pub fn extract_tar_gz(archive: &Path, dest: &Path) -> Result<(), String> {
    cleanup(extract_tar_gz_inner(archive, dest), dest)
}

pub fn extract_zip(archive: &Path, dest: &Path) -> Result<(), String> {
    cleanup(extract_zip_inner(archive, dest), dest)
}

fn extract_tar_gz_inner(archive: &Path, dest: &Path) -> Result<(), String> {
    let file = File::open(archive).map_err(|err| format!("open {}: {err}", archive.display()))?;
    let mut tar = Archive::new(GzDecoder::new(file));
    let entries = tar
        .entries()
        .map_err(|err| format!("read {}: {err}", archive.display()))?;
    let mut seen = false;
    for entry in entries {
        let entry = entry.map_err(|err| format!("read {}: {err}", archive.display()))?;
        let entry_type = entry.header().entry_type();
        let path = entry
            .path()
            .map_err(|err| format!("read an entry of {}: {err}", archive.display()))?
            .into_owned();
        let kind = match entry_type {
            EntryType::Regular => EntryKind::File,
            EntryType::Directory => EntryKind::Directory,
            EntryType::Link | EntryType::Symlink => {
                return Err(format!("archive contains a link entry: {}", path.display()));
            }
            _ => {
                return Err(format!(
                    "archive contains an unsupported entry: {}",
                    path.display()
                ));
            }
        };
        if classify(&path, kind, &mut seen)? {
            write_member(entry.take(MAX_BINARY + 1), dest)?;
        }
    }
    require_member(seen)
}

fn extract_zip_inner(archive: &Path, dest: &Path) -> Result<(), String> {
    let file = File::open(archive).map_err(|err| format!("open {}: {err}", archive.display()))?;
    let mut zip =
        ZipArchive::new(file).map_err(|err| format!("read {}: {err}", archive.display()))?;
    let mut seen = false;
    for index in 0..zip.len() {
        let entry = zip
            .by_index(index)
            .map_err(|err| format!("read {}: {err}", archive.display()))?;
        let name = entry
            .name()
            .map_err(|err| format!("read an entry of {}: {err}", archive.display()))?
            .into_owned();
        check_path(Path::new(&name))?;
        let path = entry
            .enclosed_name()
            .ok_or_else(|| format!("archive contains an unsafe path: {name}"))?;
        if entry.is_symlink() {
            return Err(format!("archive contains a link entry: {}", path.display()));
        }
        let kind = if entry.is_dir() {
            EntryKind::Directory
        } else {
            EntryKind::File
        };
        if classify(&path, kind, &mut seen)? {
            write_member(entry.take(MAX_BINARY + 1), dest)?;
        }
    }
    require_member(seen)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum EntryKind {
    File,
    Directory,
}

/// Validates an entry path and reports whether it is the expected member at
/// the archive root. Only the expected member is ever extracted.
fn classify(path: &Path, kind: EntryKind, seen: &mut bool) -> Result<bool, String> {
    check_path(path)?;
    let names: Vec<_> = path
        .components()
        .filter_map(|component| match component {
            Component::Normal(name) => Some(name),
            _ => None,
        })
        .collect();
    let Some(name) = names.last() else {
        return Err(format!(
            "archive contains an entry with an empty path: {}",
            path.display()
        ));
    };
    if name.to_str() != Some(expected_member()) {
        return Ok(false);
    }
    if names.len() != 1 {
        return Err(format!(
            "the expected member must be at the archive root: {}",
            path.display()
        ));
    }
    if kind != EntryKind::File {
        return Err(format!(
            "the expected member is not a regular file: {}",
            path.display()
        ));
    }
    if *seen {
        return Err(format!(
            "archive contains the expected member more than once: {}",
            path.display()
        ));
    }
    *seen = true;
    Ok(true)
}

fn check_path(path: &Path) -> Result<(), String> {
    if path.as_os_str().is_empty() {
        return Err("archive contains an entry with an empty path".to_string());
    }
    if path.has_root() {
        return Err(format!(
            "archive contains an absolute path: {}",
            path.display()
        ));
    }
    if path.components().any(|component| {
        matches!(
            component,
            Component::ParentDir | Component::Prefix(_) | Component::RootDir
        )
    }) {
        return Err(format!(
            "archive contains an unsafe path component: {}",
            path.display()
        ));
    }
    Ok(())
}

fn require_member(seen: bool) -> Result<(), String> {
    if seen {
        Ok(())
    } else {
        Err(format!(
            "archive does not contain the expected member: {}",
            expected_member()
        ))
    }
}

fn write_member<R: Read>(reader: R, dest: &Path) -> Result<(), String> {
    let mut reader = reader.take(MAX_BINARY + 1);
    let mut file = File::create(dest).map_err(|err| format!("create {}: {err}", dest.display()))?;
    let written = std::io::copy(&mut reader, &mut file)
        .map_err(|err| format!("write {}: {err}", dest.display()))?;
    if written > MAX_BINARY {
        return Err(format!(
            "the expected member exceeds the {MAX_BINARY} byte limit"
        ));
    }
    file.sync_all()
        .map_err(|err| format!("sync {}: {err}", dest.display()))?;
    set_executable(dest)
}

#[cfg(unix)]
fn set_executable(dest: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(dest, std::fs::Permissions::from_mode(0o755))
        .map_err(|err| format!("set the mode of {}: {err}", dest.display()))
}

#[cfg(not(unix))]
fn set_executable(_dest: &Path) -> Result<(), String> {
    Ok(())
}

fn cleanup(result: Result<(), String>, dest: &Path) -> Result<(), String> {
    if result.is_err() {
        let _ = std::fs::remove_file(dest);
    }
    result
}

#[cfg(test)]
#[path = "archive/tests.rs"]
mod tests;
