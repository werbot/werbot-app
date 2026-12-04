#!/usr/bin/env bash
set -euo pipefail

version=${1:?usage: appimage.sh <version>}
root=$(cd "$(dirname "$0")/../.." && pwd)
arch=${ARCH:-x86_64}
tool=${APPIMAGETOOL:-appimagetool}
appdir="$root/AppDir"
output="$root/werbot-tray_${version}_${arch}.AppImage"

cd "$root"
rm -rf "$appdir" "$output"
mkdir -p "$appdir/usr/bin"
cp target/release/werbot-tray "$appdir/usr/bin/werbot-tray"
cp "${WERBOT_BIN:-werbot}" "$appdir/usr/bin/werbot"
cp packaging/linux/werbot-tray.desktop "$appdir/werbot-tray.desktop"
cp packaging/linux/werbot-tray.svg "$appdir/werbot-tray.svg"
ln -s werbot-tray.svg "$appdir/.DirIcon"
ln -s usr/bin/werbot-tray "$appdir/AppRun"

ARCH="$arch" APPIMAGE_EXTRACT_AND_RUN=1 "$tool" "$appdir" "$output"
echo "$output"
