// Locked, offline Cargo profile. The SDK's unit graph is resolved on the chain
// maintainer's side. Only the checked-in local packages are compiled here.
// rustc, its nested proc macros and the service linker all run as Wasm.
import { rustReleaseFlags } from "./rust.mjs";
import { buildThreads, schedule, isolatedRustc, compilerTask } from "./build-jobs.mjs";
import { MemFS } from "./sdk/rust/fs.mjs";
import { WASI, ExitError } from "./sdk/rust/wasi.mjs";
import { bytes } from "./sdk/input.mjs";
import bootstrap from "./sdk/rust/libs.mjs";
import { attachMacroHost } from "./macro-host.mjs";
import { safePath } from "./files.mjs";
import { nativeManifests, nativeName, nativeProfile } from "./native-profile.mjs";
import { localResolver } from "./project-libraries.mjs";

const text = new TextDecoder("utf8", { fatal: true });
const encode = (value) => new TextEncoder().encode(value);
export const root = "/work/Tickets";
const target = "wasm32-wasip1";
const preopens = ["/", "/sysroot", "/work", "/out", "/tmp", "/deps"];
const date = 946684800000000000n;
const toHex = (buffer) =>
  Array.from(new Uint8Array(buffer), (x) =>
    x.toString(16).padStart(2, "0"),
  ).join("");
export const sha = async (data) =>
  toHex(await crypto.subtle.digest("SHA-256", data));
function failUnless(ok, message) {
  if (!ok) throw Error(message);
}

