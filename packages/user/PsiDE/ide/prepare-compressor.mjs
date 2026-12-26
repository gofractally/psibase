// Bootstrap only. No npm lifecycle hooks or package-provided commands.
// Pass a previously fetched tarball to keep SDK preparation offline.
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { readFile, writeFile, mkdir } from "node:fs/promises";
import { strict as assert } from "node:assert";

const archive = process.argv[2];
if (!archive) throw Error("Usage: node prepare-compressor.mjs <brotli-wasm-3.0.1.tgz>");
const bytes = await readFile(archive);
assert.equal(createHash("sha256").update(bytes).digest("hex"),
  "413c3589dae9b5a9971c24c8649cdf1e5c8cedb110067a381786930ed614f174",
  "Unrecognized brotli-wasm distribution");
const dir = new URL("./sdk/",import.meta.url);
await mkdir(dir,{recursive:true});
for (const [input, output] of [
  ["pkg.web/brotli_wasm.js","brotli.mjs"],
  ["pkg.web/brotli_wasm_bg.wasm","brotli.wasm"],
  ["LICENSE","BROTLI-LICENSE.txt"],
]) {
  const data = execFileSync("tar",["-xzOf","-","package/"+input],{input:bytes,maxBuffer:4 << 20});
  await writeFile(new URL(output,dir),data);
}
