// SDK maintainer step. Requires Node 22+ and Binaryen 133 on PATH.
// The resulting SDK is relocatable. LLD is included in rustc.wasm.
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import {
  copyFile,
  mkdir,
  mkdtemp,
  readdir,
  readFile,
  rename,
  rm,
  stat,
  writeFile,
} from "node:fs/promises";
import { homedir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

// A compiler upgrade also requires rebuilding the Cargo pack and SDK lock.
const sourceSha =
  "d4cb5dcf4604916ee928018ae2e362e042537469a9c5129a25aa2bf8e1ec1e0c";
const optimizedSha =
  "8b57a1067fe79fa4533efb9a7963fe5354bffb334265a38af2445703986867c4";

async function checkCompiler(path, expected) {
  const actual = createHash("sha256").update(await readFile(path)).digest("hex");
  if (actual !== expected)
    throw new Error(
      `Unexpected rustc SHA-256 for ${path}: ${actual}, expected ${expected}`,
    );
}

async function stageCompiler(source, sdk) {
  await checkCompiler(source, sourceSha);
  const version = execFileSync("wasm-opt", ["--version"], {
    encoding: "utf8",
  }).trim();
  if (version !== "wasm-opt version 133")
    throw new Error(`Expected Binaryen 133, found ${version}`);
  const temp = await mkdtemp(join(fileURLToPath(sdk), ".rustc-"));
  try {
    const output = join(temp, "rustc.wasm");
    execFileSync(
      "wasm-opt",
      ["-Oz", "--strip-debug", "--strip-producers", source, "-o", output],
      { env: { ...process.env, BINARYEN_CORES: "6" }, stdio: "inherit" },
    );
    await checkCompiler(output, optimizedSha);
    await rename(output, new URL("rustc.wasm", sdk));
  } finally {
    await rm(temp, { recursive: true, force: true });
  }
}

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
await stageCompiler(join(tools, "bin/rustc.wasm"), sdk);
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
