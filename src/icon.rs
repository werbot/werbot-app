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
        #[cfg(target_os = "macos")]
        assert_eq!((width, height), (84, 44));
        #[cfg(not(target_os = "macos"))]
        assert_eq!((width, height), (48, 48));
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
        #[cfg(target_os = "macos")]
        const GAP: u32 = 4;
        #[cfg(not(target_os = "macos"))]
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
    fn window_icon_builds() {
        assert!(window().is_some());
    }
}
