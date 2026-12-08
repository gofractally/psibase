// Load time of each app by itself and inside the dock (and, with ONE=1, with the dock's one supervisor).
//   PSIBASE_HOST=<host> NODE_EXTRA_CA_CERTS=<ca.pem> [ONE=1] [RUNS=5] node measure.mjs <port>
// "Up" is the app's own page showing the account's data from its client plugin (the same test in both places).
import fs from "node:fs";

import { HOME, T, browser, carryOn, frameOf, originOf, person, rand, root, signUpAtWww } from "./lib.mjs";

const APPS = (process.env.APPS ?? "tokens,ipfs,favor,exchange,contacts,profiles,cli").split(",");
const RUNS = Number(process.env.RUNS ?? 5);
const ONE = process.env.ONE === "1";
const A = `ms${rand()}`;
const UP = {
    tokens: () => !!document.querySelector('[data-testid="token-row"]'),
    ipfs: (who) => document.querySelector('[data-testid="whoami"]')?.textContent === who && !!document.querySelector('[data-testid="new-folder"]:not([disabled])'),
    contacts: () => !!document.querySelector('[data-testid="no-contacts"], [data-testid="contact-row"]'),
    profiles: (who) => document.getElementById("who")?.textContent === `@${who}` && !document.getElementById("display-name")?.disabled,
    exchange: (who) => (document.getElementById("account-name")?.textContent ?? "").includes(who),
    favor: (who) => document.querySelector("button.account strong")?.textContent === `@${who}`,
    cli: (who) => !!window.__cli?.ready && (window.__cli.text() ?? "").includes(who),
};
const p = await person();
const { page } = p;
const median = (l) => [...l].sort((a, b) => a - b)[Math.floor(l.length / 2)];
const whoIn = (f) => f.evaluate(() => fetch("/common/whoami", { cache: "no-store" }).then((r) => r.json()).then((a) => a.account)).catch(() => undefined);

await signUpAtWww(p, A);
await page.goto(`${HOME}/${ONE ? "?one=1" : "?one=0"}`);
await carryOn(p, A, async () => new URL(page.url()).host === `home.${root}` && (await page.evaluate(() => window.__home?.account)) === A, 60000);
await page.waitForSelector("#tiles a.tile", { timeout: T });
console.log(`account ${A}; the dock's one supervisor: ${await page.evaluate(() => window.__home.oneSupervisor)}`);

const out = { account: A, one: ONE, apps: {} };
for (const app of APPS) {
    // Entered once, at the top (not timed).
    await page.goto(`${originOf(app)}/`);
    if (app === "cli") {
        await page.waitForFunction(() => window.__cli?.ready === true, null, { timeout: T });
        await page.waitForTimeout(1500);
        if (!(await page.evaluate(UP.cli, A).catch(() => false))) await page.keyboard.press("s");
    }
    await carryOn(p, A, async () => new URL(page.url()).host === `${app}.${root}` && (await page.evaluate(UP[app], A).catch(() => false)), 60000);
    const alone = [];
    for (let i = 0; i < RUNS; i++) {
        const t0 = Date.now();
        await page.goto(`${originOf(app)}/`, { waitUntil: "commit" });
        await page.waitForFunction(UP[app], A, { timeout: T, polling: 25 });
        alone.push(Date.now() - t0);
    }
    const docked = [];
    let failed;
    for (let i = 0; i < RUNS && !failed; i++) {
        const t0 = Date.now();
        await page.goto(`${HOME}/@${app}/`, { waitUntil: "commit" });
        const end = Date.now() + 30000;
        for (;;) {
            const f = frameOf(page, app);
            if (f && (await f.evaluate(UP[app], A).catch(() => false))) break;
            if (Date.now() > end) {
                failed = `not up in 30 s: ${f ? ((await f.locator("body").innerText().catch(() => "")) || "").replace(/\s+/g, " ").slice(0, 160) : "no frame"} | ${p.log.filter((l) => /error|refused/i.test(l)).slice(-3).join(" | ")}`;
                break;
            }
            await page.waitForTimeout(25);
        }
        if (!failed) docked.push(Date.now() - t0);
    }
    // Switching to an app that is already loaded in the dock: from the desktop, by its dock item.
    let again;
    if (!failed) {
        await page.click('#dock [data-do="desktop"]');
        const t0 = Date.now();
        await page.click(`#dock [data-open="${app}"]`);
        await page.waitForFunction((a) => window.__home.active === a && document.querySelector(`#stage iframe[data-app="${a}"]`).classList.contains("on"), app, { timeout: T, polling: 10 });
        again = Date.now() - t0;
    }
    // The app opened for the first time in a dock that is already there (the usual case: the person is at the
    // desktop and presses a tile): time until it is up, and what the browser asked the network for meanwhile.
    let first, asked;
    if (!failed) {
        const runs = [];
        for (let i = 0; i < RUNS; i++) {
            await page.goto(`${HOME}/`);
            await page.waitForSelector("#tiles a.tile", { timeout: T });
            await page.waitForTimeout(1200);
            const urls = [];
            const on = (r) => urls.push(r.url());
            page.on("request", on);
            const t0 = Date.now();
            await page.click(`#tiles a.tile[data-open="${app}"]`);
            const end = Date.now() + 30000;
            for (;;) {
                const g = frameOf(page, app);
                if (g && (await g.evaluate(UP[app], A).catch(() => false))) break;
                if (Date.now() > end) throw new Error(`${app}: not up from a tile`);
                await page.waitForTimeout(25);
            }
            runs.push(Date.now() - t0);
            await page.waitForTimeout(700);
            page.off("request", on);
            asked = { all: urls.length, supervisor: urls.filter((u) => new URL(u).host.startsWith("supervisor.")).length, vault: urls.filter((u) => new URL(u).host.startsWith("vault.")).length };
        }
        first = { runs, median: median(runs) };
    }
    const f = frameOf(page, app);
    const nested = f ? page.frames().filter((x) => x.parentFrame() === f).map((x) => new URL(x.url()).host.split(".")[0] + new URL(x.url()).pathname) : [];
    out.apps[app] = { first, asked, alone, aloneMedian: median(alone), docked, dockedMedian: docked.length ? median(docked) : null, again, nested, failed, who: f ? await whoIn(f) : undefined };
    console.log(`${app.padEnd(9)} alone ${String(median(alone)).padStart(5)} ms (${alone.join(", ")})   in the dock ${failed ? "FAILED: " + failed : String(median(docked)).padStart(5) + " ms (" + docked.join(", ") + ")"}   from a tile ${first ? first.median + " ms (" + first.runs.join(", ") + "), " + asked.all + " requests, " + asked.supervisor + " to the supervisor's host, " + asked.vault + " to the vault's" : "-"}   shown again ${again ?? "-"} ms   its own frames: ${nested.join(", ") || "none"}`);
}
fs.writeFileSync(`/tmp/home-dock/measure${ONE ? "-one" : ""}.json`, JSON.stringify(out, null, 2));
await browser.close();