// Both rustc archives and Clang's DWARF objects arrive in small blocks.
// Keep the logical length and avoid copying the whole file on each append.
export const bufferedWasi = (Base) => class extends Base {
  buffers = new WeakMap();
  _fd_write(fd, ptr, count, out) {
    const slot = this.fds.get(fd);
    const file =
      slot?.kind === "file" && slot.writable && this.fs.get(slot.path);
    if (file?.kind !== "file") return super._fd_write(fd, ptr, count, out);
    const vectors = this._readIovs(ptr, count);
    const size = vectors.reduce((n, v) => n + v.len, 0);
    const end = slot.position + size;
    if (!Number.isSafeInteger(end) || end > 0x7fffffff) return 22;
    if (size && end > file.data.byteLength) {
      let store = this.buffers.get(file);
      if (
        !store ||
        store.buffer !== file.data.buffer ||
        end > store.byteLength
      ) {
        store = new Uint8Array(
          Math.max(end, Math.min(0x7fffffff, 2 * file.data.byteLength), 4096),
        );
        store.set(file.data);
        this.buffers.set(file, store);
      }
      store.fill(0, file.data.byteLength, slot.position);
      file.data = store.subarray(0, end);
    }
    for (const { buf, len } of vectors) {
      if (!len) continue;
      file.data.set(this._bytes().subarray(buf, buf + len), slot.position);
      slot.position += len;
    }
    file.mtime_ns = date;
    this._writeU32(out, size);
    return 0;
  }
};
// WASI's fd_readdir must include a truncated final entry. Otherwise libc
// interprets the first full directory buffer as EOF in a large -L directory.
class CargoWasi extends bufferedWasi(WASI) {
  _fd_readdir(fd, ptr, length, cookie, out) {
    const dir = this.fds.get(fd);
    if (!dir || !["preopen_dir", "dir"].includes(dir.kind)) return 8;
    const folder = this.fs.get(dir.path);
    if (folder?.kind !== "dir") return 54;
    const children = [...folder.children].sort();
    let n = 0;
    const start = Number(cookie);
    if (!Number.isSafeInteger(start) || start < 0) return 28;
    for (let i = start; i < children.length && n < length; i++) {
      const name = encode(children[i]);
      const item = new Uint8Array(24 + name.length);
      const v = new DataView(item.buffer);
      v.setBigUint64(0, BigInt(i + 1), true);
      v.setUint32(16, name.length, true);
      item[20] =
        this.fs.get(dir.path + "/" + children[i])?.kind === "dir" ? 3 : 4;
      item.set(name, 24);
      const buf = item.subarray(0, length - n);
      this._writeBytes(ptr + n, buf);
      n += buf.length;
    }
    this._writeU32(out, n);
    return 0;
  }
  _writeFilestat(ptr, path, kind) {
    const entry = path && this.fs.get(path);
    if (entry?.kind !== "file") return super._writeFilestat(ptr, path, kind);
    entry.mtime_ns = date;
    // rustc stats many candidates without opening their contents. WASI
    // needs only byteLength here, already known from the locked manifest.
    entry.statOnly = true;
    try {
      return super._writeFilestat(ptr, path, kind);
    } finally {
      delete entry.statOnly;
    }
  }
}
// JS receives Wasm i32 values as signed numbers. In Preview 1 the i32
// arguments are addresses, lengths, descriptors or flags. A compiler heap
// above 2 GiB can otherwise pass a negative offset to a typed array. Leave
// i64 arguments (including signed file offsets) as BigInts.
export function unsignedWasiArgs(api) {
  for (const [name, call] of Object.entries(api)) {
    if (typeof call !== "function") continue;
    api[name] = (...args) => call(...args.map((arg) =>
      typeof arg === "number" ? arg >>> 0 : arg));
  }
}
function execute(module, fs, args, env = [], isCompiler = false) {
  let messages = "";
  const onLine = (line) => {
    if (messages.length < 16384) messages += line;
  };
  const wasi = new CargoWasi({
    args,
    env,
    fs,
    preopens,
    stdout: onLine,
    stderr: onLine,
  });
  const imports = wasi.imports();
  if (isCompiler)
    attachMacroHost(imports, wasi, {
      compiler: module,
      workspace: "/work/Cargo.toml",
      preopens,
    });
  const api = imports.wasi_snapshot_preview1;
  let ticks = 0n,
    state = 0x3a81b932;
  // These deterministic clock and hash-table seeds are compiler-only.
  api.clock_time_get = (id, precision, ptr) => {
    wasi._writeU64(ptr, date + ++ticks * 1000000n);
    return 0;
  };
  api.random_get = (ptr, len) => {
    const dst = new Uint8Array(wasi.memory.buffer, ptr, len);
    for (let i = 0; i < dst.length; ++i) {
      state = (Math.imul(1664525, state) + 1013904223) >>> 0;
      dst[i] = state >>> 24;
    }
    return 0;
  };
  unsignedWasiArgs(api);
  const task = new WebAssembly.Instance(module, imports);
  wasi.bind(task);
  let error;
  try {
    task.exports._start();
  } catch (e) {
    if (!(e instanceof ExitError && e.code === 0)) error = e;
  } finally {
    wasi._flush();
    wasi.memory = null;
  }
  if (error)
    throw Error(
      (messages.trim() || error.message || "WASI tool stopped").slice(0, 16384),
      { cause: error },
    );
}
function volume() {
  const fs = new MemFS();
  for (const dir of preopens) fs.mkdir(dir);
  return fs;
}
// rustc stats every candidate in -Ldependency. Give each command a fresh
// /out containing only its dependency closure, generated source and link
// inputs. Otherwise an unrelated crate changing size invalidates later jobs.
export function compilerVolume(fs, inputs) {
  const job = volume();
  for (const [path, entry] of fs.entries)
    if (path !== "/out" && !path.startsWith("/out/") &&
        path !== "/tmp" && !path.startsWith("/tmp/"))
      // Tracking a cache miss installs temporary getters. Concurrent
      // compilers must never share these mutable file descriptors.
      job.entries.set(path, entry.kind === "file" &&
        Object.getOwnPropertyDescriptor(entry, "data")?.writable ? {...entry} : entry);
  for (const path of inputs) job.writeFile(path, fs.readFile(path));
  return job;
}
const read = (name) => bytes("cargo/" + name);
export async function cargoTools() {
  const module = await WebAssembly.compile(await read("tools.wasm"));
  const polyfill = await read("polyfill.wasm");
  const run = (op, input, debug) => {
    const fs = volume();
    fs.writeFile("/tmp/input", input);
    if (op === "service") fs.writeFile("/tmp/polyfill", polyfill);
    execute(module, fs, ["pside-cargo-tools", op, ...(debug ? ["--debug"] : [])]);
    const result = fs.readFile("/tmp/output");
    failUnless(result, "No output from " + op);
    return result;
  };
  return {
    manifests(docs) {
      return JSON.parse(
        text.decode(run("manifest", encode(JSON.stringify(docs)))),
      );
    },
    service(wasm, debug) {
      return run("service", wasm, debug);
    },
    client(wasm, debug) {
      return run("client", wasm, debug);
    },
    schema(wasm) {
      return run("schema", wasm);
    },
    finish(wasm) {
      return run("finish", wasm);
    },
  };
}
const pinned = (spec, hash) =>
  spec.baseSha256 === hash || spec.manifestSha256 === hash;
