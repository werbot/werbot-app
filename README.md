# werbot-tray

A tray app for macOS, Windows and Linux that wraps the `werbot` CLI: it lists the resources of every logged-in server, shows notifications about access changes and pending approvals, and opens resources in a terminal or as `connect` tunnels.

## Status

Early development. Build from source; the app requires `werbot` 1.2.0 or newer.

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
  "poll_seconds": 60
}
```

- `werbot_path`: absolute path to the `werbot` binary. Defaults to `werbot` next to the tray executable.
- `terminal`: terminal command prefix used on Linux and as a fallback on macOS. Defaults to `$TERMINAL` or the first installed terminal from a known list.
- `poll_seconds`: polling interval in seconds, at least 10. Defaults to 60.

## Build

```sh
cargo build --release
cargo test
```

The binary is `target/release/werbot-tray`. Debug builds accept `werbot dev`; release builds require a numbered version of 1.2.0 or newer.

## Packaging

Each package bundles the matching `werbot` CLI next to the tray binary. The pinned CLI version is `WERBOT_VERSION` in `.github/workflows/release.yml`.

- macOS: `bash packaging/macos/bundle.sh <version>` builds a universal `.app`. Set `WERBOT_ARM64` and `WERBOT_X86_64` to the arm64 and amd64 `werbot` binaries. `APPLE_*` variables enable signing and notarization.
- Windows: place `werbot.exe` in the repository root, copy `packaging/windows/main.wxs` to `wix/main.wxs`, then run `cargo wix`.
- Linux: place `werbot` in the repository root, then run `cargo deb` and `bash packaging/linux/appimage.sh <version>`.

The release workflow downloads the `werbot` archives and uploads the `.app` zip, `.msi`, `.deb` and `.AppImage` to the GitHub release.
