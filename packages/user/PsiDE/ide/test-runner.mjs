import { createMeter, combineMeasurements } from "./performance.mjs";
import { buildThreads } from "./build-jobs.mjs";
import { runChain } from "./chain.mjs";
import { fingerprint } from "./files.mjs";
const decode = (bytes) => new TextDecoder().decode(bytes);
function base64(bytes) {
  let s = "";
  for (let i = 0; i < bytes.length; i += 8192)
    s += String.fromCharCode(...bytes.subarray(i, i + 8192));
  return btoa(s);
}
const data = (code) =>
  "data:text/javascript;base64," + base64(new TextEncoder().encode(code));
export const chainPaths = (files) =>
  [...files.keys()]
    .filter((p) => /^tests?\/(?:[\w-]+\.)?chain\.json$/.test(p))
    .sort();
export const previewPath = (files) =>
  [...files.keys()].find((p) => /^tests?\/(?:home|ui)\.json$/.test(p));
export const hasTests = (files) =>
  files.has("tests/pside.json") || !!chainPaths(files).length;

function compile(files, options, signal, log) {
  return new Promise((resolve, reject) => {
    signal.throwIfAborted();
    const worker =
      globalThis.startPsiWorker?.() ??
      new Worker(new URL("./worker.mjs", import.meta.url), { type: "module" });
    const end = (err, result) => {
      worker.terminate();
      clearTimeout(timeout);
      signal.removeEventListener("abort", cancel);
      if (err) reject(err);
      else resolve(result);
    };
    const cancel = () => end(signal.reason);
    const timeout = setTimeout(
      () => end(Error("Test compilation exceeded 180 seconds.")),
      180000,
    );
    signal.addEventListener("abort", cancel, { once: true });
    worker.onerror = (event) =>
      end(Error(event.message || "The compiler stopped unexpectedly."));
    worker.onmessage = ({ data }) => {
      if (data.line) log(data.line);
      if (data.error) end(Error(data.error));
      else if (data.result) end(null, data.result);
    };
    worker.postMessage({ files, compileTests: options, buildThreads: buildThreads() });
  });
}