const manifestName = (unit) => safePath(unit.root + "/Cargo.toml");
export const fundingProfile = "funding-v1";
// The SDK supplies external libraries and per-target compiler settings. This
// profile pins its own package manifests and only reuses those settings.
// Each app crate is compiled under its real Rust name from the app snapshot.
const fundingHashes = {
  "give-pkg": "ad16f3c74fcdcc2f54d4718f64183cfb8d7dc32a3593c0ae34d90005962d0e88",
  "give-core": "470b65f809392378fa001a0ece5feb798c967f92b65a8974e63a4e5c56b9640b",
  give: "e699b2b3487b45473740fc04147d99343bed7ffc47ed736cc31aa419460434ed",
  "r-give": "d712f695443e662babc35d5d1325a71f80630c4832fcaa89da6b8eba5c1be3bb",
  "give-client-api": "5cd1199253189b9d88b98a22364fc7707b206c1a23974a507aaee426bdfbcce5",
  "give-client-plugin": "3555971156ec8cc1b41e1af5e3f9691c174b9074fc4d523288e3d038ffd4ef2f",
};
function fundingGraph(graph, sdk, account="give", hashes=fundingHashes) {
  const crates = {}, targets = {};
  for (const [name, manifestSha256] of Object.entries(hashes)) {
    const key = name.replace(account, "tickets");
    const target = sdk[key];
    targets[name] = {
      source: target.source.replace("tickets", account),
      manifestSha256,
    };
    if (name === account+"-pkg") continue;
    const unit = graph.crates[key];
    failUnless(unit && pinned(target, unit.manifestSha256), "Cargo SDK unit mismatch: " + key);
    const externs = {};
    for (const [alias, path] of Object.entries(unit.externs)) {
      if (path.startsWith("@")) {
        externs[alias.replace("tickets", account)] = path.replace("tickets", account);
      } else externs[alias] = path;
    }
    crates[name] = { ...unit, externs, manifestSha256 };
  }
  return { crates, targets };
}
export async function resolveUnits(project, graph, tools) {
  failUnless(
    !graph.incomplete && graph.version === 1 && graph.target === target,
    "Incompatible Cargo SDK.",
  );
  // Targets bind the source layout to the external SDK dependency graph.
  // Resolve no user-supplied ../ paths in the compiler's virtual filesystem.
  const sdk = JSON.parse(text.decode(await read("targets.json")));
  const manifest = JSON.parse(text.decode(project.get("pside.json")));
  const native = manifest.cargo === nativeProfile;
  const funding = native || manifest.cargo === fundingProfile;
  const account = native ? nativeName(manifest.components.find(c=>c.role==="service").account) : funding ? "give" : "tickets";
  const baselines = JSON.parse(text.decode(await read("workspace.json")));
  let docsForProfile = baselines[account], hashes;
  if(native) {
    const data=await nativeManifests(account,baselines);
    docsForProfile=data.docs;
    hashes=Object.create(null);
    hashes[account+"-pkg"]=await sha(data.project.get("Cargo.toml"));
    for(const [path,doc] of Object.entries(docsForProfile))
      hashes[doc.package.name]=await sha(data.project.get(path));
  }
  const { crates, targets } = funding
    ? fundingGraph(graph, sdk, account, hashes)
    : { crates: graph.crates, targets: sdk };
  const names = Object.keys(crates).sort();
  const sdkNames = Object.keys(graph.crates);
  failUnless(
    sdkNames.length === 7 &&
      [
        "tickets-core",
        "tickets",
        "r-tickets",
        "verify-tkt",
        "tickets-client-api",
        "tickets-client-plugin",
        "tickets-cli-view",
      ].every((n) => sdkNames.includes(n)),
    "Incomplete Cargo dependency graph.",
  );
  const paths = ["Cargo.toml", ...names.map((k) => manifestName(crates[k]))];
  for (const p of paths) failUnless(project.has(p), "Missing " + p);
  const [pkg, ...docs] = tools.manifests(
    paths.map((p) => text.decode(project.get(p))),
  );
  const pkgName = account+"-pkg";
  const pkgTarget = targets[pkgName];
  failUnless(
    pkg.package?.name === pkgName &&
      pkg.package.metadata?.psibase?.services?.join(",") ===
        (funding ? account : "tickets,verify-tkt"),
    "Expected the " + pkgName + " service package.",
  );
  failUnless(
    project.has(pkgTarget.source) &&
      pkg.lib?.path === pkgTarget.source &&
      pinned(sdk["tickets-pkg"], graph.packageManifestSha256) &&
      (await sha(project.get("Cargo.toml"))) === pkgTarget.manifestSha256,
    "Missing package source or changed root manifest. Resolve a new Cargo lock.",
  );
  const loaded = new Map();
  const extend = localResolver(project, tools, graph, docsForProfile, loaded);
  for (const [i, name] of names.entries()) {
    const unit = { ...crates[name], externs: { ...crates[name].externs } },
      doc = docs[i],
      path = manifestName(unit);
    failUnless(
      doc.package?.name === name,
      "Package name differs from the pinned graph in " + path,
    );
    failUnless(
      pinned(targets[name], unit.manifestSha256),
      "Manifest changed in " +
        path +
        ". Resolve a new dependency lock before building.",
    );
    failUnless(
      !doc.package.build && !project.has(unit.root + "/build.rs"),
      "Project build scripts are outside this locked profile.",
    );
    const entry = safePath(targets[name].source);
    failUnless(
      doc.lib?.path === "../".repeat(unit.root.split("/").length) + entry,
      "Unexpected library path in " + path,
    );
    failUnless(project.has(entry), "Missing Rust entry point " + entry);
    const dependencies = [];
    if ((await sha(project.get(path))) !== targets[name].manifestSha256)
      extend(doc, unit, path);
    // Each funding manifest may use a strict subset of the locked externs.
    // Never pass the full plugin dependency pack to an app by default.
    if (funding) {
      const externs = {};
      for (const dep of Object.keys(doc.dependencies || {})) {
        const alias = dep.replaceAll("-", "_");
        failUnless(Object.hasOwn(unit.externs, alias), "Unresolved dependency " + dep + " in " + path);
        externs[alias] = unit.externs[alias];
      }
      unit.externs = externs;
    }
    for (const [alias, file] of Object.entries(unit.externs)) {
      if (file.startsWith("@")) {
        const dep = file.slice(1);
        failUnless(
          loaded.has(dep) || (Object.hasOwn(crates, dep) &&
            Object.hasOwn(doc.dependencies || {}, dep)),
          "Unresolved local dependency " + dep + " in " + path,
        );
        dependencies.push(dep);
      } else
        failUnless(
          graph.files.some((f) => f.path === "/deps/" + file),
          "The SDK does not provide " + alias + " for " + name,
        );
    }
    loaded.set(name, {
      ...unit,
      name,
      dependencies,
      entry,
      package: doc.package,
    });
  }
  const done = new Map(),
    active = new Set();
  const plan = (name) => {
    if (done.has(name)) return;
    failUnless(!active.has(name), "Dependency cycle at " + name);
    active.add(name);
    const spec = loaded.get(name);
    for (const child of spec.dependencies) plan(child);
    active.delete(name);
    done.set(name, spec);
  };
  names.forEach(plan);
  return done;
}
// Hints only affect the first attempt. No SDK file is deleted or hidden.
// The compiler and nested macros use a synchronous WASI filesystem. On
// demand for a deferred file, discard this attempt (including its writable
// filesystem) and restart once with the complete verified dependency set.
export async function withCargoInputs(build, log, observe, readHints = read) {
  if (observe) return build({ observe });
  let hints;
  try {
    hints = JSON.parse(text.decode(await readHints("prefetch.json")));
  } catch {
    return build({});
  }
  if (!Array.isArray(hints) || !hints.length) return build({});
  const attempt = { prefetch: new Set(hints) };
  try {
    const result = await build(attempt);
    if (!attempt.missing) return result;
  } catch (error) {
    if (!attempt.missing) throw error;
  }
  log("Cargo  Loading the full SDK for " + attempt.missing);
  return build({});
}

