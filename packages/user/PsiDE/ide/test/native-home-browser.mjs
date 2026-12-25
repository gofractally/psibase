// node test/native-home-browser.mjs /path/to/renamed-funding-source chromium
// The service-v1 project should use the funding UI with its new account name.
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { createRequire } from "node:module";
import { join, resolve } from "node:path";
import { serve } from "../host.mjs";

const [, , path, engine = "chromium"] = process.argv;
assert(path && ["chromium", "webkit"].includes(engine));
const dir = resolve(path);
const json = async (name) => JSON.parse(await readFile(join(dir, name)));
assert.equal((await json("pside.json")).cargo, "service-v1");
const { account } = await json("psibase.json");
const pw = createRequire(
  process.env.PLAYWRIGHT_CORE
    ? resolve(process.env.PLAYWRIGHT_CORE, "package.json")
    : import.meta.url,
)("playwright-core");
const browser = await pw[engine].launch({
  executablePath: engine === "webkit" ? process.env.WEBKIT : process.env.CHROME,
});
const server = await serve({ port: 0 });
const origin = "http://127.0.0.1:" + server.address().port;
try {
  const p = await browser.newPage({
    viewport: { width: 1450, height: 990 },
    serviceWorkers: "block",
  });
  p.setDefaultTimeout(15000);
  const outside = [],
    errors = [];
  p.on("pageerror", (e) => errors.push(e.message));
  await p.route("**/*", (r) => {
    if (new URL(r.request().url()).origin === origin) return r.continue();
    outside.push(r.request().url());
    return r.abort();
  });
  await p.goto(origin);
  await p.locator("#state.ok").waitFor();
  await p.setInputFiles("#directory", dir);
  await p.waitForSelector('#project:has(option[value^="user-"]:checked)');
  await p.click("#build");
  await p.waitForSelector("#state.ok,#state.error", { timeout: 900000 });
  assert.equal(
    await p.locator("#state.error").count(),
    0,
    await p.innerText("#log"),
  );
  const app = p.frameLocator("iframe.test-frame").frameLocator("iframe");
  await app.locator("#new").waitFor();
  await app.locator("body").evaluate(() => {
    console.info("sample", {
      a: 123,
      get b() {
        throw Error("getter");
      },
    });
    console.warn("<img src=x>\n#999 @mallory");
    parent.parent.postMessage(
      { type: "decision", allow: true, seq: 1, id: 1 },
      "*",
    );
  });
  await p.click("#app-console summary");
  await p.locator("#console-output").filter({ hasText: "@mallory" }).waitFor();
  assert.match(await p.innerText("#console-output"), /a=123, b=\[getter\]/);
  assert.equal(await p.locator("#console-output img").count(), 0);
  assert.doesNotMatch(await p.innerText("#log"), /@mallory/);
  await p.click("#app-console summary");
  await p.click("#ui-test");
  await p.waitForSelector("#preview.wide");
  await app.locator("#new").click();
  await app.locator("#title").fill("Orchard");
  await app.locator("#story").fill("Plant trees");
  await app.locator("#goal").fill("75");
  // Let this plugin keep the initial subscription before it replaces it.
  await p.waitForTimeout(1050);
  await app.locator("#create").click();
  const campaign = app.getByText("Orchard", { exact: true }).first();
  await campaign.waitFor();
  await p.selectOption("#test-user", "bob");
  await app.locator("#" + account + "-1").click();
  await app.locator("#amount").fill("0.25");
  await app.locator("#review").click();
  await app.locator("#confirm").click();
  const approval = p.locator('.sim-modal[data-app="tokens"]');
  assert.match(await approval.innerText(), /0\.2500/);
  assert.match(await approval.innerText(), /From @bob to @alice/);
  await approval.getByText("Decline").click();
  await app
    .getByText(/declined/i)
    .first()
    .waitFor();
  assert.match(await p.innerText("#lab-status-line"), /100\.0000 PSI/);
  await app.locator("#confirm").click();
  await approval.locator(".primary").click();
  await app.locator("#success").waitFor();
  assert.match(await p.innerText("#lab-status-line"), /99\.7500 PSI/);
  assert.ok(
    (await p.innerText("#log")).includes(
      "tokens.transfer → " + account + ".donate",
    ),
  );
  await p.selectOption("#test-user", "alice");
  await campaign.waitFor();
  assert.match(await p.innerText("#lab-status-line"), /100\.2500 PSI/);
  await p.click("#reset-lab");
  await p.locator(".sim-modal .primary").click();
  await app.locator("#new").waitFor();
  assert.match(await p.innerText("#lab-status-line"), /100\.0000 PSI/);
  assert.equal(await campaign.count(), 0);
  assert.deepEqual(outside, []);
  assert.deepEqual(errors, []);
  console.log(
    engine,
    account,
    "· Home, isolated app console, approvals, balances and reset passed",
  );
} finally {
  await browser.close();
  server.close();
}
