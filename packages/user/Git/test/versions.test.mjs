import { test } from "node:test";
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { checkoutGit, commit, createBranch, switchBranch } from "../engine/git.mjs";

// Use the same three modules Git/assemble.mjs places beside versions.mjs.
const source = await readFile(new URL("../site/versions.mjs", import.meta.url), "utf8");
const dir = new URL("../../PsiDE/ide/", import.meta.url);
const { saveVersion } = await import(
  "data:text/javascript;base64," +
  Buffer.from(source.replaceAll('from "./', 'from "' + dir.href)).toString("base64")
);
const author = "Alice <alice@example.org>";
const files = (obj) => new Map(
  Object.entries(obj).map(([path, text]) => [path, new TextEncoder().encode(text)]),
);
function app(head = null) {
  const refs = head ? { main: head } : {};
  const objects = new Set();
  const calls = [];
  async function call(q) {
    calls.push(q.op);
    switch (q.op) {
      case "refs": return { refs, write: true };
      case "has": return objects.has(q.oid);
      case "put":
        if (q.last) objects.add(q.oid);
        return { oid: q.oid };
      case "advance":
        assert.equal(q.expected, refs[q.branch] ?? null);
        assert.ok(objects.has(q.oid));
        refs[q.branch] = q.oid;
        return { refs };
      default: throw Error("Unexpected operation");
    }
  }
  return { refs, calls, opts: { call, author, name: "demo", message: "Save" } };
}

test("first version captures the selection, ignores later edits and signs only the reviewed commit", async () => {
  const { opts, refs } = app();
  const input = files({ "hello.txt": "reviewed" });
  const saving = saveVersion({
    ...opts, repo: null, files: input,
    sign(payload) {
      assert.match(new TextDecoder().decode(payload), /\n\nSave\n$/);
      return "-----BEGIN SSH SIGNATURE-----\nQUJD\n-----END SSH SIGNATURE-----\n";
    },
  });
  input.get("hello.txt").fill(0);
  const repo = await saving;
  assert.equal(repo.head, refs.main);
  assert.deepEqual((await checkoutGit(repo)).files, files({ "hello.txt": "reviewed" }));
  assert.match(new TextDecoder().decode(repo.objects.get(repo.head).bytes), /gpgsig /);
});

test("overlay preserves hidden files and executable mode, restore appends the exact previous snapshot", async () => {
  const first = await commit(files({ ".github/workflow": "keep", build: "run" }), null,
    "Initial", author, 12, { full: true, modes: new Map([["build", "100755"]]) });
  const { opts, refs } = app(first.head);
  const next = await saveVersion({ ...opts, repo: first, files: files({ build: "changed", new: "" }) });
  const snapshot = await checkoutGit(next);
  assert.equal(snapshot.modes.get("build"), "100755");
  assert.deepEqual(snapshot.files, files({ ".github/workflow": "keep", build: "changed", new: "" }));
  const restored = await saveVersion({ ...opts, repo: next, restore: first.head });
  assert.equal(refs.main, restored.head);
  assert.equal(restored.tree, first.tree);
  assert.notEqual(restored.head, first.head);
  assert.deepEqual(restored.history.map((r) => r.oid), [restored.head, next.head, first.head]);
  assert.equal(next.history.length, 2);
  await assert.rejects(saveVersion({ ...opts, repo: restored, restore: first.head }), /already/);
});

test("a different branch's commit cannot be restored", async () => {
  const first = await commit(files({ x: "first" }), null, "First");
  const other = await commit(files({ x: "other" }), createBranch(first, "other"), "Other");
  const { opts, calls } = app(first.head);
  await assert.rejects(saveVersion({ ...opts, repo: switchBranch(other, "main"), restore: other.head }), /this branch/);
  assert.deepEqual(calls, []);
});

test("stale before signing, or while reviewing in Vault, leaves the branch untouched", async () => {
  const first = await commit(files({ x: "first" }), null, "First");
  const { opts, refs, calls } = app(first.head);
  const changed = "f".repeat(40);
  const args = { ...opts, files: files({ x: "new" }), sign() {
    refs.main = changed;
    return "-----BEGIN SSH SIGNATURE-----\nQUJD\n-----END SSH SIGNATURE-----";
  }};
  await assert.rejects(saveVersion({ ...args, repo: null }), /branch changed/);
  assert.equal(refs.main, first.head);
  await assert.rejects(saveVersion({ ...args, repo: first }), /branch changed/);
  assert.equal(refs.main, changed);
  assert.ok(calls.every((op) => op === "refs"));
});

test("invalid paths, accidental credentials and oversized or deep imports never upload or sign", async () => {
  const { opts, calls } = app();
  let signed = false;
  for (const input of [
    files({ "../escape": "x" }),
    files({ "x/.git/config": "x" }),
    files({ "x/.env.local": "x" }),
    files({ "identity.pem": "x" }),
    files({ "docs.txt": "-----BEGIN OPENSSH PRIVATE KEY-----" }),
    files({ "notes.txt": "github_pat_" + "a".repeat(24) }),
    new Map([["big", new Uint8Array(8 * 1024 * 1024 + 1)]]),
    new Map(Array.from({ length: 501 }, (_, i) => [String(i), new Uint8Array()])),
    files({ ["x/".repeat(12) + "y"]: "" }),
  ]) {
    await assert.rejects(saveVersion({ ...opts, repo: null, files: input, sign() { signed = true; } }));
  }
  assert.ok(calls.every((op) => op === "refs"));
  assert.equal(signed, false);
});
