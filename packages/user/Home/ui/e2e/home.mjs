// The dock (gofractally/psibase#2444), end to end in Chromium with a
// virtual passkey against a running node booted by demo-chain.sh: someone
// signs up, opens their apps from the dock, and one app asks another for
// something the person must approve, WITH NO PAGE NAVIGATING: the owning
// app's own approval page comes up on top, inside the dock, and goes away.
//
//   PSIBASE_HOST=<the network's name> NODE_EXTRA_CA_CERTS=<ca.pem> \
//   PSIBASE=<psibase> CHAIN_DIR=<the chain's directory> SHOP_PLUGIN=<echo_plugin.wasm> \
//   [VERIFY_WASM=<VerifyMirror.wasm> VERIFY_SCHEMA=<VerifyMirror-schema.json>] \
//   node home.mjs <port>
//
// Run from a directory that holds lib.mjs and node_modules/playwright-core.
// As a browser that keeps a framed origin's storage apart for each top-level
// page (Safari's rule), with Vault/e2e/partitioned.mjs beside it:
//   VAULT_PARTITIONED=1 FRAMES_PARTITIONED=1 VAULT_APPROVE=1 node --import ./partitioned.mjs home.mjs <port>
//
// THE ASKING APP is clpsi's test plugin (rust/clpsi/tests/echo-plugin) put
// on the chain as the app `echo`: its `shop_buy` opens a transaction, asks
// the wallet's plugin for a payment (`request_payment`), adds an action of
// its own and submits. Its page is a document the node serves at every
// host (`/common/chainid`), with this script's harness run in it: it uses
// `clientPlugin()` and `dock` from the node's common-lib, as any app's page.
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

import { HOME, OLD_HOME, T, atDock, loadDock, carryOn, check, done, dockState, frameOf, originOf, person, rand, root, shots, signUpAtWww, step } from "./lib.mjs";

const A = `dk${rand()}`;
// THE ASKING APP STANDS AT THE ACCOUNT `bridge`. The dock shows only the apps of its list, so the test's asking app
// (clpsi's test plugin) is put at a listed app's account that the chain under test does not have: THE CHAIN IS BOOTED
// WITHOUT THE BRIDGE PACKAGE. (The real Bridge in the dock is its own builder's walk; that the Terminal offers the
// bridge is held by packages/user/Cli/ui/src/apps.test.ts.)
const SHOP = "bridge";
const HARNESS = "/common/chainid";
const OTHER = "https://bridge.other-network.example";

const p = await person();
const { page, context } = p;
const shot = (name) => page.screenshot({ path: `${shots}/${name}.png` }).catch(() => {});

// The asking app's page: the harness, run where the node serves that document at the app's host, top or framed.
const harnessScript = ([harness, shop]) => {
        // (At the asking app's host, and at the wallet's: the wallet's own view, for the claim below.)
        if (window.location.pathname !== harness || !["tokens.", `${shop}.`].some((h) => window.location.hostname.startsWith(h))) return;
        const run = async () => {
            const lib = await import("/common/common-lib.js");
            window.lib = lib;
            window.plugin = lib.clientPlugin();
            window.heard = [];
            window.ready = true;
        };
        const start = () => run().catch((e) => console.error("harness:", e));
        if (document.body) start();
        else document.addEventListener("DOMContentLoaded", start);
};
await context.addInitScript(harnessScript, [HARNESS, SHOP]);
// A page of ANOTHER NETWORK: answered here, so that nothing outside this machine is asked. It says hello to whoever
// opened it, answers each message with what it was sent and who sent it, and TRIES TO SEND THE DOCK'S TAB AWAY.
await context.route(`${OTHER}/**`, (route) =>
    route.fulfill({
        status: 200,
        contentType: "text/html",
        body: `<!doctype html><title>another network</title><p>The other network's page.</p><script>
            const seen = { hasOpener: !!window.opener };
            try { seen.openerIsItsTop = window.opener === window.opener.top; } catch (x) { seen.openerIsItsTop = x.name; }
            try { window.opener.top.location.href = location.origin + "/taken-over"; seen.sentTheTabAway = "no error"; } catch (x) { seen.sentTheTabAway = x.name; }
            addEventListener("message", (e) => e.source.postMessage({ echo: e.data, from: e.origin, sourceIsOpener: e.source === window.opener }, e.origin));
            window.opener.postMessage({ hello: "from the other network", seen }, "*");
        </script>`,
    }),
);

/** Every transaction pushed by any page, frame or worker of this browser. */
const pushes = [];
context.on("request", (request) => {
    if (request.method() !== "POST" || !new URL(request.url()).pathname.endsWith("/push_transaction")) return;
    const entry = { status: undefined };
    pushes.push(entry);
    request.response().then((r) => (entry.status = r?.status()), () => undefined);
});
/** The addresses the TAB was at: a navigation of the top-level page, by anybody. */
const tops = () => p.navigations.filter((n) => n.top).map((n) => n.url);

const cli = process.env.PSIBASE;
const socket = process.env.CHAIN_DIR && path.join(process.env.CHAIN_DIR, "socket");
const shopPlugin = process.env.SHOP_PLUGIN;
if (!cli || !socket || !shopPlugin || !fs.existsSync(shopPlugin)) {
    console.error("PSIBASE, CHAIN_DIR and SHOP_PLUGIN are needed: the asking app is put on the chain by this script");
    process.exit(2);
}
const P = (args, input) => execFileSync(cli, [...args, "-a", `http://${process.env.PSIBASE_HOST ?? "psibase.localhost"}/`, "--proxy", `unix:${socket}`], { input, stdio: ["pipe", "pipe", "pipe"] }).toString();

const atHome = (who) => async () => atDock(page.url()) && (await page.evaluate(() => window.__home?.account)) === who;

/** Opens `app` from the dock and brings its page up: the dock's own question, once, if the app was never opened as this account. */
const openFor = async (q, who, app, up, beforePress) => {
    const tab = q.page;
    await tab.click(`#dock [data-open="${app}"]`);
    const end = Date.now() + T;
    let asked = "nothing was asked";
    for (;;) {
        // THE DOCK'S NOTE FIRST: an app that is not open as this account is not "up", whatever its page shows behind
        // the note. (Asked the other way round, a page that starts before it is entered ended this wait with the
        // note still over it: the terminal's did, on a quick machine.)
        const connect = tab.locator('#note:not([hidden]) [data-do="connect"]');
        if (atDock(tab.url()) && (await connect.isVisible().catch(() => false))) {
            asked = `the dock said "${(await tab.locator("#note").innerText()).replace(/\s+/g, " ").slice(0, 80)}"`;
            if (beforePress) await beforePress();
            await connect.click();
            await carryOn(q, who, async () => atDock(tab.url()), 60000);
        } else {
            const f = frameOf(tab, app);
            if (f && atDock(tab.url()) && (await f.evaluate(up).catch(() => false)) && !(await tab.locator("#note:not([hidden])").isVisible().catch(() => false))) return asked;
        }
        if (Date.now() > end) throw new Error(`${app} did not come up in its frame`);
        await tab.waitForTimeout(150);
    }
};
const open = (app, up, beforePress) => openFor(p, A, app, up, beforePress);

/**
 * THE TERMINAL BEFORE IT IS ENTERED, under the dock's note: it has started nothing. (It once started as nobody,
 * heard from the dock's supervisor that the account is somebody, loaded itself again and then said "this session
 * is over" under the note.) Looked at for longer than that took.
 */
const terminalWaits = (q, who) => async () => {
    await q.page.waitForTimeout(4000);
    // (Its own host says nobody is signed in there, so the dock has taken its page away: under the note there is no
    // page at all. Where one is still there, it has started nothing.)
    const f = frameOf(q.page, "cli");
    const state = await f?.evaluate(() => ({ ready: window.__cli?.ready === true, text: window.__cli?.text() ?? "" })).catch(() => undefined);
    if (state) {
        check(!state.ready, `the terminal started before it was entered as ${who}:\n${state.text}`);
        check(!/session is over/.test(state.text), `under the dock's note the terminal shows:\n${state.text}`);
    }
    check((await dockState(q.page)).frames.includes("cli") === !!f, "the dock's own list of frames and the page disagree");
    const said = q.log.filter((l) => /do not agree on who is signed in/.test(l));
    check(said.length === 0, `the terminal's page said: ${said.join(" | ")}`);
};

