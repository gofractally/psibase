// Full reachable Git graph for a single selected ref. Only ordinary files,
// executable files and directories are supported. A remote commit for which
// GitHub omitted original header bytes is an anchor, never a synthetic commit.
import {
  gitObjectId,
  commitRefs,
  encodeTree,
  entries,
  gitPath,
} from "./git.mjs";
import {
  githubClient,
  githubLimits,
  browseName,
  githubOid as oid,
  readBlob,
  asBase64,
  preserved,
  validateFiles,
} from "./github.mjs";

const MiB = 1024 * 1024;
const MAX = { commits: 512, objects: 12000, bytes: 96 * MiB, requests: 4500 };
const limitError =
  "This Git history exceeds the browser transfer limit. No partial history was installed.";
const invalid = "GitHub returned inconsistent Git objects.";
const conflict = "The GitHub branch changed. Fetch it again before pushing.";
const utf8 = new TextEncoder();
const decode = (bytes) =>
  new TextDecoder("utf-8", { fatal: true, ignoreBOM: true }).decode(bytes);
const check = (condition, message = invalid) => {
  if (!condition) throw Error(message);
};
const sameRefs = (a, b) =>
  a.tree === b.tree &&
  a.parents.length === b.parents.length &&
  a.parents.every((p, i) => p === b.parents[i]);

async function exchange(options, write, run) {
  const stop = new AbortController();
  const signal = options.signal
    ? AbortSignal.any([options.signal, stop.signal])
    : stop.signal;
  const send = githubClient({ ...options, signal }, write);
  let requests = 0;
  const call = async (...args) => {
    signal.throwIfAborted();
    check(++requests <= MAX.requests, limitError);
    const response = await send(...args);
    signal.throwIfAborted();
    return response;
  };
  const probe = (path, max) => call(path, "GET", undefined, max, 0, true);
  try {
    const result = await run({
      call,
      probe,
      signal,
      progress: options.progress,
    });
    return { ...result, requests };
  } finally {
    stop.abort();
  }
}

function refPath(branch) {
  return (
    "heads/" + browseName(branch).split("/").map(encodeURIComponent).join("/")
  );
}
async function readRef(tx, branch, optional = false) {
  const path = "/git/ref/" + refPath(branch);
  const result = optional ? await tx.probe(path) : await tx.call(path);
  if (result === null) return null;
  check(
    result.ref === "refs/heads/" + branch && result.object?.type === "commit",
    invalid,
  );
  return oid(result.object.sha);
}

function remoteRefs(row, id) {
  check(
    row?.sha === id &&
      Array.isArray(row.parents) &&
      row.parents.length <= MAX.commits,
  );
  const parents = row.parents.map((p) => oid(p?.sha));
  check(!parents.includes(id) && new Set(parents).size === parents.length);
  return { tree: oid(row.tree?.sha), parents };
}

function utcIdentity(who) {
  check(
    typeof who?.name === "string" &&
      typeof who.email === "string" &&
      typeof who.date === "string" &&
      !/[<>\x00-\x1f\x7f]/.test(who.name + who.email),
  );
  const epoch = Date.parse(who.date) / 1000;
  check(Number.isSafeInteger(epoch) && epoch >= 0);
  return who.name + " <" + who.email + "> " + epoch + " +0000";
}
function identity(line) {
  const m = /^([^<>]*) <([^<>]*)> (\d+) ([+-])(\d\d)(\d\d)$/.exec(line);
  check(
    m && Number(m[5]) <= 23 && Number(m[6]) < 60,
    "Unsupported Git identity.",
  );
  const epoch = Number(m[3]);
  check(
    Number.isSafeInteger(epoch) && epoch < 253402300800,
    "Unsupported Git date.",
  );
  const shift = (Number(m[5]) * 60 + Number(m[6])) * (m[4] === "-" ? -1 : 1);
  const stamp = new Date((epoch + shift * 60) * 1000).toISOString();
  const date = stamp.replace(
    ".000Z",
    shift === 0 ? "Z" : m[4] + m[5] + ":" + m[6],
  );
  return { name: m[1], email: m[2], date };
}

