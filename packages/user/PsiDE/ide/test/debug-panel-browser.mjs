// Exercise actual Rust and Clang output in the IDE. Set CLPSI to check the
// scripted agent against the same functions. Optional stand-alone HTML path.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdtemp, rm } from "node:fs/promises";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { createTree, home, serve } from "../host.mjs";
import { createProject } from "../project.mjs";

const pw = createRequire(
  process.env.PLAYWRIGHT_CORE
    ? resolve(process.env.PLAYWRIGHT_CORE, "package.json")
    : import.meta.url,
)("playwright-core");
const account = "examples";

async function sample(profile) {
  const project = await createProject(account, profile);
  const rust = profile === "rust";
  const path = "services/examples." + (rust ? "rs" : "cpp");
  const source = rust
    ? [
        "#![no_std]",
        "#[panic_handler]",
        "fn panic(_: &core::panic::PanicInfo) -> ! { loop {} }",
        "#[inline(never)]",
        "fn round_count(n: u32, d: u32) -> u32 {",
        "    let whole = n / d;",
        "    let extra = u32::from(n % d != 0);",
        "    whole + extra",
        "}",
        "#[no_mangle]",
        'pub extern "C" fn tables(guests: u32, seats: u32) -> u32 {',
        "    if seats == 0 { return 0; }",
        "    round_count(guests, seats)",
        "}",
      ]
    : [
        "unsigned round_count(unsigned n, unsigned d) {",
        "    unsigned whole = n / d;",
        "    unsigned extra = n % d != 0;",
        "    return whole + extra;",
        "}",
        'extern "C" unsigned tables(unsigned guests, unsigned seats) {',
        "    if (seats == 0) return 0;",
        "    return round_count(guests, seats);",
        "}",
      ];
  const line = source.findIndex((s) => s.includes("round_count(guests,")) + 1;
  const code = source.join("\n") + "\n";
  project.set(path, new TextEncoder().encode(code));
  return { project, path, line, code, profile };
}

async function script({ project, path, line, profile }) {
  const steps = [
    {
      action: "launch",
      path,
      method: "tables",
      args: [13, 6],
      breakpoints: [{ path, line }],
      assert: {
        state: "paused",
        reason: "breakpoint",
        frames: [{ name: "tables", path, line }],
      },
    },
    { action: "breakpoints", breakpoints: [], assert: { breakpointCount: 0 } },
    {
      action: "stepInto",
      assert: { depth: 2, frames: [{ name: "round_count" }] },
    },
    {
      action: "inspect",
      frame: 1,
      name: "guests",
      assert: { locals: [{ value: "13" }] },
    },
    { action: "stepOver" },
    { action: "inspect", name: "whole", assert: { locals: [{ value: "2" }] } },
    { action: "stepOut", assert: { depth: 1 } },
    { action: "continue", assert: { state: "finished", result: 3 } },
    { action: "stop", assert: { state: "stopped" } },
  ];
  project.set(
    "tests/debug.json",
    new TextEncoder().encode(JSON.stringify(steps)),
  );
  const tmp = await mkdtemp(resolve(tmpdir(), "pside-debug-"));
  try {
    const folder = resolve(tmp, "project");
    await createTree(folder, project);
    const result = execFileSync(
      process.env.CLPSI,
      [
        "pside",
        "agent",
        "--sdk",
        home,
        "--project",
        folder,
        "--tool",
        "debug",
        "--path",
        "tests/debug.json",
      ],
      { encoding: "utf8" },
    );
    assert.equal(JSON.parse(result).length, steps.length);
    console.log("clpsi", profile, "agent debug script passed");
  } finally {
    await rm(tmp, { recursive: true, force: true });
  }
}

const server = process.argv[2] ? null : await serve({ port: 0 });
const url = server
  ? "http://127.0.0.1:" + server.address().port + "/"
  : pathToFileURL(resolve(process.argv[2])).href;
