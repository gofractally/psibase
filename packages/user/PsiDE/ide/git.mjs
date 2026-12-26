// Shared browser and CLI Git object engine. SHA-1 object IDs interoperate
// with Git. App Store releases are separately identified by Files.
// The in-memory object map is append-only. Storage adapters publish new
// bytes and refs together without rewriting already stored objects.
import { safePath } from "./files.mjs";

const utf8 = new TextEncoder();
const reader = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true });
const hex = (bytes) => Array.from(bytes, (v) => v.toString(16).padStart(2, "0")).join("");
const idPattern = /^[0-9a-f]{40}$/;
const digest = async (bytes) => new Uint8Array(await crypto.subtle.digest("SHA-1", bytes));

function concat(parts) {
  const out = new Uint8Array(parts.reduce((n, p) => n + p.length, 0));
  let offset = 0;
  for (const p of parts) {
    out.set(p, offset);
    offset += p.length;
  }
  return out;
}

async function objectId(kind, bytes) {
  return digest(concat([utf8.encode(`${kind} ${bytes.length}\0`), bytes]));
}

async function put(objects, kind, bytes) {
  const id = await objectId(kind, bytes);
  const key = hex(id), existing = objects.get(key);
  if (existing) {
    if (existing.kind !== kind || compareBytes(existing.bytes, bytes))
      throw Error("Conflicting Git objects.");
  } else objects.set(key, { kind, bytes });
  return id;
}

export async function get(repo, oid, kind) {
  const object = repo.objects.get(oid);
  if (
    !idPattern.test(oid) ||
    object?.kind !== kind ||
    !(object.bytes instanceof Uint8Array) ||
    hex(await objectId(kind, object.bytes)) !== oid
  ) {
    throw Error(`Missing or corrupt Git ${kind} ${oid}`);
  }
  return object.bytes;
}

function compareBytes(a, b) {
  const n = Math.min(a.length, b.length);
  for (let i = 0; i < n; ++i) if (a[i] !== b[i]) return a[i] - b[i];
  return a.length - b.length;
}

export async function gitObjectId(kind, bytes) {
  return hex(await objectId(kind, bytes));
}

function validOid(oid) {
  if (typeof oid !== "string" || !idPattern.test(oid)) throw Error("Invalid Git object ID.");
  return oid;
}

// Preserve Git-only content such as .github/workflows in the object database.
// It never enters the project filesystem, which has stricter path rules.
export function gitPath(path) {
  if (
    typeof path !== "string" ||
    !path ||
    path.length > 512 ||
    reader.decode(utf8.encode(path)) !== path ||
    /[\\:\x00-\x1f\x7f]/.test(path) ||
    path
      .split("/")
      .some(
        (part) =>
          !part ||
          part !== part.trim() ||
          part.endsWith(".") ||
          /^(\.git|git~[0-9]+|__proto__)$/i.test(part) ||
          /[\u200b-\u200f\u202a-\u202e\u2066-\u206f\ufeff]/u.test(part),
      )
  )
    throw Error("Invalid Git path " + path);
  return path;
}

function editable(path) {
  try {
    safePath(path);
    return true;
  } catch {
    return false;
  }
}

const treeKey = (name, mode) => utf8.encode(name + (mode === "40000" ? "/" : ""));
function entryName(name, mode, names) {
  if (!["40000", "100644", "100755"].includes(mode) || gitPath(name).includes("/"))
    throw Error("Unsupported Git tree entry.");
  const key = name.normalize("NFC").toLowerCase();
  if (names.has(key)) throw Error("Conflicting Git path " + name);
  names.add(key);
}

export function encodeTree(rows) {
  const names = new Set();
  const items = Array.from(rows, ({ name, mode, oid }) => {
    if (mode === "040000") mode = "40000";
    entryName(name, mode, names);
    const id = Uint8Array.from(validOid(oid).match(/../g), (v) => parseInt(v, 16));
    return { key: treeKey(name, mode), head: utf8.encode(mode + " " + name + "\0"), id };
  });
  items.sort((a, b) => compareBytes(a.key, b.key));
  return concat(items.flatMap(({ head, id }) => [head, id]));
}

