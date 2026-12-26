// Trusted browser + Node recipe. Inputs are data. Never evaluate project
// scripts, vite configuration files or native package managers.
import { build } from "./engine.mjs";
import { safePath } from "./files.mjs";
import { bytes } from "./sdk/input.mjs";
import { loadSchema, prepareArtifact } from "./sdk/pql/pql-prepare.js";

const decode = data => new TextDecoder("utf-8",{fatal:true}).decode(data);
const encode = text => new TextEncoder().encode(text);
const json = value => encode(JSON.stringify(value));

async function compilePage(account, project, artifacts, entry, page, asset, log) {
  const map = new Map();
  const fullWallet = account === "tokens" && page === "index.html";
  const deps = fullWallet ? JSON.parse(decode(await bytes("network-ui/deps.json"))) : null;
  if (deps) for (const [name,code] of Object.entries(deps.modules)) map.set("vendor/"+name,encode(code));
  const schemaBytes = artifacts.get("schema/live.bin");
  if (!schemaBytes) throw Error("Missing generated live schema");
  const schema = loadSchema(schemaBytes);
  const wallet = account === "tokens";
  if (!wallet) {
    // The older artifact-based live API ships alongside the typed SDK runtime.
    for (const name of ["pql-errors","pql-prepared","pql-wire","pssz-core","pssz-json","pssz-key","pssz-transcode","pssz-view","pssz","time"])
      map.set("pql/" + name + ".js", await bytes("pql/" + name + ".js"));
  }
  for (const [path,data] of project) {
    if (!path.startsWith("ui/src/") && !path.startsWith("ui/shared/")) continue;
    const key = safePath(path.slice(3));
    if (!wallet && key.endsWith(".graphql")) {
      const artifact = prepareArtifact(schema,decode(data),{});
      map.set(key + ".json", json(artifact));
    } else if (/\.tsx?$/.test(key)) {
      const code = decode(data)
        .replaceAll('from "#hooks"','from "./hooks-live"')
        .replace(/from "(?:\.\.\/)+external\/psio\/js\/src\/pql-prepared"/g,'from "../pql/pql-prepared.js"')
        .replace(/from "(?:\.\.\/)+(?:user\/)?CommonApi\/common\/packages\/common-lib\/src\/(?:quiet-field|cid)"/g,'from "@psibase/common-lib"')
        .replace(/from "(?:\.\.\/)+shared-ui\/lib\/account-form.ts"/g,'from "../../shared/lib/account-form.ts"');
      const relative = "../".repeat(key.split("/").length-1);
      const normalized = deps ? code.replace(/(\b(?:from|import)\s*["'])([^"'\n]+)(["'])/g, (whole,start,id,end) => {
        const target = id.startsWith("@/") ? "src/" + id.slice(2)
          : id.startsWith("@shared/") ? "shared/" + id.slice(8)
          : Object.hasOwn(deps.aliases,id) ? "vendor/" + deps.aliases[id] : null;
        return target ? start + relative + target + end : whole;
      }) : code;
      map.set(key,encode(normalized));
    } else map.set(key,data);
  }
  const manifest = { entry };
  if (wallet) {
    Object.assign(manifest,{ queries:"src/queries", schema:"live.bin", sdl:"live.graphql" });
    map.set("live.bin", schemaBytes);
    map.set("live.graphql",artifacts.get("schema/live.graphql"));
  }
  // The SDK engine takes one input entry. Preserve each page's original
  // preferences bootstrap, host-only metadata and styles independently.
  map.set("pside.json",json(manifest));
  map.set("release/psibase.json",json({account}));
  const tag = '<script type="module" src="/' + entry + '"></script>';
  map.set("index.html",encode('<html><head></head><body>'+tag+'</body></html>'));
  const { files } = await build(map, log);
  let html = decode(project.get("ui/" + page));
  if (!html.includes(tag)) throw Error("Missing entry in " + page);
  html = html.replace(tag, '<script type="module" src="/'+asset+'.js"></script>');
  let style = !wallet ? map.get("src/page.css") : files.get("site/app.css");
  if (deps) {
    const {css} = await import("./sdk/network-ui/style.mjs");
    // Collect candidate tokens as data. The compiler decides which are valid
    // utility classes. No filesystem access or project-supplied CSS plugins.
    const candidates = new Set();
    for (const [name,data] of project)
      if (/^ui\/(src|shared)\/.+\.tsx?$/.test(name))
        for (const match of decode(data).matchAll(/[-A-Za-z0-9@:_/%.#!()[\]&,>~+*]+/g))
          if (match[0].length <= 200) candidates.add(match[0]);
    style = encode(await css(decode(style),[...candidates].sort()));
    files.set("site/THIRD-PARTY.txt",encode(decode(files.get("site/THIRD-PARTY.txt"))+"\n\n"+deps.notices));
  }
  const pageFiles = new Map([[asset+".js",files.get("site/app.js")],["THIRD-PARTY.txt",files.get("site/THIRD-PARTY.txt")]]);
  if (style) {
    const link = '<link rel="stylesheet" href="/'+asset+'.css" />';
    html = wallet ? html.replace("</head>",link+"\n</head>") : html.replace('<link rel="stylesheet" href="/src/page.css" />',link);
    pageFiles.set(asset+".css",style);
  }
  pageFiles.set(page,encode(html));
  return pageFiles;
}

export const buildWalletApproval = (source,artifacts,log = () => {}) =>
  compilePage("tokens",source,artifacts,"src/approve/main.ts","approve.html","approve",log);

export async function buildNetworkSite(account, source, artifacts, log = () => {}) {
  const out = new Map();
  const add = (path,data) => {
    safePath(path);
    if (out.has(path) || !(data instanceof Uint8Array)) throw Error("Invalid or duplicate site output " + path);
    out.set(path,data);
  };
  const text = path => decode(source.get("release/" + path));
  const config = JSON.parse(text("psibase.json"));
  if (!["tokens","accounts","auth-multi","nft"].includes(account) || config.account !== account ||
      typeof config.site?.["content-policy"] !== "string" || !config.site["content-policy"].trim() ||
      config.site["single-page"] !== ["accounts","tokens"].includes(account)) throw Error("Invalid network site settings");
  for (const path of ["psibase.json","profile.json","appstore/listing.md","appstore/img/icon.svg","appstore/img/banner.svg"])
    add(path,source.get("release/" + path));
  add("site/_csp", encode(config.site["content-policy"]+"\n"));
  if (config.site["single-page"]) add("site/_spa", new Uint8Array());
  const extra = {
    nft:["index.html","approve.html","approve.js"],
    "auth-multi":["index.html","main.js","base.css","shared.css","page.css","page-config.js","hooks.js","ask.html","ask.css"],
  }[account] || [];
  for (const path of extra) {
    const data = source.get("ui/static/" + path);
    decode(data);
    add("site/" + path,data);
  }
  if (account !== "nft") {
    const page = account === "auth-multi" ? "new" : "index";
    const wallet = account === "tokens";
    const result = await compilePage(account,source,artifacts,wallet ? "src/main.tsx" : "src/main.ts",page+".html",page,log);
    for (const [name,data] of result) add("site/" + name,data);
    if (wallet) for (const [name,data] of await buildWalletApproval(source,artifacts,log))
      if (name !== "THIRD-PARTY.txt") add("site/" + name,data);
  }
  return out;
}
