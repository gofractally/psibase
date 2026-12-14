// The Mining page (mining.<root>) end to end in Chromium, with a virtual
// passkey, against a running chain whose mining was started with an easy
// target (../../live/demo-chain.sh): sign in, press start, a proof is
// found, `submit` goes through, the window is paid, the page shows the
// payment. Also: nothing runs before the press and nothing for a visitor;
// the rates measured, per thread and together; what the graphics
// processor answered; screenshots light, dark and at phone width.
//
// Run from a directory that holds node_modules/playwright-core:
//   PSIBASE_HOST=<host> NODE_EXTRA_CA_CERTS=<ca.pem> SHOTS=<dir> node mining.mjs <port>
import fs from "node:fs";

import { T, browser, carryOn, check, done, originOf, person, rand, root, shots, step } from "../../../Home/ui/e2e/lib.mjs";

const MINING = originOf("mining");
const name = "mine" + rand();
const shot = (p, label) => p.page.screenshot({ path: `${shots}/${label}.png`, fullPage: true });
const text = (p, sel) => p.page.locator(sel).innerText({ timeout: T });
/** "1.2 million" -> 1200000 */
const rateOf = (words) => {
    const [n, unit] = words.split(" ");
    return Number(n) * ({ thousand: 1e3, million: 1e6, billion: 1e9, trillion: 1e12 }[unit] ?? 1);
};
const measured = {};

// ---- a visitor: no account, nothing hashed ---------------------------------
const visitor = await person();
// The page's own background threads: Playwright also lists the supervisor's worker, which is not the miner's.
const workers = (p) => p.page.workers().filter((w) => new URL(w.url()).host === `mining.${root}`).length;
await step(visitor, "a visitor with no account is asked to sign in and nothing is hashed", async () => {
    await visitor.page.goto(`${MINING}/`);
    await visitor.page.waitForFunction((host) => location.host !== host || !!document.querySelector("#signed-out, #start"), `mining.${root}`, { timeout: T });
    // On a network whose gate sends a visitor to the sign-in page, that is where a visitor is; else the page says "Sign in".
    const here = new URL(visitor.page.url()).host;
    if (here === `mining.${root}`) {
        check(await visitor.page.locator("#signed-out").isVisible(), "the page did not ask the visitor to sign in");
        check((await visitor.page.locator("#start").count()) === 0, "a visitor was offered the start button");
    }
    await visitor.page.waitForTimeout(1500);
    check(workers(visitor) === 0, `a visitor's page started ${workers(visitor)} background thread(s)`);
    return here === `mining.${root}` ? "the page asks to sign in" : `sent to ${here}`;
});
await visitor.context.close();

// ---- a miner ----------------------------------------------------------------
const p = await person({ width: 1100, height: 1000 });
const { page } = p;
await step(p, `sign up as ${name} and arrive at the page`, async () => {
    await page.goto(`${MINING}/`);
    // The page's host answers visitors: its own "Sign in" starts the round.
    await page.waitForFunction((host) => location.host !== host || !!document.querySelector("#sign-in, #start"), `mining.${root}`, { timeout: T });
    if (await page.locator("#sign-in").isVisible().catch(() => false)) await page.click("#sign-in");
    // (A sign-up ends in Home, at the welcome: the new account then comes back to this page, at its own address.)
    // At this page's own address the new account is nobody yet: its "Sign in" once more, and the round as that account.
    let again = false;
    await carryOn(
        p,
        name,
        async () => {
            if (new URL(page.url()).host !== `mining.${root}`) return false;
            if (await page.locator("#start").isVisible()) return true;
            if (p.arrived !== undefined && !again && (await page.locator("#sign-in").isVisible().catch(() => false))) {
                again = true;
                await page.click("#sign-in");
            }
            return false;
        },
        150000,
        `${MINING}/`,
    );
    check((await text(p, "#status")).includes(`@${name}`), "the page does not say whom it pays");
    return await text(p, "#status");
});

