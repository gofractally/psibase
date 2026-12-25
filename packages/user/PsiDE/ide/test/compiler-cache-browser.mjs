// Run in a prepared SDK: node test/compiler-cache-browser.mjs [rust|cpp]
// Each variant gets its own Chrome profile. Keep the loopback origin stable
// between launches so only persistent storage can serve the first AI check.
import assert from "node:assert/strict";
import { mkdtemp, rm } from "node:fs/promises";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { resolve } from "node:path";
import { serve } from "../host.mjs";

const { chromium } = createRequire(
  process.env.PLAYWRIGHT_CORE
    ? resolve(process.env.PLAYWRIGHT_CORE, "package.json")
    : import.meta.url,
)("playwright-core");
const variants = process.argv.slice(2);
if (!variants.length) variants.push("rust", "cpp");
if (variants.some((v) => !["rust", "cpp"].includes(v)))
  throw Error("Expected rust or cpp.");

async function exercise({ variant, baseline }) {
  const { checkDraft } = await import("/ai-check.mjs");
  const { selectImplementation } = await import("/app-view.mjs");
  const { fingerprint } = await import("/files.mjs");
  const check = (value, message) => {
    if (!value) throw Error(message);
  };
  const get = async (path) => {
    const response = await fetch("/examples/" + path);
    check(response.ok, "Missing SDK example file " + path);
    return response;
  };
  const index = await (await get("index.json")).json();
  const tickets = index.find((item) => item.folder === "tickets");
  const files = new Map(
    await Promise.all(
      tickets.files.map(async (path) => {
        const response = await get("tickets/" + path);
        return [path, new Uint8Array(await response.arrayBuffer())];
      }),
    ),
  );
  const source = selectImplementation(files, variant);

  // Reads update the LRU timestamps. Comparing these catches accidentally
  // probing the cache during Verify even when every invocation is a miss.
  async function compilerUsage() {
    function read(request) {
      return new Promise((resolve, reject) => {
        request.onsuccess = () => resolve(request.result);
        request.onerror = () => reject(request.error);
      });
    }
    const db = await read(indexedDB.open("pside-compiler-v1"));
    try {
      return await read(db.transaction("usage").objectStore("usage").getAll());
    } finally {
      db.close();
    }
  }

  // Always use a new worker, even for two builds within a single tab.
  async function run(label, kind, bundle) {
    const start = performance.now();
    const logs = [];
    const progress = (line) => logs.push(line);
    let output;
    if (kind === "ai") {
      const draft = await checkDraft(files, { progress });
      check(draft.ok, draft.message);
    } else {
      const worker = new Worker("/worker.mjs", { type: "module" });
      let timer;
      try {
        output = await new Promise((resolve, reject) => {
          timer = setTimeout(() => reject(Error(label + " timed out")), 360000);
          worker.onerror = (e) => reject(Error(e.message));
          worker.onmessage = ({ data }) => {
            if (data.error) reject(Error(data.error));
            else if (data.result || data.report)
              resolve(data.result || data.report);
            else if (data.line || data.progress)
              progress(data.line || data.progress);
          };
          worker.postMessage(
            bundle ? { seq: 1, verify: { files: bundle } } : { seq: 1, files },
          );
        });
      } finally {
        clearTimeout(timer);
        worker.terminate();
      }
    }
    const count = (pattern) => logs.filter((line) => pattern.test(line)).length;
    const hits = count(/^Cache\s+Hit\b/);
    const misses = count(/^Cache\s+Miss\b/);
    const rust = count(/^rustc\s/);
    const cpp = count(/^Clang\s/);
    console.log(
      label,
      Math.round(performance.now() - start) + "ms",
      "hits",
      hits,
      "misses",
      misses,
      "rustc",
      rust,
      "clang",
      cpp,
    );
    const expect = (ok) =>
      check(ok, label + " unexpected activity\n" + logs.join("\n"));
    if (kind === "cold" || bundle) {
      expect(!hits && rust && (variant === "rust" || cpp));
      if (bundle) {
        check(output.ok, output.summary);
        expect(
          count(/^Cache\s+Clean build/) &&
            !misses &&
            rust === baseline.rust &&
            cpp === baseline.cpp,
        );
        check(
          output.bundle === (await fingerprint(bundle)),
          "Verified the wrong bundle",
        );
        console.log(output.summary);
      } else {
        expect(misses);
        return { hash: await fingerprint(output.files), rust, cpp };
      }
    } else if (kind === "edit") {
      expect(hits && misses && (variant === "rust" ? rust : cpp));
    } else expect(hits && !misses && !rust && !cpp);
    return output;
  }

  if (!baseline) return run("New profile", "cold");
  await run("AI after Chrome restart", "ai");
  const warm = await run("Build after AI", "warm");
  check(
    (await fingerprint(warm.files)) === baseline.hash,
    "Cold and cached bundles differ",
  );

  const original = new TextDecoder().decode(files.get(source));
  const edit = original.replace(
    "invalid or duplicate price",
    "invalid or repeated price",
  );
  check(edit !== original, "Missing test diagnostic in " + source);
  files.set(source, new TextEncoder().encode(edit));
  const changed = await run("Service edit", "edit");
  const service = "server/tickets.wasm";
  const other = (bundle) =>
    fingerprint(
      new Map(
        [...bundle].filter(
          ([path]) =>
            !path.startsWith("source/") &&
            path !== service &&
            ![
              "interfaces/imports.json",
              "interfaces/tickets/interface.json",
            ].includes(path),
        ),
      ),
    );
  check(
    (await other(warm.files)) === (await other(changed.files)),
    "Unrelated output changed",
  );
  const before = warm.files.get(service);
  const after = changed.files.get(service);
  for (const output of [warm, changed]) {
    const digest = [
      ...new Uint8Array(
        await crypto.subtle.digest("SHA-256", output.files.get(service)),
      ),
    ]
      .map((n) => n.toString(16).padStart(2, "0"))
      .join("");
    const metadata = (name) =>
      JSON.parse(
        new TextDecoder().decode(output.files.get("interfaces/" + name)),
      );
    check(
      metadata("imports.json").modules[service] === digest &&
        metadata("tickets/interface.json").wasm === digest,
      "Stale interface metadata",
    );
  }
  check(
    before &&
      after &&
      (before.length !== after.length || before.some((b, i) => b !== after[i])),
    "Stale Tickets service",
  );
  await run("AI after service edit", "ai");
  const cached = await run("Cached edited release", "warm");
  check(
    (await fingerprint(changed.files)) === (await fingerprint(cached.files)),
    "Repeated build changed the edited release",
  );
  const usage = await compilerUsage();
  check(usage.length > 0, "Missing persistent compiler entries");
  await run("Verify cached edited release", "verify", cached.files);
  check(
    JSON.stringify(usage) === JSON.stringify(await compilerUsage()),
    "Verify touched the compiler cache",
  );
}

