import { emitModule } from "./typecheck.mjs";
// Build recipes here are trusted SDK code. Snapshot files are data only.
// Repository-supplied JS, build scripts and compiler plugins never run.
import { checkSDK } from "./provenance.mjs";
import { releaseIdentity } from "./release-git.mjs";
import { sha256, sdkAssets, ideOffline } from "./self-assets.mjs";

const text = new TextDecoder("utf-8", { fatal: true });
const utf8 = s => new TextEncoder().encode(s);
const json = value => utf8(JSON.stringify(value, null, 2) + "\n");
const apps = ["git", "github", "pside", "appstore"];

export function validateHost(files, manifest, config) {
  const spec = manifest.selfHost;
  if (spec?.format !== 1 || !apps.includes(spec.app) ||
      Object.keys(spec).some(k => !["app","format"].includes(k)) ||
      Object.keys(manifest).some(k => !["name","entry","selfHost","typescript"].includes(k)))
    throw Error("Unsupported self-hosted project.");
  if (!files.has("pside.lock")) throw Error("A self-hosted project requires its exact SDK lock.");
  if (!files.has("ui/index.html") || !manifest.entry.startsWith("ui/") ||
      !files.has("README.md") || !files.has("release/appstore/developer.json"))
    throw Error("Incomplete project. Include the UI, developer record and README.");
  if (spec.app === "appstore" && (config.account !== "appstore" || manifest.entry !== "ui/src/main.tsx"))
    throw Error("App Store uses the network's designated appstore account and ui/src/main.tsx.");
  const code = config.code ?? {};
  if (!code || typeof code !== "object" || Array.isArray(code) ||
      (["git", "appstore"].includes(spec.app) ? Object.keys(code).length !== 2 ||
        code["server/service.wasm"] !== "" || code["server/query.wasm"] !== "+1"
        : Object.keys(code).length !== 0))
    throw Error("Service roles differ from the project recipe.");
  for (const [name, data] of files) {
    if (name.startsWith("release/") &&
        !/^release\/(?:(?:profile|psibase)\.json|terms-of-service\.md|appstore\/(?:developer\.json|listing\.md|img\/[a-z0-9_.-]+\.(?:svg|png|jpe?g|webp)))$/i.test(name))
      throw Error("Unexpected prebuilt release input " + name);
    if (name.startsWith("ui/sdk/") || name.startsWith("ui/__offline__/") ||
        name === "ui/offline.js" || name === "ui/_csp" ||
        (data[0] === 0 && data[1] === 97 && data[2] === 115 && data[3] === 109) ||
        /\.(wasm|br|bin|rlib|rmeta|zip|gz|a|o|dylib|dll|so|z)$/i.test(name))
      throw Error("A bootstrap dependency or compiled input cannot be published as source: " + name);
  }
}

async function gitOffline(out, worker, html, add) {
  if (!html.includes("<head>") || html.includes("git-offline"))
    throw Error("Expected Git's unassembled HTML entry point.");
  const offline = html.replace("<head>", '<head>\n    <meta name="git-offline" content="true" />');
  const assets = { "index.html": await sha256(utf8(offline)) };
  for (const [path, bytes] of [...out].sort(([a],[b]) => a < b ? -1 : a > b ? 1 : 0)) {
    if (/^site\/[a-z0-9-]+\.(?:m?js|css|svg)$/.test(path))
      assets[path.slice(5)] = await sha256(bytes);
  }
  const version = await sha256(utf8(JSON.stringify({assets,worker})));
  out.set("site/index.html", utf8(html.replace("<head>",
    '<head>\n    <meta name="git-offline-version" content="' + version + '" />')));
  add("site/__offline__/sw.js", utf8("const BUILD = " +
    JSON.stringify({version,assets,html:offline}) + ";\n" + worker));
}

