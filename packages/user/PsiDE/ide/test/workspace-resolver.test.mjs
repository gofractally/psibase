import test from "node:test";
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdtempSync, mkdirSync, readFileSync, writeFileSync, symlinkSync, rmSync, existsSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { fingerprint } from "../files.mjs";
import { resolveWorkspace } from "../workspace-resolver.mjs";

const commit = "a".repeat(40);
const project = (name, options = {}) => ({ name, repo: "apps", path: name, commit, ...options });
const spec = (...projects) => ({ format: 1, projects });
const source = (...names) => ({
  commit, files: new Map(names.map(path => [path, new Uint8Array([0, 1, 255])])),
});
const read = () => source("index.ts");

test("diamond, duplicate projects and repeated tree aliases resolve once in stable order", async () => {
  const input = spec(
    project("app", { build: ["right", "left"] }),
    project("right", { build: ["lib"] }), project("left", { build: [{ name: "lib", commit }] }),
    project("lib"), project("lib"), project("alias", { path: "lib" }),
  );
  let reads = 0;
  const { files, lock } = await resolveWorkspace(input, () => { reads++; return read(); });
  assert.equal(reads, 4);
  assert.equal(files.size, 5);
  assert.deepEqual(lock.buildOrder, ["alias", "lib", "left", "right", "app"]);
  assert.equal(lock.projects.at(-1).hash, await fingerprint(read().files));
  assert.deepEqual((await resolveWorkspace(spec(...input.projects.reverse()), read)).lock, lock);
  assert.deepEqual((await resolveWorkspace(lock, read)).lock, lock);
});

test("runtime loops, including a return edge to a build dependency, allow a valid source order", async () => {
  const { lock } = await resolveWorkspace(spec(
    project("app", { build: ["lib"], runtime: ["tokens"] }), project("lib", { runtime: ["app"] }),
    project("x", { runtime: ["y"] }), project("y", { runtime: ["x"] }),
  ), read);
  assert.deepEqual(lock.buildOrder, ["lib", "app", "x", "y"]);
  assert.deepEqual(lock.runtimeCycles, [["app", "lib"], ["x", "y"]]);
});

test("reject cycles, missing sources and incompatible or floating pins before any reads", async () => {
  const a = project("a", { build: ["b"] });
  for (const [input, message] of [
    [spec(a, project("b", { build: ["a"] })), /Build cycle/],
    [spec(a), /Missing pinned/],
    [spec(project("a", { commit: undefined })), /Unpinned/],
    [spec(project("a", { commit: "main" })), /Invalid commit/],
    [spec(project("a"), project("a", { repo: "moved" })), /Conflicting source/],
    [spec(project("a"), project("b", { build: [{ name: "a", commit: "b".repeat(40) }] })), /Incompatible commit/],
    [spec(project("a", { hash: "0".repeat(64) }), project("a", { hash: "1".repeat(64) })), /Incompatible hash/],
    [spec(project("a", { path: "../other" })), /Invalid project path/],
    [spec(project("a", { repo: "https://other" })), /repository name/],
  ]) await assert.rejects(resolveWorkspace(input, () => assert.fail("unexpected read")), message);
});

test("reject incorrect revisions, mismatched source bytes and unsafe or ambiguous paths", async () => {
  const input = spec(project("a"));
  await assert.rejects(resolveWorkspace(input, () => ({ ...read(), commit: "b".repeat(40) })), /wrong Git/);
  await assert.rejects(resolveWorkspace(spec(project("a", { hash: "0".repeat(64) })), read), /hash mismatch/);
  for (const paths of [["../etc"], ["a/.env"], ["x.pem"], ["A.txt", "a.txt"], ["f", "f/child"], ["é", "e\u0301"]])
    await assert.rejects(resolveWorkspace(input, () => source(...paths)), /Invalid|Conflicting/);
});

test("CLI reads pinned Git objects from standalone and umbrella repos without checkout, hooks or overwrites", async t => {
  const root = mkdtempSync(join(tmpdir(), "psi-workspace-"));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const standalone = join(root, "single"), apps = join(root, "mono"), out = join(root, "out");
  const manifest = join(root, "workspace.json");
  function git(cwd, ...args) {
    return execFileSync("git", ["-c", "core.hooksPath=/dev/null", "-c", "user.name=Fixture", "-c", "user.email=test@example.invalid", ...args], {
      cwd, env: { PATH: process.env.PATH, GIT_CONFIG_NOSYSTEM: "1", GIT_CONFIG_GLOBAL: "/dev/null" },
    }).toString().trim();
  }
  function save(dir) {
    git(dir, "add", ".");
    git(dir, "commit", "-qm", "test");
    return git(dir, "rev-parse", "HEAD");
  }
  for (const repo of [standalone, apps]) { mkdirSync(repo); git(repo, "init", "-q"); }
  const binary = Buffer.from([0, 255, 10, 128]);
  writeFileSync(join(standalone, "data.bin"), binary);
  writeFileSync(join(standalone, ".gitignore"), "target/");
  const head = save(standalone);
  mkdirSync(join(apps, "a"));
  mkdirSync(join(apps, "b"));
  writeFileSync(join(apps, "a", "main.js"), "old");
  writeFileSync(join(apps, "b", "build.sh"), "touch SENTINEL", { mode: 0o755 });
  const old = save(apps);
  writeFileSync(join(apps, "a", "main.js"), "new");
  symlinkSync("../a/main.js", join(apps, "b", "link"));
  const unsafe = save(apps);
  writeFileSync(join(apps, "a", "main.js"), "dirty");
  const hash = await fingerprint(new Map([["data.bin", binary]]));
  const input = spec(project("a", { commit: old, build: ["b"] }), project("b", { commit: old }),
    { name: "lib", repo: "lib", hash });
  const run = (dest, json = input) => {
    writeFileSync(manifest, JSON.stringify(json));
    const cli = fileURLToPath(new URL("../workspace-cli.mjs", import.meta.url));
    const output = execFileSync(process.execPath, [cli, manifest, "--repo", "apps=" + apps, "--repo", "lib=" + standalone, "--out", dest],
      { cwd: root, stdio: "pipe" });
    return JSON.parse(output);
  };
  const lock = run(out);
  assert.equal(lock.projects.at(-1).commit, head);
  assert.deepEqual(JSON.parse(readFileSync(join(out, "workspace.lock"))), lock);
  assert.equal(readFileSync(join(out, "projects/a/main.js"), "utf8"), "old");
  assert.equal(readFileSync(join(apps, "a/main.js"), "utf8"), "dirty");
  assert.deepEqual(readFileSync(join(out, "projects/lib/data.bin")), binary);
  assert(!existsSync(join(root, "SENTINEL")));
  assert.throws(() => run(out), /EEXIST/);
  assert.throws(() => run(out + "2", spec(project("b", { commit: unsafe }))), /symlink/);
  assert(!existsSync(out + "2"));
});
