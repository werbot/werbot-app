use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use auto_launch::{
    AutoLaunch, AutoLaunchBuilder, LinuxLaunchMode, MacOSLaunchMode, WindowsEnableMode,
};

fn launch_path(appimage: Option<&OsStr>, exe: &Path) -> PathBuf {
    match appimage {
        Some(path) if !path.is_empty() => PathBuf::from(path),
        _ => exe.to_path_buf(),
    }
}

pub fn launcher(exe: &Path) -> Result<AutoLaunch, String> {
    #[cfg(target_os = "linux")]
    let appimage = std::env::var_os("APPIMAGE");
    #[cfg(not(target_os = "linux"))]
    let appimage = None;
    let path = launch_path(appimage, exe);
    AutoLaunchBuilder::new()
        .set_app_name("werbot-tray")
        .set_app_path(&path.to_string_lossy())
        .set_macos_launch_mode(MacOSLaunchMode::LaunchAgent)
        .set_windows_enable_mode(WindowsEnableMode::CurrentUser)
        .set_linux_launch_mode(LinuxLaunchMode::XdgAutostart)
        .build()
        .map_err(|err| err.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appimage_path_wins() {
        assert_eq!(
            launch_path(
                Some(OsStr::new("/tmp/werbot-tray.AppImage")),
                Path::new("/tmp/.mount/werbot-tray"),
            ),
            PathBuf::from("/tmp/werbot-tray.AppImage")
        );
    }

    #[test]
    fn exe_is_default() {
        assert_eq!(
            launch_path(None, Path::new("/opt/werbot-tray")),
            PathBuf::from("/opt/werbot-tray")
        );
        assert_eq!(
            launch_path(Some(OsStr::new("")), Path::new("/opt/werbot-tray")),
            PathBuf::from("/opt/werbot-tray")
        );
    }
}
