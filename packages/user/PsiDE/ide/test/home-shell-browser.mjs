// node test/home-shell-browser.mjs · no server or network access
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { createRequire } from "node:module";
import { resolve } from "node:path";
const require = createRequire(
  process.env.PLAYWRIGHT_CORE
    ? resolve(process.env.PLAYWRIGHT_CORE, "package.json")
    : import.meta.url,
);
const pw = require("playwright-core");
const data = async (path, type) =>
  "data:" +
  type +
  ";base64," +
  (await readFile(new URL(path, import.meta.url))).toString("base64");
const module = await data("../home-shell.mjs", "text/javascript");
const icon = await data(
  "../examples/tickets/appstore/icon.svg",
  "image/svg+xml",
);
const stylesheet = await readFile(
  new URL("../desk.css", import.meta.url),
  "utf8",
);
for (const engine of ["chromium", "webkit"]) {
  const browser = await pw[engine].launch({
    executablePath: engine === "chromium" ? process.env.CHROME : process.env.WEBKIT,
  });
  try {
    const p = await browser.newPage({ viewport: { width: 1050, height: 760 } });
    p.setDefaultTimeout(5000);
    // Give the parent a real origin before loading a sandboxed srcdoc.
    // Fulfill it locally, then run the entire preview disconnected.
    await p.route("https://pside.test/", route =>
      route.fulfill({ contentType: "text/html", body: "<!doctype html><body></body>" }),
    );
    await p.goto("https://pside.test/");
    await p.context().setOffline(true);
    const failures = [];
    p.on("pageerror", (e) => failures.push(e.message));
    p.on("request", (req) => {
      if (/^https?:/.test(req.url())) failures.push(req.url());
    });
    await p.setContent(
      '<div id="frame" style="position:absolute;top:48px;left:40px;height:560px;width:375px"></div>',
    );
    await p.addStyleTag({ content: stylesheet });
    await p.evaluate(
      async ({ module, icon }) => {
        const { homeShell } = await import(module);
        window.actions = [];
        window.mount = (user, name = "Tickets", image = icon) => {
          const frame = document.createElement("iframe");
          frame.className = "test-frame";
          frame.title = "App preview";
          frame.sandbox = "allow-scripts";
          frame.srcdoc = '<label>Notes<input value="Hello"></label>';
          const shell = homeShell({
            frame,
            icon: image,
            account: "tickets",
            name,
            user,
            choose() {
              actions.push("choose");
            },
            browse() {
              actions.push("browse");
            },
          });
          document.getElementById("frame").replaceChildren(shell);
        };
        mount("alice");
      },
      { module, icon },
    );
    const field = p
      .frameLocator("#frame > psibase-home > iframe")
      .getByLabel("Notes");
    await field.fill("kept");
    const width = async (w) => {
      await p.evaluate(
        (w) => (document.getElementById("frame").style.width = w + "px"),
        w,
      );
      await p
        .locator('.dock[data-width="' + (w <= 700 ? "narrow" : "wide") + '"]')
        .waitFor();
      const area = await p.locator("#frame").boundingBox();
      const top = await p.locator("psibase-home #top").boundingBox();
      const frame = await p.locator("iframe").boundingBox();
      assert.equal(top.height, 44);
      assert.equal(area.width, w);
      assert.equal(frame.width, w);
      assert.equal(frame.y, top.y + 44);
      assert.equal(frame.height, area.height - 44);
      assert.equal(await p.locator("psibase-home #net b").isVisible(), w > 700);
    };
    await width(375);
    await p.getByRole("button", { name: /Switch account/ }).click();
    await p.getByRole("button", { name: /Home · Local chain/ }).click();
    assert.equal(await p.locator("iframe").isVisible(), false);
    await p.getByRole("button", { name: "Saved passes" }).click();
    await p.getByRole("button", { name: "Tickets", exact: true }).click();
    assert.equal(await field.inputValue(), "kept");
    assert.deepEqual(await p.evaluate(() => actions), ["choose", "browse"]);
    await width(700);
    await width(701);
    await p.locator("psibase-home #net").click();
    await p.keyboard.press("Escape");
    assert.equal(await field.inputValue(), "kept");
    await p.evaluate(() => mount(""));
    await p.getByRole("button", { name: "Sign in" }).click();
    assert.deepEqual(await p.evaluate(() => actions), [
      "choose",
      "browse",
      "choose",
    ]);
    await p.evaluate(() =>
      mount(undefined, "<img onerror=bad()>", "https://invalid.local/"),
    );
    await width(305);
    assert.equal(await p.locator("psibase-home #me").isVisible(), false);
    assert.equal(await p.locator("psibase-home #here img").count(), 0);
    assert.equal(await p.locator("#frame iframe").count(), 1);
    assert.deepEqual(failures, []);
    console.log(
      engine,
      "Home dock, account controls, saved passes, retained frame and resizing passed",
    );
  } finally {
    await browser.close();
  }
}
