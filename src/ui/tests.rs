use super::main_window::center;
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
fn support_matches_platform() {
    assert_eq!(
        panel_supported(),
        cfg!(any(target_os = "macos", target_os = "windows"))
    );
}

#[test]
fn centers_window_on_monitor() {
    assert_eq!(center((0, 0), (1512, 982), (1000, 712)), (256, 135));
}

#[test]
fn center_clamps_oversized_window() {
    assert_eq!(center((0, 0), (800, 600), (1000, 712)), (0, 0));
}

#[test]
fn center_handles_negative_origin() {
    assert_eq!(center((-1920, 0), (1920, 1080), (1000, 712)), (-1460, 184));
}
