import { test } from "node:test";
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdtemp, mkdir, readFile, rm, writeFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import { bundle, checkout, commit, treeId } from "../git.mjs";

const text = (s) => new TextEncoder().encode(s);
const sample = () =>
  new Map([
    ["src/page.ts", text("export const page = 'Test';\n")],
    ["src.ts", text("source\r\n")],
    ["src0.ts", text("other")],
    ["empty", new Uint8Array()],
    ["nested/one/two", text("source\r\n")],
    ["assets/\u{10000}.bin", Uint8Array.of(0, 255, 1)],
    ["assets/\ue000.bin", Uint8Array.of(0, 128, 9)],
    ["assets/big.bin", Uint8Array.from({ length: 131071 }, (_, i) => i % 251)],
  ]);
const author = "Ada <ada@example.test>";
const epoch = 1700000000;

test("Git snapshots survive a browser structured clone and preserve prior data", async () => {
  const files = sample();
  const old = sample();
  const save = commit(files, undefined, "Initial", author, epoch);
  files.get("src/page.ts")[0] = 0;
  const first = structuredClone(await save);
  assert.equal(first.tree, await treeId(old));
  assert.deepEqual(await checkout(first), old);
  assert.equal(await treeId(new Map([...old].reverse())), first.tree);
  assert.equal(
    (await commit(old, null, "Initial", author, epoch)).head,
    first.head,
  );
  assert.notEqual(
    (await commit(old, null, "Initial", author, epoch + 1)).head,
    first.head,
  );
  const second = await commit(files, first, "Edit");
  assert.equal(second.history[0].author, "PsiDE User");
  assert.deepEqual(
    second.history.map((c) => c.oid),
    [second.head, first.head],
  );
  assert.equal(first.history.length, 1);
  assert.deepEqual(await checkout(second), files);
  assert.deepEqual(await checkout(second, first.head), old);
  const restored = await checkout(second);
  restored.get("src/page.ts")[1] = 17;
  assert.deepEqual(await checkout(second), files);
  await assert.rejects(commit(files, second, "Retry"), /No changes/);
});

test("Git rejects ambiguous paths, unsupported identities and altered objects", async () => {
  await assert.rejects(commit(new Map(), null, "empty"), /no files/);
  await assert.rejects(commit(sample(), null, "   "), /message/);
  await assert.rejects(commit(sample(), null, "hello", "Ada\nextra"), /author/);
  await assert.rejects(treeId(new Map([[".git/config", text("")]])), /Invalid/);
  await assert.rejects(treeId(new Map([["../a", text("")]])), /Invalid/);
  await assert.rejects(
    treeId(
      new Map([
        ["a", text("")],
        ["a/file", text("")],
      ]),
    ),
    /Conflicting/,
  );
  await assert.rejects(
    treeId(
      new Map([
        ["a/file", text("")],
        ["a", text("")],
      ]),
    ),
    /Conflicting/,
  );
  const repo = await commit(sample(), null, "Initial");
  repo.objects.get(repo.tree).bytes[0] ^= 1;
  await assert.rejects(checkout(repo), /corrupt/);
  await assert.rejects(bundle(repo), /corrupt/);
});

test("native Git clones and verifies the deterministic full bundle", async (t) => {
  const base = dirname(fileURLToPath(import.meta.url));
  const tmp = await mkdtemp(join(base, "git-test-"));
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
        GIT_AUTHOR_NAME: "Ada",
        GIT_AUTHOR_EMAIL: "ada@example.test",
        GIT_COMMITTER_NAME: "Ada",
        GIT_COMMITTER_EMAIL: "ada@example.test",
        GIT_AUTHOR_DATE: epoch + " +0000",
        GIT_COMMITTER_DATE: epoch + " +0000",
      },
    }).trim();
  const dir = join(tmp, "source"),
    clone = join(tmp, "clone");
  const files = sample();
  git(tmp, "init", "-q", "--object-format=sha1", "--initial-branch=main", dir);
  for (const [name, bytes] of files) {
    const path = join(dir, name);
    await mkdir(dirname(path), { recursive: true });
    await writeFile(path, bytes);
  }
  git(dir, "add", "--all");
  git(dir, "commit", "-qm", "Initial");
  const first = await commit(files, null, "Initial", author, epoch);
  assert.equal(first.tree, git(dir, "rev-parse", "HEAD^{tree}"));
  assert.equal(first.head, git(dir, "rev-parse", "HEAD"));
  files.delete("src0.ts");
  files.set("src/page.ts", text("// Edit\n"));
  const repo = await commit(
    files,
    first,
    "Edited\n\nDetails",
    author,
    epoch + 1,
  );
  const data = await bundle(repo);
  const shuffled = structuredClone(repo);
  shuffled.objects = new Map([...shuffled.objects].reverse());
  assert.deepEqual(await bundle(shuffled), data);
  const archive = join(tmp, "project.bundle");
  await writeFile(archive, data);
  git(tmp, "clone", "-q", archive, clone);
  git(clone, "fsck", "--strict", "--full");
  assert.equal(git(clone, "branch", "--show-current"), "main");
  assert.equal(git(clone, "status", "--porcelain"), "");
  assert.equal(git(clone, "rev-parse", "HEAD"), repo.head);
  assert.equal(git(clone, "rev-parse", "HEAD^"), first.head);
  for (const [name, bytes] of files)
    assert.deepEqual(new Uint8Array(await readFile(join(clone, name))), bytes);
});