export function mountInput(fs, file, data, attempt) {
  const { path, size, sha256 } = file;
  fs.writeFile(path, data ?? new Uint8Array());
  if (data && !attempt.observe) return;
  const entry = fs.get(path);
  if (!data) entry.deferredSize = size;
  const demand = () => {
    if (!data) {
      attempt.missing ??= path;
      throw Error("Deferred SDK input " + path);
    }
    attempt.observe(sha256, path);
    Object.defineProperty(entry, "data", { value: data, writable: true });
    return data;
  };
  Object.defineProperty(entry, "data", {
    configurable: true,
    get: () => entry.statOnly ? { byteLength: size } : demand(),
    set(value) {
      demand();
      entry.data = value;
    },
  });
}
async function mount(fs, graph, projectRoot, attempt) {
  for (const lib of bootstrap)
    fs.writeFile(
      "/sysroot/lib/rustlib/" + target + "/lib/" + lib,
      await bytes("rust/" + lib),
    );
  // Bounded reads avoid retaining a second copy of the entire SDK.
  const queue = graph.files.slice();
  const paths = new Set();
  await Promise.all(
    Array.from({ length: 4 }, async () => {
      while (queue.length) {
        const file = queue.shift();
        const { path, sha256, size } = file;
        failUnless(
          /^\/(sysroot|work|deps)\//.test(path) &&
            !path.startsWith(projectRoot + "/") &&
            !paths.has(path) &&
            Number.isSafeInteger(size) && size >= 0 &&
            /^[0-9a-f]{64}$/.test(sha256),
          "Bad SDK file entry " + path,
        );
        safePath(path.slice(1));
        paths.add(path);
        if (attempt.prefetch && !attempt.prefetch.has(sha256)) {
          mountInput(fs, file, null, attempt);
          continue;
        }
        const raw = await read("files/" + sha256);
        failUnless(
          raw.length === size && (await sha(raw)) === sha256,
          "Damaged Cargo SDK input " + path,
        );
        mountInput(fs, file, raw, attempt);
      }
    }),
  );
}

