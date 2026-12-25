import test from "node:test";
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import {
  bundle,
  checkoutGit,
  commit,
  createBranch,
  pointBranch,
  switchBranch,
} from "../git.mjs";
import { integrate } from "../git-integrate.mjs";

const encode = (s) => new TextEncoder().encode(s);
const decode = (b) => new TextDecoder().decode(b);
const files = (values) =>
  new Map(
    Object.entries(values).map(([path, value]) => [
      path,
      typeof value === "string" ? encode(value) : value,
    ]),
  );
const ada = "Ada <ada@example.test>",
  bo = "Bo <bo@example.test>",
  epoch = 1700000000;
const options = {
  label: "feature",
  author: "Lee <lee@example.test>",
  epoch: epoch + 10,
};
const run = (
  repo,
  operation = "merge",
  resolutions,
  target = repo.branches.get("feature"),
) => integrate(repo, { ...options, operation, resolutions, target });

async function fork(base, local, remote, { localModes, remoteModes } = {}) {
  const first = await commit(files(base), null, "Initial", ada, epoch, {
    full: true,
  });
  const incoming = await commit(
    files(remote),
    createBranch(first, "feature"),
    "Incoming",
    bo,
    epoch + 1,
    { full: true, modes: remoteModes },
  );
  return commit(
    files(local),
    switchBranch(incoming, "main"),
    "Local",
    ada,
    epoch + 2,
    { full: true, modes: localModes },
  );
}

test("fast-forward and no-op preserve refs without inventing commits or backups", async () => {
  const first = await commit(files({ a: "base" }), null, "First");
  const second = await commit(
    files({ a: "new" }),
    createBranch(first, "feature"),
    "Next",
  );
  const main = switchBranch(second, "main");
  for (const operation of ["merge", "rebase"]) {
    const ff = await run(main, operation);
    assert.equal(ff.repo.head, second.head);
    assert.equal(ff.repo.branch, "main");
    assert.equal(ff.repo.branches.size, 2);
    assert.equal(ff.repo.history.length, 2);
    assert.equal(ff.backup, undefined);
    assert.equal(main.head, first.head);
    for (const target of [first.head, second.head]) {
      const noop = await run(ff.repo, operation, undefined, target);
      assert.deepEqual(noop.repo, ff.repo);
      assert.deepEqual(noop.files, files({ a: "new" }));
    }
  }
});

test("independent line edits, shared edits, BOM, CRLF, adjacent replacements and missing final newline", async () => {
  const rows = {
    "events.md": [
      "a\nb\nc\nd\ne\nf\n",
      "new\na\nb\nC\nd\ne\nf\n",
      "a\nc\nd\ne\nend\n",
      "new\na\nC\nd\ne\nend\n",
    ],
    "adjacent.ts": ["x\ny\n", "X\ny\n", "x\nY\n", "X\nY\n"],
    "shared.txt": [
      "a\nb\nc\nd\ne",
      "a\nB\nc\nd\nE",
      "A\nb\nc\nd\nE",
      "A\nB\nc\nd\nE",
    ],
    bom: [
      "\ufeffa\r\nb\r\nc",
      "\ufeffA\r\nb\r\nc",
      "\ufeffa\r\nb\r\nC",
      "\ufeffA\r\nb\r\nC",
    ],
  };
  const state = (i) =>
    Object.fromEntries(
      Object.entries(rows).map(([key, values]) => [key, values[i]]),
    );
  const original = await fork(state(0), state(1), state(2));
  const snapshot = structuredClone(original);
  const replay = await integrate(original, {
    operation: "merge",
    target: original.branches.get("feature"),
  });
  assert.equal(replay.repo.history[0].epoch, epoch + 2);
  for (const operation of ["merge", "rebase"]) {
    const out = await run(original, operation);
    assert.deepEqual(out.files, files(state(3)));
    assert.equal((await run(original, operation)).repo.head, out.repo.head);
    assert.deepEqual(
      out.repo.history[0].parents,
      operation === "merge"
        ? [original.head, original.branches.get("feature")]
        : [original.branches.get("feature")],
    );
  }
  assert.deepEqual(original, snapshot);
});

test("ambiguous alignment of duplicate lines defers to the reviewer", async () => {
  const repo = await fork(
    { note: "a\na\nb\n" },
    { note: "a\nb\n" },
    { note: "A\na\nb\n" },
  );
  for (const operation of ["merge", "rebase"]) {
    const result = await run(repo, operation);
    assert.equal(result.conflicts[0].path, "note");
    assert.equal(result.repo, undefined);
  }
});

