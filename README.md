# werbot-tray

A tray app for macOS, Windows and Linux that wraps the `werbot` CLI, so you can reach the resources of every server you are logged in to without typing commands. It also serves a local MCP endpoint for AI agents through `werbot mcp`.

![The Servers page of the werbot main window in the light theme](docs/screenshots/servers-light.png)

## Features

- **All servers in one list:** resources of every logged-in server, with token and certificate expiry for each.
- **Quick actions:** `Tunnel` starts a local `connect` tunnel on a random port from 46100 to 46999 and turns into `Disconnect` while it runs, `Open` runs `werbot ssh` in a terminal, `Request` asks for access in a terminal. `site` resources also have an `Open` button that opens the server's Resources page in the browser; `kubernetes` resources have `kubectl login`, which runs `werbot kube login` in a terminal. Cloud consoles (`gcp_console`, `azure_portal`) show a toast that they open only in the web interface. The buttons shown depend on the resource.
- **Tunnels:** see the local address of every tunnel, copy it or stop the tunnel. HTTP and Kubernetes tunnels show the command to use (`curl` or `kubectl`) and `Copy` copies that command.
- **Sessions:** terminal sessions opened from this tray run with their resource, server, action and start time; the close button stops the session. `kubectl login` sessions are listed alongside `Open` and `Request`.
- **Organizations:** list the organizations of a server and switch the active organization from the tray.
- **History:** a local log of `Tunnel`, `Open`, `Request` and `Kubectl login` actions with a search toggle for the query plus action and status filters, and Clear; kept in `history.json` across restarts. Browser opens are not recorded.
- **Notifications:** access granted or ended, a new request to approve, an expired session, and a tunnel that closed on its own.
- **Approvals:** open a server's pending requests in the browser.
- **Tray panel (macOS and Windows):** servers and tunnels one click away, with a search field toggled from the header.
- **Server management:** sign in to werbot Cloud or a self-hosted server, optionally choose an organization at sign-in, list and switch organizations, re-login, log out and copy the server URL.
- **CLI setup:** detects an installed `werbot`, or downloads the latest release and verifies its SHA-256.
- **MCP mode:** serve a local Streamable HTTP MCP endpoint at `http://127.0.0.1:43188/mcp` from Settings, with one `werbot mcp` child per MCP client session.
- **Settings:** system, light or dark theme, terminal for `Open`, `Request` and `kubectl login`, poll interval, start at login, logging, lightweight mode, MCP mode and its port, and the local paths.
- **Logs:** a recent activity journal that you can copy or clear; the Logs item is hidden when logging is off in Settings.
- **Updates:** checks for a newer app release and downloads a checksum-verified installer.

## Screenshots

<p><img src="docs/screenshots/servers-dark.png" alt="Server list with resources and their actions, dark theme" width="80%"></p>

*Servers in the dark theme.*

<p><img src="docs/screenshots/tunnels.png" alt="Tunnels page listing active tunnels with local addresses and copy and stop buttons" width="80%"></p>

*Tunnels: local addresses, copy and stop.*

<p><img src="docs/screenshots/history.png" alt="History page listing past actions with resource, server, start and end times, statuses and a search toggle beside Clear" width="80%"></p>

*History: local action log with search and filters behind the toggle.*

<p><img src="docs/screenshots/logs.png" alt="Logs page with timestamped activity entries and Copy and Clear buttons" width="80%"></p>

*Logs: recent application activity.*

<p><img src="docs/screenshots/settings.png" alt="Settings page with theme, lightweight mode, behavior, MCP mode, terminal selection and local paths" width="80%"></p>

*Settings: appearance, behavior, MCP and local paths.*

<p><img src="docs/screenshots/mcp.png" alt="MCP mode in Settings with enabled switch, local endpoint URL, port, Running status and Claude client command" width="80%"></p>

*MCP mode: local endpoint, port, status and client command in Settings.*

<p><img src="docs/screenshots/login.png" alt="Add server dialog with a server URL field" width="80%"></p>

