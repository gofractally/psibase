// node test/tickets-jobs-benchmark.mjs SDK_DIR BROWSER_RESULTS OUT_DIR
//   [--jobs 1,2,4,8,12,18,auto] [--languages rust,cpp] [--modes build,verify]
// BROWSER_RESULTS is the directory produced by tickets-lto-benchmark.mjs.
// Runs are serial unless distinct subsets are launched in separate processes.
// Rerun the same command to resume. Keep OUT_DIR outside the SDK and projects.
// CLPSI_BIN overrides SDK_DIR/bin/clpsi. Use --browser-wait SECONDS to change
// how long the runner waits for a concurrent editor export (default 1200).
import assert from "node:assert/strict";
import { execFile, spawn } from "node:child_process";
import { createHash } from "node:crypto";
import { once } from "node:events";
import { mkdir, mkdtemp, readdir, readFile, rename, unlink, writeFile } from "node:fs/promises";
import { availableParallelism, totalmem } from "node:os";
import { join, resolve } from "node:path";
import { setTimeout as wait } from "node:timers/promises";
import { pathToFileURL } from "node:url";
import { parseArgs, promisify } from "node:util";
import { fullTree, compareFiles, pack, parseJobs } from "./tickets-benchmark-files.mjs";

const { positionals, values } = parseArgs({
  allowPositionals: true,
  options: {
    jobs: { type: "string", default: "1,2,4,8,12,18,auto" },
    languages: { type: "string", default: "rust,cpp" },
    modes: { type: "string", default: "build,verify" },
    "browser-wait": { type: "string", default: "1200" },
  },
});
assert.equal(positionals.length, 3, "Expected SDK_DIR BROWSER_RESULTS OUT_DIR");
const [sdkDir, referenceDir, out] = positionals.map((p) => resolve(p));
const jobs = values.jobs.split(",").map((n) => n === "auto" ? n : Number(n));
const languages = values.languages.split(","), modes = values.modes.split(",");
const timeout = Number(values["browser-wait"]) * 1000;
assert(jobs.every((n) => n === "auto" || (Number.isInteger(n) && n >= 1 && n <= 256)));
assert(languages.every((l) => l === "rust" || l === "cpp"));
assert(modes.every((m) => m === "build" || m === "verify"));
assert(Number.isSafeInteger(timeout) && timeout >= 0);
const load = (name) => import(pathToFileURL(join(sdkDir, name + ".mjs")).href);
const { unpack } = await load("archive");
const { fingerprint } = await load("files");
const cli = resolve(process.env.CLPSI_BIN || join(sdkDir, "bin/clpsi"));
const cases = join(out, "cases");
const hash = (bytes) => createHash("sha256").update(bytes).digest("hex");
const cliSha256 = hash(await readFile(cli));
const json = async (p) => JSON.parse(await readFile(p, "utf8"));
const save = (p, x) => writeFile(p, JSON.stringify(x, null, 2) + "\n");
const identity = {
  node: process.version, cliSha256,
  sdk: (await json(join(sdkDir, "sdk/cargo.lock"))).sdk,
  platform: process.platform + "-" + process.arch,
  cores: availableParallelism(), memoryBytes: totalmem(),
};
await mkdir(cases, { recursive: true });

