// SDK preparation only. Run after prepare-deps.mjs, with the same checkout,
// CommonApi sources and built PSIO runtime. No application code is run.
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";
import { dirname, join, relative, resolve, sep } from "node:path";
import fs from "node:fs";

const here = dirname(fileURLToPath(import.meta.url));
const repo = resolve(process.argv[2] || join(here, "../psibase"));
const req = createRequire(join(repo, "packages/user/Tickets/ui/package.json"));
if (!process.versions.pnp) req(join(repo, ".pnp.cjs")).setup();
const ts = req("typescript");
const esbuild = createRequire(req.resolve("vite"))("esbuild");
const read = (path) => fs.readFileSync(path, "utf8");
const out = join(here, "sdk/typecheck");
const declarations = {},
  notices = [];
function library(name, load = req) {
  const root = dirname(load.resolve(name + "/package.json"));
  const metadata = JSON.parse(read(join(root, "package.json")));
  for (const file of fs.readdirSync(root).sort()) {
    if (/^(license|notice|ThirdPartyNoticeText)(\.|$)/i.test(file))
      notices.push(
        name + " " + metadata.version + "\n" + read(join(root, file)),
      );
  }
  return root;
}
function declarationsIn(source, dest, names) {
  for (const path of names ||
    fs.readdirSync(source, { recursive: true }).sort()) {
    if (path.endsWith(".d.ts"))
      declarations["/node_modules/" + dest + "/" + path] = read(
        join(source, path),
      );
  }
}
const lib = join(library("typescript"), "lib");
// Collect exactly the references reachable from the browser default library.
function include(name) {
  if (declarations["/lib/" + name]) return;
  const code = read(join(lib, name));
  declarations["/lib/" + name] = code;
  for (const ref of ts.preProcessFile(code).libReferenceDirectives)
    include("lib." + ref.fileName + ".d.ts");
}
include("lib.es2022.full.d.ts");
const react = library("@types/react");
declarationsIn(react, "react", [
  "index.d.ts",
  "global.d.ts",
  "jsx-runtime.d.ts",
]);
declarationsIn(library("@types/react-dom"), "react-dom", [
  "index.d.ts",
  "client.d.ts",
]);
declarationsIn(
  library("csstype", createRequire(join(react, "package.json"))),
  "csstype",
  ["index.d.ts"],
);
declarationsIn(join(library("jsqr"), "dist"), "jsqr");
// Match the SDK bundle's restricted named exports, including icon aliases.
const icons = read(join(here, "sdk/deps/lucide-react.js"));
const exports = ts
  .createSourceFile("lucide.js", icons, ts.ScriptTarget.Latest)
  .statements.filter(ts.isExportDeclaration)
  .flatMap((e) => e.exportClause.elements.map((x) => x.name.text));
if (!exports.length) throw Error("Run prepare-deps first.");
const lucide = read(join(library("lucide-react"), "dist/lucide-react.d.ts"));
const lucideTypes = lucide.match(/^[\s\S]*?type LucideIcon = [^;]+;/)?.[0];
if (!lucideTypes) throw Error("Check the Lucide declaration format.");
declarations["/node_modules/lucide-react/index.d.ts"] =
  lucideTypes +
  "\n" +
  exports.map((x) => "export declare const " + x + ": LucideIcon;").join("\n");
// Generate types from the same CommonApi source as prepare-deps. The
// workspace's ignored dist/ can still belong to an earlier chain revision.
const common = join(repo, "packages/user/CommonApi/common/packages/common-lib");
const config = ts.readConfigFile(join(common, "tsconfig.json"), read);
if (config.error) throw Error(ts.flattenDiagnosticMessageText(config.error.messageText, "\n"));
const parsed = ts.parseJsonConfigFileContent(config.config, ts.sys, common, {
  noEmit: false,
  declaration: true,
  emitDeclarationOnly: true,
  noEmitOnError: true,
  newLine: ts.NewLineKind.LineFeed,
});
const program = ts.createProgram(parsed.fileNames, parsed.options);
const generated = new Map();
const result = program.emit(undefined, (name, data) => {
  const path = relative(join(common, "src"), name).split(sep).join("/");
  if (!path.startsWith("../") && path.endsWith(".d.ts"))
    generated.set(path, data);
});
const diagnostics = [...parsed.errors, ...result.diagnostics];
if (result.emitSkipped || diagnostics.length)
  throw Error(ts.formatDiagnostics(diagnostics, {
    getCanonicalFileName: (file) => file,
    getCurrentDirectory: () => repo,
    getNewLine: () => "\n",
  }));
if (!generated.has("index.d.ts")) throw Error("Missing CommonApi declarations");
for (const name of [...generated.keys()].sort())
  declarations["/node_modules/@psibase/common-lib/" + name] = generated.get(name);
declarationsIn(join(repo, "packages/psio-pql-runtime/dist"), "psio");
const markdown = read(
  join(repo, "packages/user/AppStore/ui/src/lib/markdown.ts"),
);
declarations["/node_modules/@psibase/markdown/index.d.ts"] =
  ts.transpileDeclaration(markdown, {
    fileName: "markdown.ts",
    compilerOptions: { target: ts.ScriptTarget.ES2022 },
  }).outputText;

// The same ES module runs in browsers and in clpsi. No Node system host,
// filesystem fallback, dynamic require or project-specified compiler plugins.
const { code: compiler } = await esbuild.transform(
  "export default (()=>{const  process={versions:{}}, module=undefined, require=undefined;\n" +
    read(req.resolve("typescript")) +
    "\nreturn ts;})();",
  {
    format: "esm",
    target: "es2022",
    platform: "browser",
    minify: true,
    legalComments: "none",
  },
);
fs.mkdirSync(out, { recursive: true });
fs.writeFileSync(join(out, "compiler.mjs"), compiler);
fs.writeFileSync(
  join(out, "declarations.json"),
  JSON.stringify(declarations) + "\n",
);
fs.writeFileSync(join(out, "LICENSES.txt"), notices.join("\n\n---\n\n") + "\n");
console.log(
  "TypeScript " +
    ts.version +
    " · " +
    Object.keys(declarations).length +
    " declaration files",
);
