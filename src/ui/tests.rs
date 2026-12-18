use super::main_window::{HEIGHT, MIN_HEIGHT, MIN_WIDTH, WIDTH, center};
use super::*;

#[test]
fn visible_panel_hides() {
    assert_eq!(tray_action(true, None, Instant::now()), TrayAction::Hide);
}

#[test]
fn recent_hide_is_ignored() {
    let now = Instant::now();
    let last = now - Duration::from_millis(100);
    assert_eq!(tray_action(false, Some(last), now), TrayAction::Ignore);
}

#[test]
fn old_hide_shows() {
    let now = Instant::now();
    let last = now - Duration::from_millis(300);
    assert_eq!(tray_action(false, Some(last), now), TrayAction::Show);
}

#[test]
fn setup_opens_main_only_when_not_ready_and_hidden() {
    assert!(setup_opens_main(false, false));
    assert!(!setup_opens_main(false, true));
    assert!(!setup_opens_main(true, false));
    assert!(!setup_opens_main(true, true));
}

#[test]
fn support_matches_platform() {
    assert_eq!(
        panel_supported(),
        cfg!(any(target_os = "macos", target_os = "windows"))
    );
}

#[test]
fn centers_window_on_monitor() {
    assert_eq!(center((0, 0), (1512, 982), (1180, 812)), (166, 85));
}

#[test]
fn center_clamps_oversized_window() {
    assert_eq!(center((0, 0), (800, 600), (1180, 812)), (0, 0));
}

#[test]
fn center_handles_negative_origin() {
    assert_eq!(center((-1920, 0), (1920, 1080), (1180, 812)), (-1550, 134));
}

#[test]
fn main_window_uses_the_redesigned_size() {
    assert_eq!(WIDTH, 1180.0);
    assert_eq!(HEIGHT, 780.0);
    assert_eq!(MIN_WIDTH, 900.0);
    assert_eq!(MIN_HEIGHT, 620.0);
}

#[test]
fn hidden_views_are_not_rendered() {
    assert_eq!(render_targets(true, false, true, false), (false, false));
    assert_eq!(render_targets(false, false, false, false), (false, false));
}

#[test]
fn visible_views_are_rendered() {
    assert_eq!(render_targets(true, true, false, false), (true, false));
    assert_eq!(render_targets(false, false, true, true), (false, true));
    assert_eq!(render_targets(true, true, true, true), (true, true));
}
