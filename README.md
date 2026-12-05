# werbot-tray

A tray app for macOS, Windows and Linux that wraps the `werbot` CLI: it lists the resources of every logged-in server, shows notifications about access changes and pending approvals, and opens resources in a terminal or as `connect` tunnels.

## Status

Early development. Build from source; the app requires `werbot` 1.1.1 or newer.

## Requirements

- **macOS:** no extra runtime; the app bundles WebKit through the system.
- **Windows 10/11:** the WebView2 Evergreen runtime. Windows 11 and current Windows 10 installs already include it; otherwise install it from <https://developer.microsoft.com/microsoft-edge/webview2/>.
- **Linux:** WebKitGTK 4.1 and GTK 3 (`libwebkit2gtk-4.1-0`, `libgtk-3-0` in the `.deb`). The tray icon uses StatusNotifierItem, so GNOME needs the AppIndicator/KStatusNotifierItem extension.

## Using the app

On macOS and Windows, click the tray icon to open the panel: it lists every server with its resources, pending access requests and open tunnels, and has a search field. Click outside the panel or press Esc to close it. The footer holds the `Lightweight mode` switch, `Open Werbot` and `Quit`. There is no separate tray menu; every tray action lives in this panel.

In lightweight mode the main window closes, and the panel WebView is unloaded when the panel closes and created again on the next click; polling, tunnels and notifications keep running. Opening the main window turns lightweight mode off again. The `Lightweight mode` switch is also on the Settings page of the main window. The setting is stored in `config.json` and survives restarts.

On Linux, clicking the tray icon opens the main window directly; press Ctrl+Q to quit.

The main window has four pages:

- **Servers:** the same server list as the panel, plus re-login, log out, copy server URL and add-server actions.
- **Tunnels:** every `connect` tunnel with its local address, copy and stop actions.
- **Logs:** the recent application journal with Copy and Clear actions.
- **Settings:** theme, poll interval, autostart, logging, lightweight mode, the default server, and the paths to the `werbot` binary, `config.json` and the log file.

Adding a server opens a sign-in dialog instead of a terminal. The dialog offers Werbot Cloud (`https://werbot.net`) on first use and pre-fills the last successful server afterwards; replace the URL with your own self-hosted server to use it instead. The app runs the bundled `werbot login` in the background, opens the browser for authorization and waits in the dialog until the profile and SSH certificate are saved. Cancel stops the process; if the browser does not open, the dialog offers the sign-in link. Re-login uses the same dialog. The terminal is only used for `Open` and `Request`.

Closing the main window hides it to the tray. Quit from the panel footer, with Cmd+Q on macOS, Ctrl+Q on Windows and Linux, or from the macOS app menu. Quitting stops every tunnel.

## Logs

The app records startup, polling, tunnels, authentication and errors in a rotating journal. The current file is capped at 512 KiB with one `.1` backup:

- macOS: `~/Library/Logs/werbot-tray.log`
- Linux: `$XDG_STATE_HOME/werbot-tray/werbot-tray.log` (fallback `~/.local/state/...`)
- Windows: `%LOCALAPPDATA%\werbot-tray\logs\werbot-tray.log`

The Logs page keeps the latest 500 entries of the session. The journal never contains tokens or access URLs. If the file cannot be opened, the app still runs and keeps entries in memory. Disable `Logging` in Settings to stop recording new entries; existing entries stay visible until cleared.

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
  "theme": "system",
  "lightweight": false,
  "logging": true,
  "default_server": "https://werbot.net"
}
```

- `werbot_path`: absolute path to the `werbot` binary. Defaults to `werbot` next to the tray executable.
- `terminal`: terminal command prefix used on Linux and as a fallback on macOS. Defaults to `$TERMINAL` or the first installed terminal from a known list.
- `poll_seconds`: polling interval in seconds, from 10 to 3600. Defaults to 60.
- `theme`: `system`, `light` or `dark`. Defaults to `system`.
- `lightweight`: closes the main window and drops the tray panel WebView when the panel closes; polling continues. Opening the main window disables it. Toggle it from the panel or Settings. Defaults to `false`.
- `logging`: records new journal entries to the file and the Logs page. Defaults to `true`.
- `default_server`: server URL pre-filled in the sign-in dialog. Defaults to `https://werbot.net`. The app updates it after every successful sign-in. It must be an `http(s)` URL without a path or query; invalid values are rejected at startup. Settings has `Use Werbot Cloud` to reset it.

Theme, poll interval, autostart, logging and lightweight mode can also be changed in the main window Settings page. Changes to theme, autostart, logging and lightweight mode apply immediately; the poll interval applies when saved. The default server is changed by signing in and reset from Settings.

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
