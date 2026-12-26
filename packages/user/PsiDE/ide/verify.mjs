// An app folder may carry its entire build input tree under source/. Files
// includes that tree in the folder CID and doesn't serve it as a page.
// Only the local bundled toolchain runs. No project scripts, client plugins,
// Vite configs, package managers or import-time user code are evaluated.
import { sourceLayout, checkComponents } from "./layout.mjs";
import { safePath, fingerprint } from "./files.mjs";
import { checkSDK, profile } from "./provenance.mjs";
import { localInput } from "./project.mjs";
import { extractSchemas, schemaNames } from "./schema.mjs";
import { generateBindings } from "./interface-bindings.mjs";
import { resolveInterfaces } from "./interface-project.mjs";
import { pack, accountName } from "./interface-compat.mjs";
import { groupLibraries, libraryPlan } from "./project-libraries.mjs";

const UTF8 = new TextDecoder("utf-8", { fatal: true });
const prefix = "source/";
const pages = new Set([
  "site/app.js",
  "site/app.css",
  "site/index.html",
  "site/THIRD-PARTY.txt",
]);
const ordinary = new Set([
  "psibase.json",
  "profile.json",
  "terms-of-service.md",
  "appstore/listing.md",
  "site/_csp",
  "site/_csp-paths",
  "site/_spa",
]);
const fields = new Set([
  "entry",
  "name",
  "queries",
  "schema",
  "sdl",
  "generated",
  "scalars",
  "rust",
  "cpp",
  "artifacts",
  "cargo",
  "components",
  "implementation",
  "selfHost",
  "typescript",
]);
const schemaFiles = new Set(schemaNames);
const equal = (a, b) =>
  a.length === b.length && a.every((byte, i) => byte === b[i]);
const sha = async (bytes) =>
  Array.from(
    new Uint8Array(await crypto.subtle.digest("SHA-256", bytes)),
    (v) => v.toString(16).padStart(2, "0"),
  ).join("");
const check = (condition, reason) => {
  if (!condition) throw Error(reason);
};
const errorText = (error) => String(error?.message ?? error).slice(0, 1000);
const wasm = (data) =>
  data.length >= 4 &&
  data[0] === 0 &&
  data[1] === 97 &&
  data[2] === 115 &&
  data[3] === 109;

// Restrict portable paths to one URL-safe spelling and one on-disk identity.
// Resolve aliases before splitting the snapshot from the candidate release.
function pathOf(name) {
  safePath(name);
  const parts = name.split("/");
  check(
    parts.length <= 13 &&
      parts.every(
        (p) =>
          p.length <= 255 &&
          /^[a-z0-9_@+~ -][a-z0-9_@+.~ -]*$/i.test(p) &&
          !p.endsWith("."),
      ),
    "Nonportable app path " + name,
  );
  return name;
}
function copyTree(tree, copy = true) {
  check(tree instanceof Map, "Choose a folder of files.");
  check(tree.size <= 4096, "A verification folder exceeds 4,096 files.");
  const out = new Map(),
    aliases = new Map();
  let bytes = 0, sdkBytes = 0;
  for (const [path, data] of tree) {
    const parts = pathOf(path).split("/");
    check(data instanceof Uint8Array, "Expected file bytes at " + path);
    if (path.startsWith("site/sdk/")) sdkBytes += data.length;
    else bytes += data.length;
    check(sdkBytes <= 512 * 1024 * 1024, "SDK assets exceed the 512 MiB package budget.");
    check(bytes <= 64 * 1024 * 1024, "A verification folder exceeds 64 MiB.");
    let parent = "";
    for (const [index, part] of parts.entries()) {
      const file = index === parts.length - 1;
      const spelling = parent + part;
      const key = spelling.toLowerCase().replace(/\.br$/, "");
      const prior = aliases.get(key);
      check(
        !prior || (!file && prior === spelling + "/"),
        "Ambiguous app path " + path,
      );
      aliases.set(key, spelling + (file ? "" : "/"));
      parent = spelling + "/";
    }
    out.set(path, copy ? new Uint8Array(data) : data);
  }
  return out;
}
function reserved(path) {
  return /^source(?:\.br)?(?:\/|$)/i.test(path);
}
function split(tree) {
  const source = new Map(),
    release = new Map();
  for (const [path, data] of tree) {
    if (path.startsWith(prefix)) source.set(path.slice(prefix.length), data);
    else {
      check(!reserved(path), "Use the exact source/ snapshot directory.");
      release.set(path, data);
    }
  }
  return { source, release };
}
export function extractSource(bundle) {
  // Avoid copying the complete compiler payload to return only source.
  return copyTree(split(copyTree(bundle, false)).source);
}
function sourcePath(path) {
  check(
    !/^release\/source(?:\.br)?(?:\/|$)/i.test(path),
    "The release/source/ path is reserved.",
  );
  check(
    !/\.(?:key|p12|pfx|pem)$/i.test(path),
    "Keep private keys outside published source.",
  );
}
export function withSource(source, release) {
  const out = copyTree(release, false);
  for (const path of out.keys())
    check(!reserved(path), "The release already contains a source/ snapshot.");
  for (const [path, bytes] of copyTree(source)) {
    sourcePath(path);
    out.set(prefix + path, bytes);
  }
  return copyTree(out, false);
}

