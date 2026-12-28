// The strip a page shows while it waits for the supervisor (common-lib
// progress-strip.ts, from the supervisor's reports: Supervisor progress.ts).
// In Chromium with a virtual passkey, against a running node with the home
// page (`www`) and the wallet (`tokens`) installed, and the development
// sign-up provider.
//
//   PSIBASE_HOST=<host> NODE_EXTRA_CA_CERTS=~/.psibase-dev-ca/ca.pem node progress.mjs <port>
//
// The rules it holds the pages to:
//   - on a slow load the strip appears, says what is being waited for in
//     the supervisor's words, moves nothing on the page, takes no clicks,
//     and is gone from the document once the page has what it asked for;
//   - it is dark on a dark page and light on a light one;
//   - on a fast load it never appears;
//   - an idle page is sent no report and holds no strip;
//   - a page can listen to the same reports itself;
//   - what the supervisor fetches ahead in the background is not reported.
//
// OPEN (issue 3518): the wallet's page is host-only, and a host-only page
// draws no strip; steps 2 to 4 wait for one.
//
// Every step prints "ok" or "FAIL"; the first failure ends the run.
// Screenshots go to PROGRESS_SHOTS (default /tmp/progress-shots).
import fs from "node:fs";

import { S, SIGN_IN, accounts, check, done, person, readableName, root, signUp, step, wallet, welcome } from "./signin-lib.mjs";

const shots = process.env.PROGRESS_SHOTS ?? "/tmp/progress-shots";
fs.mkdirSync(shots, { recursive: true });
const HOME = `${S}://www.${root}/`;
const WALLET = `${S}://${wallet}.${root}/`;
const A = readableName("pg1");
accounts({ A });

const p = await person("A", true);
// What each top-level page saw of the strip and of the supervisor's reports.
await p.context.addInitScript(() => {
    if (window !== window.top) return;
    const seen = (window.__progress = { shown: 0, texts: [], reports: [], tops: [], frameAt: null, shownAt: null });
    const top = () => {
        const el = document.querySelector("#root, main, body > div");
        return el ? Math.round(el.getBoundingClientRect().top + window.scrollY) : null;
    };
    const look = () => {
        const host = document.querySelector("psibase-progress");
        if (!host) return;
        const text = host.shadowRoot?.querySelector(".strip")?.textContent ?? "";
        if (text && seen.texts[seen.texts.length - 1] !== text) seen.texts.push(text);
    };
    new MutationObserver((changes) => {
        for (const c of changes)
            for (const n of c.addedNodes)
                if (n.nodeName === "IFRAME" && n.id === "iframe-supervisor") seen.frameAt ??= performance.now();
                else if (n.nodeName === "PSIBASE-PROGRESS") {
                    seen.shown += 1;
                    seen.shownAt ??= performance.now();
                    seen.tops.push(top());
                    new MutationObserver(look).observe(n.shadowRoot, { subtree: true, childList: true, characterData: true });
                    look();
                }
    }).observe(document, { subtree: true, childList: true });
    window.addEventListener("message", (e) => {
        if (e.data?.type !== "SUPERVISOR_PROGRESS") return;
        seen.reports.push(e.data.payload);
    });
});
const saw = (page) => page.evaluate(() => window.__progress);
const stripNow = (page) =>
    page.evaluate(() => {
        const host = document.querySelector("psibase-progress");
        const strip = host?.shadowRoot?.querySelector(".strip");
        if (!host || !strip) return null;
        const box = strip.getBoundingClientRect();
        const style = getComputedStyle(strip);
        return {
            on: strip.classList.contains("on"),
            dark: strip.classList.contains("dark"),
            text: strip.textContent,
            top: box.top,
            height: box.height,
            width: box.width,
            position: getComputedStyle(host).position,
            pointerEvents: getComputedStyle(host).pointerEvents,
            background: style.backgroundColor,
            color: style.color,
        };
    });
const slow = (ms) =>
    p.cdp.send("Network.emulateNetworkConditions", { offline: false, latency: ms, downloadThroughput: -1, uploadThroughput: -1 });
