// Run after lock-sdk.mjs and preparation of the supplemental platform graph.
// No mutable project inputs, app binaries or release folder participate.
import { home, readTree } from "./host.mjs";
import { readFile, writeFile, readdir } from "node:fs/promises";
import { join } from "node:path";
import { bootstrapInput, sha256 } from "./self-assets.mjs";
import { fingerprint, safePath } from "./files.mjs";
import { siteSources } from "./site-sources.mjs";

const read = key => readFile(join(home, safePath(key)));
const put = (key,value) => writeFile(join(home,key),JSON.stringify(value,null,2)+"\n");
const drivers = new Set([
  "sdk/self-assets.json", "sdk/brotli.wasm", "sdk/brotli.mjs", "sdk/cargo/app-rust.json",
  "appstore-rust.mjs", "appstore-web.mjs", "appstore-types.mjs", "sdk/store/declarations.json", "sdk/store-rust/manifest.json",
  "sdk/store/deps.json", "sdk/store/style.mjs", "sdk/account-codec.mjs", "sdk/live-host.mjs",
  "app-rust.mjs", "app-live.mjs", "client-schema.mjs", "self-host.mjs", "self-assets.mjs", "provenance.mjs", "release-git.mjs",
  "files.mjs", "git.mjs", "project.mjs", "verify.mjs",
]);
const cargoInputs = JSON.parse(await read("sdk/cargo-inputs.json"));
for (const path of cargoInputs) drivers.add(path);
for (const path of drivers)
  if (!path.startsWith("sdk/") && !siteSources.includes(path)) throw Error("Unshipped driver " + path);
await put("sdk/self-inputs.json", [...drivers].sort());
const inputs = [];
async function inventory(dir) {
  for (const file of await readdir(join(home,dir), {withFileTypes:true})) {
    const name = safePath(dir + "/" + file.name);
    if (file.isDirectory()) await inventory(name);
    else if (!file.isFile()) throw Error("Unexpected SDK input " + name);
    else if (bootstrapInput(name)) {
      const bytes = await read(name);
      inputs.push([name, bytes.length, await sha256(bytes)]);
    }
  }
}
await inventory("sdk");
inputs.sort(([a],[b]) => a < b ? -1 : a > b ? 1 : 0);
await put("sdk/self-assets.json", {format:1, inputs});
const sdk = await fingerprint(new Map(await Promise.all([...drivers].map(async name=>[name, await read(name)]))));
await put("sdk/self.lock", {format:1,profile:"pside-self",algorithm:"sha256-file-list-v1",sdk});
console.log("self", sdk, inputs.length, "bootstrap inputs");
