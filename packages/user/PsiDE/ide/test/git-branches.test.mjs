import { test } from "node:test";
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import { join } from "node:path";
import {
  ancestors,
  branchName,
  bundle,
  checkout,
  checkoutGit,
  commit,
  commitRefs,
  createBranch,
  encodeTree,
  entries,
  gitObjectId,
  gitPath,
  gitSnapshot,
  importGit,
  isAncestor,
  mergeBase,
  normalizeRepo,
  pointBranch,
  switchBranch,
  treeId,
  workingTreeId,
} from "../git.mjs";

const text = (s) => new TextEncoder().encode(s);
const files = (body) => new Map([["src/app.js", text(body)]]);
const name = "Tess <tess@example.test>";
const time = 1700000012;
const save = (repo, message, options) =>
  commit(files(message), repo, message, name, time, options);

async function diverge() {
  const base = await save(null, "base");
  const feature = await save(createBranch(base, "topic/edit"), "feature");
  const main = await save(switchBranch(feature, "main"), "main");
  return { base, feature, main };
}

test("legacy history and additional fields survive immutable branch operations", async () => {
  const first = await save(null, "first");
  const second = await save(first, "second");
  const legacy = {
    head: second.head,
    tree: second.tree,
    objects: second.objects,
    history: second.history.map(({ oid, message, author, epoch, tree }) => ({
      oid,
      message,
      author,
      epoch,
      tree,
    })),
    remotes: new Map([["origin/main", first.head]]),
  };
  const repo = normalizeRepo(legacy);
  assert.equal(repo.branch, "main");
  assert.deepEqual(
    repo.history.map((c) => c.parents),
    [[first.head], []],
  );
  assert.equal(repo.history[0].authorLine, name + " " + time + " +0000");
  assert.equal(legacy.history[0].parents, undefined);
  const feature = createBranch(repo, "new/ui", first.head);
  assert.equal(feature.head, first.head);
  assert.equal(repo.branches.has("new/ui"), false);
  const changed = await save(feature, "edited");
  assert.deepEqual(changed.remotes, legacy.remotes);
  assert.equal(changed.branches.get("main"), second.head);
  assert.equal(changed.branches.get("new/ui"), changed.head);
  const switched = switchBranch(structuredClone(changed), "main");
  assert.equal(switched.head, second.head);
  assert.equal(switched.tree, second.tree);
  assert.deepEqual(await checkout(switched), files("second"));
  const moved = pointBranch(switched, "new/ui", first.head);
  assert.equal(switched.branches.get("new/ui"), changed.head);
  assert.equal(moved.head, second.head);
  assert.equal(pointBranch(moved, "main", first.head).head, first.head);
  assert.equal(normalizeRepo(null), null);
});

test("native names, unknown revisions, duplicate refs and file/directory conflicts", async () => {
  const base = await save(null, "base");
  for (const name of ["topic/π", "version.2", "a-b/c_d", "tools@home"])
    assert.equal(branchName(name), name);
  for (const name of [
    "",
    "HEAD",
    "/a",
    "-a",
    "a/",
    "a//b",
    "a..b",
    "hi.",
    ".foo",
    "a/.x",
    "x.lock/y",
    "a@{1}",
    "a\nb",
    "a b",
    "a[b",
    "a\\b",
    "a~b",
    "a^b",
    "a:b",
    "a*b",
    "a?b",
  ])
    assert.throws(() => branchName(name), /branch/);
  assert.throws(() => createBranch(base, "main"), /exists/);
  assert.throws(() => createBranch(base, "Main"), /Conflicting/);
  assert.throws(() => pointBranch(base, "main/new", base.head), /Conflicting/);
  assert.throws(() => createBranch(createBranch(base, "topic/one"), "topic"), /Conflicting/);
  assert.throws(() => switchBranch(base, "missing"), /Unknown/);
  assert.throws(() => pointBranch(base, "main", "0".repeat(40)), /Unknown/);
  await assert.rejects(save(base, "bad", { parents: ["1".repeat(40)] }), /Unknown/);
  await assert.rejects(save(base, "bad", { parents: [base.head, base.head] }), /parents/);
});