// clpsi launches Node as a direct child. Compiler threads share that process,
// so one RSS sample includes all workers without adding the same pages twice.
// Polling gives a lower bound on peak RSS. Exclude clpsi, the benchmark and ps.
const ps = promisify(execFile);
const sampleMs = 200;
async function measure(args, dir) {
  const start = performance.now();
  const child = spawn(cli, ["pside", ...args], {
    env: {
      ...process.env,
      CLPSI_HOME: join(dir, "home"),
      CLPSI_VAULT_WASM: join(sdkDir, "bin/vault.wasm"),
      PSIDE_CACHE_DIR: join(dir, "cache"),
    },
    stdio: ["ignore", "pipe", "pipe"],
  });
  let stdout = "", stderr = "", timer, stopped = false;
  child.stdout.setEncoding("utf8").on("data", (txt) => { stdout += txt; });
  child.stderr.setEncoding("utf8").on("data", (txt) => { stderr += txt; });
  let peakRssBytes = null, rssSamples = 0, pid;
  async function sample() {
    try {
      const flags = pid ? ["-p", pid] : ["-ax"];
      const { stdout } = await ps("/bin/ps", [...flags, "-o", "pid=,ppid=,rss="]);
      for (const line of stdout.trim().split("\n")) {
        const [id, parent, rss] = line.trim().split(/\s+/);
        if (Number(parent) !== child.pid || !(Number(rss) > 0)) continue;
        pid = id;
        peakRssBytes = Math.max(peakRssBytes ?? 0, Number(rss) * 1024);
        rssSamples++;
      }
    } catch {
      // A short-lived child can exit before ps runs. Rediscover the PID.
      pid = undefined;
    }
    if (!stopped) timer = setTimeout(sample, sampleMs);
  }
  const monitor = ["darwin", "linux"].includes(process.platform);
  if (monitor) void sample();
  let status;
  try {
    status = await once(child, "close");
  } finally {
    stopped = true;
    clearTimeout(timer);
  }
  const elapsedMs = Math.round(performance.now() - start);
  await writeFile(join(dir, "stdout.log"), stdout);
  await writeFile(join(dir, "stderr.log"), stderr);
  assert.equal(status[0], 0, (stderr || stdout || String(status[1])).slice(-1400));
  if (monitor) assert(rssSamples, "No compiler RSS samples. Check /bin/ps.");
  return { stdout, stats: { elapsedMs, peakRssBytes, rssSamples, sampleMs } };
}

async function waitForZip(path) {
  const until = Date.now() + timeout;
  for (;;) {
    try {
      return await readFile(path);
    } catch (e) {
      if (e.code !== "ENOENT" || Date.now() >= until) throw e;
      await wait(1000);
    }
  }
}

async function reference(language) {
  const dir = join(referenceDir, language);
  const zip = await waitForZip(join(dir, "browser.zip"));
  const files = await unpack(zip);
  const project = await fullTree(join(dir, "project"));
  const snapshot = new Map(), outputs = new Map();
  for (const [name, data] of files) {
    if (name.startsWith("source/")) snapshot.set(name.slice(7), data);
    else outputs.set(name, data);
  }
  compareFiles(project, snapshot);
  assert.equal(JSON.parse(project.get("pside.json")).implementation, language);
  assert.equal(JSON.parse(project.get("pside.lock")).sdk, identity.sdk);
  return {
    zip, files, outputs,
    proof: {
      bundle: await fingerprint(files),
      source: await fingerprint(project),
      files: files.size,
      zipBytes: zip.length,
      zipSha256: hash(zip),
      verifiedOutputs: outputs.size,
    },
  };
}

async function compareBuild(dir, stdout, ref) {
  assert.match(stdout, /Cache  Clean build/);
  assert.doesNotMatch(stdout, /Cache  Hit|Reusing the unchanged/);
  const files = await fullTree(join(dir, "release"));
  compareFiles(files, ref.files);
  const digest = await fingerprint(files);
  assert.equal(digest, ref.proof.bundle);
  assert.equal(stdout.match(/Release ([a-f0-9]{64})/)?.[1], digest);
  const zip = await pack(sdkDir, files);
  assert(zip.equals(ref.zip), "Canonical clpsi ZIP differs from PsiDE");
  await writeFile(join(dir, "cli.zip"), zip);
  const jobs = parseJobs(stdout);
  assert(jobs, "Missing compiler job telemetry");
  return jobs;
}

async function compareVerify(stdout, ref) {
  const r = JSON.parse(stdout);
  assert(r.ok && r.locked && r.status === "verified" && r.errors.length === 0);
  assert.equal(r.sdk, identity.sdk);
  assert.equal(r.source, ref.proof.source);
  assert.equal(r.release, await fingerprint(ref.outputs));
  assert.equal(r.bundle, ref.proof.bundle);
  assert.equal(r.counts.matched, ref.outputs.size);
  assert.equal(r.counts.unverified + r.counts.changed, 0);
  const remaining = new Set(ref.outputs.keys());
  for (const f of r.files) {
    assert(remaining.delete(f.path), "Unexpected verify output " + f.path);
    assert.equal(f.status, "match");
    assert.equal(f.expected, f.actual);
    assert.equal(f.actual, hash(ref.outputs.get(f.path)));
  }
  assert.equal(remaining.size, 0, "Verify omitted outputs");
  return r.jobs;
}

