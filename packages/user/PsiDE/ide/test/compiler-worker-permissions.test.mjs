import test from "node:test";
import assert from "node:assert/strict";
import { execFile } from "node:child_process";
import { copyFile, mkdir, mkdtemp, realpath, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { promisify } from "node:util";

test("the restricted SDK worker receives no project, staging or ambient access", {
  skip: !process.allowedNodeEnvironmentFlags.has("--permission"),
}, async t => {
  const root = await mkdtemp(join(await realpath(tmpdir()), "pside-worker-"));
  t.after(() => rm(root, { recursive: true, force: true }));
  const [sdk, project, staging] = ["sdk", "project", "staging"].map(p => join(root, p));
  for (const dir of [sdk, project, staging]) await mkdir(dir, { mode: 0o700 });

  // Keep the production launcher. Only the worker entry is a probe, located
  // in the trusted SDK directory, separate from both input and output.
  await copyFile(new URL("../build-jobs.mjs", import.meta.url), join(sdk, "build-jobs.mjs"));
  await writeFile(join(sdk, "rustc-job.mjs"), `
    import { parentPort } from "node:worker_threads";
    parentPort.once("message", ({ source, output }) => {
      const p = process.permission;
      parentPort.postMessage({
        sdkRead: p?.has("fs.read", import.meta.filename),
        sourceRead: p?.has("fs.read", source),
        stageWrite: p?.has("fs.write", output),
        child: p?.has("child"), addon: p?.has("addon"), worker: p?.has("worker"),
        inherited: "PSIDE_TEST_SENTINEL" in process.env,
      });
    });
  `);
  const source = join(project, "source.rs");
  await writeFile(source, "// Fixture input");
  const { stdout } = await promisify(execFile)(process.execPath, [
    "--permission", "--allow-worker", "--allow-fs-read=" + sdk,
    "--allow-fs-read=" + project, "--allow-fs-write=" + staging,
    "--input-type=module", "-e", `
      import assert from "node:assert/strict";
      import { isolatedJob } from "./build-jobs.mjs";
      const [source, output] = process.argv.slice(1);
      assert(process.permission.has("fs.read", source));
      assert(process.permission.has("fs.write", output));
      assert(process.env.PSIDE_TEST_SENTINEL);
      console.log(JSON.stringify(await isolatedJob({ source, output })));
    `, source, join(staging, "service.wasm"),
  ], { cwd: sdk, env: { PSIDE_TEST_SENTINEL: "present" }, timeout: 30_000 });
  assert.deepEqual(JSON.parse(stdout), {
    sdkRead: true, sourceRead: false, stageWrite: false,
    child: false, addon: false, worker: false, inherited: false,
  });
});
