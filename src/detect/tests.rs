use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::*;
use crate::cli::CliError;
use crate::setup::{DetectError, Detected, Phase};

fn temp(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("werbot-tray-detect-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn binary() -> &'static str {
    if cfg!(windows) {
        "werbot.exe"
    } else {
        "werbot"
    }
}

#[cfg(unix)]
fn executable(dir: &Path, name: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;

    let path = dir.join(name);
    std::fs::write(&path, "#!/bin/sh\nexit 0\n").unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[cfg(not(unix))]
fn executable(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, "#!/bin/sh\nexit 0\n").unwrap();
    path
}

fn version() -> Result<String, CliError> {
    Ok("werbot 1.1.1 (commit x)".to_string())
}

#[test]
fn candidates_follow_the_resolution_order() {
    let dir = temp("order");
    let name = binary();
    let explicit = dir.join("explicit").join(name);
    let sidecar = dir.join("app").join(name);
    let platform = dir.join("platform");
    let path_var = std::env::join_paths([dir.join("p1"), dir.join("p2")]).unwrap();
    let plan = DetectPlan {
        explicit: Some(explicit.clone()),
        sidecar: sidecar.clone(),
        install_dir: dir.join("install"),
        path_var: Some(path_var),
        platform_dirs: vec![platform.clone()],
    };

    assert_eq!(
        candidates(&plan),
        vec![
            explicit,
            sidecar,
            dir.join("p1").join(name),
            dir.join("p2").join(name),
            platform.join(name),
            dir.join("install").join(name),
        ]
    );
}

#[test]
fn candidates_deduplicate_keeping_the_first_occurrence() {
    let dir = temp("dedupe");
    let name = binary();
    let sidecar = dir.join("app").join(name);
    let plan = DetectPlan {
        explicit: Some(sidecar.clone()),
        sidecar: sidecar.clone(),
        install_dir: dir.join("install"),
        path_var: None,
        platform_dirs: vec![dir.join("app")],
    };

    assert_eq!(
        candidates(&plan),
        vec![sidecar, dir.join("install").join(name)]
    );
}

#[cfg(unix)]
#[test]
fn candidates_deduplicate_a_path_and_its_symlink() {
    let dir = temp("symlink");
    let name = binary();
    let real = executable(&dir, name);
    let link = dir.join("link");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let plan = DetectPlan {
        explicit: Some(link.clone()),
        sidecar: real,
        install_dir: dir.join("install"),
        path_var: None,
        platform_dirs: Vec::new(),
    };

    assert_eq!(
        candidates(&plan),
        vec![link, dir.join("install").join(name)]
    );
}

#[test]
fn candidates_are_capped_at_eight() {
    let dir = temp("cap-plan");
    let name = binary();
    let platform_dirs: Vec<PathBuf> = (0..9).map(|i| dir.join(format!("p{i}"))).collect();
    let plan = DetectPlan {
        explicit: None,
        sidecar: dir.join("sidecar").join(name),
        install_dir: dir.join("install"),
        path_var: None,
        platform_dirs,
    };

    assert_eq!(candidates(&plan).len(), MAX_CANDIDATES);
}

#[test]
fn the_install_candidate_survives_the_cap() {
    let dir = temp("cap-install");
    let name = binary();
    let sidecar = dir.join("app").join(name);
    let path_var = std::env::join_paths((0..4).map(|i| dir.join(format!("p{i}")))).unwrap();
    let platform_dirs: Vec<PathBuf> = (0..5).map(|i| dir.join(format!("s{i}"))).collect();
    let install_dir = dir.join("install");
    std::fs::create_dir_all(&install_dir).unwrap();
    let install = executable(&install_dir, name);
    let plan = DetectPlan {
        explicit: None,
        sidecar: sidecar.clone(),
        install_dir,
        path_var: Some(path_var),
        platform_dirs: platform_dirs.clone(),
    };

    let found = candidates(&plan);
    assert_eq!(found.len(), MAX_CANDIDATES);
    assert_eq!(found.last(), Some(&install));
    assert_eq!(
        &found[..MAX_CANDIDATES - 1],
        &[
            sidecar,
            dir.join("p0").join(name),
            dir.join("p1").join(name),
            dir.join("p2").join(name),
            dir.join("p3").join(name),
            platform_dirs[0].join(name),
            platform_dirs[1].join(name),
        ]
    );
}

#[test]
fn a_missing_install_candidate_does_not_displace_a_real_one() {
    let dir = temp("cap-no-install");
    let name = binary();
    let sidecar = dir.join("app").join(name);
    let path_var = std::env::join_paths((0..4).map(|i| dir.join(format!("p{i}")))).unwrap();
    let platform_dirs: Vec<PathBuf> = (0..5).map(|i| dir.join(format!("s{i}"))).collect();
    let install_dir = dir.join("install");
    std::fs::create_dir_all(&install_dir).unwrap();
    let install = install_dir.join(name);
    let plan = DetectPlan {
        explicit: None,
        sidecar: sidecar.clone(),
        install_dir,
        path_var: Some(path_var),
        platform_dirs: platform_dirs.clone(),
    };

    let found = candidates(&plan);
    assert_eq!(found.len(), MAX_CANDIDATES);
    assert!(!found.contains(&install));
    assert_eq!(
        found,
        vec![
            sidecar,
            dir.join("p0").join(name),
            dir.join("p1").join(name),
            dir.join("p2").join(name),
            dir.join("p3").join(name),
            platform_dirs[0].join(name),
            platform_dirs[1].join(name),
            platform_dirs[2].join(name),
        ]
    );
}

#[test]
fn first_valid_candidate_wins_without_probing_later_ones() {
    let dir = temp("first");
    let first = executable(&dir, "first");
    let second = executable(&dir, "second");
    let mut probed = Vec::new();
    let found = select(&[first.clone(), second], |path, _| {
        probed.push(path.to_path_buf());
        version()
    })
    .unwrap();

    assert_eq!(
        found,
        Detected {
            path: first,
            version: "werbot 1.1.1 (commit x)".into(),
        }
    );
    assert_eq!(probed.len(), 1);
}

#[test]
fn a_missing_candidate_is_recorded_and_detection_continues() {
    let dir = temp("missing-next");
    let missing = dir.join("gone");
    let good = executable(&dir, "good");
    let mut probed = Vec::new();
    let found = select(&[missing, good.clone()], |path, _| {
        probed.push(path.to_path_buf());
        version()
    })
    .unwrap();

    assert_eq!(found.path, good);
    assert_eq!(probed, vec![good]);
}

#[test]
fn a_missing_first_candidate_is_the_reported_failure() {
    let dir = temp("missing-first");
    let first = dir.join("one");
    let second = dir.join("two");
    let err = select(&[first.clone(), second], |_, _| unreachable!()).unwrap_err();

    assert_eq!(err, DetectError::Missing { path: first });
}

#[cfg(unix)]
#[test]
fn an_unexecutable_candidate_records_its_path() {
    let dir = temp("unexecutable");
    let path = dir.join("werbot");
    std::fs::write(&path, "text").unwrap();
    let err = select(std::slice::from_ref(&path), |_, _| unreachable!()).unwrap_err();

    assert_eq!(err, DetectError::NotExecutable { path });
}

#[test]
fn an_old_version_reports_old_with_the_path_and_version() {
    let dir = temp("old");
    let path = executable(&dir, "old");
    let out = "werbot 1.1.0 (commit x)".to_string();
    let err = select(std::slice::from_ref(&path), |_, _| Ok(out.clone())).unwrap_err();

    assert_eq!(
        err,
        DetectError::Old {
            path: path.clone(),
            version: out,
        }
    );
    assert_eq!(err.phase(), Phase::Old);
    assert_eq!(err.path(), Some(path.as_path()));
    assert_eq!(err.version(), Some("werbot 1.1.0 (commit x)"));
}

#[test]
fn a_failed_probe_reports_failed_with_its_path() {
    let dir = temp("probe-failed");
    let path = executable(&dir, "bad");
    let err = select(std::slice::from_ref(&path), |_, _| {
        Err(CliError::Failed("boom".into()))
    })
    .unwrap_err();

    assert_eq!(
        err,
        DetectError::Failed {
            path,
            message: "boom".into()
        }
    );
    assert_eq!(err.phase(), Phase::Error);
}

#[test]
fn the_first_failure_is_reported_not_the_last() {
    let dir = temp("first-failure");
    let first = executable(&dir, "first");
    let second = executable(&dir, "second");
    let err = select(&[first.clone(), second], |path, _| {
        Err(CliError::Failed(format!("failed {}", path.display())))
    })
    .unwrap_err();

    let message = format!("failed {}", first.display());
    assert_eq!(
        err,
        DetectError::Failed {
            path: first,
            message
        }
    );
}

#[test]
fn no_candidates_reports_not_found() {
    let err = select(&[], |_, _| unreachable!()).unwrap_err();

    assert_eq!(err, DetectError::NotFound);
}

#[test]
fn select_probes_at_most_eight_candidates() {
    let dir = temp("cap-select");
    let paths: Vec<PathBuf> = (0..9).map(|i| executable(&dir, &format!("c{i}"))).collect();
    let mut calls = 0;
    let err = select(&paths, |_, _| {
        calls += 1;
        Err(CliError::Failed("boom".into()))
    })
    .unwrap_err();

    assert_eq!(calls, MAX_CANDIDATES);
    assert_eq!(
        err,
        DetectError::Failed {
            path: paths[0].clone(),
            message: "boom".into()
        }
    );
}

#[test]
fn an_exhausted_budget_returns_the_first_recorded_failure() {
    let dir = temp("budget-failure");
    let missing = dir.join("gone");
    let slow = executable(&dir, "slow");
    let started = Instant::now();
    let err = select_with_budget(
        &[missing.clone(), slow],
        |_, _| {
            std::thread::sleep(Duration::from_millis(30));
            Err(CliError::Failed("timed out".into()))
        },
        Duration::from_millis(10),
    )
    .unwrap_err();

    assert!(started.elapsed() < Duration::from_secs(2));
    assert_eq!(err, DetectError::Missing { path: missing });
}

#[test]
fn an_exhausted_budget_without_a_failure_reports_a_timeout() {
    let dir = temp("budget-timeout");
    let slow = executable(&dir, "slow");
    let err = select_with_budget(
        std::slice::from_ref(&slow),
        |_, _| unreachable!(),
        Duration::ZERO,
    )
    .unwrap_err();

    assert_eq!(
        err,
        DetectError::Failed {
            path: slow,
            message: "detection timed out".into()
        }
    );
}

#[test]
fn a_probe_that_finishes_after_the_deadline_is_still_accepted() {
    let dir = temp("budget-deadline");
    let path = executable(&dir, "werbot");
    let found = select_with_budget(
        std::slice::from_ref(&path),
        |_, _| {
            std::thread::sleep(Duration::from_millis(30));
            version()
        },
        Duration::from_millis(10),
    )
    .unwrap();

    assert_eq!(
        found,
        Detected {
            path,
            version: "werbot 1.1.1 (commit x)".into(),
        }
    );
}
