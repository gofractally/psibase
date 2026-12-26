// Build recipes here are trusted SDK code. Snapshot files are data only.
// Repository-supplied JS, build scripts and compiler plugins never run.
import { checkSDK } from "./provenance.mjs";
import { releaseIdentity } from "./release-git.mjs";
import { sha256, sdkAssets, ideOffline } from "./self-assets.mjs";

const text = new TextDecoder("utf-8", { fatal: true });
const utf8 = s => new TextEncoder().encode(s);
const json = value => utf8(JSON.stringify(value, null, 2) + "\n");
const networkApps = new Set(["accounts","nft","tokens","auth-multi"]);
const apps = ["git", "github", "pside", ...networkApps];

export function validateHost(files, manifest, config) {
  const spec = manifest.selfHost;
  if (spec?.format !== 1 || !apps.includes(spec.app) ||
      Object.keys(spec).some(k => !["app","format"].includes(k)) ||
      Object.keys(manifest).some(k => !["name","entry","selfHost"].includes(k)))
    throw Error("Unsupported self-hosted project.");
  if (!files.has("pside.lock")) throw Error("A self-hosted project requires its exact SDK lock.");
  const network = networkApps.has(spec.app);
  if (network && config.account !== spec.app)
    throw Error("Cannot retarget network services until their authority and cross-service references are portable.");
  if (!files.has(network ? manifest.entry : "ui/index.html") || !manifest.entry.startsWith("ui/") ||
      !files.has("README.md") || !files.has("release/appstore/developer.json"))
    throw Error("Incomplete project. Include the UI, developer record and README.");
  const code = config.code ?? {};
  if (!code || typeof code !== "object" || Array.isArray(code) ||
      (spec.app === "git" || network ? Object.keys(code).length !== 2 ||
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
  const network = networkApps.has(app);
  validateHost(source, manifest, config);
  const out = new Map(), add = (key, bytes) => {
    if (out.has(key) || !(bytes instanceof Uint8Array)) throw Error("Conflicting output " + key);
    out.set(key, bytes);
  };
  const doc = JSON.parse(read("release/appstore/developer.json"));
  if (doc?.format !== 1 || doc.snapshot || doc.documentation !== "README.md")
    throw Error("Invalid developer record. The build supplies the source revision.");
  if (!network) for (const [name, bytes] of source) {
    if (name.startsWith("release/") && name !== "release/appstore/developer.json")
      add(name.slice(8), bytes);
    if (name.startsWith("ui/")) add("site/" + name.slice(3), bytes);
  }
  const snapshot = await releaseIdentity(source);
  add("appstore/developer.json", json({...doc,snapshot}));
  if (!network) {
    if (typeof config.site?.["content-policy"] !== "string" || config.site["single-page"])
    throw Error("Expected an explicit site policy and a multi-page app.");
  add("site/_csp", utf8(config.site["content-policy"]));
  if (app === "git") add("site/icon.svg", get("release/appstore/img/icon.svg"));
  }
  log("Git  Published source tree " + snapshot.tree);
  let artifacts;
  if (network) {
    const { buildNetworkRust } = await import("./network-rust.mjs");
    const { buildNetworkSite } = await import("./network-site.mjs");
    artifacts = await buildNetworkRust(app, source, log, account);
    for (const [path,bytes] of await buildNetworkSite(app, source, artifacts, log)) add(path,bytes);
  } else {
    const { buildAppRust } = await import("./app-rust.mjs");
    artifacts = await buildAppRust(app, source, log, account);
  }
  for (const [name, data] of artifacts) add(name, data);
  if (!out.has("client/client-plugin.wasm")) throw Error("Missing compiled client plugin.");
  const {pluginSchema, pssz, comments} = await import("./client-schema.mjs");
  const sources = [...source.keys()].filter(p => /^client-plugin\/(?:api\/)?src\/.+\.rs$/.test(p)).sort();
  const client = await pluginSchema(out.get("client/client-plugin.wasm"));
  add("schema/client.json", json(client));
  add("schema/client-api.json", json(pssz(client, comments(sources.map(read)))));
  if (app === "git" || network) {
    for (const [role, suffix] of [["service",""],["query","+1"]]) {
      const path = "server/" + role;
      if (!out.has(path + ".wasm")) throw Error("Missing " + role);
      const schema = JSON.parse(text.decode(out.get(path + ".schema.json")));
      if (schema.service !== account + suffix) throw Error("Wrong schema identity " + role);
    }
    if (!network) await gitOffline(out, read("offline-worker.js"), read("ui/index.html"), add);
  } else if (app === "pside") {
    if (!out.has("cli/cli.wasm")) throw Error("Missing compiled CLI view.");
    const assets = await sdkAssets(out, add, log);
    await ideOffline(out, read("offline-worker.js"), read("ui/index.html"), assets);
  }
  log("Build  " + out.size + " files for @" + account);
  return {account, files:new Map([...out].sort(([a],[b])=>a<b?-1:a>b?1:0))};
}
