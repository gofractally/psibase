#!/bin/bash
# Assemble verified desktop inputs in a fresh .app. Signing is a separate step.
set -euo pipefail
umask 022
unset NODE_OPTIONS NODE_PATH
export COPYFILE_DISABLE=1
usage() {
    cat <<'HELP'
Usage: bash pside/ai/package-preview.sh BASE.app PSIDE_BIN SUPERVISOR_PSI SUPERVISOR_INDEX \
          PREPARED_IDE AI_SOURCE AI_PLUGIN PSIDE_RELEASE PSIDE_VERIFY OUTPUT.app
Use the unmodified desktop build as BASE.app. The result must be signed before use.
See Packaging.md for the input contracts.
HELP
}
die() { printf 'package-preview: %s\n' "$*" >&2; exit 1; }
directory() { (cd -- "$1" && pwd -P); }
file() {
    [[ -f "$1" ]] || die "Missing file $1"
    printf '%s/%s\n' "$(directory "$(dirname "$1")")" "$(basename "$1")"
}
if [[ "${1:-}" == --help ]]; then usage; exit 0; fi
if [[ $# != 10 ]]; then usage >&2; exit 2; fi
[[ "$(uname -s)" == Darwin ]] || die "Run on macOS"
here=$(directory "$(dirname "$0")")
base=$(directory "$1")
binary=$(file "$2")
supervisor=$(file "$3")
index=$(file "$4")
ide=$(directory "$5")
ai=$(directory "$6")
plugin=$(file "$7")
release=$(directory "$8")
report=$(file "$9")
out=${10}
[[ "$out" == *.app ]] || die "Output must end in .app"
parent=$(directory "$(dirname "$out")")
out="$parent/$(basename "$out")"
[[ ! -e "$out" && ! -L "$out" ]] || die "Output already exists"
case "$out/" in "$base/"*) die "Choose an output outside the base app";; esac
source_res="$base/Contents/Resources"
node="$source_res/runtime/node"
[[ -x "$node" && -x "$binary" ]] || die "Expected executable Node and PsiDE binaries"
[[ ! -e "$source_res/platform" && ! -e "$source_res/host/platform-pins.mjs" ]] ||
    die "Use the original desktop build as the base"
[[ -z "$(find "$source_res" -type l -print -quit)" ]] || die "The desktop resources must be self-contained"
lipo "$binary" -verify_arch arm64
otool -L "$binary" | awk 'NR>1 && $1 !~ /^\/(System\/Library|usr\/lib)\// { print "Non-system dependency:",$1; exit 1 }'
stage=$(mktemp -d "$parent/.pside-preview.XXXXXXXX")
trap 'rm -rf "$stage"' EXIT
app="$stage/PsiDE AI Preview.app"
contents="$app/Contents"
res="$contents/Resources"
mkdir -p "$contents/MacOS"
cp -R "$source_res" "$res"
install -m 755 "$binary" "$contents/MacOS/PsiDE"
plist="$contents/Info.plist"
install -m 644 "$base/Contents/Info.plist" "$plist"
plutil -replace CFBundleExecutable -string PsiDE "$plist"
plutil -replace CFBundleIdentifier -string org.psibase.PsiDE.aiPreview "$plist"
for field in CFBundleName CFBundleDisplayName; do
    plutil -replace "$field" -string 'PsiDE AI Preview' "$plist"
done
plutil -lint "$plist" >/dev/null
for name in main deploy starters network github-help chain; do
    install -m 644 "$here/../host/$name.mjs" "$res/host/$name.mjs"
done

# Preserve every unrelated package and index entry. Supervisor is a
# verified UI overlay on the desktop distribution's original runtime.
"$node" --input-type=module - "$res" "$supervisor" "$index" <<'JS'
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { readFileSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { join } from "node:path";
import { brotliDecompressSync } from "node:zlib";
const [resources, psi, proof] = process.argv.slice(2);
assert(Number(process.versions.node.split(".")[0]) >= 22, "Expected Node 22 or newer");
const zip = createRequire(import.meta.url)(join(resources, "host/zip.cjs"));
const dir = join(resources, "share/psibase/packages");
const index = join(dir, "index.json");
const raw = readFileSync(index, "utf8");
const entries = JSON.parse(raw);
const one = rows => {
    const found = rows.filter(row => row.name === "Supervisor" || row.file === "Supervisor.psi");
    assert.equal(found.length, 1, "Expected one Supervisor package");
    assert.equal(found[0].name, "Supervisor");
    assert.equal(found[0].file, "Supervisor.psi");
    return found[0];
};
const old = one(entries);
const replacement = one(JSON.parse(readFileSync(proof, "utf8")));
const digest = bytes => createHash("sha256").update(bytes).digest("hex");
for (const entry of entries) {
    assert.match(entry.file, /^[A-Za-z0-9._-]+\.psi$/);
    assert.equal(digest(readFileSync(join(dir,entry.file))),entry.sha256,entry.file);
}
const path = join(dir, old.file);
const bytes = readFileSync(psi);
assert.equal(digest(bytes), replacement.sha256, "Wrong Supervisor SHA-256");
const cid = execFileSync(join(resources,"bin/psibase"),["files","id",psi],{encoding:"utf8"}).trim().split(/\s+/)[0];
assert.equal(cid, replacement.ipfs, "Wrong Supervisor IPFS handle");
assert.deepEqual({ ...old, sha256: replacement.sha256, ipfs: cid }, replacement, "Supervisor metadata mismatch");
const original = await zip.loadAsync(readFileSync(path), {checkCRC32:true});
const next = await zip.loadAsync(bytes, {checkCRC32:true});
const file = (archive,name) => archive.file(name).async("nodebuffer");
for (const name of ["meta.json","site/supervisor/_csp","site/supervisor/_csp-paths","site/supervisor/supervisor.wasm.br"])
    assert((await file(original,name)).equals(await file(next,name)), "Unexpected change in " + name);
const read = async name => brotliDecompressSync(await file(next,"site/supervisor/" + name + ".br")).toString();
const module = (await read("outside.html")).match(/assets\/desktop-ai-[A-Za-z0-9_-]+\.js/)?.[0];
assert(module && (await read(module)).includes("psibaseAI"), "Missing Supervisor native AI transport");
const updated = raw.replace(old.sha256,replacement.sha256).replace(old.ipfs,cid);
assert.deepEqual(JSON.parse(updated),entries.map(e => e===old ? replacement : e));
writeFileSync(path,bytes);
writeFileSync(index,updated);
console.log("Supervisor",replacement.sha256,cid);
JS

"$node" "$here/prepare-editor.mjs" "$ide" "$res/lib/PsiDE"
"$node" "$here/desktop-sdk.mjs" "$ide" "$res/lib/PsiDE"
"$node" "$here/platform-pack.mjs" "$res" "$ai" "$plugin" "$release" "$report"
for file in "$res"/host/{main,deploy,starters,network,github-help,chain,platform-pins}.mjs "$res"/lib/PsiDE/{ai-client,ai-panel,ai-workspace}.mjs; do
    "$node" --check "$file"
done
[[ ! -e "$out" && ! -L "$out" ]] || die "Output appeared while staging"
mv "$app" "$out"
printf 'Assembled %s. Sign and verify this bundle before launch.\n' "$out"
