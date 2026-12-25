// Maintainer-only packaging step. Use the same Wasm compiler and process
// host as the editor on the two largest platform SDK crates. No application
// sources, expanded application macros or application artifacts are mounted.
import { readFileSync, readdirSync, writeFileSync } from "node:fs";
import { basename, join } from "node:path";
import { createHash } from "node:crypto";
import { execute, volume } from "./cargo-driver.mjs";
import bootstrap from "./sdk/rust/libs.mjs";

const [checkout, store, recipe, destination] = process.argv.slice(2);
if (!destination)
  throw Error("Use prepare-cargo-sdk.py to stage the locked dependencies first.");
const read = (file) => new Uint8Array(readFileSync(file));
const sha = (bytes) => createHash("sha256").update(bytes).digest("hex");
const config = JSON.parse(readFileSync(recipe, "utf8"));
const compilerBytes = read(new URL("./sdk/rust/rustc.wasm", import.meta.url));
if (sha(compilerBytes) !== config.compilerSha256)
  throw Error("The packaged and maintainer Rust compilers differ.");
const compiler = await WebAssembly.compile(compilerBytes);
const target = "wasm32-wasip1";
const deps = [];
for (const { path, sha256, size } of config.files) {
  const bytes = read(join(store, sha256));
  if (bytes.length !== size || sha(bytes) !== sha256)
    throw Error("Changed dependency " + path);
  deps.push([path, bytes]);
}
for (const name of bootstrap) {
  const bytes = read(new URL("./sdk/rust/" + name, import.meta.url));
  deps.push(["/sysroot/lib/rustlib/" + target + "/lib/" + name, bytes]);
}
for (const name of ["psibase", "psibase_service"]) {
  const spec = config.crates[name];
  const fs = volume();
  for (const [path, bytes] of deps) fs.writeFile(path, bytes);
  for (const root of ["rust/" + name, "packages/user/Ipfs/core"]) {
    const dir = join(checkout, root);
    for (const sub of readdirSync(dir, { recursive: true }))
      if (sub.endsWith(".rs") || sub.endsWith(".toml"))
        fs.writeFile("/work/" + root + "/" + sub, read(join(dir, sub)));
  }
  for (const filename of ["Cargo.toml", "Cargo.lock"])
    fs.writeFile("/work/" + filename, read(join(checkout, "rust", filename)));
  const cwd = "/work/rust/" + name;
  const env = {
    ...config.env,
    CARGO_CRATE_NAME: name,
    CARGO_PKG_NAME: name,
    RUST_SYSROOT: "/sysroot",
    TMPDIR: "/tmp",
    PSISERVE_WASM_CWD: cwd,
    PWD: cwd,
    HOME: "/work",
    LANG: "C",
    CARGO: "/sdk/cargo",
    RUSTC: "/sdk/rustc",
    RUSTC_BOOTSTRAP: "1",
    CARGO_MANIFEST_DIR: cwd,
    CARGO_MANIFEST_PATH: cwd + "/Cargo.toml",
    OUT_DIR: "/out",
    TARGET: target,
    HOST: target,
    PROFILE: "release",
  };
  const args = [
    "rustc", "--sysroot", "/sysroot", "--edition=2021", "--target=" + target,
    "-Zwasm-proc-macros", "--crate-name", name, "--crate-type", "rlib",
    "-Clink-arg=--import-undefined", "-Copt-level=" + spec.optLevel,
    "-Ccodegen-units=" + spec.codegenUnits, "-Cembed-bitcode=no",
    "-Cstrip=symbols", "-Cpanic=abort", "--color=never",
    "-Ldependency=/deps", "-Ztime-passes",
  ];
  for (const [alias, file] of spec.externs) {
    const input = "/deps/" + basename(file);
    if (!fs.readFile(input)) throw Error("Missing dependency " + input);
    args.push("--extern", alias + "=" + input);
  }
  const filename = "lib" + name + ".rlib";
  args.push(cwd + "/src/lib.rs", "-o", "/out/" + filename);
  console.log("rustc.wasm → " + filename);
  execute(compiler, fs, args, Object.entries(env).map((x) => x.join("=")), true);
  const data = fs.readFile("/out/" + filename);
  if (!data?.length) throw Error("Wasm compiler omitted " + filename);
  writeFileSync(join(destination, filename), data);
  deps.push(["/deps/" + filename, data]);
}