await step(p, "nothing runs before the press", async () => {
    await page.waitForTimeout(2000);
    check(workers(p) === 0, `${workers(p)} background thread(s) before start`);
    check((await text(p, "#rate")) === "0", `a rate before start: ${await text(p, "#rate")}`);
    check((await text(p, "#what")).includes("faucet"), "the page does not say it is a faucet");
});

await step(p, "what the graphics processor answered", async () => {
    const adapter = await page.evaluate(async () => {
        if (!navigator.gpu) return "navigator.gpu is undefined";
        const a = await navigator.gpu.requestAdapter();
        return a ? `an adapter: ${[a.info?.vendor, a.info?.architecture, a.info?.device, a.info?.description].filter(Boolean).join(" ") || "(unnamed)"}` : "navigator.gpu.requestAdapter() answered null";
    });
    await page.waitForSelector("#graphics", { timeout: T });
    measured.gpuAdapter = adapter;
    measured.gpuLine = await text(p, "#graphics");
    measured.browser = `${browser.version()} (${await page.evaluate(() => navigator.userAgent)})`;
    measured.cores = await page.evaluate(() => navigator.hardwareConcurrency);
    return `${adapter} | page: ${measured.gpuLine}`;
});

// The rate of the threads: effort 100%, the graphics processor off if there is one.
const threadsOnly = async () => {
    if (await page.locator("#use-graphics").count()) {
        if ((await page.locator("#use-graphics").getAttribute("aria-checked")) === "true") await page.click("#use-graphics");
    }
};
const setThreads = async (n) => {
    for (let i = 0; i < 64 && Number(await text(p, "#threads")) > n; i++) await page.click("#fewer");
    for (let i = 0; i < 64 && Number(await text(p, "#threads")) < n; i++) await page.click("#more");
    check(Number(await text(p, "#threads")) === n, `the page has ${await text(p, "#threads")} threads, not ${n}`);
};
const settle = async (seconds = 8) => {
    await page.waitForTimeout(seconds * 1000);
    return rateOf(await text(p, "#rate"));
};

await step(p, "one press starts it: threads hash and the figures appear", async () => {
    await threadsOnly();
    await setThreads(1);
    await page.fill("#effort", "100");
    await page.click("#start");
    await page.waitForSelector("#stop", { timeout: T });
    await page.waitForFunction(() => !["0", undefined].includes(document.querySelector("#rate")?.textContent ?? undefined), null, { timeout: T });
    check(workers(p) === 1, `${workers(p)} background thread(s) for 1 thread`);
    check((await text(p, "#status")).includes(`Mining for @${name}`), await text(p, "#status"));
    check((await text(p, "#target")) !== "—", "no target shown");
    measured.oneThread = await settle();
    return `1 thread: ${measured.oneThread.toLocaleString()} hashes a second; target ${await text(p, "#target")}; a proof ${await text(p, "#wait")}`;
});

await step(p, "a proof is found and submit goes through", async () => {
    await page.waitForFunction(() => Number(document.querySelector("#proofs")?.textContent) >= 1, null, { timeout: 120000 });
    // ONE THAT THE CHAIN TOOK, not "the newest in the list". On the test node of demo-chain.sh the newest were
    // seen "not taken: the block id is not a block of this chain within the freshness limit" while others were
    // taken and paid (2026-12-14; that node's head does not move while nothing is sent to it, so its blocks
    // are not a second apart while a browser sends several proofs a second; why exactly is not established).
    const taken = page.locator('#found li[data-state="waiting"], #found li[data-state="paid"]');
    await taken.first().waitFor({ timeout: 60000 }).catch(() => undefined);
    check((await taken.count()) >= 1, `no proof was taken: ${(await text(p, "#found")).slice(0, 400)}`);
    await shot(p, "01-mining-light");
    return `${await text(p, "#proofs")} proof(s); ${await taken.first().innerText()}`;
});

await step(p, "the window is paid and the page shows the payment", async () => {
    await page.waitForFunction(() => !!document.querySelector('#found li[data-state="paid"]') && !document.querySelector("#paid")?.textContent?.startsWith("0 "), null, { timeout: 180000 });
    await shot(p, "02-paid-light");
    return `paid: ${await text(p, "#paid")}; ${await page.locator('#found li[data-state="paid"]').first().innerText()}`;
});