// GitHub may normalize a date to UTC and lose the original Git offset. Use
// exactly one representation, then compare its ordinary Git object identity.
// No search for omitted offsets, encodings or newline variants.
function commitBytes(row, refs) {
  const { payload, signature } = row.verification || {};
  if (typeof payload === "string" && payload.length) {
    const at = payload.indexOf("\n\n");
    check(at > 0);
    if (!signature) return utf8.encode(payload);
    check(typeof signature === "string");
    const block =
      "\ngpgsig " + signature.replace(/\n$/, "").replaceAll("\n", "\n ");
    return utf8.encode(payload.slice(0, at) + block + payload.slice(at));
  }
  const message = row.message.endsWith("\n") ? row.message : row.message + "\n";
  return utf8.encode(
    [
      "tree " + refs.tree,
      ...refs.parents.map((p) => "parent " + p),
      "author " + utcIdentity(row.author),
      "committer " + utcIdentity(row.committer),
      "",
      message,
    ].join("\n"),
  );
}

function record(id, refs, message) {
  const line = refs.authorLine;
  const author = identity(line).name;
  return {
    oid: id,
    tree: refs.tree,
    parents: refs.parents,
    author,
    authorLine: line,
    epoch: Number(line.split(" ").at(-2)),
    message: message.replace(/\n$/, ""),
  };
}
function decodedCommit(id, raw) {
  const refs = commitRefs(raw),
    text = decode(raw);
  return record(id, refs, text.slice(text.indexOf("\n\n") + 2));
}

async function downloadCommit(tx, id) {
  const row = await tx.call("/git/commits/" + id);
  const refs = remoteRefs(row, id);
  check(typeof row.message === "string");
  const raw = commitBytes(row, refs);
  if ((await gitObjectId("commit", raw)) === id) {
    const meta = decodedCommit(id, raw);
    check(sameRefs(meta, refs));
    return { meta, raw };
  }
  // The original id comes from a GET of that immutable object. The edge list
  // remains usable, but export or replication cannot manufacture its bytes.
  return {
    meta: record(
      id,
      { ...refs, authorLine: utcIdentity(row.author) },
      row.message,
    ),
  };
}

async function downloadTree(tx, id, rememberSize) {
  const row = await tx.call("/git/trees/" + id, "GET", undefined, 4 * MiB);
  check(
    row.sha === id && row.truncated === false && Array.isArray(row.tree),
    "GitHub returned a truncated or invalid tree.",
  );
  check(row.tree.length <= githubLimits.entries, limitError);
  const items = row.tree.map((item) => {
    const { path, mode, type, sha, size } = item || {};
    check(
      (type === "blob" && ["100644", "100755"].includes(mode)) ||
        (type === "tree" && mode === "040000"),
      "Symlinks, submodules and special Git modes are unsupported.",
    );
    if (type === "blob") rememberSize(oid(sha), size);
    return { mode, oid: oid(sha), name: path };
  });
  const bytes = encodeTree(items);
  check(
    (await gitObjectId("tree", bytes)) === id,
    "GitHub tree failed its Git identity check.",
  );
  return bytes;
}

// Read shared ancestors, shared subtrees and duplicate blobs once. Queue
// children only after validating the object that references them.
async function walk(ids, limit, visit) {
  const seen = new Set(ids);
  const queue = [...seen];
  for (let start = 0; start < queue.length; ) {
    check(seen.size <= limit, limitError);
    const batch = queue.slice(start, start + 4);
    start += batch.length;
    const children = await Promise.all(batch.map(visit));
    for (const list of children)
      for (const child of list || [])
        if (!seen.has(child)) {
          check(seen.size < limit, limitError);
          seen.add(child);
          queue.push(child);
        }
  }
}

function ordered(commits, head) {
  const order = [],
    done = new Set(),
    active = new Set();
  function visit(id) {
    if (done.has(id)) return;
    const meta = commits.get(id);
    check(meta && !active.has(id), "Git history is incomplete or cyclic.");
    active.add(id);
    for (const p of meta.parents) visit(p);
    done.add(id);
    active.delete(id);
    order.push(id);
  }
  visit(head);
  return order;
}

