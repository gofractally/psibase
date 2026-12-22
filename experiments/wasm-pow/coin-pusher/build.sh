#!/bin/sh
set -eu
cd "$(dirname "$0")"
esbuild=node_modules/.bin/esbuild
cp node_modules/@dimforge/rapier3d-compat/dist/rapier.mjs preview/rapier.mjs
# Reuse the checked-out miner if this is in the Psibase source tree.
# The standalone download already contains these three runtime assets.
root=../../..
source_dir="$root/packages/user/WasmPow/ui/src/miner"
if [ -f "$source_dir/worker.ts" ]; then
  "$esbuild" "$source_dir/worker.ts" --bundle --minify --format=esm --outfile=preview/miner.js
  printf 'export {localPayline} from "%s/points"; export {practiceWork} from "%s/spin";\n' "$source_dir" "$source_dir" |
    "$esbuild" --bundle --format=esm --minify --outfile=preview/score.js
  generator="$root/build/share/psibase/apps/LuckyBlock.app/site/pow.wasm"
  if [ -f "$generator" ]; then cp "$generator" preview/pow.wasm; fi
fi
for f in miner.js score.js pow.wasm; do
 if [ ! -s "preview/$f" ]; then echo "Missing preview/$f. Build LuckyBlock first." >&2; exit 1; fi
done
"$esbuild" scene.js --bundle --alias:three="$PWD/node_modules/three" --external:/rapier.mjs --format=esm --minify --outfile=preview/app.js

# Give changed assets new URLs even when a player refreshes an old tab.
node --input-type=module <<'JS'
import { createHash } from "node:crypto";
import { readFileSync, writeFileSync } from "node:fs";
const file = "preview/index.html";
const html = readFileSync(file, "utf8");
const updated = html.replace(/"(app\.js|style\.css)(?:\?v=[a-f0-9]+)?"/g, (_, name) => {
  const hash = createHash("sha256").update(readFileSync("preview/" + name));
  if (name === "app.js") hash.update(readFileSync("preview/miner.js"));
  return '"' + name + "?v=" + hash.digest("hex").slice(0, 12) + '"';
});
if (html !== updated) writeFileSync(file, updated);
JS
