// Reuse the real PQL answers emitted by the Rust stream integration test.
// GIT_QUERY_FIXTURES=/tmp/fixtures cargo test -p git-client-plugin --test live
// node test/live.mjs GENERATED_SITE /tmp/fixtures
import { createRequire } from "node:module";
import { join, resolve } from "node:path";
import { readFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import assert from "node:assert/strict";

const [site, fixtures] = process.argv.slice(2);
const root = fileURLToPath(new URL("../", import.meta.url));
const pw = createRequire(process.env.PLAYWRIGHT_CORE
  ? resolve(process.env.PLAYWRIGHT_CORE, "package.json")
  : import.meta.url)("playwright-core");
const answers = {};
for (const key of ["empty", "created", "asked", "granted", "revoked"])
  answers[key] = Array.from(await readFile(join(fixtures, key + ".answer")));
const broker = `
import { query } from "/live-query.mjs";
const listeners = new Set();
let state, session;
const current = (user) => ({ user, session:user, status:"live" });
globalThis.mock = {
  change(user) { session(current(user)); state(current(user)); },
  count: () => listeners.size,
  answer(packet) {
    for (const send of [...listeners]) send({answer:new Uint8Array(packet)});
  },
  stale() {this.old({answer:new Uint8Array(this.last)});},
};
export const clientPlugin = () => ({
  onSession(fn){session=fn},
  onState(fn){state=fn; fn(current("alice"));},
  callAs(){throw Error("Unexpected one-shot repository read");},
  live(bytes, item) {
    if (!["", "project"].some((name) => String(query.request({name}))===String(bytes)))
      throw Error("Unprepared live request");
    listeners.add(item);
    return () => {listeners.delete(item);mock.old=item;};
  }
});
`;
const browser = await pw.chromium.launch({ executablePath: process.env.CHROME });
try {
  const page = await browser.newPage({serviceWorkers: "block"});
  page.setDefaultTimeout(6000);
  const failures = [];
  page.on("pageerror", (error) => failures.push(error.message));
  await page.route("**/*", async route => {
    const url = new URL(route.request().url());
    const path = url.pathname === "/" ? "index.html" : url.pathname.slice(1);
    if (url.hostname !== "git.test" || path.includes("..")) return route.abort();
    const type = path.endsWith(".css") ? "text/css" : path.endsWith(".html") ? "text/html" : "text/javascript";
    if (path === "common/common-lib.js") return route.fulfill({ body:broker, contentType:type });
    for (const dir of [join(root,"site"), site, join(root,"../PsiDE/ide")]) {
      const body = await readFile(join(dir,path)).catch(()=>null);
      if (body) return route.fulfill({ body, contentType:type });
    }
    return route.fulfill({status:404,body:"missing"});
  });
  await page.goto("https://git.test/");
  await page.waitForFunction(() => window.mock?.count()===1).catch((e)=>{console.error(failures);throw e;});
  const push = async key => page.evaluate(packet => window.mock.answer(packet), answers[key]);
  const count = () => page.evaluate(() => window.mock.count());
  const click = id => page.locator("#" + id).click();
  assert.equal(await count(), 1);
  await push("empty");
  await push("created");
  await push("created"); // first answer of the selected repository subscription
  await page.locator('#repos button[aria-pressed="true"]').waitFor();
  assert.equal(await count(), 1);
  await click("save");
  await page.fill("#note","Draft");
  await push("asked");
  assert.equal(await page.inputValue("#note"),"Draft");
  await click("close");
  await page.selectOption("#requests select","project");
  await click("share");
  await push("granted");
  await page.locator("#grants button").waitFor();
  assert.equal(await page.locator("#requests").isVisible(),false);
  await push("revoked");
  assert.equal(await page.locator("#grants button").count(),0);
  await click("close");
  await click("local");
  assert.equal(await count(),0);
  await click("account");
  assert.equal(await count(),1);
  await page.evaluate(old => {
    mock.change("bob");
    mock.last=old;
    mock.stale();
  }, answers.asked);
  await push("empty");
  assert.equal(await count(),1);
  assert.equal(await page.textContent("#who"),"@bob");
  assert.equal(await page.locator("#requests select").count(),0);
  assert.equal(await page.locator("#repos button").count(),0);
  assert.equal(await page.inputValue("#note"),"");
  assert.deepEqual(failures,[]);
  console.log("Live Git React sidebar, permission changes, draft and account switch passed");
} finally {
  await browser.close();
}
