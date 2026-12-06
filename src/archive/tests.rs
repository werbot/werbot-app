use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use flate2::Compression;
use flate2::write::GzEncoder;
use tar::{Builder, Header};
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use super::*;

const CONTENT: &[u8] = b"#!/bin/sh\necho werbot\n";

fn temp(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("werbot-tray-archive-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn tar_gz(dir: &Path, name: &str, entries: impl FnOnce(&mut Builder<GzEncoder<File>>)) -> PathBuf {
    let path = dir.join(name);
    let encoder = GzEncoder::new(File::create(&path).unwrap(), Compression::fast());
    let mut builder = Builder::new(encoder);
    entries(&mut builder);
    let encoder = builder.into_inner().unwrap();
    encoder.finish().unwrap();
    path
}

fn tar_file(builder: &mut Builder<GzEncoder<File>>, name: &str, data: &[u8]) {
    let mut header = Header::new_gnu();
    header.set_entry_type(tar::EntryType::Regular);
    header.set_size(data.len() as u64);
    header.set_mode(0o644);
    builder.append_data(&mut header, name, data).unwrap();
}

fn tar_large(builder: &mut Builder<GzEncoder<File>>, name: &str, size: u64) {
    let mut header = Header::new_gnu();
    header.set_entry_type(tar::EntryType::Regular);
    header.set_size(size);
    header.set_mode(0o644);
    builder
        .append_data(&mut header, name, std::io::repeat(0).take(size))
        .unwrap();
}

fn tar_dir(builder: &mut Builder<GzEncoder<File>>, name: &str) {
    let mut header = Header::new_gnu();
    header.set_entry_type(tar::EntryType::Directory);
    header.set_size(0);
    header.set_mode(0o755);
    builder
        .append_data(&mut header, name, std::io::empty())
        .unwrap();
}

/// Appends an entry with the raw header path and type flag, bypassing the
/// builder's path validation so tests can craft hostile archives.
fn tar_raw(
    builder: &mut Builder<GzEncoder<File>>,
    name: &[u8],
    type_flag: u8,
    link: &[u8],
    data: &[u8],
) {
    let mut header = Header::new_gnu();
    let old = header.as_old_mut();
    old.name[..name.len()].copy_from_slice(name);
    old.linkflag[0] = type_flag;
    old.linkname[..link.len()].copy_from_slice(link);
    header.as_gnu_mut().unwrap().typeflag[0] = type_flag;
    header.set_size(data.len() as u64);
    header.set_mode(0o644);
    header.set_cksum();
    builder.append(&header, data).unwrap();
}

fn zip_archive(dir: &Path, name: &str, entries: impl FnOnce(&mut ZipWriter<File>)) -> PathBuf {
    let path = dir.join(name);
    let mut writer = ZipWriter::new(File::create(&path).unwrap());
    entries(&mut writer);
    writer.finish().unwrap();
    path
}

fn zip_file(writer: &mut ZipWriter<File>, name: &str, data: &[u8]) {
    writer
        .start_file(name, SimpleFileOptions::default())
        .unwrap();
    writer.write_all(data).unwrap();
}

fn zip_large(writer: &mut ZipWriter<File>, name: &str, size: u64) {
    writer
        .start_file(name, SimpleFileOptions::default())
        .unwrap();
    std::io::copy(&mut std::io::repeat(0).take(size), writer).unwrap();
}

fn zip_dir(writer: &mut ZipWriter<File>, name: &str) {
    writer
        .add_directory(name, SimpleFileOptions::default())
        .unwrap();
}

fn dest(dir: &Path) -> PathBuf {
    let out = dir.join("out");
    std::fs::create_dir_all(&out).unwrap();
    out.join(expected_member())
}

#[cfg(unix)]
fn assert_executable(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o755);
}

#[cfg(not(unix))]
fn assert_executable(_path: &Path) {}

#[test]
fn tar_gz_extracts_only_the_expected_member() {
    let dir = temp("tar-safe");
    let archive = tar_gz(&dir, "werbot.tar.gz", |builder| {
        tar_file(builder, "LICENSE", b"license");
        tar_file(builder, "README.md", b"readme");
        tar_dir(builder, "bin/");
        tar_file(builder, expected_member(), CONTENT);
    });
    let dest = dest(&dir);
    extract_tar_gz(&archive, &dest).unwrap();
    assert_eq!(std::fs::read(&dest).unwrap(), CONTENT);
    assert!(!dir.join("out").join("LICENSE").exists());
    assert!(!dir.join("out").join("README.md").exists());
    assert_executable(&dest);
}