// JSON.parse accepts duplicate keys. Reject them even with different escape
// spellings so a second host cannot select a different compiler or account.
function metadata(project, path) {
  check(project.has(path), "Missing " + path);
  const bytes = project.get(path);
  check(bytes.length <= 256 * 1024, "Oversized " + path);
  const text = UTF8.decode(bytes);
  const parsed = JSON.parse(text);
  check(
    parsed && typeof parsed === "object" && !Array.isArray(parsed),
    "Expected an object in " + path,
  );
  const stack = [];
  for (const [token] of text.matchAll(/[{}]|"(?:[^"\\]|\\.)*"\s*:?/g)) {
    if (token === "{") stack.push(new Set());
    else if (token === "}") stack.pop();
    else if (token.endsWith(":")) {
      const key = JSON.parse(token.slice(0, -1));
      const keys = stack.at(-1);
      check(!keys.has(key), "Duplicate field in " + path + " · " + key);
      keys.add(key);
    }
  }
  return parsed;
}
function recipe(project) {
  for (const path of project.keys()) sourcePath(path);
  const m = metadata(project, "pside.json");
  for (const key of Object.keys(m))
    check(fields.has(key), "Unsupported build setting " + key);
  const input = (key) => {
    const p = pathOf(m[key]);
    check(project.has(p), "Missing " + p);
    return p;
  };
  input("entry");
  if (m.typescript !== undefined) {
    check(m.typescript === "strict", "Unsupported TypeScript policy.");
    check(/\.(?:tsx?|mts)$/.test(m.entry) && !/\.d\.m?ts$/.test(m.entry), "Strict projects require a TypeScript entry point.");
  }
  if (m.rust !== undefined) input("rust");
  if (m.cpp !== undefined) input("cpp");
  if (m.queries !== undefined) {
    const dir = pathOf(m.queries) + "/";
    if (m.cargo === undefined) {
      input("schema");
      if (m.sdl !== undefined) input("sdl");
    }
    const generated = pathOf(m.generated ?? "src/generated") + "/";
    const known = new Set();
    for (const path of project.keys())
      if (path.startsWith(dir) && path.endsWith(".graphql")) {
        const target =
          generated + path.split("/").at(-1).slice(0, -8) + ".pql.ts";
        check(
          !known.has(target) && !project.has(target),
          "Multiple sources for " + target,
        );
        known.add(target);
      }
  }
  const app = metadata(project, "release/psibase.json");
  check(
    typeof app.account === "string" &&
      /^[a-z][a-z0-9-]{0,23}$/.test(app.account) &&
      !app.account.endsWith("-") &&
      !app.account.includes("--") &&
      !app.account.startsWith("x-"),
    "Invalid app account.",
  );
  if (m.selfHost !== undefined) {
    metadata(project, "release/appstore/developer.json");
    metadata(project, "release/profile.json");
    return m;
  }
  checkComponents(project, m, app.account);
  check(
    m.implementation === undefined || m.cargo !== undefined,
    "Unexpected service implementation.",
  );
  if (app.code !== undefined) {
    check(
      app.code && typeof app.code === "object" && !Array.isArray(app.code),
      "Invalid service code map.",
    );
    for (const path of Object.keys(app.code)) {
      check(
        pathOf(path).startsWith("server/") &&
          path.endsWith(".wasm") &&
          (project.has("release/" + path) ||
            (Array.isArray(m.artifacts) &&
              m.artifacts.some((item) => item?.path === path))),
        "Missing service module " + path,
      );
    }
  }
  if (project.has("release/profile.json"))
    metadata(project, "release/profile.json");
  for (const path of project.keys())
    if (path.startsWith("release/")) {
      const name = path.slice("release/".length);
      check(!reserved(name), "The release/source/ path is reserved.");
      check(!pages.has(name), "A prebuilt copy shadows generated file " + name);
    }
  if (m.artifacts !== undefined) {
    check(
      Array.isArray(m.artifacts) && m.artifacts.length <= 8,
      "Use up to eight compiler outputs.",
    );
    const occupied = new Set();
    for (const item of m.artifacts) {
      check(
        item &&
          typeof item === "object" &&
          Object.keys(item).every((key) =>
            ["kind", "path", "source", "schemas"].includes(key),
          ),
        "Unsupported artifact recipe.",
      );
      const { kind, path, source, schemas } = item;
      check(
        (kind === "cpp" || kind === "rust") && profile(project) === kind,
        "Use the selected C++ or Rust compiler for each artifact.",
      );
      check(
        pathOf(source).endsWith(kind === "rust" ? ".rs" : ".cpp") &&
          project.has(source),
        "Missing compiler source " + source,
      );
      check(
        pathOf(path).endsWith(".wasm") &&
          !reserved(path) &&
          !occupied.has(path) &&
          !project.has("release/" + path),
        "Conflicting Wasm output " + path,
      );
      occupied.add(path);
      if (schemas !== undefined)
        check(!reserved(pathOf(schemas)), "Reserved schema directory");
    }
  }
  return m;
}

