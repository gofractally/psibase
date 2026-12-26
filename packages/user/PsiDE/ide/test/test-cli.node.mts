import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import process from "node:process";
import test from "node:test";

const cli = resolve(process.env.PSIDE_CLI || "site/pside.mjs");
const browser = process.env.PSIDE_TEST_BROWSER || "chromium";
const here = (import.meta as ImportMeta & { dirname: string }).dirname;
const harness = readFileSync(join(here, "pside-test-spec.mjs"), "utf8");

function invoke(cwd: string, expected: number, ...args: string[]) {
  const p = spawnSync(process.execPath, [cli, ...args], {
    cwd, encoding: "utf8", timeout: 120000,
    env: { ...process.env, OPENAI_API_KEY: "", GH_TOKEN: "", GITHUB_TOKEN: "" },
  });
  assert.ifError(p.error);
  assert.equal(p.signal, null, p.stderr);
  assert.equal(p.status, expected, p.stderr + "\n" + p.stdout.slice(0, 1200));
  return p.stdout;
}

function report(dir: string, expected: number, ...args: string[]) {
  // Parsing the entire stream also catches server banners or progress in JSON.
  return JSON.parse(invoke(dir, expected, "test", "--json", "--browser", browser, ...args));
}

function project(dir: string, name: string, fail = false) {
  mkdirSync(join(dir, "tests"), { recursive: true });
  writeFileSync(join(dir, "pside.json"), JSON.stringify({ name, entry: "main.ts" }));
  writeFileSync(join(dir, "main.ts"), "export const increment = (n: number) => n + 1;");
  writeFileSync(join(dir, "tests/pside.json"), JSON.stringify({ entry: "tests/web.ts" }));
  writeFileSync(join(dir, "tests/spec.mjs"), harness);
  // Use the real in-project harness so discovery, filtering and errors follow
  // the same protocol as the Tests tab. Never synthesize a passing report.
  writeFileSync(join(dir, "tests/web.ts"), `
    import { assert, suite, runTests } from "./spec.mjs";
    import { increment } from "../main";
    const count = suite("Count");
    count("up", () => {
      assert.equal(increment(1), 2);
      assert.ok(window !== window.parent);
      assert.equal(typeof document.createElement, "function");
      globalThis.__psidePerf.action("counter.up", Uint8Array.of(1, 2, 3));
    });
    count("up twice", () => assert.equal(increment(increment(1)), ${fail ? 4 : 3}, "wrong count"));
    suite("Count view")("up", () => assert.equal(increment(0), 1));
    await runTests();
  `);
}

