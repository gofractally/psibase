// A NEW PERSON WHO STARTED AT THE WALLET'S OWN ADDRESS, ON A SLOW LINE: in
// Chromium with a virtual passkey, against a running node, through a relay
// that gives the line a round-trip time (latency-relay.mjs; this script
// starts it). One new person for each round-trip time:
//
//   1  At `https://tokens.<network>/`, signed out, they ask to log in (the
//      node's gate sends them; or, with no gate, the wallet's page hands
//      the tab to Home, which takes a visitor to sign in; or a wallet
//      that still draws at its own address has its "Log in"). When they
//      are at the sign-in page, THE ONE-TIME KEY the vault's frame made
//      for the wallet IS WITH THE NODE (transit slot `otk/tokens`: the
//      vault's host has its cookie).
//   2  They sign up (every new account enters by an invite, and arrives at
//      Home). HOME'S HOST HAS THEIR SESSION: the vault's page left the
//      sign-in for Home and for the supervisor, and the two frames of
//      Home's entering page took them.
//   3  They open the wallet's own address again. THEY ARE NOT ASKED TO LOG
//      IN: they see their tokens, there or in the dock (`home.<network>/
//      @tokens/`).
//
// WHAT EACH STEP CATCHES (a fault of the implementation, the addresses and
// messages as they are):
//   1  a hand-off that is only safe if a request finishes before the frame
//      or the page that made it goes: the vault's frame answers the page,
//      the page removes the frame and leaves, and the `PUT` of the key is
//      aborted on the way. On one machine with no relay the request often
//      wins; on a line it never does.
//   2  the same of the vault's own page (it leaves for Home before a slot
//      is kept), or an entering page that gives its frames less time than
//      a line needs: the person then arrives at Home as nobody.
//   3  a sign-up that enters Home and leaves the wallet's own address
//      asking "Log in to continue" of somebody who is signed in.
//
// The identity gate (x-http `identity_gate`) changes which way step 1 and
// step 3 go, not what they must end in; the run says what it saw (a press
// on the wallet's "Log in", or the person sent on with no press, which the
// gate and Home's round for a visitor both do). A network has the gate off
// unless it was turned on (tools/page-load/boot-chain.sh turns it on).
//
//   PLAYWRIGHT_CORE=<dir holding node_modules/playwright-core> PSIBASE_HOST=<host> \
//   node wallet-entry-latency.mjs <the node's port> [round-trip ms ...]     (default: 0 150 400)
//
// Environment:
//   SHOTS   where a failure's screenshot goes (default /tmp/wallet-entry-shots)
//   CHROME  the browser to run (default: Chrome for Testing 1255)
//
// Nothing here needs the command line client or the node's directory: the
// new account is used for nothing but being signed in.
import fs from "node:fs";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";

import { carryOn, equip } from "../../../Supervisor/ui/e2e/signup-steps.mjs";
import { startRelay } from "./latency-relay.mjs";

const pwHome = process.env.PLAYWRIGHT_CORE ?? path.join(os.homedir(), "psibase-page-load/tools/page-load");
const { chromium } = createRequire(path.join(pwHome, "package.json"))("playwright-core");

const port = process.argv[2];
if (!/^\d+$/.test(port ?? "")) {
    console.error("usage: the first argument is the port of the chain under test (there is no default)");
    process.exit(2);
}
const RTTS = process.argv.slice(3).length ? process.argv.slice(3).map(Number) : [0, 150, 400];
if (RTTS.some((rtt) => !Number.isFinite(rtt) || rtt < 0)) {
    console.error("usage: the round-trip times are milliseconds");
    process.exit(2);
}
const HOST = process.env.PSIBASE_HOST ?? "psibase.localhost";
const shots = process.env.SHOTS ?? "/tmp/wallet-entry-shots";
fs.mkdirSync(shots, { recursive: true });
const exe =
    process.env.CHROME ??
    path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
