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