async function play(browser, kind, { profile, code, line, path }) {
  const p = await browser.newPage({ viewport: { width: 1360, height: 860 } });
  const errors = [];
  p.on("pageerror", (e) => {
    errors.push(e.message);
    console.error(e.message);
  });
  const screenshot = (name) =>
    process.env.DEBUG_SHOTS &&
    p.screenshot({
      path: resolve(
        process.env.DEBUG_SHOTS,
        [kind, profile, name].join("-") + ".png",
      ),
    });
  async function expectState(state = "paused") {
    await p.waitForFunction(
      () =>
        ["paused", "finished", "error"].includes(
          document.getElementById("debug-feedback").dataset.state,
        ),
      null,
      { timeout: 90000 },
    );
    assert.equal(
      await p.getAttribute("#debug-feedback", "data-state"),
      state,
      await p.innerText("#debug-feedback"),
    );
  }
  async function variable(name, value) {
    const row = p
      .locator("#debug-variables summary")
      .filter({ hasText: name })
      .first();
    assert.equal(await row.locator("code").last().innerText(), value);
  }
  try {
    if (!server) await p.context().setOffline(true);
    await p.goto(url, { timeout: 120000 });
    await p.waitForSelector("#state.ok");
    assert(await p.isHidden("#debug-open"));
    await p.click("#new-project");
    await p.selectOption("#starter-type", profile);
    await p.fill("#app-name", account);
    await p.press("#app-name", "Enter");
    await p.waitForSelector("#starter", { state: "hidden" });
    await p.waitForSelector("#state.ok", { timeout: 90000 });
    await p.click("#debug-open");
    assert.equal(await p.inputValue("#debug-source"), path);
    assert.equal(await p.inputValue("#debug-method"), "tables");
    assert.equal(await p.inputValue("#debug-args"), "[13,6]");
    await p.fill("#source", code);
    await p.fill("#debug-line", String(line));
    await p.click("#debug-jump [value=toggle]");
    assert.equal(await p.innerText("#debug-count"), "1");
    await p.keyboard.press("F5");
    await expectState();
    assert.match(await p.innerText("#debug-status"), /breakpoint/);
    await variable("guests", "13");
    await p.keyboard.press("F9");
    assert.equal(await p.innerText("#debug-count"), "0");
    await p.keyboard.press("F11");
    await expectState();
    assert.equal(await p.innerText("#debug-depth"), "2");
    assert.equal(await p.innerText("#debug-frame-name"), "round_count");
    await p.keyboard.press("F10");
    await expectState();
    await variable("whole", "2");
    await screenshot("inner");
    await p.locator("#debug-frames button").nth(1).click();
    assert.equal(await p.innerText("#debug-frame-name"), "tables");
    assert.match(await p.innerText("#cursor"), new RegExp("Ln " + line + " "));
    await variable("guests", "13");
    await p.click("#vim");
    await p.locator(".cm-content").waitFor();
    await p.locator("#debug-frames button").first().click();
    await p.locator(".cm-line.debug-location").waitFor();
    await p.keyboard.press("F9");
    await p.locator(".cm-lineNumbers .debug-mark").first().click();
    assert.equal(await p.innerText("#debug-count"), "0");
    await screenshot("vim");
    await p.keyboard.press("Shift+F11");
    await expectState();
    assert.equal(await p.innerText("#debug-depth"), "1");
    await p.click("#debug-run");
    await expectState("finished");
    assert.equal(await p.innerText("#debug-result"), "3");
    await p.click("#debug-run");
    await p.click("#debug-stop");
    assert.equal(await p.innerText("#debug-status"), "Stopped");
    await p.click("#debug-run");
    await expectState();
    await p.setViewportSize({ width: 390, height: 805 });
    await p.waitForTimeout(150);
    await screenshot("phone");
    await p.locator(".cm-content").click();
    await p.keyboard.press("i");
    await p.keyboard.type(" ");
    assert.equal(
      await p.innerText("#debug-status"),
      "Source changed. Start again.",
    );
    await p.click("#debug-close");
    assert.deepEqual(errors, []);
    console.log(
      kind,
      profile,
      "breakpoints, steps, call stack, locals, Vim, stop and edit invalidation passed",
    );
  } catch (error) {
    console.error(await p.innerText("#debug-feedback").catch(() => ""));
    await screenshot("failed");
    throw error;
  } finally {
    await p.close();
  }
}
try {
  const samples = await Promise.all(["cpp", "rust"].map(sample));
  if (process.env.CLPSI) for (const data of samples) await script(data);
  for (const kind of ["chromium", "webkit"]) {
    const browser = await pw[kind].launch({
      executablePath:
        kind === "webkit" ? process.env.WEBKIT : process.env.CHROME,
    });
    try {
      for (const data of samples) await play(browser, kind, data);
    } finally {
      await browser.close();
    }
  }
} finally {
  server?.close();
}
