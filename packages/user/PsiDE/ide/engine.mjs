// Shared by the CLI and a browser module worker. A Map of relative names to
// bytes is the complete project. A build never evaluates the project's JS.
import { bytes } from "./sdk/input.mjs";
import { transform } from "./sdk/swc.mjs";
import { rollup } from "./sdk/rollup.mjs";

const encode = (text) => new TextEncoder().encode(text);
const decode = (data) => new TextDecoder("utf-8", { fatal: true }).decode(data);
const compare = (a, b) => (a < b ? -1 : a > b ? 1 : 0);
const modules = new Map();
const library = async (path) => {
  if (!modules.has(path)) modules.set(path, bytes("deps/" + path).then(decode));
  return modules.get(path);
};
const sdk = new Map(Object.entries(JSON.parse(await library("index.json"))));
const extensions = [
  "",
  ".ts",
  ".tsx",
  ".js",
  ".jsx",
  ".mjs",
  ".json",
  "/index.ts",
  "/index.tsx",
  "/index.js",
];
function resolve(base, source) {
  const parts = base.split("/").slice(0, -1);
  for (const item of source.split("/")) {
    if (item === "..") {
      if (!parts.length) throw Error("Import leaves the project: " + source);
      parts.pop();
    } else if (item && item !== ".") parts.push(item);
  }
  return parts.join("/");
}
function b64(a) {
  let s = "";
  for (let p = 0; p < a.length; p += 8192)
    s += String.fromCharCode(...a.subarray(p, p + 8192));
  return btoa(s);
}
// Both the bundler and the editor type checker prepare the exact same modules.
// Callers provide their own scratch map, including any generated schema files.
export async function prepareQueries(source, manifest, log = () => {}) {
  const get = (key) => {
    if (!source.has(key)) throw Error("Missing " + key);
    return source.get(key);
  };
  const text = (name) => decode(get(name));
  let count = 0;
  if (manifest.queries) {
    const p = await import("./sdk/pql/pql-prepare.js");
    const schema = p.loadSchema(get(manifest.schema));
    if (manifest.sdl) p.describeSchema(schema, text(manifest.sdl));
    for (const f of [...source.keys()].sort()) {
      if (!f.startsWith(manifest.queries + "/") || !f.endsWith(".graphql"))
        continue;
      const key = f.split("/").pop().slice(0, -8);
      const name = key
        .split(/[^a-zA-Z0-9]+/)
        .filter(Boolean)
        .map((s) => s[0].toUpperCase() + s.slice(1))
        .join("");
      try {
        const q = text(f);
        const data = p.prepareArtifact(schema, q, {});
        source.set(
          (manifest.generated || "src/generated") + "/" + key + ".pql.ts",
          encode(
            p.typedModule(data, {
              name,
              text: q,
              scalars: manifest.scalars ?? {},
            }),
          ),
        );
        count++;
      } catch (err) {
        throw Error(f + " · " + err.message);
      }
    }
    log("PQL  Prepared " + count + " queries");
  }
  return count;
}