// Shared by publication and independent verification. Artifact names are
// literal outputs. Compilers accept source text only and a fixed SDK.
async function compile(project, manifest, log, previewCache, cache) {
  const built = await emit(project, manifest, log, previewCache, cache);
  if (manifest.typescript === "strict") {
    // Use actual output schemas, including those extracted from this build.
    // Checking here also covers Clean Verify, previews and agent builds.
    const { checkTypes } = await import("./typecheck.mjs");
    const result = await checkTypes(project, built.files);
    log(result.message);
    if (!result.ok) throw Error(result.message);
  }
  return built;
}
async function emit(project, manifest, log, previewCache, cache) {
  if (manifest.selfHost !== undefined) {
    const { buildHosted } = await import("./self-host.mjs");
    const result = await buildHosted(project, manifest, log);
    result.files = copyTree(result.files, false);
    return result;
  }
  const { build } = await import("./engine.mjs");
  const { generated: bindings, imports } = await resolveInterfaces(project);
  const libraries = await libraryPlan(project);
  const sources = groupLibraries(project);
  const libKey = [...libraries];
  if (bindings.size) {
    log(
      "Interfaces  Pinned " +
        Object.keys(imports)
          .map((a) => "@" + a)
          .join(", "),
    );
    project = new Map([...project, ...bindings]);
  }
  if (libraries.size) log("Libraries  " + [...libraries.keys()].join(", "));
  let generated;
  let inputs = project;
  if (manifest.cargo !== undefined) {
    const { validateCargo, buildCargo } = await import("./cargo.mjs");
    validateCargo(project, manifest, metadata(project, "release/psibase.json"));
    if (previewCache) {
      const { isCargoSource } = await import("./cargo-driver.mjs");
      const key = await fingerprint(
        new Map([...project].filter(([name]) => isCargoSource(name))),
      );
      if (previewCache.key === key) {
        log("Cargo  Reusing the unchanged service build");
        generated = previewCache.output;
      } else {
        generated = await buildCargo(project, log, undefined, cache);
        previewCache.key = key;
        previewCache.output = generated;
      }
    } else generated = await buildCargo(project, log, undefined, cache);
    inputs = new Map([...project, ...generated.schemas]);
  }
  // The module embedded by the web build and the listed artifact often
  // come from the same source. Even a clean build needs just one invocation.
  const modules = new Map();
  const compileModule = async (kind, source) => {
    if (modules.has(source)) return modules.get(source);
    const data = project.get(source);
    const compile = async () => {
      log((kind === "cpp" ? "Clang" : "Rust") + "  Compiling " + source);
      const code = UTF8.decode(data);
      return kind === "cpp"
        ? (await import("./cpp.mjs")).compileCpp(code, project)
        : (await import("./rust.mjs")).compileRust(code, libraries, sources);
    };
    const module = cache
      ? await cache.run(source, ["module", kind, source, libKey], data, compile)
      : await compile();
    modules.set(source, module);
    return module;
  };
  const result = await build(inputs, log, compileModule);
  const add = (path, bytes) => {
    check(!result.files.has(path), "Conflicting generated output " + path);
    result.files.set(path, bytes);
  };
  if (generated) for (const [path, data] of generated.files) add(path, data);
  for (const { kind, source, path, schemas } of manifest.artifacts ?? []) {
    log("Compile  " + source + " → " + path);
    const module = await compileModule(kind, source);
    add(path, module);
    if (schemas) {
      for (const [name, bytes] of extractSchemas(module))
        add(schemas + "/" + name, bytes);
    }
  }
  // Re-read the schema after linking. Check annotated names/types against
  // these exact bytes, independently of any developer-provided sidecars.
  if (generated || manifest.artifacts?.some((a) => a.schemas)) {
    const { generateDocs } = await import("./schema-docs.mjs");
    const document = async (wasm, schemaPath, sources) => {
      const embedded = extractSchemas(wasm).get("service.schema.json");
      if (!embedded) return;
      check(
        result.files.has(schemaPath) &&
          equal(result.files.get(schemaPath), embedded),
        "Embedded service schema mismatch " + schemaPath,
      );
      const docs = await generateDocs(
        embedded,
        sources.map(({ source, language }) => ({
          path: source,
          language,
          data: project.get(source),
        })),
        project,
      );
      if (docs) {
        const path = schemaPath.replace(/\.json$/, ".docs.json");
        add(path, docs);
        log("Docs  " + path + " · checked against embedded schema");
      }
    };
    if (generated)
      for (const [path, code] of generated.files) {
        const match = /^server\/(.+)\.wasm$/.exec(path);
        if (!match) continue;
        const account = match[1];
        const parts = manifest.components.filter(
          (p) =>
            p.account === account &&
            (["query", "verify", "types"].includes(p.role) ||
              (p.role === "service" && p.language === manifest.implementation)),
        );
        const schemaPath =
          "schema/" + account.replace(/\+1$/, "-rpc") + ".json";
        await document(code, schemaPath, parts);
      }
    for (const a of manifest.artifacts ?? [])
      if (a.schemas)
        await document(
          result.files.get(a.path),
          a.schemas + "/service.schema.json",
          [{ language: a.kind, source: a.source }],
        );
  }
  // Export bindings from the final linked custom section. Verification
  // runs exactly this exporter again, without access to a network.
  const modulesByPath = {};
  for (const [path, code] of [...result.files]) {
    if (!path.endsWith(".wasm")) continue;
    modulesByPath[path] = await sha(code);
    if (
      !path.startsWith("server/") &&
      !manifest.artifacts?.some((a) => a.path === path && a.schemas)
    )
      continue;
    const embedded = extractSchemas(code).get("service.schema.json");
    if (!embedded) continue;
    const schema = JSON.parse(UTF8.decode(embedded));
    const account = accountName((schema.schema ?? schema).service);
    if (path.startsWith("server/"))
      check(
        path === "server/" + account + ".wasm",
        "Wrong service identity in " + path,
      );
    const prefix = "interfaces/" + account + "/";
    add(prefix + "service.schema.json", embedded);
    const docs =
      result.files.get(
        "schema/" + account.replace(/\+1$/, "-rpc") + ".docs.json",
      ) ??
      result.files.get(
        manifest.artifacts?.find((a) => a.path === path)?.schemas +
          "/service.schema.docs.json",
      );
    if (docs) add(prefix + "service.docs.json", docs);
    const exports = generateBindings(embedded, { vectors: true });
    for (const [name, data] of exports) add(prefix + safePath(name), data);
    add(
      prefix + "interface.json",
      pack({
        format: 1,
        account,
        module: path,
        wasm: modulesByPath[path],
        schema: await sha(embedded),
        bindings: await fingerprint(exports),
      }),
    );
    log("Export  @" + account + " · Rust, C++ and TypeScript");
  }
  if (Object.keys(imports).length || libraries.size) {
    add(
      "interfaces/imports.json",
      pack({
        format: 1,
        modules: modulesByPath,
        interfaces: imports,
        libraries: Object.fromEntries(libraries),
      }),
    );
  }
  result.files = copyTree(
    new Map([...result.files].sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))),
    false,
  );
  return result;
}
export async function buildWithArtifacts(
  project,
  log = () => {},
  previewCache,
  options = {},
) {
  const source = sourceLayout(copyTree(project));
  const manifest = recipe(source);
  if (options.clean || options.clearCache) {
    if (previewCache) {
      delete previewCache.key;
      delete previewCache.output;
    }
    if (options.clean) {
      log("Cache  Clean build");
      previewCache = undefined;
    }
  }
  let cache;
  if (
    options.clearCache ||
    (!options.clean &&
      options.sdk &&
      (manifest.rust || manifest.cpp || manifest.cargo))
  ) {
    const { compilerCache } = await import("./compiler-cache.mjs");
    cache = await compilerCache(options, log);
  }
  return compile(source, manifest, log, previewCache, cache);
}