const emptyCache = async () => {
    await p.cdp.send("Network.enable");
    await p.cdp.send("Network.clearBrowserCache");
};
const walletUp = (page) => page.waitForFunction(() => /YOUR TOKENS/i.test(document.body.innerText), null, { timeout: 60000 });
/** Loads the wallet slowly and returns what the strip looked like while it was up. */
const slowWalletLoad = async (page, scheme) => {
    // The wallet's own theme (the shared UI keeps it under this key).
    await page.evaluate((scheme) => localStorage.setItem("vite-ui-theme", scheme), scheme);
    await emptyCache();
    await slow(250);
    await page.goto(WALLET, { waitUntil: "commit" });
    await page.waitForFunction(() => document.querySelector("psibase-progress")?.shadowRoot?.querySelector(".strip.on"), null, { timeout: 30000 });
    // Faded in, and saying what is waited for (for the picture).
    await page.waitForTimeout(300);
    await page
        .waitForFunction(() => document.querySelector("psibase-progress")?.shadowRoot?.querySelector(".detail")?.textContent, null, { timeout: 5000 })
        .catch(() => {});
    const during = await stripNow(page);
    await page.screenshot({ path: `${shots}/wallet-${scheme}-loading.png` });
    await page.screenshot({ path: `${shots}/wallet-${scheme}-strip.png`, clip: { x: 0, y: 0, width: 1280, height: 90 } });
    await walletUp(page);
    await page.waitForFunction(() => !document.querySelector("psibase-progress"), null, { timeout: 15000 });
    await slow(0);
    await page.screenshot({ path: `${shots}/wallet-${scheme}-loaded.png` });
    return during;
};

await step(p, `${A} signs up at the wallet`, async (page) => {
    await page.goto(`${SIGN_IN}?app=${wallet}&path=%2F`);
    await welcome(page);
    await signUp(p, A, { host: `${wallet}.${root}` });
    await walletUp(p.page);
    const seen = await saw(p.page);
    return `the wallet's first load: strip shown ${seen.shown} time(s)`;
});

let lightTop;
await step(p, "a slow load of the wallet: the strip appears, says what is waited for, covers the top edge without moving the page, and is gone when the wallet is there", async (page) => {
    const during = await slowWalletLoad(page, "light");
    const seen = await saw(page);
    check(seen.shown === 1, `the strip was put in the page ${seen.shown} times`);
    check(during.position === "fixed" && during.top === 0 && during.height <= 28, `it is not a thin strip fixed at the top: ${JSON.stringify(during)}`);
    check(during.pointerEvents === "none", "it takes clicks");
    check(seen.texts.every((t) => t.startsWith("Loading…")), `it said: ${seen.texts.join(" | ")}`);
    check(seen.texts.some((t) => /fetching components \(\d+ so far\)|asking [a-z0-9-]+|waiting for your vault/.test(t)), `it never said what was waited for: ${seen.texts.join(" | ")}`);
    check(!seen.texts.some((t) => / of \d+/.test(t)), "it named a total");
    check(seen.reports.length > 0, "the supervisor reported nothing");
    // The page's content is where it is without the strip.
    lightTop = await page.evaluate(() => {
        const el = document.querySelector("#root, main, body > div");
        return Math.round(el.getBoundingClientRect().top + window.scrollY);
    });
    check(seen.tops.every((t) => t === null || t === lightTop), `the page's content moved: ${seen.tops} then ${lightTop}`);
    check(!during.dark, "it was dark on a light page");
    check((await stripNow(page)) === null, "it is still in the document");
    return `said: ${seen.texts.map((t) => t.replace("Loading…", "").trim() || "(nothing yet)").join(" → ")}; ${during.color} on ${during.background}`;
});

await step(p, "the same on a dark page: the strip is dark", async (page) => {
    const during = await slowWalletLoad(page, "dark");
    check(during.dark, `it was light on a dark page: ${JSON.stringify(during)}`);
    return `${during.color} on ${during.background}`;
});

await step(p, "an ordinary load: nothing is shown before the page has waited 300 ms", async (page) => {
    await page.goto(WALLET);
    await walletUp(page);
    await page.waitForTimeout(800);
    const seen = await saw(page);
    // The page starts to wait when its first request makes the supervisor's frame.
    check(seen.frameAt !== null, "the wallet made no supervisor frame");
    if (seen.shown === 0) return "the wallet was there in under 300 ms: not shown";
    const waited = Math.round(seen.shownAt - seen.frameAt);
    check(waited >= 295, `the strip appeared after ${waited} ms of waiting`);
    check((await stripNow(page)) === null, "it is still in the document");
    return `shown after ${waited} ms of waiting, and gone when the wallet was there`;
});

