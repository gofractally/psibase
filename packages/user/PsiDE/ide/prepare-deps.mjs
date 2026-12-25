// SDK preparation only. Rerun after building the pinned PSIO query runtime
// and installing the Psibase workspace with its checked-in Yarn lockfile.
//   node prepare-deps.mjs [path-to-psibase]
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";
import path from "node:path";
import fs from "node:fs";

const here = path.dirname(fileURLToPath(import.meta.url));
const repo = path.resolve(process.argv[2] || path.join(here, "../psibase"));
const ui = path.join(repo, "packages/user/Tickets/ui");
const outdir = path.join(here, "sdk/deps");
const req = createRequire(path.join(ui, "package.json"));
const pnp = req(path.join(repo, ".pnp.cjs"));
if (!process.versions.pnp) pnp.setup();
process.env.NODE_ENV = "production";
const esbuild = createRequire(req.resolve("vite"))("esbuild");
const ts = req("typescript");

// Match the named imports in Tickets, including multi-line imports and aliases.
// The rest of Lucide's catalog can then be dropped by esbuild.
const icons = new Set();
const src = path.join(ui, "src");
for (const file of fs.readdirSync(src, { recursive: true })) {
  if (!/\.tsx?$/.test(file) || /\.(test|spec)\.tsx?$/.test(file)) continue;
  const source = ts.createSourceFile(
    file,
    fs.readFileSync(path.join(src, file), "utf8"),
    ts.ScriptTarget.Latest,
  );
  for (const stmt of source.statements) {
    if (
      !ts.isImportDeclaration(stmt) ||
      stmt.moduleSpecifier.text !== "lucide-react"
    )
      continue;
    const names = stmt.importClause?.namedBindings;
    if (!names || !ts.isNamedImports(names))
      throw Error("Lucide requires named imports");
    for (const spec of names.elements)
      if (!spec.isTypeOnly) icons.add((spec.propertyName ?? spec.name).text);
  }
}
if (!icons.size) throw Error("Tickets icons not found");

// Use one split build. All entrypoints, including React DOM and Lucide, refer
// to the same React module. Static named exports let browser Rollup link what
// would otherwise be a collection of dynamic CommonJS export names.
const entries = new Map();
function add(id, name, contents) {
  entries.set(id, { name, contents });
}
for (const id of [
  "react",
  "react-dom",
  "react-dom/client",
  "react/jsx-runtime",
]) {
  const names = Object.keys(req(id))
    .filter((name) => !name.startsWith("__"))
    .sort();
  add(
    id,
    id.replace("/", "-"),
    `export {default, ${names.join(",")}} from "${id}";`,
  );
}
add("jsqr", "jsqr", 'export { default } from "jsqr";');
add(
  "lucide-react",
  "lucide-react",
  `export { ${[...icons].sort().join(",")} } from "lucide-react";`,
);
add("psio/pql-runtime", "pql-runtime", 'export * from "psio/pql-runtime";');
add(
  "@psibase/common-lib",
  "common-lib",
  'export * from "../../CommonApi/common/packages/common-lib/src/index.ts";',
);
add(
  "@psibase/markdown",
  "markdown",
  'export * from "../../AppStore/ui/src/lib/markdown.ts";',
);

const build = await esbuild.build({
  absWorkingDir: repo,
  entryPoints: Object.fromEntries(
    [...entries].map(([id, entry]) => [entry.name, "sdk:" + id]),
  ),
  plugins: [
    {
      name: "sdk-entries",
      setup(builder) {
        builder.onResolve({ filter: /^sdk:/ }, ({ path }) => ({
          path: path.slice(4),
          namespace: "sdk",
        }));
        builder.onLoad({ filter: /.*/, namespace: "sdk" }, ({ path }) => ({
          contents: entries.get(path).contents,
          loader: "js",
          resolveDir: ui,
        }));
      },
    },
  ],
  platform: "browser",
  target: "es2022",
  format: "esm",
  splitting: true,
  bundle: true,
  define: { "process.env.NODE_ENV": '"production"' },
  outdir,
  chunkNames: "chunk-[hash]",
  write: false,
  metafile: true,
  minify: true,
  legalComments: "inline",
  sourcemap: false,
});