await step(p, `${A} signs up, and the dock opens as ${A}: a header with the account, the installed apps in the dock by name, no frame yet`, async () => {
    await signUpAtWww(p, A);
    await loadDock(page);
    // Where the browser shares a frame's storage the dock is entered by itself, with nothing asked. Where it keeps
    // it apart for each top-level page (FRAMES_PARTITIONED: Safari's rule, and Firefox's), the dock cannot see that
    // this browser is signed in, and its own quiet try comes back with nobody signed in: the person presses Sign
    // in. PRESSED AT ONCE, within the minute in which the sign-in page still remembers the quiet try: a press is
    // never taken for that try (Supervisor sign-in/quiet.ts), so it is not sent back unasked.
    let pressed = false;
    const entered = atHome(A);
    const quiet = await carryOn(p, A, entered, 20000).then(() => true, () => false);
    if (!quiet) {
        await page.waitForSelector('#welcome:not([hidden]) [data-do="sign-in"]', { timeout: T });
        await page.click('#welcome:not([hidden]) [data-do="sign-in"]');
        pressed = true;
        await carryOn(p, A, entered, 90000);
    }
    await page.waitForSelector('#dock [data-open="tokens"]', { timeout: T });
    const names = await page.locator("#dock .item .label").allInnerTexts();
    check(names[0] === "Home" && names.includes("Wallet"), `the dock lists ${names.join(", ")}`);
    check((await page.locator("#me .label").innerText()) === A, `the header says ${await page.locator("#me").innerText()}`);
    check((await page.locator("#stage iframe").count()) === 0, "an app's frame is there before any app was opened");
    check(await page.evaluate(() => window.__home.oneSupervisor === true), "the dock holds no supervisor");
    // The dock asked for nothing that is not there: no 404 of its own making (it once probed each app for a page).
    const missing = p.log.filter((l) => /\[http 404\].*https:\/\/home\./.test(l));
    check(missing.length === 0, `the dock's page asked for what is not there: ${missing.join(" | ")}`);
    check((await page.locator("#lead").innerText()).startsWith("Choose an app to open it."), "the page in the middle says nothing of what to do");
    await shot("1-home");
    return `the dock: ${names.join(", ")}${pressed ? "; the dock's Sign in was pressed once (this browser keeps frames' storage apart)" : "; entered with nothing asked"}`;
});

await step(p, `an address that names an account that is NOT one of the dock's apps (home/@${A}/, the person's own account's site): a plain line and a link to a tab of its own; no frame, nothing told, nothing kept`, async () => {
    await loadDock(page, `#/@${A}/some/page?x=1`);
    await carryOn(p, A, atHome(A), 60000);
    await page.waitForSelector("#stray", { timeout: T });
    const words = (await page.locator("#lead").innerText()).replace(/\s+/g, " ");
    check(words.includes(`"${A}" is not one of the apps here.`), `the dock says: ${words}`);
    const link = page.locator("#stray-open");
    check((await link.getAttribute("href")) === `${originOf(A)}/some/page?x=1` && (await link.getAttribute("target")) === "_blank", `the link: ${await link.getAttribute("href")}`);
    // Looked at for longer than a frame would take to come: none was made, for any host.
    await page.waitForTimeout(1500);
    check((await page.locator("#stage iframe").count()) === 0, "a frame was made for an account that is not in the list");
    const state = await dockState(page);
    check(state.active === undefined && !state.open.includes(A) && !(A in state.routes) && state.frames.length === 0, `the dock kept it: ${JSON.stringify(state)}`);
    check(!(await page.locator(`#dock [data-open="${A}"]`).count()), "the account is listed in the dock");
    // The same from the tab's history (Back to it), and nothing of it is in what the dock keeps for the next visit.
    await loadDock(page);
    await carryOn(p, A, atHome(A), 60000);
    await page.waitForSelector('#dock [data-open="tokens"]', { timeout: T });
    const kept = await page.evaluate(() => JSON.stringify(Object.entries(localStorage)));
    check(!kept.includes(`"${A}/some`) && !kept.includes("/some/page"), "the address was kept in the dock's storage");
    return `the dock: "${words}"; no frame`;
}, false);

await step(p, "an address kept from before (home.<network>/@tokens/…) is sent on to the dock with the same app and route; and /dock without its slash is the dock too, with all it loads", async () => {
    await page.goto("about:blank");
    await page.goto(`${OLD_HOME}/@tokens/send?to=bob#memo`);
    await page.waitForURL((u) => atDock(u.href), { timeout: T });
    const landed = page.url();
    check(landed === `${HOME}/#/@tokens/send?to=bob#memo`, `the old address went on to ${landed}`);
    await page.goto("about:blank");
    await page.goto(`${OLD_HOME}/`);
    await page.waitForURL((u) => atDock(u.href), { timeout: T });
    check(page.url() === `${HOME}/`, `home's first page went on to ${page.url()}`);
    // Without the slash: the node answers with the same page (it does not redirect), and the page's own files are
    // named by absolute paths, so they load.
    p.log.length = 0;
    await page.goto("about:blank");
    await page.goto(`${originOf("supervisor")}/dock`);
    await carryOn(p, A, atHome(A), 60000);
    await page.waitForSelector('#dock [data-open="tokens"]', { timeout: T });
    // (A request the browser itself gave up as the page moved on is not a file that is missing.)
    const missing = p.log.filter((l) => /\[http 404\]|\[failed\]/.test(l) && /supervisor\./.test(l) && !/ERR_ABORTED/.test(l));
    check(missing.length === 0, `at /dock without its slash the page failed to load: ${missing.join(" | ")}`);
    check(await page.evaluate(() => !!document.getElementById("opener")?.contentWindow), "the dock's small opener frame is not there");
    await loadDock(page);
    await carryOn(p, A, atHome(A), 60000);
    return `the old address went on to ${landed.slice(landed.indexOf("/dock"))}; /dock loads`;
}, false);

/**
 * `app` is entered as `who`, by the sign-in page's own round at the top (its "Continue as"), ending at the app's own
 * host. For the walk's harness pages: the dock shows an app's page only if THAT APP is entered as its account, and a
 * harness page has no script of the page library's to come back to the dock by.
 */
const enterAs = async (q, who, app) => {
    await q.page.goto(`${originOf("supervisor")}/sign-in.html?${new URLSearchParams({ step: "account", switch: who, app, path: "/", asked: "1" })}`);
    await carryOn(q, who, async () => new URL(q.page.url()).host === `${app}.${root}`, 90000);
};

/** The dock at an app's route, and that app's page (the harness) started in its frame. */
const harnessIn = async (app) => {
    await loadDock(page, `#/@${app}${HARNESS}`);
    await carryOn(p, A, atHome(A), 60000);
    const end = Date.now() + T;
    while (!(await frameOf(page, app)?.evaluate(() => window.ready === true).catch(() => false))) {
        if (Date.now() > end) throw new Error(`${app}'s page did not start in its frame`);
        await page.waitForTimeout(150);
    }
    return frameOf(page, app);
};
const PARTITIONED = process.env.FRAMES_PARTITIONED === "1";

await step(p, "the wallet's own page, opened from the dock: it runs in a frame beside the list (where frames' storage is kept apart its page does not come up yet: reported)", async () => {
    // The wallet's page still uses the older supervisor for part of what it shows, in a frame of its own. Where the
    // browser shares a frame's storage that works in the dock; where it keeps it apart, that frame has no session
    // and the page stays empty. Its builder is moving it; here it is said, not failed.
    let asked = "";
    let up = true;
    try {
        asked = await open("tokens", () => !!document.querySelector('[data-testid="token-row"]'));
    } catch (e) {
        if (!PARTITIONED) throw e;
        up = false;
    }
    const f = frameOf(page, "tokens");
    const own = f ? page.frames().filter((x) => x.parentFrame() === f).map((x) => new URL(x.url() || "about:blank").host.split(".")[0]) : [];
    await shot("2-wallet");
    return up ? `${asked}; frames of the wallet's own: ${own.join(", ") || "none"}` : `NOT UP in this mode (the wallet's page uses the older supervisor in a frame of its own: ${own.join(", ") || "none"}); the steps below reach the wallet's plugin through the dock`;
});

