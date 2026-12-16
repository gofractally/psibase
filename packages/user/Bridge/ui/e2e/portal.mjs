// THE TOKEN BRIDGE'S FRONT PAGE AND THE RELAY APP'S PAGE (Networks), walked
// in Chromium against two running networks (gofractally/psibase#2449).
//
//   HOST_A=<a's root host> HOST_B=<b's root host> [SHOTS=<dir>] [PLAYWRIGHT_CORE=<dir with playwright-core>] \
//   PHASE=1 node portal.mjs <port of a> <port of b> [name]
//
// PHASE=1, on two networks that do NOT know each other (live/two-chains.sh
// with REGISTER=0): both pages on a first visit; a new account's address;
// NO RELAY TO THE NETWORK TYPED, by ONE PERSON WITH AN ACCOUNT ON BOTH
// (that network's window says which it is, the question, Create, the
// relay app's own page, Connect here, "Connect this network on … too" in
// that network's window, back to the form, and Send goes on); the cards.
// PHASE=2, after tokens crossed both ways (ui/e2e/bridge.mjs on the pair):
// the Token Bridge's front page as a visitor sees it (who can be sent to,
// the tokens as tiles), the relay app's cards, and every address given out
// before.
//
// THE PAIR: packages/user/Bridge/live/two-chains.sh (REGISTER=0 for PHASE=1), then tools/signup/open-signup.sh on
// each chain (two-chains.sh does not open sign-up). A sign-up ends in the vault's window (every new account
// enters by an invite, gofractally/psibase#2532): the person's page changes once, at their sign-up; their account
// on the other network is made in a tab of its own.
//
// WHERE IT STOPS (2026-12-15), and why the steps are left as they are: R3 at “Keep <network>'s profile here”. With
// the other network's content host on the person's list, the relay app answers “that network's profile cannot be
// had now: it has none, or no address is known for it”, though that network has a profile and its address is
// known: `GET https://ipfs.<other>/ipfs/<id>` answers 200 with the document and WITHOUT letting another origin
// read it (no Access-Control-Allow-Origin), so a browser cannot keep a profile from another network. R3 accepts
// only the words that say so (“could not be reached, or does not let this network read its answer”). R6 fails
// with it (the step ends before “Connect this network on … too”), and in PHASE=2 Q1 (the network's icon in the
// line) and Q2 (the card's description and icon) need the profile that was not kept.
import fs from "node:fs";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";

import { carryOn } from "../../../Supervisor/ui/e2e/signup-steps.mjs";

