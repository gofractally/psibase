// PLAYWRIGHT_CORE points to a folder that can resolve playwright-core.
// node test/vim-browser.mjs [path/to/standalone.html]
import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { serve } from "../host.mjs";

const require = createRequire(
  process.env.PLAYWRIGHT_CORE
    ? resolve(process.env.PLAYWRIGHT_CORE, "package.json")
    : import.meta.url,
);
const pw = require("playwright-core");
const server = process.argv[2] ? null : await serve({ port: 0 });
const url = server
  ? "http://127.0.0.1:" + server.address().port + "/"
  : pathToFileURL(resolve(process.argv[2])).href;

async function testBrowser(b, engine) {
  const p = await b.newPage({ viewport: { width: 1360, height: 875 } });
  const errors = [];
  p.on("pageerror", (e) => errors.push(e.message));
  p.on("console", (msg) => {
    if (msg.type() === "error") console.warn(msg.text().slice(0, 160));
  });
  p.setDefaultTimeout(9000);
  if (!server) await p.context().setOffline(true);
  const value = () => p.inputValue("#source");
  const mode = (name) =>
    p.locator(".cm-vim-panel").filter({ hasText: name }).waitFor();
  const key = (k) => p.keyboard.press(k);
  const type = (text) => p.keyboard.type(text);
  const ex = async (text) => {
    await type(":" + text);
    await key("Enter");
  };
  const snap = (name) =>
    process.env.VIM_SHOTS
      ? p.screenshot({
          path: resolve(process.env.VIM_SHOTS, engine + "-" + name + ".png"),
        })
      : Promise.resolve();
  try {
    await p.goto(url, { timeout: 120000 });
    await p.locator("#state.ok").waitFor();
    assert.equal(await p.getAttribute("#vim", "aria-pressed"), "false");
    const original = await value();
    assert.equal(await p.getAttribute("#app-view", "aria-pressed"), "true");
    await p.locator("#tree summary").filter({ hasText: "Generated" }).click();
    await p.click('[data-generated="site/index.html"]');
    assert.equal(await p.isEditable("#source"), false);
    for (const button of ["#rename", "#remove", "#vim"])
      assert(await p.isDisabled(button));
    assert.match(await value(), /app\.js/);
    await p.click("#file-view");
    assert.equal(await value(), original);
    assert.equal(await p.locator("[data-generated]").count(), 0);
    await p.click("#app-view");
    await p.click("#vim");
    await mode("NORMAL");
    assert.equal(await value(), original);
    assert.equal(await p.isVisible("#source"), false);
    assert.equal(await p.isVisible(".cm-content"), true);
    await type("gg");
    await key("i");
    await mode("INSERT");
    await type("// from Vim");
    await key("Enter");
    await key("Escape");
    await mode("NORMAL");
    const edited = "// from Vim\n" + original;
    assert.equal(await value(), edited);
    assert.equal(await p.innerText("#state"), "Changed");
    assert.equal(await p.locator("[data-generated]").count(), 0);
    await type("gg");
    await type("V");
    await mode("VISUAL");
    await key("y");
    await key("p");
    assert.equal(await value(), "// from Vim\n" + edited);
    await key("u");
    assert.equal(await value(), edited);
    await type("ggdd");
    assert.equal(await value(), original);
    await key("u");
    assert.equal(await value(), edited);
    await key("Control+r");
    assert.equal(await value(), original);
    await key("u");
    assert.equal(await value(), edited);
    await type("/capacity");
    await key("Enter");
    await mode("NORMAL");
    assert.match(await p.innerText("#cursor"), /Ln 6\b/);
    await p.waitForFunction(() => {
      const y = (selector) =>
        document.querySelector(selector)?.getBoundingClientRect().top;
      return Math.abs(y(".cm-activeLine") - y(".cm-activeLineGutter")) < 2;
    });
    await snap("normal");
    await ex("%s/Late show/Matinee/g");
    const next = edited.replace("Late show", "Matinee");
    assert.equal(await value(), next);
    await ex("w");
    await p.locator("#saved").filter({ hasText: "Saved locally" }).waitFor();
    await ex("build");
    await p.locator("#state.ok").waitFor();
    assert.equal(
      await p.frameLocator("iframe").locator("h1").innerText(),
      "Matinee",
    );
    await key("Control+Enter");
    await p.locator("#state.ok").waitFor();
    assert.equal(await value(), next);
    await p.click('[data-path="src/style.css"]');
    await mode("NORMAL");
    const style = await value();
    assert.notEqual(style, next);
    await key("u");
    assert.equal(await value(), style);
    await p.click('[data-path="src/main.tsx"]');
    await mode("NORMAL");
    assert.equal(await value(), next);
    await p.click("#file-view");
    await p.reload({ timeout: 120000 });
    await mode("NORMAL");
    assert.equal(await p.getAttribute("#file-view", "aria-pressed"), "true");
    await p.click("#app-view");
    assert.equal(await value(), next);
    await p.setViewportSize({ width: 375, height: 780 });
    await snap("mobile");
    assert(await p.evaluate(() => document.body.scrollWidth <= innerWidth));
    await p.click("#vim");
    await p.waitForSelector("#source");
    assert.equal(await value(), next);
    await p.fill("#source", original);
    assert.equal(await value(), original);
    await p.click("#vim");
    await mode("NORMAL");
    assert.equal(await value(), original);
    await p.setViewportSize({ width: 1360, height: 875 });
    await p.selectOption("#project", "tickets");
    await p.waitForSelector("#implementation");
    assert.equal(await p.inputValue("#implementation"), "rust");
    assert.equal(await p.textContent("#filename"), "services/tickets.rs");
    await p.selectOption("#implementation", "cpp");
    assert.equal(await p.textContent("#filename"), "services/tickets.cpp");
    assert.equal(await p.textContent("#state"), "Changed");
    await p.click('[data-path="services/tickets.rs"]');
    assert.equal(await p.inputValue("#implementation"), "cpp");
    await p.click("#file-view");
    await p.click('[data-path="pside.json"]');
    assert.equal(JSON.parse(await value()).implementation, "cpp");
    await p.locator('[data-path="ui/Tickets.tsx"]').waitFor();
    await p.waitForSelector(".cm-content");
    for (const name of ["appstore", "screenshots"])
      await p
        .locator("#tree summary")
        .filter({ hasText: new RegExp("^" + name + "$") })
        .click();
    await p.click('[data-path="appstore/screenshots/screenshot-1.jpg"]');
    assert(await p.isDisabled("#vim"));
    assert(await p.isVisible("#source"));
    assert(await p.evaluate(() => document.querySelector("#source").readOnly));
    assert.equal(await p.locator(".cm-content").count(), 0);
    await p.click('[data-path="ui/main.tsx"]');
    await mode("NORMAL");
    assert.equal(await p.getAttribute("#vim", "aria-pressed"), "true");
    assert.notEqual(await value(), original);
    assert.deepEqual(errors, []);
    console.log(
      engine,
      "Vim editing, undo, search, substitution, save, build, reload, phone and fallback passed",
    );
  } catch (error) {
    await snap("failed");
    console.error(engine, errors, (await p.innerText("body")).slice(-600));
    throw error;
  }
}

try {
  for (const engine of ["chromium", "webkit"]) {
    const b = await pw[engine].launch({
      executablePath:
        engine === "webkit" ? process.env.WEBKIT : process.env.CHROME,
    });
    try {
      await testBrowser(b, engine);
    } finally {
      await b.close();
    }
  }
} finally {
  server?.close();
}