function opaqueInput(path, bytes, manifest) {
  return (
    wasm(bytes) ||
    path === manifest?.schema ||
    path === manifest?.sdl ||
    /(?:^|\/)schema\.json$/i.test(path) ||
    schemaFiles.has(path.split("/").at(-1).toLowerCase()) ||
    /(?:^|\/)(?:schemas?|generated|dist)\/|\.(?:bin|wasm|br|so|a|o|dll|exe|dylib|rlib|obj|zip|gz|schema(?:\.[^.]+)?|pql\.ts|ui-events\.json)$/i.test(
      path,
    )
  );
}
function simpleAsset(path, bytes) {
  return (
    !opaqueInput(path, bytes) &&
    (ordinary.has(path) ||
      /^(?:appstore\/img|site)\/.+\.(?:png|jpe?g|webp|svg|gif|avif|ico|woff2?|ttf|otf)$/i.test(
        path,
      ))
  );
}

async function describe(row, expected, actual) {
  if (expected) row.expected = await sha(expected);
  if (actual) {
    row.actual = await sha(actual);
    row.bytes = actual.length;
  }
  return row;
}
async function compare(path, kind, expected, actual, reason) {
  const status = !actual
    ? "missing"
    : !expected
      ? "unexpected"
      : !equal(expected, actual)
        ? "changed"
        : kind === "prebuilt"
          ? "unverified"
          : "match";
  return describe(
    { path, kind, status, ...(reason ? { reason } : {}) },
    expected,
    actual,
  );
}

