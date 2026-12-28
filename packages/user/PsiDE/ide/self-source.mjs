// Extract an independent, credential-free project. Only this maintainer
// command knows where a checkout stores the different apps and libraries.
// Neither the browser nor psidk needs a psibase checkout to rebuild it.
import { join, resolve } from "node:path";
import { readFile } from "node:fs/promises";
import { createTree, home, readTree } from "./host.mjs";
import { siteSources, editorSources, editorContracts } from "./site-sources.mjs";
import { validateHost } from "./self-host.mjs";
import { safePath } from "./files.mjs";
const [app, destination, historyFile] = process.argv.slice(2);
const name = new Map([["git","Git"],["github","Github"],["pside","PsiDE"],["appstore","AppStore"]]).get(app);
if (!destination || !name)
  throw Error("Usage: node self-source.mjs git|github|pside|appstore NEW_PROJECT [HISTORY.json]");
const folder = resolve(home, "../..", name);
const files = new Map();
function insert(key, data) {
  if (files.has(safePath(key))) throw Error("Repeated source " + key);
  files.set(key, data);
}
const json = value => new TextEncoder().encode(JSON.stringify(value, null, 2) + "\n");
async function file(key, path = join(folder, key)) {
  insert(key, new Uint8Array(await readFile(path)));
}
async function tree(path, prefix) {
  for (const [key, bytes] of await readTree(path)) {
    // A native package build may already have staged the compiled plugin
    // here. Only the independent project's sources belong in its snapshot.
    if (prefix === "client-plugin" && key.startsWith("dist/")) continue;
    insert(prefix + "/" + key, bytes);
  }
}
const manifest = {
  name: app === "appstore" ? "App Store" : name, entry: app === "appstore" ? "ui/src/main.tsx" : app === "pside" ? "ui/desk.mts" : "ui/app.js",
  ...(["pside","appstore"].includes(app) ? {typescript:"strict"} : {}),
  selfHost: {format:1, app},
};
insert("pside.json", json(manifest));
await file("pside.lock", join(home, "sdk/self.lock"));
await file("README.md");
await file("LICENSE",join(home,"../../../../LICENSE"));
for (const path of ["psibase.json", "profile.json", "terms-of-service.md"])
  await file("release/" + path, join(folder,app === "appstore" ? "listing" : "",path));
const url = "https://github.com/gofractally/" + app;
const profile = JSON.parse(new TextDecoder().decode(files.get("release/profile.json")));
profile.links = {...profile.links, source:url};
files.set("release/profile.json", json(profile));
// Keep history usable on networks that restrict access to the events service.
const releases = [];
if (historyFile) {
  const history = JSON.parse(await readFile(historyFile,"utf8"));
  if (history.account !== app || !Array.isArray(history.releases)) throw Error("Invalid release history");
  for (const {version,label} of history.releases.slice(0,99)) {
    if (!/^bafybei[a-z2-7]{51}[aeimquy4]$/.test(version) || typeof label !== "string" ||
        label.length > 100 || releases.some(r=>r.version===version)) throw Error("Invalid release entry");
    releases.push({version,label});
  }
}
insert("release/appstore/developer.json", json({
  format:1, documentation:"README.md",
  repository:{url},
  releases,
}));
if (app !== "appstore") await tree(join(folder,"client-plugin"), "client-plugin");
if (app === "appstore") {
  const { exportAppStoreUI } = await import("./appstore-web-source.mjs");
  for (const [key,data] of await exportAppStoreUI(resolve(folder, "../.."))) insert(key,data);
  for (const root of ["service","query-service","client-plugin","client-plugin/api"]) {
    await file(root + "/Cargo.toml");
    await tree(join(folder,root,"src"),root + "/src");
  }
  await tree(join(folder,"approval"), "approval");
  await tree(join(folder,"listing/appstore"), "release/appstore");
  await file("STORE.md");
} else if (app === "pside") {
  // The strict editor sources import all three clients before the local
  // plugin has been compiled. Ship the pinned type contracts with the source.
  // The compiler checks PsiDE's own contract against its emitted plugin,
  // whose method comments come from Rust, not the curated catalog.
  const { comments } = await import("./client-schema.mjs");
  const docs = comments([...files.keys()]
    .filter(path => /^client-plugin\/(?:api\/)?src\/.+\.rs$/.test(path))
    .sort().map(path => new TextDecoder().decode(files.get(path))));
  const { accounts } = JSON.parse(await readFile(join(home,"sdk/client-api.json"), "utf8"));
  for (const account of ["git", "github", app]) {
    const { methods, types } = accounts[account];
    if (account === app)
      for (const method of methods)
        method.description = docs.get(method.interface + "/" + method.name) || "";
    insert("deps/" + account + "/client-api.json", json({ methods, types }));
  }
  for (const dir of ["cli-view","templates"]) await tree(join(folder,dir),dir);
  await file("starter_names.rs");
  await file("test-chain/Cargo.toml");
  await tree(join(folder, "test-chain/src"), "test-chain/src");
  await tree(join(home, "listing"), "release/appstore");
  await file("release/appstore/img/icon.svg", join(home, "mark.svg"));
  for (const path of [...siteSources.map(p => editorSources.get(p) ?? p), ...editorContracts, "offline-panel.mjs"])
    await file("ui/" + path, join(home, path));
  await file("offline-worker.js", join(home, "offline-worker.js"));
  const examples = JSON.parse(await readFile(join(home, "examples/index.json"), "utf8"));
  for (const example of examples)
    for (const path of example.files) {
      const key = safePath("examples/" + example.folder + "/" + path);
      await file("ui/" + key, join(home, key));
    }
  insert("ui/examples/index.json", json(examples));
  await tree(join(home,"templates"), "ui/templates");
} else {
  await tree(join(folder, "cli-view"), "cli-view");
  await tree(join(folder, "site"), "ui");
  await tree(join(folder, "appstore"), "release/appstore");
  if (app === "github") {
    await file("ui/icon.svg", join(folder,"appstore/img/icon.svg"));
    for (const path of ["files","git","git-exchange","github","github-full","github-vault"])
      await file("ui/"+path+".mjs", join(home,path+".mjs"));
  }
  if (app === "git") {
    for (const dir of ["service","query-service"]) {
      await file(dir + "/Cargo.toml");
      await tree(join(folder, dir, "src"), dir + "/src");
    }
    await file("offline-worker.js");
    for (const path of ["files","git","git-diff","git-exchange","git-store"])
      await file("ui/" + path + ".mjs", join(home, path + ".mjs"));
  }
}
validateHost(files, manifest, JSON.parse(new TextDecoder().decode(files.get("release/psibase.json"))));
await createTree(destination, files);
console.log("Exported " + files.size + " files for " + name + " to " + destination);