function snapshot(root, trees, sizes) {
  const rows = new Map();
  let count = 0,
    total = 0;
  function expand(tree, parent) {
    for (const entry of trees.get(tree)) {
      check(++count <= githubLimits.entries, limitError);
      const path = gitPath(parent + entry.name);
      preserved(path);
      if (entry.kind === "tree") expand(entry.oid, path + "/");
      else {
        const size = sizes.get(entry.oid);
        check(
          Number.isSafeInteger(size) && (total += size) <= githubLimits.total,
          limitError,
        );
        rows.set(path, { size, sha: entry.oid });
      }
    }
  }
  expand(root, "");
  validateFiles(rows);
}

async function graph(tx, local, head, pushing) {
  const objects = new Map(),
    commits = new Map(),
    anchors = new Set(),
    trees = new Map(),
    sizes = new Map();
  let bytes = 0,
    unpacked = 0;
  const save = (id, kind, data) => {
    check(
      !objects.has(id) &&
        objects.size < MAX.objects &&
        (bytes += data.length) <= MAX.bytes,
      limitError,
    );
    objects.set(id, { kind, bytes: data });
  };
  const cache = async (id, kind) => {
    tx.signal.throwIfAborted();
    const obj = local?.objects?.get(id);
    if (!obj) return null;
    check(
      obj.kind === kind &&
        obj.bytes instanceof Uint8Array &&
        obj.bytes.length <= githubLimits.each,
      "Invalid local Git object.",
    );
    const raw = new Uint8Array(obj.bytes);
    check((await gitObjectId(kind, raw)) === id, "Corrupt local Git object.");
    return raw;
  };
  const rememberSize = (id, size) => {
    check(
      Number.isSafeInteger(size) && size >= 0 && size <= githubLimits.each,
      limitError,
    );
    if (sizes.has(id)) check(sizes.get(id) === size);
    else {
      check(
        sizes.size < MAX.objects && (unpacked += size) <= MAX.bytes,
        limitError,
      );
      sizes.set(id, size);
    }
  };
  await walk([head], MAX.commits, async (id) => {
    const cached = await cache(id, "commit");
    const prior = local?.commits?.get(id);
    let raw = cached,
      meta;
    if (raw) meta = decodedCommit(id, raw);
    else {
      if (pushing)
        check(
          prior && local?.anchors?.has(id),
          "The local Git commit is missing.",
        );
      try {
        ({ meta, raw } = await downloadCommit(tx, id));
      } catch (e) {
        tx.signal.throwIfAborted();
        if (pushing)
          throw Error(
            "A GitHub history anchor is missing or unverifiable on this destination. No ref was changed.",
          );
        throw e;
      }
    }
    if (prior)
      check(
        sameRefs(meta, prior),
        "Local history metadata disagrees with its Git commit.",
      );
    if (raw) save(id, "commit", raw);
    else anchors.add(id);
    commits.set(id, meta);
    tx.progress?.("Checked " + commits.size + " Git commits");
    return meta.parents;
  });
  const order = ordered(commits, head);
  const roots = new Set(order.map((id) => commits.get(id).tree));
  await walk(roots, MAX.objects, async (id) => {
    let raw = await cache(id, "tree");
    if (!raw) {
      check(!pushing, "Missing local Git tree.");
      raw = await downloadTree(tx, id, rememberSize);
    }
    save(id, "tree", raw);
    const children = [],
      items = [];
    for (const item of entries(raw)) {
      check(items.length < githubLimits.entries, limitError);
      items.push(item);
      if (item.kind === "tree") children.push(item.oid);
      else if (!sizes.has(item.oid))
        rememberSize(item.oid, local?.objects?.get(item.oid)?.bytes?.length);
    }
    trees.set(id, items);
    return children;
  });
  for (const root of roots) snapshot(root, trees, sizes);
  check(
    objects.size + sizes.size <= MAX.objects && bytes + unpacked <= MAX.bytes,
    limitError,
  );
  let fetched = 0;
  await walk(sizes.keys(), MAX.objects, async (id) => {
    const size = sizes.get(id);
    let raw = await cache(id, "blob");
    if (!raw) {
      check(!pushing, "Missing local Git blob.");
      raw = await readBlob(tx.call, { sha: id, size });
    }
    check(raw.length === size);
    save(id, "blob", raw);
    tx.progress?.("Checked " + ++fetched + " of " + sizes.size + " Git blobs");
  });
  tx.signal.throwIfAborted();
  return { objects, commits, anchors, trees, order, bytes };
}

