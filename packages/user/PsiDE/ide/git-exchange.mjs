// Git app remote. Only the requested tip and its reachable objects cross the
// broker. No editor settings, other checkouts, credentials or Git config.
import {
  branchName,
  commitRefs,
  entries,
  get,
  gitObjectId,
  importGit,
  pointBranch,
} from "./git.mjs";
const text = new TextDecoder();
export function base64(bytes) {
  let s = "";
  for (let i = 0; i < bytes.length; i += 8192)
    s += String.fromCharCode(...bytes.subarray(i, i + 8192));
  return btoa(s);
}
export const unbase64 = (s) =>
  Uint8Array.from(atob(s), (ch) => ch.charCodeAt(0));
function children(kind, bytes) {
  if (kind === "blob") return [];
  if (kind === "commit") {
    const { parents, tree } = commitRefs(bytes);
    return [[tree, "tree"], ...parents.map((id) => [id, "commit"])];
  }
  if (kind !== "tree") throw Error("Unsupported Git object.");
  return Array.from(entries(bytes), (entry) => [entry.oid, entry.kind]);
}
function proof(repo, expected) {
  if (!expected || repo.head === expected) return [];
  const seen = new Map([[repo.head, null]]),
    queue = [repo.head];
  for (let i = 0; i < queue.length; i++) {
    const oid = queue[i];
    for (const parent of repo.commits.get(oid)?.parents || []) {
      if (seen.has(parent)) continue;
      seen.set(parent, oid);
      if (parent === expected) {
        const path = [];
        for (let node = parent; node !== repo.head; node = seen.get(node))
          path.push(node);
        return path.reverse();
      }
      queue.push(parent);
    }
  }
  throw Error(
    "The Git branch has diverged. Fetch and merge or push a new branch.",
  );
}
const chunk = 192 * 1024;
export async function pushGit(call, name, repo, onProgress = () => {}) {
  if (!repo?.head) throw Error("Commit your work first.");
  const branch = branchName(repo.branch);
  const state = await call({ op: "refs", name });
  if (!state.write) throw Error("Ask for write access in Git.");
  const expected = Object.hasOwn(state.refs, branch)
    ? state.refs[branch]
    : null;
  const path = proof(repo, expected);
  const stack = [[repo.head, "commit", false]],
    seen = new Set();
  let added = 0;
  while (stack.length) {
    const [oid, kind, ready] = stack.pop();
    if (seen.has(oid)) continue;
    if (!ready && (await call({ op: "has", name, oid }))) {
      seen.add(oid);
      continue;
    }
    const bytes = await get(repo, oid, kind);
    if (!ready && kind !== "blob") {
      stack.push([oid, kind, true], ...children(kind, bytes));
      continue;
    }
    if (bytes.length > 8 * 1024 * 1024)
      throw Error("Git app objects are limited to 8 MiB each.");
    for (
      let offset = 0;
      offset === 0 || offset < bytes.length;
      offset += chunk
    ) {
      const last = offset + chunk >= bytes.length;
      const reply = await call({
        op: "put",
        name,
        kind,
        oid,
        offset,
        last,
        data: base64(bytes.subarray(offset, offset + chunk)),
      });
      if (last && reply.oid !== oid)
        throw Error("Git did not confirm this object.");
    }
    seen.add(oid);
    onProgress(++added);
  }
  return call({ op: "advance", name, branch, expected, path, oid: repo.head });
}
function metadata(oid, bytes) {
  const info = commitRefs(bytes);
  const epoch = Number(info.authorLine.match(/ (\d+) [+-]\d{4}$/)?.[1]);
  return {
    oid,
    ...info,
    epoch,
    author: info.authorLine.replace(/ \d+ [+-]\d{4}$/, ""),
    message: text.decode(bytes).split("\n\n").slice(1).join("\n\n").trimEnd(),
  };
}
export async function readObject(call, name, oid) {
  let bytes,
    offset = 0,
    kind;
  do {
    const row = await call({ op: "get", name, oid, offset });
    const part = unbase64(row.data);
    if (!bytes) {
      if (
        !Number.isSafeInteger(row.size) ||
        row.size < 0 ||
        row.size > 8 * 1024 * 1024
      )
        throw Error("Invalid Git object size.");
      bytes = new Uint8Array(row.size);
      kind = row.kind;
    }
    if (
      bytes.length !== row.size ||
      row.kind !== kind ||
      (!part.length && bytes.length)
    )
      throw Error("Inconsistent Git object.");
    bytes.set(part, offset);
    offset += part.length;
  } while (offset < bytes.length);
  if ((await gitObjectId(kind, bytes)) !== oid)
    throw Error("Git object verification failed.");
  return { kind, bytes };
}
export async function fetchGit(
  call,
  name,
  branch,
  local = null,
  onProgress = () => {},
) {
  branchName(branch);
  const state = await call({ op: "refs", name });
  if (!Object.hasOwn(state.refs, branch))
    throw Error("Choose an existing Git branch.");
  const head = state.refs[branch],
    queue = [[head, "commit"]];
  const commits = new Map(),
    objects = new Map();
  let total = 0;
  while (queue.length) {
    const [oid, kind] = queue.pop();
    if (objects.has(oid)) continue;
    const obj = local?.objects.has(oid)
      ? { kind, bytes: await get(local, oid, kind) }
      : await readObject(call, name, oid);
    if (kind !== obj.kind) throw Error("Unexpected Git object type.");
    total += obj.bytes.length;
    if (total > 96 * 1024 * 1024 || objects.size >= 30000)
      throw Error("The import exceeds the local workspace budget.");
    objects.set(oid, obj);
    if (kind === "commit") commits.set(oid, metadata(oid, obj.bytes));
    queue.push(...children(kind, obj.bytes));
    onProgress(objects.size);
  }
  const merged = await importGit(local, { branch, head, objects, commits });
  if (!local) return merged;
  // A fetch never moves the checked out branch or overwrites another local ref.
  const tracking = branchName("git/" + encodeURIComponent(name) + "/" + branch);
  if (local.branch === tracking)
    throw Error("Switch off the tracking branch before fetching.");
  if (local.branches.has(tracking) && local.branches.get(tracking) !== head) {
    const prior = local.branches.get(tracking);
    if (!commits.has(prior))
      throw Error("The tracking branch has local changes.");
  }
  return pointBranch(merged, tracking, head);
}
