use std::path::{Path, PathBuf};

use super::*;

fn detected() -> Detected {
    Detected {
        path: PathBuf::from("/opt/werbot"),
        version: "werbot 1.1.1 (commit x)".into(),
    }
}

#[test]
fn found_is_ready_with_a_cli() {
    let setup = Setup::found(detected());
    assert!(setup.ready());
    assert_eq!(setup.cli().unwrap().path(), PathBuf::from("/opt/werbot"));
}

#[test]
fn view_reports_the_detected_cli() {
    let setup = Setup::found(detected());
    assert_eq!(
        setup.view(),
        WerbotView {
            state: Phase::Ready,
            path: Some("/opt/werbot".into()),
            version: Some("werbot 1.1.1 (commit x)".into()),
            message: None,
        }
    );
}

#[test]
fn detecting_is_not_ready() {
    let setup = Setup::detecting();

    assert!(!setup.ready());
    assert_eq!(setup.phase(), Phase::Detecting);
    assert!(setup.cli().is_none());
    assert_eq!(
        setup.view(),
        WerbotView {
            state: Phase::Detecting,
            path: None,
            version: None,
            message: None,
        }
    );
}

#[test]
fn set_detection_ok_makes_it_ready() {
    let mut setup = Setup::detecting();

    setup.set_detection(Ok(detected()));

    assert!(setup.ready());
    assert_eq!(setup.phase(), Phase::Ready);
    assert_eq!(setup.cli().unwrap().path(), PathBuf::from("/opt/werbot"));
    assert_eq!(
        setup.view(),
        WerbotView {
            state: Phase::Ready,
            path: Some("/opt/werbot".into()),
            version: Some("werbot 1.1.1 (commit x)".into()),
            message: None,
        }
    );
}

#[test]
fn not_found_reports_missing() {
    let mut setup = Setup::detecting();

    setup.set_detection(Err(DetectError::NotFound));

    assert!(!setup.ready());
    assert_eq!(setup.phase(), Phase::Missing);
    assert_eq!(
        setup.view(),
        WerbotView {
            state: Phase::Missing,
            path: None,
            version: None,
            message: Some("werbot was not found".into()),
        }
    );
}

#[test]
fn a_missing_path_reports_missing() {
    let mut setup = Setup::detecting();
    let error = DetectError::Missing {
        path: PathBuf::from("/x/werbot"),
    };

    setup.set_detection(Err(error));

    assert_eq!(setup.phase(), Phase::Missing);
    assert_eq!(
        setup.view(),
        WerbotView {
            state: Phase::Missing,
            path: Some("/x/werbot".into()),
            version: None,
            message: Some("werbot was not found at /x/werbot".into()),
        }
    );
}

#[test]
fn an_unexecutable_path_reports_error() {
    let mut setup = Setup::detecting();
    let error = DetectError::NotExecutable {
        path: PathBuf::from("/x/werbot"),
    };

    setup.set_detection(Err(error));

    assert_eq!(setup.phase(), Phase::Error);
    assert_eq!(setup.view().path.as_deref(), Some("/x/werbot"));
    assert_eq!(
        setup.view().message.as_deref(),
        Some("/x/werbot is not executable")
    );
}

#[test]
fn an_old_version_reports_old() {
    let mut setup = Setup::detecting();
    let error = DetectError::Old {
        path: PathBuf::from("/x/werbot"),
        version: "werbot 1.1.0 (commit x)".into(),
    };

    setup.set_detection(Err(error));

    assert_eq!(setup.phase(), Phase::Old);
    assert_eq!(setup.view().state, Phase::Old);
    assert_eq!(setup.view().path.as_deref(), Some("/x/werbot"));
    assert_eq!(setup.view().version, None);
    assert_eq!(
        setup.view().message.as_deref(),
        Some("/x/werbot is older than required: werbot 1.1.0 (commit x)")
    );
}

#[test]
fn a_failed_probe_reports_error() {
    let mut setup = Setup::detecting();
    let error = DetectError::Failed {
        path: PathBuf::from("/x/werbot"),
        message: "boom".into(),
    };

    setup.set_detection(Err(error));

    assert_eq!(setup.phase(), Phase::Error);
    assert_eq!(setup.view().message.as_deref(), Some("/x/werbot: boom"));
}