test("hidden paths survive integration, modes commute with content, and deletes apply", async () => {
  const executable = new Map([["start.sh", "100755"]]);
  const repo = await fork(
    { "start.sh": "old", ".ignore": "old", obsolete: "old" },
    {
      "start.sh": "new",
      ".ignore": "old",
      obsolete: "old",
      "local.txt": "local",
    },
    { "start.sh": "old", ".ignore": "new", "remote.txt": "remote" },
    { remoteModes: executable },
  );
  for (const operation of ["merge", "rebase"]) {
    const result = await run(repo, operation);
    const full = await checkoutGit(result.repo);
    assert.deepEqual(
      result.files,
      files({
        "start.sh": "new",
        "local.txt": "local",
        "remote.txt": "remote",
      }),
    );
    assert.equal(decode(full.files.get(".ignore")), "new");
    assert.equal(full.modes.get("start.sh"), "100755");
  }
});

test("binary, competing insertions, add/add and delete/modify conflicts require explicit resolutions", async () => {
  const repo = await fork(
    {
      "a.bin": "a\nb\nc",
      remove: "first",
      insert: "x\ny\n",
      broken: Uint8Array.of(255),
      noeol: "line\n",
    },
    {
      "a.bin": "A\nb\nc",
      both: "one",
      insert: "x\nfirst\ny\n",
      broken: Uint8Array.of(254),
      noeol: "line",
    },
    {
      "a.bin": "a\nb\nC",
      remove: "last",
      both: "two",
      insert: "x\nsecond\ny\n",
      broken: Uint8Array.of(253),
      noeol: "line\nappend\n",
    },
  );
  const snapshot = structuredClone(repo);
  const { conflicts, repo: partial } = await run(repo);
  assert.equal(partial, undefined);
  assert.deepEqual(
    conflicts.map((c) => c.path),
    ["a.bin", "both", "broken", "insert", "noeol", "remove"],
  );
  const byPath = Object.fromEntries(conflicts.map((c) => [c.path, c]));
  assert.equal(byPath.remove.ours, null);
  assert.equal(byPath.both.base, null);
  const choices = new Map(conflicts.map((c) => [c.key, c.ours]));
  choices.delete(byPath.broken.key);
  const next = await run(repo, "merge", choices);
  assert.deepEqual(next.conflicts, [byPath.broken]);
  choices.set(byPath.broken.key, byPath.broken.theirs);
  choices.set(byPath.insert.key, encode("reviewed"));
  choices.set(byPath.both.key, new Uint8Array());
  const pending = run(repo, "merge", choices);
  choices.get(byPath.insert.key).fill(0);
  const resolved = await pending;
  assert.equal(decode(resolved.files.get("insert")), "reviewed");
  assert.deepEqual(resolved.files.get("broken"), Uint8Array.of(253));
  assert.deepEqual(resolved.files.get("both"), new Uint8Array());
  assert.equal(resolved.files.has("remove"), false);
  assert.deepEqual(repo, snapshot);
});

test("concurrent additions with different modes require an unambiguous side", async () => {
  const extra = { localModes: new Map([["start", "100755"]]) };
  const repo = await fork(
    { a: "a" },
    { a: "a", start: "local" },
    { a: "a", start: "incoming" },
    extra,
  );
  const {
    conflicts: [c],
  } = await run(repo);
  for (const [value, mode] of [
    [c.ours, "100755"],
    [c.theirs, "100644"],
  ]) {
    const result = await run(repo, "merge", new Map([[c.key, value]]));
    assert.equal((await checkoutGit(result.repo)).modes.get("start"), mode);
  }
  await assert.rejects(
    run(repo, "merge", new Map([[c.key, encode("custom")]])),
    /executable mode/,
  );
  const same = await fork(
    { a: "a" },
    { a: "a", start: "same" },
    { a: "a", start: "same" },
    extra,
  );
  await assert.rejects(run(same), /executable mode/);
});

