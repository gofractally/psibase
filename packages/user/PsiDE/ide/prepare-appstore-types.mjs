// Maintainer only. Run after prepare-appstore-web, using the same pinned
// Yarn workspace and a previously verified App Store build for editor hints.
// Only reachable declarations from the SDK dependency graph enter the image.
import { createRequire } from "node:module";
import { dirname, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import fs from "node:fs";

if (process.argv.length !== 4)
  throw Error("Usage: node prepare-appstore-types.mjs YARN_WORKSPACE VERIFIED_APPSTORE_RELEASE");
const root = resolve(process.argv[2]);
const release = resolve(process.argv[3]);
const here = dirname(fileURLToPath(import.meta.url));
const dir = join(here,"sdk/store");
const req = createRequire(join(root,"package.json"));
const pnp = req(join(root,".pnp.cjs"));
if (!process.versions.pnp) pnp.setup();
const ts = req("typescript");
const read = path => fs.readFileSync(path,"utf8");
const metadata = path => JSON.parse(read(join(path,"package.json")));
const deps = JSON.parse(read(join(dir,"deps.json")));
const files = new Map(), versions = new Map(), notices = new Map();
const sdk = new Set(["react","react-dom","csstype"]);
const options = { moduleResolution:ts.ModuleResolutionKind.Bundler };
const base = "/project/node_modules/";

// Keep private virtual paths independent of local PnP installation paths.
function declaration(name, folder, file, override) {
  const subpath = relative(folder,file);
  const path = base + name + "/" + subpath;
  if (files.has(path)) return;
  if (subpath.startsWith("../") || !/\.d\.(?:ts|cts|mts)$/.test(file))
    throw Error("Expected an in-package declaration " + file);
  const text = override ?? read(file);
  if (text.includes(root)) throw Error("Unexpected absolute path " + file);
  files.set(path,text);
  for (const item of ts.preProcessFile(text).importedFiles) {
    const id = item.fileName;
    if (id.startsWith(".")) {
      const target = ts.resolveModuleName(id,file,options,ts.sys).resolvedModule;
      if (!target) throw Error("Unknown import " + id + " in " + file);
      declaration(name,folder,target.resolvedFileName);
    } else {
      const external = id.split("/").slice(0,id.startsWith("@") ? 2 : 1).join("/");
      if (!sdk.has(external)) dependency(external,file);
    }
  }
}

function dependency(name, issuer) {
  const registered = name === "json-schema" ? "@types/json-schema" : name;
  const folder = pnp.resolveToUnqualified(registered,issuer);
  const pkg = metadata(folder);
  if (versions.has(name)) {
    if (versions.get(name) !== pkg.version) throw Error("Multiple versions for " + name);
    return;
  }
  versions.set(name,pkg.version);
  const licenses = fs.readdirSync(folder).filter(f => /^(licen[cs]e|copying|notice)([.-].*)?$/i.test(f)).sort();
  notices.set(name,[pkg.name+"@"+pkg.version,...licenses.map(f=>read(join(folder,f)))].join("\n"));
  // The browser bundle exports only these selected namespaces and icons.
  let override;
  if (name === "radix-ui") override = 'export * as Slot from "@radix-ui/react-slot";\n';
  if (name === "@dicebear/collection")
    override = 'export * as glass from "@dicebear/glass";\nexport * as identicon from "@dicebear/identicon";\n';
  if (name === "lucide-react") {
    const types = read(join(folder,pkg.typings)).match(/^[\s\S]*?type LucideIcon = [^;]+;/)?.[0];
    const code = deps.modules[deps.aliases[name]];
    const icons = ts.createSourceFile("icons.js",code,ts.ScriptTarget.Latest).statements
      .filter(ts.isExportDeclaration).flatMap(item => item.exportClause.elements.map(el => el.name.text));
    if (!types || !icons.length) throw Error("Missing App Store icon declarations.");
    override = types + "\n" + icons.map(icon => "export declare const "+icon+": LucideIcon;").join("\n");
  }
  const entry = pkg.exports?.["."]?.import?.types ?? pkg.types ?? pkg.typings;
  if (!entry) throw Error("Missing types for " + name);
  files.set(base + name + "/package.json", JSON.stringify({types:entry}));
  declaration(name,folder,join(folder,entry),override);
}

for (const name of Object.keys(deps.aliases).sort()) dependency(name,join(root,"package.json"));
const listing = JSON.parse(read(join(release,"psibase.json")));
if (listing.account !== "appstore") throw Error("Expected an App Store release.");
const result = {
  declarations:Object.fromEntries([...files.keys()].sort().map(key=>[key,files.get(key)])),
  notices:[...notices.keys()].sort().map(key=>notices.get(key)).join("\n\n"),
  schema:fs.readFileSync(join(release,"schema/live.bin")).toString("base64"),
  sdl:read(join(release,"schema/live.graphql")),
};
fs.writeFileSync(join(dir,"declarations.json"),JSON.stringify(result)+"\n");
console.log("App Store declarations",files.size,"files from",versions.size,"packages");
