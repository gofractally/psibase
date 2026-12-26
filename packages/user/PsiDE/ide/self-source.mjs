// Extract an independent, credential-free project. Only this maintainer
// command knows where a checkout stores the different apps and libraries.
// Neither the browser nor clpsi needs a psibase checkout to rebuild it.
import { execFileSync } from "node:child_process";
import { join, resolve } from "node:path";
import { readFile } from "node:fs/promises";
import { createTree, home, readTree } from "./host.mjs";
import { siteSources } from "./site-sources.mjs";
import { validateHost } from "./self-host.mjs";
import { safePath } from "./files.mjs";
const [app, destination, historyFile] = process.argv.slice(2);
const network = new Map([["tokens","user/Tokens"],["nft","user/Nft"],
  ["auth-multi","system/MultiAuth"],["accounts","system/Accounts"]]).get(app);
const name = network?.split("/")[1] || new Map([["git","Git"],["github","Github"],["pside","PsiDE"]]).get(app);
if (!destination || !name)
  throw Error("Usage: node self-source.mjs git|github|pside|tokens|nft|auth-multi|accounts NEW_PROJECT [HISTORY.json]");
const packages = resolve(home,"../../..");
const relative = network || "user/"+name;
const folder = join(packages,relative);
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
  for (const [key, bytes] of await readTree(path))
    insert(prefix + "/" + key, bytes);
}
const manifest = {
  name, entry: network
    ? (["nft","auth-multi"].includes(app) ? "ui/static/index.html" : "ui/index.html")
    : app === "pside" ? "ui/desk.mjs" : "ui/app.js",
  selfHost: {format:1, app},
};
insert("pside.json", json(manifest));
await file("pside.lock", join(home, "sdk/self.lock"));
if (network) {
  const {exportNetworkRustSources} = await import("./network-rust-source.mjs");
  const {exportNetworkSite} = await import("./network-site-source.mjs");
  for (const input of [await exportNetworkRustSources(app,packages), await exportNetworkSite(app,packages)])
    for (const [path,bytes] of input) insert(path,bytes);
  const info = new TextDecoder().decode(files.get("release/appstore/listing.md"));
  insert("README.md",new TextEncoder().encode(info + "\n\n## Building from source\n\n" +
    "Use the SDK matching pside.lock. Run `clpsi pside build . --sdk /path/to/sdk --clean --out ../release` " +
    "and `clpsi pside verify ../release --sdk /path/to/sdk`. This project targets the canonical account @" +
    app + ". Test changes on a disposable network. Client and service schemas are generated from the build.\n"));
} else {
  await file("README.md");
  for (const path of ["psibase.json", "profile.json", "terms-of-service.md"])
    await file("release/" + path, join(folder,path));
}
const origin = execFileSync("git", ["rev-parse","HEAD"], {cwd:folder,encoding:"utf8"}).trim();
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
  repository:{url:"https://github.com/gofractally/psibase", commit:origin, path:"packages/" + relative},
  releases,
}));
if (!network) await tree(join(folder,"client-plugin"), "client-plugin");
if (app === "pside") {
  for (const dir of ["cli-view","templates"]) await tree(join(folder,dir),dir);
  await file("starter_names.rs");
  await file("test-chain/Cargo.toml");
  await tree(join(folder, "test-chain/src"), "test-chain/src");
  await tree(join(home, "listing"), "release/appstore");
  await file("release/appstore/img/icon.svg", join(home, "mark.svg"));
  for (const path of [...siteSources, "offline-panel.mjs"])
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
} else if (!network) {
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
