// Run against a matching native host with a prepared SDK. Each call starts a
// separate process. Use a private cache so the test cannot clear a user's data.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtemp, readdir, rm, stat, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createProject } from "../project.mjs";
import { createTree, home, readTree } from "../host.mjs";
import { fingerprint } from "../files.mjs";

const cli = process.env.PSIDK_VERIFY_BIN || join(home, "../psidk");
const root = await mkdtemp(join(tmpdir(), "pside-cli-"));
const cache = join(root, "cache");
const dir = join(cache, "psidk-objects-v1");
function invoke(...args) {
  const capture = { ...process.env, WASM_TOOLKIT_CACHE_DIR: cache };
  const child = spawnSync(cli, [...args], {
    env: capture,
    encoding: "utf8",
    stdio: ["ignore", "pipe", "pipe"],
  });
  if (child.error) throw child.error;
  assert.equal(child.status, 0, child.stderr + child.stdout);
  return child;
}
const run = (...args) => invoke(...args)[args[0] === "build" ? "stderr" : "stdout"];
async function usage() {
  return Promise.all(
    (await readdir(dir)).sort().map(async (name) => {
      const entry = await stat(join(dir, name), { bigint: true });
      return [name, entry.mtimeNs, entry.size];
    }),
  );
}
try {
  for (const language of ["rust", "cpp"]) {
    const project = join(root, language);
    await createTree(project, await createProject("demo", language));
    const build = (suffix, ...opts) =>
      run("build", project, "--out", project + suffix, ...opts);
    assert.match(build("-cold"), /Cache  Miss/);
    assert.match(build("-warm"), /Cache  Hit/);
    const before = await usage();
    assert.ok(before.length);
    assert.match(build("-clean", "--clean"), /Cache  Clean build/);
    const report = JSON.parse(
      run("verify", project + "-warm", "--report", "json"),
    );
    assert.equal(report.ok, true, report.summary);
    assert.deepEqual(
      await usage(),
      before,
      "Clean or Verify touched persistent artifacts",
    );
    // Both agent operations write their trace to stderr.
    for (const tool of ["build", "test"]) {
      const { stdout, stderr } = invoke(
        "agent",
        "--tool",
        tool,
        "--project",
        project,
      );
      const result = JSON.parse(stdout);
      assert.match(stderr, /Cache  Hit/);
      assert.equal(result.ok, true, result.message);
      const after = await usage();

      assert.equal(after.length, before.length);
    }
    for (const [name] of await usage())
      await writeFile(join(dir, name), "corrupt");
    assert.match(build("-repair"), /Cache  Miss/);
    assert.match(build("-clear", "--clear-cache"), /Cache  Miss/);
    const reference = await fingerprint(await readTree(project + "-cold"));
    for (const suffix of ["-warm", "-clean", "-repair", "-clear"])
      assert.equal(
        await fingerprint(await readTree(project + suffix)),
        reference,
      );
    console.log(
      language,
      "cold, warm, clean, Verify, AI, corruption and clear passed",
    );
  }
} finally {
  await rm(root, { recursive: true, force: true });
}
