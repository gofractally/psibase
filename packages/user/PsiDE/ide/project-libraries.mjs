// Source dependencies are code, unlike an interface. They are always
// snapshotted, never resolved through an ambient package manager or host path.
import { fingerprint, safePath } from "./files.mjs";
import { json, pack, accountName } from "./interface-compat.mjs";
import { readLock, writeLock } from "./interface-project.mjs";

function check(ok, message) {
  if (!ok) throw Error(message);
}
const nameOK = (id) =>
  typeof id === "string" && /^[A-Za-z][a-zA-Z0-9_-]{0,62}$/.test(id);
const alias = (name) => name.replaceAll("-", "_");
const decode = (data) => new TextDecoder("utf-8", { fatal: true }).decode(data);
function localPath(base, path) {
  check(
    typeof path === "string" &&
      path &&
      !path.startsWith("/") &&
      !path.includes("\\"),
    "Use a relative library path",
  );
  const stack = base.split("/").filter(Boolean);
  for (const piece of path.split("/")) {
    if (piece === ".") continue;
    if (piece === "..") {
      check(stack.length, "Library path escapes project");
      stack.pop();
    } else stack.push(safePath(piece));
  }
  const result = stack.join("/");
  check(
    /^libraries\/[A-Za-z][A-Za-z0-9_-]*$|^deps\/[a-z0-9+-]+\/rust$/.test(
      result,
    ),
    "Library must be in libraries/ or deps/<account>/rust",
  );
  return result;
}
export function groupLibraries(files) {
  const groups = new Map();
  for (const [path, data] of files) {
    if (!path.startsWith("libraries/")) continue;
    const [, id, ...parts] = safePath(path).split("/");
    check(nameOK(id) && parts.length, "Use libraries/<name>/...");
    const p = parts.join("/");
    check(
      !/(^|\/)build\.rs$|\.(?:so|wasm|rlib|rmeta|o|a|dll|exe|dylib|zip|bin)$/i.test(
        p,
      ),
      "Source libraries cannot contain build scripts or binaries",
    );
    if (!groups.has(id)) groups.set(id, new Map());
    groups.get(id).set(p, data);
  }
  return groups;
}
export async function libraryPlan(files) {
  const lock = readLock(files),
    groups = groupLibraries(files),
    records = Object.create(null);
  for (const [id, pin] of Object.entries(lock.libraries)) {
    check(groups.has(id), "Missing pinned library " + id);
    check(
      pin &&
        typeof pin.publisher === "string" &&
        /^[a-f0-9]{64}$/.test(pin.sha256),
      "Invalid library pin for " + id,
    );
  }
  const logical = new Set();
  for (const id of [...groups.keys()].sort()) {
    check(!logical.has(alias(id)), "Duplicate crate name " + id);
    logical.add(alias(id));
    const tree = groups.get(id),
      sha256 = await fingerprint(tree);
    const pin = Object.hasOwn(lock.libraries, id) ? lock.libraries[id] : null;
    if (pin)
      check(
        accountName(pin.publisher) && pin.sha256 === sha256,
        "Modified vendored library " + id,
      );
    const meta = tree.has("library.json") ? json(tree.get("library.json")) : {};
    check(
      !meta.name || meta.name === id,
      "Wrong library name in libraries/" + id,
    );
    const deps = meta.dependencies ?? [];
    const features = meta.features ?? [];
    check(
      [deps, features].every((a) => Array.isArray(a) && a.every(nameOK)),
      "Invalid dependencies or features in " + id,
    );
    const rust = tree.has("src/lib.rs") || tree.has("Cargo.toml");
    const cpp = [...tree.keys()].some((p) =>
      /^include\/.+\.(h|hpp|hxx)$/.test(p),
    );
    check(
      rust || cpp,
      "Expected src/lib.rs, Cargo.toml or include/ in libraries/" + id,
    );
    records[id] = {
      sha256,
      ...(pin ? { publisher: pin.publisher } : {}),
      rust,
      cpp,
      dependencies: [...deps].sort(),
      features: [...features].sort(),
    };
  }
  const plan = new Map(),
    active = new Set();
  function visit(id) {
    if (plan.has(id)) return;
    check(Object.hasOwn(records, id), "Missing library " + id);
    check(!active.has(id), "Library dependency cycle at " + id);
    active.add(id);
    for (const child of records[id].dependencies) visit(child);
    active.delete(id);
    plan.set(id, records[id]);
  }
  for (const id of Object.keys(records)) visit(id);
  return plan;
}

export async function vendorLibrary(project, source, publisher) {
  accountName(publisher);
  check(
    source.has("library.json"),
    "Select a source library containing library.json",
  );
  const meta = json(source.get("library.json"));
  check(nameOK(meta.name), "Invalid library name");
  const lock = readLock(project);
  const name = meta.name,
    out = new Map(project);
  check(
    !groupLibraries(project).has(name),
    "A library named " + name + " already exists",
  );
  for (const [path, data] of source) {
    check(
      /^(?:library\.json|Cargo\.toml|(?:src|include)\/.+\.(?:rs|hpp|h|hxx)|(?:LICENSE|README)(?:\.md|\.txt)?)$/.test(
        safePath(path),
      ),
      "Unsupported library input " + path,
    );
    out.set("libraries/" + name + "/" + path, data);
  }
  lock.libraries[name] = { publisher, sha256: await fingerprint(source) };
  writeLock(out, lock);
  await libraryPlan(out);
  return out;
}