// This function is serialized into a disposable frame. The host never
// imports the test entry or gives it the workspace bridge, cookies or Home.
async function boot(createMeter, key, source, artifacts, filter, discover) {
  const reply = parent.postMessage.bind(parent);
  const fail = (error) =>
    reply({ key, error: String(error?.message || error).slice(0, 1600) }, "*");
  addEventListener("unhandledrejection", (event) => fail(event.reason));
  addEventListener("error", (event) =>
    fail(event.message || "Test frame error"),
  );
  try {
    globalThis.__psideArtifacts = Object.fromEntries(
      artifacts.map(([p, v]) => [
        p,
        Uint8Array.from(atob(v), (x) => x.charCodeAt(0)),
      ]),
    );
    globalThis.__psideFilter = filter || undefined;
    globalThis.__psideDiscover = discover;
    const meter = createMeter();
    globalThis.__psidePerf = Object.freeze({
      action: meter.action, query: meter.query, files: meter.files,
      snapshot: meter.snapshot,
    });
    await import(source);
    const report = globalThis.__psideTests;
    if (!report || !Array.isArray(report.suites))
      throw Error("The test entry must finish with a __psideTests report.");
    reply({ key, report: { ...report, performance: meter.snapshot() } }, "*");
  } catch (e) {
    fail(e);
  }
}
export function executeBundle(bundle, { filter, discover = false, signal }) {
  return new Promise((resolve, reject) => {
    signal.throwIfAborted();
    const frame = document.createElement("iframe"),
      key = crypto.randomUUID();
    frame.setAttribute("sandbox", "allow-scripts");
    frame.setAttribute("aria-hidden", "true");
    frame.setAttribute("allow", "focus-without-user-activation *");
    frame.tabIndex = -1;
    frame.title = "Isolated browser tests";
    frame.style.cssText =
      "position:fixed;top:0;left:0;opacity:0.001;z-index:-1;width:1050px;height:760px;pointer-events:none;border:0";
    const done = (error, report) => {
      clearTimeout(clock);
      window.removeEventListener("message", receive);
      signal.removeEventListener("abort", cancel);
      frame.remove();
      if (error) reject(error);
      else resolve(report);
    };
    const receive = (e) => {
      if (
        e.source !== frame.contentWindow ||
        e.data?.key !== key ||
        e.origin !== "null"
      )
        return;
      done(e.data.error ? Error(e.data.error) : null, e.data.report);
    };
    const cancel = () => done(signal.reason);
    const clock = setTimeout(
      () => done(Error("Browser tests exceeded 90 seconds.")),
      90000,
    );
    signal.addEventListener("abort", cancel, { once: true });
    window.addEventListener("message", receive);
    const args = [
      key,
      "data:text/javascript;base64," + base64(bundle.code),
      [...bundle.outputs].map(([p, v]) => [p, base64(v)]),
      filter,
      discover,
    ];
    const js = data(
      "(" + boot.toString() + ")(" + createMeter.toString() + ",..." + JSON.stringify(args) + ");",
    );
    const css = bundle.css
      ? '<link rel="stylesheet" href="data:text/css;base64,' +
        base64(bundle.css) +
        '">'
      : "";
    const raw = (bundle.html || "").replace(
      /<script\b[^>]*>[\s\S]*?<\/script\s*>/gi,
      "",
    );
    const body = /<body\b[^>]*>([\s\S]*?)<\/body\s*>/i.exec(raw)?.[1] ?? raw;
    const policy =
      "default-src 'none'; script-src data: 'wasm-unsafe-eval'; connect-src 'none'; style-src data: 'unsafe-inline'; img-src data:; font-src data:; base-uri 'none'; form-action 'none'";
    frame.srcdoc =
      '<!doctype html><html><head><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="' +
      policy +
      '">' +
      css +
      '<script defer src="' +
      js +
      '"></script></head><body>' +
      body +
      "</body></html>";
    (document.querySelector("#test-center[open]") || document.body).append(
      frame,
    );
  });
}
const clean = (v) => String(v ?? "").slice(0, 1600);
const duration = (value) => (Number.isFinite(value) && value >= 0 ? value : 0);
const id = (pair) => JSON.stringify(pair);
export function normalize(report, filter, discover = false) {
  if (!Array.isArray(report?.suites)) throw Error("Missing test suites");
  const selected = filter && new Set(filter.map(id));
  const found = new Set();
  let failed = 0,
    passed = 0,
    skipped = 0;
  const suites = report.suites
    .map((s) => {
      if (!s.name || !Array.isArray(s.checks))
        throw Error("Invalid suite result");
      const checks = s.checks.map((c) => {
        if (!c.name || found.size >= 5000)
          throw Error("Invalid case result or too many cases");

        const key = id([clean(s.name), clean(c.name)]);
        if (found.has(key))
          throw Error("Duplicate case in " + s.name + " · " + c.name);
        if (selected && !selected.has(key))
          throw Error("The test runner ignored the selected cases.");
        found.add(key);
        let state = discover
          ? "ready"
          : c.error
            ? "failed"
            : c.skipped || c.skip
              ? "skipped"
              : "passed";
        if (state === "failed") failed++;
        if (state === "skipped") skipped++;
        if (state === "passed") passed++;
        return {
          name: clean(c.name),
          state,
          error: clean(
            c.error || c.reason || (state === "skipped" && s.skipReason) || "",
          ),
          ms: duration(c.ms),
        };
      });
      return { name: clean(s.name), ms: duration(s.ms), checks };
    })
    .filter((s) => s.checks.length);
  if (!found.size || found.size > 5000)
    throw Error("Expected 1 to 5,000 browser cases.");
  if (selected && selected.size !== found.size)
    throw Error(
      "Some selected tests were not found. Discover the current tests again.",
    );
  if (
    !discover &&
    (failed !== report.failed ||
      passed !== report.passed ||
      (!failed && report.status !== "passed"))
  )
    throw Error("Inconsistent test report. " + clean(report.errors?.[0]));
  return {
    suites,
    testsMs: duration(report.ms),
    assertions: duration(report.assertions),
  };
}
export function summarize(result) {
  const checks = result.suites.flatMap((s) => s.checks);
  for (const state of ["passed", "failed", "skipped", "ready"])
    result[state] = checks.filter((c) => c.state === state).length;
  result.total = checks.length;
  return result;
}
export function testSession() {
  let cache;
  return async function run(
    files,
    { signal, log, filter, discover = false, artifacts, includeChain = true },
  ) {
    const started = performance.now();
    log("Reading project files…");
    const hash = await fingerprint(files);
    signal.throwIfAborted();
    const result = {
      hash,
      at: Date.now(),
      suites: [],
      compileMs: 0,
      testsMs: 0,
      assertions: 0,
      partial: !!filter,
      discover,
      cached: false,
    };
    const ledger = createMeter();
    let browser;
    const chains = chainPaths(files);
    const web = filter?.filter(([s]) => !chains.includes(s));
    if (files.has("tests/pside.json") && (!web || web.length)) {
      const before = performance.now();
      if (cache?.hash !== hash || (!discover && cache.onlyDiscovery)) {
        log("Compiling browser tests…");
        const bundle = await compile(
          files,
          { discover, artifacts },
          signal,
          log,
        );
        cache = {
          hash,
          bundle,
          onlyDiscovery:
            discover &&
            !!JSON.parse(decode(files.get("tests/pside.json"))).artifacts
              ?.length,
        };
        result.compileMs = performance.now() - before;
      } else result.cached = true;
      log(discover ? "Discovering cases…" : "Running browser tests…");
      const report = await executeBundle(cache.bundle, {
        filter: web,
        discover,
        signal,
      });
      Object.assign(result, normalize(report, web, discover));
      browser = report.performance;
    }
    if (includeChain)
      for (const path of chains) {
        if (filter && !filter.some(([s]) => s === path)) continue;
        const script = decode(files.get(path));
        const before = performance.now();
        log("Running local scenario · " + path);
        if (discover) {
          result.suites.push({
            name: path,
            chain: true,
            checks: [{ name: "Run complete scenario", state: "ready" }],
          });
          continue;
        }
        const report = await runChain(script, signal);
        if (!report?.results?.length) throw Error("No checks in " + path);
        const ms = performance.now() - before;
        result.testsMs += ms;
        for (const [i, step] of report.results.entries()) {
          if (step.performance) ledger.add(path.slice(-75) + " · step " + (i + 1), step.performance);
          else result.missingCounters = true;
        }
        result.suites.push({
          name: path,
          ms,
          chain: true,
          checks: report.results.map((step, i) => ({
            name: i + 1 + " · " + clean(step.name),
            state: step.ok ? "passed" : "failed",
            error: step.ok
              ? ""
              : clean(step.error || step.refused || "Failed step"),
          })),
        });
      }
    if (!result.suites.length)
      throw Error(
        "No matching tests. Discover the current tests and try again.",
      );
    if (!discover) result.performance = combineMeasurements(browser, ledger.snapshot());
    result.wallMs = performance.now() - started;
    return summarize(result);
  };
}
