// Only for the identical-source bootstrap test, after clean release Verify.
// No candidate code is loaded here. Refuse edited executable files even if
// the candidate includes a matching lock or self-authored attestation.
import { readTree, createTree, home } from "../host.mjs";
import { brotliDecompressSync } from "node:zlib";
import { readFile } from "node:fs/promises";
import { join } from "node:path";
import assert from "node:assert/strict";
import { safePath, fingerprint } from "../files.mjs";

const [release, dest] = process.argv.slice(2);
assert(release && dest, "Use self-successor.mjs VERIFIED_PSIDE NEW_DIRECTORY");
const result = new Map();
const trusted = await readTree(join(home,"sdk"));
const checked = new Set();
for (const [file,data] of await readTree(release)) {
  if (!/^(?:site|cli|client)\//.test(file)) continue;
  const name = safePath(file.replace(/^site\//,"").replace(/\.br$/,""));
  // UI-only artifacts are never inputs to the next build.
  if (["pql-runtime.mjs","live-query.mjs"].includes(name)) continue;
  assert(!result.has(name),"Duplicate decoded output " + name);
  const bytes = file.endsWith(".br")
    ? brotliDecompressSync(data,{maxOutputLength:256*1024*1024}) : data;
  if (name.startsWith("sdk/")) {
    const key = name.slice(4);
    assert(trusted.has(key) && Buffer.from(trusted.get(key)).equals(bytes),"Changed SDK input " + key);
    checked.add(key);
  } else if (/\.(?:js|mjs|wasm)$/.test(name) && name !== "__offline__/sw.js" && name !== "offline.js") {
    assert((await readFile(join(home,name))).equals(bytes),"Changed executable " + name);
  }
  result.set(name,bytes);
}
assert.equal(checked.size,trusted.size,"Missing SDK asset");
for (const name of ["pside.mjs","host.mjs","self-host.mjs","cli/cli.wasm","client/client-plugin.wasm"])
  assert(result.has(name),"Missing SDK runtime " + name);
await createTree(dest,result);
console.log("Extracted",result.size,"files entirely from release. Matched",checked.size,
  "trusted SDK assets.",await fingerprint(result));
