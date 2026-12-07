#!/usr/bin/env bash
# Prints the GitHub release description for a tag. Needs the full git history.
set -euo pipefail

tag=${1:?usage: release-notes.sh <tag>}
version=${tag#v}

cat <<EOF
### Install

| Platform | File | How |
| --- | --- | --- |
| macOS (Apple silicon and Intel) | \`werbot-tray_${version}_macos_universal.zip\` | Unzip and move \`werbot-tray.app\` to Applications. |
| Windows x64 | \`werbot-tray_${version}_windows_x64.msi\` | Run the installer. |
| Debian / Ubuntu amd64 | \`werbot-tray_${version}_linux_amd64.deb\` | \`sudo apt install ./werbot-tray_${version}_linux_amd64.deb\` |
| Other Linux x86_64 | \`werbot-tray_${version}_linux_amd64.AppImage\` | \`chmod +x\` the file and run it. |

See the [README](https://github.com/werbot/werbot-app/blob/${tag}/README.md) for requirements, usage and configuration.

### Verify

Download \`checksums.txt\` next to your file, then run \`sha256sum -c checksums.txt --ignore-missing\` (Linux) or \`shasum -a 256 -c checksums.txt --ignore-missing\` (macOS). On Windows, compare the output of \`Get-FileHash\` with \`checksums.txt\`.

## Changelog
EOF

# Groups and filters match the werbot repository (.goreleaser.yaml).
previous=$(git describe --tags --abbrev=0 "$tag^" 2>/dev/null || true)
commits=$(git log --no-merges --reverse --abbrev=7 --format='%h %s' "${previous:+$previous..}$tag" |
    grep -Ev '^[^ ]+ [^ ]+ (test|ci|chore|style)(\([^)]*\))?: ' || true)

section() {
    local title=$1 pattern=$2 matched
    matched=$(grep -E "^[^ ]+ [^ ]+ $pattern: " <<<"$commits" || true)
    commits=$(grep -Ev "^[^ ]+ [^ ]+ $pattern: " <<<"$commits" || true)
    if [[ -n $matched ]]; then
        printf '### %s\n' "$title"
        sed 's/^/* /' <<<"$matched"
    fi
}

scope='(\([^)]*\))?'
section "⚠️ Breaking changes" "[a-z]+$scope!"
section "✨ Features" "feat$scope"
section "🐛 Bug fixes" "fix$scope"
section "⚡ Performance" "perf$scope"
section "♻️ Refactoring" "refactor$scope"
section "📚 Documentation" "docs$scope"
if [[ -n $commits ]]; then
    printf '### Other\n'
    sed 's/^/* /' <<<"$commits"
fi