export function* entries(bytes) {
  const names = new Set();
  let last;
  for (let at = 0; at < bytes.length; ) {
    const sp = bytes.indexOf(32, at);
    const nul = bytes.indexOf(0, sp + 1);
    if (sp <= at || nul <= sp + 1 || nul + 21 > bytes.length) throw Error("Invalid Git tree.");
    const mode = reader.decode(bytes.subarray(at, sp));
    const name = reader.decode(bytes.subarray(sp + 1, nul));
    entryName(name, mode, names);
    const key = treeKey(name, mode);
    if (last && compareBytes(last, key) >= 0) throw Error("Unsorted Git tree.");
    last = key;
    yield {
      name,
      mode,
      kind: mode === "40000" ? "tree" : "blob",
      oid: hex(bytes.subarray(nul + 1, nul + 21)),
    };
    at = nul + 21;
  }
}

function copyFiles(files, full) {
  const copy = new Map();
  for (const [path, data] of files) {
    if (!full) safePath(path);
    gitPath(path);
    if (!(data instanceof Uint8Array)) throw Error("Invalid Git file " + path);
    copy.set(path, new Uint8Array(data));
  }
  return copy;
}

async function snapshot(files, objects, modes) {
  const root = new Map();
  for (const [path, bytes] of files) {
    const parts = path.split("/");
    let dir = root;
    const leaf = parts.pop();
    for (const part of parts) {
      if (!dir.has(part)) dir.set(part, new Map());
      dir = dir.get(part);
      if (!(dir instanceof Map)) throw Error("Conflicting Git path " + path);
    }
    if (dir.has(leaf)) throw Error("Conflicting Git path " + path);
    const mode = modes.has(path) ? modes.get(path) : "100644";
    if (mode !== "100644" && mode !== "100755") throw Error("Invalid Git file mode.");
    dir.set(leaf, { bytes, mode });
  }
  async function saveTree(dir) {
    const rows = [];
    for (const [name, item] of dir) {
      if (item instanceof Map) rows.push({ name, mode: "40000", oid: await saveTree(item) });
      else
        rows.push({ name, mode: item.mode, oid: hex(await put(objects, "blob", item.bytes)) });
    }
    return hex(await put(objects, "tree", encodeTree(rows)));
  }
  return saveTree(root);
}

export async function gitSnapshot(files, modes = new Map()) {
  const objects = new Map();
  const tree = await snapshot(copyFiles(files, true), objects, new Map(modes));
  return { tree, objects };
}

export async function treeId(files) {
  return snapshot(copyFiles(files, false), new Map(), new Map());
}

export function commitRefs(bytes) {
  // Only decode the headers. Signed Git commits and non-UTF-8 messages keep
  // their exact original bytes for export.
  let end = 0;
  while (end + 1 < bytes.length && !(bytes[end] === 10 && bytes[end + 1] === 10)) end++;
  if (end + 1 >= bytes.length) throw Error("Invalid Git commit headers.");
  const lines = reader.decode(bytes.subarray(0, end)).split("\n");
  if (!lines[0].startsWith("tree ")) throw Error("Invalid Git commit tree.");
  const tree = validOid(lines[0].slice(5));
  const parents = [];
  let i = 1;
  while (lines[i]?.startsWith("parent ")) parents.push(validOid(lines[i++].slice(7)));
  if (
    !lines[i]?.startsWith("author ") ||
    !lines[i + 1]?.startsWith("committer ") ||
    lines.slice(i + 2).some((line) => /^(?:parent|tree|author|committer) /.test(line))
  )
    throw Error("Invalid Git commit headers.");
  const authorLine = lines[i].slice(7);
  const committerLine = lines[i + 1].slice(10);
  checkIdentity(authorLine);
  checkIdentity(committerLine);
  return { tree, parents, authorLine, committerLine };
}

