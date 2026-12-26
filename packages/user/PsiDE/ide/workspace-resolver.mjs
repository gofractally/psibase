// Workspace format 1. A repo is a logical mount name, never a path or URL.
// A project pins a full Git commit and/or the PsiDE file fingerprint (hash).
// Build inputs must exist here. Runtime references can also name external apps.
import { safePath, fingerprint } from "./files.mjs";
import { gitPath } from "./git.mjs";

const id = value => {
  if (typeof value !== "string" || !/^[a-z][a-z0-9_-]{0,62}$/.test(value))
    throw Error("Expected a project or repository name.");
  return value;
};
const revision = value => typeof value === "string" && /^(?:[a-f0-9]{40}|[a-f0-9]{64})$/.test(value);
const ordered = names => [...names].sort();

function mergePin(target, input) {
  for (const key of ["commit", "hash"]) {
    const pin = input[key];
    if (pin === undefined) continue;
    if (!revision(pin) || (key === "hash" && pin.length !== 64))
      throw Error("Invalid " + key + " for " + target.name);
    if (target[key] && target[key] !== pin) throw Error("Incompatible " + key + " pins for " + target.name);
    target[key] = pin;
  }
}

// Strongly connected sets in the combined graph require runtime links.
// Reject pure build cycles separately, before reading any repositories.
function graph(nodes, names) {
  const buildOrder = [], active = new Set(), done = new Set();
  function build(name) {
    if (active.has(name)) throw Error("Build cycle: " + [...active, name].join(" -> "));
    if (done.has(name)) return;
    active.add(name);
    for (const dep of ordered(nodes.get(name).build)) build(dep);
    active.delete(name);
    done.add(name);
    buildOrder.push(name);
  }
  names.forEach(build);
  const stack = [], index = new Map(), low = new Map(), runtimeCycles = [];
  function visit(name) {
    index.set(name, index.size);
    low.set(name, index.get(name));
    active.add(name);
    stack.push(name);
    const node = nodes.get(name);
    for (const dep of ordered(new Set([...node.build, ...node.runtime]))) {
      if (!nodes.has(dep)) continue;
      if (!index.has(dep)) {
        visit(dep);
        low.set(name, Math.min(low.get(name), low.get(dep)));
      } else if (active.has(dep)) low.set(name, Math.min(low.get(name), index.get(dep)));
    }
    if (index.get(name) !== low.get(name)) return;
    const group = [];
    do {
      const member = stack.pop();
      active.delete(member);
      group.push(member);
    } while (group.at(-1) !== name);
    if (group.length > 1 || node.runtime.has(name)) runtimeCycles.push(group.sort());
  }
  for (const name of names) if (!index.has(name)) visit(name);
  return { buildOrder, runtimeCycles };
}

export const maxSourceBytes = 256 * 1024 * 1024;
export const maxFiles = 16384;

// read({repo, path, commit?, hash?}) supplies {commit, files: Map}. No
// project-controlled code, dependency driver, URL or worktree is evaluated.
export async function resolveWorkspace(spec, read) {
  if (spec?.format !== 1 || !Array.isArray(spec.projects) || !spec.projects.length || spec.projects.length > 1024)
    throw Error("Expected workspace format 1 with 1–1024 projects.");
  const nodes = new Map(), pins = [];
  for (const row of spec.projects) {
    const name = id(row?.name), repo = id(row.repo);
    const path = row.path === undefined || row.path === "" ? "" : gitPath(safePath(row.path));
    const node = nodes.get(name) ?? { name, repo, path, build: new Set(), runtime: new Set() };
    if (repo !== node.repo || path !== node.path) throw Error("Conflicting source locations for " + name);
    mergePin(node, row);
    for (const kind of ["build", "runtime"]) {
      if (row[kind] !== undefined && !Array.isArray(row[kind])) throw Error("Invalid " + kind + " edges");
      for (const edge of row[kind] ?? []) {
        const dep = id(typeof edge === "string" ? edge : edge?.name);
        node[kind].add(dep);
        if (kind === "build" || typeof edge !== "string") pins.push([dep, edge]);
      }
    }
    nodes.set(name, node);
  }
  for (const [name, pin] of pins) {
    if (!nodes.has(name)) throw Error("Missing pinned project " + name);
    mergePin(nodes.get(name), pin);
  }
  const names = ordered(nodes.keys());
  for (const node of nodes.values()) if (!node.commit && !node.hash) throw Error("Unpinned project " + node.name);
  const plan = graph(nodes, names);
  const files = new Map(), projects = [], cache = new Map(), paths = new Map();
  let total = 0;
  for (const name of names) {
    const { repo, path, commit, hash, build, runtime } = nodes.get(name);
    const key = JSON.stringify([repo, path, commit, commit ? undefined : hash]);
    if (!cache.has(key)) {
      const input = await read({ repo, path, commit, hash });
      if (!(input?.files instanceof Map) || !input.files.size || !revision(input.commit) ||
        (commit && input.commit !== commit)) throw Error("Missing or wrong Git revision for " + name);
      const source = new Map();
      let bytes = 0;
      for (const leaf of ordered(input.files.keys())) {
        // Git metadata is outside the PsiDE source tree. Reject other
        // hidden paths rather than silently omitting potential inputs.
        gitPath(leaf);
        if (/^(?:\.github\/|(?:.*\/)?\.git(?:ignore|attributes)$)/.test(leaf)) continue;
        const data = input.files.get(leaf);
        if (!(data instanceof Uint8Array) || /\.(pem|key|pfx|p12|jwk)$/i.test(leaf))
          throw Error("Invalid or sensitive source file in " + name);
        if ((bytes += data.length) > maxSourceBytes - total || files.size + source.size >= maxFiles)
          throw Error("Workspace source limit exceeded.");
        source.set(safePath(leaf), new Uint8Array(data));
      }
      if (!source.size) throw Error("No source files in " + name);
      cache.set(key, { commit: input.commit, hash: await fingerprint(source), source, bytes });
    }
    const resolved = cache.get(key);
    if (hash && hash !== resolved.hash) throw Error("Source hash mismatch for " + name);
    if ((total += resolved.bytes) > maxSourceBytes || files.size + resolved.source.size > maxFiles)
      throw Error("Workspace source limit exceeded.");
    for (const [leaf, data] of resolved.source) {
      const dest = safePath("projects/" + name + "/" + leaf);
      let parent = "";
      for (const part of dest.split("/")) {
        parent = parent ? parent + "/" + part : part;
        const normalized = parent.normalize("NFC").toLowerCase();
        if ((paths.has(normalized) && paths.get(normalized) !== parent) || files.has(parent))
          throw Error("Conflicting workspace path " + parent);
        paths.set(normalized, parent);
      }
      files.set(dest, data);
    }
    projects.push({ name, repo, path, commit: resolved.commit, hash: resolved.hash, build: ordered(build), runtime: ordered(runtime) });
  }
  return { files, lock: { format: 1, projects, ...plan } };
}