*Sign-in: add werbot Cloud or a self-hosted server.*

<p><img src="docs/screenshots/panel.png" alt="Tray panel with Servers and Tunnels tabs, a search toggle in the header, an expanded server resource list and Lightweight mode footer" width="360"></p>

*Tray panel: quick access from the menu bar or notification area.*

## Status

Early development. Build from source; the app requires `werbot` 1.3.0 or newer. It detects an existing CLI at startup and offers to download the latest release when none is found.

## Requirements

- **macOS:** no extra runtime; the app bundles WebKit through the system.
- **Windows 10/11:** the WebView2 Evergreen runtime. Windows 11 and current Windows 10 installs already include it; otherwise install it from <https://developer.microsoft.com/microsoft-edge/webview2/>.
- **Linux:** WebKitGTK 4.1 and GTK 3 (`libwebkit2gtk-4.1-0`, `libgtk-3-0` in the `.deb`). Source and AppImage builds also need OpenSSL: `libssl-dev` and `pkg-config` to build, `libssl3` to run (the `.deb` declares it). The tray icon uses StatusNotifierItem, so GNOME needs the AppIndicator/KStatusNotifierItem extension.

## Using the app

On startup, the app looks for `werbot`: the path from `config.json` when set, next to the tray executable, every directory on `PATH`, the usual platform install locations, and finally the app's own config directory. When no usable CLI is found, the main window opens on the setup screen. It shows whether the CLI is missing, too old or could not be started, together with the path it tried. `Download werbot` fetches the latest official release from GitHub, verifies its SHA-256 checksum and installs it in the app's config directory (`bin/`; the path is shown on the screen); `Open GitHub releases` opens the release page for a manual install; `Retry` runs detection again. The tray panel shows the same setup state and opens the window instead of downloading.

On macOS and Windows, click the tray icon to open the panel: it has `Servers` and `Tunnels` tabs. The search field starts hidden; the search icon in the header shows or hides it and gets a selected background while open. Press `/` to show and focus the search field, and hiding the search field clears the query. Click outside the panel or press Esc to close it; Esc first clears an active query. The bottom of the panel holds the `Lightweight mode` switch, `Open werbot` and `Quit`. There is no separate tray menu; every tray action lives in this panel.

In lightweight mode the main window closes, and the panel WebView is unloaded when the panel closes and created again on the next click; polling, tunnels and notifications keep running. Opening the main window turns lightweight mode off again. The `Lightweight mode` switch is also on the Settings page of the main window. The setting is stored in `config.json` and survives restarts.

On Linux, clicking the tray icon opens the main window directly; press Ctrl+Q to quit.

`Add server` opens a menu with two choices: `SaaS werbot` signs in to werbot Cloud (`https://werbot.net`) and opens the sign-in dialog with the cloud URL filled in, and `Custom server` opens the sign-in dialog with an empty server URL field for a self-hosted server. The sign-in form has an optional `Organization` field; when set, the app passes it to `werbot login --org <id>`. The app runs `werbot login` in the background using the detected CLI, opens the browser for authorization and waits in the dialog until the profile and SSH certificate are saved. Cancel stops the process; if the browser does not open, the dialog offers the sign-in link. Re-login uses the same dialog, and `Try again` after an error keeps the entered values.

The server menu also has `Organizations…`. It opens a dialog that loads the server's organizations (`werbot org list`) and shows each organization with its role and a `Current` mark on the active one. `Switch` starts a sign-in to that organization through the browser (`werbot org switch <id>`) and shows a toast when the switch succeeds. When the account can only view the list, the dialog shows a note and disables `Switch`; the current organization is disabled as well.

The `Sessions` page sits between `Servers` and `Tunnels` in the sidebar. It lists terminal sessions started from this tray run with `Open`, `Request` or `kubectl login`, showing the resource, server, action and start time; the close button stops the session. `kubectl login` runs `werbot kube login <cluster>` in the terminal. Terminals opened outside the tray are not tracked.

