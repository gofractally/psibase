// `sheetIn` OF ./in-home.mjs, CHECKED WITHOUT A CHAIN. Not a walk of Home: Home is a stand-in here, one page served
// by this file at `home.<a name of its own>`, with an app's page in `#stage` and the app's question page in `#ask`,
// held as Home holds a sheet (the class `hold` on `#ask`, under which the frame takes no pointer) and slid in by a
// transform, as Home's sheet is (Home/ui/src/dock.css: `#ask.hold iframe`, `#ask-body`, `sheet-down`).
//
//   1  a sheet held for its first moment and slid in: `sheetIn` answers only once the hold is over, and a press made
//      then lands in the sheet and nowhere else (six times over: a press made while the sheet is held and its box
//      is still moving goes to the framing page, and Playwright reports it as made; gofractally/psibase#2945);
//   2  a sheet that Home holds AGAIN while it stands: asked for during that later hold, answered only after it;
//   3  a hold that never ends, Home with no sheet, the question's page in the app's own frame and not in the sheet,
//      a tab that is not Home: each ends at the time given, saying which of these it was waiting for.
//
//   node in-home.selftest.mjs <port>
//
// `<port>`: where the stand-in listens, on 127.0.0.1 only and by HTTPS only (there is no default: take one of your
// own). Run from a directory that holds node_modules/playwright-core, as the walks are. Chromium (CHROME: its
// program; else Playwright's own in the user's cache). It needs `openssl` for the stand-in's certificate, as the
// walks do; the browser is told that one certificate's key and that the stand-in's names are this machine, and asks
// no name server. Its run folder is removed when it ends, passed, failed or out of time.
//
// TO SEE IT RED: in ./in-home.mjs, let `sheetIn` answer while the sheet is held (`if (state === "free" ||
// state === "held") return frame;`). Check 1 then says how often it answered while held and shows the presses that
// reached the framing page and not the sheet; check 2 says the hold was still on; the first line of 3 says "it
// answered". (Seen so on 2026-12-21: 3 FAILED, with three presses of six lost in check 1.)
import { execFileSync } from "node:child_process";
import { createHash, X509Certificate } from "node:crypto";
import fs from "node:fs";
import https from "node:https";
import os from "node:os";
import path from "node:path";
import { chromium } from "playwright-core";
import { sheetIn } from "./in-home.mjs";

const port = process.argv[2];
if (!/^\d+$/.test(port ?? "")) {
    console.error("usage: node in-home.selftest.mjs <port>   (the port the stand-in listens on, 127.0.0.1; there is no default)");
    process.exit(2);
}
/** The stand-in's network: a name nothing else has. */
const NAME = "sheet-in.test";
const root = `${NAME}:${port}`;
/** How long the stand-in holds a new sheet (Home: `ASK_HOLD_MS`), how long its box slides in, and the later hold. */
const HOLD = 1200, SLIDE = 200, AGAIN_AT = 1500, AGAIN_FOR = 900; // prettier-ignore
/** The whole run is no longer than this (ms). */
const WHOLE = 120000;

const run = fs.mkdtempSync(path.join(os.tmpdir(), "in-home-selftest-"));
let browser;
let server;
const tidy = async () => {
    await browser?.close().catch(() => {});
    server?.close();
    server?.closeAllConnections?.();
    fs.rmSync(run, { recursive: true, force: true });
};
const whole = setTimeout(async () => {
    console.log(`FAIL in-home.selftest: not ended in ${WHOLE / 1000} s`);
    await tidy();
    process.exit(1);
}, WHOLE);

// ------------------------------------------------------------------ the stand-in for Home
/** What each page heard: every press that reached it, and (the framing page) how `#ask` was marked then. */
const HEARS = (outer) =>
    `window.got = []; for (const t of ["pointerdown", "click"]) addEventListener(t, (e) => got.push(t + " on " + (e.target.id || e.target.tagName)${outer ? ` + ", #ask '" + (document.getElementById("ask")?.className ?? "") + "'"` : ""}), true);`;
const question = `<!doctype html><button id="decline" style="margin:150px 40px;padding:20px 60px">Decline</button><script>${HEARS(false)}</script>`;
/**
 * Home's page, as `how` says: "sheet" (held HOLD ms, then free), "again" (as "sheet", then held once more from
 * AGAIN_AT for AGAIN_FOR ms), "forever" (never released), "none" (no sheet), "in-stage" (the question's page is the
 * app's own frame).
 */
const home = (how) => `<!doctype html><style>
  body { margin: 0 } #stage iframe { width: 100%; height: 300px; border: 0 }
  #ask { position: absolute; inset: 0; display: flex; flex-direction: column; align-items: center; }
  #ask-body { width: 520px; height: 400px; animation: sheet-down ${SLIDE}ms ease-out; }
  #ask-body iframe { display: block; width: 100%; height: 100%; border: 0 }
  #ask.hold iframe { pointer-events: none }
  @keyframes sheet-down { from { transform: translateY(-100%); } to { transform: none; } }
</style>
<div id="stage"><iframe data-app="tokens" src="https://tokens.${root}/${how === "in-stage" ? "approve.html" : ""}"></iframe></div>
${how === "none" || how === "in-stage" ? "" : `<div id="ask" class="hold"><div id="ask-body"><iframe src="https://tokens.${root}/approve.html?request=1"></iframe></div></div>`}
<script>${HEARS(true)}
const ask = document.getElementById("ask");
${how === "sheet" || how === "again" ? `setTimeout(() => ask.classList.remove("hold"), ${HOLD});` : ""}
${how === "again" ? `setTimeout(() => ask.classList.add("hold"), ${AGAIN_AT}); setTimeout(() => ask.classList.remove("hold"), ${AGAIN_AT + AGAIN_FOR});` : ""}</script>`;