const index = Object.fromEntries(
  [...entries].map(([id, entry]) => [id, entry.name + ".js"]),
);
const files = new Map();
const dependencies = new Map();
for (const file of build.outputFiles) {
  const name = path.basename(file.path);
  if (/^chunk-.*\.js$/.test(name)) index[name.slice(0, -3)] = name;
  if (file.text.includes(repo) || file.text.includes("/.caches/yarn/"))
    throw Error("Build path in " + name);
  files.set(name, file.contents);
}
for (const file of Object.values(index))
  if (!files.has(file)) throw Error("Missing entry " + file);
for (const [output, meta] of Object.entries(build.metafile.outputs)) {
  for (const imp of meta.imports) {
    if (imp.external || !files.has(path.basename(imp.path)))
      throw Error("Unbundled import in " + output + ": " + imp.path);
  }
  for (const [source, info] of Object.entries(meta.inputs)) {
    if (!info.bytesInOutput || source.startsWith("sdk:")) continue;
    const loc = pnp.findPackageLocator(path.resolve(repo, source));
    if (!loc) throw Error("Unknown dependency " + source);
    const { packageLocation } = pnp.getPackageInformation(loc);
    const pkg = JSON.parse(
      fs.readFileSync(path.join(packageLocation, "package.json"), "utf8"),
    );
    if (pkg.private || !pkg.name) continue;
    dependencies.set(pkg.name + "@" + pkg.version, {
      root: packageLocation,
      license: pkg.license,
    });
  }
}

const notices = [];
const read = (file) => fs.readFileSync(file, "utf8").trim();
notices.push("Psibase\n" + read(path.join(repo, "LICENSE")));
const psio = path.join(repo, "external/psio");
const psioLicense = ["LICENSE", "LICENSE.md", "LICENSE.txt"]
  .map((f) => path.join(psio, f))
  .find((f) => fs.existsSync(f));
notices.push(
  "PSIO query runtime\n" +
    (psioLicense
      ? read(psioLicense)
      : JSON.parse(read(path.join(psio, "js/package.json"))).license),
);
for (const [name, { root, license }] of [...dependencies].sort(([a], [b]) =>
  a.localeCompare(b),
)) {
  const texts = fs
    .readdirSync(root)
    .filter((f) => /^(licen[cs]e|copying|notice)([.-].*)?$/i.test(f))
    .sort()
    .map((f) => read(path.join(root, f)));
  // Some npm archives place the license at the end of the README.
  const readme = path.join(root, "README.md");
  if (!texts.length && fs.existsSync(readme)) {
    const notice = read(readme).match(
      /^This software is licensed under the MIT License\.[\s\S]+/m,
    );
    if (notice) texts.push(notice[0]);
  }
  if (!texts.length) console.warn("No license text in " + name);
  notices.push(
    [name, ...(texts.length ? texts : [String(license)])].join("\n"),
  );
}
fs.mkdirSync(outdir, { recursive: true });
const write = (name, data) => fs.writeFileSync(path.join(outdir, name), data);
for (const [name, contents] of files) write(name, contents);
write("LICENSES.txt", notices.join("\n\n" + "-".repeat(72) + "\n\n") + "\n");
write("index.json", JSON.stringify(index, null, 2) + "\n");
for (const old of fs.readdirSync(outdir)) {
  if (/^chunk-[A-Z0-9]+\.js$/.test(old) && !files.has(old))
    fs.unlinkSync(path.join(outdir, old));
}
console.log(
  `${files.size} modules, ${icons.size} icons, ${dependencies.size} external packages`,
);
