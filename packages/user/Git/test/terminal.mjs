// Run the Git Wasm plugin and its terminal view with an isolated test identity.
// Native Git creates and checks interoperability fixtures only. The CLI is
// given no Git executable on PATH, no real account, and no signing material.
import { strict as assert } from "node:assert";
import { execFileSync } from "node:child_process";
import { mkdtemp, mkdir, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { bundle, commit } from "../engine/git.mjs";

const [cli, site, api = "http://psibase.localhost:1", proxy] = process.argv.slice(2);
if (!cli || !site)
  throw Error("node test/terminal.mjs CLPSI GIT_SITE [LOCAL_API UNIX_SOCKET]");
const home = await mkdtemp(join(tmpdir(), "git-command-"));
try {
  const repo = join(home, "checkout");
  await mkdir(repo);
  const login = async (user) => writeFile(
    join(home, "session.json"),
    JSON.stringify({ api, chain: "b".repeat(64), user, token: "test-only" }),
  );
  const invoke = (...args) => execFileSync(resolve(cli), [
    "--local", ...(proxy ? ["--proxy", "unix:" + resolve(proxy)] : []),
    "-a", api, "--dev", "git=" + resolve(site), ...args,
  ], {
    env: { ...process.env, CLPSI_HOME: home, PATH: "" },
    cwd: home, encoding: "utf8", stdio: "pipe", timeout: 20000,
  }).trim();
  const cmd = (...args) => invoke("git", ...args);
  const git = (...args) => execFileSync("git", [
    "-c", "user.name=Git Test", "-c", "user.email=git@example.test",
    "-c", "commit.gpgsign=false", "-c", "core.hooksPath=/dev/null", ...args,
  ], {
    cwd: repo, encoding: "utf8", stdio: "pipe",
    env: { PATH: process.env.PATH, HOME: home, GIT_CONFIG_NOSYSTEM: "1" },
  }).trim();
  await login("alice");
  assert.match(cmd("help"), /git save/);
  for (const key of ["key", "public-key"]) {
    assert.throws(() => cmd(key), /Open Git in Home/);
  }
  cmd("create", "test");
  assert.deepEqual(JSON.parse(cmd("grant", "test", "pside", "read")).grants, { pside: "read" });
  assert.deepEqual(JSON.parse(cmd("grant", "test", "pside", "none")).grants, {});
  const first = await commit(new Map([["README.md", new TextEncoder().encode("Hello")]]), null, "First", "Test");
  await writeFile(join(home, "browser.bundle"), await bundle(first));
  assert.ok(cmd("save", "test", "browser.bundle").includes(first.head));
  assert.match(cmd("history", "test"), /First/);
  assert.match(invoke("open", "git", "--private", "--headless", "--keys", "until:test Enter until:First"), /First/);
  cmd("fetch", "test", "-o", "export.bundle");
  git("init", "-b", "main");
  git("bundle", "verify", "../export.bundle");
  git("fetch", "../export.bundle", "refs/heads/main");
  assert.equal(git("rev-parse", "FETCH_HEAD"), first.head);
  git("reset", "--hard", "FETCH_HEAD");
  assert.equal(git("show", "HEAD:README.md"), "Hello");
  git("switch", "-c", "topic/1");
  for (let i = 0; i < 4; ++i) {
    await writeFile(join(repo, "README.md"), "Many lines\n".repeat(2000) + i);
    git("commit", "-am", "Step " + i);
  }
  const tip = git("rev-parse", "HEAD");
  git("bundle", "create", "../native.bundle", "topic/1");
  assert.ok(cmd("save", "test", "--branch", "topic/1", "native.bundle").includes(tip));
  cmd("fetch", "test", "--branch", "topic/1", "-o", "topic.bundle");
  git("bundle", "verify", "../topic.bundle");
  assert.equal(git("bundle", "list-heads", "../topic.bundle", "HEAD"), tip + " HEAD");
  git("branch", "-f", "main", "HEAD");
  git("bundle", "create", "../updated.bundle", "main");
  const corrupt = await readFile(join(home, "updated.bundle"));
  corrupt[corrupt.length - 1] ^= 1;
  await writeFile(join(home, "bad.bundle"), corrupt);
  assert.throws(() => cmd("save", "test", "bad.bundle"), /checksum/);
  assert.ok(cmd("history", "test").includes("main  " + first.head));
  assert.ok(cmd("save", "test", "updated.bundle").includes(tip));
  assert.throws(() => cmd("save", "test", "browser.bundle"), /fast-forward/);
  assert.ok(cmd("history", "test").includes("main  " + tip));
  await login("bob");
  assert.equal(cmd("repositories"), "");
  console.log("PASS Git terminal view, browser and native bundles, branches, fast-forward, corruption and account isolation");
} finally {
  await rm(home, { recursive: true, force: true });
}
