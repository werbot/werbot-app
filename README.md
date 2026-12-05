# werbot-tray

A tray app for macOS, Windows and Linux that wraps the `werbot` CLI: it lists the resources of every logged-in server, shows notifications about access changes and pending approvals, and opens resources in a terminal or as `connect` tunnels.

## Status

Early development. Build from source; the app requires `werbot` 1.1.1 or newer.

## Requirements

- **macOS:** no extra runtime; the app bundles WebKit through the system.
- **Windows 10/11:** the WebView2 Evergreen runtime. Windows 11 and current Windows 10 installs already include it; otherwise install it from <https://developer.microsoft.com/microsoft-edge/webview2/>.
- **Linux:** WebKitGTK 4.1 and GTK 3 (`libwebkit2gtk-4.1-0`, `libgtk-3-0` in the `.deb`). The tray icon uses StatusNotifierItem, so GNOME needs the AppIndicator/KStatusNotifierItem extension.

## Using the app

On macOS and Windows, click the tray icon to open the panel: it lists every server with its resources, pending access requests and open tunnels, and has a search field. Click outside the panel or press Esc to close it. The footer opens the main window or quits the app.

On Linux, clicking the tray icon opens the main window directly; quit from the main window sidebar.

The main window has three pages:

- **Servers:** the same server list as the panel, plus re-login, log out, copy server URL and add-server actions.
- **Tunnels:** every `connect` tunnel with its local address, copy and stop actions.
- **Settings:** theme, poll interval, autostart, and the paths to the `werbot` binary and `config.json`.

Closing the main window hides it to the tray. On macOS, Quit is also available in the app menu and with Cmd+Q. Quitting stops every tunnel.

## Configuration

The app reads `config.json` from the `werbot-tray` directory in the platform config directory:

- macOS: `~/Library/Application Support/werbot-tray/config.json`
- Linux: `~/.config/werbot-tray/config.json`
- Windows: `%APPDATA%\werbot-tray\config.json`

All fields are optional:

```json
{
  "werbot_path": "/opt/werbot/bin/werbot",
  "terminal": ["alacritty", "-e"],
  "poll_seconds": 60,
  "theme": "system"
}
```

- `werbot_path`: absolute path to the `werbot` binary. Defaults to `werbot` next to the tray executable.
- `terminal`: terminal command prefix used on Linux and as a fallback on macOS. Defaults to `$TERMINAL` or the first installed terminal from a known list.
- `poll_seconds`: polling interval in seconds, from 10 to 3600. Defaults to 60.
- `theme`: `system`, `light` or `dark`. Defaults to `system`.

Theme, poll interval and autostart can also be changed in the main window Settings page. Changes to theme and autostart apply immediately; the poll interval applies when saved.

## Build

```sh
cargo build --release
cargo test
```

The binary is `target/release/werbot-tray`. Debug builds accept `werbot dev`; release builds require a numbered version of 1.1.1 or newer.

## Packaging

Each package bundles the matching `werbot` CLI next to the tray binary. The pinned CLI version is `WERBOT_VERSION` in `.github/workflows/release.yml`.

- macOS: `bash packaging/macos/bundle.sh <version>` builds a universal `.app`. Set `WERBOT_ARM64` and `WERBOT_X86_64` to the arm64 and amd64 `werbot` binaries. `APPLE_*` variables enable signing and notarization.
- Windows: place `werbot.exe` in the repository root, copy `packaging/windows/main.wxs` to `wix/main.wxs`, then run `cargo wix`. The MSVC build links `WebView2LoaderStatic` and does not ship `WebView2Loader.dll`.
- Linux: place `werbot` in the repository root, then run `cargo deb` and `bash packaging/linux/appimage.sh <version>`.

The release workflow downloads the `werbot` archives and uploads the `.app` zip, `.msi`, `.deb` and `.AppImage` to the GitHub release.
