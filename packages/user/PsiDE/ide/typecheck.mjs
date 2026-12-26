// Optional diagnostics. SWC/Rollup still produce the release. TypeScript sees
// only the project snapshot, its generated PQL modules and pinned declarations.
// No tsconfig, compiler plugins, external packages or host filesystem lookups.
import { localInput } from "./project.mjs";
import { safePath } from "./files.mjs";

const decode = (bytes) =>
  new TextDecoder("utf-8", { fatal: true }).decode(bytes);
let sdk;
function compiler() {
  return (sdk ??= Promise.all([
    import("./sdk/typecheck/compiler.mjs").then((m) => m.default),
    localInput("sdk/typecheck/declarations.json").then((data) =>
      Object.entries(JSON.parse(decode(data))),
    ),
  ]).catch((error) => {
    sdk = undefined;
    throw Error("Missing TypeScript SDK. " + error.message);
  }));
}
export async function checkTypes(project, artifacts, build) {
  const source = new Map(project);
  const manifest = JSON.parse(decode(source.get("pside.json")));
  if (manifest.queries) {
    const required = [manifest.schema, manifest.sdl].filter(Boolean);
    if (
      required.some((path) => !source.has(path) && !artifacts?.has(path)) &&
      build
    )
      artifacts = (await build()).files;
    for (const path of required)
      if (artifacts?.has(path)) source.set(path, artifacts.get(path));
    const { prepareQueries } = await import("./engine.mjs");
    await prepareQueries(source, manifest);
  }
  const [ts, declarations] = await compiler();
  if (ts.sys) throw Error("Expected a browser-only TypeScript compiler.");
  const data = new Map(declarations);
  const roots = [];
  for (const path of [...source.keys()].sort()) {
    if (!/\.(?:tsx?|json)$/.test(path) || /(?:^|\/)node_modules\//.test(path))
      continue;
    const name = "/project/" + safePath(path);
    data.set(name, decode(source.get(path)));
    if (!name.endsWith(".json")) roots.push(name);
  }
  const checked = roots.length;
  if (!checked)
    return {
      ok: true,
      checked,
      count: 0,
      message: "No TypeScript files to check.",
    };
  if (manifest.cpp || manifest.rust) {
    // Standalone demos import numeric functions from the embedded module.
    roots.push("/lib/pside-wasm.d.ts");
    data.set(
      roots.at(-1),
      'declare module "pside:wasm" { const wasm: Record<string,(...args:number[])=>number>; export default wasm; }',
    );
  }
  const host = {
    getSourceFile(fileName, version) {
      return data.has(fileName)
        ? ts.createSourceFile(fileName, data.get(fileName), version)
        : undefined;
    },
    getDefaultLibFileName: () => "/lib/lib.es2022.full.d.ts",
    getCurrentDirectory: () => "/project",
    getDirectories: () => [],
    getCanonicalFileName: (name) => name,
    useCaseSensitiveFileNames: () => true,
    getNewLine: () => "\n",
    fileExists: (path) => data.has(path),
    readFile: (path) => data.get(path),
    writeFile: () => {
      throw Error("TypeScript emit is disabled.");
    },
  };
  const options = {
    target: ts.ScriptTarget.ES2022,
    module: ts.ModuleKind.ESNext,
    moduleResolution: ts.ModuleResolutionKind.Bundler,
    jsx: ts.JsxEmit.ReactJSX,
    strict: true,
    skipLibCheck: true,
    noEmit: true,
    resolveJsonModule: true,
    allowImportingTsExtensions: true,
    esModuleInterop: true,
    types: [],
  };
  const program = ts.createProgram(roots, options, host);
  const diagnostics = ts.getPreEmitDiagnostics(program);
  const count = diagnostics.length,
    version = ts.version;
  const lines = diagnostics.slice(0, 24).map((d) => {
    let pos = "";
    if (d.file && d.start !== undefined) {
      const { line, character } = d.file.getLineAndCharacterOfPosition(d.start);
      pos =
        d.file.fileName.replace(/^\/project\//, "") +
        ":" +
        (line + 1) +
        ":" +
        (character + 1) +
        " ";
    }
    return (
      pos +
      "TS" +
      d.code +
      " " +
      ts.flattenDiagnosticMessageText(d.messageText, " ").slice(0, 440)
    );
  });
  const heading =
    "TypeScript " +
    version +
    " · " +
    checked +
    (checked === 1 ? " file" : " files") +
    " · " +
    count +
    " diagnostics";
  return {
    ok: !count,
    checked,
    count,
    version,
    message: [heading, ...lines].join("\n").slice(0, 7400),
  };
}
