import { edits } from "./git-diff.mjs";
// Work exclusively on immutable Git snapshots, including hidden and executable
// files. The caller installs the result only after every conflict is resolved.
import {
  checkout,
  checkoutGit,
  commit,
  mergeBase,
  normalizeRepo,
  pointBranch,
} from "./git.mjs";

const utf8 = new TextEncoder();
const decode = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true });
const equal = (a, b) =>
  a === b ||
  (!!a && !!b && a.length === b.length && a.every((v, i) => v === b[i]));

// Preserve CRLF, BOM and the absence of a final newline. Invalid UTF-8,
// control bytes and large edits always go through explicit review.
function lines(bytes) {
  if (bytes.length > 1024 * 1024) return null;
  let text;
  try {
    text = decode.decode(bytes);
  } catch {
    return null;
  }
  if (/[\x00-\x08\x0b\x0c\x0e-\x1f\x7f]/.test(text)) return null;
  const rows = [];
  for (let start = 0; start < text.length; ) {
    if (rows.length >= 20000) return null;
    const nl = text.indexOf("\n", start);
    const end = nl < 0 ? text.length : nl + 1;
    rows.push(text.slice(start, end));
    start = end;
  }
  return rows;
}

function weave(a, b, c) {
  const left = edits(a, b),
    right = edits(a, c);
  if (!left || !right) return null;
  const all = [...left, ...right].sort(
    (x, y) => x.start - y.start || x.end - y.end,
  );
  const result = [];
  let at = 0,
    prev;
  for (const edit of all) {
    if (prev && prev.start === edit.start && prev.end === edit.end) {
      if (prev.rows.join("") !== edit.rows.join("")) return null;
      continue;
    }
    if (edit.start < at) return null;
    result.push(...a.slice(at, edit.start), ...edit.rows);
    at = edit.end;
    prev = edit;
  }
  result.push(...a.slice(at));
  return result;
}

function mergeText(path, base, ours, theirs) {
  if (
    /\.(?:bin|wasm|jpe?g|png|webp|gif|ico|zip|gz|pdf|woff2?|ttf|mp[34]|mov|webm)$/i.test(
      path,
    )
  )
    return null;
  const a = lines(base),
    b = lines(ours),
    c = lines(theirs);
  if (!a || !b || !c) return null;
  const result = weave(a, b, c);
  if (!result) return null;
  // Repeated lines can align in two different ways. When an edit might
  // overlap in the opposite alignment, preserve both inputs for review.
  const reverse = weave(a.reverse(), b.reverse(), c.reverse());
  if (!reverse || !equal(result, reverse.reverse())) return null;
  // Never concatenate an unterminated line with a concurrent addition.
  if (result.slice(0, -1).some((line) => !line.endsWith("\n"))) return null;
  return utf8.encode(result.join(""));
}

function validatePaths(files) {
  const names = new Map();
  for (const path of files.keys()) {
    let prefix = "";
    for (const part of path.split("/")) {
      prefix = prefix ? prefix + "/" + part : part;
      const key = prefix.normalize("NFC").toLowerCase();
      if (names.has(key) && names.get(key) !== prefix)
        throw Error(
          "Rename paths differing only in case or Unicode before integrating: " +
            prefix,
        );
      if (prefix !== path && files.has(prefix))
        throw Error(
          "Rename the conflicting file or directory before integrating: " +
            prefix,
        );
      names.set(key, prefix);
    }
  }
}

function combine(base, ours, theirs, keyPrefix, resolutions) {
  const files = new Map(),
    modes = new Map(),
    conflicts = [];
  const paths = new Set([
    ...base.files.keys(),
    ...ours.files.keys(),
    ...theirs.files.keys(),
  ]);
  for (const path of [...paths].sort()) {
    const a = base.files.get(path) ?? null,
      b = ours.files.get(path) ?? null,
      c = theirs.files.get(path) ?? null;
    const ma = base.modes.get(path),
      mb = ours.modes.get(path),
      mc = theirs.modes.get(path);
    let bytes, mode;
    if (mb === mc && equal(b, c)) {
      bytes = b;
      mode = mb;
    } else if (ma === mb && equal(a, b)) {
      bytes = c;
      mode = mc;
    } else if (ma === mc && equal(a, c)) {
      bytes = b;
      mode = mb;
    } else {
      // Mode-only changes commute with content edits. With two independent
      // additions there is no base mode, so a byte choice must identify a side.
      const distinctModes = !a && b && c && mb !== mc;
      if (distinctModes && equal(b, c))
        throw Error(
          "Match the executable mode on both branches before integrating " +
            path +
            ".",
        );
      mode = mb === ma ? mc : mb;
      if (a && b && c) {
        if (equal(b, c)) bytes = b;
        else if (equal(a, b)) bytes = c;
        else if (equal(a, c)) bytes = b;
        else bytes = mergeText(path, a, b, c) ?? undefined;
      }
      if (bytes === undefined) {
        const key = keyPrefix + ":" + path;
        if (!resolutions.has(key)) {
          conflicts.push({
            key,
            path,
            base: a,
            ours: b,
            theirs: c,
            baseMode: ma,
            oursMode: mb,
            theirsMode: mc,
          });
          continue;
        }
        bytes = resolutions.get(key);
        if (bytes !== null) {
          if (distinctModes && !equal(bytes, b) && !equal(bytes, c))
            throw Error(
              "Choose a branch version of " +
                path +
                " to resolve its executable mode.",
            );
          // Selecting an entire version also selects its executable bit.
          if (equal(bytes, b)) mode = mb;
          else if (equal(bytes, c)) mode = mc;
          else mode ??= mb ?? mc ?? ma;
        }
      }
    }
    if (bytes !== null) {
      files.set(path, bytes);
      modes.set(path, mode);
    }
  }
  if (!conflicts.length) validatePaths(files);
  return { files, modes, conflicts };
}