const key = path.join(run, "stand-in.key"), cert = path.join(run, "stand-in.pem"); // prettier-ignore
execFileSync("openssl", ["req", "-x509", "-newkey", "rsa:2048", "-nodes", "-keyout", key, "-out", cert, "-days", "2", "-subj", "/CN=the stand-in for Home"], { stdio: "ignore" });
const certPem = fs.readFileSync(cert);
/** Which page of Home the next load is given. */
let how = "sheet";
server = https.createServer({ key: fs.readFileSync(key), cert: certPem }, (req, res) => {
    const host = (req.headers.host ?? "").split(":")[0];
    res.setHeader("content-type", "text/html");
    if (host === `home.${NAME}`) return res.end(home(how));
    if (host === `tokens.${NAME}`) return res.end(req.url.startsWith("/approve.html") ? question : "<!doctype html><p>the app's own page</p>");
    res.statusCode = 404;
    res.end("<!doctype html><p>no such site</p>");
});
await new Promise((ok, no) => {
    server.once("error", (e) => no(new Error(`the stand-in could not listen on 127.0.0.1:${port}: ${e.message}`)));
    server.listen(Number(port), "127.0.0.1", ok);
}).catch(async (e) => {
    console.error(e.message);
    clearTimeout(whole);
    await tidy();
    process.exit(2);
});

// ------------------------------------------------------------------ the browser
const exe =
    process.env.CHROME ??
    path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
// (The stand-in's own certificate and no other; its names are this machine and no other name is anywhere.)
const spki = createHash("sha256").update(new X509Certificate(certPem).publicKey.export({ type: "spki", format: "der" })).digest("base64");
browser = await chromium.launch({
    executablePath: exe,
    headless: true,
    args: [`--ignore-certificate-errors-spki-list=${spki}`, `--host-resolver-rules=MAP *.${NAME} 127.0.0.1, MAP * ~NOTFOUND, EXCLUDE 127.0.0.1`],
});
const tab = async (which, address = `https://home.${root}/`) => {
    how = which;
    const context = await browser.newContext({ viewport: { width: 1280, height: 800 } });
    const page = await context.newPage();
    await page.goto(address, { waitUntil: "commit" });
    return { context, page };
};
const held = (page) => page.evaluate(() => document.getElementById("ask")?.classList.contains("hold") ?? false);

let failed = 0;
const say = (ok, what) => {
    if (!ok) failed++;
    console.log(`${ok ? "ok  " : "FAIL"} ${what}`);
};

// 1. A sheet held for its first moment and slid in.
{
    const RUNS = 6;
    let free = 0;
    let landed = 0;
    const lost = [];
    for (let i = 0; i < RUNS; i++) {
        const { context, page } = await tab("sheet");
        const sheet = await sheetIn(page, "tokens", root, { timeout: 10000 });
        if (!(await held(page))) free++;
        await sheet.locator("#decline").click({ timeout: 10000 });
        await page.waitForTimeout(100);
        const inner = await sheet.evaluate(() => window.got);
        const outer = await page.evaluate(() => window.got);
        if (inner.includes("click on decline") && outer.length === 0) landed++;
        else lost.push(`run ${i + 1}: the sheet heard [${inner.join("; ")}], the framing page [${outer.join("; ")}]`);
        await context.close();
    }
    say(free === RUNS && landed === RUNS, `a sheet held ${HOLD} ms and slid in: answered only once the hold was over (${free} of ${RUNS}), and the press then landed in the sheet and nowhere else (${landed} of ${RUNS})${lost.length ? ` — ${lost.join(" | ")}` : ""}`);
}

// 2. A sheet that is held again while it stands.
{
    const { context, page } = await tab("again");
    await sheetIn(page, "tokens", root, { timeout: 10000 });
    // (Asked for again once the later hold has begun.)
    await page.waitForFunction(() => document.getElementById("ask").classList.contains("hold"), undefined, { timeout: 10000 });
    const asked = Date.now();
    const sheet = await sheetIn(page, "tokens", root, { timeout: 10000 });
    const took = Date.now() - asked;
    const free = !(await held(page));
    await sheet.locator("#decline").click({ timeout: 10000 });
    await page.waitForTimeout(100);
    const inner = await sheet.evaluate(() => window.got);
    say(free && took >= AGAIN_FOR / 2 && inner.includes("click on decline"), `a sheet held again while it stands (${AGAIN_FOR} ms): asked for during that hold, answered ${took} ms later with the hold ${free ? "over" : "STILL ON"}, and the press then ${inner.includes("click on decline") ? "landed" : "DID NOT LAND"}`);
    await context.close();
}

// 3. What it says when it gives up.
const gives = async (label, which, address, want) => {
    const { context, page } = await tab(which, address);
    await page.waitForLoadState("load");
    const since = Date.now();
    const said = await sheetIn(page, "tokens", root, { timeout: 2000 }).then(
        () => "it answered",
        (e) => e.message,
    );
    say(said.includes(want) && Date.now() - since >= 2000, `${label}: ${said}`);
    await context.close();
};
await gives("a hold that never ends", "forever", undefined, "Home to let a press through to the sheet");
await gives("Home with no sheet", "none", undefined, "Home to show tokens's /approve.html in its sheet");
await gives("the question's page in the app's own frame, not in the sheet", "in-stage", undefined, "it is in another frame");
await gives("a tab that is not Home", "sheet", `https://tokens.${root}/approve.html`, "the tab to be Home");

clearTimeout(whole);
await tidy();
console.log(failed ? `\n${failed} FAILED` : "\nall held");
process.exit(failed ? 1 : 0);