The `History` page follows `Tunnels` in the sidebar. It lists every `Tunnel`, `Open`, `Request` and `Kubectl login` action started from the tray with the resource, server, action, start and end time, and status. The search box and the action and status filters start hidden; the search icon next to `Clear` shows or hides them, and closing them resets the query and filters. Search matches the server, resource, action or status, and the action and status filters can be combined. `Clear` removes every entry. Quitting the app stops active tunnels and records active tunnels and sessions as stopped; terminal sessions keep running.

For `site` resources, `Open` opens the server's Resources page in the browser and is not recorded in history. For cloud consoles (`gcp_console`, `azure_portal`), `Open` shows a toast that cloud consoles open only in the web interface; it does not open a browser and is not recorded. `Tunnels` shows the local URL for HTTP tunnels and the local address for Kubernetes tunnels, together with the `curl` or `kubectl` command from `werbot`; `Copy` copies the command when present and the address otherwise.

The terminal for new `Open`, `Request` and `kubectl login` sessions is chosen in Settings under `Terminal` from the installed terminals. On macOS the default is Terminal.app; `iTerm2` is listed when installed; `kitty`, `Alacritty` and `WezTerm` are detected in `PATH` or the usual app folders; `Ghostty` is listed when installed; and any other installed app that provides an AppleScript `do script` command (for example Otty) is detected automatically. On Windows the default uses the first detected of `wt.exe`, `alacritty.exe`, `wezterm.exe` and `mintty.exe`, falling back to `cmd.exe`; the same terminals are listed in the picker when found in `PATH` or common install folders. On Linux the default uses `$TERMINAL` when set and otherwise the first installed terminal; the list covers `x-terminal-emulator`, GNOME Terminal, Konsole, XTerm, `kitty`, `Alacritty`, `WezTerm`, `foot`, `Ghostty`, Xfce Terminal and Terminator. A manual prefix in `config.json` that matches no installed terminal appears as `Custom`. Running sessions keep the terminal they started with.

The `MCP mode` switch in Settings starts a local Streamable HTTP MCP endpoint at `http://127.0.0.1:43188/mcp`. The port is editable from 1024 to 65535; the section shows the endpoint URL with a copy button, the status (`Off`, `Running` or the bind error), and a ready-to-copy `claude mcp add` command for the current URL. The server binds only to `127.0.0.1` and rejects a non-loopback `Origin` header. Each MCP client session gets its own `werbot mcp` child process, so each client has its own agent run and agent name from its client name, using the CLI's current profile. MCP mode keeps serving while the main window is hidden and in lightweight mode, and stops when the switch is turned off, the port changes or the app quits. For Claude Code, add the endpoint with `claude mcp add --transport http werbot http://127.0.0.1:43188/mcp`. The endpoint supports only `POST` and `DELETE`: `GET` and SSE streams are not supported, and responses are JSON.

Closing the main window hides it to the tray. Quit from the panel footer, with Cmd+Q on macOS, Ctrl+Q on Windows and Linux, or from the macOS app menu. Quitting stops every tunnel; terminal sessions stay open.

## Updates

On startup, the app checks the latest public release of `werbot/werbot-app` once and shows the result in Settings under Updates; **Check for updates** repeats the check on demand. When a newer stable version exists, **Download update** fetches the matching installer, verifies its SHA-256 against the release's `checksums.txt`, and hands it to the platform: Finder on macOS, `msiexec` on Windows, the package handler for a `.deb`, or the download folder for an AppImage. The app never replaces itself silently; the installer or the user finishes the update.

Every release publishes these assets:

- `werbot-tray_<version>_macos_universal.zip`
- `werbot-tray_<version>_windows_x64.msi`
- `werbot-tray_<version>_linux_amd64.deb`
- `werbot-tray_<version>_linux_amd64.AppImage`
- `checksums.txt` — SHA-256 of the four assets in `sha256sum` format

The AppImage file name uses `amd64`; the image itself still targets `x86_64`.

## History

