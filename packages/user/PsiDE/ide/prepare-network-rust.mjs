// Maintainer-only extension of the locked Cargo graph. Resolve the
// application units from their source manifests; only external libraries
// are linked into the SDK, never the service or plugin being verified.
import { readFileSync, writeFileSync, readdirSync } from "node:fs";
import { join, resolve, basename } from "node:path";
import { fileURLToPath } from "node:url";
import { cargoTools, lockedDriver, sha } from "./cargo-driver.mjs";
const here = fileURLToPath(new URL("./", import.meta.url));
const tree = process.argv[2]
  ? resolve(process.argv[2], "packages")
  : resolve(here, "../../..");
const sdk = join(here, "sdk/cargo");
const read = (p) => new Uint8Array(readFileSync(p));
const graph = JSON.parse(readFileSync(join(sdk, "manifest.json"), "utf8"));
const base = read(join(sdk, "app-rust.json"));
const additions = JSON.parse(new TextDecoder().decode(base));
const tools = await cargoTools();
const manifest = (bytes) =>
  tools.manifests([new TextDecoder().decode(bytes)])[0];
const profile = { format: 1, base: await sha(base), files: [], apps: {} };
const project = new Map(),
  units = new Map(),
  libraries = new Map();
const available = graph.files
  .filter((f) => f.path.startsWith("/deps/"))
  .map((f) => basename(f.path));
for (const dep of additions.files) {
  if (
    ![
      "/deps/libpsibase_client_plugin.rlib",
      "/deps/libipfs_client_api.rlib",
      "/deps/libxfiles_client_api.rlib",
    ].includes(dep.path)
  )
    continue;
  graph.files.push(dep);
  libraries.set(basename(dep.path).slice(3, -5), basename(dep.path));
}
function external(alias) {
  if (libraries.has(alias)) return libraries.get(alias);
  const candidates = available.filter(
    (p) =>
      p === "lib" + alias + ".rlib" ||
      (p.startsWith("lib" + alias + "-") && p.endsWith(".rlib")) ||
      (p.startsWith(alias + "-") && p.endsWith(".wasm")),
  );
  if (candidates.length !== 1)
    throw Error("Expected one dependency for " + alias);
  return candidates[0];
}
const canonical = (name) => name.replaceAll("-", "_");
function resolveDeps(doc, local) {
  const result = {};
  for (const name of Object.keys(doc.dependencies ?? {}).sort()) {
    const dep = doc.dependencies[name].package ?? name;
    result[canonical(name)] = local.has(dep)
      ? "@" + dep
      : external(canonical(dep));
  }
  return result;
}
function library(root, stub = false) {
  const dir = join(tree, root);
  for (const p of readdirSync(dir, { recursive: true }).sort()) {
    if (
      p === "Cargo.toml" ||
      (p.startsWith("src/") && p.endsWith(".rs")) ||
      p === "schema.bin"
    )
      project.set(root + "/" + p, read(join(dir, p)));
  }
  const doc = manifest(project.get(root + "/Cargo.toml"));
  const name = doc.package.name;
  // The workspace hack's lib.rs is an empty stub. Its sole native purpose
  // is feature unification already handled by the locked SDK.
  const externs = stub ? {} : resolveDeps(doc, units);
  units.set(name, {
    root,
    entry: root + "/src/lib.rs",
    types: ["rlib"],
    package: doc.package,
    externs,
  });
}
library("user/ClientPicture");
library("user/Profiles/client-plugin/api");
library("system/system-workspace-hack", true);
library("system/Roles/core");
library("system/Roles/service");
library("system/Roles/client-plugin/api");
const driver = await lockedDriver({
  projectRoot: "/work/libraries",
  graph,
  project,
  tools,
  units,
  source: () => true,
  log: console.log,
});
for (const name of units.keys()) {
  const data = await driver.compile(name);
  const file = "lib" + canonical(name) + ".rlib";
  const sha256 = await sha(data);
  writeFileSync(join(sdk, "files", sha256), data);
  libraries.set(canonical(name), file);
  profile.files.push({ path: "/deps/" + file, sha256, size: data.length });
}
const services = ["service", "query-service"],
  client = ["client-plugin/api", "client-plugin"],
  withCli = [...client, "cli-view"];
const apps = [
  ["user/Nft", "nft", [...services, ...client]],
  [
    "user/Tokens",
    "tokens",
    ["core", ...services, "client-plugin/error-enum-shim", ...withCli],
    "live",
  ],
  ["user/Tokens", "terms", ["core", "terms", "terms-service"]],
  ["system/Accounts", "accounts", withCli, "query"],
  [
    "system/MultiAuth",
    "auth-multi",
    ["core", ...services, ...withCli],
    "query",
  ],
];
for (const [dir, account, roots, live] of apps) {
  const app = (profile.apps[account] = {
    path: dir,
    dir: basename(dir),
    units: [],
    live,
    additional: [],
  });
  if (account === "terms")
    app.additional = ["terms.js", "terms-logic.js", "terms.css"].map(
      (name) => "terms/assets/" + name,
    );
  if (account === "tokens")
    app.additional = ["errors", "logic", "standing"].map(
      (name) => "plugin/src/" + name + ".rs",
    );
  if (account === "accounts")
    app.additional = [
      "src/Accounts.cpp",
      "src/RAccounts.cpp",
      ...["Accounts", "AccountIndex", "RAccounts"].map(
        (name) => "include/services/system/" + name + ".hpp",
      ),
    ];
  const local = new Set();
  for (const root of roots) {
    const raw = read(join(tree, dir, root, "Cargo.toml"));
    const doc = manifest(raw),
      name = doc.package.name;
    const externs = resolveDeps(doc, local);
    app.units.push({ name, root, externs, manifest: await sha(raw) });
    local.add(name);
  }
  const required = new Set();
  function add(dep) {
    if (required.has(dep) || !dep) return;
    const file = "/deps/" + dep;
    if (![...profile.files, ...additions.files].some((f) => f.path === file))
      return;
    required.add(dep);
    for (const [name, unit] of units) {
      if (libraries.get(canonical(name)) !== dep) continue;
      for (const transitive of Object.values(unit.externs))
        add(
          transitive.startsWith("@")
            ? libraries.get(canonical(transitive.slice(1)))
            : transitive,
        );
    }
    if (dep === "libipfs_client_api.rlib") add("libxfiles_client_api.rlib");
  }
  for (const unit of app.units)
    for (const dep of Object.values(unit.externs)) add(dep);
  app.files = [...required].sort().map((name) => "/deps/" + name);
}
// The base C++ service pack lacks the HTTP query and service validation
// helpers. Store the matching platform source, not host object files.
profile.cpp = [];
for (const name of [
  "HttpUtil.hpp",
  "HttpHeaders.cpp",
  "Rpc.cpp",
  "schema.cpp",
]) {
  const data = read(resolve(tree, "../libraries/psibase/common/src", name));
  const sha256 = await sha(data);
  writeFileSync(join(sdk, "files", sha256), data);
  profile.cpp.push({ name, sha256, size: data.length });
}
writeFileSync(
  join(sdk, "network-rust.json"),
  JSON.stringify(profile, null, 2) + "\n",
);
