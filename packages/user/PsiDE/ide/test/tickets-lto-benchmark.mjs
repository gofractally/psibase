// node test/tickets-lto-benchmark.mjs SDK_DIR NEW_RESULTS_DIR [rust|cpp]
// SDK_DIR is a trusted prepared ide/ folder. Uses only loopback, Chromium,
// clpsi and the SDK's own built-in Tickets example, without signing or publishing.
// PLAYWRIGHT_CORE and CHROME select external installs. CLPSI_BIN overrides bin/clpsi.
// PSIDE_TEST_ENGINE=webkit uses WebKit instead. WEBKIT may override its executable.
// Serial wall times include the CLI process or editor build action up to success,
// excluding the browser launch, project import, ZIP export and byte comparisons.
import { strict as assert } from "node:assert";
import { createHash } from "node:crypto";
import { spawn } from "node:child_process";
import { createRequire } from "node:module";
import { mkdir, readdir, readFile, writeFile } from "node:fs/promises";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

const [sdkArg, destArg, which, ...extra] = process.argv.slice(2);
assert(
  sdkArg &&
    destArg &&
    !extra.length &&
    (!which || ["rust", "cpp"].includes(which)),
  "Expected SDK_DIR NEW_RESULTS_DIR [rust|cpp].",
);
const sdk = resolve(sdkArg),
  out = resolve(destArg);
const variants = which ? [which] : ["rust", "cpp"];
const load = (name) => import(pathToFileURL(join(sdk, name + ".mjs")).href);
const { serve, readTree, createTree } = await load("host");
const { selectImplementation } = await load("app-view");
const { unpack } = await load("archive");
const { fingerprint } = await load("files");
const browserEngine = process.env.PSIDE_TEST_ENGINE || "chromium";
assert(["chromium", "webkit"].includes(browserEngine));
const isWebKit = browserEngine === "webkit";
const browserName = isWebKit ? "WebKit" : "Chromium";
const playwright = createRequire(
  process.env.PLAYWRIGHT_CORE
    ? resolve(process.env.PLAYWRIGHT_CORE, "package.json")
    : import.meta.url,
)("playwright-core");
const sha256 = (bytes) => createHash("sha256").update(bytes).digest("hex");
const elapsed = (start) => Math.round(performance.now() - start);
const save = (p, value) => writeFile(p, JSON.stringify(value, null, 2) + "\n");
const base = (lang) => join(out, lang);

async function cli(lang) {
  const dir = base(lang),
    project = join(dir, "project");
  const files = await readTree(join(sdk, "examples/tickets"));
  selectImplementation(files, lang);
  await createTree(project, files);
  console.log(lang, "clpsi clean build");
  const start = performance.now();
  const child = spawn(
    process.env.CLPSI_BIN || join(sdk, "bin/clpsi"),
    [
      "pside",
      "build",
      "--clean",
      "--sdk",
      sdk,
      "--out",
      join(dir, "cli"),
      project,
    ],
    {
      env: {
        ...process.env,
        CLPSI_HOME: join(dir, "test-home"),
        CLPSI_VAULT_WASM: join(sdk, "bin/vault.wasm"),
        PSIDE_CACHE_DIR: join(dir, "test-cache"),
      },
      stdio: ["ignore", "pipe", "pipe"],
    },
  );
  let log = "";
  for (const stream of [child.stdout, child.stderr])
    stream.on("data", (chunk) => {
      log += chunk;
    });
  const code = await new Promise((ok, fail) => {
    child.on("error", fail);
    child.on("close", ok);
  });
  const ms = elapsed(start);
  await writeFile(join(dir, "cli.log"), log);
  assert.equal(code, 0, log.slice(-1000));
  assert.match(log, /Cache  Clean build/);
  assert.doesNotMatch(log, /Cache  Hit/);
  const hash = log.match(/Release ([a-f0-9]{64})/)?.[1];
  assert(hash, "Missing clpsi release fingerprint");
  console.log(lang, "clpsi", ms, "ms", hash);
  await save(join(dir, "cli.json"), { ms, hash });
}

