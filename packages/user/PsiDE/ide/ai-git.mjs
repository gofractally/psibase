// A draft has a private copy of the browser's local Git refs. This module has
// no transport, credential store, native command runner or persistence hooks.
import {
  checkout,
  commit,
  createBranch,
  switchBranch,
  branchName,
  normalizeRepo,
  ancestors,
} from "./git.mjs";
import { diffText } from "./git-diff.mjs";
import { sensitiveInput } from "./ai-checkout.mjs";
import { byteCount, safePath } from "./files.mjs";

const equal = (a, b) =>
  a === b ||
  (!!a && !!b && a.length === b.length && a.every((v, i) => v === b[i]));
export function diffPaths(before, after) {
  return [...new Set([...before.keys(), ...after.keys()])]
    .filter((p) => !equal(before.get(p), after.get(p)))
    .sort();
}
const offset = (n) => (Number.isSafeInteger(n) && n > 0 ? n : 0);
const redact = (text, limit = 300) =>
  typeof text !== "string" || sensitiveInput("", text)
    ? "[withheld]"
    : text
        .replace(/[\x00-\x1f\x7f-\x9f\u202a-\u202e\u2066-\u2069]/gu, " ")
        .slice(0, limit);
const header = (c) => ({
  oid: c.oid,
  parents: c.parents,
  author: redact(c.author?.split(" <")[0], 100),
  epoch: c.epoch,
  message: redact(c.message),
});
const displayName = (s) => (sensitiveInput(s) ? "[withheld]" : redact(s, 255));
const exposed = (path) => !sensitiveInput(path);
const safeName = (name) => {
  if (
    typeof name !== "string" ||
    name.length > 200 ||
    !exposed(name) ||
    !/^([A-Za-z0-9_-][A-Za-z0-9_.-]*)(\/[A-Za-z0-9_-][A-Za-z0-9_.-]*)*$/.test(
      name,
    ) ||
    name === "HEAD"
  )
    throw Error("Use a simple local branch name without secrets.");
  return branchName(name);
};

export const gitReads = [
  "git status",
  "git diff",
  "git log",
  "git show",
  "git branches",
];
export const gitWrites = ["git branch", "git switch", "git commit"];
export function gitAction(tool) {
  if (!tool || typeof tool.tool !== "string") return;
  const name = tool.tool.replace(/^git-/, "git ");
  if (["status", "diff"].includes(name)) return "git " + name;
  if (name === "git branch" && !tool.name && !tool.branch)
    return "git branches";
  if (gitReads.includes(name) || gitWrites.includes(name)) return name;
}

// Explicitly leave all remote metadata, credentials and upstream associations
// on the original workspace. A reviewed copy is an independent local repo.
function localRepo(original) {
  if (!original) return null;
  const { branch, branches, head, tree, objects, history, commits, anchors, shallow } =
    normalizeRepo(original);
  return { branch, branches, head, tree, objects, history, commits, anchors, shallow };
}
function requireSafeSource(files) {
  for (const [path, bytes] of files)
    if (sensitiveInput(path, new TextDecoder().decode(bytes)))
      throw Error("Choose a source snapshot without sensitive inputs.");
}