export async function fetchHistory(options) {
  const { repo, head: selected, local } = options;
  if (selected !== undefined && selected !== null) oid(selected);
  return exchange(options, false, async (tx) => {
    const branch = browseName(
      options.branch || (await tx.call("")).default_branch,
    );
    const head = selected ?? (await readRef(tx, branch));
    const { objects, commits, anchors, bytes } = await graph(
      tx,
      local,
      head,
      false,
    );
    return {
      repo,
      branch,
      head,
      objects,
      commits,
      anchors,
      anchorCount: anchors.size,
      commitCount: commits.size,
      objectCount: objects.size,
      bytes,
    };
  });
}

// Only reconstruct the GitHub request from the verified commit bytes. Local
// labels and the active editor are never material for an outgoing commit.
function commitBody(bytes) {
  const raw = decode(bytes),
    refs = commitRefs(bytes);
  const at = raw.indexOf("\n\n");
  const extra = raw
    .slice(0, at)
    .split("\n")
    .slice(3 + refs.parents.length);
  const body = {
    tree: refs.tree,
    parents: refs.parents,
    author: identity(refs.authorLine),
    committer: identity(refs.committerLine),
    message: raw.slice(at + 2),
  };
  if (extra.length) {
    check(
      extra[0].startsWith("gpgsig ") &&
        extra.slice(1).every((l) => l.startsWith(" ")),
      "This Git commit uses headers that GitHub cannot reproduce.",
    );
    body.signature =
      [extra[0].slice(7), ...extra.slice(1).map((l) => l.slice(1))].join("\n") +
      "\n";
  }
  return body;
}
const secretFile =
  /(?:^|\/)(?:\.env(?:$|\.)|\.npmrc$|\.netrc$|credentials(?:\.|$)|id_(?:rsa|ed25519|ecdsa)(?:\.|$))|\.(?:pem|p12|key|pfx)$/i;
const secretData =
  /-----BEGIN [\w ]*PRIVATE KEY-----|github_pat_[a-z0-9_]{12,}|\b(?:gh[pousr]_[a-z0-9_]{20,}|sk-[a-z0-9_-]{20,}|(?:AKIA|ASIA)[a-z0-9]{16}|Bearer\s+[a-z0-9._+/-]{16,})|(?:access[_-]?token|api[_-]?key|private[_-]?key|password|client[_-]?secret)["']?\s*[:=]\s*["'][^"'\n]{8,}/i;
function assertClean(bytes, token) {
  const text = new TextDecoder().decode(bytes);
  check(
    (!token || !text.includes(token)) && !secretData.test(text),
    "Possible credentials in unpublished Git history. Review all outgoing commits, including deleted files.",
  );
}