await step(p, "the wallet's PLUGIN through the dock's one supervisor: the welcome payment is accepted and claimed (signed transactions), and the balance is 100 PSI", async () => {
    const f = await harnessIn("tokens");
    const state = await f.evaluate(() => new Promise((resolve) => { let stop = () => undefined; stop = window.plugin.onState((s) => { if (s.status !== "starting") { resolve(s); setTimeout(() => stop(), 0); } }); }));
    check(state.status === "live" && state.user === A, `the wallet's plugin is ${JSON.stringify(state)}`);
    check((await page.frames().filter((x) => x.parentFrame() === f)).length === 0, "the page made a frame of its own");
    const page1 = { page: { first: 20, after: null, last: null, before: null } };
    const end = Date.now() + T;
    let mine;
    for (;;) {
        mine = (await f.evaluate((a) => window.plugin.call("waiting", a), page1)).edges.map((e) => e.node).find((n) => n.incoming && n.creditor === "genesis");
        if (mine || Date.now() > end) break;
        await page.waitForTimeout(500);
    }
    check(mine, "no welcome payment waits for the account");
    await f.evaluate((a) => window.plugin.call("accept", a), { token: mine.token_id, creditor: "genesis", tag: mine.tag, memo: "" });
    let balance;
    for (;;) {
        balance = (await f.evaluate((a) => window.plugin.call("balances", a), page1)).edges.map((e) => e.node).find((n) => n.token?.id === 1)?.amount;
        if (balance === "100.0000" || Date.now() > end) break;
        await page.waitForTimeout(500);
    }
    check(balance === "100.0000", `the balance is ${balance}`);
    return `100.0000 PSI, claimed by the wallet's own view through the dock`;
});