// Only these files enter the compiler filesystem. The preview cache uses
// exactly the same predicate, including files read by Rust macros.
export const isCargoSource = (path) =>
  /^(?:Cargo\.toml$|pside\.(?:json|lock)$|dependencies\.lock$|[a-z][a-z0-9]*_package\.rs$|tests\/.+\.rs$|(?:services|shared|client|cli|core|verify|service|query-service|client-plugin|cli-view|libraries|deps)\/)/.test(
    path,
  );
export async function loadClang(load = bytes) {
  const clang = await load("cpp/clang.wasm");
  failUnless(
    (await sha(clang)) === text.decode(await load("cargo/clang.sha256")).trim(),
    "Incorrect clang.wasm for the mixed-language SDK.",
  );
  return clang;
}
export async function cargoDriver(project, log = () => {}, attempt = {}, cache, debugCrates) {
  // A debug build has a separate driver lifetime. It can never read or write
  // release cache entries, even if a caller accidentally passed a cache.
  if (debugCrates) cache = undefined;
  const tools = await cargoTools();
  const graph = JSON.parse(text.decode(await read("manifest.json")));
  const units = await resolveUnits(project, graph, tools);
  const settings=JSON.parse(text.decode(project.get("pside.json")));
  const account=settings.cargo===nativeProfile ? nativeName(settings.components.find(c=>c.role==="service").account) : settings.cargo===fundingProfile?"give":"tickets";
  const funding=account!=="tickets";
  const projectRoot = funding ? "/work/"+account[0].toUpperCase()+account.slice(1) : root;
  return lockedDriver({
    project, projectRoot, graph, units, tools, log, attempt, cache, debugCrates, account,
  });
}

// Use the same sandbox, toolchain verification, proc-macro host and linker
// for additional SDK profiles. The trusted profile resolves the unit graph
// and selects the files visible to rustc before calling this entry point.
export function canShareCompiler(host) {
  return !!host.process?.versions?.v8 ||
    /\b(?:Chrome|Chromium)\/\d+/.test(host.navigator?.userAgent ?? "");
}