test("linear rebase preserves authors and dates, keeps a unique backup and isolates repeated conflicts", async () => {
  const initial = await fork(
    { line: "base" },
    { line: "first" },
    { line: "incoming" },
  );
  let repo = await commit(
    files({ line: "second" }),
    initial,
    "Second\n\nWith details",
    bo,
    epoch + 3,
    { authorLine: bo + " " + (epoch + 3) + " -0500" },
  );
  const occupied = "pside-backup-" + repo.head.slice(0, 12);
  repo = pointBranch(repo, occupied, initial.head);
  const original = structuredClone(repo);
  const {
    conflicts: [one],
  } = await run(repo, "rebase");
  assert.equal(decode(one.ours), "first");
  assert.equal(decode(one.theirs), "incoming");
  const choices = new Map([[one.key, encode("reviewed first")]]);
  const {
    conflicts: [two],
  } = await run(repo, "rebase", choices);
  assert.notEqual(one.key, two.key);
  assert.equal(decode(two.ours), "second");
  assert.equal(decode(two.theirs), "reviewed first");
  choices.set(two.key, encode("reviewed second"));
  const result = await run(repo, "rebase", choices);
  assert.equal(result.repo.branches.get(occupied), initial.head);
  assert.equal(result.repo.branches.get(result.backup), repo.head);
  assert.equal(result.repo.branch, "main");
  assert.equal(result.repo.history[1].parents[0], repo.branches.get("feature"));
  for (const i of [0, 1]) {
    const next = result.repo.history[i],
      old = repo.history[i];
    assert.notEqual(next.oid, old.oid);
    assert.equal(next.authorLine, old.authorLine);
    assert.equal(next.message, old.message);
    assert.match(next.committerLine, /^Lee /);
  }
  assert.equal(decode(result.files.get("line")), "reviewed second");
  choices.set(one.key, encode("changed the first decision"));
  const stale = await run(repo, "rebase", choices);
  assert.notEqual(stale.conflicts[0].key, two.key);
  assert.deepEqual(repo, original);
});

test("an empty merge result still records both parents", async () => {
  const repo = await fork({ a: "original" }, { a: "A" }, { a: "B" });
  const {
    conflicts: [c],
  } = await run(repo);
  const out = await run(repo, "merge", new Map([[c.key, null]]));
  assert.equal(out.files.size, 0);
  assert.equal(out.repo.history[0].parents.length, 2);
  const identical = await fork({ a: "original" }, { a: "A" }, { a: "A" });
  assert.equal((await run(identical)).repo.tree, identical.tree);
  assert.equal(
    (await run(identical, "rebase")).repo.history[0].message,
    "Local",
  );
});

test("reject unsupported paths, unrelated DAGs, merge replay and ambiguous bases", async () => {
  const collision = await fork(
    { a: "ok" },
    { a: "ok", path: "file" },
    { a: "ok", "path/inside": "file" },
  );
  await assert.rejects(run(collision), /file or directory/);
  const variants = await fork(
    { a: "ok" },
    { a: "ok", "UI/page": "file" },
    { a: "ok", "ui/icon": "file" },
  );
  await assert.rejects(run(variants), /case or Unicode/);
  const repo = await fork(
    { a: "ok" },
    { a: "ok", left: "L" },
    { a: "ok", right: "R" },
  );
  await assert.rejects(run(repo, "pull"), /merge or rebase/);
  await assert.rejects(
    run(repo, "merge", new Map([["file", "text"]])),
    /bytes/,
  );
  await assert.rejects(run(repo, "merge", undefined, "main"), /full commit ID/);
  const unrelated = await commit(
    files({ b: "elsewhere" }),
    createBranch(repo, "isolated"),
    "Other root",
    bo,
    epoch,
    { parents: [] },
  );
  await assert.rejects(run(unrelated), /unrelated/);
  const merged = (await run(repo)).repo;
  const third = await commit(
    files({ a: "third" }),
    createBranch(merged, "third", repo.history[1].oid),
    "Third",
  );
  await assert.rejects(
    run(switchBranch(third, "main"), "rebase", undefined, third.head),
    /linear/,
  );
  const reverse = await run(
    switchBranch(merged, "feature"),
    "merge",
    undefined,
    repo.head,
  );
  await assert.rejects(run(switchBranch(reverse.repo, "main")), /ambiguous/i);
});

