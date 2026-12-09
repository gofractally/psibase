// What the dock does in a browser that keeps a framed origin's storage apart per top-level page (as Safari does),
// in Chromium with the suites' own switch: run with
//   VAULT_PARTITIONED=1 FRAMES_PARTITIONED=1 VAULT_APPROVE=1 node --import ./partitioned.mjs safari-mode.mjs <port>
// Not pass/fail: it prints what happened at each stage.
import { HOME, T, browser, carryOn, dockState, frameOf, person, rand, root, shots, signUpAtWww } from "./lib.mjs";
const A = `sm${rand()}`;
const p = await person();
const { page } = p;
const atHome = async () => new URL(page.url()).host === `home.${root}` && (await page.evaluate(() => window.__home?.account)) === A;
const say = (what, more = "") => console.log(`${what}${more ? ": " + more : ""}`);
await signUpAtWww(p, A);
say("signed up at www", A);
await page.goto(`${HOME}/`);
let quiet = true;
await carryOn(p, A, atHome, 20000).catch(() => (quiet = false));
say("the dock entered by itself (quiet)", String(quiet));
if (!quiet) {
    // (The sign-in page takes a round for the app's own, unasked one for a minute after it was sent one: waited out.)
    await page.waitForTimeout(62000);
    await page.goto(`${HOME}/`);
    await page.click('[data-do="sign-in"]');
    const did = await carryOn(p, A, atHome, 90000).catch((e) => [`FAILED: ${e.message}; at ${page.url().slice(0, 120)}; ${(p.log.filter((l) => /error/i.test(l)).slice(-2).join(" | ")).slice(0, 300)}`]);
    say("the dock after a press on Sign in", did.join("; "));
}
if (await atHome()) {
    if (process.env.ONE === "1") {
        await page.goto(`${HOME}/?one=1`);
        await page.waitForFunction(() => window.__home?.oneSupervisor === true, null, { timeout: T });
        say("the dock's one supervisor", "on");
    }
    for (const app of (process.env.APPS ?? "tokens,profiles").split(",")) {
        p.log.length = 0;
        await page.goto(`${HOME}/@${app}/`);
        let outcome = "";
        const end = Date.now() + 60000;
        let pressed = 0;
        for (;;) {
            const f = frameOf(page, app);
            const who = f ? await f.evaluate(() => fetch("/common/whoami", { cache: "no-store" }).then((r) => r.json()).then((a) => a.account)).catch(() => undefined) : undefined;
            const text = f ? ((await f.locator("body").innerText({ timeout: 1000 }).catch(() => "")) || "").replace(/\s+/g, " ") : "";
            const up = !!f && (await f.evaluate((a) => (a === "tokens" ? !!document.querySelector('[data-testid="token-row"]') : a === "exchange" ? /Live/.test(document.body.innerText) && !/Starting…|Sign in/.test(document.getElementById("account-name")?.textContent ?? "Sign in") : !document.getElementById("display-name")?.disabled && document.getElementById("who")?.textContent?.startsWith("@")), app).catch(() => false));
            if (new URL(page.url()).host === `home.${root}` && who === A && up) { outcome = `up as ${A} (pressed the dock's button ${pressed} time(s))`; break; }
            const connect = page.locator('#note:not([hidden]) [data-do="connect"]');
            if (new URL(page.url()).host === `home.${root}` && pressed < 2 && (await connect.isVisible().catch(() => false))) {
                pressed++;
                await connect.click();
                await carryOn(p, A, async () => new URL(page.url()).host === `home.${root}`, 60000).catch((e) => say(`  ${app}: the round`, e.message + " at " + page.url().slice(0, 100)));
            }
            if (Date.now() > end) { outcome = `NOT up: host says ${who}; frame text: ${text.slice(0, 140)}; ${p.log.filter((l) => /console.error/.test(l)).slice(-3).join(" | ").slice(0, 400)}`; break; }
            await page.waitForTimeout(250);
        }
        say(`${app} in the dock`, outcome);
        await page.screenshot({ path: `${shots}/safari-mode-${app}.png` });
    }
    say("the dock has", JSON.stringify(await dockState(page)));
}
await browser.close();
