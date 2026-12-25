// Stage the existing Psiserve WASI rustc. Run once with Node 22 or newer.
// The resulting SDK is relocatable. LLD is included in rustc.wasm.
import {
  copyFile,
  mkdir,
  readdir,
  readFile,
  stat,
  writeFile,
} from "node:fs/promises";
import { homedir } from "node:os";
import { join } from "node:path";

const root = process.env.PSISERVE_ROOT || join(homedir(), "psiserve");
const tools = join(root, "build/rust-wasi/toolchain");
const shim = join(root, "programs/web-ide/js");
const lib = join(tools, "lib/rustlib/wasm32-wasip1/lib");
const sdk = new URL("./sdk/rust/", import.meta.url);
const names = await readdir(lib);
const libs = [];
for (const crate of ["core", "compiler_builtins"]) {
  for (const ext of ["rlib", "rmeta"]) {
    const matches = names.filter(
      (name) =>
        name.startsWith("lib" + crate + "-") && name.endsWith("." + ext),
    );
    if (matches.length !== 1)
      throw new Error(
        "Expected one " + crate + " ." + ext + " in the Rust sysroot.",
      );
    libs.push(matches[0]);
  }
}

await mkdir(sdk, { recursive: true });
await copyFile(join(tools, "bin/rustc.wasm"), new URL("rustc.wasm", sdk));
for (const name of libs) await copyFile(join(lib, name), new URL(name, sdk));
await copyFile(join(shim, "fs.js"), new URL("fs.mjs", sdk));
const wasi = await readFile(join(shim, "wasi.js"), "utf8");
await writeFile(new URL("wasi.mjs", sdk), wasi.replace("./fs.js", "./fs.mjs"));
await writeFile(
  new URL("libs.mjs", sdk),
  "export default " + JSON.stringify(libs, null, 4) + ";\n",
);
const files = ["rustc.wasm", "fs.mjs", "wasi.mjs", "libs.mjs", ...libs];
const sizes = await Promise.all(
  files.map(async (name) => (await stat(new URL(name, sdk))).size),
);
console.log(
  "Rust SDK ready in sdk/rust (" + sizes.reduce((a, b) => a + b) + " bytes).",
);
