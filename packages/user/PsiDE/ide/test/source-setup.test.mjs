import assert from "node:assert/strict";
import { execFile } from "node:child_process";
import { createHash } from "node:crypto";
import {
  copyFile,
  mkdir,
  mkdtemp,
  readFile,
  rm,
  writeFile,
} from "node:fs/promises";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { promisify } from "node:util";
import { fingerprint } from "../files.mjs";

const run = promisify(execFile);
const clang = "sdk/cpp/clang.wasm";
const linker = "sdk/cpp/wasm-ld.wasm";
const rustc = "sdk/rust/rustc.wasm";
const tools = "sdk/cargo/tools.wasm";
const shared = ["sdk/cpp/fs.mjs", "sdk/cpp/wasi.mjs"];

// Exercise the installer without downloading a compiler or using a prepared kit.
async function kit(t) {
  const dir = await mkdtemp(join(tmpdir(), "pside-kit-"));
  t.after(() => rm(dir, { recursive: true, force: true }));
  const donor = join(dir, "donor");
  const installer = join(dir, "source-setup.mjs");
  await copyFile(new URL("../source-setup.mjs", import.meta.url), installer);
  const files = {};
  async function put(name, contents = name) {
    const path = join(donor, name);
    await mkdir(dirname(path), { recursive: true });
    await writeFile(path, contents);
    files[name] = {
      bytes: Buffer.byteLength(contents),
      sha256: createHash("sha256").update(contents).digest("hex"),
    };
  }
  for (const file of ["cli/cli.wasm", "client/client-plugin.wasm"]) {
    await put(file);
    await put("test/native-ticket-reference/release/" + file);
  }
  for (const [profile, paths] of Object.entries({
    web: ["sdk/swc.wasm"],
    cpp: [clang, linker, ...shared],
    rust: [rustc],
    cargo: [rustc, tools, clang, ...shared],
  })) {
    for (const path of paths) await put(path);
    const sdk = await fingerprint(
      new Map(paths.map((p) => [p, Buffer.from(p)])),
    );
    await put("sdk/" + profile + "-inputs.json", JSON.stringify(paths));
    await put(
      "sdk/" + profile + ".lock",
      JSON.stringify({
        format: 1,
        algorithm: "sha256-file-list-v1",
        profile: "pside-" + profile,
        sdk,
      }),
    );
  }
  await writeFile(
    join(dir, "source-setup.json"),
    JSON.stringify({
      format: 1,
      algorithm: "sha256",
      files,
    }),
  );
  const setup = (...args) => run(process.execPath, [installer, ...args]);
  return { dir, donor, setup };
}

test("C++ installs separately, then adding Rust completes the kit", async (t) => {
  const { dir, donor, setup } = await kit(t);
  await setup("--from", donor, "--sdk", "cpp");
  await setup("--check", "--sdk", "cpp");
  for (const path of [rustc, tools])
    await assert.rejects(readFile(join(dir, path)), { code: "ENOENT" });
  await assert.rejects(setup("--check"), /Missing 2 files/);
  await setup("--from", donor, "--sdk", "rust");
  await setup("--check");
  await writeFile(join(dir, rustc), "tampered");
  await assert.rejects(
    setup("--check", "--sdk", "cpp"),
    /mismatch for sdk\/rust/,
  );
});

test("Rust includes Cargo and shared bridge modules without either C++ binary", async (t) => {
  const { dir, donor, setup } = await kit(t);
  await assert.rejects(setup("--check", "--sdk", "unknown"), /Use --sdk/);
  for (const path of [clang, linker]) await rm(join(donor, path));
  await setup("--from", donor, "--sdk", "rust", "--runtime-only");
  await setup("--check", "--sdk", "rust", "--runtime-only");
  for (const path of [rustc, tools, ...shared])
    assert.equal(await readFile(join(dir, path), "utf8"), path);
  await assert.rejects(setup("--check", "--runtime-only"), /Missing 2 files/);
});
