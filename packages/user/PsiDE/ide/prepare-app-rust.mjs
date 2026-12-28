// SDK maintainer step only. Publish *dependency* rlibs and the test chain's
// reference ledger, never application binaries. The compiler, linker and all
// target libraries use the same Wasm runtime as the interactive build.
import { execFileSync } from "node:child_process";
import {
  existsSync,
  mkdtempSync,
  readFileSync,
  readdirSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { homedir, tmpdir } from "node:os";
import { basename, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { cargoTools, lockedDriver, sha } from "./cargo-driver.mjs";

const here = fileURLToPath(new URL("./", import.meta.url));
const sdk = join(here, "sdk/cargo");
const user = resolve(here, "../..");
// Older SDKs predate the standard library's preopen scan. Install the same
// no-filesystem answers used by the live host before generating SDK locks.
const runner = join(here, "sdk/test-chain.mjs");
const runtime = readFileSync(runner, "utf8");
if (
  !runtime.includes("fd_prestat_get:") ||
  !runtime.includes("fd_prestat_dir_name:")
) {
  const marker = "      fd_write: () => 8,";
  if (!runtime.includes(marker) || runtime.includes("fd_prestat_"))
    throw Error(
      "Unrecognized test chain host. Check its WASI preopen imports.",
    );
  const answer = readFileSync(join(here, "chain-runtime.mjs"), "utf8").match(
    /^      \/\/ The Wasm Rust standard library probes[^]*?fd_write: \(\) => 8,/m,
  )?.[0];
  if (!answer)
    throw Error("Missing WASI preopen handlers in the live test host.");
  writeFileSync(runner, runtime.replace(marker, answer));
}
const tools = await cargoTools();
const read = (path) => new Uint8Array(readFileSync(path));
const base = read(join(sdk, "manifest.json"));
const graph = JSON.parse(new TextDecoder().decode(base));
const profile = { format: 1, manifest: await sha(base), files: [], apps: {} };
const project = new Map(),
  units = new Map();
const projectRoot = "/work/sdk";
const registry = join(
  process.env.CARGO_HOME || join(homedir(), ".cargo"),
  "registry/cache",
);
const lock = tools.manifests([
  readFileSync(join(user, "Cargo.lock"), "utf8"),
])[0];
const scratch = mkdtempSync(join(tmpdir(), "pside-app-sdk-"));
// A separate namespace prevents the SDK's imported API rlibs from
// shadowing the same app's local crates when compiling its own source.
const local = new Map();
const names = graph.files
  .filter((f) => f.path.startsWith("/deps/"))
  .map((f) => basename(f.path));
function dependency(name) {
  const found = names.filter(
    (path) =>
      (path.startsWith("lib" + name + "-") && path.endsWith(".rlib")) ||
      path === "lib" + name + ".rlib" ||
      (path.startsWith(name + "-") && path.endsWith(".wasm")),
  );
  if (found.length !== 1)
    throw Error("Expected one SDK dependency for " + name);
  return found[0];
}
function inputs(dir, root, filter) {
  for (const path of readdirSync(dir, { recursive: true }).sort())
    if (filter(path)) project.set(root + "/" + path, read(join(dir, path)));
}
function library(dir, root, deps, features = [], options = {}) {
  const manifest = readFileSync(join(dir, "Cargo.toml"), "utf8");
  const pkg = tools.manifests([manifest])[0].package;
  inputs(
    dir,
    root,
    (p) =>
      p === "Cargo.toml" || (p.startsWith("src/") && /\.(rs|md|txt)$/.test(p)),
  );
  const externs = {};
  for (const name of deps) externs[name] = local.get(name) ?? dependency(name);
  const cfg = features.map((feature) => 'feature="' + feature + '"');
  units.set(pkg.name, {
    root,
    entry: root + "/src/lib.rs",
    package: pkg,
    types: ["rlib"],
    edition: typeof pkg.edition === "string" ? pkg.edition : "2021",
    pkgVersion: typeof pkg.version === "string" ? pkg.version : undefined,
    cfg,
    externs,
    ...options,
  });
  local.set(pkg.name.replaceAll("-", "_"), "@" + pkg.name);
}
async function crate(name, version) {
  const spec = lock.package.find(
    (pkg) => pkg.name === name && pkg.version === version,
  );
  const file = name + "-" + version;
  for (const registryId of readdirSync(registry).sort()) {
    const path = join(registry, registryId, file + ".crate");
    if (!existsSync(path) || (await sha(read(path))) !== spec?.checksum)
      continue;
    execFileSync("tar", ["-xzf", path, "-C", scratch]);
    return join(scratch, file);
  }
  throw Error(
    "Missing verified Cargo archive for " +
      file +
      ". Run cargo fetch --locked first.",
  );
}

try {
  library(
    resolve(user, "../../rust/psibase_client_plugin"),
    "platform",
    ["psio", "paste", "ratatui"],
    ["view"],
  );
  project.set(
    "platform/apps.txt",
    read(resolve(user, "../../rust/psibase_client_plugin/apps.txt")),
  );
  inputs(
    resolve(user, "../../rust/psibase_names/src"),
    "psibase_names/src",
    (p) => /\.(rs|bin)$/.test(p),
  );
  library(
    await crate("sha1", "0.10.6"),
    "sha1",
    ["cfg_if"],
    ["default", "std"],
  );
  units.get("sha1").externs.digest = "libdigest-0ba5633417ab635b.rlib";
  library(join(user, "Ipfs/core"), "Ipfs/core", [
    "sha2",
    "brotli",
    "psio",
    "serde_json",
  ]);
  for (const app of ["Ai", "AppStore", "Git", "Github"])
    library(join(user, app + "/client-plugin/api"), app + "/api", [
      "psio",
      "psibase_client_plugin",
    ]);
  project.set(
    "AppStore/api/schema.bin",
    read(join(user, "AppStore/client-plugin/api/schema.bin")),
  );
  library(resolve(user, "../local/XFiles/client/api"), "XFiles/api", [
    "psio",
    "psibase_client_plugin",
  ]);
  library(join(user, "Ipfs/client-plugin/api"), "Ipfs/api", [
    "psio",
    "psibase_client_plugin",
    "xfiles_client_api",
    "sha2",
  ]);
  library(
    join(user, "Tickets/core"),
    "Tickets/core",
    ["psio", "psibase", "serde", "psibase_user_workspace_hack"],
    [],
    { entry: "Tickets/shared/tickets_types.rs" },
  );
  inputs(join(user, "Tickets/shared"), "Tickets/shared", (p) =>
    p.endsWith(".rs"),
  );
  library(
    await crate("spin", "0.9.8"),
    "spin",
    [],
    ["mutex", "rwlock", "spin_mutex", "std"],
  );
  library(await crate("gimli", "0.32.3"), "gimli", [], ["read", "read-core"]);
  library(
    await crate("wasmparser", "0.228.0"),
    "wasmparser",
    ["bitflags"],
    ["features", "prefer-btree-collections", "simd", "std", "validate"],
  );
  units.get("wasmparser").cfg.push("core_error");
  library(
    await crate("wasmi_core", "2.0.5"),
    "wasmi_core",
    ["libm"],
    ["deterministic", "simd", "std"],
  );
  library(
    await crate("wasmi_collections", "2.0.5"),
    "wasmi_collections",
    [],
    ["prefer-btree-collections", "std"],
  );
  const ir = await crate("wasmi_ir", "2.0.5");
  // The upstream build script emits Rust sources, never target code.
  const helper = join(scratch, "emit-ir");
  execFileSync("rustc", ["--edition=2024", "build.rs", "-o", helper], {
    cwd: ir,
  });
  execFileSync(helper, [], {
    cwd: ir,
    env: { OUT_DIR: join(scratch, "ir"), CARGO_FEATURE_SIMD: "1" },
  });
  inputs(join(scratch, "ir"), "generated", (p) => p.endsWith(".rs"));
  library(ir, "wasmi_ir", ["wasmi_core"], ["simd", "std"], {
    outDir: projectRoot + "/generated",
  });
  library(
    await crate("wasmi", "2.0.5"),
    "wasmi",
    ["spin", "wasmi_core", "wasmi_ir", "wasmparser", "wasmi_collections"],
    [
      "deterministic",
      "portable-dispatch",
      "prefer-btree-collections",
      "simd",
      "stable",
      "std",
      "validate",
    ],
  );
  units.get("wasmi").cfg.push("wasmi_opt_size");
} finally {
  rmSync(scratch, { recursive: true, force: true });
}
const driver = await lockedDriver({
  projectRoot,
  graph,
  project,
  tools,
  units,
  log: console.log,
  source: () => true,
});
const supplemental = new Map();
async function publish(path, data) {
  const sha256 = await sha(data);
  const record = { path, sha256, size: data.length };
  writeFileSync(join(sdk, "files", sha256), data);
  profile.files.push(record);
}
for (const name of units.keys()) {
  const data = await driver.compile(name);
  const crateName = name.replaceAll("-", "_");
  const file = "lib" + crateName + ".rlib";
  await publish("/deps/" + file, data);
  supplemental.set(crateName, file);
}
for (const name of readdirSync(join(user, "PsiDE/test-chain/kit")).sort())
  if (/\.(z|json)$/.test(name))
    await publish(
      "/work/kit/" + name,
      read(join(user, "PsiDE/test-chain/kit", name)),
    );
await publish(
  "/work/Tickets/client/tickets_pass.rs",
  read(join(user, "Tickets/client/tickets_pass.rs")),
);
for (const [dir, roots] of Object.entries({
  Git: ["service", "query-service", "client-plugin/api", "client-plugin", "cli-view"],
  Github: ["client-plugin/api", "client-plugin", "cli-view"],
  PsiDE: ["test-chain", "client-plugin", "cli-view"],
})) {
  const app = (profile.apps[dir.toLowerCase()] = {
    units: [],
    dependencies: [],
  });
  const built = new Set();
  for (const root of roots) {
    const raw = read(join(user, dir, root, "Cargo.toml"));
    const manifest = tools.manifests([new TextDecoder().decode(raw)])[0];
    const name = manifest.package.name;
    const externs = {};
    for (const dep of Object.keys(manifest.dependencies).sort()) {
      const alias = dep.replaceAll("-", "_");
      externs[alias] = built.has(dep)
        ? "@" + dep
        : (supplemental.get(alias) ?? dependency(alias));
    }
    app.units.push({ name, root, externs, manifest: await sha(raw) });
    built.add(name);
  }
  const needed = new Set();
  function add(name) {
    if (needed.has(name)) return;
    const unit = units.get(name);
    if (!unit) throw Error("Unknown SDK dependency: " + name);
    needed.add(name);
    for (const dep of Object.values(unit.externs))
      if (dep.startsWith("@")) add(dep.slice(1));
  }
  for (const unit of app.units)
    for (const [alias, dep] of Object.entries(unit.externs))
      if (supplemental.get(alias) === dep) add(local.get(alias).slice(1));
  app.dependencies = [...needed]
    .map((n) => "/deps/lib" + n.replaceAll("-", "_") + ".rlib")
    .sort();
}
writeFileSync(
  join(sdk, "app-rust.json"),
  JSON.stringify(profile, null, 2) + "\n",
);