export async function buildHosted(source, manifest, log = () => {}) {
  // Always validate the *installed* SDK before importing a compiler. The
  // normal entry points also check this independently when verifying.
  await checkSDK(source);
  const app = manifest.selfHost.app;
  const get = path => {
    const b = source.get(path);
    if (!b) throw Error("Missing project input " + path);
    return b;
  };
  const read = path => text.decode(get(path));
  const config = JSON.parse(read("release/psibase.json"));
  const account = config.account;
  validateHost(source, manifest, config);
  const out = new Map(), add = (key, bytes) => {
    if (out.has(key) || !(bytes instanceof Uint8Array)) throw Error("Conflicting output " + key);
    out.set(key, bytes);
  };
  const doc = JSON.parse(read("release/appstore/developer.json"));
  if (doc?.format !== 1 || doc.snapshot || doc.documentation !== "README.md")
    throw Error("Invalid developer record. The build supplies the source revision.");
  for (const [name, bytes] of source) {
    if (name.startsWith("release/") && name !== "release/appstore/developer.json")
      add(name.slice(8), bytes);
    if (app !== "appstore" && name.startsWith("ui/")) {
      const path = name.slice(3);
      // Examples and templates are source assets belonging to other projects.
      if (app === "pside" && /^(examples|templates)\//.test(path)) add("site/" + path, bytes);
      else if (/\.d\.[cm]?ts$/.test(path)) continue;
      else if (/\.(?:mts|tsx?)$/.test(path)) {
        const dest = path.replace(/\.mts$/, ".mjs").replace(/\.tsx?$/, ".js");
        add("site/" + dest, await emitModule(name, bytes));
      } else add("site/" + path, bytes);
    }
  }
  const snapshot = await releaseIdentity(source);
  add("appstore/developer.json", json({...doc,snapshot}));
  if (typeof config.site?.["content-policy"] !== "string" || config.site["single-page"] !== (app === "appstore"))
    throw Error("Expected an explicit site policy and the correct routing mode.");
  add("site/_csp", utf8(config.site["content-policy"]));
  if (app === "git") add("site/icon.svg", get("release/appstore/img/icon.svg"));
  log("Git  Published source tree " + snapshot.tree);
  let artifacts;
  if (app === "appstore") {
    const { buildAppStoreRust } = await import("./appstore-rust.mjs");
    const { buildAppStoreUI } = await import("./appstore-web.mjs");
    artifacts = await buildAppStoreRust(source, log, account);
    // Compile the typed page queries against this build's client schema.
    for (const [path, bytes] of await buildAppStoreUI(source, artifacts, log)) add(path, bytes);
    add("site/_spa", new Uint8Array());
    for (const file of ["approve.html", "approve.css"])
      add("site/" + file, get("approval/" + file));
    add("site/approve.js", source.has("approval/approve.ts")
      ? await emitModule("approval/approve.ts", get("approval/approve.ts"))
      : get("approval/approve.js"));
  } else {
    const { buildAppRust } = await import("./app-rust.mjs");
    artifacts = await buildAppRust(app, source, log, account);
  }
  for (const [name, data] of artifacts) add(name, data);
  if (!out.has("client/client-plugin.wasm")) throw Error("Missing compiled client plugin.");
  if (source.has("cli-view/Cargo.toml") && !out.has("cli/cli.wasm"))
    throw Error("Missing compiled CLI view.");
  const {pluginSchema, pssz, comments} = await import("./client-schema.mjs");
  const sources = [...source.keys()].filter(p => /^client-plugin\/(?:api\/)?src\/.+\.rs$/.test(p)).sort();
  const client = await pluginSchema(out.get("client/client-plugin.wasm"));
  add("schema/client.json", json(client));
  add("schema/client-api.json", json(pssz(client, comments(sources.map(read)))));
  const queries = [...source.keys()].filter(p=>/^client-plugin\/queries\/[a-z-]+\.graphql$/.test(p));
  if (queries.length) {
    if (queries.length !== 1) throw Error("Use one named owner subscription.");
    const { liveArtifacts } = await import("./app-live.mjs");
    const live = await liveArtifacts(out.get("client/client-plugin.wasm"),get(queries[0]),app!=="pside");
    for (const [name,data] of live) add(name,data);
    log("PQL  Prepared " + queries[0] + " against the compiled client schema");
  }
  if (app === "git" || app === "appstore") {
    for (const [role, suffix] of [["service",""],["query","+1"]]) {
      const path = "server/" + role;
      if (!out.has(path + ".wasm")) throw Error("Missing " + role);
      const schema = JSON.parse(text.decode(out.get(path + ".schema.json")));
      if (schema.service !== account + suffix) throw Error("Wrong schema identity " + role);
    }
    if (app === "git") await gitOffline(out, read("offline-worker.js"), read("ui/index.html"), add);
  } else if (app === "pside") {
    const assets = await sdkAssets(out, add, log);
    await ideOffline(out, read("offline-worker.js"), read("ui/index.html"), assets);
  }
  log("Build  " + out.size + " files for @" + account);
  return {account, files:new Map([...out].sort(([a],[b])=>a<b?-1:a>b?1:0))};
}