async function settings(page, baseline) {
  const log = page.locator("#log");
  async function expectBuild(marker) {
    await page.waitForFunction(
      (marker) => {
        const output = document.querySelector("#log").textContent;
        return (
          document.querySelector("#state.error") ||
          (document.querySelector("#state.ok") && output.includes(marker))
        );
      },
      marker,
      { timeout: 360000 },
    );
    const text = await log.textContent();
    assert.ok(text.includes(baseline.hash.slice(0, 12)), text);
    return text;
  }
  await page.selectOption("#project", "tickets");
  const warm = await expectBuild("Build  Tickets");
  assert.match(warm, /Cache\s+Hit/);
  await page.click("#settings");
  console.log("Rust settings: testing clean build");
  await page.click("#clean-build");
  const clean = await expectBuild("Cache  Clean build");
  assert.doesNotMatch(clean, /Cache\s+(Hit|Miss)/);
  assert.equal(clean.match(/rustc  /g)?.length, baseline.rust);
  await page.click("#settings");
  console.log("Rust settings: testing clear cache and rebuild");
  await page.click("#clear-cache");
  const cleared = await expectBuild("Cache  Cleared local compiler entries");
  assert.doesNotMatch(cleared, /Cache\s+Hit/);
  assert.match(cleared, /Cache\s+Miss/);
  assert.equal(cleared.match(/rustc  /g)?.length, baseline.rust);
  console.log("Rust settings: clean build and clear cache passed");
}

const server = await serve({ port: 0 });
try {
  const url = "http://127.0.0.1:" + server.address().port + "/";
  for (const variant of variants) {
    const profile = await mkdtemp(resolve(tmpdir(), "pside-cache-"));
    async function launch(baseline) {
      const browser = await chromium.launchPersistentContext(profile, {
        executablePath: process.env.CHROME,
      });
      try {
        const page = browser.pages()[0] ?? (await browser.newPage());
        page.on("console", (m) => {
          if (m.type() === "log") console.log(variant, m.text());
        });
        await page.goto(url);
        await page.waitForSelector("#state.ok");
        const result = await page.evaluate(exercise, { variant, baseline });
        if (variant === "rust" && baseline) await settings(page, baseline);
        return result;
      } finally {
        await browser.close();
      }
    }
    try {
      const baseline = await launch();
      await launch(baseline);
    } finally {
      await rm(profile, { recursive: true, force: true });
    }
  }
} finally {
  server.close();
}
