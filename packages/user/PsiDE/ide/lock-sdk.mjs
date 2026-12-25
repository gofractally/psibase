// SDK-maintainer command. Fingerprint each executable input of the web build
// independently of the editor UI and the example sources.
import { readTree, home } from "./host.mjs";
import { digest, fingerprint } from "./files.mjs";
import { clangDigest } from "./provenance.mjs";
import { readdir, readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";
const read = async (name) => new Uint8Array(await readFile(join(home, name)));
if (await digest(await read("sdk/cpp/clang.wasm")) !== clangDigest)
  throw Error("Review the new Clang binary and update clangDigest in provenance.mjs before locking.");
const content = new Map();
for (const path of [
  "engine.mjs",
  "sdk/input.mjs",
  "sdk/swc.mjs",
  "sdk/swc.wasm",
  "sdk/rollup.mjs",
  "sdk/rollup.wasm",
]) {
  content.set(path, await read(path));
}
for (const dir of ["sdk/deps", "sdk/pql"]) {
  for (const [name, data] of await readTree(join(home, dir)))
    content.set(dir + "/" + name, data);
}
for (const profile of ["web", "rust", "cpp", "cargo"]) {
  const inputs = new Map(content);
  if (profile !== "web") inputs.set("layout.mjs", await read("layout.mjs"));
  if (profile === "cargo") {
    // The manifest authenticates its content-addressed files during mounting.
    for (const name of [
      "cargo.mjs",
      "annotations.mjs",
      "schema-docs.mjs",
      "service-api.mjs",
      "cpp-bridge.mjs",
      "sdk/cargo/targets.json",
      "sdk/cpp/clang.wasm",
      "sdk/cpp/fs.mjs",
      "sdk/cpp/wasi.mjs",
      "cargo-driver.mjs",
      "cargo-opt.mjs",
      "cargo-schema.mjs",
      "macro-host.mjs",
      "schema.mjs",
      "verify.mjs",
      "sdk/cargo/wasm-opt.wasm",
      "sdk/cargo/tools.wasm",
      "sdk/cargo/service.rs",
      "sdk/cargo/polyfill.wasm",
      "sdk/cargo/manifest.json",
      "sdk/rust/fs.mjs",
      "sdk/rust/wasi.mjs",
      "sdk/rust/libs.mjs",
      ...(await import("./sdk/rust/libs.mjs")).default.map(
        (f) => "sdk/rust/" + f,
      ),
    ])
      inputs.set(name, await read(name));
  } else if (profile !== "web") {
    inputs.set(profile + ".mjs", await read(profile + ".mjs"));
    for (const [name, data] of await readTree(join(home, "sdk", profile)))
      inputs.set("sdk/" + profile + "/" + name, data);
  }
  const record = {
    format: 1,
    profile: "pside-" + profile,
    algorithm: "sha256-file-list-v1",
    sdk: await fingerprint(inputs),
  };
  await writeFile(
    join(home, "sdk", profile + "-inputs.json"),
    JSON.stringify([...inputs.keys()].sort(), null, 2) + "\n",
  );
  await writeFile(
    join(home, "sdk", profile + ".lock"),
    JSON.stringify(record, null, 2) + "\n",
  );
  console.log(profile, record.sdk);
}