The `History` page records every finished `Tunnel`, `Open`, `Request` and `Kubectl login` action from the tray. Browser opens (site pages and the approvals page) and cloud console toasts are not recorded.

- `completed`: a terminal session ended on its own.
- `stopped`: the session or tunnel was stopped, or the app quit while it was active.
- `error`: the launch failed, or a tunnel closed unexpectedly.

History is stored locally in `history.json` next to `config.json` in the config directory. It keeps the latest 500 entries, newest first, and survives restarts. History is independent of the `Logging` setting: turning logging off does not stop recording history.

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
  "mcp_enabled": false,
  "mcp_port": 43188
}
```

- `werbot_path`: optional absolute path to the `werbot` binary. When set, it is tried first. When unset, the app detects the CLI in this order: next to the tray executable, every `PATH` directory, the usual platform install locations, and the app's config directory. Downloading the CLI records its path here.
- `terminal`: terminal command prefix for `Open`, `Request` and `kubectl login`; change it in Settings under `Terminal`. Existing values stay compatible: `["iterm2"]`, `["mac:<bundle-id>"]` (for example `["mac:io.appmakes.otty"]`), and custom command prefixes. Defaults: Terminal.app on macOS; the first detected of `wt.exe`, `alacritty.exe`, `wezterm.exe` and `mintty.exe`, falling back to `cmd.exe`, on Windows; `$TERMINAL` when set and otherwise the first installed terminal on Linux (`x-terminal-emulator`, GNOME Terminal, Konsole, XTerm, kitty, Alacritty, WezTerm, foot, Ghostty, Xfce Terminal or Terminator). A manual prefix that matches no installed terminal is kept as `Custom` in Settings.
- `poll_seconds`: polling interval in seconds, from 10 to 3600. Defaults to 60.
- `theme`: `system`, `light` or `dark`. Defaults to `system`.
- `lightweight`: closes the main window and drops the tray panel WebView when the panel closes; polling continues. Opening the main window disables it. Toggle it from the panel or Settings. Defaults to `false`.
- `logging`: records new journal entries to the file and the Logs page. Defaults to `true`.
- `mcp_enabled`: starts the local MCP HTTP endpoint on `127.0.0.1:<mcp_port>/mcp`. Toggle it in Settings. Defaults to `false`.
- `mcp_port`: port for the MCP endpoint, from 1024 to 65535. Defaults to `43188`.

Older config files may still contain `default_server`; it is ignored and dropped on the next save.

Theme, terminal, poll interval, autostart, logging, lightweight mode, MCP mode and its port can also be changed in the main window Settings page. Changes to theme, autostart, logging, lightweight mode, MCP mode and terminal apply immediately (terminal changes affect new sessions only); the poll interval and MCP port apply when saved. The server is chosen in the Add server menu each time a server is added.

## Build

```sh
cargo build --release
cargo test
```

The binary is `target/release/werbot-tray`. Debug builds accept `werbot dev`; release builds require a numbered version of 1.3.0 or newer.

## Packaging

Each package ships only the tray binary; `werbot` is detected or downloaded by the app at runtime.

- macOS: `bash packaging/macos/bundle.sh <version>` builds a universal `.app` from the two Rust targets. `APPLE_*` variables enable signing and notarization.
- Windows: copy `packaging/windows/main.wxs` and `packaging/windows/werbot-tray.ico` to `wix/`, then run `cargo wix`. The MSVC build links `WebView2LoaderStatic` and does not ship `WebView2Loader.dll`.
- Linux: run `cargo build --release`, then `cargo deb` and `bash packaging/linux/appimage.sh <version>`. Both need the OpenSSL development files.

The release workflow sets the `Cargo.toml` version from the tag on every platform, builds the `.app` zip, `.msi`, `.deb` and `.AppImage`, renames them to the asset names above, and uploads them plus `checksums.txt` to the GitHub release. `packaging/release-notes.sh <tag>` writes the release description: install and checksum instructions, and the commits since the previous tag.