function backupName(repo) {
  const stem = "pside-backup-" + repo.head.slice(0, 12);
  const taken = new Set(
    [...repo.branches.keys()].map((name) => name.split("/")[0].toLowerCase()),
  );
  let candidate = stem;
  for (let i = 2; taken.has(candidate); i++) candidate = stem + "-" + i;
  return candidate;
}
async function done(repo, summary, backup) {
  const files = await checkout(repo);
  return backup ? { repo, files, summary, backup } : { repo, files, summary };
}

// For both operations 'ours' is the local branch and 'theirs' the incoming
// tip (plus completed replays). A resolution is valid only for the same step
// and input tree, even if the user revisits an earlier conflict.
export async function integrate(
  input,
  {
    operation,
    target,
    label,
    author = "PsiDE User",
    epoch,
    sign,
    resolutions = new Map(),
  } = {},
) {
  if (operation !== "merge" && operation !== "rebase")
    throw Error("Choose merge or rebase.");
  const repo = normalizeRepo(input);
  if (!repo) throw Error("Commit a project before merging or rebasing.");
  if (
    typeof target !== "string" ||
    !/^[0-9a-f]{40}$/.test(target) ||
    !repo.commits.has(target)
  )
    throw Error("Choose an existing full commit ID in this repository.");
  // The editor supplies the review time. Headless retries without an
  // explicit clock use the later parent timestamp for a reproducible result.
  if (epoch === undefined) {
    const stamps = [repo.head, target].map((id) => repo.commits.get(id).epoch);
    epoch = Math.max(0, ...stamps.filter(Number.isSafeInteger));
  }
  label = label || target.slice(0, 10);
  if (
    typeof label !== "string" ||
    label.length > 1024 ||
    /[\p{Cc}\u202a-\u202e\u2066-\u2069]/u.test(label)
  )
    throw Error("Invalid integration label.");
  if (!(resolutions instanceof Map))
    throw Error("Expected a map of conflict resolutions.");
  const chosen = new Map();
  for (const [key, data] of resolutions) {
    if (
      typeof key !== "string" ||
      (data !== null && !(data instanceof Uint8Array))
    )
      throw Error("Resolve each conflict with file bytes or a deletion.");
    chosen.set(key, data === null ? null : new Uint8Array(data));
  }
  const base = mergeBase(repo, repo.head, target);
  if (!base)
    throw Error(
      "Cannot integrate unrelated Git histories without a common ancestor.",
    );
  if (base === target) return done(repo, "Already up to date.");
  if (base === repo.head)
    return done(
      pointBranch(repo, repo.branch, target),
      "Fast-forwarded " + repo.branch + " to " + label + ".",
    );

  const steps = [];
  if (operation === "rebase") {
    let id = repo.head;
    while (id !== base) {
      const entry = repo.commits.get(id);
      if (entry?.parents.length !== 1)
        throw Error(
          "Only linear commits can be rebased. Merge instead to preserve merge commits.",
        );
      if (!entry.authorLine)
        throw Error(
          "Missing original author for " +
            id +
            ". Fetch its history or merge instead.",
        );
      steps.push(entry);
      id = entry.parents[0];
    }
    steps.reverse();
  } else steps.push(repo.commits.get(repo.head));

  const backup = operation === "rebase" ? backupName(repo) : null;
  let next = repo;
  if (backup) {
    next = pointBranch(repo, backup, repo.head);
    next = pointBranch(next, repo.branch, target);
  }
  let incoming = await checkoutGit(repo, target);
  let before = await checkoutGit(repo, base);
  for (const [i, entry] of steps.entries()) {
    const local = await checkoutGit(repo, entry.oid);
    const key = [operation, target, entry.oid, next.tree].join(":");
    const merged = combine(before, local, incoming, key, chosen);
    if (merged.conflicts.length) {
      const stage = backup
        ? "Rebase " + (i + 1) + " of " + steps.length
        : "Merge";
      return {
        conflicts: merged.conflicts,
        summary:
          stage + " · Resolve conflicts in " + entry.oid.slice(0, 10) + ".",
      };
    }
    const metadata = backup
      ? { parents: [next.head], authorLine: entry.authorLine }
      : { parents: [repo.head, target] };
    const message = backup
      ? entry.message
      : "Merge " + label + " into " + repo.branch;
    next = await commit(merged.files, next, message, author, epoch, {
      ...metadata,
      sign,
      allowEmpty: true,
      full: true,
      modes: merged.modes,
    });
    before = local;
    incoming = merged;
  }
  return done(
    next,
    backup
      ? "Rebased " +
          steps.length +
          " " +
          (steps.length === 1 ? "commit" : "commits") +
          " onto " +
          label +
          ". Backup branch " +
          backup +
          "."
      : "Merged " + label + " into " + repo.branch + ".",
    backup,
  );
}
