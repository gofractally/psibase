// SDK-maintainer step only. No native compiler is needed by the editor.
import { copyFile, mkdir, readFile, writeFile } from "node:fs/promises";
import { homedir } from "node:os";
import { join } from "node:path";
const root =
  process.env.PSISERVE_LLVM_ROOT || join(homedir(), "psiserve-agent-psio");
const bin = join(root, "build/llvm-wasi/install/bin");
const shim = join(root, "programs/web-ide/js");
const sdk = new URL("./sdk/cpp/", import.meta.url);
await mkdir(sdk, { recursive: true });
for (const name of ["clang.wasm", "wasm-ld.wasm"])
  await copyFile(join(bin, name), new URL(name, sdk));
await copyFile(join(shim, "fs.js"), new URL("fs.mjs", sdk));
const wasi = await readFile(join(shim, "wasi.js"), "utf8");
await writeFile(new URL("wasi.mjs", sdk), wasi.replace("./fs.js", "./fs.mjs"));