// The editor's release container has fixed metadata. Repack clpsi's directory
// independently and compare the whole ZIP in addition to each uncompressed file.
async function pack(files) {
  await import(pathToFileURL(join(sdk, "sdk/jszip.js")).href);
  const zip = new globalThis.JSZip();
  for (const path of [...files.keys()].sort())
    zip.file(path, files.get(path), {
      date: new Date("2000-01-01T00:00:00Z"),
      createFolders: false,
      unixPermissions: 0o100644,
    });
  return zip.generateAsync({
    type: "nodebuffer",
    compression: "STORE",
    platform: "UNIX",
  });
}

async function browser(lang) {
  const dir = base(lang);
  const server = await serve({ port: 0 });
  let engine, page;
  try {
    const origin = "http://127.0.0.1:" + server.address().port;
    engine = await playwright[browserEngine].launch({
      executablePath: isWebKit ? process.env.WEBKIT : process.env.CHROME,
    });
    const ctx = await engine.newContext({
      viewport: { width: 1450, height: 990 },
    });
    await ctx.addInitScript(() => {
      if (typeof ServiceWorkerContainer !== "undefined")
        ServiceWorkerContainer.prototype.register = async () => undefined;
    });
    await ctx.route("**/*", (route) =>
      new URL(route.request().url()).origin === origin &&
      route.request().method() === "GET"
        ? route.continue()
        : route.abort(),
    );
    if (ctx.routeWebSocket)
      await ctx.routeWebSocket("**/*", (socket) => socket.close());
    page = await ctx.newPage();
    const errors = [];
    page.on("pageerror", (e) => errors.push(e.message));
    page.on("dialog", (dialog) => {
      errors.push(dialog.message());
      dialog.dismiss().catch(() => {});
    });
    page.setDefaultTimeout(60000);
    await page.goto(origin);
    await page.waitForSelector("#state.ok");
    await page.setInputFiles("#directory", join(dir, "project"));
    await page.waitForSelector('#project:has(option[value^="user-"]:checked)');
    await page.click("#settings");
    console.log(lang, browserName + " clean build", engine.version());
    const start = performance.now();
    await page.click("#clean-build");
    await page.waitForSelector("#state.ok, #state.error", { timeout: 900000 });
    const ms = elapsed(start);
    const log = await page.textContent("#log");
    assert.equal(
      await page.locator("#state.error").count(),
      0,
      log.slice(-1200),
    );
    assert.match(log, /Cache  Clean build/);
    assert.doesNotMatch(log, /Cache  Hit|Reusing the unchanged/);
    console.log(lang, browserName, ms, "ms");
    const [file] = await Promise.all([
      page.waitForEvent("download"),
      page.click("#export"),
    ]);
    const zip = join(dir, "browser.zip");
    await file.saveAs(zip);
    const app = await unpack(await readFile(zip));
    await createTree(join(dir, "browser"), app);
    const modules = {};
    for (const [path, bytes] of app) {
      if (!path.endsWith(".wasm")) continue;
      assert(WebAssembly.validate(bytes), path);
      // Match the Data efficiency panel's browser CompressionStream exactly.
      const gzipBytes = await page.evaluate(async (data) => {
        const bytes = Uint8Array.from(atob(data), (c) => c.charCodeAt(0));
        const stream = new Blob([bytes])
          .stream()
          .pipeThrough(new CompressionStream("gzip"));
        return (await new Response(stream).arrayBuffer()).byteLength;
      }, Buffer.from(bytes).toString("base64"));
      modules[path] = {
        rawBytes: bytes.length,
        gzipBytes,
        sha256: sha256(bytes),
      };
    }
    assert.equal(Object.keys(modules).length, 5);
    assert.deepEqual(errors, []);
    await save(join(dir, "browser.json"), {
      ms,
      [browserEngine]: engine.version(),
      modules,
    });
  } finally {
    try {
      if (page && !page.isClosed())
        await writeFile(
          join(dir, "browser.log"),
          await page.textContent("#log", { timeout: 2000 }).catch(() => ""),
        );
    } finally {
      const closed = new Promise((done) => server.close(done));
      server.closeAllConnections();
      await Promise.all([closed, engine?.close()]);
    }
  }
}

