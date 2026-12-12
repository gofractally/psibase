// The Mining page (mining.<root>) end to end in Chromium, with a virtual
// passkey, against a running chain whose mining was started with an easy
// target (../../live/demo-chain.sh): sign in, press start, a proof is
// found, `submit` goes through, the window is paid, the page shows the
// payment. Also: nothing runs before the press and nothing for a visitor;
// the rates measured, per thread and together; what the graphics
// processor answered; screenshots light, dark and at phone width. And STOP,
// strictly, REPEATS times (default 20) with every thread the device has:
// see "stop stops it" below.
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
// WHAT THE PAGE'S THREADS SAY, AND WHEN (for the stop step): every message a background thread delivers to the page
// is noted with its time, and whether the page had terminated that thread by then.
await p.context.addInitScript(() => {
    const Real = window.Worker;
    const seen = (window.__threads = { made: 0, terminated: 0, messages: [] });
    window.Worker = class extends Real {
        constructor(...args) {
            super(...args);
            seen.made++;
            let ended = false;
            this.addEventListener("message", (event) => seen.messages.push({ at: performance.now(), kind: event.data?.kind, count: event.data?.count ?? 0, ended }));
            const terminate = this.terminate.bind(this);
            this.terminate = () => {
                ended = true;
                seen.terminated++;
                terminate();
            };
        }
    };
});
// What the browser asks of the chain (the page's requests, and its plugin's in the supervisor's frame: queries of the
// mining service and transactions are POSTs), with their times; a query of the mining service by what it reads:
// "work" (the reading of the work, which is also what sends the account's `note`) or "proofs" (a collection).
const asked = [];
p.context.on("request", (r) => {
    const url = new URL(r.url());
    if (r.method() !== "POST" || !url.host.endsWith(root)) return;
    const body = r.postData() ?? "";
    const what = url.host === `mining.${root}` ? (body.includes("noteDue") ? "work" : body.includes("proofs(") ? "proofs" : "query") : "";
    asked.push({ at: Date.now(), path: `${url.host.slice(0, -root.length - 1)}${url.pathname}`, what });
});
// The actions of the transactions the host publishes (it says each one on the console), with their times.
const published = [];
page.on("console", (m) => {
    for (const [, method] of m.text().matchAll(/"method":\s*"(\w+)"/g)) published.push({ at: Date.now(), method });
});
/**
 * After a press that must end the hashing: how long until the browser lists no background thread of the page (ms,
 * from the press: `since` is the page's own clock when its handler ran, which is this process's clock too), failing
 * if any is left after `WITHIN` ms.
 */
const WITHIN = Number(process.env.STOP_WITHIN_MS ?? 250);
const threadsGone = async (since) => {
    for (;;) {
        const left = workers(p);
        const took = Date.now() - since;
        if (left === 0) return took;
        check(took <= WITHIN, `${left} background thread(s) still alive ${took} ms after the press (the bound is ${WITHIN} ms)`);
        await page.waitForTimeout(5);
    }
};
await step(p, `sign up as ${name} and arrive at the page`, async () => {
    await page.goto(`${MINING}/`);
    // The page's host answers visitors: its own "Sign in" starts the round.
    await page.waitForFunction((host) => location.host !== host || !!document.querySelector("#sign-in, #start"), `mining.${root}`, { timeout: T });
    if (await page.locator("#sign-in").isVisible().catch(() => false)) await page.click("#sign-in");
    await carryOn(p, name, async () => new URL(page.url()).host === `mining.${root}` && (await page.locator("#start").isVisible()));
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
    const first = await page.locator("#found li").first().getAttribute("data-state");
    check(first === "waiting" || first === "paid", `the first proof is ${first}: ${await text(p, "#found")}`);
    await shot(p, "01-mining-light");
    return `${await text(p, "#proofs")} proof(s); ${await page.locator("#found li").first().innerText()}`;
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
            Object.defineProperty(document, "hidden", { configurable: true, get: () => hidden });
            document.dispatchEvent(new Event("visibilitychange"));
            return Date.now();
        }, hidden);
    const hidden = await hide(true);
    const gone = await threadsGone(hidden);
    await page.waitForFunction(() => document.querySelector("#status")?.textContent?.includes("Paused"), null, { timeout: T });
    // While paused the work is not read (which would send the account's `note` for work nobody hashes) and no proof
    // is sent, once what was on its way has ended (3 s); proofs sent before are still collected (`pay`).
    await page.waitForTimeout(8000);
    check(workers(p) === 0, `${workers(p)} background thread(s) while hidden`);
    const reads = asked.filter((a) => a.at > hidden + 3000 && a.what === "work");
    check(reads.length === 0, `the paused page read the work ${reads.length} time(s), the first ${reads[0]?.at - hidden} ms after it was hidden`);
    const sent = published.filter((t) => t.at > hidden + 3000 && t.method !== "pay");
    check(sent.length === 0, `the paused page's account published: ${JSON.stringify(sent.slice(0, 4).map((t) => `${t.method} at +${t.at - hidden} ms`))}`);
    measured.hiddenGoneMs = gone;
    await hide(false);
    await page.waitForFunction(() => document.querySelector("#status")?.textContent?.includes("Mining for"), null, { timeout: T });
    // (Seen again, the page reads the work anew before its threads start.)
    for (const end = Date.now() + 15000; workers(p) === 0; await page.waitForTimeout(50)) check(Date.now() < end, "mining did not start again within 15 s of the page being seen");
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