// A sidecar can be compared with a prebuilt module's custom section, but
// matching two supplier-provided artifacts is never an independent rebuild.
function sidecars(files, rows) {
  const index = new Map(rows.map((row) => [row.path, row]));
  for (const [path, bytes] of files) {
    if (!path.endsWith(".wasm") || !wasm(bytes)) continue;
    let embedded;
    try {
      embedded = extractSchemas(bytes);
    } catch {
      continue;
    }
    for (const [name, expected] of embedded) {
      const other = path.slice(0, path.lastIndexOf("/") + 1) + name;
      const row = index.get(other);
      if (!row || !files.has(other)) continue;
      row.embeddedIn = path;
      if (!equal(expected, files.get(other))) {
        row.status = "changed";
        row.reason = "Schema differs from the custom section in " + path;
      }
    }
  }
}
function final(report) {
  const count = (s) => report.files.filter((f) => f.status === s).length;
  const changed = count("changed") + count("missing") + count("unexpected");
  const matches = count("match"),
    pending = count("unverified");
  report.counts = {
    matched: matches,
    unverified: pending,
    changed,
    generated: report.files.filter(
      (f) => f.kind === "generated" && f.status === "match",
    ).length,
  };
  report.status = changed
    ? "mismatch"
    : report.errors.length
      ? "unavailable"
      : pending
        ? "partial"
        : "verified";
  report.ok = report.status === "verified";
  report.summary =
    report.errors[0] ||
    (changed
      ? (changed === 1 ? "1 file differs" : changed + " files differ") +
        " from the rebuild"
      : pending
        ? matches +
          " files match · " +
          pending +
          " inputs or outputs unverified"
        : matches + " files match the rebuild");
  return report;
}
async function run(source, release, log, compareEmbedded) {
  const report = {
    account: null,
    sdk: null,
    source: null,
    release: null,
    files: [],
    errors: [],
    locked: false,
  };
  let inputs, outputs;
  try {
    const bundle = split(copyTree(release));
    outputs = bundle.release;
    inputs = source == null ? bundle.source : copyTree(source);
    report.source = inputs.size ? await fingerprint(inputs) : null;
    report.release = await fingerprint(outputs);
    if (compareEmbedded && bundle.source.size) {
      const entries = new Set([...inputs.keys(), ...bundle.source.keys()]);
      for (const path of [...entries].sort()) {
        const a = inputs.get(path),
          b = bundle.source.get(path);
        if (!a || !b || !equal(a, b))
          report.files.push(await compare(prefix + path, "snapshot", a, b));
      }
    }
    check(inputs.size, "No source snapshot in this app folder.");
    check(outputs.size, "No published files to compare.");
    inputs = sourceLayout(inputs);
    const manifest = recipe(inputs);
    report.account = metadata(inputs, "release/psibase.json").account;
    const key = "sdk/" + profile(inputs) + ".lock";
    const sdkLock = await localInput(key);
    const trusted = new Map([
      ["pside.json", inputs.get("pside.json")],
      ["pside.lock", sdkLock],
    ]);
    report.sdk = await checkSDK(trusted);
    if (inputs.has("pside.lock")) {
      const required = metadata(inputs, "pside.lock");
      const installed = metadata(trusted, "pside.lock");
      check(
        ["format", "algorithm", "profile", "sdk"].every(
          (k) => required[k] === installed[k],
        ),
        "The source requests another SDK. Install its exact version before verifying.",
      );
      report.locked = true;
    }
    log(
      "SDK  " +
        report.sdk.slice(0, 12) +
        (report.locked ? " · pinned" : " · local"),
    );
    // Rebuild directly, with no persistent store or worker preview state.
    log("Cache  Clean build · Verify");
    const built = await compile(inputs, manifest, log);
    const paths = new Set([...outputs.keys(), ...built.files.keys()]);
    for (const path of [...paths].sort()) {
      const expected = built.files.get(path),
        actual = outputs.get(path);
      const copied = inputs.has("release/" + path) &&
        !(manifest.selfHost && path === "appstore/developer.json");
      const pinned = manifest.selfHost?.app === "pside" && path.startsWith("site/sdk/") &&
        !/^site\/sdk\/(?:test-chain\.wasm|debug-service\.wasm|(?:rust|web|cpp|cargo|self)\.lock)(?:\.br)?$/.test(path);
      const kind = !expected
        ? "unknown"
        : pinned ? "sdk"
        : !copied
          ? "generated"
          : simpleAsset(path, expected)
            ? "static"
            : "prebuilt";
      const reason =
        kind === "prebuilt"
          ? "Copied bytes have no independent compiler output."
          : undefined;
      report.files.push(await compare(path, kind, expected, actual, reason));
    }
    sidecars(outputs, report.files);
    for (const path of [...inputs.keys()].sort()) {
      const data = inputs.get(path);
      if (!path.startsWith("release/") && opaqueInput(path, data, manifest)) {
        report.files.push(
          await describe(
            {
              path: prefix + path,
              kind: "input",
              status: "unverified",
              reason:
                "Prebuilt compiler input cannot be reconstructed by this SDK.",
            },
            null,
            data,
          ),
        );
      }
    }
  } catch (error) {
    report.errors.push(errorText(error));
    if (outputs)
      for (const path of [...outputs.keys()].sort()) {
        report.files.push(
          await describe(
            {
              path,
              kind: "unknown",
              status: "unverified",
              reason: "No complete independent rebuild.",
            },
            null,
            outputs.get(path),
          ),
        );
      }
  }
  return final(report);
}
export function verify(source, release, log = () => {}) {
  return run(source, release, log, true);
}
export function verifyBundle(bundle, log = () => {}) {
  return run(null, bundle, log, false);
}