// Avoid the project importer's ignore list when inspecting generated files.
async function fullTree(root, prefix = "", result = new Map()) {
  for (const entry of await readdir(join(root, prefix), {
    withFileTypes: true,
  })) {
    const name = prefix + entry.name;
    if (entry.isDirectory()) await fullTree(root, name + "/", result);
    else {
      assert(entry.isFile(), name);
      result.set(name, await readFile(join(root, name)));
    }
  }
  return result;
}

// The scheduler prints its cap for each parallel batch. This is a limit,
// not the number of workers actively compiling throughout the measurement.
async function parallelism(logPath) {
  const log = await readFile(logPath, "utf8");
  const limits = [...log.matchAll(/Up to (\d+) compiler workers/g)];
  return {
    workerLimit: Math.max(1, ...limits.map((match) => Number(match[1]))),
    serialFallback: log.includes("Compiler workers unavailable"),
  };
}

async function compare(lang) {
  const dir = base(lang);
  const a = await fullTree(join(dir, "cli")),
    b = await fullTree(join(dir, "browser"));
  const cliData = JSON.parse(await readFile(join(dir, "cli.json")));
  const browserData = JSON.parse(await readFile(join(dir, "browser.json")));
  const mismatches = [...new Set([...a.keys(), ...b.keys()])]
    .sort()
    .filter((k) => !a.has(k) || !b.has(k) || !a.get(k).equals(b.get(k)));
  assert.deepEqual(
    mismatches,
    [],
    "Mismatched files: " + mismatches.join(", "),
  );
  const source = await fullTree(join(dir, "project"));
  for (const [key, bytes] of source)
    assert(
      a.get("source/" + key)?.equals(bytes),
      "Changed source snapshot: " + key,
    );
  assert.equal(JSON.parse(source.get("pside.json")).implementation, lang);
  const release = await fingerprint(a);
  assert.equal(release, await fingerprint(b));
  assert.equal(release, cliData.hash);
  const cliZip = await pack(a),
    browserZip = await readFile(join(dir, "browser.zip"));
  await writeFile(join(dir, "cli.zip"), cliZip);
  assert(cliZip.equals(browserZip), "Canonical ZIP containers differ");
  const sizes = Object.entries(browserData.modules).filter(([k]) =>
    k.startsWith("server/"),
  );
  assert.equal(sizes.length, 3);
  const sum = (field) => sizes.reduce((n, [, mod]) => n + mod[field], 0);
  const report = {
    language: lang,
    node: process.version,
    [browserEngine]: browserData[browserEngine],
    sdk: JSON.parse(a.get("source/pside.lock")).sdk,
    clpsiBuildMs: cliData.ms,
    browserBuildMs: browserData.ms,
    clean: true,
    parallelism: {
      clpsi: await parallelism(join(dir, "cli.log")),
      browser: await parallelism(join(dir, "browser.log")),
    },
    source: await fingerprint(source),
    files: a.size,
    release,
    zipBytes: cliZip.length,
    zipSha256: sha256(cliZip),
    services: { rawBytes: sum("rawBytes"), gzipBytes: sum("gzipBytes") },
    modules: browserData.modules,
  };
  await save(join(dir, "comparison.json"), report);
  console.log(lang, "identical ·", a.size, "files ·", release);
  return report;
}

async function exercise() {
  const reports = [];
  for (const lang of variants) {
    await browser(lang);
    reports.push(await compare(lang));
  }
  await save(join(out, "results.json"), reports);
}
await mkdir(out);
for (const lang of variants) await cli(lang);
await exercise();