function checkIdentity(line) {
  if (
    typeof line !== "string" ||
    /[\0-\x1f\x7f]/.test(line) ||
    !/^[^<>]* <[^<>]*> [0-9]+ [+-](?:[01][0-9]|2[0-3])[0-5][0-9]$/.test(line)
  )
    throw Error("Invalid Git author or committer line.");
}

// Deterministic zlib streams of stored DEFLATE blocks. Git accepts these
// unchanged. Exporting the same repo yields equal bytes even if the hosts
// ship different native compressors.
const u32 = (n) => Uint8Array.of(n >>> 24, n >>> 16, n >>> 8, n);
function zlib(data) {
  const parts = [Uint8Array.of(0x78, 1)];
  let a = 1,
    b = 0;
  for (const v of data) {
    a = (a + v) % 65521;
    b = (b + a) % 65521;
  }
  let at = 0;
  do {
    const n = Math.min(data.length - at, 65535);
    const last = at + n === data.length;
    parts.push(
      Uint8Array.of(last ? 1 : 0, n, n >>> 8, ~n, ~n >>> 8),
      data.subarray(at, at + n),
    );
    at += n;
  } while (at < data.length);
  parts.push(u32((b << 16) | a));
  return concat(parts);
}

function packHeader(kind, size) {
  const type = { commit: 1, tree: 2, blob: 3 }[kind];
  let byte = type * 16 + (size % 16);
  const parts = [];
  for (size = Math.floor(size / 16); size; size = Math.floor(size / 128)) {
    parts.push(byte | 128);
    byte = size % 128;
  }
  return Uint8Array.of(...parts, byte);
}

