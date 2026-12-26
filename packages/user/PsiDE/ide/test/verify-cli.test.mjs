import { test } from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtemp, rm, writeFile, symlink, readFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import "../sdk/jszip.js";
import { home, createTree, readTree } from "../host.mjs";
import { createProject } from "../project.mjs";
import { fingerprint } from "../files.mjs";

const cli = (...args) =>
  spawnSync(process.execPath, [join(home, "pside.mjs"), ...args], {
    encoding: "utf8",
    timeout: 45000,
  });
const verify = (path, expected = 0, ...opts) => {
  const run = cli("verify", path, "--report", "json", ...opts);
  assert.equal(
    run.status,
    expected,
    run.stderr + " " + run.stdout.slice(0, 400),
  );
  const report = JSON.parse(run.stdout);
  assert.equal(report.ok, expected === 0, report.summary);
  return report;
};
async function project(t) {
  const temp = await mkdtemp(join(tmpdir(), "pside-verify-"));
  t.after(() => rm(temp, { force: true, recursive: true }));
  const dir = join(temp, "source"),
    output = join(temp, "bundle");
  const files = await createProject("sample");
  files.delete("pside.lock");
  await createTree(dir, files);
  const run = cli("build", dir, "--release", "--out", output);
  assert.equal(run.status, 0, run.stderr);
  return { temp, dir, output, files };
}
test("unlocked source-bearing CLI build is verifiable without Git and identical in a ZIP", async (t) => {
  const { temp, dir, output, files } = await project(t),
    bundle = await readTree(output);
  assert(!bundle.has("source/pside.lock"));
  await assert.rejects(readFile(output + ".pside.json"), { code: "ENOENT" });
  const report = verify(output);
  assert.equal(report.status, "verified");
  assert.equal(report.locked, false);
  assert.equal(report.source, await fingerprint(files));
  assert.equal(report.bundle, await fingerprint(bundle));
  const standard = join(temp, "default");
  const run = cli("build", dir, "--out", standard);
  assert.equal(run.status, 0, run.stderr);
  assert.equal(await fingerprint(await readTree(standard)), report.bundle);
  const archive = join(temp, "release.zip");
  const zip = new globalThis.JSZip();
  for (const [path, data] of bundle)
    zip.file(path, data, { createFolders: false });
  const data = await zip.generateAsync({
    type: "uint8array",
    compression: "DEFLATE",
  });
  await writeFile(archive, data);
  assert.deepEqual(verify(archive), report);
  data[78] ^= 1;
  await writeFile(archive, data);
  assert.equal(verify(archive, 1).status, "unavailable");
});
test("the CLI refuses tampering, links and hidden files without executing the app", async (t) => {
  const { output } = await project(t);
  const file = join(output, "site/app.js");
  await writeFile(file, 'throw Error("This is never evaluated")');
  const mismatch = verify(output, 1);
  assert.equal(mismatch.status, "mismatch");
  assert(
    mismatch.files.find(
      (f) => f.path === "site/app.js" && f.status === "changed",
    ),
  );
  await symlink("app.js", join(output, "site/alias.js"));
  assert.equal(verify(output, 1).status, "unavailable");
  await rm(join(output, "site/alias.js"));
  await writeFile(join(output, ".hidden"), "extra");
  assert.equal(verify(output, 1).status, "unavailable");
});
test("an account read needs an explicit public network and cannot be used to sign", () => {
  assert.equal(verify("@sample", 1).status, "unavailable");
  assert.equal(
    verify("@sample", 1, "--network", "http://example.invalid/with/path")
      .status,
    "unavailable",
  );
  const run = cli("verify", "@sample", "--sign", "no.key");
  assert.equal(run.status, 1);
});