export async function build(project, log = () => {}, compileModule) {
  const source = new Map(project);
  const get = (key) => {
    if (!source.has(key)) throw Error("Missing " + key);
    return source.get(key);
  };
  const text = (name) => decode(get(name));
  const json = (name) => {
    const s = text(name);
    try {
      return JSON.parse(s);
    } catch (e) {
      throw Error(name + " · " + e.message);
    }
  };
  const manifest = json("pside.json");
  const out = new Map();
  for (const name of [...source.keys()].sort()) {
    if (!name.startsWith("release/")) continue;
    out.set(name.slice(8), get(name));
  }
  const app = json("release/psibase.json");
  if (!app.account || !/^[a-z0-9-]+$/.test(app.account))
    throw Error("Set the target account in release/psibase.json.");
  if (
    app.site?.["content-policy"]?.trim() !==
    (out.has("site/_csp") ? decode(out.get("site/_csp")).trim() : undefined)
  )
    throw Error("The policy in psibase.json and site/_csp must match.");
  if (Boolean(app.site?.["single-page"]) !== out.has("site/_spa"))
    throw Error("Single-page mode and site/_spa must agree.");
  const entry = manifest.entry;
  get(entry);
  const count = await prepareQueries(source, manifest, log);
  let wasm;
  if (manifest.rust && manifest.cpp)
    throw Error("Choose one Wasm module language.");
  if (manifest.cpp) {
    wasm = compileModule
      ? await compileModule("cpp", manifest.cpp)
      : await (await import("./cpp.mjs")).compileCpp(text(manifest.cpp));
    if (WebAssembly.Module.imports(await WebAssembly.compile(wasm)).length)
      throw Error("The embedded C++ module must be self-contained.");
    log("wasm-ld  Linked " + wasm.length + " bytes");
  }
  if (manifest.rust) {
    wasm = compileModule
      ? await compileModule("rust", manifest.rust)
      : await (await import("./rust.mjs")).compileRust(text(manifest.rust));
    if (WebAssembly.Module.imports(await WebAssembly.compile(wasm)).length)
      throw Error("The embedded Rust module must be self-contained.");
    log("LLD  Linked " + wasm.length + " bytes");
  }
  const styles = new Map(),
    seen = new Set(),
    depNames = new Set(sdk.values());
  const plugin = {
    name: "pside",
    resolveId(id, from) {
      if (!from && id === entry) return entry;
      if (id === "pside:wasm" && wasm) return "\0wasm";
      if (sdk.has(id)) return "\0sdk/" + sdk.get(id);
      if (id.startsWith(".") && from) {
        if (from.startsWith("\0sdk/")) {
          const p = resolve(from.slice(5), id);
          if (depNames.has(p)) return "\0sdk/" + p;
        } else {
          const p = resolve(from, id);
          for (const ext of extensions) if (source.has(p + ext)) return p + ext;
        }
      }
      throw Error(
        (from || entry) + " · Unsupported dependency or missing file " + id,
      );
    },
    async load(id) {
      if (id === "\0wasm")
        return (
          'const bytes=Uint8Array.from(atob("' +
          b64(wasm) +
          '"),c=>c.charCodeAt(0));export default (await WebAssembly.instantiate(bytes,{})).instance.exports;'
        );
      if (id.startsWith("\0sdk/")) return await library(id.slice(5));
      if (id.endsWith(".css")) {
        styles.set(id, text(id));
        return "export default null;";
      }
      if (id.endsWith(".json"))
        return "export default " + JSON.stringify(json(id)) + ";";
      if (!/\.(?:[jt]sx?|mjs)$/.test(id))
        throw Error("Unsupported source " + id);
      seen.add(id);
      const ts = /\.tsx?$/.test(id);
      const jsx = /x$/.test(id);
      try {
        return transform(text(id), {
          filename: id,
          swcrc: false,
          configFile: false,
          jsc: {
            target: "es2022",
            parser: ts
              ? { syntax: "typescript", tsx: jsx }
              : { syntax: "ecmascript", jsx },
            transform: { react: { runtime: "automatic", development: false } },
          },
          module: { type: "es6" },
          sourceMaps: false,
        }).code;
      } catch (e) {
        throw Error(id + " · " + String(e.message || e));
      }
    },
  };
  log("SWC  Compiling " + entry);
  const bundle = await rollup({
    input: entry,
    plugins: [plugin],
    onwarn(w) {
      if (w.code === "UNRESOLVED_IMPORT") throw Error(w.message);
      if (w.code !== "CIRCULAR_DEPENDENCY") log("Warning  " + w.message);
    },
  });
  let code;
  try {
    const { output } = await bundle.generate({
      format: "es",
      inlineDynamicImports: true,
      generatedCode: "es2015",
      compact: true,
    });
    code = output[0].code;
  } finally {
    await bundle.close();
  }
  log(
    "Rollup  Bundled " +
      seen.size +
      " project module" +
      (seen.size === 1 ? "" : "s"),
  );
  const html = text("index.html"),
    script = /<script\b[^>]*\bsrc=["']\/?([^"']+)["'][^>]*>\s*<\/script>/i;
  if (html.match(script)?.[1] !== entry)
    throw Error("index.html must point to " + entry);
  const css = [...styles]
    .sort(([a], [b]) => compare(a, b))
    .map(([, v]) => v)
    .join("\n");
  const htmlResult = html
    .replace(script, '<script type="module" src="./app.js"></script>')
    .replace(
      /<\/head>/i,
      (css ? '<link rel="stylesheet" href="./app.css">\n' : "") + "</head>",
    );
  out.set("site/index.html", encode(htmlResult));
  out.set("site/app.js", encode(code));
  if (css) out.set("site/app.css", encode(css));
  out.set("site/THIRD-PARTY.txt", encode(await library("LICENSES.txt")));
  return {
    files: new Map([...out].sort(([a], [b]) => compare(a, b))),
    account: app.account,
    name: manifest.name,
    modules: seen.size,
    queries: count,
  };
}