// Match Git's branch-name restrictions. File/directory conflicts additionally
// depend on the other refs and are checked whenever a ref is created or moved.
export function branchName(name) {
  if (
    typeof name !== "string" ||
    !name ||
    name === "HEAD" ||
    name.startsWith("-") ||
    name.endsWith(".") ||
    name.includes("..") ||
    name.includes("@{") ||
    /[\x00-\x20\x7f~^:?*\\[]/.test(name) ||
    reader.decode(utf8.encode(name)) !== name ||
    name
      .split("/")
      .some(
        (part) =>
          !part ||
          part.startsWith(".") ||
          part.endsWith(".lock") ||
          utf8.encode(part).length > 255,
      )
  )
    throw Error("Invalid Git branch name.");
  return name;
}

function checkRefs(branches, commits) {
  const names = new Set();
  for (const [name, oid] of branches) {
    const key = branchName(name).normalize("NFC").toLowerCase();
    if (names.has(key)) throw Error("Conflicting Git branch " + name);
    names.add(key);
    if (!commits.has(oid)) throw Error("Unknown Git revision for branch " + name);
  }
  for (const name of names) {
    for (let i = name.indexOf("/"); i >= 0; i = name.indexOf("/", i + 1))
      if (names.has(name.slice(0, i))) throw Error("Conflicting Git branch " + name);
  }
}

function revision(repo, oid) {
  const record = repo.commits.get(oid);
  if (!record) throw Error("Unknown Git revision " + oid);
  return record;
}

// Iterative reverse postorder keeps every parent below all of its children,
// including common ancestors shared by both sides of a merge.
function reachable(repo, head, seen = new Set()) {
  const path = new Set();
  const result = [];
  const stack = [head];
  while (stack.length) {
    const oid = stack.at(-1);
    if (seen.has(oid)) {
      stack.pop();
      continue;
    }
    const entry = revision(repo, oid);
    if (path.has(oid)) {
      stack.pop();
      path.delete(oid);
      seen.add(oid);
      result.push(entry);
      continue;
    }
    path.add(oid);
    if (repo.shallow?.has(oid)) continue;
    for (const parent of entry.parents) {
      if (path.has(parent)) throw Error("Cycle in Git history.");
      if (!seen.has(parent)) stack.push(parent);
    }
  }
  return result.reverse();
}

function sameRefs(a, b) {
  return (
    a.tree === b.tree &&
    a.parents.length === b.parents.length &&
    a.parents.every((oid, i) => oid === b.parents[i])
  );
}

function indexEntry(repo, id, entry) {
  if (entry?.oid !== validOid(id)) throw Error("Invalid Git revision index.");
  if (
    typeof entry.author !== "string" ||
    typeof entry.message !== "string" ||
    !Number.isSafeInteger(entry.epoch) ||
    entry.epoch < 0
  )
    throw Error("Invalid Git revision metadata.");
  const object = repo.objects.get(id);
  if (object && (object.kind !== "commit" || !(object.bytes instanceof Uint8Array)))
    throw Error("Invalid Git commit object.");
  const refs = object && commitRefs(object.bytes);
  if (!refs && !repo.anchors.has(id)) throw Error("Missing or corrupt Git commit " + id);
  const parents = entry.parents ?? refs?.parents;
  if (!Array.isArray(parents) || new Set(parents).size !== parents.length)
    throw Error("Invalid Git parents.");
  const record = { ...entry, tree: validOid(entry.tree), parents: parents.map(validOid) };
  if (refs && !sameRefs(record, refs))
    throw Error("Git commit index does not match its object.");
  if (entry.authorLine !== undefined) checkIdentity(entry.authorLine);
  if (refs) record.authorLine = refs.authorLine;
  return record;
}

function select(repo, branch) {
  const head = repo.branches.get(branch);
  if (!head) throw Error("Unknown Git branch " + branch);
  const history = reachable(repo, head);
  return { ...repo, branch, head, tree: history[0].tree, history };
}

// Legacy workspaces have only a head, a history array and the object database.
// Recover the actual parents and author identities from those commit objects.
export function normalizeRepo(repo) {
  if (!repo) return null;
  const branch = repo.branch ?? "main";
  const branches = new Map(repo.branches ?? [[branch, repo.head]]);
  const commits = new Map();
  const next = {
    ...repo,
    branch,
    branches,
    commits,
    objects: new Map(repo.objects),
    anchors: new Set(repo.anchors),
    shallow: new Set(repo.shallow),
  };
  const records = repo.commits ?? repo.history.map((entry) => [entry.oid, entry]);
  for (const [oid, entry] of records) {
    if (commits.has(oid)) throw Error("Duplicate Git commit.");
    commits.set(oid, indexEntry(next, oid, entry));
    if (next.objects.has(oid)) next.anchors.delete(oid);
  }
  for (const oid of next.anchors) revision(next, oid);
  for (const oid of next.shallow) revision(next, oid);
  checkRefs(branches, commits);
  const current = select(next, branch);
  if (repo.head !== current.head || repo.tree !== current.tree)
    throw Error("Git HEAD does not match the current branch.");
  const seen = new Set(current.history.map((item) => item.oid));
  for (const oid of commits.keys()) if (!seen.has(oid)) reachable(next, oid, seen);
  return current;
}

export function switchBranch(repo, name) {
  return select(normalizeRepo(repo), branchName(name));
}

function updateBranch(repo, name, oid, create) {
  const next = normalizeRepo(repo);
  branchName(name);
  if (create && next.branches.has(name)) throw Error("Git branch already exists.");
  next.branches.set(name, oid);
  checkRefs(next.branches, next.commits);
  return select(next, create ? name : next.branch);
}

export function createBranch(repo, name, oid = repo.head) {
  return updateBranch(repo, name, oid, true);
}

export function pointBranch(repo, name, oid) {
  return updateBranch(repo, name, oid, false);
}

function ancestorIds(repo, oid) {
  return new Set(reachable(repo, oid).map((entry) => entry.oid));
}

export function ancestors(repo, oid = repo.head) {
  return ancestorIds(normalizeRepo(repo), oid);
}

export function isAncestor(repo, ancestor, descendant = repo.head) {
  return ancestors(repo, descendant).has(ancestor);
}

export function mergeBase(repo, a, b) {
  const dag = normalizeRepo(repo);
  const left = ancestorIds(dag, a);
  const common = new Set([...ancestorIds(dag, b)].filter((id) => left.has(id)));
  // A parent of a common ancestor is itself common, but cannot be a best base.
  const best = new Set(common);
  for (const id of common)
    for (const parent of dag.commits.get(id).parents) best.delete(parent);
  if (best.size > 1) throw Error("Ambiguous merge base: multiple common ancestors.");
  return best.values().next().value ?? null;
}

// Missing raw commit bytes are permitted only for explicitly imported metadata
// (e.g. a GitHub commit whose original signature bytes cannot be reconstructed).
// A full-fidelity export still needs and verifies each of those original bytes.
async function verifyCommit(repo, id) {
  const entry = revision(repo, id);
  if (!repo.anchors.has(id)) await get(repo, id, "commit");
  return entry;
}

// Bound expansion when a small remote tree repeats the same subtree many times.
// Local editing keeps the normal project limits and can include deep SDK trees.
async function walk(repo, tree, visit, imported = false) {
  let count = 0,
    size = 0,
    visible = 0;
  const cap = imported ? 4096 : 65536;
  const max = imported ? 32 * 1024 * 1024 : 256 * 1024 * 1024;
  async function read(oid, kind) {
    if (!imported) return get(repo, oid, kind);
    // importGit verified the IDs of all incoming bytes before walking the DAG.
    const object = repo.objects.get(oid);
    if (object?.kind !== kind || !(object.bytes instanceof Uint8Array))
      throw Error("Missing or corrupt Git " + kind + " " + oid);
    return object.bytes;
  }
  async function descend(oid, prefix, depth) {
    for (const entry of entries(await read(oid, "tree"))) {
      if (imported && depth >= 12) throw Error("Git tree is too deep.");
      if (++count > cap) throw Error("Too many Git tree entries.");
      const path = gitPath(prefix + entry.name);
      if (entry.kind === "tree") await descend(entry.oid, path + "/", depth + 1);
      else {
        const bytes = await read(entry.oid, "blob");
        size += bytes.length;
        if (imported && editable(path)) {
          if (/\.(?:p12|pem|key|pfx)$/i.test(path))
            throw Error("Keep key material outside the project.");
          visible++;
        }
        if (size > max || (imported && (bytes.length > 8 * 1024 * 1024 || visible > 2048)))
          throw Error("Git checkout exceeds 2048 editable files, 8 MiB per file or 32 MiB in total.");
        visit?.(path, entry.mode, bytes);
      }
    }
  }
  await descend(tree, "", 0);
}

export async function importGit(previous, incoming, localShallow = new Set()) {
  const existing = normalizeRepo(previous);
  const { commits, objects, head } = incoming;
  const branch = branchName(incoming.branch);
  if (!(commits instanceof Map) || !(objects instanceof Map))
    throw Error("Invalid Git import.");
  const merged = existing ?? {
    head: validOid(head),
    tree: commits.get(head)?.tree,
    branch,
    branches: new Map([[branch, head]]),
    objects: new Map(),
    commits: new Map(),
    anchors: new Set(),
    shallow: localShallow,
  };
  const added = new Map();
  let total = 0;
  // The remote provider enforces its own transfer budget. Local Git history
  // is bounded by incoming bytes and object count, not an arbitrary DAG depth.
  if (objects.size > 30000 || commits.size > 30000)
    throw Error("Git history exceeds import limits.");
  for (const [oid, record] of objects) {
    if (
      !["commit", "tree", "blob"].includes(record?.kind) ||
      !(record.bytes instanceof Uint8Array)
    )
      throw Error("Invalid imported Git object.");
    total += record.bytes.length;
    if (total > 96 * 1024 * 1024 || record.bytes.length > 8 * 1024 * 1024)
      throw Error("Git history exceeds import limits.");
    const object = { kind: record.kind, bytes: new Uint8Array(record.bytes) };
    const old = merged.objects.get(oid);
    if (old && (old.kind !== object.kind || compareBytes(old.bytes, object.bytes)))
      throw Error("Conflicting Git objects.");
    if (!old) {
      added.set(validOid(oid), object);
      merged.objects.set(oid, object);
    }
  }
  for (const [id, entry] of commits) {
    const old = merged.commits.get(id);
    if (!merged.objects.has(id)) merged.anchors.add(id);
    const record = indexEntry(merged, id, entry);
    if (old && !sameRefs(old, record)) throw Error("Conflicting Git commit metadata.");
    merged.commits.set(id, old ?? record);
  }
  const repo = normalizeRepo(merged);
  revision(repo, head);
  const trees = new Set([...commits.keys()].map((id) => repo.commits.get(id).tree));
  for (const [id, object] of added)
    if (id !== (await gitObjectId(object.kind, object.bytes)))
      throw Error("Corrupt imported Git " + object.kind + " " + id);
  for (const tree of trees) await walk(repo, tree, null, true);
  return repo;
}

async function restore(repo, oid, full) {
  const { tree } = await verifyCommit(repo, oid);
  const files = new Map(),
    modes = new Map();
  await walk(repo, tree, (path, mode, bytes) => {
    if (full || editable(path)) {
      files.set(path, new Uint8Array(bytes));
      modes.set(path, mode);
    }
  });
  return { files, modes };
}

export async function checkoutGit(repo, oid = repo.head) {
  return restore(normalizeRepo(repo), oid, true);
}

export async function checkout(repo, oid = repo.head) {
  return (await restore(normalizeRepo(repo), oid, false)).files;
}

async function writeWorking(repo, files, objects, parent, options) {
  // Capture before the first await. An edit during the digest must not change
  // either the new commit or the previous snapshot.
  const copy = copyFiles(files, options.full);
  const overrides = new Map(options.modes);
  const modes = new Map();
  if (parent && (!options.full || !options.modes)) {
    const base = await restore(repo, parent, true);
    for (const [path, bytes] of base.files) {
      if (!options.full && !editable(path)) copy.set(path, bytes);
      modes.set(path, base.modes.get(path));
    }
  }
  for (const [path, mode] of overrides) {
    if (options.full || editable(path)) modes.set(path, mode);
  }
  return snapshot(copy, objects, modes);
}

export async function workingTreeId(repo, files) {
  return writeWorking(normalizeRepo(repo), files, new Map(), repo?.head, {});
}

// The signer sees precisely the unsigned Git commit contents, including the
// final LF, without the loose-object prefix. Never let it mutate the payload.
// Fold every continuation line (even a blank one) as Git's gpgsig header.
async function signedCommit(lines, sign) {
  const payload = utf8.encode(lines.join("\n"));
  if (sign === undefined) return payload;
  if (typeof sign !== "function") throw Error("Expected a Git signing callback.");
  const result = await sign(payload.slice());
  if (typeof result !== "string" || result.length > 65536)
    throw Error("Invalid Git signature.");
  const signature = result.replace(/\r\n/g, "\n").replace(/\n$/, "");
  const armor = /^-----BEGIN (PGP SIGNATURE|SSH SIGNATURE|SIGNED MESSAGE)-----\n([\x20-\x7e\n]+)\n-----END \1-----$/.exec(signature);
  if (!armor || !armor[2].trim() || /-----(?:BEGIN|END) /.test(armor[2]))
    throw Error("Invalid Git signature.");
  lines.splice(lines.indexOf(""), 0, "gpgsig " + signature.replaceAll("\n", "\n "));
  return utf8.encode(lines.join("\n"));
}

export async function commit(
  files,
  previous,
  message,
  author = "PsiDE User",
  epoch = Math.floor(Date.now() / 1000),
  options = {},
) {
  if (!files.size && !options.allowEmpty) throw Error("There are no files to commit.");
  if (typeof message !== "string" || !message.trim() || message.includes("\0"))
    throw Error("Enter a commit message.");
  if (
    typeof author !== "string" ||
    !author.trim() ||
    /[\0-\x1f\x7f]/.test(author) ||
    !/^[^<>]+(?: <[^<>\s]+@[^<>\s]+>)?$/.test(author.trim())
  )
    throw Error("Use a name or Name <email> for the commit author.");
  if (!Number.isSafeInteger(epoch) || epoch < 0) throw Error("Invalid commit time.");
  message = message.trim().replace(/\r\n?/g, "\n");
  author = author.trim();
  const identity = author.includes("<") ? author : author + " <pside@localhost>";
  const committerLine = identity + " " + epoch + " +0000";
  const authorLine = options.authorLine ?? committerLine;
  checkIdentity(authorLine);
  const repo = normalizeRepo(previous) ?? {
    objects: new Map(),
    commits: new Map(),
    anchors: new Set(),
    branch: "main",
    branches: new Map(),
  };
  const requested = options.parents ?? (previous ? [repo.head] : []);
  if (!Array.isArray(requested) || new Set(requested).size !== requested.length)
    throw Error("Invalid Git parents.");
  const parents = requested.map(validOid);
  for (const oid of parents) revision(repo, oid);
  const tree = await writeWorking(repo, files, repo.objects, parents[0], options);
  for (const oid of parents) await verifyCommit(repo, oid);
  if (parents.length && !options.allowEmpty && repo.commits.get(parents[0]).tree === tree)
    throw Error("No changes to commit.");
  const lines = [
    "tree " + tree,
    ...parents.map((id) => "parent " + id),
    "author " + authorLine,
    "committer " + committerLine,
    "",
    message,
    "",
  ];
  const bytes = await signedCommit(lines, options.sign);
  const head = hex(await put(repo.objects, "commit", bytes));
  const entry = {
    oid: head,
    tree,
    parents,
    message,
    epoch,
    author: options.authorLine ? authorLine.replace(/ [0-9]+ [+-][0-9]{4}$/, "") : author,
    authorLine,
    committerLine,
  };
  repo.commits.set(head, entry);
  repo.anchors.delete(head);
  repo.branches.set(repo.branch, head);
  return select(repo, repo.branch);
}

// A full v2 Git bundle. Follow every local ref to its roots, verifying the
// entire reachable graph. Unreferenced objects and remote-only tips stay local.
export async function bundle(previous) {
  const repo = normalizeRepo(previous);
  const refs = ["# v2 git bundle"];
  const seen = new Map();
  async function visit(oid, kind) {
    if (seen.has(oid)) {
      if (seen.get(oid).kind !== kind) throw Error("Conflicting Git object types.");
      return;
    }
    if (kind === "commit" && repo.shallow?.has(oid))
      throw Error("Fetch complete history before exporting a Git bundle.");
    if (kind === "commit" && repo.anchors.has(oid))
      throw Error(
        "Cannot export a complete Git bundle. The original commit bytes for " +
          oid +
          " are missing from the imported history.",
      );
    const bytes = await get(repo, oid, kind);
    seen.set(oid, { kind, bytes });
    if (kind === "commit") {
      const { tree, parents } = commitRefs(bytes);
      await visit(tree, "tree");
      for (const parent of parents) await visit(parent, "commit");
    } else if (kind === "tree") {
      for (const entry of entries(bytes)) await visit(entry.oid, entry.kind);
    }
  }
  const names = [...repo.branches.keys()].filter((n) => n !== repo.branch).sort();
  for (const name of [repo.branch, ...names]) {
    const tip = repo.branches.get(name);
    await visit(tip, "commit");
    refs.push(tip + " refs/heads/" + name);
  }
  refs.push(repo.head + " HEAD", "", "");
  const records = [utf8.encode("PACK"), u32(2), u32(seen.size)];
  for (const id of [...seen.keys()].sort()) {
    const { kind, bytes } = seen.get(id);
    records.push(packHeader(kind, bytes.length), zlib(bytes));
  }
  const pack = concat(records);
  return concat([utf8.encode(refs.join("\n")), pack, await digest(pack)]);
}