const rand = () => Array.from({ length: 6 }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");

const T = 30000;
const OTK = "__Host-TRANSIT-otk-tokens";
let failed = 0;

/** One person's whole way, on a line of `rtt` ms. */
const walk = async (rtt) => {
    const relay = await startRelay({ target: Number(port), rtt });
    const root = `${HOST}:${relay.port}`;
    const APP = `https://tokens.${root}`;
    const name = `we${rand()}`;
    const browser = await chromium.launch({ executablePath: exe, headless: true });
    const context = await browser.newContext({ viewport: { width: 1280, height: 1000 } });
    /** Said at the end, not judged: a PUT of a transit slot the browser called failed, and slots asked for that were not there. */
    const transit = { failed: [], absent: [] };
    const listen = (page) => {
        page.on("requestfailed", (r) => {
            if (r.url().includes("/common/transit/") && r.method() === "PUT") transit.failed.push(`${r.method()} ${new URL(r.url()).pathname} ${r.failure()?.errorText ?? ""}`);
        });
        page.on("response", (r) => {
            if (r.url().includes("/common/transit/") && r.status() >= 400) transit.absent.push(`${r.status()} ${r.request().method()} ${new URL(r.url()).pathname}`);
        });
    };
    context.on("page", listen);
    let page = await context.newPage();
    const visitor = { context, page, log: [], visited: [], hasPrf: true, handle: name };
    Object.assign(visitor, await equip(visitor, page, true));

    const step = async (id, label, fn) => {
        const t0 = Date.now();
        try {
            const out = await fn();
            console.log(`PASS ${rtt} ms ${id} ${label}${out ? " — " + out : ""} [${((Date.now() - t0) / 1000).toFixed(1)} s]`);
            return true;
        } catch (e) {
            failed++;
            console.log(`FAIL ${rtt} ms ${id} ${label} — ${e.message.split("\n")[0]} [${((Date.now() - t0) / 1000).toFixed(1)} s]`);
            const file = `${shots}/fail-${rtt}-${id}.png`;
            await page.screenshot({ path: file, fullPage: true }).catch(() => {});
            console.log(`     at ${page.url().replace(/#.*/, "")}  (${file})`);
            console.log("     text: " + (await page.locator("body").innerText().catch(() => "")).replace(/\s+/g, " ").slice(0, 300));
            return false;
        }
    };
    const signInCard = () => page.locator('[data-testid="sign-in-how"]').first();

    try {
        let way = `the wallet's own "Log in" was pressed`;
        await step("1", "asked to log in at the wallet's own address: the one-time key for the wallet is with the node", async () => {
            await page.goto(`${APP}/`);
            // The wallet's own page with its "Log in", or the sign-in page with no press (the node's gate sent them,
            // or the wallet's page handed the tab to Home and Home took the visitor to sign in).
            const logIn = page.getByRole("button", { name: "Log in", exact: true }).first();
            const pressed = await Promise.race([
                logIn.waitFor({ timeout: T }).then(() => logIn.click()).then(() => true, () => false),
                page.waitForSelector("#view-welcome:not([hidden])", { timeout: T }).then(() => false, () => false),
            ]);
            if (!pressed) way = "sent to the sign-in page with no press (the node's gate, or Home's round for a visitor)";
            await page.waitForSelector("#view-welcome:not([hidden])", { timeout: T });
            // (A request that outlives the frame that made it is given the time of two more round trips.)
            const until = Date.now() + 3000 + 2 * rtt;
            for (;;) {
                if ((await context.cookies(`https://vault.${root}/`)).some((c) => c.name === OTK)) break;
                if (Date.now() > until) throw new Error(`the node was not left the one-time key (no ${OTK} for the vault's host)${transit.failed.length ? `; failed: ${transit.failed.join(", ")}` : ""}`);
                await page.waitForTimeout(100);
            }
            // (The slot is the whole of it. The browser still calls the frame's request failed when the frame goes,
            // though the node answered it and its cookie was kept: a request that outlives its document has no
            // document to be reported to.)
            return way;
        });

        const atHome = await step("2", `signs up as ${name}: Home's host has the session`, async () => {
            await page.waitForSelector("#start-providers button", { timeout: 60000 });
            await page.click("#start-providers button >> nth=0");
            await carryOn(visitor, name, { host: `home.${root}` });
            // (The vault's window is the person's page from here: it went on to Home.)
            page = visitor.page;
            const said = await page.evaluate(() => fetch("/common/whoami", { cache: "no-store" }).then((r) => r.json()));
            if (said?.account !== name) throw new Error(`home's host says ${JSON.stringify(said?.account ?? null)}`);
        });

        if (atHome)
            await step("3", "opens the wallet's own address, signed in: not asked to log in", async () => {
                await visitor.invitePage?.close().catch(() => {});
                await page.goto(`${APP}/`);
                const until = Date.now() + 60000;
                let asked;
                for (;;) {
                    const at = new URL(page.url());
                    // Their tokens: at the wallet's own address, or in the dock's frame of the wallet.
                    if (at.host === `tokens.${root}` && (await page.locator("main").getByText("Your tokens").first().isVisible().catch(() => false))) return "the wallet, at its own address";
                    if (at.host === `home.${root}` && at.pathname.startsWith("/@tokens")) {
                        for (const frame of page.frames())
                            if (frame !== page.mainFrame() && (await frame.locator("main").getByText("Your tokens").first().isVisible().catch(() => false))) return "the wallet, in the dock";
                    }
                    // (The wallet's own "log in" card, still there after the time a page that was going to send them on takes.)
                    if (await signInCard().isVisible().catch(() => false)) asked ??= Date.now();
                    else asked = undefined;
                    if (asked && Date.now() - asked > 8000 + 10 * rtt) throw new Error(`asked: "${(await signInCard().innerText()).trim()}"`);
                    if (Date.now() > until) throw new Error("their tokens were not shown in 60 s");
                    await page.waitForTimeout(300);
                }
            });
    } finally {
        // (Slots that were asked for and were not there: said, not judged.)
        if (transit.failed.length) console.log(`     ${rtt} ms: called failed by the browser: ${[...new Set(transit.failed)].join("; ")}`);
        if (transit.absent.length) console.log(`     ${rtt} ms: answered 4xx: ${[...new Set(transit.absent)].join("; ")}`);
        await browser.close();
        await relay.close();
    }
};

for (const rtt of RTTS) await walk(rtt);
console.log(failed ? `${failed} step(s) failed` : "every step passed");
process.exit(failed ? 1 : 0);