test("merge ancestry follows both parents and refuses ambiguous criss-cross bases", async () => {
  const { base, main, feature } = await diverge();
  assert.equal(mergeBase(main, feature.head, main.head), base.head);
  const one = await save(main, "main", {
    parents: [main.head, feature.head],
    allowEmpty: true,
  });
  assert.deepEqual(
    one.history.map((c) => c.oid),
    [one.head, main.head, feature.head, base.head],
  );
  assert.deepEqual(ancestors(one), new Set([one.head, feature.head, main.head, base.head]));
  assert.ok(isAncestor(one, feature.head));
  assert.ok(!isAncestor(one, main.head, feature.head));
  assert.equal(mergeBase(one, one.head, feature.head), feature.head);
  assert.deepEqual(await checkout(one, feature.head), files("feature"));
  const two = await save(switchBranch(one, "topic/edit"), "second", {
    parents: [feature.head, main.head],
  });
  assert.throws(() => mergeBase(two, one.head, two.head), /Ambiguous/);
  const fresh = await save(two, "different root", { parents: [] });
  assert.equal(mergeBase(fresh, one.head, fresh.head), null);
});

test("a replay preserves author, committer, non-UTC offset, empty trees and checked identities", async () => {
  const root = await save(null, "first");
  const authorLine = "Alex Example <alex@example.test> 1682222200 -0730";
  const opts = { parents: [root.head], authorLine, allowEmpty: true, full: true };
  const empty = await commit(new Map(), root, "drop last file", name, time, opts);
  assert.equal(empty.tree, "4b825dc642cb6eb9a060e54bf8d69288fbee4904");
  assert.deepEqual(await checkout(empty), new Map());
  const refs = commitRefs(empty.objects.get(empty.head).bytes);
  assert.equal(refs.authorLine, authorLine);
  assert.equal(refs.committerLine, name + " " + time + " +0000");
  assert.deepEqual(refs.parents, [root.head]);
  for (const invalid of ["A <a@c>", "A <a> 0 +0000\nparent bad", "A <a> 1 +9999"])
    await assert.rejects(save(root, "bad", { authorLine: invalid }), /author/);
});

test("Git imports include hidden files and modes while project checkout excludes them", async () => {
  const full = files("code");
  full.set(".github/workflows/ci.yml", text("on: push\n"));
  full.set("src/.config", text("hidden"));
  full.set("target/generated", text("generated"));
  full.set("node_modules/example", text("third party"));
  const modes = new Map([
    ["src/app.js", "100755"],
    ["src/.config", "100755"],
  ]);
  const original = await commit(full, null, "all", name, time, { full: true, modes });
  const imported = await importGit(null, { ...original, branch: "release/test" });
  assert.equal(imported.branch, "release/test");
  assert.deepEqual(await checkout(imported), files("code"));
  assert.deepEqual((await checkoutGit(imported)).files, full);
  assert.equal(await workingTreeId(imported, files("code")), imported.tree);
  assert.notEqual(await treeId(files("code")), imported.tree);
  await assert.rejects(save(imported, "code"), /No changes/);
  const edited = files("new");
  const saving = commit(edited, imported, "local edit", name, time);
  edited.get("src/app.js")[0] = 0;
  const next = await saving;
  full.set("src/app.js", text("new"));
  assert.equal(next.tree, (await gitSnapshot(full, modes)).tree);
  assert.equal(await workingTreeId(imported, files("new")), next.tree);
  const restored = await checkoutGit(next);
  assert.deepEqual(restored.files, full);
  for (const [path, mode] of modes) assert.equal(restored.modes.get(path), mode);
  assert.deepEqual(await checkout(next), files("new"));
  await assert.rejects(commit(full, next, "hidden"), /Invalid/);
});

test("import adds objects without moving refs, handles anchors and recovers complete raw history later", async () => {
  const local = await save(null, "local");
  const remote = await save(null, "remote");
  const snapshot = structuredClone(remote);
  snapshot.objects.delete(remote.head);
  const anchored = await importGit(local, snapshot);
  assert.deepEqual(anchored.branches, local.branches);
  assert.equal(anchored.head, local.head);
  assert.equal(anchored.commits.size, 2);
  assert.deepEqual(anchored.anchors, new Set([remote.head]));
  assert.deepEqual(await checkout(anchored, remote.head), files("remote"));
  assert.deepEqual(await bundle(anchored), await bundle(local));
  const next = await save(createBranch(anchored, "from-remote", remote.head), "new");
  assert.equal(next.history[0].parents[0], remote.head);
  await assert.rejects(bundle(next), /original commit bytes/);
  const resolved = await importGit(next, remote);
  assert.equal(resolved.head, next.head);
  assert.equal(resolved.anchors.size, 0);
  assert.ok((await bundle(resolved)).length);
  assert.equal(local.commits.has(remote.head), false);
  remote.objects.get(remote.tree).bytes.fill(0);
  assert.deepEqual(await checkout(resolved, remote.head), files("remote"));
});