await step(p, "the page left alone: no strip, and the supervisor sends it no report", async (page) => {
    await page.waitForTimeout(1500);
    const before = (await saw(page)).reports.length;
    await page.waitForTimeout(5000);
    const seen = await saw(page);
    check(seen.reports.length === before, `${seen.reports.length - before} report(s) arrived while nothing was asked`);
    check((await stripNow(page)) === null, "a strip is in the document");
    return "0 reports in 5 s";
});

await step(p, "a page can listen itself: a call is reported from `waiting` to `idle`, in the supervisor's words", async (page) => {
    const shownBefore = (await saw(page)).shown;
    const heard = await page.evaluate(async (service) => {
        const { getSupervisor } = await import("/common/common-lib.js");
        const supervisor = getSupervisor();
        const got = [];
        const stop = supervisor.onProgress((p) => got.push(p));
        await supervisor.functionCall({ service: "accounts", plugin: "query", intf: "api", method: "getAccount", params: [service] });
        await new Promise((r) => setTimeout(r, 400));
        stop();
        return got;
    }, wallet);
    const steps = heard.map((h) => h.step);
    check(steps[0] === "waiting" && steps[steps.length - 1] === "idle", `it heard ${JSON.stringify(steps)}`);
    check(heard.some((h) => h.step === "asking" && h.service === "accounts"), `it was not told which service was asked: ${JSON.stringify(heard)}`);
    check((await saw(page)).shown === shownBefore && (await stripNow(page)) === null, "the strip came back for a later call");
    return steps.join(" → ");
});

await step(p, "the home page, slowly, for the first time: the strip while the feed is fetched; then the supervisor fetches ahead in the background and reports none of it", async (page) => {
    await emptyCache();
    await slow(250);
    await page.goto(HOME, { waitUntil: "commit" });
    // A new app for this account: the sign-in page asks which account it
    // may see, and the home page is there when its feed has a block.
    let chose = false;
    let shot = false;
    for (const end = Date.now() + 90000; ; ) {
        check(Date.now() < end, "the home page's feed did not arrive");
        const text = await page.locator("body").innerText().catch(() => "");
        const home = new URL(page.url()).host === `www.${root}`;
        if (home && !shot && (await stripNow(page))?.on) {
            shot = true;
            await page.waitForTimeout(250);
            await page.screenshot({ path: `${shots}/home-loading.png` }).catch(() => {});
        }
        if (home && /block [\d,]+/i.test(text)) break;
        if (!chose && (await page.locator(`text=Continue as ${A}`).first().isVisible().catch(() => false))) {
            chose = true;
            await page.click(`text=Continue as ${A}`).catch(() => {});
        }
        await page.waitForTimeout(50);
    }
    await page.waitForFunction(() => !document.querySelector("psibase-progress"), null, { timeout: 60000 });
    await slow(0);
    const supervisor = page.frames().find((f) => new URL(f.url()).host === `supervisor.${root}`);
    check(supervisor, "the home page has no supervisor frame");
    // From here the page waits for nothing. The supervisor fetches ahead
    // what the home page asked it to (the wallet, for one)...
    const before = await saw(page);
    let warmed = {};
    for (const end = Date.now() + 40000; Date.now() < end && !warmed[wallet]?.version; ) {
        warmed = await supervisor.evaluate(() => JSON.parse(localStorage.getItem("psibase.warmed.v1") ?? "{}"));
        await page.waitForTimeout(200);
    }
    check(warmed[wallet]?.version, `nothing was fetched ahead in 40 s: ${JSON.stringify(warmed)}`);
    const after = await saw(page);
    // ...and tells the page nothing of it.
    check(after.reports.length === before.reports.length, `${after.reports.length - before.reports.length} report(s) arrived while it fetched ahead: ${JSON.stringify(after.reports.slice(before.reports.length))}`);
    check(after.shown === before.shown && (await stripNow(page)) === null, "a strip appeared while it fetched ahead");
    return `strip shown ${after.shown} time(s) on the load, saying: ${[...new Set(after.texts.map((t) => t.replace("Loading…", "").replace(/\d+/, "N").trim()))].join(" → ")}; fetched ahead: ${Object.keys(warmed).filter((a) => warmed[a].version).join(", ")}; 0 reports of it`;
});

await done(`account: ${A}; screenshots in ${shots}`);
