#!/bin/bash
# build.sh DEST [--release]  (macOS 26 or later on Apple silicon)
set -euo pipefail
[[ $# -eq 1 || ( $# -eq 2 && $2 == --release ) ]] || {
    echo "Usage: $0 <empty output directory> [--release]" >&2; exit 2;
}
export PATH=/usr/bin:/bin:/usr/sbin:/sbin
export DEVELOPER_DIR="${DEVELOPER_DIR:-/Applications/Xcode.app/Contents/Developer}"
root="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$1"
out="$(cd "$1" && pwd)"
if [[ -n "$(ls -A "$out")" ]]; then
    echo "Choose a new output directory." >&2
    exit 2
fi

identity=-
sign=(--options runtime --entitlements "$root/Sandbox.entitlements")
development=true
if [[ $# -eq 2 ]]; then
    : "${PSIBASE_APPLE_TEAM_ID:?Set the expected Apple developer Team ID}"
    : "${PSIBASE_DEVELOPER_ID:?Set the Developer ID Application certificate identity}"
    : "${PSIBASE_NOTARY_PROFILE:?Set the Keychain profile name for notarytool}"
    [[ "$PSIBASE_APPLE_TEAM_ID" =~ ^[A-Z0-9]{10}$ ]] || exit 2
    [[ "$PSIBASE_DEVELOPER_ID" == "Developer ID Application: "*"($PSIBASE_APPLE_TEAM_ID)" ]] || {
        echo "Certificate name must specify the expected Developer ID Application team." >&2
        exit 2
    }
    identity="$PSIBASE_DEVELOPER_ID"
    sign+=(--timestamp)
    development=false
fi

cd "$root"
tmp="$(mktemp -d "$out/.build.XXXXXXXX")"
trap 'rm -rf "$tmp"' EXIT
app="$tmp/Psibase AI.app"
ext="$app/Contents/PlugIns/PsibaseAIExtension.appex"
assets="$ext/Contents/Resources"
archive="$tmp/Psibase-AI-macOS.zip"
mkdir -p "$app/Contents/"{MacOS,Resources} "$ext/Contents/MacOS" "$assets" "$tmp/AI.iconset"

cp Extension/Resources/{manifest.json,background.js,supervisor.js} "$assets/"
xcrun swift Companion/RenderIcon.swift ../appstore/img/icon.svg "$tmp/AI.iconset" "$assets"
iconutil --convert icns --output "$app/Contents/Resources/PsibaseAI.icns" "$tmp/AI.iconset"
# Read the extension version once so both bundles agree.
version="$(plutil -extract version raw "$assets/manifest.json")"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || exit 2
plutil -insert icons -json '{"48":"icon-48.png","96":"icon-96.png","128":"icon-128.png"}' "$assets/manifest.json"
plutil -convert json "$assets/manifest.json"

plist() {
    local f="$1/Contents/Info.plist"
    plutil -create xml1 "$f"
    plutil -insert CFBundleIdentifier -string "$2" "$f"
    plutil -insert CFBundleExecutable -string "$3" "$f"
    plutil -insert CFBundleName -string 'Psibase AI' "$f"
    plutil -insert CFBundleDisplayName -string 'Psibase AI' "$f"
    plutil -insert CFBundlePackageType -string "$4" "$f"
    plutil -insert CFBundleInfoDictionaryVersion -string '6.0' "$f"
    plutil -insert CFBundleShortVersionString -string "$version" "$f"
    plutil -insert CFBundleVersion -string "$version" "$f"
    plutil -insert CFBundleDevelopmentRegion -string en "$f"
    plutil -insert CFBundleSupportedPlatforms -json '["MacOSX"]' "$f"
    plutil -insert LSMinimumSystemVersion -string 26.0 "$f"
}
plist "$app" com.psibase.ai PsibaseAI APPL
plist "$ext" com.psibase.ai.safari PsibaseAIExtension 'XPC!'
plutil -insert NSPrincipalClass -string NSApplication "$app/Contents/Info.plist"
plutil -insert CFBundleIconFile -string PsibaseAI.icns "$app/Contents/Info.plist"
plutil -insert PsibaseDevelopmentBuild -bool "$development" "$app/Contents/Info.plist"
plutil -insert NSExtension -json '{
  "NSExtensionPointIdentifier": "com.apple.Safari.web-extension",
  "NSExtensionPrincipalClass": "PsibaseAIExtension.SafariWebExtensionHandler"
}' "$ext/Contents/Info.plist"

flags=(-swift-version 5 -parse-as-library -O -whole-module-optimization -target arm64-apple-macosx26.0)
xcrun swiftc "${flags[@]}" -module-name PsibaseAI Companion/PsibaseAI.swift \
    -o "$app/Contents/MacOS/PsibaseAI"
xcrun swiftc "${flags[@]}" -application-extension -module-name PsibaseAIExtension \
    -Xlinker -e -Xlinker _NSExtensionMain Engine.swift Extension/SafariWebExtensionHandler.swift \
    -o "$ext/Contents/MacOS/PsibaseAIExtension"
for bundle in "$ext" "$app"; do
    codesign --force --sign "$identity" "${sign[@]}" "$bundle"
    codesign --verify --strict --deep --verbose=2 "$bundle"
done

pack() {
    (cd "$tmp" && /usr/bin/zip -Xqr "$1" 'Psibase AI.app')
}
if [[ "$development" == false ]]; then
    pack "$tmp/submission.zip"
    xcrun notarytool submit "$tmp/submission.zip" --keychain-profile "$PSIBASE_NOTARY_PROFILE" --wait
    xcrun stapler staple "$app"
fi
pack "$archive"
if [[ "$development" == false ]]; then
    "$root/verify-release.sh" "$archive"
else
    echo 'Ad hoc development build only. Public distribution requires Developer ID and notarization.'
fi
mv "$app" "$archive" "$out/"
(cd "$out" && shasum -a 256 Psibase-AI-macOS.zip | tee SHA256SUMS)