// Run Git against disposable local bundles, with global config and hooks
// disabled. Native Git supplies both the clean result and the conflict stages.
async function native(t) {
  const tmp = await mkdtemp(join(tmpdir(), "pside-integrate-"));
  t.after(() => rm(tmp, { recursive: true, force: true }));
  const git = (cwd, ...args) =>
    execFileSync("git", ["-c", "core.hooksPath=/dev/null", ...args], {
      cwd,
      encoding: "utf8",
      stdio: "pipe",
      env: {
        PATH: process.env.PATH,
        HOME: tmp,
        GIT_CONFIG_NOSYSTEM: "1",
        GIT_CONFIG_GLOBAL: "/dev/null",
        GIT_AUTHOR_NAME: "Lee",
        GIT_AUTHOR_EMAIL: "lee@example.test",
        GIT_COMMITTER_NAME: "Lee",
        GIT_COMMITTER_EMAIL: "lee@example.test",
        GIT_AUTHOR_DATE: options.epoch + " +0000",
        GIT_COMMITTER_DATE: options.epoch + " +0000",
      },
    }).trim();
  return async (name, repo) => {
    const path = join(tmp, name),
      archive = path + ".bundle";
    await writeFile(archive, await bundle(repo));
    git(tmp, "clone", "-q", archive, path);
    git(path, "fsck", "--strict", "--full");
    assert.equal(git(path, "rev-parse", "HEAD"), repo.head);
    return (...args) => git(path, ...args);
  };
}
test("native Git agrees on merge and rebase trees, parent order and preserved authors", async (t) => {
  const clone = await native(t);
  const repo = await fork(
    { note: "1\n2\n3\n4\n5\n", ".ignore": "old\n", tool: "old\n" },
    { note: "first\n2\n3\n4\n5\n", ".ignore": "old\n", tool: "updated\n" },
    { note: "1\n2\n3\n4\nlast\n", ".ignore": "updated\n", tool: "old\n" },
    { remoteModes: new Map([["tool", "100755"]]) },
  );
  for (const operation of ["merge", "rebase"]) {
    const result = await run(repo, operation);
    const git = await clone("before-" + operation, repo);
    if (operation === "merge")
      git(
        "merge",
        "--no-ff",
        "-m",
        result.repo.history[0].message,
        "origin/feature",
      );
    else git("rebase", "origin/feature");
    assert.equal(git("rev-parse", "HEAD^{tree}"), result.repo.tree);
    assert.equal(
      git("show", "-s", "--format=%P"),
      result.repo.history[0].parents.join(" "),
    );
    assert.equal(
      git("show", "-s", "--format=%an <%ae> %at"),
      result.repo.history[0].authorLine.replace(/ [+-]\d{4}$/, ""),
    );
    const check = await clone("after-" + operation, result.repo);
    assert.equal(check("status", "--porcelain"), "");
    assert.match(check("ls-tree", "HEAD", "tool"), /^100755 /);
    assert.equal(check("show", "HEAD:.ignore"), "updated");
    if (result.backup)
      assert.equal(check("rev-parse", "origin/" + result.backup), repo.head);
  }
});
test("native conflict index stages match manual choices and the resolved merge bundle", async (t) => {
  const clone = await native(t);
  const repo = await fork(
    { note: "base" },
    { note: "mine" },
    { note: "incoming" },
  );
  const git = await clone("conflict", repo);
  assert.throws(
    () => git("merge", "--no-commit", "origin/feature"),
    (e) => e.status === 1,
  );
  const {
    conflicts: [c],
  } = await run(repo);
  assert.equal(git("show", ":1:note"), decode(c.base));
  assert.equal(git("show", ":2:note"), decode(c.ours));
  assert.equal(git("show", ":3:note"), decode(c.theirs));
  const resolved = await run(
    repo,
    "merge",
    new Map([[c.key, encode("reviewed")]]),
  );
  const check = await clone("resolved", resolved.repo);
  assert.equal(check("show", "HEAD:note"), "reviewed");
  assert.equal(check("rev-parse", "HEAD^1"), repo.head);
  assert.equal(check("rev-parse", "HEAD^2"), repo.branches.get("feature"));
});

test("conflict selection preserves the selected side's executable mode", async () => {
  const repo = await fork(
    { "start.sh": "base\n" },
    { "start.sh": "current\n" },
    { "start.sh": "other\n" },
    { localModes: new Map([["start.sh", "100755"]]) },
  );
  for (const operation of ["merge", "rebase"]) {
    const {
      conflicts: [choice],
    } = await run(repo, operation);
    for (const side of ["ours", "theirs"]) {
      const resolved = await run(
        repo,
        operation,
        new Map([[choice.key, choice[side]]]),
      );
      assert.equal(
        (await checkoutGit(resolved.repo)).modes.get("start.sh"),
        choice[side + "Mode"],
      );
    }
  }
});
