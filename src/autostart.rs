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

#[cfg(any(target_os = "linux", test))]
fn desktop_exec(path: &Path) -> String {
    // The desktop entry string unescape runs before Exec quoting, so every
    // reserved character needs two backslashes in the file and `%` needs `%%`.
    let quoted = path
        .to_string_lossy()
        .replace('\\', r"\\\\")
        .replace('"', r#"\\""#)
        .replace('`', r"\\`")
        .replace('$', r"\\$")
        .replace('%', "%%");
    format!("\"{quoted}\"")
}

pub fn launcher(exe: &Path) -> Result<AutoLaunch, String> {
    #[cfg(target_os = "linux")]
    let appimage = std::env::var_os("APPIMAGE");
    #[cfg(target_os = "linux")]
    let path = launch_path(appimage.as_deref(), exe);
    #[cfg(not(target_os = "linux"))]
    let path = launch_path(None, exe);
    #[cfg(target_os = "linux")]
    let app_path = desktop_exec(&path);
    #[cfg(not(target_os = "linux"))]
    let app_path = path.to_string_lossy().into_owned();
    AutoLaunchBuilder::new()
        .set_app_name("werbot-tray")
        .set_app_path(&app_path)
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

    #[test]
    fn exec_quotes_the_path() {
        assert_eq!(
            desktop_exec(Path::new("/tmp/my app/werbot-tray.AppImage")),
            "\"/tmp/my app/werbot-tray.AppImage\""
        );
        assert_eq!(
            desktop_exec(Path::new("/tmp/a\"b$c%d\\e")),
            r#""/tmp/a\\"b\\$c%%d\\\\e""#
        );
        assert_eq!(desktop_exec(Path::new("/tmp/a`b")), r#""/tmp/a\\`b""#);
    }
}
