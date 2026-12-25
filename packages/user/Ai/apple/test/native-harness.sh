#!/bin/bash
# Test the real NSExtensionRequestHandling adapter in a sandboxed host. No
# browser registration, extension installs, or user settings changes.
set -euo pipefail
[[ $# -eq 1 ]] || { echo "Usage: $0 <new output directory>" >&2; exit 2; }
export PATH=/usr/bin:/bin:/usr/sbin:/sbin
export DEVELOPER_DIR="${DEVELOPER_DIR:-/Applications/Xcode.app/Contents/Developer}"
root="$(cd "$(dirname "$0")/.." && pwd)"
mkdir -p "$1"
app="$(cd "$1" && pwd)/NativeHarness.app"
mkdir "$app"
mkdir -p "$app/Contents/MacOS"
binary="$app/Contents/MacOS/NativeHarness"
info="$app/Contents/Info.plist"
cd "$root"
plutil -create xml1 "$info"
plutil -insert CFBundleIdentifier -string com.psibase.ai.harness "$info"
plutil -insert CFBundleExecutable -string NativeHarness "$info"
plutil -insert CFBundlePackageType -string APPL "$info"
plutil -insert LSBackgroundOnly -bool YES "$info"
xcrun swiftc -swift-version 5 -target arm64-apple-macosx26.0 -parse-as-library -application-extension \
    Engine.swift Extension/SafariWebExtensionHandler.swift test/NativeMessage.swift -o "$binary"
codesign --force --sign - --entitlements Sandbox.entitlements --options runtime "$app"
codesign --verify --strict "$app"
"$binary" --check
