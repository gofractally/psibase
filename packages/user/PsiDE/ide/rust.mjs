// One Rust 2021 source file, compiled locally in a browser module worker
// or Node 22. Run prepare-rust.mjs once to stage the Psiserve SDK.
import { MemFS } from "./sdk/rust/fs.mjs";
import { WASI, ExitError } from "./sdk/rust/wasi.mjs";
import { safePath } from "./files.mjs";
import libraries from "./sdk/rust/libs.mjs";

const sdk = new URL("./sdk/rust/", import.meta.url);
const target = "wasm32-wasip1";

async function load(name) {
  const url = new URL(name, sdk);
  if (url.protocol === "file:") {
    const { readFile } = await import("node:fs/promises");
    return readFile(url);
  }
  const response = await fetch(url);
  if (!response.ok)
    throw new Error(
      "Rust SDK could not load " + name + " (HTTP " + response.status + ").",
    );
  return new Uint8Array(await response.arrayBuffer());
}

// Keep application libraries as LLVM IR until rustc's in-process wasm-ld
// links the final module. One linker thread keeps partitioning deterministic
// independent of the number of concurrently compiled crates. The Cargo and
// freestanding profiles both pin this file and the compiler.
export function rustReleaseFlags(type) {
  if (type !== "rlib" && type !== "cdylib")
    throw Error("Unsupported Rust release output: " + type);
  return [
    "-Copt-level=z",
    "-Ccodegen-units=1",
    "-Clinker-plugin-lto",
    "-Cstrip=symbols",
    ...(type === "cdylib" ? ["-Clink-arg=--lto-O2", "-Clink-arg=--threads=1"] : []),
  ];
}

let cached;
async function toolchain() {
  // Reuse the compiled rustc module and sysroot. Every build gets its own
  // compiler instance, memory, diagnostics and isolated in-memory files.
  cached ??= Promise.all([
    load("rustc.wasm").then((bytes) => WebAssembly.compile(bytes)),
    Promise.all(libraries.map(load)),
  ]).catch((error) => {
    cached = undefined;
    throw error;
  });
  return cached;
}

/**
 * Compile a complete #![no_std] library including its #[panic_handler].
 * Export functions with #[no_mangle] pub extern "C" fn.
 * @param {string} source
 * @returns {Promise<Uint8Array>} The linked module. Errors include rustc diagnostics.
 */
export async function compileRust(source, plan = new Map(), sources = new Map(), debugPath) {
  if (typeof source !== "string")
    throw new TypeError("Expected Rust source text.");
  const [compiler, libs] = await toolchain();
  const fs = new MemFS();
  fs.mkdir("/work");
  fs.mkdir("/tmp");
  libraries.forEach((name, i) =>
    fs.writeFile("/sysroot/lib/rustlib/" + target + "/lib/" + name, libs[i]),
  );
  const root = debugPath ? "/work/" + safePath(debugPath) : "/work/lib.rs";
  fs.writeFile(root, source);

  const crates = new Map();
  for (const [name,lib] of plan) {
    if(!lib.rust)continue;
    const entry="/work/libraries/"+name+"/src/lib.rs";
    for(const [path, data] of sources.get(name))
      if(path.endsWith(".rs"))fs.writeFile("/work/libraries/"+name+"/"+path,data);
    if(!fs.readFile(entry))throw Error("Missing "+entry);
    const id=name.replaceAll("-","_");
    const out="/work/lib"+id+".rlib";
    const args=lib.features.flatMap(f=>["--cfg",'feature="'+f+'"']);
    for(const dep of lib.dependencies) {
      if(!crates.has(dep))throw Error("Missing Rust library "+dep);
      args.push("--extern",crates.get(dep));
    }
    await compile(entry,out,id,args);
    crates.set(name,id+"="+out);
  }
  return compile(root,"/work/lib.wasm",null,
    [...crates.values()].flatMap(dep=>["--extern",dep]));

  async function compile(entry,out,id,args) {
  let diagnostics = "";
  const collect = (line) => {
    diagnostics += line;
  };
  const wasi = new WASI({
    args: [
      "rustc",
      "--sysroot",
      "/sysroot",
      "--target",
      target,
      "--edition",
      "2021",
      "--crate-type",
      ...(id?["rlib","--crate-name",id]:["cdylib"]),
      "--color",
      "never",
      "-Cpanic=abort",
      ...(debugPath
        ? ["-Copt-level=0", "-Cdebuginfo=2", "-Cdwarf-version=4", "-Cstrip=none",
           ...(id ? [] : ["--crate-name", "pside_debug"])]
        : rustReleaseFlags(id ? "rlib" : "cdylib")),
      // A freestanding library needs no WASI startup object or libc.
      "-Clink-self-contained=no",
      ...(plan.size?["-Ldependency=/work"]:[]),
      ...args,
      entry,
      "-o",
      out,
    ],
    env: [
      "RUST_SYSROOT=/sysroot",
      "TMPDIR=/tmp",
      "PSISERVE_WASM_CWD=/work",
      "PWD=/work",
      "HOME=/work",
      "LANG=C",
    ],
    fs,
    preopens: ["/", "/sysroot", "/work", "/tmp"],
    stdout: collect,
    stderr: collect,
  });
  // This rustc links in-process. There is no host process or filesystem
  // access. Return WASI ENOSYS for unavailable optional capabilities.
  const imports = wasi.imports();
  const unsupported = () => 52;
  imports.psiserve_process = {
    poll: unsupported,
    kill: unsupported,
    wait: unsupported,
    spawn: unsupported,
  };
  imports.wasi_snapshot_preview1.fd_fdstat_set_rights = unsupported;
  const instance = await WebAssembly.instantiate(compiler, imports);
  wasi.bind(instance);
  let failure;
  try {
    instance.exports._start();
  } catch (error) {
    // Fatal rustc diagnostics can end with a WASM trap on this target.
    if (!(error instanceof ExitError && error.code === 0)) failure = error;
  } finally {
    wasi._flush();
  }
  const bytes = fs.readFile(out);
  if (failure || !bytes?.length || (!id && !WebAssembly.validate(bytes))) {
    throw new Error(
      diagnostics.trim() ||
        failure?.message ||
        "Rust produced no valid WebAssembly module.",
    );
  }
  return bytes;
  }
}