// The destination's existing history and all its files are already present.
// Probe other commits by immutable id so shared side branches stay shared.
async function plan(tx, g, previous, token) {
  const known = new Set(),
    seen = new Set(),
    queue = [];
  function visit(id, publish) {
    if (seen.has(id)) return;
    seen.add(id);
    const item = g.objects.get(id);
    if (g.commits.has(id)) {
      const { parents, tree } = g.commits.get(id);
      parents.forEach((p) => visit(p, publish));
      visit(tree, publish);
    } else if (item.kind === "tree") {
      for (const child of g.trees.get(id)) {
        if (publish)
          check(
            !secretFile.test(child.name),
            "Remove possible key or credential files from unpublished history.",
          );
        visit(child.oid, publish);
      }
    }
    if (!publish) {
      known.add(id);
      return;
    }
    check(item, "A remote GitHub anchor cannot be recreated.");
    assertClean(item.bytes, token);
    const body = item.kind === "commit" ? commitBody(item.bytes) : null;
    queue.push({ id, ...item, body });
  }
  if (previous) visit(previous, false);
  for (const id of g.anchors) visit(id, false); // downloadCommit just rechecked these at this destination.
  for (const id of [...g.order].reverse()) {
    if (known.has(id)) continue;
    const remote = await tx.probe("/git/commits/" + id);
    if (remote) {
      check(sameRefs(remoteRefs(remote, id), g.commits.get(id)));
      visit(id, false);
    }
  }
  for (const id of g.order) visit(id, true);
  return queue;
}

async function upload(tx, g, item) {
  const { id, kind, bytes, body } = item;
  if (kind === "commit") {
    const result = await tx.call("/git/commits", "POST", body, 4 * MiB);
    check(
      result.sha === id,
      "GitHub did not reproduce the Git commit exactly. Branch left unchanged.",
    );
    check(sameRefs(remoteRefs(result, id), body));
    return true;
  }
  const endpoint = kind === "blob" ? "/git/blobs" : "/git/trees";
  const existing = await tx.probe(
    endpoint + "/" + id,
    kind === "blob" ? bytes.length * 2 + 4096 : 4 * MiB,
  );
  if (existing) {
    check(existing.sha === id);
    return false;
  }
  const value =
    kind === "blob"
      ? { encoding: "base64", content: asBase64(bytes) }
      : {
          tree: g.trees
            .get(id)
            .map((e) => ({
              path: e.name,
              type: e.kind,
              mode: e.kind === "tree" ? "040000" : e.mode,
              sha: e.oid,
            })),
        };
  const result = await tx.call(endpoint, "POST", value, 4 * MiB);
  check(
    result.sha === id && !result.truncated,
    "GitHub did not reproduce the Git " +
      kind +
      " exactly. Branch left unchanged.",
  );
  return true;
}

export async function pushHistory(options) {
  const { repo, branch, token, local, previous, beforeUpdate } = options;
  const head = oid(options.head);
  if (previous !== null) oid(previous);
  const path = refPath(branch);
  check(local?.objects instanceof Map, "Choose a local Git repository.");
  return exchange(options, true, async (tx) => {
    const unchanged = async () =>
      check(
        (await readRef(tx, branch, previous === null)) === previous,
        conflict,
      );
    await unchanged();
    const g = await graph(tx, local, head, true);
    check(
      previous === null || g.commits.has(previous),
      "This push would not fast-forward the GitHub branch. Fetch and merge before pushing.",
    );
    const result = {
      repo,
      branch,
      head,
      previous,
      anchorCount: g.anchors.size,
      unchanged: previous === head,
      uploaded: 0,
      commitCount: 0,
      objectCount: g.objects.size,
    };
    if (result.unchanged) return result;
    const queue = await plan(tx, g, previous, token);
    for (const item of queue) {
      tx.progress?.("Checking " + item.kind + " " + item.id.slice(0, 10));
      if (await upload(tx, g, item)) {
        ++result.uploaded;
        if (item.kind === "commit") ++result.commitCount;
      }
    }
    // A failed check may leave unreachable objects on GitHub, never a partial
    // ref. Re-read the expected remote, then validate the local workspace.
    await unchanged();
    check(
      (await beforeUpdate?.()) !== false,
      "Local project changed. Review the Git history again.",
    );
    tx.signal.throwIfAborted();
    const response =
      previous === null
        ? await tx.call("/git/refs", "POST", {
            ref: "refs/heads/" + branch,
            sha: head,
          })
        : await tx.call("/git/refs/" + path, "PATCH", {
            sha: head,
            force: false,
          });
    check(
      response.ref === "refs/heads/" + branch &&
        response.object?.type === "commit" &&
        response.object.sha === head,
      "GitHub reference update unconfirmed. Fetch the branch before retrying.",
    );
    return result;
  });
}
