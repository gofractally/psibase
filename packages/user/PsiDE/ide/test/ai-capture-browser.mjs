// Offline protocol exercise. Chromium supplies the real RestrictionTarget and
// MessageChannel. A synthetic Home supplies JPEGs in place of a native picker.
import { resolve } from "node:path";
import { createRequire } from "node:module";
import { readFile } from "node:fs/promises";
import assert from "node:assert/strict";
const { chromium } = createRequire(
  process.env.PLAYWRIGHT_CORE
    ? resolve(process.env.PLAYWRIGHT_CORE, "package.json")
    : import.meta.url,
)("playwright-core");
const browser = await chromium.launch({
  executablePath: process.env.CHROME || undefined,
});
try {
  const context = await browser.newContext({ offline: true }),
    page = await context.newPage();
  const home = "https://home.capture.example:9657",
    app = "https://pside.capture.example:9657";
  const host = `<!DOCTYPE html><iframe src="${app}/" width="325" height="600" sandbox="allow-scripts allow-same-origin allow-forms allow-downloads"></iframe><script>
let port;window.messages=[];window.denied=false;
window.onmessage=({data,ports,origin})=>{
 if (origin!=='${app}'||data.type!=='psibase-display'||data.scope!=='preview'||!(data.target instanceof RestrictionTarget)||!data.alternativePurpose.includes('local model')||!data.id||ports.length!==1) throw Error('Invalid display request');
 window.messages.push(data.op);
 const p=port=ports[0];
 p.onmessage=async ({data})=>{
  window.messages.push(data.op);
  if(data.op==='frame'){
    const canvas=document.createElement('canvas');canvas.width=300;canvas.height=500;
    const ctx=canvas.getContext('2d');ctx.fillStyle='green';ctx.fillRect(0,0,300,500);
    canvas.toBlob(blob=>p.postMessage({type:'frame',blob}),'image/jpeg');
  }
 };
 p.postMessage(window.denied?{type:'stopped',reason:'Permission declined'}:{type:'ready',purpose:window.messages.length===1?data.alternativePurpose:data.purpose});
}
<\/script>`;
  const doc = `<!doctype html><meta charset="utf-8"><meta name="pside-host" content="psibase"><link rel="stylesheet" href="desk.css"><select id=project><option>A</option><option>B</option></select><main data-pane=preview><section id="preview"><div id="frame"><psibase-home style="height:100%"><iframe sandbox="allow-scripts" srcdoc="demo"></iframe></psibase-home></div><div id=stats>stats</div></section></main><script type=module>import {attachCapture} from "./ai-capture.mjs";import {homeShell} from './home-shell.mjs'; const frame=document.querySelector('#frame');frame.replaceChildren(homeShell({frame:frame.querySelector('iframe'),account:'demo'}));window.reviews=[];attachCapture({review:blob=>window.reviews.push([blob.type,blob.size])});<\/script>`;
  page.setDefaultTimeout(5000);
  const errors = [];
  page.on("pageerror", (e) => errors.push(e.message));
  await context.route("**/*", async (route) => {
    const u = new URL(route.request().url());
    if (u.origin === home)
      return route.fulfill({ contentType: "text/html", body: host });
    if (u.origin === app && u.pathname === "/")
      return route.fulfill({ contentType: "text/html", body: doc });
    if (
      u.origin === app &&
      ["/home-shell.mjs", "/ai-capture.mjs", "/desk.css"].includes(u.pathname)
    )
      return route.fulfill({
        contentType: u.pathname.endsWith("css")
          ? "text/css"
          : "application/javascript",
        body: await readFile(new URL(".." + u.pathname, import.meta.url)),
      });
    return route.abort();
  });
  await page.goto(home);
  const f = page.frames().find((f) => f.url().startsWith(app));
  assert(f);
  const click = (id) => f.locator("#" + id).click();
  const wait = (id) => f.locator("#" + id).waitFor({ state: "visible" });
  await click("share-preview");
  await wait("capture-download");
  assert.equal(
    await f.evaluate(() => {
      document.getElementById("capture-review").click();
      return window.reviews.length;
    }),
    0,
  );
  await click("capture-review");
  assert.equal(await f.evaluate(() => window.reviews[0][0]), "image/jpeg");
  await click("capture-again");
  await page.waitForFunction(() => window.messages.length >= 3);
  assert(
    await f
      .locator("#capture-tools")
      .evaluate((e) => e.clientWidth >= e.scrollWidth),
  );
  const dl = page.waitForEvent("download");
  await click("capture-download");
  assert.equal((await dl).suggestedFilename(), "pside-preview.jpg");
  assert.equal(await f.evaluate(() => window.reviews.length), 1);
  await click("capture-stop");
  await page.waitForFunction(() => window.messages.includes("stop"));
  await wait("share-preview");
  await click("share-preview");
  await wait("capture-download");
  assert(await f.locator("#capture-review").isHidden());
  await f
    .locator("#frame > psibase-home")
    .evaluate((el) => (el.style.width = "220px"));
  await f.getByText("Preview resized.", { exact: false }).waitFor();
  assert.equal(await f.locator("#capture-download").getAttribute("href"), null);
  await click("capture-stop");
  await click("share-preview");
  await wait("capture-download");
  await f.selectOption("#project", "B");
  await wait("share-preview");
  assert.equal(await f.locator("#capture-download").getAttribute("href"), null);
  await page.evaluate(() => (window.denied = true));
  await click("share-preview");
  await f.getByText("Permission declined").waitFor();
  await click("capture-stop");
  await page.evaluate(() => (window.denied = false));
  await click("share-preview");
  await wait("capture-download");
  await f.evaluate(() =>
    document.querySelector("#frame iframe").setAttribute("inert", ""),
  );
  await f.locator("#capture-tools").waitFor({ state: "hidden" });
  await page.waitForFunction(
    () => window.messages.filter((m) => m === "stop").length === 5,
  );
  assert.deepEqual(await page.evaluate(() => window.messages), [
    "request",
    "frame",
    "frame",
    "stop",
    "request",
    "frame",
    "stop",
    "request",
    "frame",
    "stop",
    "request",
    "stop",
    "request",
    "frame",
    "stop",
  ]);
  await page.goto(app);
  assert.equal(await page.locator("#share-preview").count(), 0);
  assert.deepEqual(errors, []);
  console.log(
    "Passed restricted preview exchange, download, explicit review, denial, teardown and direct-host guard.",
  );
} finally {
  await browser.close();
}