#[test]
fn tar_gz_rejects_a_parent_path() {
    let dir = temp("tar-parent");
    let archive = tar_gz(&dir, "evil.tar.gz", |builder| {
        tar_raw(builder, b"../evil", b'0', b"", b"evil");
        tar_file(builder, expected_member(), CONTENT);
    });
    let dest = dest(&dir);
    assert!(extract_tar_gz(&archive, &dest).is_err());
    assert!(!dest.exists());
    assert!(!dir.join("evil").exists());
}

#[test]
fn tar_gz_rejects_an_absolute_path() {
    let dir = temp("tar-absolute");
    let archive = tar_gz(&dir, "evil.tar.gz", |builder| {
        tar_raw(builder, b"/etc/evil", b'0', b"", b"evil");
    });
    let dest = dest(&dir);
    assert!(extract_tar_gz(&archive, &dest).is_err());
    assert!(!dest.exists());
}

#[test]
fn tar_gz_rejects_a_symlink() {
    let dir = temp("tar-symlink");
    let archive = tar_gz(&dir, "evil.tar.gz", |builder| {
        tar_raw(builder, b"link", b'2', b"../evil", b"");
        tar_file(builder, expected_member(), CONTENT);
    });
    let dest = dest(&dir);
    assert!(extract_tar_gz(&archive, &dest).is_err());
    assert!(!dest.exists());
}

#[test]
fn tar_gz_rejects_a_hardlink() {
    let dir = temp("tar-hardlink");
    let archive = tar_gz(&dir, "evil.tar.gz", |builder| {
        tar_raw(builder, b"link", b'1', b"werbot", b"");
        tar_file(builder, expected_member(), CONTENT);
    });
    let dest = dest(&dir);
    assert!(extract_tar_gz(&archive, &dest).is_err());
    assert!(!dest.exists());
}

#[test]
fn tar_gz_rejects_a_missing_member() {
    let dir = temp("tar-missing");
    let archive = tar_gz(&dir, "werbot.tar.gz", |builder| {
        tar_file(builder, "LICENSE", b"license");
    });
    let dest = dest(&dir);
    assert!(extract_tar_gz(&archive, &dest).is_err());
    assert!(!dest.exists());
}

#[test]
fn tar_gz_rejects_an_oversized_member() {
    let dir = temp("tar-oversized");
    let archive = tar_gz(&dir, "werbot.tar.gz", |builder| {
        tar_large(builder, expected_member(), MAX_BINARY + 1);
    });
    let dest = dest(&dir);
    assert!(extract_tar_gz(&archive, &dest).is_err());
    assert!(!dest.exists());
}

#[test]
fn tar_gz_rejects_a_duplicate_member() {
    let dir = temp("tar-duplicate");
    let archive = tar_gz(&dir, "werbot.tar.gz", |builder| {
        tar_file(builder, expected_member(), CONTENT);
        tar_file(builder, expected_member(), b"second");
    });
    let dest = dest(&dir);
    assert!(extract_tar_gz(&archive, &dest).is_err());
    assert!(!dest.exists());
}

#[test]
fn tar_gz_rejects_a_nested_member() {
    let dir = temp("tar-nested");
    let archive = tar_gz(&dir, "werbot.tar.gz", |builder| {
        tar_file(builder, expected_member(), CONTENT);
        tar_file(builder, &format!("bin/{}", expected_member()), b"nested");
    });
    let dest = dest(&dir);
    assert!(extract_tar_gz(&archive, &dest).is_err());
    assert!(!dest.exists());
}

#[test]
fn zip_extracts_only_the_expected_member() {
    let dir = temp("zip-safe");
    let archive = zip_archive(&dir, "werbot.zip", |writer| {
        zip_file(writer, "LICENSE", b"license");
        zip_file(writer, "README.md", b"readme");
        zip_dir(writer, "bin");
        zip_file(writer, expected_member(), CONTENT);
    });
    let dest = dest(&dir);
    extract_zip(&archive, &dest).unwrap();
    assert_eq!(std::fs::read(&dest).unwrap(), CONTENT);
    assert!(!dir.join("out").join("LICENSE").exists());
    assert!(!dir.join("out").join("README.md").exists());
    assert_executable(&dest);
}

