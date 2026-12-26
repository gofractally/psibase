// An empty application gets only build metadata. No implementation, schema,
// test oracle or prebuilt app binary comes from the development environment.
import { localInput } from "./project.mjs";
export const nativeProfile = "service-v1";
const text = new TextDecoder("utf-8",{fatal:true});
const enc = new TextEncoder();
const reserved = new Set("tickets accounts transact tokens nft supervisor auth user home psi carol bob alice other door appstore code verify cli core psibase psio self crate super pub mod struct fn use type static enum main std alloc test async await dyn move".split(" "));

export function nativeName(name) {
  if (typeof name !== "string" || !/^[a-z][a-z0-9]{1,11}$/.test(name) || reserved.has(name))
    throw Error("Choose an unused lowercase Rust account (2–12 letters and digits).");
  return name;
}
function toml(v) {
  if (Array.isArray(v)) return "[" + v.map(toml).join(", ") + "]";
  if (v && typeof v === "object")
    return "{ " + Object.entries(v).map(([k,x]) => k+" = "+toml(x)).join(", ") + " }";
  return JSON.stringify(v);
}
function manifest(doc) {
  return enc.encode(Object.entries(doc).map(([section, entries]) =>
    "["+section+"]\n"+Object.entries(entries).map(([k,v]) => k+" = "+toml(v)+"\n").join("")).join("\n"));
}

// Use the SDK's locked five-unit dependency graph. Only local crate names
// and paths vary. Validate the resulting manifests again in the driver.
export async function nativeManifests(name, workspace) {
  const a = nativeName(name);
  const sdk = workspace ?? JSON.parse(text.decode(await localInput("sdk/cargo/workspace.json")));
  const docs = JSON.parse(JSON.stringify(sdk.give).replaceAll("give",a));
  const project = new Map();
  for (const [file, doc] of Object.entries(docs)) {
    doc.package.description = doc.package.name;
    project.set(file,manifest(doc));
  }
  project.set("Cargo.toml",manifest({
    package:{name:a+"-pkg", edition:{workspace:true},version:{workspace:true},publish:{workspace:true}},
    "package.metadata.psibase":{"package-name":a,services:[a]},
    lib:{path:a+"_package.rs","crate-type":["rlib"]},
    dependencies:{[a]:{path:"service"},["r-"+a]:{path:"query-service"},"psibase-user-workspace-hack":{workspace:true}}
  }));
  return {project,docs};
}

export async function configureNative(a, title) {
  const {project}=await nativeManifests(a);
  const component = (role, source, dependencies=[]) => ({
    role,account:role==="query"?a+"+1":a,language:role==="ui"?"tsx":"rust",source,dependencies
  });
  const components=[
    component("types","shared/"+a+"_types.rs"),
    component("service","services/"+a+".rs"),
    component("query","services/"+a+"_query.rs",[a]),
    component("api","shared/"+a+"_api.rs",[a+"+1"]),
    component("plugin","client/"+a+"_plugin.rs",[a,"home"]),
    component("ui","ui/main.tsx",[a,"home"])
  ];
  project.set("pside.json",enc.encode(JSON.stringify({
    name: typeof title==="string" && title.trim()?title.trim().slice(0,60):a,
    cargo:nativeProfile,implementation:"rust",components,entry:"ui/main.tsx",
    queries:"ui/queries",generated:"ui/generated",schema:"schema/schema.bin",sdl:"schema/schema.graphql"
  },null,2)+"\n"));
  project.set("pside.lock",await localInput("sdk/cargo.lock"));
  return {project,inputs:[a+"_package.rs",...components.map(c=>c.source),"ui/index.html","ui/queries/*.graphql"]};
}
