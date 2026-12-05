use super::*;

fn icon(x: f64, y: f64) -> Area {
    Area {
        x,
        y,
        width: 24.0,
        height: 24.0,
    }
}

fn monitor(width: f64, height: f64) -> Area {
    Area {
        x: 0.0,
        y: 0.0,
        width,
        height,
    }
}

#[test]
fn places_below_the_icon_aligned_right() {
    assert_eq!(
        place(icon(800.0, 10.0), monitor(1440.0, 900.0), 1.0, 400.0),
        (444, 42)
    );
}

#[test]
fn flips_above_near_the_bottom() {
    assert_eq!(
        place(icon(800.0, 850.0), monitor(1440.0, 900.0), 1.0, 400.0),
        (444, 442)
    );
}

#[test]
fn clamps_to_the_right_edge() {
    assert_eq!(
        place(icon(1430.0, 10.0), monitor(1440.0, 900.0), 1.0, 400.0),
        (1052, 42)
    );
}

#[test]
fn keeps_secondary_monitor_origin() {
    let area = Area {
        x: -1920.0,
        y: 0.0,
        width: 1920.0,
        height: 1080.0,
    };
    assert_eq!(place(icon(-100.0, 500.0), area, 1.0, 400.0), (-456, 532));
}

#[test]
fn scales_physical_geometry() {
    assert_eq!(
        place(icon(2000.0, 500.0), monitor(2880.0, 2160.0), 2.0, 300.0),
        (1264, 540)
    );
}

#[test]
fn clamps_height() {
    assert_eq!(clamp_height(179), 180);
    assert_eq!(clamp_height(180), 180);
    assert_eq!(clamp_height(620), 620);
    assert_eq!(clamp_height(621), 620);
}