export async function lockedDriver({
  project, projectRoot, graph, units, tools, log, attempt = {}, cache, debugCrates,
  account, source = isCargoSource,
}) {
  const funding = account !== "tickets";
  const fs = volume();
  const count = attempt.prefetch
    ? graph.files.filter(f => attempt.prefetch.has(f.sha256)).length
    : graph.files.length;
  log("Cargo  Loading " + count + " of " + graph.files.length + " locked SDK inputs");
  const [, compilerBytes] = await Promise.all([
    mount(fs, graph, projectRoot, attempt),
    bytes("rust/rustc.wasm").then(async (b) => {
      failUnless(
        (await sha(b)) === graph.compilerSha256,
        "Incorrect rustc.wasm for these rlibs.",
      );
      return b;
    }),
  ]);
  // V8 can safely reuse the compiled compiler within a pass. On WebKit,
  // sharing one module across LLVM jobs can crash the worker during linking,
  // even before the second API pass. Give other engines their own module
  // per crate, keeping the exact same verified bytes, flags and file system.
  const reuseModule = canShareCompiler(globalThis);
  let compiler, dispatch = false;
  let width = debugCrates || attempt.observe ? 1 : buildThreads();
  const workspace = tools.manifests([
    text.decode(fs.readFile("/work/Cargo.toml")),
  ])[0].workspace;
  const version = workspace.package.version;
  for (const [name, data] of project)
    if (source(name)) fs.writeFile(projectRoot + "/" + safePath(name), data);
  const externs = new Map();
  const dependencies = new Map();
  async function rustc({
    name,
    dir,
    entry,
    type,
    output,
    deps = {},
    cfg = [],
    description = "",
    edition = "2021",
    pkgVersion = version,
    outDir = "/out",
  }) {
    const crate = name.replaceAll("-", "_");
    const parts = pkgVersion.split(".");
    const kv = {
      RUST_SYSROOT: "/sysroot",
      TMPDIR: "/tmp",
      PSISERVE_WASM_CWD: dir,
      PWD: dir,
      HOME: "/work",
      LANG: "C",
      CARGO: "/sdk/cargo",
      RUSTC: "/sdk/rustc",
      RUSTC_BOOTSTRAP: "1",
      CARGO_CRATE_NAME: crate,
      CARGO_MANIFEST_DIR: dir,
      CARGO_MANIFEST_PATH: dir + "/Cargo.toml",
      CARGO_PKG_NAME: name,
      CARGO_PKG_VERSION: pkgVersion,
      CARGO_PKG_DESCRIPTION: description,
      CARGO_PKG_VERSION_MAJOR: parts[0],
      CARGO_PKG_VERSION_MINOR: parts[1],
      CARGO_PKG_VERSION_PATCH: parts[2],
      CARGO_PKG_VERSION_PRE: "",
      CARGO_PKG_AUTHORS: "",
      CARGO_PKG_REPOSITORY: workspace.package.repository ?? "",
      SOURCE_DATE_EPOCH: "946684800",
      OUT_DIR: outDir,
      TARGET: target,
      HOST: target,
      PROFILE: "release",
    };
    const debug = debugCrates?.has(name);
    const args = [
      "rustc",
      "--sysroot",
      "/sysroot",
      "--edition=" + edition,
      "--target=" + target,
      "-Zwasm-proc-macros",
      "--crate-name",
      crate,
      "--crate-type",
      type,
      "-Clink-arg=--import-undefined",
      // A debug session needs conventional object files throughout the local
      // graph so that stepping into another crate keeps its original layout.
      ...(debugCrates
        ? ["-Ccodegen-units=1", "-Cembed-bitcode=no", ...(debug
            ? ["-Copt-level=0", "-Cdebuginfo=2", "-Cdwarf-version=4", "-Cstrip=none"]
            : ["-Copt-level=s", "-Cstrip=symbols"])]
        : rustReleaseFlags(type)),
      "-Cpanic=abort",
      "--color=never",
      "-Ldependency=/deps",
      "-Ldependency=/out",
    ];
    const inputs = new Set();
    if (entry.startsWith("/out/")) inputs.add(entry);
    for (const feature of cfg) args.push("--cfg", feature);
    for (const alias of Object.keys(deps).sort()) {
      const src = deps[alias];
      const file = src.startsWith("@")
        ? externs.get(src.slice(1))
        : "/deps/" + src;
      failUnless(file && fs.readFile(file), "No " + alias + " for " + name);
      if (file.startsWith("/out/")) {
        inputs.add(file);
        for (const dep of dependencies.get(file)) inputs.add(dep);
      }
      args.push("--extern", alias + "=" + file);
    }
    args.push(entry, "-o", output);
    const job = compilerVolume(fs, inputs);
    const env = Object.entries(kv).map((a) => a.join("="));
    const compile = async (tracing) => {
      log("rustc  " + name + " · " + type + (!debugCrates && type === "cdylib" ? " · linker LTO" : ""));
      const module = await (reuseModule
        ? (compiler ??= WebAssembly.compile(compilerBytes))
        : WebAssembly.compile(compilerBytes));
      const result = await compilerTask(async () => {
        try {
          if (dispatch && width > 1) {
            const data = await isolatedRustc(module, job, args, env, output, attempt, tracing);
            if (data) return data;
            if (width > 1) log("Cargo  Compiler workers unavailable. Continuing serially.");
            width = 1;
          }
          execute(module, job, args, env, true);
        } catch (e) {
          throw Error(name + "\n" + e.message, { cause: e });
        }
      });
      const data = result ?? job.readFile(output);
      failUnless(!attempt.missing && data?.length, "rustc did not produce " + output);
      if (type !== "rlib")
        failUnless(WebAssembly.validate(data), "Invalid Wasm output for " + name);
      return data;
    };
    const data = cache
      ? await cache.rustc({ fs: job, root: projectRoot, args, env, entry, output, name }, compile)
      : await compile();
    if (type === "rlib") {
      fs.writeFile(output, data);
      externs.set(name, output);
      dependencies.set(output, inputs);
    }
    return data;
  }
  const wrapper = await read("service.rs");
  return {
    root: projectRoot,
    units,
    fs,
    tools,
    // Release the previous pass before compiling the regenerated API.
    nextPass() {
      compiler = undefined;
    },
    // A compile publishes its rlib only on success. The dependency closure
    // and stable assembly order are the same with or without workers.
    async batch(items, start, needs = () => []) {
      const limit = Math.min(width, items.length);
      if (!limit) return [];
      dispatch = limit > 1;
      if (dispatch) log("Cargo  Up to " + limit + " compiler workers");
      try { return await schedule(items, limit, needs, start); }
      finally { dispatch = false; }
    },
    libraries(names) {
      return this.batch(names, name => this.compile(name), name =>
        Object.values(units.get(name).externs ?? {})
          .filter(path => path.startsWith("@")).map(path => path.slice(1)));
    },
    compile(name, type = "rlib", cfg) {
      const unit = units.get(name);
      failUnless(
        unit &&
          (unit.types.includes(type) ||
            (type === "rlib" && unit.types.includes("lib"))),
        "Unexpected target " + name + " · " + type,
      );
      return rustc({
        name,
        dir: projectRoot + "/" + unit.root,
        entry: projectRoot + "/" + unit.entry,
        type,
        description: unit.package.description,
        edition: unit.edition,
        pkgVersion: unit.pkgVersion,
        outDir: unit.outDir,
        deps: unit.externs,
        cfg: cfg ?? unit.cfg,
        output:
          "/out/" +
          (type === "rlib"
            ? "lib" + name.replaceAll("-", "_") + ".rlib"
            : name + ".wasm"),
      });
    },
    helper(name, source, deps) {
      const entry = "/out/" + name + ".rs";
      fs.writeFile(entry, source);
      return rustc({
        name,
        dir: "/out",
        entry,
        type: "cdylib",
        output: "/out/" + name + ".wasm",
        deps,
      });
    },
    package() {

      return rustc({
        name: account + "-pkg",
        dir: projectRoot,
        entry: projectRoot + "/" + account + "_package.rs",
        type: "rlib",
        output: "/out/lib" + account + "_pkg.rlib",
        deps: {
          [account]: "@" + account,
          ["r_" + account]: "@r-" + account,
          ...(funding ? {} : { verify_tkt: "@verify-tkt" }),
          psibase_user_workspace_hack:
            graph.crates.tickets.externs.psibase_user_workspace_hack,
        },
      });
    },
    async service(name) {
      const wasm = await this.helper("wrap_" + name.replaceAll("-", "_"), wrapper, {
        service: "@" + name,
      });
      log("Link  " + name + " · service ABI");
      const linked = tools.service(wasm, !!debugCrates);
      failUnless(
        WebAssembly.validate(linked),
        "Invalid linked service " + name,
      );
      return linked;
    },
  };
}

// Shared with the offline SDK maintainer tool.
export { execute, volume };
