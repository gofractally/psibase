// Compile App Store from a source map with trusted browser-compatible tools.
// This module never evaluates an application's build scripts or plugins.
import { build } from "./engine.mjs";
import { safePath } from "./files.mjs";
import { bytes } from "./sdk/input.mjs";
import { css } from "./sdk/store/style.mjs";

const encode = value => new TextEncoder().encode(value);
const decode = data => new TextDecoder("utf-8", {fatal:true}).decode(data);
const json = value => encode(JSON.stringify(value));

function required(files, key) {
  const value = files.get(key);
  if (!(value instanceof Uint8Array)) throw Error("Missing App Store input " + key);
  return value;
}

function modulePath(code, key, aliases) {
  const relative = "../".repeat(key.split("/").length - 1) || "./";
  return code.replace(/(\b(?:from|import)\s*["'])([^"'\n]+)(["'])/g, (whole,start,id,end) => {
    const target = id.startsWith("@/") ? "src/" + id.slice(2)
      : id.startsWith("@shared/") ? "shared/" + id.slice(8)
      : Object.hasOwn(aliases,id) ? "vendor/" + aliases[id] : null;
    return target ? start + relative + target + end : whole;
  });
}

async function compile(map, manifest, log) {
  const inputs = new Map(map);
  inputs.set("pside.json",json(manifest));
  inputs.set("release/psibase.json",json({account:"appstore"}));
  inputs.set("index.html",encode('<html><head></head><body><script type="module" src="/'+manifest.entry+'"></script></body></html>'));
  return (await build(inputs, log)).files;
}

export async function buildAppStoreUI(source, artifacts, log = () => {}) {
  const deps = JSON.parse(decode(await bytes("store/deps.json")));
  const map = new Map();
  const candidates = new Set();
  for (const path of [...source.keys()].sort()) {
    if (!/^ui\/(?:src|shared|reader|common)\//.test(path)) continue;
    const key = safePath(path.slice(3));
    if (key.startsWith("reader/sdk/") || key.startsWith("src/generated/"))
      throw Error("App Store project shadows a generated input: " + path);
    const data = required(source,path);
    if (/\.tsx?$/.test(key)) {
      const code = decode(data);
      for (const match of code.matchAll(/[-A-Za-z0-9@:_/%.#!()[\]&,>~+*]+/g))
        if (match[0].length <= 200) candidates.add(match[0]);
      map.set(key,encode(modulePath(code,key,deps.aliases)));
    } else map.set(key,data);
  }
  for (const [name,code] of Object.entries(deps.modules)) map.set("vendor/"+name,encode(code));
  for (const name of ["account-codec.mjs","live-host.mjs"])
    map.set("reader/sdk/"+name,await bytes(name));
  map.set("live.bin", required(artifacts,"schema/live.bin"));
  map.set("live.graphql", required(artifacts,"schema/live.graphql"));

  const entry = "src/main.tsx";
  const files = await compile(map,{entry,queries:"src/queries",schema:"live.bin",sdl:"live.graphql"},log);
  // Preferences applies the user's theme before first paint, as a classic script.
  map.set("bootstrap.ts",encode('import "./common/preferences";'));
  const prefs = await compile(map,{entry:"bootstrap.ts"},log);
  const styles = await css(decode(required(files,"site/app.css")),[...candidates].sort());

  const tag = '<script type="module" src="/'+entry+'"></script>';
  const html = decode(required(source,"ui/index.html"));
  if (!html.includes(tag) || !html.includes('src="/common/preferences.js"') || !html.includes("</head>"))
    throw Error("Unexpected App Store HTML entry points.");
  const page = html.replace(tag,'<script type="module" src="/app.js"></script>')
    .replace('<link rel="modulepreload" href="/common/common-lib.js" />',"")
    .replace("</head>",'<link rel="stylesheet" href="/app.css" />\n    </head>');
  return new Map([
    ["site/index.html",encode(page)],
    ["site/app.js",required(files,"site/app.js")],
    ["site/app.css",encode(styles)],
    ["site/common/preferences.js",required(prefs,"site/app.js")],
    ["site/THIRD-PARTY.txt",encode(decode(required(files,"site/THIRD-PARTY.txt"))+"\n\n"+deps.notices)],
  ]);
}
