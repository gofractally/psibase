// THE TOKEN BRIDGE'S FRONT PAGE AND THE RELAY APP'S PAGE (Networks), walked
// in Chromium against two running networks (gofractally/psibase#2449).
//
//   HOST_A=<a's root host> HOST_B=<b's root host> [SHOTS=<dir>] [PLAYWRIGHT_CORE=<dir with playwright-core>] \
//   PHASE=1 node portal.mjs <port of a> <port of b> [name]
//
// PHASE=1, on two networks that do NOT know each other (live/two-chains.sh
// with REGISTER=0): both pages on a first visit; a new account's address;
// NO RELAY TO THE NETWORK TYPED, on the bridge's own host (that network's
// window says which it is, the question, Create, the relay app's own page,
// Connect, back to the form) and then
// the same from the other network INSIDE THE DOCK; the network's card.
// PHASE=2, after tokens crossed both ways (ui/e2e/bridge.mjs on the pair):
// the Token Bridge's front page as a visitor sees it (who can be sent to,
// the tokens as tiles), the relay app's cards, and every address given out
// before.
import fs from "node:fs";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";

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
/** Another tab of the same browser: it has the person's passkeys too. */
const equip = async (tab) => {
    const session = await context.newCDPSession(tab);
    await session.send("WebAuthn.enable");
    const added = await session.send("WebAuthn.addVirtualAuthenticator", { options: AUTHENTICATOR });
    const { credentials } = await cdp.send("WebAuthn.getCredentials", { authenticatorId });
    for (const credential of credentials) await session.send("WebAuthn.addCredential", { authenticatorId: added.authenticatorId, credential }).catch(() => {});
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

/** Signs a new account up from the Token Bridge on `root` (its Sign in), until the page is back with the address. */
const signUp = async (root, name) => {
    await t("sign-in").click();
    const visible = (sel) => page.locator(sel).isVisible().catch(() => false);
    const end = Date.now() + 200000;
    let started = false, approved = false, created = false, how = false, named = false, kept = false, pressedCreate = 0, namedAt = 0;
    while (!(hostOf(page.url()) === `bridge.${root}` && (await t("address").isVisible().catch(() => false)))) {
        if (Date.now() > end) throw new Error(`sign-up did not come back to the Token Bridge with an address; at ${page.url()}`);
        const host = hostOf(page.url());
        if (!started && (await visible("#start-providers button"))) { await page.click("#start-providers button >> nth=0"); started = true; }
        else if (!approved && (await visible("#login"))) { await page.fill("#login", name); await page.click("#approve"); approved = true; }
        else if (!created && (await visible("#acct-create:not([disabled])"))) { await page.click("#acct-create"); created = true; }
        else if (!how && host.startsWith("x-signup.") && (await visible("#providers button"))) { await page.click("#providers button >> nth=0"); how = true; }
        else if ((!named || Date.now() - namedAt > 15000) && host.startsWith("x-signup.") && (await visible("#form:not([hidden]) #create"))) {
            // (Again, where the passkey's page sent the person back here.)
            if ((await page.inputValue("#name")) !== name) await page.fill("#name", name);
            await page.waitForSelector("#create:not([disabled])", { timeout: T });
            await page.click("#create");
            named = true;
            namedAt = Date.now();
        } else if (!kept && (await visible("#fb-keep:not([hidden]) #fb-kept"))) { await page.click("#fb-kept"); kept = true; }
        else if (host.startsWith("vault.") && Date.now() - pressedCreate > 6000 && (await page.getByRole("button", { name: "Create the passkey" }).isVisible().catch(() => false))) {
            // (The vault asks for the passkey by itself; where it waits for a press, it is pressed.)
            pressedCreate = Date.now();
            await page.waitForTimeout(1500);
            await page.getByRole("button", { name: "Create the passkey" }).click().catch(() => {});
        } else if (named || approved) {
            for (const frame of page.frames()) {
                const go = frame.getByRole("button", { name: /^Continue as / }).first();
                if (await go.isVisible().catch(() => false)) await go.click().catch(() => {});
            }
        }
        await page.waitForTimeout(250);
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
    const found = `${await flat(t("found-name", within))} · ${await t("found-description", within).innerText().catch(() => "(no description)")} · ${await flat(t("found-address", within))} · ${await flat(t("found-secured", within))}`;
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
/** The card of the one network on the relay app's page in `within`, as it reads. */
const cardOf = async (within) => {
    const card = t("network-card", within).first();
    const facts = {};
    for (const name of ["secured", "heard", "connected", "address"]) facts[name] = await t(`fact-${name}`, card).locator("dd").innerText().then((x) => x.replace(/\s+/g, " ").replace(/ ?i$/, "").trim());
    return { card, name: await flat(t("network-name", card)), description: await t("network-description", card).innerText().catch(() => ""), badge: await flat(t("network-status", card)), usable: (await t("network-status", card).getAttribute("data-usable")) === "true", facts };
};

if (PHASE === "1") {
    const RECEIVER = "bobdemo12";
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
        // (That network does not know this one yet: its own window says it cannot take the transfer. The next step connects it from there.)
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
        if (theirs.name !== seen.name || theirs.badge !== seen.badge) throw new Error(`a visitor's card reads ${theirs.name} · ${theirs.badge}`);
        return `“${seen.name}” · “${seen.description}” · badge “${seen.badge}” · ${Object.entries(seen.facts).map(([k, v]) => `${k}: ${v}`).join(" · ")}; ${shotCard}; ${shotPage}`;
    });

    const NAME_B = `pob${rand()}`;
    let personB = "";
    await step("R5", `THE SAME FROM THE OTHER NETWORK, INSIDE THE DOCK: signed up there as ${NAME_B}; the Token Bridge opened from the dock; ${NAME}@${rootA} typed, Send: the question; Create: the relay app's page comes up in the dock with the address; Look up is opened from the dock's bar; Connect; back on the Token Bridge's form; the tab never left the dock`, async () => {
        // (Another person, in a browser of their own.)
        await another("dock");
        checkTab = null;
        await page.goto(`https://bridge.${rootB}/`);
        await bridgeDrawn();
        await signUp(rootB, NAME_B);
        personB = NAME_B;
        await page.goto(`https://home.${rootB}/`);
        const went = [];
        page.on("framenavigated", (f) => f === page.mainFrame() && hostOf(f.url()) !== `home.${rootB}` && went.push(f.url()));
        const inDock = async () => hostOf(page.url()) === `home.${rootB}` && (await page.evaluate(() => window.__home?.account).catch(() => null)) === NAME_B;
        let pressed = false;
        const started = Date.now();
        await until(`the dock did not open as ${NAME_B}`, async () => {
            if (await inDock()) return true;
            const signIn = page.locator('#welcome:not([hidden]) [data-do="sign-in"]');
            if (!pressed && Date.now() - started > 8000 && (await signIn.isVisible().catch(() => false))) { pressed = true; await signIn.click().catch(() => {}); }
            return false;
        }, 120000);
        went.length = 0;
        await page.waitForSelector('#dock [data-open="bridge"]', { timeout: 60000 });
        const names = await page.locator("#dock .item .label").allInnerTexts();
        for (const name of ["Token Bridge", "Networks"]) if (!names.includes(name)) throw new Error(`the dock lists ${names.join(", ")}: no ${name}`);
        // (The relay app's page for a request is its /approve.html, which the dock puts on top; any other app's page here is its own.)
        const frameOf = (app) => page.frames().find((f) => f.parentFrame() === page.mainFrame() && hostOf(f.url()) === `${app}.${rootB}` && (app === "relay" || new URL(f.url()).pathname !== "/approve.html"));
        const connectNote = async () => {
            const connect = page.locator('#note:not([hidden]) [data-do="connect"]');
            if (hostOf(page.url()) === `home.${rootB}` && (await connect.isVisible().catch(() => false))) await connect.click().catch(() => {});
        };
        await page.click('#dock [data-open="bridge"]');
        await until("the Token Bridge did not come up in the dock", async () => {
            const f = frameOf("bridge");
            if (f && (await f.locator("#send-to").isVisible().catch(() => false))) return true;
            await connectNote();
            return false;
        }, 120000);
        const bridge = () => frameOf("bridge");
        await fillAndSend(bridge(), `${NAME}@${rootA}`);
        const relayUp = async () => { const f = frameOf("relay"); return !!f && (await t("add-address", f).isVisible().catch(() => false)); };
        await askOther(bridge(), byDockBar, relayUp);
        // The question in the Token Bridge; or the relay app's page already on top (the dock shows it when relay asks for it).
        let asked = "(the relay app's page came up by itself)";
        if (await relayUp()) {
            // THE DOCK PUT THE RELAY APP'S PAGE ON TOP ITSELF, saying who asked; the page says why.
            const bar = await flat(page.locator("#ask > header")).catch(() => "");
            if (!/Token Bridge asked for this/.test(bar)) throw new Error(`over the relay app's page the dock says: ${bar}`);
            asked = `the dock: “${bar.replace(/ ?Not now$/, "")}”; the relay app's page: “${await flat(t("asked-by", frameOf("relay")))}”`;
        } else {
            if (!(await t("no-relay", bridge()).count())) throw new Error(`after the other network's window answered the Token Bridge shows: ${(await flat(bridge().locator("#send"))).slice(0, 400)}`);
            asked = await flat(t("no-relay", bridge()));
            await page.screenshot({ path: `${shots}/${String(++shotNo).padStart(2, "0")}-dock-no-relay-asked.png` });
            await t("create-relay", bridge()).click();
            await until("Create did not bring the relay app's page up in the dock", async () => { await connectNote(); return relayUp(); }, 120000);
        }
        const shotRelay = await shot("dock-relay-add");
        const made = await lookUpAndConnect(frameOf("relay"), rootA, byDockBar);
        if (made.pushes !== 1) throw new Error(`connecting pushed ${made.pushes} transactions: ${made.out}`);
        await t("go-back", frameOf("relay")).click();
        await until("the Token Bridge did not come back to the front of the dock with its form", async () => {
            const f = bridge();
            return !!f && !(await relayUp()) && (await page.locator("#ask:not([hidden])").count()) === 0 && (await f.locator("#send-to").isVisible().catch(() => false)) && (await f.locator("#send-to").inputValue()) === `${NAME}@${rootA}` && new URL(page.url()).pathname.startsWith("/@bridge");
        }, 90000);
        // The bridge's own call was waiting: it goes on by itself, to the network it names and one more press.
        await until("after the relay was made the Token Bridge did not go on", async () => (await bridge().locator('[data-testid="where"][data-stage="named"]').count()) > 0 || (await bridge().locator('[data-testid="send"] [data-testid="note"]').count()) > 0 || (await t("no-relay", bridge()).count()) > 0, 60000);
        const then = (await bridge().locator('[data-testid="where"]').count()) ? `it goes on: “${(await flat(bridge().locator('[data-testid="where"]'))).slice(0, 140)}”` : (await t("no-relay", bridge()).count()) ? await flat(t("no-relay", bridge())) : await flat(bridge().locator('[data-testid="send"] [data-testid="note"]'));
        if (/Would you like to create one/.test(then)) throw new Error("after the relay was made the bridge asks whether to create one");
        if (went.length) throw new Error(`the tab left the dock: ${went.join(", ")}`);
        return `the dock lists ${names.join(", ")}; the Token Bridge asked: “${asked}”; ${shotRelay}; ${made.out}; back on the Token Bridge at ${new URL(page.url()).pathname}: ${then}; the tab stayed in the dock; ${await shot("dock-back-on-bridge")}`;
    });

    await step("R6", `THE OTHER DIRECTION, on the relay app's own host of the other network (where the “Open …” link after Connect leads): relay.${rootB}/add with this network's address filled in; Sign in first; Look up, Connect: Connected there too`, async () => {
        if (!personB) {
            // (Run by itself: a person of that network, signed up there.)
            await another("other network");
            await page.goto(`https://bridge.${rootB}/`);
            await bridgeDrawn();
            await signUp(rootB, NAME_B);
            personB = NAME_B;
        }
        await page.goto(`https://relay.${rootB}/add?address=${encodeURIComponent(rootA)}`);
        let signedIn = false;
        await until("the relay app's Add page did not come up with the address", async () => {
            if (hostOf(page.url()) !== `relay.${rootB}`) return false;
            if ((await t("add-address").count()) > 0) return true;
            if (!signedIn && (await t("add-sign-in").isVisible().catch(() => false))) { signedIn = true; await t("add-sign-in").click().catch(() => {}); }
            return false;
        }, 150000);
        const made = await lookUpAndConnect(page, rootA, byPress(null));
        if (made.pushes !== 1) throw new Error(`connecting pushed ${made.pushes} transactions: ${made.out}`);
        if (!made.usable) throw new Error(`after Connect the page says: ${made.done}`);
        if (await t("go-back").count()) throw new Error("a way back to another app is offered though no app asked");
        const other = await flat(t("other-way"));
        return `${signedIn ? "Sign in pressed once on the relay app's own host; " : ""}${made.out}; and: “${other}”`;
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
        await plainWords('main[data-testid="bridge"]');
        return `“${line}”; ${tiles.join(" | ")}; ${await shot("bridge-visitor")}`;
    });
    await step("Q2", "THE RELAY APP'S PAGE as a visitor sees it: the network's card says Connected, how it is secured and when this network last heard from it", async () => {
        await page.goto(`${RELAY}/`);
        await relayDrawn();
        await until("no card", async () => (await t("network-card").count()) > 0, 60000);
        const seen = await cardOf(page);
        if (!seen.usable || seen.badge !== "Connected") throw new Error(`the badge reads ${seen.badge}`);
        if (seen.facts.heard === "not yet") throw new Error("after transfers both ways the card says this network has not heard from it");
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
