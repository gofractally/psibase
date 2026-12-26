// SDK-maintainer command. Fingerprint each executable input of the web build
// independently of the editor UI and the example sources.
import { readTree, home } from "./host.mjs";
import { fingerprint } from "./files.mjs";
import { readFile, writeFile } from "node:fs/promises";
import { createHash } from "node:crypto";
import { join } from "node:path";
const read = async (name) => new Uint8Array(await readFile(join(home, name)));
const content = new Map();
for (const path of [
  "engine.mjs",
  "typecheck.mjs", "typed-interfaces.mjs",
  "sdk/typecheck/compiler.mjs", "sdk/typecheck/declarations.json",
  "interface-project.mjs",
  "interface-bindings.mjs",
  "interface-compat.mjs",
  "sdk/live-interfaces.json",
  "project-libraries.mjs",
  "verify.mjs",
  "schema.mjs",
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
// An SDK upgrade may otherwise pin stale CommonApi bundles or declarations
// from an earlier chain revision, even when every artifact hashes correctly.
const decode = (data) => new TextDecoder().decode(data);
const declarations = JSON.parse(decode(content.get("sdk/typecheck/declarations.json")));
const commonTypes = Object.entries(declarations)
  .filter(([name]) => name.startsWith("/node_modules/@psibase/common-lib/"))
  .map(([, data]) => data)
  .join("\n");
const runtime = [...content]
  .filter(([name]) => name.startsWith("sdk/deps/") && name.endsWith(".js"))
  .map(([, data]) => decode(data))
  .join("\n");
for (const data of [commonTypes, runtime])
  if (!/\bclaimBudget\b/.test(data) || !/\bhashTapos\b/.test(data) || /\brefBlockSuffix\b/.test(data))
    throw Error("CommonApi TAPOS mismatch. Run prepare-deps and prepare-typecheck before locking.");
for (const profile of ["web", "rust", "cpp", "cargo"]) {
  const inputs = new Map(content);
  if (profile !== "web") inputs.set("layout.mjs", await read("layout.mjs"));
  if (profile === "cargo") {
    // Cargo only loads Clang for a mixed-language build. Pin its digest in
    // the SDK alongside the Rust dependency manifest and verify it on use.
    const toolDigests = {};
    for (const file of ["clang.wasm", "wasm-ld.wasm", "service.pack"])
      toolDigests[file] = createHash("sha256")
        .update(await read("sdk/cpp/" + file))
        .digest("hex");
    await writeFile(
      join(home, "sdk/cargo/psidk.json"),
      JSON.stringify(toolDigests) + "\n",
    );
    const clang = toolDigests["clang.wasm"];
    await writeFile(join(home, "sdk/cargo/clang.sha256"), clang + "\n");
    // The manifest authenticates its content-addressed files during mounting.
    for (const name of [
      "cargo.mjs",
      "compiler-cache.mjs",
      "compiler-store.mjs",
      "annotations.mjs",
      "schema-docs.mjs",
      "service-api.mjs",
      "cpp-service.mjs",
      "sdk/cargo/psidk.json",
      "sdk/cargo/workspace.json",
      "sdk/cargo/targets.json",
      "sdk/cargo/clang.sha256",
      "sdk/cpp/fs.mjs",
      "sdk/cpp/wasi.mjs",
      "native-profile.mjs",
      "cargo-driver.mjs",
      "rust.mjs",
      "build-jobs.mjs",
      "rustc-job.mjs",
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