export function headerFiles(files) {
  return [...files]
    .filter(([p]) => /^libraries\/[\w-]+\/include\/.+\.(h|hpp|hxx)$/.test(p))
    .sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0));
}

// Start from the locked package recipe. A project may extend its dependency
// table with ordinary path crates. SDK manifests and their features stay
// pinned. No implicit fetch, custom source replacement, or build.rs.
export function localResolver(project, tools, graph, baselines, units) {
  const roots = new Map(),
    active = new Set();
  const sdkExterns = Object.assign(
    {},
    ...Object.values(graph.crates).map((c) => c.externs),
  );
  function load(root, requested, options = {}) {
    const path = root + "/Cargo.toml";
    check(project.has(path), "Missing " + path);
    check(!active.has(root), "Dependency cycle at " + root);
    const [doc] = tools.manifests([decode(project.get(path))]);
    const name = doc.package?.name;
    check(
      nameOK(name) && name === requested,
      "Expected crate " + requested + " in " + path,
    );
    check(
      !doc.package.build &&
        !doc.lib?.["proc-macro"] &&
        !doc["build-dependencies"] &&
        !doc.target &&
        !doc.patch &&
        !doc.workspace &&
        !project.has(root + "/build.rs"),
      "Unsupported build hook in " + path,
    );
    check(
      !doc.package.edition ||
        doc.package.edition === "2021" ||
        doc.package.edition.workspace,
      "Unsupported edition in " + path,
    );
    const entry = root + "/" + safePath(doc.lib?.path ?? "src/lib.rs");
    check(project.has(entry), "Missing " + entry);
    const features = new Set();
    function feature(key) {
      check(
        nameOK(key) &&
          Object.hasOwn(doc.features ?? {}, key) &&
          Array.isArray(doc.features[key]),
        "Unknown or unsupported feature " + key + " in " + path,
      );
      if (features.has(key)) return;
      features.add(key);
      for (const other of doc.features[key]) feature(other);
    }
    if (doc.features?.default && options["default-features"] !== false)
      feature("default");
    for (const f of options.features ?? []) feature(f);
    const cfg = [...features].sort().map((f) => 'feature="' + f + '"');
    if (roots.has(root)) {
      const prior = roots.get(root);
      prior.cfg = [...new Set([...prior.cfg, ...cfg])].sort();
      return name;
    }
    check(
      !Object.hasOwn(graph.crates, name) &&
        !units.has(name) &&
        ![...units.keys()].some((n) => alias(n) === alias(name)),
      "Duplicate crate " + name,
    );
    const unit = {
      name,
      root,
      entry,
      types: ["rlib"],
      dependencies: [],
      externs: {},
      cfg,
      package: doc.package,
    };
    active.add(root);
    roots.set(root, unit);
    for (const [key, spec] of Object.entries(doc.dependencies ?? {})) {
      check(nameOK(key), "Invalid dependency in " + path);
      if (spec?.path) {
        const dep = load(localPath(root, spec.path), spec.package ?? key, spec);
        unit.dependencies.push(dep);
        unit.externs[alias(key)] = "@" + dep;
      } else {
        const lib = sdkExterns[alias(key)];
        check(
          Object.keys(spec || {}).length === 1 &&
            spec.workspace === true &&
            typeof lib === "string" &&
            !lib.startsWith("@"),
          "Unresolved SDK dependency " + key + " in " + path,
        );
        unit.externs[alias(key)] = lib;
      }
    }
    active.delete(root);
    units.set(name, unit);
    return name;
  }
  return (doc, unit, path) => {
    const original = baselines[path];
    check(original, "Missing pinned manifest for " + path);
    const base = structuredClone(doc),
      locals = [];
    for (const [key, spec] of Object.entries(doc.dependencies ?? {})) {
      if (Object.hasOwn(original.dependencies ?? {}, key)) continue;
      check(
        spec?.path &&
          nameOK(key) &&
          Object.keys(spec).every((k) =>
            ["path", "package", "features", "default-features"].includes(k),
          ),
        "Manifest changed in " +
          path +
          ". Only local path dependencies may be added.",
      );
      locals.push([key, spec]);
      delete base.dependencies[key];
    }
    check(
      JSON.stringify(base) === JSON.stringify(original) && locals.length,
      "Manifest changed in " + path + ". Resolve a new SDK lock.",
    );
    for (const [key, spec] of locals) {
      const id = alias(key);
      check(!Object.hasOwn(unit.externs, id), "Duplicate dependency " + id);
      const dep = load(
        localPath(unit.root, spec.path),
        spec.package ?? key,
        spec,
      );
      unit.externs[id] = "@" + dep;
    }
  };
}