await step(p, `a second app (${SHOP}, the test's asking app) is put on the chain and opened in the dock beside the wallet: two apps, one supervisor`, async () => {
    try {
        P(["create", "-i", SHOP]);
    } catch {
        // (It exists: this chain was used before.)
    }
    P(["push", "-"], JSON.stringify([{ sender: "prod", service: "genesis", method: "welcome", data: { account: SHOP } }]));
    const token = Number(fs.readFileSync(path.join(process.env.CHAIN_DIR, "psi-token"), "utf8").trim() || 1);
    const own = { trustee: "prod", beneficiary: "prod", kind: 0, tag: "" };
    P(["push", "-"], JSON.stringify([{ sender: "prod", service: "tokens", method: "transfer", data: { token_id: token, from: own, to: { trustee: "vserver", beneficiary: SHOP, kind: 31, tag: "" }, amount: { value: 50000000 }, memo: "fuel from the treasury", data: "", flags: 0, terms: 0 } }]));
    P(["upload", "-S", SHOP, "-t", "application/wasm", shopPlugin, "/client-plugin.wasm"]);
    // (A front page, so that the network says the app is installed and the dock lists it.)
    const front = path.join(process.env.CHAIN_DIR, "shop-index.html");
    fs.writeFileSync(front, "<!doctype html><title>The test's asking app</title><p>The test's asking app.</p>");
    P(["upload", "-S", SHOP, "-t", "text/html", front, "/index.html"]);
    // (So that the shop's own action is applied: a service that takes any action.)
    if (process.env.VERIFY_WASM && process.env.VERIFY_SCHEMA) P(["deploy", SHOP, process.env.VERIFY_WASM, process.env.VERIFY_SCHEMA]);
    await enterAs(p, A, SHOP);
    const f = await harnessIn(SHOP);
    const state = await f.evaluate(() => new Promise((resolve) => { let stop = () => undefined; stop = window.plugin.onState((s) => { if (s.status !== "starting") { resolve(s); setTimeout(() => stop(), 0); } }); }));
    check(state.status === "live" && state.user === A, `the asking app's plugin is ${JSON.stringify(state)}`);
    check(await f.evaluate(() => window.lib.dock.framed === true), "the page does not know it is in the dock");
    const inner = page.frames().filter((x) => x.parentFrame() === f).map((x) => new URL(x.url() || "about:blank").host);
    check(inner.length === 0, `the asking app's page made frames of its own: ${inner.join(", ")}`);
    // Both apps loaded, side by side: the wallet is brought to the front and the asking app again. (The dock's page
    // was loaded anew at the asking app's address just now, and an app's page is loaded when it is first shown.)
    await page.click('#dock [data-open="tokens"]');
    await page.waitForFunction(() => window.__home.active === "tokens" && window.__home.frames.includes("tokens"), null, { timeout: T });
    // (The frame is made once the core has said the wallet is entered as this account; its address follows a moment later.)
    for (const until = Date.now() + T; !frameOf(page, "tokens"); ) {
        if (Date.now() > until) throw new Error("the wallet's frame is not there");
        await page.waitForTimeout(100);
    }
    await page.click(`#dock [data-open="${SHOP}"]`);
    check((await f.evaluate(() => window.ready)) === true, "the asking app's page was loaded again by switching");
    // EXACTLY WHAT IS THERE of the supervisor's host. The dock IS a page of that host and runs the supervisor's
    // core itself: it holds NO frame of the headless supervisor (`/host.html`). Its one frame of its own origin is
    // the small opener (`/dock/opener.html`). Any frame of the supervisor's host under an APP's page belongs to a
    // page that still makes one for itself, and is named.
    const ofSupervisor = page
        .frames()
        .filter((x) => x !== page.mainFrame() && new URL(x.url() || "about:blank").host === `supervisor.${root}`)
        .map((x) => ({ path: new URL(x.url()).pathname, under: x.parentFrame() === page.mainFrame() ? "the dock" : new URL(x.parentFrame()?.url() || "about:blank").host.split(".")[0] }));
    const docks = ofSupervisor.filter((x) => x.under === "the dock");
    check(docks.length === 1 && docks[0].path === "/dock/opener.html", `the dock's own page holds these frames of the supervisor's host: ${JSON.stringify(docks)}`);
    check(!ofSupervisor.some((x) => x.path === "/host.html" && x.under === "the dock"), "the dock's page holds a frame of the headless supervisor");
    const others = ofSupervisor.filter((x) => x.under !== "the dock");
    check(others.every((x) => x.under === "tokens"), `a frame of the supervisor's host under a page that is not the wallet's: ${JSON.stringify(others)}`);
    // (Step 2 found the wallet's own frame; with the wallet loaded here it is found again, and named.)
    check(!ofSupervisor.some((x) => x.under === SHOP), "the asking app's page made a supervisor frame of its own");
    const state2 = await dockState(page);
    check(state2.open.includes("tokens") && state2.open.includes(SHOP) && state2.active === SHOP, `the dock has ${JSON.stringify(state2)}`);
    return `open: ${state2.open.join(", ")}; frames of the supervisor's host on this tab: none of the headless supervisor under the dock's page${others.length ? `, and ${others.map((x) => `${x.path} under the ${x.under === "tokens" ? "wallet" : x.under}'s page`).join(", ")} (the wallet's own, reported)` : " and no other"}`;
});

const buy = (memo) => ({ token: 1, amount: "0.2500", to: "prod", memo, method: "anything", data: "", standing: false, back: "" });
/** Starts the shop's purchase in its frame and leaves it waiting; `window.bought` holds what became of it. */
const startBuying = (memo) =>
    frameOf(page, SHOP).evaluate((args) => {
        window.bought = undefined;
        window.plugin.call("shop_buy", args).then(
            (value) => (window.bought = { ok: true, value }),
            (error) => (window.bought = { ok: false, error: String(error?.message ?? error) }),
        );
    }, buy(memo));
const bought = async (ms = T) => {
    const end = Date.now() + ms;
    for (;;) {
        const b = await frameOf(page, SHOP).evaluate(() => window.bought);
        if (b) return b;
        if (Date.now() > end) throw new Error("the shop's call was not answered");
        await page.waitForTimeout(150);
    }
};
const approval = () => page.frames().find((f) => f.parentFrame() === page.mainFrame() && new URL(f.url() || "about:blank").host === `tokens.${root}` && new URL(f.url()).pathname === "/approve.html");

await step(p, "the shop asks the wallet for a payment nothing covers: THE WALLET'S OWN approval page comes up on top of the shop, inside the dock, named as the wallet's; the tab went nowhere and the shop's call waits", async () => {
    const before = tops().length;
    await startBuying("dock one");
    await page.waitForSelector("#ask:not([hidden])", { timeout: T });
    const said = (await page.locator("#ask > header").innerText()).replace(/\s+/g, " ");
    // (The asking app is named as the dock names the account it stands at: the one list's name for `bridge`.)
    check(/\bWallet\b/.test(said) && said.includes("Bridge asked for this"), `the dock's bar over it says: ${said}`);
    // IT TAKES NO PRESS AT FIRST: the page on top is not given the pointer for a moment after it appears, so a press
    // that was on its way to the asking app's page does not land on Approve.
    check(await page.evaluate(() => document.getElementById("ask").classList.contains("hold") && getComputedStyle(document.querySelector("#ask iframe")).pointerEvents === "none"), "the approval page takes presses from the moment it appears");
    const f = approval();
    check(f, "the page on top is not the wallet's approval page");
    const url = new URL(f.url());
    check(/^[0-9a-f]{32}$/.test(url.searchParams.get("request") ?? "") && url.searchParams.get("user") === A && [...url.searchParams.keys()].length === 2, `its address is ${f.url()}`);
    await f.getByTestId("approve-yes").waitFor({ timeout: T });
    const text = (await f.locator("main").innerText()).replace(/\s+/g, " ");
    check(text.includes("0.2500") && text.includes(`@${SHOP}`), `the wallet's page shows: ${text.slice(0, 200)}`);
    check(tops().length === before && atDock(page.url()), `the tab navigated: ${tops().slice(before).join(", ")}`);
    check((await frameOf(page, SHOP).evaluate(() => window.bought)) === undefined, "the shop's call was answered before the person decided");
    check(pushes.length === 1, `transactions pushed so far: ${pushes.length}`);
    await shot("3-asked");
    return `the dock: "${said}"; the wallet's page: "${text.slice(0, 120)}"`;
});

await step(p, "the person approves ON THE WALLET'S PAGE: it comes down, the shop's same call is answered, ONE transaction of both apps' actions was signed with no further question, and nobody navigated", async () => {
    const before = tops().length;
    const from = pushes.length;
    // (The wallet's page holds Approve for a moment after it comes into view or is given the focus.)
    await page.waitForTimeout(1500);
    await page.waitForSelector("#ask:not(.hold)", { timeout: T });
    await approval().getByTestId("approve-yes").click();
    const result = await bought();
    await page.waitForSelector("#ask", { state: "hidden", timeout: T });
    check(!approval(), "the wallet's approval page is still there");
    check(pushes.length === from + 1, `pushed ${pushes.length - from} transaction(s); the call: ${JSON.stringify(result)}`);
    const applied = !!process.env.VERIFY_WASM;
    check(applied ? result.ok && String(result.value).startsWith("paid") : !result.ok && /unknown service account/.test(result.error), `the shop's call: ${JSON.stringify(result)}`);
    check(tops().length === before && atDock(page.url()), `the tab navigated: ${tops().slice(before).join(", ")}`);
    check((await dockState(page)).active === SHOP && (await frameOf(page, SHOP).evaluate(() => window.ready)) === true, "the shop's page is not where it was");
    await shot("4-approved");
    return `the shop was answered ${JSON.stringify(result).slice(0, 120)}${applied ? "" : " (signed and sent; the shop's account runs no service on this chain)"}`;
});

await step(p, "asked again and closed with \"Not now\": the page comes down, the shop's call is answered with the wallet's own refusal, nothing is pushed, nobody navigated", async () => {
    const before = tops().length;
    const from = pushes.length;
    await startBuying("dock two");
    await page.waitForSelector("#ask:not([hidden])", { timeout: T });
    // (The place for it is shown before its frame has an address: waited for, not assumed.)
    for (const end = Date.now() + T; !approval(); ) {
        if (Date.now() > end) throw new Error("the wallet's approval page did not come up");
        await page.waitForTimeout(100);
    }
    await approval().getByTestId("approve-yes").waitFor({ timeout: T });
    await page.click('#ask [data-do="ask-close"]');
    const result = await bought();
    check(!result.ok && /needs-user: tokens [0-9a-f]{32}/.test(result.error), `the shop's call: ${JSON.stringify(result)}`);
    check(!(await page.locator("#ask").isVisible()) && !approval(), "the approval page is still there");
    check(pushes.length === from && tops().length === before, `pushed ${pushes.length - from}; navigations ${tops().length - before}`);
    return result.error.slice(0, 100);
});

await step(p, "declined on the wallet's page: it comes down and the shop hears \"declined\"", async () => {
    const from = pushes.length;
    await startBuying("dock two");
    await page.waitForSelector("#ask:not([hidden])", { timeout: T });
    await page.waitForTimeout(1500);
    await page.waitForSelector("#ask:not(.hold)", { timeout: T });
    await approval().getByTestId("approve-no").click();
    const result = await bought();
    check(result.ok && result.value === "declined" && pushes.length === from, `the shop's call: ${JSON.stringify(result)}; pushed ${pushes.length - from}`);
    await page.waitForSelector("#ask", { state: "hidden", timeout: T });
});

// THE WALLET NEVER OPENED AS THE ACCOUNT, and another app asks it for approval (gofractally/psibase#2473). The wallet's
// approval page is not put on top to say "the wallet is open as nobody here": the dock says the wallet has not been
// opened as this account and has the ONE press for it. After that round the same request brings the approval page.
await step(p, "a first-time account that never opened the Wallet: another app asks the wallet for approval in the dock; the dock says the Wallet is not open as this account, with one press, and no dead end; after the round the approval page comes", async () => {
    const D = `dn${rand()}`;
    const q = await person();
    const tab = q.page;
    await q.context.addInitScript(harnessScript, [HARNESS, SHOP]);
    const home = async () => atDock(tab.url()) && (await tab.evaluate(() => window.__home?.account)) === D;
    await signUpAtWww(q, D);
    await loadDock(tab);
    if (!(await carryOn(q, D, home, 20000).then(() => true, () => false))) {
        await tab.waitForSelector('#welcome:not([hidden]) [data-do="sign-in"]', { timeout: T });
        await tab.click('#welcome:not([hidden]) [data-do="sign-in"]');
        await carryOn(q, D, home, 90000);
    }
    // The asking app is entered as this account (its own round); the wallet is NOT, and was never opened.
    await enterAs(q, D, SHOP);
    const inShop = async () => {
        await loadDock(tab, `#/@${SHOP}${HARNESS}`);
        await carryOn(q, D, home, 60000);
        const end = Date.now() + T;
        while (!(await frameOf(tab, SHOP)?.evaluate(() => window.ready === true).catch(() => false))) {
            if (Date.now() > end) throw new Error(`the asking app's page did not start in its frame: note "${(await tab.locator("#note:not([hidden])").innerText().catch(() => "")).replace(/\s+/g, " ")}"`);
            await tab.waitForTimeout(150);
        }
        return frameOf(tab, SHOP);
    };
    const ask = (f) =>
        f.evaluate((args) => {
            window.bought = undefined;
            window.plugin.call("shop_buy", args).then(
                (value) => (window.bought = { ok: true, value }),
                (error) => (window.bought = { ok: false, error: String(error?.message ?? error) }),
            );
        }, buy("never opened"));
    const walletOnTop = () => tab.frames().find((f) => f.parentFrame() === tab.mainFrame() && new URL(f.url() || "about:blank").host === `tokens.${root}`);
    let f = await inShop();
    check(!(await dockState(tab)).frames.includes("tokens"), "the wallet is open already");
    await ask(f);
    await tab.waitForSelector("#ask:not([hidden]) #ask-needs-entry", { timeout: T });
    const said = (await tab.locator("#ask-needs-entry").innerText()).replace(/\s+/g, " ");
    check(said.includes(`Wallet has not been opened as ${D} on this device yet.`) && said.includes(`Open Wallet as ${D}`), `the dock says: ${said}`);
    check(!walletOnTop(), "the wallet's page was put on top though the wallet is not open as this account");
    check(!/open as nobody/i.test(await tab.locator("#ask").innerText()), "the dead end is shown");
    // The one press: the wallet is entered as this account, and the tab comes back to the dock.
    await tab.click('#ask [data-do="ask-connect"]');
    await carryOn(q, D, home, 90000);
    check((await tab.evaluate(() => window.__home.account)) === D, "the dock is not this account's after the round");
    // The same request again: now the wallet's own approval page is on top, as this account.
    f = await inShop();
    await ask(f);
    const end = Date.now() + T;
    let top;
    for (;;) {
        top = walletOnTop();
        const text = top ? await top.evaluate(() => document.body?.innerText ?? "").catch(() => "") : "";
        if (top && new URL(top.url()).pathname === "/approve.html" && /0\.2500/.test(text)) {
            check(!/open as nobody|not as @/i.test(text), `the wallet's page says: ${text.replace(/\s+/g, " ").slice(0, 160)}`);
            break;
        }
        if (Date.now() > end) throw new Error(`the wallet's approval page did not come after the round: ask "${(await tab.locator("#ask").innerText().catch(() => "")).replace(/\s+/g, " ").slice(0, 200)}"; page "${text.replace(/\s+/g, " ").slice(0, 160)}"; the call: ${JSON.stringify(await f.evaluate(() => window.bought).catch(() => null))}`);
        await tab.waitForTimeout(200);
    }
    const whoami = await top.evaluate(() => fetch("/common/whoami").then((r) => r.json()).then((j) => j.account));
    check(whoami === D, `the wallet's own host says ${whoami}`);
    await tab.screenshot({ path: `${shots}/5-never-opened.png` }).catch(() => {});
    await q.context.close();
    return `the dock said: "${said.slice(0, 90)}"; after the one press the wallet's approval page came, as ${D}`;
}, false);

await step(p, "a WINDOW of another network: the app asks, the dock asks the person in its own bar naming the host, nothing opens before Open; the window is told which app asks, messages pass both ways, and it cannot send the dock's tab away", async () => {
    const f = frameOf(page, SHOP);
    const before = tops().length;
    await f.evaluate((to) => {
        window.other = undefined;
        window.lib.dock.window(to).then(
            (w) => {
                window.other = w;
                w.onMessage((data) => window.heard.push(data));
            },
            (e) => (window.otherRefused = String(e.message)),
        );
    }, `${OTHER}/embed`);
    await page.waitForSelector("#bar:not([hidden])", { timeout: T });
    const said = (await page.locator("#bar").innerText()).replace(/\s+/g, " ");
    check(said.includes("bridge.other-network.example") && /wants to open/.test(said), `the dock's bar says: ${said}`);
    check(context.pages().length === 1, "a window was opened before the person pressed Open");
    const [opened] = await Promise.all([context.waitForEvent("page", { timeout: T }), page.click('#bar [data-do="outside-open"]')]);
    await f.waitForFunction(() => !!window.other && window.heard.some((m) => m?.hello), null, { timeout: T });
    const hello = (await f.evaluate(() => window.heard)).find((m) => m.hello);
    // What that window could see and do of the page that opened it.
    check(hello.seen.hasOpener && hello.seen.openerIsItsTop === false, `its opener: ${JSON.stringify(hello.seen)}`);
    check(hello.seen.sentTheTabAway === "SecurityError" && atDock(page.url()) && tops().length === before, `it tried to send the dock's tab away: ${hello.seen.sentTheTabAway}; the tab is at ${page.url()}`);
    await f.evaluate(() => window.other.post({ ask: "would you take 5 PSI?" }));
    await f.waitForFunction(() => window.heard.some((m) => m?.echo?.ask), null, { timeout: T });
    const heard = await f.evaluate(() => window.heard);
    const answer = heard.find((m) => m.echo?.ask);
    check(answer.echo.ask === "would you take 5 PSI?" && answer.from === originOf("supervisor"), `the window heard the app's message from ${answer.from}: ${JSON.stringify(answer)}`);
    // The first thing it was told, in answer to its hello, is the dock's own word on which app asks.
    const first = heard.find((m) => m.echo);
    check(first.echo.dock === 1 && first.echo.type === "from" && first.echo.app === SHOP && first.from === originOf("supervisor"), `what the window was told first: ${JSON.stringify(first)}`);
    // Another app's page cannot post into it: the wallet's frame asks, and nothing reaches the window.
    await frameOf(page, "tokens")?.evaluate(() => window.parent.postMessage({ dock: 1, type: "window-post", id: 1, data: { intruder: true } }, "*")).catch(() => undefined);
    await page.waitForTimeout(500);
    check(!(await f.evaluate(() => window.heard)).some((m) => m.echo?.intruder), "another app's page posted into the window");
    await shot("5-other-network");
    // WHILE IT IS OPEN the dock says so in its own header, and nothing of the dock's lies over the app's page.
    const note = (await page.locator("#win").innerText()).replace(/\s+/g, " ");
    check(/bridge\.other-network\.example is open in another window/.test(note), `while it is open the dock's header says: ${note}`);
    check(!(await page.locator("#bar").isVisible()), "the dock's bar still lies over the app's page while the window is open");
    const over = await page.evaluate(() => {
        const win = document.getElementById("win").getBoundingClientRect();
        const stage = document.getElementById("stage").getBoundingClientRect();
        return win.bottom <= stage.top + 1;
    });
    check(over, "the note of the open window reaches into the app's area");
    // Closed from the dock: the window closes and the app is told.
    await page.click('#win [data-do="outside-close"]');
    await f.evaluate(() => window.other.closed);
    await opened.waitForEvent("close", { timeout: 5000 }).catch(() => undefined);
    check(opened.isClosed(), "the window is still open");
    // An address of THIS network is not opened this way.
    const refused = await f.evaluate((to) => window.lib.dock.window(to).then(() => "opened", (e) => String(e.message)), `${originOf("tokens")}/`);
    check(refused === "not an address of another network", `asked for an app of this network: ${refused}`);
    return `the bar: "${said}"; the window's opener is not the dock's page, and its try at sending the tab away gave ${hello.seen.sentTheTabAway}`;
});

await step(p, "the Terminal, from the dock: every app's text screen in a page, through the dock's one supervisor like any app; the wallet's screen opens in it and shows the account's PSI", async () => {
    const asked = await open("cli", () => window.__cli?.ready === true, terminalWaits(p, A));
    check(asked !== "nothing was asked", "the dock did not ask before the terminal was opened as this account");
    const f = frameOf(page, "cli");
    const screen = () => f.evaluate(() => window.__cli?.text() ?? "");
    const until = async (ok, why) => {
        const end = Date.now() + T;
        for (;;) {
            const text = await screen().catch(() => "");
            if (ok(text)) return text;
            if (Date.now() > end) throw new Error(`the terminal does not show ${why}:\n${text}`);
            await page.waitForTimeout(150);
        }
    };
    const landing = await until((t) => t.split("\n")[0].includes(A) && /Wallet/.test(t), "its landing screen as this account");
    // The wallet's card: its number is the key that opens it.
    const card = /(\d)\s+Wallet/.exec(landing)?.[1];
    check(card, `no card for the wallet on the landing screen:\n${landing}`);
    await f.locator("#terminal").click();
    await page.keyboard.press(card);
    const wallet = await until((t) => t.split("\n")[0].includes("clpsi  tokens") && /PSI\s+\d+\.\d{4}/.test(t), "the wallet's screen with the PSI balance");
    const line = wallet.split("\n").find((l) => /PSI\s+\d+\.\d{4}/.test(l)).trim().replace(/\s+/g, " ");
    check(atDock(page.url()) && (await dockState(page)).active === "cli", "the terminal is not in front in the dock");
    // WHOSE SUPERVISOR: the dock's one. The terminal's page makes no frame of the supervisor's host of its own; the
    // dock carries its channels, marked as the terminal page's, and the dock's page still holds exactly one such frame.
    const own = page.frames().filter((x) => x.parentFrame() === f).map((x) => `${new URL(x.url() || "about:blank").host.split(".")[0]}${new URL(x.url() || "about:blank").pathname}`);
    check(!own.some((x) => x.startsWith("supervisor")), `the terminal's page made frames of its own: ${own.join(", ")}`);
    const docks = page.frames().filter((x) => x.parentFrame() === page.mainFrame() && new URL(x.url() || "about:blank").host === `supervisor.${root}`).map((x) => new URL(x.url()).pathname);
    check(docks.length === 1 && docks[0] === "/dock/opener.html", `the dock's page holds these frames of the supervisor's host: ${docks.join(", ")}`);
    // The terminal's page carries an icon of its own, and told the dock: its entry in the list shows it now, in place of the letter.
    await page.waitForSelector('#dock [data-open="cli"] img.mark.icon', { timeout: T });
    const icon = await page.locator('#dock [data-open="cli"] img.mark.icon').getAttribute("src");
    check(icon?.startsWith("data:image/svg+xml,"), `the Terminal's entry shows ${String(icon).slice(0, 40)}`);
    await shot("6-terminal");
    return `${asked}; the wallet's screen: "${line}"; the terminal's page has no supervisor frame of its own`;
});

await step(p, "ON AN APP'S OWN HOST (not in the dock): the same request is refused with a hop, the page shows the wallet's sentence and ONE button, the press takes the tab to the wallet's approval page, and after Approve the person is back and the same call is paid", async () => {
    if (PARTITIONED)
        return "NOT RUN in this mode: on pages of their own the request the wallet's plugin recorded under the asking app's page is not in the store the wallet's own page sees (gofractally/psibase#2376); the dock is the path there";
    const tab = await context.newPage();
    const q = { page: tab, log: [], navigations: [] };
    tab.on("console", (m) => q.log.push(`[console.${m.type()}] ${m.text().slice(0, 300)}`));
    try {
        // The asking app is opened as the account at its own address, as any app is (the network's own round).
        await tab.goto(`${originOf("supervisor")}/sign-in.html?${new URLSearchParams({ step: "account", app: SHOP, path: HARNESS })}`);
        const atShop = async () => new URL(tab.url()).host === `${SHOP}.${root}` && new URL(tab.url()).pathname === HARNESS && (await tab.evaluate(() => window.ready === true).catch(() => false));
        await carryOn(q, A, atShop, 90000);
        const state = await tab.evaluate(() => new Promise((resolve) => { let stop = () => undefined; stop = window.plugin.onState((s) => { if (s.status !== "starting") { resolve(s); setTimeout(() => stop(), 0); } }); }));
        check(state.status === "live" && state.user === A, `the asking app's plugin, at its own address, is ${JSON.stringify(state)}`);
        const back = `${HARNESS}?from=approve`;
        const from = pushes.length;
        // What a page does with the library (DOCK-APPS.md, section 5): the call, `needsUser`, the sentence and one button.
        const need = await tab.evaluate(async (args) => {
            try {
                return { paid: await window.plugin.call("shop_buy", args) };
            } catch (e) {
                const need = window.lib.needsUser(e);
                if (!need) return { raw: String(e?.message ?? e), needs: e?.needs ?? null };
                window.need = need;
                const button = document.createElement("button");
                button.id = "decide";
                button.textContent = "Decide in your wallet";
                button.onclick = () => window.plugin.proceed(window.need);
                document.body.append(document.createTextNode(need.sentence), button);
                return { app: need.app, sentence: need.sentence, hop: need.hop };
            }
        }, { ...buy("own host"), back });
        check(need.app === "tokens" && /^[0-9a-f]{32}$/.test(need.hop ?? "") && need.sentence, `the refusal gave no hop: ${JSON.stringify(need)}`);
        check(!/needs-user|[0-9a-f]{32}/.test(need.sentence) && need.sentence.includes("0.2500"), `the sentence a person is shown: ${need.sentence}`);
        check(new URL(tab.url()).host === `${SHOP}.${root}` && pushes.length === from, "the page left, or something was pushed, before the person pressed");
        // The press: the supervisor says where to go, and the library goes there.
        await Promise.all([tab.waitForURL((u) => u.host === `tokens.${root}` && u.pathname === "/approve.html", { timeout: T }), tab.click("#decide")]);
        const at = new URL(tab.url());
        check(/^[0-9a-f]{32}$/.test(at.searchParams.get("request") ?? "") && at.searchParams.get("user") === A && [...at.searchParams.keys()].length === 2, `the wallet's approval page was opened at ${tab.url()}`);
        check(at.searchParams.get("request") !== need.hop, "the hop the page held is the request's id");
        await tab.getByTestId("approve-yes").waitFor({ timeout: T });
        await tab.waitForTimeout(1500);
        await Promise.all([tab.waitForURL((u) => u.host === `${SHOP}.${root}` && u.pathname === HARNESS && u.search === "?from=approve", { timeout: T }), tab.getByTestId("approve-yes").click()]);
        await tab.waitForFunction(() => window.ready === true, null, { timeout: T });
        // Back at the asking app: the same call, asked again, is paid: one transaction.
        const again = await tab.evaluate((args) => window.plugin.call("shop_buy", args).then((value) => ({ ok: true, value }), (e) => ({ ok: false, error: String(e?.message ?? e) })), { ...buy("own host"), back });
        check(again.ok && String(again.value).startsWith("paid") && pushes.length === from + 1, `asked again: ${JSON.stringify(again)}; pushed ${pushes.length - from}`);
        return `the page was shown "${need.sentence.slice(0, 80)}" and one button; the press led to ${at.host}${at.pathname}; back at the asking app the same call answered ${JSON.stringify(again.value)}`;
    } finally {
        await tab.close().catch(() => undefined);
    }
});

await step(p, "a browser that does not say where a request comes from: the app's host refuses the dock, and the dock says so in plain words with a link that opens the app in its own tab (no button that leads back to the same thing)", async () => {
    // WHAT THE NODE DOES with a frame's document asked for by a page of this network that does not say which page:
    // asked here directly, with the browser's own labels for such a request and no Referer; and with the dock's
    // Referer, for comparison.
    const files = originOf("ipfs");
    const asFrame = { "sec-fetch-site": "same-site", "sec-fetch-mode": "navigate", "sec-fetch-dest": "iframe" };
    const unsaid = await context.request.get(`${files}/`, { headers: asFrame, maxRedirects: 0 });
    const said = await context.request.get(`${files}/`, { headers: { ...asFrame, referer: `${HOME}/` }, maxRedirects: 0 });
    check(unsaid.status() === 403 && (await unsaid.text()).includes("a page may not ask another app's host"), `with no Referer the node answered ${unsaid.status()}`);
    check(said.status() !== 403, `with the dock's Referer the node answered ${said.status()}`);
    // IN THE BROWSER the same answer is given to the Files app's frame here (a browser does not let a test take
    // one header off a request it makes, so the node's own refusal, as just read, is what the frame is answered).
    const refusal = { status: unsaid.status(), contentType: "application/json", body: await unsaid.text() };
    let stripped = 0;
    await context.route(`${files}/**`, (route) => {
        const request = route.request();
        if (!request.isNavigationRequest() || request.frame().parentFrame() === null) return route.continue();
        stripped++;
        return route.fulfill(refusal);
    });
    await page.click('#dock [data-open="ipfs"]');
    const note = page.locator("#note:not([hidden])");
    await note.waitFor({ timeout: T });
    // First the dock can only take it for an app that was never opened as this account: one press, a round, and back.
    const connect = page.locator('#note:not([hidden]) [data-do="connect"]');
    if (await connect.isVisible().catch(() => false)) {
        await connect.click();
        await carryOn(p, A, async () => atDock(page.url()), 60000);
    }
    // Back in the dock with the app still refused: the round was not what it lacked, and the dock says what is.
    await page.waitForFunction(() => /cannot open inside this page/.test(document.getElementById("note")?.textContent ?? ""), null, { timeout: T });
    const words = (await note.innerText()).replace(/\s+/g, " ");
    // (This browser does say who asks for the dock's own small frame, so the dock cannot know the request was stripped
    // on the way: it says the app cannot open here, and does not blame the browser. The browser's own sentence is
    // for one that says nothing anywhere: desk.test.ts.)
    check(words.includes("Files cannot open inside this page."), `the dock says: ${words}`);
    const link = note.locator("a");
    check((await link.innerText()) === "Open Files in its own tab" && (await link.getAttribute("href"))?.startsWith(`${files}/`) && (await link.getAttribute("target")) === "_blank", `the link: ${await link.evaluate((a) => a.outerHTML)}`);
    check((await note.locator("button").count()) === 0, "the note still has a button that leads back to the same thing");
    check(stripped > 0, "the frame's document was never asked for");
    const refused = await frameOf(page, "ipfs")?.evaluate(() => document.body?.innerText ?? "").catch(() => "");
    await context.unroute(`${files}/**`);
    await shot("7-no-referer");
    return `the node: 403 with no Referer, ${said.status()} with the dock's; the dock: "${words}"; the frame holds the node's refusal: ${String(refused).slice(0, 90)}`;
});

// EVERY APP OF THE DOCK'S LIST, one by one, as a person opens it: after its one round its page is in its frame,
// its own host says it is this account, and it shows its first screen. (The Wallet, the Terminal and the asking app
// are walked above.) An app that does not come up framed fails here.
const LISTED = [
    { app: "symbol", name: "Symbols", shows: /Get a symbol/ },
    { app: "ipfs", name: "Files", shows: /Your files/ },
    { app: "exchange", name: "Exchange", shows: /Markets/ },
    { app: "contacts", name: "Contacts", shows: /Add a contact/ },
    { app: "profiles", name: "Profile", shows: /Display name/ },
    { app: "vserver", name: "Resources", shows: /fuel|disk|Resources/i },
    // Favor still uses the older supervisor in a frame of its own: where frames' storage is kept apart it comes up but
    // not signed in (it has no client plugin to be moved to yet). Said, not failed, in that mode only.
    { app: "favor", name: "Favor", shows: /Good to see you/, legacy: true },
];
for (const each of LISTED)
    await step(p, `${each.name}, from the dock: its page comes up in its frame as ${A} and shows its first screen`, async () => {
        const listed = await page.locator(`#dock [data-open="${each.app}"] .label`).innerText().catch(() => "");
        check(listed === each.name, `the dock lists it as "${listed}"`);
        let asked;
        try {
            asked = await open(each.app, () => (document.body?.innerText ?? "").trim().length > 40);
        } catch (e) {
            throw new Error(`${e.message}; the dock: ${(await page.locator("#note:not([hidden])").innerText().catch(() => "")).replace(/\s+/g, " ")}; ${p.log.filter((l) => /Content Security|frame-ancestors|pageerror/.test(l)).slice(-2).join(" | ")}`);
        }
        const f = frameOf(page, each.app);
        const end = Date.now() + T;
        let text = "";
        while (!each.shows.test(text)) {
            if (Date.now() > end) {
                if (each.legacy && PARTITIONED) return `${asked}; up, NOT SIGNED IN in this mode (the older supervisor in a frame of its own): "${text.slice(0, 80)}"`;
                throw new Error(`its first screen does not show: "${text.slice(0, 200)}"`);
            }
            await page.waitForTimeout(200);
            text = (await f.evaluate(() => document.body?.innerText ?? "").catch(() => "")).replace(/\s+/g, " ");
        }
        const host = await f.evaluate(() => fetch("/common/whoami").then((r) => r.json()).then((j) => j.account));
        check(host === A, `its own host says it is ${host}`);
        check(!(await page.locator("#note:not([hidden])").isVisible()), "the dock's note is still over it");
        check(atDock(page.url()) && (await dockState(page)).active === each.app, "it is not in front in the dock");
        return `${asked}; "${text.slice(0, 70)}"`;
    }, false);

// TWO APPS OPEN, AND THE SECOND SIGNS. One core serves every app's frame here. A transaction is the app's whose frame
// asked: checked by that app's rules and its own entry, whichever app was opened first. (It was once checked as the
// first app opened, which refused the second's own action, or would have signed for the wrong app.)
await step(p, "two apps open in the dock, the Wallet first and Profile second: Profile's own transaction (a display name saved) is signed as Profile's and applied; the Wallet being open first changes nothing", async () => {
    await loadDock(page, "#/@tokens/");
    await carryOn(p, A, atHome(A), 60000);
    await open("tokens", () => !!document.querySelector('[data-testid="token-row"]'));
    await open("profiles", () => /Display name/.test(document.body?.innerText ?? ""));
    const state = await dockState(page);
    check(state.frames.includes("tokens") && state.frames.includes("profiles") && state.active === "profiles", `the dock: ${JSON.stringify(state)}`);
    const f = frameOf(page, "profiles");
    const from = pushes.length;
    const name = `Walker ${A.slice(-4)}`;
    const input = f.getByLabel("Display name").first();
    await input.fill(name, { timeout: T });
    await f.getByRole("button", { name: "Save" }).first().click({ timeout: T });
    const end = Date.now() + T;
    while (pushes.length === from) {
        if (Date.now() > end) throw new Error(`nothing was signed for Profile: "${(await f.evaluate(() => document.body.innerText)).replace(/\s+/g, " ").slice(0, 240)}"; ${p.log.filter((l) => /host|not-signed|refused|error/i.test(l)).slice(-4).join(" | ")}`);
        await page.waitForTimeout(200);
    }
    const pushed = pushes[pushes.length - 1];
    check(pushes.length === from + 1, `pushed ${pushes.length - from} transactions`);
    const text = (await f.evaluate(() => document.body.innerText)).replace(/\s+/g, " ");
    check(!/could not|refused|signed-out|not-signed-in/i.test(text), `Profile says: ${text.slice(0, 200)}`);
    return `one transaction pushed for Profile (${JSON.stringify(pushed).slice(0, 80)}); the Wallet was opened first`;
}, false);

// SWITCHING ACCOUNTS. A second account of the same person in the SAME browser. When the dock's account changes,
// every app's frame goes with it: none goes on showing or acting as the account that was left.
const C = `dm${rand()}`;
const toAccounts = () => page.goto(`${originOf("supervisor")}/sign-in.html?${new URLSearchParams({ step: "account", app: "home", path: "/", asked: "1" })}`);
const noTrace = async (of, where) => {
    for (const f of page.frames().filter((x) => x.parentFrame() === page.mainFrame())) {
        const text = await f.evaluate(() => document.body?.innerText ?? "").catch(() => "");
        check(!text.includes(of), `${where}: a frame of ${new URL(f.url() || "about:blank").host} still shows ${of}`);
    }
};
await step(p, `a second account (${C}) in the same browser: the dock is ${C}'s, with none of ${A}'s frames; the Wallet, whose own host is still ${A}'s, is not shown as ${A}: the dock says so and takes its page away; after the one round it is ${C}'s`, async () => {
    // As A: the wallet and Symbols are open. (The wallet at its first page: the steps above left it at the harness.)
    await loadDock(page, "#/@tokens/");
    await carryOn(p, A, atHome(A), 60000);
    await open("tokens", () => !!document.querySelector('[data-testid="token-row"]'));
    await open("symbol", () => /Get a symbol/.test(document.body?.innerText ?? ""));
    check((await dockState(page)).frames.length >= 2, "the two apps are not both loaded");
    await toAccounts();
    // (The accounts page's own "New account" button, for a browser that already knows somebody's accounts.)
    await page.locator('button[data-signup="provider"]').first().click({ timeout: T });
    const did = await carryOn(p, C, atHome(C), 120000);
    await page.waitForSelector('#dock [data-open="tokens"]', { timeout: T });
    let state = await dockState(page);
    check(state.account === C && state.frames.length === 0 && state.active === undefined, `the dock after the switch: ${JSON.stringify(state)}`);
    check((await page.locator("#me .label").innerText()) === C, "the header does not say the new account");
    // The wallet: its own host is entered as A. The dock says so; its page is gone, not behind the note.
    await page.click('#dock [data-open="tokens"]');
    await page.waitForSelector("#note:not([hidden])", { timeout: T });
    const note = (await page.locator("#note").innerText()).replace(/\s+/g, " ");
    check(note.includes(`Wallet is signed in as ${A} here, not as ${C}.`) || note.includes(`Wallet has not been opened as ${C}`), `the dock says: ${note}`);
    await page.waitForFunction(() => !window.__home.frames.includes("tokens") || !document.querySelector('#stage iframe[data-app="tokens"]'), null, { timeout: T }).catch(() => {});
    if (note.includes("signed in as")) check(!frameOf(page, "tokens"), "the wallet's page, entered as the other account, is still in the dock");
    await noTrace("100.0000", "as the new account, before its round");
    // The one round: the wallet is C's.
    const asked = await openFor(p, C, "tokens", () => !!document.querySelector('[data-testid="token-row"]') || /Wallet/.test(document.body?.innerText ?? ""));
    const host = await frameOf(page, "tokens").evaluate(() => fetch("/common/whoami").then((r) => r.json()).then((j) => j.account));
    check(host === C, `the wallet's own host says ${host}`);
    await noTrace(A, "after the round");
    state = await dockState(page);
    check(state.account === C && state.active === "tokens", `the dock: ${JSON.stringify(state)}`);
    return `${did.join(", ") || "entered"}; the dock said: "${note.slice(0, 90)}"; ${asked}`;
}, false);

await step(p, `back to ${A}: again no frame of ${C}'s stays; and signing out leaves no frame at all`, async () => {
    check((await dockState(page)).account === C, "the dock is not the second account's: the step before did not get there");
    await toAccounts();
    await carryOn(p, A, atHome(A), 120000);
    await page.waitForSelector('#dock [data-open="tokens"]', { timeout: T });
    let state = await dockState(page);
    check(state.account === A && state.frames.length === 0, `the dock after switching back: ${JSON.stringify(state)}`);
    await page.click('#dock [data-open="tokens"]');
    await page.waitForSelector("#note:not([hidden])", { timeout: T });
    await page.waitForTimeout(800);
    await noTrace(C, "back as the first account, before its round");
    const asked = await open("tokens", () => !!document.querySelector('[data-testid="token-row"]'));
    const host = await frameOf(page, "tokens").evaluate(() => fetch("/common/whoami").then((r) => r.json()).then((j) => j.account));
    check(host === A, `the wallet's own host says ${host}`);
    // Signing out, from the dock's own account sheet.
    await page.click("#me");
    await page.click('[data-do="sign-out"]');
    const out = async () => atDock(page.url()) && (await page.evaluate(() => window.__home && window.__home.account === null).catch(() => false));
    await carryOn(p, "", out, 60000).catch(async () => check(await out(), `signing out did not end at the dock as nobody: ${page.url()}`));
    await page.waitForSelector("#welcome:not([hidden])", { timeout: T });
    state = await dockState(page);
    check(state.account === null && state.frames.length === 0 && (await page.locator("#stage iframe").count()) === 0, `after signing out: ${JSON.stringify(state)}`);
    return `${asked}; signed out: no frame, the welcome page`;
}, false);

// THE OTHER ORDER, by somebody else in a browser of their own: the walk above opens the Wallet first and the Terminal
// after it; here the Terminal is the first app the account opens, and the Wallet the second.
const B = `dl${rand()}`;
await step(p, `somebody else (${B}) opens the Terminal FIRST and the Wallet second: under the dock's note the terminal starts nothing, after the one press it is ${B}'s, and the wallet opens beside it`, async () => {
    const q = await person();
    const tab = q.page;
    const home = async () => atDock(tab.url()) && (await tab.evaluate(() => window.__home?.account)) === B;
    await signUpAtWww(q, B);
    await loadDock(tab);
    if (!(await carryOn(q, B, home, 20000).then(() => true, () => false))) {
        await tab.waitForSelector('#welcome:not([hidden]) [data-do="sign-in"]', { timeout: T });
        await tab.click('#welcome:not([hidden]) [data-do="sign-in"]');
        await carryOn(q, B, home, 90000);
    }
    await tab.waitForSelector('#dock [data-open="cli"]', { timeout: T });
    const asked = await openFor(q, B, "cli", () => window.__cli?.ready === true, terminalWaits(q, B));
    check(asked !== "nothing was asked", "the dock did not ask before the terminal was opened as this account");
    const loads = () => q.navigations.filter((n) => !n.top && new URL(n.url || "about:blank").host === `cli.${root}`).length;
    const screen = () => frameOf(tab, "cli")?.evaluate(() => window.__cli?.text() ?? "").catch(() => "") ?? "";
    const end = Date.now() + T;
    let landing = "";
    // (Its first screen lists the apps by their accounts for somebody who has used none yet: the wallet is "tokens" there.)
    while (!(landing.split("\n")[0].includes(B) && /Your apps/.test(landing) && /\d\s+(Wallet|tokens)/.test(landing))) {
        if (Date.now() > end) {
            await tab.screenshot({ path: `${shots}/fail-terminal-first.png` }).catch(() => {});
            throw new Error(`the terminal does not show its landing screen as ${B}: "${landing.replace(/\s+/g, " ").slice(0, 200)}"; its frame was loaded ${loads()} times; the dock: ${JSON.stringify(await dockState(tab).catch(() => null))}; ${q.log.slice(-8).join(" | ")}`);
        }
        await tab.waitForTimeout(150);
        landing = await screen();
    }
    // The Wallet second. (Where frames' storage is kept apart its own page does not come up yet, as in the step above: said, not failed.)
    let wallet = "the wallet's page is up beside it";
    try {
        await openFor(q, B, "tokens", () => !!document.querySelector('[data-testid="token-row"]'));
    } catch (e) {
        if (!PARTITIONED) throw e;
        wallet = "the wallet's own page NOT UP in this mode (as above)";
    }
    const state = await dockState(tab);
    check(state.active === "tokens" && state.open.includes("cli") && state.open.includes("tokens"), `the dock: ${JSON.stringify(state)}`);
    // Back to the Terminal: still this account's. (The press for the wallet took the tab through the sign-in page
    // and back, so the terminal's page is loaded anew when it is shown again; what it must not do is start as
    // anybody else, or say that the session is over.)
    await tab.click('#dock [data-open="cli"]');
    let after = "";
    for (const until = Date.now() + T; !(after.split("\n")[0].includes(B) && /Your apps/.test(after)); ) {
        if (Date.now() > until) throw new Error(`back at the terminal it shows: "${after.replace(/\s+/g, " ").slice(0, 200)}"; the dock: ${JSON.stringify(await dockState(tab).catch(() => null))}`);
        await tab.waitForTimeout(150);
        after = await screen();
    }
    check(!/session is over/.test(after) && !(await tab.locator("#note:not([hidden])").isVisible()), `back at the terminal: ${after.replace(/\s+/g, " ").slice(0, 200)}`);
    const said = q.log.filter((l) => /do not agree on who is signed in/.test(l));
    check(said.length === 0, `the terminal's page said: ${said.join(" | ")}`);
    await tab.screenshot({ path: `${shots}/8-terminal-first.png` }).catch(() => {});
    await q.context.close();
    return `${asked}; the terminal's first line: ${landing.split("\n")[0].trim().replace(/\s+/g, " ").slice(0, 60)}; ${wallet}`;
}, false);

await done();
