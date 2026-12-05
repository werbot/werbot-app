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
    fn tray_asset_is_square_rgba() {
        let (rgba, width, height) = decode(TRAY);
        assert_eq!((width, height), (48, 48));
        assert_eq!(rgba.len(), 48 * 48 * 4);
        let center = pixel(&rgba, width, width / 2, height / 2);
        assert_eq!(center[3], 255);
        #[cfg(target_os = "macos")]
        assert_eq!(&center[..3], &[0, 0, 0]);
        #[cfg(not(target_os = "macos"))]
        assert_eq!(&center[..3], &[246, 201, 12]);
    }

    #[test]
    fn window_icon_builds() {
        assert!(window().is_some());
    }
}