function fixture(run: (dir: string) => void, fail = false) {
  const dir = mkdtempSync(join(tmpdir(), "PsiDE test cases "));
  try {
    project(dir, "Counter", fail);
    run(dir);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

test("the test command and supported selectors appear in CLI help", () => {
  assert.match(invoke(tmpdir(), 0, "--help"), /pside test\b/);
  const help = invoke(tmpdir(), 0, "test", "--help");
  for (const flag of ["--browser", "--list", "--suite", "--case", "--all", "--json"])
    assert.ok(help.includes(flag));
});

test("default project and explicit path run in the browser and preserve the Tests export", () => {
  fixture(dir => {
    const before = readdirSync(dir, { recursive: true }).sort();
    const r = report(dir, 0);
    assert.equal(r.project, "Counter");
    assert.deepEqual([r.total, r.passed, r.failed, r.skipped, r.assertions], [3, 3, 0, 0, 5]);
    assert.equal(r.suites[0].checks[0].state, "passed");
    assert.equal(r.performance.totals.actionBytes, 3);
    assert.match(r.hash, /^[a-f0-9]{64}$/);
    const again = JSON.parse(invoke(tmpdir(), 0, "test", dir, "--browser", browser, "--report", "json"));
    assert.equal(again.hash, r.hash);
    assert.equal(again.passed, 3);
    assert.deepEqual(readdirSync(dir, { recursive: true }).sort(), before);
  });
});

test("discovery lists ready cases without running a deliberately failing test", () => {
  fixture(dir => {
    const r = report(dir, 0, "--list");
    assert.equal(r.discover, true);
    assert.deepEqual([r.total, r.ready, r.failed, r.passed, r.assertions], [3, 3, 0, 0, 0]);
    assert.equal(r.suites[0].checks[1].name, "up twice");
    assert.equal(r.suites[0].checks[1].state, "ready");
  }, true);
});

test("suite and case names match exactly, including spaces and shared prefixes", () => {
  fixture(dir => {
    const r = report(dir, 0, "--suite", "Count", "--case", "up");
    assert.deepEqual([r.total, r.passed, r.failed], [1, 1, 0]);
    assert.equal(r.partial, true);
    assert.equal(r.suites[0].name, "Count");
    assert.equal(r.suites[0].checks[0].name, "up");
    const failed = report(dir, 1, "--suite", "Count");
    assert.deepEqual([failed.total, failed.passed, failed.failed], [2, 1, 1]);
    assert.equal(failed.suites[0].checks[1].state, "failed");
    assert.match(failed.suites[0].checks[1].error, /wrong count/);
    for (const args of [["--suite", "Coun"], ["--suite", "Count", "--case", "missing"]])
      assert.ok(report(dir, 2, ...args).error);
  }, true);
});

test("a failed assertion exits 1 and the text report identifies the failure", () => {
  fixture(dir => {
    const text = invoke(dir, 1, "test", "--browser", browser);
    assert.match(text, /up twice/);
    assert.match(text, /wrong count/);
  }, true);
});

test("invalid arguments, missing tests and broken manifests never report a pass", () => {
  fixture(dir => {
    for (const args of [["--unknown"], ["a", "b"], ["--browser", "other"]]) {
      const response = JSON.parse(invoke(dir, 2, "test", "--json", ...args));
      assert.ok(typeof response.error === "string" && response.error.length > 0);
    }
    writeFileSync(join(dir, "tests/pside.json"), "{");
    assert.ok(report(dir, 2).error);
    rmSync(join(dir, "tests"), { recursive: true, force: true });
    assert.ok(report(dir, 2).error);
    rmSync(join(dir, "pside.json"));
    assert.ok(report(dir, 2).error);
  });
});

test("all projects totals include both the current checkout and a failing nested project", () => {
  fixture(dir => {
    project(join(dir, "subproject"), "Nested counter", true);
    const r = report(dir, 1, "--all");
    assert.equal(r.projects.length, 2);
    assert.deepEqual([r.passed, r.failed], [5, 1]);
    assert.deepEqual(r.projects.map((p: { project: string }) => p.project).sort(), ["Counter", "Nested counter"]);
  });
});

test("local chain scenarios participate in discovery and execution alongside browser cases", () => {
  fixture(dir => {
    const source = join(dirname(cli), "examples/tickets/tests/chain.json");
    const script = JSON.parse(readFileSync(source, "utf8"));
    script.steps = script.steps.slice(0, 1);
    writeFileSync(join(dir, "tests/checkout.chain.json"), JSON.stringify(script));
    const list = report(dir, 0, "--list");
    assert.equal(list.ready, 4);
    const r = report(dir, 0);
    assert.deepEqual([r.total, r.passed, r.failed], [4, 4, 0]);
    const chain = r.suites.find((s: { name: string }) => s.name === "tests/checkout.chain.json");
    assert.equal(chain.chain, true);
    assert.equal(chain.checks[0].state, "passed");
  });
});

test("tests run outside the editor origin with no editor bridge, storage or fetch access", () => {
  fixture(dir => {
    writeFileSync(join(dir, "tests/web.ts"), `
      import { assert, suite, runTests } from "./spec.mjs";
      const test = suite("Isolation");
      test("opaque test frame", async () => {
        let readable = false;
        try { readable = !!parent.document; } catch {}
        assert.equal(readable, false);
        assert.equal(typeof globalThis.process, "undefined");
        assert.equal(typeof globalThis.require, "undefined");
        assert.equal(typeof globalThis.__psideWorkspace, "undefined");
        let saved = false;
        try { localStorage.setItem("test","value"); saved = true; } catch {}
        assert.equal(saved, false);
        let fetched = false;
        try { await fetch("/target.json"); fetched = true; } catch {}
        assert.equal(fetched, false);
      });
      await runTests();
    `);
    const r = report(dir,0);
    assert.equal(r.passed,1);
    assert.equal(r.assertions,6);
  });
});

test("duplicate case names require a suite and list filters cannot masquerade as a complete run", () => {
  fixture(dir => {
    assert.match(report(dir,2,"--case","up").error, /multiple suites/i);
    assert.ok(report(dir,2,"--all","--case","up").error);
    assert.ok(report(dir,2,"--ui","--list").error);
  });
});