// Individual attempt directories are published atomically. Concurrent
// invocations may finish distinct runs between reading and writing the index.
// Re-scan until all completed cases are represented, including on resume.
async function index() {
  for (;;) {
    const names = (await readdir(cases)).sort();
    const rows = await Promise.all(names.map((name) => json(join(cases, name, "result.json"))));
    const temp = join(out, ".results-" + process.pid);
    await save(temp, rows);
    await rename(temp, join(out, "results.json"));
    if ((await readdir(cases)).length === rows.length) break;
  }
}

// An interrupted benchmark may leave a stale marker. Signal 0 only checks
// whether its owner exists. Never signal or terminate another benchmark.
async function claim(lock) {
  const take = () => writeFile(lock, String(process.pid), { flag: "wx" });
  try {
    return await take();
  } catch (e) {
    if (e.code !== "EEXIST") throw e;
  }
  const owner = Number(await readFile(lock, "utf8"));
  assert(Number.isSafeInteger(owner) && owner > 0, "Benchmark initializing: " + lock);
  try {
    process.kill(owner, 0);
  } catch (e) {
    if (e.code !== "ESRCH") throw e;
    await unlink(lock);
    return take();
  }
  throw Error("Benchmark is running in process " + owner + ": " + lock);
}

async function run(language, jobs, mode) {
  const label = [language, jobs, mode].join("-");
  const dest = join(cases, label);
  const runId = { language, jobs, mode, ...identity };
  const lock = join(out, "." + label + ".running");
  await claim(lock);
  try {
    const previous = await json(join(dest, "result.json")).catch((err) => {
      if (err.code !== "ENOENT") throw err;
    });
    if (previous) {
      const { proof } = await reference(language);
      for (const [key, value] of Object.entries({ ...runId, ...proof }))
        assert.equal(previous[key], value, "Inputs changed, use a new results directory");
      console.log(label, "already measured");
      return;
    }
    const dir = await mkdtemp(join(out, "." + label + "-"));
    console.log(new Date().toISOString(), label, dir);
    const inputs = join(referenceDir, language);
    const args = [mode, "--sdk", sdkDir];
    if (jobs !== "auto") args.push("-j", String(jobs));
    const verify = mode === "verify";
    const ref = verify ? await reference(language) : null;
    if (verify) args.push("--report", "json", join(inputs, "browser.zip"));
    else args.push("--clean", "--out", join(dir, "release"), join(inputs, "project"));
    const { stdout, stats } = await measure(args, dir);
    // Let a clean build run in parallel with exporting its reference from PsiDE.
    const expected = ref ?? await reference(language);
    const { limit, peak, fallbacks } = verify
      ? await compareVerify(stdout, expected)
      : await compareBuild(dir, stdout, expected);
    assert(Number.isInteger(limit) && limit > 0);
    if (jobs !== "auto") assert.equal(limit, jobs, "Wrong -j limit");
    assert(Number.isInteger(peak) && peak > 0 && peak <= limit, "Invalid peak concurrency");
    assert.equal(fallbacks, 0, "Compiler silently fell back to serial execution");
    const row = { ...runId, ...stats, limit, peak, fallbacks, ...expected.proof };
    await save(join(dir, "result.json"), row);
    await rename(dir, dest);
    console.log(label, stats.elapsedMs, "ms", "limit", limit, "peak", peak,
      "RSS bytes", stats.peakRssBytes, "matched", expected.proof.bundle);
  } finally {
    await unlink(lock);
  }
}

await index();
for (const n of jobs) {
  for (const language of languages) {
    for (const mode of modes) {
      await run(language, n, mode);
      await index();
    }
  }
}