const [portA, portB] = [process.argv[2], process.argv[3]];
const need = (name) => process.env[name] ?? (console.error(`set ${name}`), process.exit(2));
const rootA = `${need("HOST_A")}:${portA}`;
const rootB = `${need("HOST_B")}:${portB}`;
const PHASE = process.env.PHASE ?? "1";
const rand = () => Array.from({ length: 6 }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
const NAME = process.argv[4] ?? `por${rand()}`;
const shots = process.env.SHOTS ?? "/tmp/bridge/portal-shots";
fs.mkdirSync(shots, { recursive: true });
const pwHome = process.env.PLAYWRIGHT_CORE ?? path.join(os.homedir(), "psibase-page-load/tools/page-load");
const { chromium } = createRequire(path.join(pwHome, "package.json"))("playwright-core");
const exe = process.env.CHROME ?? path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
const browser = await chromium.launch({ executablePath: exe, headless: true });
const APP = `https://bridge.${rootA}`;
const RELAY = `https://relay.${rootA}`;
const T = 30000;

const AUTHENTICATOR = { protocol: "ctap2", ctap2Version: "ctap2_1", transport: "internal", hasResidentKey: true, hasUserVerification: true, isUserVerified: true, hasPrf: true, hasLargeBlob: true, automaticPresenceSimulation: true };
const problems = [];
// (The person at the keyboard: a browser of their own. `another()` is the next person, in a browser of theirs.)
let context = await browser.newContext({ viewport: { width: 1280, height: 1000 }, colorScheme: "dark" });
await context.grantPermissions(["clipboard-read", "clipboard-write"]).catch(() => {});
let page = await context.newPage();
const watch = (tab, who) => {
    tab.on("console", (m) => m.type() === "error" && problems.push(`[${who}] console.error ${m.text().slice(0, 300)}${m.location()?.url ? ` @ ${m.location().url.slice(0, 160)}` : ""}`));
    tab.on("pageerror", (e) => problems.push(`[${who}] pageerror ${e.message.slice(0, 300)}`));
};
watch(page, "page");
let cdp = await context.newCDPSession(page);
await cdp.send("WebAuthn.enable");
let { authenticatorId } = await cdp.send("WebAuthn.addVirtualAuthenticator", { options: AUTHENTICATOR });
const another = async (who) => {
    context = await browser.newContext({ viewport: { width: 1280, height: 1000 }, colorScheme: "dark" });
    page = await context.newPage();
    watch(page, who);
    cdp = await context.newCDPSession(page);
    await cdp.send("WebAuthn.enable");
    ({ authenticatorId } = await cdp.send("WebAuthn.addVirtualAuthenticator", { options: AUTHENTICATOR }));
};
/** The window the person's account on the other network was made in (`signUpThere`): its passkey is that window's. */
let there = null;
/**
 * Another tab of the same browser: it has the person's passkeys too (those of the window they are on, and those of
 * the window their account on the other network was made in). The tab's device.
 */
const equip = async (tab) => {
    const session = await context.newCDPSession(tab);
    await session.send("WebAuthn.enable");
    const added = await session.send("WebAuthn.addVirtualAuthenticator", { options: AUTHENTICATOR });
    for (const from of [{ cdp, authenticatorId }, there].filter(Boolean)) {
        const { credentials } = await from.cdp.send("WebAuthn.getCredentials", { authenticatorId: from.authenticatorId }).catch(() => ({ credentials: [] }));
        for (const credential of credentials) await session.send("WebAuthn.addCredential", { authenticatorId: added.authenticatorId, credential }).catch(() => {});
    }
    return { cdp: session, authenticatorId: added.authenticatorId };
};

const flat = async (locator) => (await locator.innerText()).replace(/\s+/g, " ").trim();
const hostOf = (url) => { try { return new URL(url).host; } catch { return ""; } };
let shotNo = 0;
const shot = async (name, tab = page) => {
    const file = `${shots}/${String(++shotNo).padStart(2, "0")}-${name}.png`;
    await tab.screenshot({ path: file, fullPage: true });
    return file;
};
const results = [];
/** ONLY=R5,…: the steps to run, for working on some of them. */
const ONLY = process.env.ONLY ? new Set(process.env.ONLY.split(",")) : null;
const step = async (id, label, fn) => {
    if (ONLY && !ONLY.has(id)) return console.log(`NOT RUN ${id}`);
    try {
        const out = await fn();
        results.push({ id, ok: true });
        console.log(`PASS ${id} ${label}${out ? " — " + out : ""}`);
    } catch (e) {
        results.push({ id, ok: false });
        console.log(`FAIL ${id} ${label} — ${e.message.split("\n")[0]}`);
        const file = `${shots}/fail-${id}.png`;
        await page.screenshot({ path: file, fullPage: true }).catch(() => {});
        console.log(`     at ${page.url()}  (${file})`);
        console.log("     text: " + (await page.locator("body").innerText().catch(() => "")).replace(/\s+/g, " ").slice(0, 1500));
    }
};
const until = async (what, done, timeout = 90000, tab = page) => {
    const end = Date.now() + timeout;
    for (;;) {
        if (await done().catch(() => false)) return;
        if (Date.now() > end) throw new Error(`${what} (after ${Math.round(timeout / 1000)} s)`);
        for (const frame of tab.frames()) {
            for (const name of [/^Continue as /, /^Trust .* app$/, /^Allow$/]) {
                const button = frame.getByRole("button", { name }).first();
                if (await button.isVisible().catch(() => false)) await button.click().catch(() => {});
            }
        }
        await tab.waitForTimeout(300);
    }
};
const t = (id, within = page) => within.locator(`[data-testid="${id}"]`);
const bridgeDrawn = (within = page) => within.locator('main[data-testid="bridge"][data-loaded="true"]').waitFor({ timeout: 60000 });
const relayDrawn = (within = page) => within.locator('[data-testid="networks"][data-loaded="true"]').waitFor({ timeout: 60000 });
// No word of the machinery, and nothing that says anybody must accept anything.
const NOT_SAID = /\b(proof|channel|endorse|endorsed|consensus|chain|proposed|accept|accepted)\b/i;
const plainWords = async (root, within = page) => {
    const text = await flat(within.locator(root));
    const found = NOT_SAID.exec(text);
    if (found) throw new Error(`the page says “${found[0]}”: ${text.slice(Math.max(0, found.index - 60), found.index + 60)}`);
};

/**
 * Signs a new account up from the Token Bridge on `root` (its Sign in), until the page is back with the address:
 * the network's sign-in page, "Create an account" there, the sign-up service, its provider, the invite's own page,
 * where the name is chosen, the vault's window, where the passkey is made, Home, and back to the Token Bridge
 * (Supervisor/ui/e2e/signup-steps.mjs; every new account enters by an invite, gofractally/psibase#2532).
 * THE PERSON GOES ON IN THE VAULT'S WINDOW: `page`, and the device (`cdp`, `authenticatorId`), are that window's
 * from then on.
 */
const signUp = async (root, name) => {
    const who = `${name}@${root}`;
    await t("sign-in").click();
    await page.waitForSelector("#view-welcome:not([hidden])", { timeout: T });
    await page.waitForSelector("#start-providers button", { timeout: 60000 });
    await page.click("#start-providers button >> nth=0");
    const visitor = { context, page, cdp, authenticatorId, log: [], visited: [], hasPrf: true, handle: name };
    await carryOn(visitor, name, { host: `bridge.${root}` });
    if (visitor.page !== page) {
        page = visitor.page;
        cdp = visitor.cdp;
        authenticatorId = visitor.authenticatorId;
        watch(page, who);
    }
    // (On a network that lets a visitor see an app's page, the Token Bridge comes back as a visitor's: its own
    // "Sign in" is pressed, once, and the sign-in page's "Continue as …" is answered by `until`.)
    let pressed = false;
    await until(
        "sign-up did not come back to the Token Bridge with an address",
        async () => {
            if (hostOf(page.url()) !== `bridge.${root}`) return false;
            if (await t("address").isVisible()) return true;
            if (!pressed && (await t("sign-in").first().isVisible())) {
                pressed = true;
                await t("sign-in").first().click();
            }
            return false;
        },
        90000,
    );
};
/**
 * The person's account ON THE OTHER NETWORK, made from its Token Bridge in a tab of its own: a sign-up ends in the
 * vault's window and closes the page it began in, and the person's own page (with the passkey of their account
 * here) is to stay. That window stays open, signed in there (`there`). The address it shows.
 */
const signUpThere = async (root, name) => {
    const here = { page, cdp, authenticatorId };
    page = await context.newPage();
    watch(page, `${name}@${root}`);
    ({ cdp, authenticatorId } = await equip(page));
    try {
        await page.goto(`https://bridge.${root}/`);
        await bridgeDrawn();
        await signUp(root, name);
        there = { page, cdp, authenticatorId };
        return await flat(t("address"));
    } finally {
        ({ page, cdp, authenticatorId } = here);
    }
};
/** The Send form of the Token Bridge in `within`, filled and pressed. */
const TOKEN = process.env.TOKEN ?? "PSI";
const fillAndSend = async (within, to) => {
    await within.locator("#send-to").fill(to);
    // (A token typed where the wallet has not let the bridge list them; else the first of the list.)
    if (await within.locator("#send-token").count()) await within.locator("#send-token").fill(TOKEN);
    else await within.locator('input[name="send-token"]').first().check();
    await within.locator("#send-amount").fill("1");
    await t("send-button", within).click();
};
/**
 * After Send: “Continue” opens the other network's bridge's window (`opened`: how), which says which network it is
 * (answering without an account where nobody is signed in there). Until the Token Bridge in `within` says what follows.
 */
let checkTab = null;
const askOther = async (within, opened, also = async () => false) => {
    await t("check-button", within).waitFor({ timeout: 60000 });
    const tab = await opened(() => t("check-button", within).click());
    if (tab !== checkTab) { watch(tab, "check window"); await equip(tab); checkTab = tab; }
    await until("the other network's window did not answer", async () => {
        if ((await also()) || (await t("no-relay", within).count()) > 0 || (await within.locator('[data-testid="where"][data-stage="named"]').count()) > 0 || (await within.locator('[data-testid="send"] [data-testid="note"][data-bad="true"]').count()) > 0) return true;
        for (const id of ["check-without", "check-answer-it"]) {
            const button = t(id, tab);
            if (await button.isVisible().catch(() => false)) await button.click().catch(() => {});
        }
        return false;
    }, 120000);
    return tab;
};
/** A window opened by a press on a page of its own host: the new tab, or the one the press brought forward. */
const byPress = (was) => async (press) => {
    const [tab] = await Promise.all([context.waitForEvent("page", { timeout: was && !was.isClosed() ? 4000 : 30000 }).catch(() => null), press()]);
    if (!tab && !(was && !was.isClosed())) throw new Error("the press opened no window");
    return tab ?? was;
};
/** A window a framed page asked the dock for: opened from the dock's bar. */
const byDockBar = async (press) => {
    await press();
    const open = page.locator('#bar:not([hidden]) [data-do="outside-open"]');
    await open.waitFor({ timeout: 30000 }).catch(() => { throw new Error("the dock's bar did not ask whether to open the other network's window"); });
    const [tab] = await Promise.all([context.waitForEvent("page", { timeout: 30000 }), open.click()]);
    return tab;
};

/**
 * ON THE RELAY APP'S ADD PAGE in `within` (the address is there already):
 * Look up (`opened`: how that network's window comes up, which answers by
 * itself and is closed), the network found, Connect. What each showed.
 */
const lookUpAndConnect = async (within, there, opened) => {
    await t("add-address", within).waitFor({ timeout: 60000 });
    await until("the address asked for is not filled in", async () => (await t("add-address", within).inputValue()) === there, 30000);
    const tab = await opened(() => t("look-up", within).click());
    watch(tab, "window");
    const windowAt = tab.url();
    await until("the look-up was not answered", async () => (await t("add-found", within).count()) > 0 || (await t("add-bad", within).count()) > 0, 90000);
    if (!(await t("add-found", within).count())) throw new Error(`the look-up ended with: ${await flat(t("add-bad", within))}; the window (${windowAt}): ${(await flat(tab.locator("body")).catch(() => "closed")).slice(0, 300)}`);
    const found = `${await flat(t("found-name", within))} · ${await flat(t("found-address", within))} · ${await flat(t("found-secured", within))}`;
    const closed = tab.isClosed();
    const shotFound = await shot(`add-found-${there.split(".")[0]}`);
    const pushes = [];
    const seen = (request) => request.method() === "POST" && new URL(request.url()).pathname.endsWith("/push_transaction") && pushes.push(request.url());
    context.on("request", seen);
    await t("connect", within).click();
    await until("Connect was not answered", async () => (await t("add-done", within).count()) > 0 || (await t("add-bad", within).count()) > 0, 180000);
    context.off("request", seen);
    if (!(await t("add-done", within).count())) throw new Error(`NOT CONNECTED: the relay app's page says “${await flat(t("add-bad", within))}”; found: ${found}; ${shotFound}; ${await shot("add-refused")}`);
    const done = await flat(t("done-text", within));
    return { done, usable: (await t("add-done", within).getAttribute("data-usable")) === "true", pushes: pushes.length, out: `that network's window: ${windowAt}${closed ? " (answered and was closed)" : " (left open)"}; found: ${found}; ${pushes.length} transaction(s) pushed; “${done}”; ${shotFound}; ${await shot(`add-done-${there.split(".")[0]}`)}` };
};
/**
 * THE PERSON'S LIST OF OUTSIDE HOSTS, as the supervisor's own page keeps it (its console's `outsideHosts.set`): a
 * browser has no screen for it yet, so the walk adds a host there, as the person will once they can. `app`: whose
 * page asks and whose plugin calls (the relay app's, both).
 */
const allowOutside = async (tab, root, user, host) => {
    let frame;
    await until("the page has no host frame of the supervisor", async () => !!(frame = tab.frames().find((f) => f.url().startsWith(`https://supervisor.${root}/host.html`))), 30000);
    await frame.evaluate(([user, host]) => globalThis.outsideHosts.set(user, "relay", "relay", host, true), [user, host]);
};
/** The card of the one network on the relay app's page in `within`, as it reads. */
const cardOf = async (within) => {
    const card = t("network-card", within).first();
    const facts = {};
    for (const name of ["secured", "heard", "connected", "address"]) facts[name] = await t(`fact-${name}`, card).locator("dd").innerText().then((x) => x.replace(/\s+/g, " ").replace(name === "secured" ? / ?i$/ : /$^/, "").trim());
    return { card, picture: (await t("network-picture", card).count()) > 0, name: await flat(t("network-name", card)), description: await t("network-description", card).innerText().catch(() => ""), badge: await flat(t("network-status", card)), usable: (await t("network-status", card).getAttribute("data-usable")) === "true", facts };
};

if (PHASE === "1") {
    // (Sent to the person's own account on the other network: an account that exists there.)
    const RECEIVER = NAME;
    /** The other network's profile was kept here from the browser (false: the host defect that keeps a browser from fetching it). */
    let keptHere = false;
    await step("R1", "THE RELAY APP'S PAGE on a first visit, nobody signed in: “Networks”, a friendly empty state, and one thing to do", async () => {
        await page.goto(`${RELAY}/`);
        await relayDrawn();
        if ((await flat(t("title"))) !== "Networks") throw new Error(`the page opens with: ${await flat(t("title"))}`);
        if (!/^No networks yet/.test(await flat(t("no-networks")))) throw new Error(`the empty state: ${await flat(t("no-networks"))}`);
        if ((await t("connect-first").getAttribute("href")) !== "/add") throw new Error("the empty state does not lead to adding one");
        await plainWords('[data-testid="relay"]');
        return await shot("relay-first-visit");
    });

    await step("R2", `THE TOKEN BRIDGE on a first visit: its title, Sign in; signed up as ${NAME}, the address ${NAME}@${rootA} as a chip with Copy, the Send form right there, no network to send to yet, and no token crossed yet`, async () => {
        await page.goto(`${APP}/`);
        await bridgeDrawn();
        if ((await page.title()) !== "Token Bridge") throw new Error(`the page's title is ${await page.title()}`);
        if (await t("address").count()) throw new Error("an address is shown with nobody signed in");
        const shotOut = await shot("bridge-first-visit");
        await signUp(rootA, NAME);
        await bridgeDrawn();
        const address = await flat(t("address"));
        if (address !== `${NAME}@${rootA}`) throw new Error(`the address shown is ${address}`);
        await t("copy-address").click();
        const copied = await page.evaluate(() => navigator.clipboard.readText()).catch(() => "(the clipboard could not be read)");
        if (copied !== address) throw new Error(`Copy put “${copied}” on the clipboard`);
        if (!(await page.locator("#send-to").isVisible())) throw new Error("the Send form is not on the front page");
        const line = await flat(t("send-to-line"));
        if (!/^No network to send to yet\. Manage networks/.test(line)) throw new Error(`the networks' line: ${line}`);
        if ((await t("manage-networks").getAttribute("href")) !== `${RELAY}/`) throw new Error(`“Manage networks” leads to ${await t("manage-networks").getAttribute("href")}`);
        if (await t("network-card").count()) throw new Error("the Token Bridge shows a network's card: those are the relay app's");
        await plainWords('main[data-testid="bridge"]');
        return `${address}; “${line}”; ${shotOut}; ${await shot("bridge-signed-in")}`;
    });

    await step("R2b", `the same person has an account on the other network too: signed up as ${NAME} on ${rootB}, from its Token Bridge`, async () => {
        const address = await signUpThere(rootB, NAME);
        if (address !== `${NAME}@${rootB}`) throw new Error(`the address there is ${address}`);
        await page.goto(`${APP}/`);
        await bridgeDrawn();
        await until("back on the first network the person is not signed in", async () => (await flat(t("address")).catch(() => "")) === `${NAME}@${rootA}`, 60000);
        return address;
    });

    await step("R3", `NO RELAY TO THE NETWORK TYPED, on the bridge's own host: ${RECEIVER}@${rootB} typed, Send: “No relay exists to this network. Would you like to create one?”; Create goes to the relay app's own page with the address filled in; Look up, Connect (ONE transaction, the relay app's own); “Back to Token Bridge” returns to the form as it was typed`, async () => {
        await fillAndSend(page, `${RECEIVER}@${rootB}`);
        // (Which network an address is, only that address can say: its bridge's window is asked first, as for any send.)
        const check = await askOther(page, byPress(null));
        if (!(await t("no-relay").count())) throw new Error(`after the other network's window answered the page shows: ${(await flat(page.locator("#send"))).slice(0, 400)}`);
        const asked = await flat(t("no-relay"));
        if (asked !== "No relay exists to this network. Would you like to create one? Create") throw new Error(`the question reads: ${asked}`);
        const shotAsked = await shot("no-relay-asked");
        await t("create-relay").click();
        // (The relay app's own host is not signed in yet in this browser: its page asks first, once.)
        let signedIn = false;
        await until("Create did not lead to the relay app's page with the address", async () => {
            if (hostOf(page.url()) !== `relay.${rootA}`) return false;
            if ((await t("add-address").count()) > 0) return true;
            if (!signedIn && (await t("add-sign-in").isVisible().catch(() => false))) { signedIn = true; await t("add-sign-in").click().catch(() => {}); }
            return false;
        }, 150000);
        if (new URL(page.url()).pathname !== "/approve.html" || !new URL(page.url()).searchParams.get("request")) throw new Error(`the relay app's page was reached at ${page.url()}`);
        if (new URL(page.url()).searchParams.has("address") || new URL(page.url()).searchParams.has("back")) throw new Error(`what was asked for is in the address: ${page.url()}`);
        const at = page.url();
        const made = await lookUpAndConnect(page, rootB, byPress(null));
        if (made.pushes !== 1) throw new Error(`connecting pushed ${made.pushes} transactions: ${made.out}`);
        if (!made.usable) throw new Error(`after Connect the page says: ${made.done}`);
        // ITS PROFILE KEPT HERE, in one press. The document is on the other network, and this browser may not ask it:
        // said plainly. (A browser has no screen yet for the list of outside hosts: the walk then adds the host the
        // way the supervisor's own console does, and the same press keeps it.)
        const keepSays = await flat(t("keep-profile"));
        if (!/^Keep .+'s profile here ?Uses a little of your storage\. Then everyone on this network sees its name, description and icon\.$/.test(keepSays)) throw new Error(`the offer to keep its profile reads: ${keepSays}`);
        await t("keep").click();
        await until("Keep was not answered", async () => (await t("kept").count()) > 0 || (await t("keep-bad").count()) > 0, 60000);
        const refusedKeep = (await t("keep-bad").count()) ? await flat(t("keep-bad")) : "(kept at once)";
        if ((await t("keep-bad").count()) && !refusedKeep.includes(`ipfs.${rootB}`)) throw new Error(`Keep was refused with: ${refusedKeep}`);
        if (await t("keep-bad").count()) {
            await allowOutside(page, rootA, NAME, `ipfs.${rootB}`);
            const keeps = [];
            const seenKeep = (request) => request.method() === "POST" && new URL(request.url()).pathname.endsWith("/push_transaction") && keeps.push(request.url());
            context.on("request", seenKeep);
            await t("keep").click();
            await until("with the host allowed, Keep was not done", async () => (await t("kept").count()) > 0 || ((await t("keep-bad").count()) > 0 && (await t("keep").isEnabled())), 90000);
            context.off("request", seenKeep);
            keptHere = (await t("kept").count()) > 0;
            // A HOST DEFECT, reported and not routed around: the other network's content host answers `GET /ipfs/<id>`
            // without letting another origin read it, so a browser cannot fetch a profile from another network at all.
            if (!keptHere && !/could not be reached, or does not let this network read its answer/.test(await flat(t("keep-bad")))) throw new Error(`with ipfs.${rootB} on the person's list, Keep says: ${await flat(t("keep-bad"))}`);
            if (keptHere && keeps.length !== 1) throw new Error(`keeping the profile pushed ${keeps.length} transactions`);
        } else keptHere = true;
        made.out += `; “${keepSays.slice(0, 40)}…”: first “${refusedKeep}”; with ipfs.${rootB} on the person's list of outside hosts: “${keptHere ? await flat(t("kept")) : `NOT KEPT (host defect): ${await flat(t("keep-bad"))}`}”; ${await shot("profile-keep")}`;
        // BOTH SIDES IN ONE VISIT: the person has an account there too. One press here opens that network's window with
        // this network's own word of itself; there, signed in as the same person, ONE press: that network's own Connect.
        const offer = await flat(t("connect-there"));
        if (offer !== "Connect this network on beta-net too" && !/^Connect this network on .+ too$/.test(offer)) throw new Error(`the offer reads: ${offer}`);
        const thereTab = await byPress(null)(() => t("connect-there").click());
        watch(thereTab, "window there");
        await equip(thereTab);
        const pushesThere = [];
        const seenThere = (request) => request.method() === "POST" && new URL(request.url()).pathname.endsWith("/push_transaction") && pushesThere.push(request.url());
        context.on("request", seenThere);
        let signedThere = false, askedThere = "", shotThere = "";
        await until("the other network's window did not connect this network there", async () => {
            if ((await flat(t("done-text")).catch(() => "")).endsWith("both ways.")) return true;
            if (thereTab.isClosed()) return false;
            // (A round of signing in inside that window: what its pages ask is answered there.)
            for (const frame of thereTab.frames()) {
                const go = frame.getByRole("button", { name: /^Continue as / }).first();
                if (await go.isVisible().catch(() => false)) await go.click().catch(() => {});
            }
            const connect = t("offer-connect", thereTab);
            if (await connect.isVisible().catch(() => false)) {
                if (!askedThere) {
                    // (Its profile is kept there with the same press, where that stays ticked; the host it is fetched from, allowed as above.)
                    if (!(await t("offer-keep", thereTab).isChecked())) throw new Error("keeping the profile there is not offered ticked");
                    await allowOutside(thereTab, rootB, NAME, `ipfs.${rootA}`);
                    askedThere = `${await flat(t("offer-what", thereTab))} · ${await flat(t("offer-name", thereTab))} · ${await flat(t("offer-address", thereTab))} · ${await flat(t("offer-secured", thereTab))}`;
                    shotThere = await shot("window-there-asks", thereTab);
                    await connect.click().catch(() => {});
                }
            } else if (!signedThere && (await t("offer-sign-in", thereTab).isVisible().catch(() => false))) {
                signedThere = true;
                await t("offer-sign-in", thereTab).click().catch(() => {});
            }
            return false;
        }, 240000).catch(async (e) => { throw new Error(`${e.message}; the window (${thereTab.isClosed() ? "closed" : thereTab.url()}): ${thereTab.isClosed() ? "" : (await flat(thereTab.locator("body")).catch(() => "")).slice(0, 300)}; this page: ${(await flat(t("add-done")).catch(() => "")).slice(0, 200)}`); });
        context.off("request", seenThere);
        if (pushesThere.length !== (keptHere ? 2 : 1)) throw new Error(`connecting${keptHere ? " and keeping the profile" : ""} there pushed ${pushesThere.length} transactions`);
        if (!askedThere.includes(rootA)) throw new Error(`that network's window showed: ${askedThere}`);
        const both = await flat(t("done-text"));
        if (await t("other-way").count()) throw new Error("after both ways the page still says the other side needs connecting");
        const shotBoth = await shot("both-ways");
        made.out += `; THEN “${offer}”: that network's window${signedThere ? " (Sign in pressed once there)" : ""} showed “${askedThere}”, Connect${keptHere ? " and its profile kept" : " (its profile not kept: the same host defect)"} there = ${pushesThere.length} transaction(s) there; this page: “${both}”; ${shotThere}; ${shotBoth}`;
        const back = await flat(t("go-back"));
        if (back !== "Back to Token Bridge") throw new Error(`the way back reads: ${back}`);
        await t("go-back").click();
        await until(`“${back}” did not return to the Token Bridge; at ${page.url()}`, async () => hostOf(page.url()) === `bridge.${rootA}` && (await page.locator("#send-to").count()) > 0, 90000);
        await bridgeDrawn();
        const kept = [await page.locator("#send-to").inputValue(), await page.locator("#send-amount").inputValue()];
        if (kept[0] !== `${RECEIVER}@${rootB}` || kept[1] !== "1") throw new Error(`back on the Token Bridge the form holds: ${kept.join(" / ")}`);
        // The same presses again: the relay app now answers, and the bridge goes on (or says, in one line, that relay calls it not ready yet).
        await t("send-button").click();
        await askOther(page, byPress(check));
        const then = (await t("no-relay").count()) ? await flat(t("no-relay")) : (await t("where").count()) ? `it goes on: “${(await flat(t("where"))).slice(0, 120)}”` : await flat(page.locator('[data-testid="send"] [data-testid="note"]'));
        if (/Would you like to create one/.test(then)) throw new Error("after the relay was made the bridge still asks whether to create one");
        // BOTH WAYS ARE CONNECTED: that network's own window says it can take the transfer, and the bridge goes on.
        if (!(await page.locator('[data-testid="where"][data-stage="named"]').count())) throw new Error(`after both sides were connected, Send ends with: ${then}`);
        if (made.usable && /not ready/.test(then)) throw new Error(`the relay app said it is connected, and the bridge says: ${then}`);
        return `“${asked}”; ${shotAsked}; the relay app's page: ${at}; ${made.out}; back at ${page.url()} with the form ${kept.join(" / ")}; Send again: ${then}; ${await shot("back-on-bridge")}`;
    });

    await step("R4", "THE NETWORK'S CARD on the relay app's page: its mark, name and description, a coloured badge, and how it is secured, last heard from, connected when and by whom, and its address as tiles; the same on its own page; a visitor signed in nowhere sees the same card", async () => {
        await page.goto(`${RELAY}/`);
        await relayDrawn();
        await until("no card for the network that was connected", async () => (await t("network-card").count()) === 1, 60000);
        await until("the card does not say who connected it", async () => (await cardOf(page)).facts.connected.includes(NAME), 30000).catch(() => {});
        const seen = await cardOf(page);
        if (!seen.facts.connected.includes(`@${NAME}`)) throw new Error(`“Connected” reads: ${seen.facts.connected}`);
        if (seen.facts.address !== rootB) throw new Error(`“Address” reads: ${seen.facts.address}`);
        if (!/block producers/.test(seen.facts.secured)) throw new Error(`“Security” reads: ${seen.facts.secured}`);
        // ITS PROFILE IS KEPT HERE: its description and its icon, read on this network.
        if (keptHere && (!seen.description || !seen.picture)) throw new Error(`the card shows description “${seen.description}” and ${seen.picture ? "its icon" : "NO icon"}`);
        // (Not kept: the proven name, the neutral mark, and what showing its icon takes, on a press.)
        let iconLine = "";
        if (!keptHere) {
            await t("show-icon", seen.card).click();
            iconLine = await flat(t("show-icon-line", seen.card));
            if (!iconLine.includes(`ipfs.${rootB}`)) throw new Error(`“Show this network's icon” says: ${iconLine}`);
        }
        await plainWords('[data-testid="relay"]');
        const shotCard = await shot("relay-card");
        await t("card-details", seen.card).click();
        await page.locator('[data-testid="network-page"][data-loaded="true"]').waitFor({ timeout: T });
        if ((await flat(t("network-name"))) !== seen.name) throw new Error(`its own page is of ${await flat(t("network-name"))}`);
        const shotPage = await shot("relay-network-page");
        const other = await browser.newContext({ viewport: { width: 1280, height: 1000 }, colorScheme: "dark" });
        const tab = await other.newPage();
        watch(tab, "visitor");
        await tab.goto(`${RELAY}/`);
        await relayDrawn(tab);
        await until("the visitor sees no card", async () => (await t("network-card", tab).count()) === 1, 60000, tab);
        const theirs = await cardOf(tab);
        await other.close();
        if (theirs.name !== seen.name || theirs.badge !== seen.badge || theirs.description !== seen.description || theirs.picture !== keptHere) throw new Error(`a visitor's card reads ${theirs.name} · ${theirs.badge} · “${theirs.description}” · ${theirs.picture ? "icon" : "no icon"}`);
        return `“${seen.name}” · “${seen.description}” · badge “${seen.badge}” · ${Object.entries(seen.facts).map(([k, v]) => `${k}: ${v}`).join(" · ")}${iconLine ? `; “Show this network's icon”: “${iconLine}”` : seen.picture ? "; with its icon" : ""}; ${shotCard}; ${shotPage}`;
    });

    // (The same flow INSIDE THE DOCK stops at the dock's rule for a window asked for by a page it put on top: it waits
    // for the owner's word and is not walked here.)
    await step("R6", "ON THE OTHER NETWORK the same person sees this network's card: Connected, by them", async () => {
        await page.goto(`https://relay.${rootB}/`);
        await relayDrawn();
        await until("no card on the other network", async () => (await t("network-card").count()) === 1, 60000);
        await until("the card does not say who connected it", async () => (await cardOf(page)).facts.connected.includes(NAME), 30000).catch(() => {});
        const seen = await cardOf(page);
        if (!seen.usable || !seen.facts.connected.includes(`@${NAME}`)) throw new Error(`the card there reads ${seen.badge} · ${seen.facts.connected}`);
        if (keptHere && (!seen.description || !seen.picture)) throw new Error(`the card there shows description “${seen.description}” and ${seen.picture ? "its icon" : "NO icon"}`);
        return `“${seen.name}” · “${seen.description}” · “${seen.badge}” · ${Object.entries(seen.facts).map(([k, v]) => `${k}: ${v}`).join(" · ")}; ${await shot("relay-card-there")}`;
    });
}

if (PHASE === "2") {
    await step("Q1", "THE TOKEN BRIDGE AS A VISITOR SEES IT, after tokens crossed both ways: who can be sent to as one compact line with “Manage networks”, and each token as a tile: its mark, its name, which network it is from or goes to, and three figures; no network's card", async () => {
        await page.goto(`${APP}/`);
        await bridgeDrawn();
        await until("no network is offered to send to", async () => (await t("send-to-network").count()) > 0, 60000);
        const line = await flat(t("send-to-line"));
        if (!/^You can send to .* Manage networks ›$/.test(line)) throw new Error(`the line reads: ${line}`);
        await until("no token is shown", async () => (await t("token-tile").count()) > 0, 60000);
        const tiles = await t("token-tile").evaluateAll((tiles) => tiles.map((tile) => `${tile.querySelector('[data-testid="tile-name"]').textContent} ${tile.querySelector('[data-testid="tile-where"]').textContent}: ${Array.from(tile.querySelectorAll("dl > div"), (d) => `${d.querySelector("dt").textContent} ${d.querySelector("dd").textContent}`).join(", ")}`));
        if (await t("network-card").count()) throw new Error("the Token Bridge shows a network's card");
        // (Its profile is kept on this network: called by its profile's name, with its icon, for a visitor too.)
        await until("the network in the line has no icon", async () => (await t("send-to-picture").count()) > 0, 30000);
        await plainWords('main[data-testid="bridge"]');
        return `“${line}” (with its icon); ${tiles.join(" | ")}; ${await shot("bridge-visitor")}`;
    });
    await step("Q2", "THE RELAY APP'S PAGE as a visitor sees it: the network's card says Connected, how it is secured and when this network last heard from it", async () => {
        await page.goto(`${RELAY}/`);
        await relayDrawn();
        await until("no card", async () => (await t("network-card").count()) > 0, 60000);
        const seen = await cardOf(page);
        if (!seen.usable || seen.badge !== "Connected") throw new Error(`the badge reads ${seen.badge}`);
        if (seen.facts.heard === "not yet") throw new Error("after transfers both ways the card says this network has not heard from it");
        if (!seen.description || !seen.picture) throw new Error(`a visitor's card shows description “${seen.description}” and ${seen.picture ? "its icon" : "NO icon"}`);
        await plainWords('[data-testid="relay"]');
        return `“${seen.name}” · “${seen.description}” · “${seen.badge}” · ${Object.entries(seen.facts).map(([k, v]) => `${k}: ${v}`).join(" · ")}; ${await shot("relay-visitor")}`;
    });
    await step("Q4", "EVERY ADDRESS GIVEN OUT BEFORE still lands where it did: another app's link on Send with the form filled, /send, the wallet's return, /account and a transfer's link on History, the page about a token, the window another network opens; and an address of the pages that moved to the relay app opens the Token Bridge's front page", async () => {
        const seen = [];
        const at = async (address, check, what) => {
            await page.goto(`${APP}${address}`);
            await until(`${address} did not show ${what}`, check, 60000);
            seen.push(`${address} -> ${what}`);
        };
        const current = (id) => async () => (await t(id).getAttribute("aria-current").catch(() => null)) === "page";
        await at("/?to=someone%40example.org&token=PSI&amount=2", current("nav-send"), "Send");
        await at("/send", current("nav-send"), "Send");
        await at("/", current("nav-send"), "Send (the front page)");
        await at("/history", current("nav-history"), "History");
        await at("/account", current("nav-history"), "History");
        await at("/receive", current("nav-history"), "History");
        await at("/token/1/terms", async () => (await t("about").getAttribute("data-loaded").catch(() => "")) === "true", "the page about a token");
        await at("/check.html", async () => (await t("check-title").count()) > 0, "the window's page");
        await at("/add?network=example.org", current("nav-send"), "the front page");
        await at("/network/anything", current("nav-send"), "the front page");
        return seen.join("; ");
    });
}

console.log("\n== Problems seen on the pages (console errors, page errors) ==");
const counted = new Map();
for (const l of problems) counted.set(l, (counted.get(l) ?? 0) + 1);
if (!counted.size) console.log("none");
for (const [l, n] of counted) console.log(`${n > 1 ? n + "x " : ""}${l}`);
const failed = results.filter((r) => !r.ok);
console.log(`\n${results.length - failed.length} passed, ${failed.length} failed${failed.length ? ": " + failed.map((r) => r.id).join(", ") : ""}; account ${NAME} on ${rootA}; screenshots in ${shots}`);
await browser.close();
process.exit(failed.length ? 1 : 0);