test("import rejects corrupt bytes, missing objects, missing ancestors and conflicting metadata", async () => {
  const root = await save(null, "root");
  const child = await save(root, "child");
  const raw = structuredClone(child);
  raw.objects.get(child.head).bytes[raw.objects.get(child.head).bytes.length - 1] ^= 1;
  await assert.rejects(importGit(null, raw), /Corrupt/);
  const missing = structuredClone(child);
  missing.objects.delete(root.tree);
  await assert.rejects(importGit(null, missing), /Missing/);
  const orphan = structuredClone(child);
  orphan.commits.delete(root.head);
  await assert.rejects(importGit(null, orphan), /Unknown/);
  const conflict = structuredClone(child);
  conflict.commits.get(child.head).parents = [];
  await assert.rejects(importGit(root, conflict), /does not match/);
  const cycle = structuredClone(child);
  cycle.objects.delete(root.head);
  cycle.commits.get(root.head).parents = [child.head];
  await assert.rejects(importGit(null, cycle), /Cycle/);
  const broken = structuredClone(child);
  broken.objects.delete(child.head);
  await assert.rejects(checkout(broken), /Missing/);
});

test("tree parsing rejects unsupported modes, conflicting names and dangerous paths", async () => {
  const oid = await gitObjectId("blob", text("hello\n"));
  assert.equal(oid, "ce013625030ba8dba906f756967f9e9ca394464a");
  const row = { name: "file", mode: "100644", oid };
  for (const path of [
    ".git/config",
    "dir/.GIT/config",
    "git~1/hooks",
    "..",
    "a/../b",
    "a\\b",
    "/file",
    "__proto__",
  ])
    assert.throws(() => gitPath(path), /Invalid/);
  for (const mode of ["120000", "160000", "100664"])
    assert.throws(() => encodeTree([{ ...row, mode }]), /Unsupported/);
  assert.throws(() => encodeTree([row, { ...row, mode: "40000" }]), /Conflicting/);
  assert.throws(
    () =>
      encodeTree([
        { ...row, name: "é" },
        { ...row, name: "e\u0301" },
      ]),
    /Conflicting/,
  );
  const bytes = encodeTree([row]);
  bytes.set(text("120000"));
  assert.throws(() => [...entries(bytes)], /Unsupported/);
  await assert.rejects(gitSnapshot(files("a"), new Map([["src/app.js", "120000"]])), /mode/);
});

test("native Git clones every local ref, follows both parents and sees exact file modes", async (t) => {
  const tmp = await mkdtemp(fileURLToPath(new URL("./branch-test-", import.meta.url)));
  t.after(() => rm(tmp, { recursive: true, force: true }));
  const git = (cwd, ...args) =>
    execFileSync("git", args, {
      cwd,
      encoding: "utf8",
      env: {
        PATH: process.env.PATH,
        HOME: tmp,
        GIT_CONFIG_NOSYSTEM: "1",
        GIT_CONFIG_GLOBAL: "/dev/null",
      },
    }).trim();
  const full = files("base");
  full.set(".github/workflows/test.yml", text("on: push\n"));
  const base = await commit(full, null, "all", name, time, {
    full: true,
    modes: new Map([["src/app.js", "100755"]]),
  });
  const old = await save(createBranch(base, "independent"), "old");
  const feature = await save(createBranch(old, "topic/foo", base.head), "feature");
  const main = await save(switchBranch(feature, "main"), "main");
  const merged = await save(switchBranch(main, "topic/foo"), "merged", {
    parents: [feature.head, main.head],
  });
  const shuffled = structuredClone(merged);
  for (const k of ["objects", "commits", "branches"])
    shuffled[k] = new Map([...shuffled[k]].reverse());
  const data = await bundle(merged);
  assert.deepEqual(await bundle(shuffled), data);
  const archive = join(tmp, "all.bundle"),
    clone = join(tmp, "clone");
  await writeFile(archive, data);
  git(tmp, "clone", "-q", archive, clone);
  git(clone, "fsck", "--strict", "--full");
  git(clone, "bundle", "verify", archive);
  assert.equal(git(clone, "branch", "--show-current"), "topic/foo");
  for (const [branch, oid] of merged.branches)
    assert.equal(git(clone, "rev-parse", "refs/remotes/origin/" + branch), oid);
  assert.equal(git(clone, "rev-parse", "HEAD^1"), feature.head);
  assert.equal(git(clone, "rev-parse", "HEAD^2"), main.head);
  assert.equal(git(clone, "merge-base", "HEAD^1", "HEAD^2"), base.head);
  assert.equal(git(clone, "rev-list", "--all", "--count"), "5");
  assert.match(git(clone, "ls-tree", "HEAD", "src/app.js"), /^100755 /);
  assert.equal(
    await readFile(join(clone, ".github/workflows/test.yml"), "utf8"),
    "on: push\n",
  );
  assert.equal(git(clone, "status", "--porcelain"), "");
});