await step(p, "the rate with more threads, and with half the effort", async () => {
    const all = Math.max(2, Math.min(measured.cores, 8));
    await setThreads(all);
    await page.waitForFunction((n) => true, all);
    await page.waitForTimeout(1500);
    check(workers(p) === all, `${workers(p)} background thread(s) for ${all}`);
    measured.threads = all;
    measured.allThreads = await settle(10);
    await page.fill("#effort", "50");
    measured.halfEffort = await settle(10);
    await page.fill("#effort", "100");
    check(measured.halfEffort < measured.allThreads * 0.8, `half the effort did not lower the rate: ${measured.halfEffort} against ${measured.allThreads}`);
    return `${all} threads: ${measured.allThreads.toLocaleString()} a second; at 50% effort ${measured.halfEffort.toLocaleString()}`;
});

await step(p, "the graphics processor's rate, where there is one", async () => {
    if (!(await page.locator("#use-graphics").count())) return `none to measure: ${measured.gpuAdapter}`;
    await page.click("#use-graphics");
    measured.gpu = await settle(10);
    await threadsOnly();
    return `${measured.gpu.toLocaleString()} hashes a second`;
}, false);

await step(p, "hidden: mining pauses, unless the person chose to keep going", async () => {
    const hide = (hidden) =>
        page.evaluate((hidden) => {
            // (The tab's own word, both ways it is said: the page asks the dock's helper, which at the page's
            // own address goes by `visibilityState`.)
            Object.defineProperty(document, "hidden", { configurable: true, get: () => hidden });
            Object.defineProperty(document, "visibilityState", { configurable: true, get: () => (hidden ? "hidden" : "visible") });
            document.dispatchEvent(new Event("visibilitychange"));
        }, hidden);
    await hide(true);
    await page.waitForFunction(() => document.querySelector("#status")?.textContent?.includes("Paused"), null, { timeout: T });
    await page.waitForTimeout(500);
    check(workers(p) === 0, `${workers(p)} background thread(s) while hidden`);
    await hide(false);
    await page.waitForFunction(() => document.querySelector("#status")?.textContent?.includes("Mining for"), null, { timeout: T });
    check(workers(p) > 0, "mining did not start again when the page was seen");
    await page.click("#keep-going");
    await hide(true);
    await page.waitForTimeout(1500);
    check(workers(p) > 0 && (await text(p, "#status")).includes("Mining for"), "mining stopped although the person chose to keep going");
    await hide(false);
    await page.click("#keep-going");
});

await step(p, "dark, and a phone's width", async () => {
    await p.context.addInitScript(() => {});
    await page.emulateMedia({ colorScheme: "dark" });
    await page.evaluate(() => {
        localStorage.setItem("vite-ui-theme", "dark");
        document.documentElement.classList.remove("light");
        document.documentElement.classList.add("dark");
    });
    await page.waitForTimeout(500);
    await shot(p, "03-mining-dark");
    await page.setViewportSize({ width: 390, height: 844 });
    await page.waitForTimeout(500);
    const wide = await page.evaluate(() => document.documentElement.scrollWidth > window.innerWidth + 1);
    check(!wide, "the page is wider than a phone's screen");
    await shot(p, "04-phone-dark");
    await page.evaluate(() => {
        localStorage.setItem("vite-ui-theme", "light");
        document.documentElement.classList.remove("dark");
        document.documentElement.classList.add("light");
    });
    await page.emulateMedia({ colorScheme: "light" });
    await page.waitForTimeout(500);
    await shot(p, "05-phone-light");
    await page.setViewportSize({ width: 1100, height: 1000 });
});

await step(p, "stop stops it", async () => {
    await page.click("#stop");
    await page.waitForSelector("#start", { timeout: T });
    await page.waitForTimeout(500);
    check(workers(p) === 0, `${workers(p)} background thread(s) after stop`);
    return `in all: ${await text(p, "#proofs")} proof(s), paid ${await text(p, "#paid")}`;
});

fs.writeFileSync(`${shots}/measured.json`, JSON.stringify(measured, null, 2));
console.log("measured:", JSON.stringify(measured));
await done();