#[test]
fn detect_error_accessors_report_the_first_reason() {
    let old = DetectError::Old {
        path: PathBuf::from("/x/werbot"),
        version: "werbot 1.1.0 (commit x)".into(),
    };
    assert_eq!(old.version(), Some("werbot 1.1.0 (commit x)"));
    assert_eq!(old.path(), Some(Path::new("/x/werbot")));
    assert_eq!(DetectError::NotFound.path(), None);
    assert_eq!(DetectError::NotFound.version(), None);
}

fn error(phase: Phase) -> DetectError {
    match phase {
        Phase::Missing => DetectError::NotFound,
        Phase::Old => DetectError::Old {
            path: PathBuf::from("/x/werbot"),
            version: "werbot 1.1.0 (commit x)".into(),
        },
        Phase::Error => DetectError::Failed {
            path: PathBuf::from("/x/werbot"),
            message: "boom".into(),
        },
        _ => unreachable!(),
    }
}

#[test]
fn begin_download_starts_only_from_missing_old_or_error() {
    for phase in [Phase::Missing, Phase::Old, Phase::Error] {
        let mut setup = Setup::detecting();
        setup.set_detection(Err(error(phase)));

        assert!(setup.begin_download());
        assert_eq!(setup.phase(), Phase::Downloading);
        assert!(!setup.begin_download());
        assert_eq!(setup.phase(), Phase::Downloading);

        assert!(!setup.finish_download(Err("download failed".into())));
        assert_eq!(setup.phase(), phase);
    }
}

#[test]
fn begin_download_is_refused_in_detecting_and_ready() {
    let mut setup = Setup::detecting();
    assert!(!setup.begin_download());
    assert_eq!(setup.phase(), Phase::Detecting);

    let mut ready = Setup::found(detected());
    assert!(!ready.begin_download());
    assert!(ready.ready());
    assert_eq!(ready.phase(), Phase::Ready);
}

#[test]
fn finish_download_ok_becomes_ready() {
    let mut setup = Setup::detecting();
    setup.set_detection(Err(DetectError::NotFound));
    assert!(setup.begin_download());

    assert!(setup.finish_download(Ok(detected())));

    assert!(setup.ready());
    assert_eq!(setup.phase(), Phase::Ready);
    assert_eq!(setup.cli().unwrap().path(), PathBuf::from("/opt/werbot"));
    assert_eq!(
        setup.view(),
        WerbotView {
            state: Phase::Ready,
            path: Some("/opt/werbot".into()),
            version: Some("werbot 1.1.1 (commit x)".into()),
            message: None,
        }
    );
}

#[test]
fn a_download_error_restores_every_previous_phase() {
    for phase in [Phase::Missing, Phase::Old, Phase::Error] {
        let mut setup = Setup::detecting();
        setup.set_detection(Err(error(phase)));
        assert!(setup.begin_download());

        assert!(!setup.finish_download(Err("download failed".into())));

        assert_eq!(setup.phase(), phase);
        assert_ne!(setup.phase(), Phase::Detecting);
        assert!(!setup.ready());
        assert_eq!(setup.view().message.as_deref(), Some("download failed"));
    }
}

#[test]
fn a_late_detection_during_download_is_ignored() {
    let mut setup = Setup::detecting();
    setup.set_detection(Err(DetectError::NotFound));
    assert!(setup.begin_download());

    setup.set_detection(Ok(detected()));
    assert_eq!(setup.phase(), Phase::Downloading);
    assert!(!setup.ready());
    assert!(setup.cli().is_none());

    setup.set_detection(Err(DetectError::NotFound));
    assert_eq!(setup.phase(), Phase::Downloading);

    assert!(setup.finish_download(Ok(detected())));
    assert!(setup.ready());
}

#[test]
fn finish_download_is_ignored_when_not_downloading() {
    let mut setup = Setup::detecting();
    assert!(!setup.finish_download(Ok(detected())));
    assert_eq!(setup.phase(), Phase::Detecting);
}

#[test]
fn phases_serialize_lowercase() {
    for (phase, text) in [
        (Phase::Detecting, "detecting"),
        (Phase::Missing, "missing"),
        (Phase::Old, "old"),
        (Phase::Error, "error"),
        (Phase::Downloading, "downloading"),
        (Phase::Ready, "ready"),
    ] {
        assert_eq!(
            serde_json::to_value(phase).unwrap(),
            serde_json::json!(text)
        );
    }
}