// STOP, STRICTLY (gofractally/psibase#2506: "one background thread was still alive 0.5 s after Stop"). With every
// thread the device has, at full effort, REPEATS times: Start, hash for a few seconds, Stop; then
//   - the browser lists NO background thread of the page within WITHIN ms of the press (a thread that is in a batch
//     ends when the batch does; the worker keeps its batches near 50 ms);
//   - over the next 2 s no thread is listed again, no message of any thread reaches the page (no hash is counted, no
//     proof found), and the rate shown is 0;
//   - from 3 s after the press (what was already on its way has ended: at most one reading of the work with its
//     note, and the one proof that was being sent) to 7 s (longer than the 3 s between two readings of the work)
//     NOTHING is asked of the chain: no query, no transaction;
//   - and Start then works again (the next repeat's first lines).
const REPEATS = Number(process.env.STOP_REPEATS ?? 20);
await step(p, `stop stops it, ${REPEATS} times with every thread`, async () => {
    await threadsOnly();
    const all = Math.max(1, measured.cores ?? 4);
    const took = [];
    /** For each repeat, when the last request of what was on its way left (ms after the press; 0: none). */
    const tail = [];
    for (let n = 1; n <= REPEATS; n++) {
        const say = (what) => `repeat ${n}: ${what}`;
        if (!(await page.locator("#stop").count())) await page.click("#start");
        await page.waitForSelector("#stop", { timeout: T });
        if (n === 1) {
            await setThreads(all);
            await page.fill("#effort", "100");
        }
        // (Start works: also after the Stop of the repeat before.)
        await page.waitForFunction(() => !["0", undefined].includes(document.querySelector("#rate")?.textContent ?? undefined), null, { timeout: 30000 }).catch(async () => {
            throw new Error(say(`no hash was counted within 30 s of Start; the page says ${JSON.stringify(await text(p, "#status"))}, ${workers(p)} background thread(s)`));
        });
        await page.waitForTimeout(1000 + Math.random() * 3000);
        check(workers(p) === all, say(`${workers(p)} background thread(s) for ${all} before the press`));
        const [pressed, pressedInPage] = await page.evaluate(() => {
            const at = [Date.now(), performance.now()];
            document.querySelector("#stop").click();
            return at;
        });
        took.push(await threadsGone(pressed).catch((e) => Promise.reject(new Error(say(e.message)))));
        await page.waitForSelector("#start", { timeout: T });
        // Two seconds of quiet.
        for (const end = Date.now() + 2000; Date.now() < end; ) {
            check(workers(p) === 0, say(`${workers(p)} background thread(s) ${Date.now() - pressed} ms after the press`));
            await page.waitForTimeout(50);
        }
        const late = await page.evaluate((since) => {
            const seen = window.__threads;
            const after = seen.messages.filter((m) => m.at > since);
            seen.messages.length = 0;
            return { made: seen.made, terminated: seen.terminated, messages: after.length, hashes: after.reduce((sum, m) => sum + (m.kind === "hashes" ? m.count : 0), 0), proofs: after.filter((m) => m.kind === "found").length };
        }, pressedInPage);
        check(late.terminated === late.made, say(`the page made ${late.made} threads and terminated ${late.terminated}`));
        check(late.messages === 0, say(`${late.messages} message(s) of a thread reached the page after the press: ${late.hashes} hashes, ${late.proofs} proof(s)`));
        check((await text(p, "#rate")) === "0", say(`a rate after Stop: ${await text(p, "#rate")}`));
        // Nothing asked of the chain once what was on its way has ended.
        await page.waitForTimeout(Math.max(0, pressed + 7000 - Date.now()));
        const after = asked.filter((a) => a.at > pressed + 3000);
        check(after.length === 0, say(`asked of the chain after Stop: ${JSON.stringify(after.slice(0, 4).map((a) => `${a.path} at +${a.at - pressed} ms`))}`));
        const sent = published.filter((t) => t.at > pressed + 3000);
        check(sent.length === 0, say(`published after Stop: ${JSON.stringify(sent.slice(0, 4).map((t) => `${t.method} at +${t.at - pressed} ms`))}`));
        tail.push(Math.max(0, ...asked.filter((a) => a.at > pressed).map((a) => a.at - pressed)));
        check(workers(p) === 0, say(`${workers(p)} background thread(s) 7 s after the press`));
    }
    measured.stopThreads = all;
    measured.stopGoneMs = took;
    measured.stopLastRequestMs = tail;
    return `${all} threads; ms until none was listed, each repeat: ${took.join(" ")} (the bound: ${WITHIN}); ms until the last request of what was on its way: ${tail.join(" ")} (the bound: 3000); in all: ${await text(p, "#proofs")} proof(s), paid ${await text(p, "#paid")}`;
});

fs.writeFileSync(`${shots}/measured.json`, JSON.stringify(measured, null, 2));
console.log("measured:", JSON.stringify(measured));
await done();
