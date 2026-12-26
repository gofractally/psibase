#!/bin/bash
# Release gate for the AI assembler. Never execute the supplied application.
set -euo pipefail
[[ $# -eq 1 && -f $1 ]] || { echo "Usage: $0 <release.zip>" >&2; exit 2; }
export PATH=/usr/bin:/bin:/usr/sbin:/sbin
export DEVELOPER_DIR="${DEVELOPER_DIR:-/Applications/Xcode.app/Contents/Developer}"
team="${PSIBASE_APPLE_TEAM_ID:-}"
[[ "$team" =~ ^[A-Z0-9]{10}$ ]] || {
    echo "Set PSIBASE_APPLE_TEAM_ID from the expected publisher before verifying." >&2
    exit 2
}
tmp="$(mktemp -d "${TMPDIR:-/tmp}/psibase-ai.XXXXXXXX")"
trap 'rm -rf "$tmp"' EXIT

# Extract a bounded, self-contained bundle. Refuse extra payloads, symbolic
# links, duplicate entries or paths that could escape the temporary directory.
python3 -I - "$1" "$tmp" <<'PY'
import json, pathlib, plistlib, stat, sys, zipfile
archive, root = map(pathlib.Path, sys.argv[1:])
def require(ok, message):
    if not ok:
        raise SystemExit(message)
require(archive.stat().st_size <= 16 * 1024 * 1024, 'Release archive exceeds 16 MiB.')
with zipfile.ZipFile(archive) as z:
    require(len(z.infolist()) <= 100 and sum(i.file_size for i in z.infolist()) <= 32 * 1024 * 1024,
            'Unexpected size or file count.')
    for item in z.infolist():
        pieces = item.filename.rstrip('/').split('/')
        require(pieces[0] == 'Psibase AI.app' and all(p not in ('', '.', '..') for p in pieces)
                and '\\' not in item.filename and item.filename.isascii(), 'Unexpected archive path.')
        dest = root.joinpath(*pieces)
        mode = item.external_attr >> 16
        if item.is_dir():
            require(stat.S_ISDIR(mode), 'Unexpected archive directory.')
            dest.mkdir(parents=True, exist_ok=True)
        else:
            require(stat.S_ISREG(mode), 'Expected regular files only.')
            dest.parent.mkdir(parents=True, exist_ok=True)
            with dest.open('xb') as out:
                out.write(z.read(item))
            dest.chmod(mode & 0o755)
app = root / 'Psibase AI.app' / 'Contents'
ext = app / 'PlugIns' / 'PsibaseAIExtension.appex' / 'Contents'
require(list((app/'PlugIns').iterdir()) == [ext.parent], 'Unexpected extension.')
host = plistlib.loads((app/'Info.plist').read_bytes())
info = plistlib.loads((ext/'Info.plist').read_bytes())
manifest = json.loads((ext/'Resources'/'manifest.json').read_text())
require(host.get('PsibaseDevelopmentBuild') is False, 'Development builds cannot be distributed.')
require(host.get('CFBundleIdentifier') == 'com.psibase.ai' and
        info.get('CFBundleIdentifier') == 'com.psibase.ai.safari' and
        info['NSExtension']['NSExtensionPointIdentifier'] == 'com.apple.Safari.web-extension' and
        manifest['version'] == host['CFBundleShortVersionString'] == info['CFBundleShortVersionString'] and
        manifest.get('manifest_version') == 3 and manifest.get('permissions') == ['nativeMessaging'],
        'Wrong companion or extension metadata.')
PY
app="$tmp/Psibase AI.app"
ext="$app/Contents/PlugIns/PsibaseAIExtension.appex"
verify_code() {
    # Require a Developer ID Application certificate for this team on both components.
    local requirement="anchor apple generic and certificate 1[field.1.2.840.113635.100.6.2.6] exists and certificate leaf[field.1.2.840.113635.100.6.1.13] exists and certificate leaf[subject.OU] = \"$team\" and identifier \"$2\""
    codesign --verify --strict --all-architectures -R="$requirement" "$1"
    codesign --display --entitlements - --xml "$1" 2>/dev/null | python3 -I -c '
import plistlib, sys
permissions = plistlib.loads(sys.stdin.buffer.read())
if permissions != {"com.apple.security.app-sandbox": True}:
    raise SystemExit("Unexpected companion entitlements.")
'
}
verify_code "$ext" com.psibase.ai.safari
verify_code "$app" com.psibase.ai
codesign --verify --deep --strict "$app"
xcrun stapler validate "$app"
spctl --assess --type execute --verbose=2 "$app"
