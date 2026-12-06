use std::path::PathBuf;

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
