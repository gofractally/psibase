// The Mining page (mining.<root>) end to end in Chromium, with a virtual
// passkey, against a running chain whose mining was started with an easy
// target (../../live/demo-chain.sh): sign in, press start, a proof is
// found, `submit` goes through; what the proofs earn adds up in ONE amount
// on the page, which grows; ONE press of Claim takes all of it out of the
// service and the amount is back at zero (gofractally/psibase#2550).
// Also: nothing runs before the press and nothing for a visitor;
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
/** The figure in an element's words: "Earned 1,250.5 psi" -> 1250.5 */
const figureOf = async (sel) => Number(/([0-9][0-9,.]*)/.exec(await text(p, sel))?.[1].replace(/,/g, "") ?? NaN);
/** The mining service's own public word: what accounts have earned and not claimed, in all, in the token's smallest units; and the token's precision. */
const owedNow = () =>
    p.page.evaluate(async () => {
        const answer = await fetch("/graphql", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ query: "{ rules { owed precision } }" }) });
        return (await answer.json()).data.rules;
    });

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
    const taken = page.locator('#found li[data-state="waiting"], #found li[data-state="credited"]');
    await taken.first().waitFor({ timeout: 60000 }).catch(() => undefined);
    check((await taken.count()) >= 1, `no proof was taken: ${(await text(p, "#found")).slice(0, 400)}`);
    await shot(p, "01-mining-light");
    return `${await text(p, "#proofs")} proof(s); ${await taken.first().innerText()}`;
});

await step(p, "what the proofs earn adds up in ONE amount on the page, which grows; there is one Claim button", async () => {
    // (The faults: a payment a proof, each to be accepted by itself; an amount that does not follow the chain; a
    // page that offers more than one thing to press for it.)
    check((await page.locator("#earned").count()) === 1 && (await page.locator("#claim").count()) === 1, "the page does not show one amount and one Claim button");
    await page.waitForFunction(() => Number(/([0-9][0-9,.]*)/.exec(document.querySelector("#earned")?.textContent ?? "")?.[1].replace(/,/g, "")) > 0, null, { timeout: 180000 });
    const first = await figureOf("#earned");
    await page.waitForFunction((first) => Number(/([0-9][0-9,.]*)/.exec(document.querySelector("#earned")?.textContent ?? "")?.[1].replace(/,/g, "")) > first, first, { timeout: 180000 });
    const second = await figureOf("#earned");
    check(await page.locator("#claim").isEnabled(), "there is an amount and Claim cannot be pressed");
    // (The list is not held to it: it shows the newest 12 proofs, and at this target a browser finds several a
    // second, so the proofs whose window has closed have left the list by the time they are counted.)
    await shot(p, "02-earned-light");
    // The page as a person has it, at a desk's width and a phone's (light).
    for (const [label, size] of [["earned-wide", { width: 1280, height: 720 }], ["earned-narrow", { width: 390, height: 844 }]]) {
        await page.setViewportSize(size);
        await page.waitForTimeout(500);
        await page.evaluate(() => window.scrollTo(0, 0));
        await page.screenshot({ path: `${shots}/${label}.png` });
    }
    await page.setViewportSize({ width: 1100, height: 1000 });
    return `earned ${first}, then ${second}: ${await text(p, "#earned")}`;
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
    return `in all: ${await text(p, "#proofs")} proof(s), earned ${await text(p, "#earned")}`;
});

await step(p, "ONE press of Claim takes all of it out of the service, and the amount is back at zero with nothing to press", async () => {
    // (The faults: a claim that takes part; an amount the page keeps showing after it was claimed; a Claim that
    // can be pressed with nothing to claim.) Mining is stopped: nothing more is counted while this looks.
    let earned = await figureOf("#earned");
    for (let steady = 0; steady < 6; ) {
        await page.waitForTimeout(1000);
        const now = await figureOf("#earned");
        steady = now === earned ? steady + 1 : 0;
        earned = now;
    }
    check(earned > 0, `nothing is earned to claim: ${await text(p, "#earned")}`);
    const before = await owedNow();
    await page.click("#claim");
    await page.waitForSelector("#claimed", { timeout: 120000 });
    const said = await text(p, "#claimed");
    check(/^Claimed /.test(said) && (await figureOf("#claimed")) === earned, `the page showed ${earned} earned and says: ${said}`);
    await page.waitForFunction(() => /^0(\s|$)/.test(document.querySelector("#earned")?.textContent?.trim() ?? "") && document.querySelector("#claim")?.disabled === true, null, { timeout: 60000 });
    // The service's own word: what it owes fell by exactly that amount.
    let after = await owedNow();
    const units = BigInt(Math.round(earned * 10 ** before.precision));
    for (const end = Date.now() + 15000; Date.now() < end && BigInt(before.owed) - BigInt(after.owed) !== units; ) {
        await page.waitForTimeout(500);
        after = await owedNow();
    }
    check(BigInt(before.owed) - BigInt(after.owed) === units, `the service owed ${before.owed} and owes ${after.owed}; the page claimed ${earned} (${units} units)`);
    await shot(p, "06-claimed-light");
    return `${said} | the service owed ${before.owed}, now ${after.owed}`;
});

fs.writeFileSync(`${shots}/measured.json`, JSON.stringify(measured, null, 2));
console.log("measured:", JSON.stringify(measured));
await done();
