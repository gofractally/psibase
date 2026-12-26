// Maintainer only. Build App Store's extra dependency libraries using the
// existing SDK and its own rustc.wasm. Never install the application crates.
import { readFile, readdir, writeFile, mkdir } from "node:fs/promises";
import { resolve, join } from "node:path";
import { fileURLToPath } from "node:url";
import { cargoTools, lockedDriver, sha } from "./cargo-driver.mjs";
import { bytes } from "./sdk/input.mjs";

const user = resolve(
  process.argv[2] ?? fileURLToPath(new URL("../../", import.meta.url)),
);
const out = fileURLToPath(new URL("sdk/store-rust/", import.meta.url));
const tools = await cargoTools();
const base = await bytes("cargo/manifest.json");
const supplement = await bytes("cargo/app-rust.json");
const graph = JSON.parse(new TextDecoder().decode(base));
const apps = JSON.parse(new TextDecoder().decode(supplement));
const profile = {
  format: 1,
  manifest: await sha(base),
  supplement: await sha(supplement),
  files: [],
  units: [],
};
if (apps.manifest !== profile.manifest)
  throw Error("Mismatched SDK Rust profile");
for (const name of ["ipfs_core", "psibase_client_plugin"]) {
  const file = apps.files.find((f) => f.path === "/deps/lib" + name + ".rlib");
  if (!file) throw Error("Missing " + name);
  graph.files.push(file);
}
const units = new Map(),
  project = new Map(),
  libs = new Map();
function external(alias) {
  if (alias === "psibase_client_plugin" || alias === "ipfs_core")
    return "lib" + alias + ".rlib";
  const matches = graph.files.filter(
    ({ path: p }) =>
      p === "/deps/lib" + alias + ".rlib" ||
      (p.startsWith("/deps/lib" + alias + "-") && p.endsWith(".rlib")) ||
      (p.startsWith("/deps/" + alias + "-") && p.endsWith(".wasm")),
  );
  if (matches.length !== 1)
    throw Error("Expected one SDK dependency for " + alias);
  return matches[0].path.slice(6);
}
async function describe(dir) {
  const raw = await readFile(join(dir, "Cargo.toml"));
  const [doc] = tools.manifests([raw.toString()]);
  const externs = {};
  for (const dep of Object.keys(doc.dependencies).sort()) {
    const alias = dep.replaceAll("-", "_");
    externs[alias] = libs.get(dep) ?? external(alias);
  }
  return { raw, doc, externs };
}
for (const root of [
  "Ipfs/service",
  "Ipfs/query-service",
  "Profiles/core",
  "Profiles/service",
]) {
  const dir = join(user, root);
  const { raw, doc, externs } = await describe(dir);
  project.set(root + "/Cargo.toml", raw);
  for (const path of (
    await readdir(join(dir, "src"), { recursive: true })
  ).sort()) {
    if (path.endsWith(".rs"))
      project.set(
        root + "/src/" + path,
        await readFile(join(dir, "src", path)),
      );
  }
  units.set(doc.package.name, {
    root,
    entry: root + "/src/lib.rs",
    externs,
    package: doc.package,
    types: ["rlib"],
  });
  libs.set(doc.package.name, "@" + doc.package.name);
}
const driver = await lockedDriver({
  project,
  projectRoot: "/work/sdk",
  graph,
  units,
  tools,
  log: console.log,
  source: () => true,
});
await mkdir(out, { recursive: true });
for (const name of units.keys()) {
  const data = await driver.compile(name);
  const file = "lib" + name.replaceAll("-", "_") + ".rlib";
  const sha256 = await sha(data);
  await writeFile(join(out, sha256), data);
  profile.files.push({ path: "/deps/" + file, sha256, size: data.length });
  libs.set(name, file);
  console.log(file, sha256, data.length);
}
for (const root of [
  "service",
  "query-service",
  "client-plugin/api",
  "client-plugin",
]) {
  const { raw, doc, externs } = await describe(join(user, "AppStore", root));
  const name = doc.package.name;
  profile.units.push({ name, root, manifest: await sha(raw), externs });
  libs.set(name, "@" + name);
}
await writeFile(
  join(out, "manifest.json"),
  JSON.stringify(profile, null, 2) + "\n",
);