#[test]
fn zip_rejects_a_parent_path() {
    let dir = temp("zip-parent");
    let archive = zip_archive(&dir, "evil.zip", |writer| {
        zip_file(writer, "../evil", b"evil");
        zip_file(writer, expected_member(), CONTENT);
    });
    let dest = dest(&dir);
    let err = extract_zip(&archive, &dest).unwrap_err();
    assert!(err.contains("unsafe path"), "unexpected error: {err}");
    assert!(!dest.exists());
    assert!(!dir.join("evil").exists());
}

#[test]
fn zip_rejects_an_absolute_path() {
    let dir = temp("zip-absolute");
    let dest = dest(&dir);
    for (index, hostile) in ["/etc/evil", "/werbot"].iter().enumerate() {
        let archive = zip_archive(&dir, &format!("absolute-{index}.zip"), |writer| {
            zip_file(writer, hostile, b"evil");
            zip_file(writer, expected_member(), CONTENT);
        });
        let err = extract_zip(&archive, &dest).unwrap_err();
        assert!(
            err.contains("absolute path"),
            "{hostile} must be rejected as absolute, got: {err}"
        );
        assert!(!dest.exists());
    }
}

#[test]
fn zip_rejects_a_sanitized_path() {
    let dir = temp("zip-sanitized");
    let archive = zip_archive(&dir, "evil.zip", |writer| {
        zip_file(writer, "a/../werbot", b"evil");
        zip_file(writer, expected_member(), CONTENT);
    });
    let dest = dest(&dir);
    let err = extract_zip(&archive, &dest).unwrap_err();
    assert!(err.contains("unsafe path"), "unexpected error: {err}");
    assert!(!dest.exists());
}

#[test]
fn zip_rejects_a_symlink() {
    let dir = temp("zip-symlink");
    let archive = zip_archive(&dir, "evil.zip", |writer| {
        writer
            .add_symlink("link", "../evil", SimpleFileOptions::default())
            .unwrap();
        zip_file(writer, expected_member(), CONTENT);
    });
    let dest = dest(&dir);
    assert!(extract_zip(&archive, &dest).is_err());
    assert!(!dest.exists());
}

#[test]
fn zip_rejects_a_missing_member() {
    let dir = temp("zip-missing");
    let archive = zip_archive(&dir, "werbot.zip", |writer| {
        zip_file(writer, "LICENSE", b"license");
    });
    let dest = dest(&dir);
    assert!(extract_zip(&archive, &dest).is_err());
    assert!(!dest.exists());
}

#[test]
fn zip_rejects_an_oversized_member() {
    let dir = temp("zip-oversized");
    let archive = zip_archive(&dir, "werbot.zip", |writer| {
        zip_large(writer, expected_member(), MAX_BINARY + 1);
    });
    let dest = dest(&dir);
    assert!(extract_zip(&archive, &dest).is_err());
    assert!(!dest.exists());
}

#[test]
fn zip_rejects_a_nested_member() {
    let dir = temp("zip-nested");
    let archive = zip_archive(&dir, "werbot.zip", |writer| {
        zip_file(writer, expected_member(), CONTENT);
        zip_file(writer, &format!("bin/{}", expected_member()), b"nested");
    });
    let dest = dest(&dir);
    assert!(extract_zip(&archive, &dest).is_err());
    assert!(!dest.exists());
}

#[test]
fn extract_dispatches_by_extension() {
    let dir = temp("dispatch");
    let tar = tar_gz(&dir, "werbot.tar.gz", |builder| {
        tar_file(builder, expected_member(), CONTENT);
    });
    let zip = zip_archive(&dir, "werbot.zip", |writer| {
        zip_file(writer, expected_member(), CONTENT);
    });
    let from_tar = dest(&dir).with_file_name("from-tar");
    let from_zip = dest(&dir).with_file_name("from-zip");
    extract(&tar, &from_tar).unwrap();
    extract(&zip, &from_zip).unwrap();
    assert_eq!(std::fs::read(&from_tar).unwrap(), CONTENT);
    assert_eq!(std::fs::read(&from_zip).unwrap(), CONTENT);
}

#[test]
fn extract_rejects_unsupported_extensions() {
    let dir = temp("extension");
    let archive = dir.join("werbot.tar");
    std::fs::write(&archive, b"not an archive").unwrap();
    assert!(extract(&archive, &dest(&dir)).is_err());
    let plain = dir.join("werbot");
    std::fs::write(&plain, b"not an archive").unwrap();
    assert!(extract(&plain, &dest(&dir)).is_err());
}
