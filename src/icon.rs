const APP_ICON: &[u8] = include_bytes!("../packaging/icons/app-256.png");
#[cfg(target_os = "macos")]
const TRAY: &[u8] = include_bytes!("../packaging/icons/tray-mono.png");
#[cfg(not(target_os = "macos"))]
const TRAY: &[u8] = include_bytes!("../packaging/icons/tray.png");

fn decode(bytes: &[u8]) -> (Vec<u8>, u32, u32) {
    let mut reader = png::Decoder::new(std::io::Cursor::new(bytes))
        .read_info()
        .expect("icon header");
    let size = reader.output_buffer_size().expect("icon size");
    let mut rgba = vec![0; size];
    let info = reader.next_frame(&mut rgba).expect("icon frame");
    assert_eq!(info.color_type, png::ColorType::Rgba, "icon must be RGBA");
    assert_eq!(info.bit_depth, png::BitDepth::Eight, "icon must be 8-bit");
    rgba.truncate(info.buffer_size());
    (rgba, info.width, info.height)
}

pub fn tray() -> tray_icon::Icon {
    let (rgba, width, height) = decode(TRAY);
    tray_icon::Icon::from_rgba(rgba, width, height).expect("tray icon")
}

pub fn window() -> Option<tao::window::Icon> {
    let (rgba, width, height) = decode(APP_ICON);
    tao::window::Icon::from_rgba(rgba, width, height).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(rgba: &[u8], width: u32, x: u32, y: u32) -> [u8; 4] {
        let offset = ((y * width + x) * 4) as usize;
        rgba[offset..offset + 4].try_into().expect("pixel")
    }

    #[test]
    fn tray_asset_has_the_retina_size() {
        let (rgba, width, height) = decode(TRAY);
        assert_eq!((width, height), (44, 44));
        assert_eq!(rgba.len(), (width * height * 4) as usize);
        let center = pixel(&rgba, width, width / 2, height / 2);
        assert_eq!(center[3], 255);
        #[cfg(target_os = "macos")]
        assert_eq!(&center[..3], &[0, 0, 0]);
        #[cfg(not(target_os = "macos"))]
        assert_eq!(&center[..3], &[246, 201, 12]);
    }

    #[test]
    fn tray_asset_has_no_antialiasing() {
        let (rgba, _, _) = decode(TRAY);
        for (index, px) in rgba.as_chunks::<4>().0.iter().enumerate() {
            assert!(
                matches!(px[3], 0 | 255),
                "pixel {index} has alpha {}",
                px[3]
            );
        }
    }

    #[test]
    fn tray_asset_keeps_a_crisp_gap() {
        const GAP: u32 = 2;

        let (rgba, width, height) = decode(TRAY);
        let filled = |y: u32| (0..width).any(|x| pixel(&rgba, width, x, y)[3] != 0);
        let first = (0..height).find(|&y| filled(y)).expect("top of the mark");
        let last = (0..height)
            .rev()
            .find(|&y| filled(y))
            .expect("bottom of the mark");
        let mut gaps = Vec::new();
        let mut run = 0;
        for y in first..=last {
            if filled(y) {
                if run > 0 {
                    gaps.push(run);
                    run = 0;
                }
            } else {
                run += 1;
            }
        }
        assert_eq!(gaps, vec![GAP], "the mark must keep one crisp break");
    }

    #[test]
    fn tray_assets_share_one_pixel_mask() {
        let (mono, mono_width, mono_height) =
            decode(include_bytes!("../packaging/icons/tray-mono.png"));
        let (color, color_width, color_height) =
            decode(include_bytes!("../packaging/icons/tray.png"));
        assert_eq!(
            (mono_width, mono_height),
            (color_width, color_height),
            "the two tray assets must use the same canvas"
        );
        assert_eq!((mono_width, mono_height), (44, 44));
        for (index, (mono_pixel, color_pixel)) in mono
            .as_chunks::<4>()
            .0
            .iter()
            .zip(color.as_chunks::<4>().0)
            .enumerate()
        {
            assert_eq!(
                mono_pixel[3], color_pixel[3],
                "pixel {index} differs between the tray assets"
            );
        }
    }

    #[test]
    fn tray_assets_keep_the_lower_strokes_apart() {
        const ASSETS: [(&str, &[u8]); 2] = [
            (
                "tray-mono.png",
                include_bytes!("../packaging/icons/tray-mono.png"),
            ),
            ("tray.png", include_bytes!("../packaging/icons/tray.png")),
        ];

        for (name, bytes) in ASSETS {
            let (rgba, width, height) = decode(bytes);
            let filled = |x: u32, y: u32| pixel(&rgba, width, x, y)[3] != 0;
            let mut seen = vec![false; (width * height) as usize];
            let mut components = 0;
            for y in 0..height {
                for x in 0..width {
                    if !filled(x, y) || seen[(y * width + x) as usize] {
                        continue;
                    }
                    components += 1;
                    seen[(y * width + x) as usize] = true;
                    let mut stack = vec![(x, y)];
                    while let Some((cx, cy)) = stack.pop() {
                        for (nx, ny) in [
                            (cx.wrapping_sub(1), cy),
                            (cx + 1, cy),
                            (cx, cy.wrapping_sub(1)),
                            (cx, cy + 1),
                        ] {
                            if nx >= width || ny >= height {
                                continue;
                            }
                            let index = (ny * width + nx) as usize;
                            if !seen[index] && filled(nx, ny) {
                                seen[index] = true;
                                stack.push((nx, ny));
                            }
                        }
                    }
                }
            }
            assert_eq!(
                components, 4,
                "{name}: the bar and the three lower strokes must stay apart"
            );

            for y in 0..height {
                let mut runs = Vec::new();
                let mut start = None;
                for x in 0..width {
                    match (filled(x, y), start) {
                        (true, None) => start = Some(x),
                        (false, Some(first)) => {
                            runs.push((first, x - 1));
                            start = None;
                        }
                        _ => {}
                    }
                }
                if let Some(first) = start {
                    runs.push((first, width - 1));
                }
                for pair in runs.windows(2) {
                    let gap = pair[1].0 - pair[0].1 - 1;
                    assert!(gap >= 2, "{name}: row {y} has a {gap}px break");
                }
            }
        }
    }

    #[test]
    fn app_icon_is_a_tiled_mark() {
        const ICON: &[u8] = include_bytes!("../packaging/icons/app-256.png");
        let (rgba, width, height) = decode(ICON);
        assert_eq!((width, height), (256, 256));
        assert_eq!(pixel(&rgba, width, 2, 2)[3], 0, "corners stay transparent");
        let centre = pixel(&rgba, width, width / 2, height / 2);
        assert_eq!(centre[3], 255, "the tile is opaque");
        assert!(centre[0] < 60 && centre[1] < 60, "the mark is graphite");
        let tile = pixel(&rgba, width, 30, 128);
        assert_eq!(tile[3], 255, "the tile fills the margin");
        assert!(tile[0] > 220 && tile[2] < 90, "the tile is gold");
    }

    #[test]
    fn app_icon_mark_is_large_and_keeps_the_stripes_apart() {
        const ICON: &[u8] = include_bytes!("../packaging/icons/app-256.png");
        let (rgba, width, height) = decode(ICON);
        let dark = |x: u32, y: u32| {
            let px = pixel(&rgba, width, x, y);
            px[3] == 255 && px[0] < 60 && px[1] < 60
        };
        let mut min_x = width;
        let mut max_x = 0;
        for y in 0..height {
            for x in 0..width {
                if dark(x, y) {
                    min_x = min_x.min(x);
                    max_x = max_x.max(x);
                }
            }
        }
        let mark = max_x - min_x + 1;
        let tile = width * 824 / 1024;
        assert!(
            mark * 100 >= tile * 85,
            "the mark spans {mark}px of the {tile}px tile"
        );

        let mut runs: Vec<(bool, u32, u32)> = Vec::new();
        let mut state = dark(width / 2, 0);
        let mut start = 0;
        for y in 1..height {
            let next = dark(width / 2, y);
            if next != state {
                runs.push((state, start, y - 1));
                state = next;
                start = y;
            }
        }
        runs.push((state, start, height - 1));
        assert!(
            runs.windows(3)
                .any(|pair| pair[0].0 && !pair[1].0 && pair[2].0 && pair[1].2 - pair[1].1 >= 3),
            "the gold stripe between the bar and the W must survive downscaling"
        );
    }

    #[test]
    fn window_icon_builds() {
        assert!(window().is_some());
    }
}