// The editor can keep this object for later turns. Only small sanitized
// results cross the model boundary. In particular never serialize the index.
export function agentGit(source, original, readText) {
  let repo = localRepo(original),
    branch = repo?.branch || "main",
    baseline,
    touched = false;
  const seed = new Map(source),
    edited = new Set();
  const session = () => ({
    branch: displayName(branch),
    head: repo?.head ?? null,
  });
  const snapshot = async (id) => {
    if (!id) return new Map();
    return checkout(repo, id);
  };
  const before = () => (baseline ??= snapshot(original?.head));
  const tracked = async () =>
    repo?.head === original?.head ? before() : snapshot(repo?.head);
  const protectedPaths = async () =>
    original ? new Set(diffPaths(await before(), seed)) : new Set();

  function resolve(ref = "HEAD") {
    if (typeof ref !== "string" || !ref || ref.length > 512 || !repo)
      throw Error("Choose an existing local branch or commit.");
    if (ref === "HEAD") return repo.head;
    if (repo.branches.has(ref)) return repo.branches.get(ref);
    if (!/^[0-9a-f]{7,40}$/.test(ref))
      throw Error("Use HEAD, a local branch, or an unambiguous commit ID.");
    const ids = new Set();
    // Don't expose dangling objects or unrelated remote-only history.
    const remaining = [...repo.branches.values()],
      seen = new Set();
    while (remaining.length && ids.size < 2) {
      const id = remaining.pop();
      if (seen.has(id)) continue;
      seen.add(id);
      if (id.startsWith(ref)) ids.add(id);
      if (!repo.shallow?.has(id)) for (const parent of repo.commits.get(id).parents) remaining.push(parent);
    }
    if (ids.size !== 1) throw Error("Unknown or ambiguous local revision.");
    return [...ids][0];
  }
  function content(tree, path) {
    if (!tree.has(path)) return undefined;
    if (!exposed(path) || tree.get(path).length > 1024 * 1024) return null;
    const text = readText(tree, path);
    return typeof text === "string" && !sensitiveInput(path, text)
      ? text
      : null;
  }
  function changeRows(left, right, locked) {
    return diffPaths(left, right)
      .filter(exposed)
      .map((path) => ({
        path,
        status: !left.has(path)
          ? "added"
          : !right.has(path)
            ? "deleted"
            : "modified",
        ...(locked
          ? {
              owner:
                edited.has(path) && !locked.has(path) ? "agent" : "existing",
            }
          : {}),
      }));
  }
  async function read(tree, a) {
    const name = gitAction(a),
      start = offset(a.offset);
    if (!gitReads.includes(name) || (a.scope && a.scope !== "project"))
      throw Error("Choose a read-only local Git tool for this project.");
    if (name === "git branches") {
      const list = [...(repo?.branches || [])];
      return {
        ...session(),
        total: list.length,
        branches: list
          .slice(start, start + 60)
          .map(([name, head]) => ({ name: displayName(name), head })),
      };
    }
    if (name === "git log") {
      if (!repo) return [];
      const log = [...ancestors(repo, resolve(a.ref))];
      return log
        .slice(start, start + 20)
        .map((id) => repo.shallow?.has(id)
          ? { ...header(repo.commits.get(id)), shallow: true }
          : header(repo.commits.get(id)));
    }
    if (name === "git show") {
      const id = resolve(a.ref),
        entry = repo.commits.get(id);
      if (a.path === undefined) {
        if (repo.shallow?.has(id)) return { ...header(entry), shallow: true,
          changes: null, reason: "Parent history was not cloned." };
        const prior = await snapshot(entry.parents[0]),
          files = await snapshot(id);
        return {
          ...header(entry),
          changes: changeRows(prior, files).slice(start, start + 60),
        };
      }
      const path = safePath(a.path),
        text = content(await snapshot(id), path);
      if (text === undefined) throw Error("No such path in that revision.");
      return text === null
        ? { readable: false }
        : {
            oid: id,
            path,
            length: text.length,
            offset: start,
            text: text.slice(start, start + 9000),
          };
    }
    const status = name === "git status";
    const left =
      !status && a.from !== undefined
        ? await snapshot(resolve(a.from))
        : await tracked();
    const right =
      !status && a.to !== undefined ? await snapshot(resolve(a.to)) : tree;
    const changes = changeRows(
      left,
      right,
      status ? await protectedPaths() : null,
    );
    if (status || a.path === undefined)
      return {
        ...session(),
        total: changes.length,
        changes: changes.slice(start, start + 80),
      };
    const path = safePath(a.path);
    if (!exposed(path)) return { readable: false };
    if (equal(left.get(path), right.get(path))) return { path, patch: "" };
    const old = content(left, path),
      next = content(right, path);
    if (old === null || next === null) return { path, readable: false };
    return diffText(path, old, next, start);
  }

  async function write(tree, a, signal) {
    const name = gitAction(a);
    if (!gitWrites.includes(name) || (a.scope && a.scope !== "project"))
      throw Error("Only the project draft accepts Git changes.");
    signal?.throwIfAborted();
    let next = repo,
      files = tree,
      action,
      extra = {},
      nextBranch = branch;
    // A project without Git gets a private import commit only when the user
    // reviews and opens a Git-enabled draft. It never touches the source.
    if (!next && seed.size && name !== "git switch") {
      requireSafeSource(seed);
      next = await commit(
        seed,
        null,
        "Import original project snapshot",
        "PsiDE Import",
      );
    }
    if (name === "git commit") {
      if (
        typeof a.message !== "string" ||
        !a.message.trim() ||
        a.message.length > 1000 ||
        sensitiveInput("", a.message) ||
        /[\x00-\x08\x0b-\x1f\x7f\u202a-\u202e\u2066-\u2069]/u.test(a.message)
      )
        throw Error("Supply a short commit message without credentials.");
      const head = next ? await checkout(next) : new Map();
      const protectedSet = await protectedPaths();
      const changes = diffPaths(head, tree);
      const eligible = changes.filter(
        (p) => edited.has(p) && !protectedSet.has(p) && exposed(p),
      );
      const paths = a.paths === undefined ? eligible : a.paths;
      if (
        !Array.isArray(paths) ||
        !paths.length ||
        paths.length > eligible.length ||
        new Set(paths).size !== paths.length ||
        paths.some((p) => !eligible.includes(p))
      )
        throw Error(
          "Commit only changed files written by the agent. Existing user edits stay uncommitted.",
        );
      for (const path of paths) {
        const bytes = tree.get(path);
        if (!bytes || sensitiveInput(path, new TextDecoder().decode(bytes)))
          throw Error("Cannot commit protected input.");
        head.set(path, bytes);
      }
      next = await commit(head, next, a.message, "PsiDE Assistant");
      if (!repo && !seed.size && branch !== "main")
        next = normalizeRepo({
          ...next,
          branch,
          branches: new Map([[branch, next.head]]),
        });
      extra = {
        message: a.message.trim(),
        files: paths.length,
        uncommitted: changes.filter((p) => !paths.includes(p)).length,
      };
      action = "Committed in draft";
    } else {
      const requested = safeName(a.name ?? a.branch);
      if (name === "git switch" && !next)
        throw Error("Create a local branch and commit first.");
      const target =
        name === "git switch"
          ? next.branches.get(requested)
          : a.ref !== undefined
            ? resolve(a.ref)
            : next?.head;
      if (next && !target) throw Error("Unknown local branch.");
      if (!next && requested === branch)
        throw Error("Branch already selected.");
      if (next && target !== next.head) {
        if (diffPaths(await checkout(next), tree).length)
          throw Error(
            "Uncommitted edits prevent switching trees. Keep user changes intact.",
          );
        files = await checkout(next, target);
        if (
          !files.has("pside.json") ||
          files.size > 4096 ||
          byteCount(files) > 32 * 1024 * 1024
        )
          throw Error("Choose a supported PsiDE project revision.");
        requireSafeSource(files);
      }
      if (next)
        next =
          name === "git branch"
            ? createBranch(next, requested, target)
            : switchBranch(next, requested);
      nextBranch = requested;
      action =
        name === "git branch"
          ? "Created draft branch"
          : "Switched draft branch";
    }
    signal?.throwIfAborted();
    if (files !== tree) edited.clear();
    repo = next;
    branch = nextBranch;
    touched = true;
    return { tree: new Map(files), result: { action, ...session(), ...extra } };
  }
  return {
    read,
    write,
    session,
    record(before, after) {
      for (const path of diffPaths(before, after)) edited.add(path);
    },
    get changed() {
      return touched;
    },
    get repo() {
      return repo;
    },
  };
}
