#!/usr/bin/env bash
set -euo pipefail

version=${1:?usage: bundle.sh <version>}
root=$(cd "$(dirname "$0")/../.." && pwd)
app="$root/werbot-tray.app"
zip="$root/werbot-tray_${version}_macos_universal.zip"

cd "$root"
cargo build --release --target aarch64-apple-darwin
cargo build --release --target x86_64-apple-darwin

rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
sed "s/__VERSION__/$version/g" packaging/macos/Info.plist > "$app/Contents/Info.plist"
cp packaging/macos/werbot-tray.icns "$app/Contents/Resources/werbot-tray.icns"

lipo -create \
    target/aarch64-apple-darwin/release/werbot-tray \
    target/x86_64-apple-darwin/release/werbot-tray \
    -output "$app/Contents/MacOS/werbot-tray"

if [[ -n ${WERBOT_ARM64:-} && -n ${WERBOT_X86_64:-} ]]; then
    lipo -create "$WERBOT_ARM64" "$WERBOT_X86_64" -output "$app/Contents/MacOS/werbot"
elif [[ -n ${WERBOT_BIN:-} ]]; then
    cp "$WERBOT_BIN" "$app/Contents/MacOS/werbot"
else
    echo "set WERBOT_ARM64 and WERBOT_X86_64 (or WERBOT_BIN) to the werbot binaries" >&2
    exit 1
fi
chmod +x "$app/Contents/MacOS/werbot-tray" "$app/Contents/MacOS/werbot"

if [[ -n ${APPLE_SIGNING_IDENTITY:-} ]]; then
    entitlements="$root/packaging/macos/werbot-tray.entitlements"
    codesign --force --options runtime --timestamp --sign "$APPLE_SIGNING_IDENTITY" "$app/Contents/MacOS/werbot"
    codesign --force --options runtime --timestamp --entitlements "$entitlements" --sign "$APPLE_SIGNING_IDENTITY" "$app/Contents/MacOS/werbot-tray"
    codesign --force --options runtime --timestamp --entitlements "$entitlements" --sign "$APPLE_SIGNING_IDENTITY" "$app"
fi

rm -f "$zip"
ditto -c -k --keepParent "$app" "$zip"

if [[ -n ${APPLE_ID:-} && -n ${APPLE_TEAM_ID:-} && -n ${APPLE_APP_PASSWORD:-} ]]; then
    xcrun notarytool submit "$zip" \
        --apple-id "$APPLE_ID" \
        --team-id "$APPLE_TEAM_ID" \
        --password "$APPLE_APP_PASSWORD" \
        --wait
    xcrun stapler staple "$app"
    rm -f "$zip"
    ditto -c -k --keepParent "$app" "$zip"
fi

echo "$zip"
