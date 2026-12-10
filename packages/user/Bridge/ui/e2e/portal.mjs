// THE BRIDGE'S FRONT PAGE, walked in Chromium against two running networks
// (gofractally/psibase#2449): a person's first visit, adding a network from
// the browser, and what the cards show once tokens have crossed.
//
//   HOST_A=<a's root host> HOST_B=<b's root host> [SHOTS=<dir>] [PLAYWRIGHT_CORE=<dir with playwright-core>] \
//   PHASE=1 node portal.mjs <port of a> <port of b> [name]
//
// PHASE=1, on two networks that do NOT know each other (live/two-chains.sh
// with REGISTER=0): the front page signed out and as a new account (the
// empty state, the address), "Add a network" to where a person's part ends
// (Proposed), and the card and the network's page after it.
// PHASE=2, after the two were connected both ways and tokens crossed (the
// other network added there too, each accepted by its block producers,
// then ui/e2e/bridge.mjs on the pair): the cards as a visitor sees them
// (Connected, tokens, transfers), a network's page, the bridge inside the
// dock, and every address given out before the front page existed.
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
const T = 30000;

const AUTHENTICATOR = { protocol: "ctap2", ctap2Version: "ctap2_1", transport: "internal", hasResidentKey: true, hasUserVerification: true, isUserVerified: true, hasPrf: true, hasLargeBlob: true, automaticPresenceSimulation: true };
const problems = [];
const context = await browser.newContext({ viewport: { width: 1280, height: 1000 }, colorScheme: "dark" });
await context.grantPermissions(["clipboard-read", "clipboard-write"]).catch(() => {});
const page = await context.newPage();
const watch = (tab, who) => {
    tab.on("console", (m) => m.type() === "error" && problems.push(`[${who}] console.error ${m.text().slice(0, 300)}${m.location()?.url ? ` @ ${m.location().url.slice(0, 160)}` : ""}`));
    tab.on("pageerror", (e) => problems.push(`[${who}] pageerror ${e.message.slice(0, 300)}`));
};
watch(page, "page");
const cdp = await context.newCDPSession(page);
await cdp.send("WebAuthn.enable");
const { authenticatorId } = await cdp.send("WebAuthn.addVirtualAuthenticator", { options: AUTHENTICATOR });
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
const step = async (id, label, fn) => {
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
const portalDrawn = (within = page) => within.locator('[data-testid="networks"][data-loaded="true"]').waitFor({ timeout: 60000 });
const NO_MACHINERY = /\b(proof|channel|endorse|endorsed|consensus|chain)\b/i;
const plainWords = async (within = page) => {
    const text = await flat(within.locator('[data-testid="portal"]'));
    const found = NO_MACHINERY.exec(text);
    if (found) throw new Error(`the page says “${found[0]}”: ${text.slice(Math.max(0, found.index - 60), found.index + 60)}`);
};

/** Signs a new account up from the front page of the bridge on `root` (its Sign in), until the page is back with the address. */
const signUp = async (root, name) => {
    await t("portal-sign-in").click();
    const visible = (sel) => page.locator(sel).isVisible().catch(() => false);
    const end = Date.now() + 150000;
    let started = false, approved = false, created = false, how = false, named = false, kept = false;
    while (!(hostOf(page.url()) === `bridge.${root}` && (await t("address").isVisible().catch(() => false)))) {
        if (Date.now() > end) throw new Error(`sign-up did not come back to the front page with an address; at ${page.url()}`);
        const host = hostOf(page.url());
        if (!started && (await visible("#start-providers button"))) { await page.click("#start-providers button >> nth=0"); started = true; }
        else if (!approved && (await visible("#login"))) { await page.fill("#login", name); await page.click("#approve"); approved = true; }
        else if (!created && (await visible("#acct-create:not([disabled])"))) { await page.click("#acct-create"); created = true; }
        else if (!how && host.startsWith("x-signup.") && (await visible("#providers button"))) { await page.click("#providers button >> nth=0"); how = true; }
        else if (!named && host.startsWith("x-signup.") && (await visible("#form:not([hidden]) #create"))) {
            if ((await page.inputValue("#name")) !== name) await page.fill("#name", name);
            await page.waitForSelector("#create:not([disabled])", { timeout: T });
            await page.click("#create");
            named = true;
        } else if (!kept && (await visible("#fb-keep:not([hidden]) #fb-kept"))) { await page.click("#fb-kept"); kept = true; }
        else if (named || approved) {
            for (const frame of page.frames()) {
                const go = frame.getByRole("button", { name: /^Continue as / }).first();
                if (await go.isVisible().catch(() => false)) await go.click().catch(() => {});
            }
        }
        await page.waitForTimeout(250);
    }
};
/** From the Add page of the bridge on `here`: `there` typed, looked up in its window, and connected. What each step showed. */
const addNetwork = async (here, there, prefilled) => {
    await t("add-domain").waitFor({ timeout: T });
    if (prefilled) {
        if ((await t("add-domain").inputValue()) !== there) throw new Error(`the address is not filled in: “${await t("add-domain").inputValue()}”`);
    } else await t("add-domain").fill(there);
    const [tab] = await Promise.all([context.waitForEvent("page", { timeout: 30000 }), t("look-up").click()]).catch(() => { throw new Error("“Look it up” opened no window"); });
    watch(tab, "window");
    await equip(tab);
    await tab.waitForURL(`https://bridge.${there}/check.html`, { timeout: 30000 });
    await until("the second step did not come up", async () => (await t("add-step-2").count()) > 0 || ((await t("add-said").getAttribute("data-bad").catch(() => "")) === "true"), 90000);
    if (!(await t("add-step-2").count())) throw new Error(`the look-up ended with: ${await flat(t("add-said"))}; the window: ${(await flat(tab.locator("body")).catch(() => "")).slice(0, 300)}`);
    const windowSays = await flat(tab.locator("body"));
    const shotWindow = await shot(`add-window-${here.split(".")[0]}`, tab);
    if ((await flat(t("found-domain"))) !== there) throw new Error(`the second step names ${await flat(t("found-domain"))}`);
    const facts = (await t("found-facts").locator("li").allInnerTexts()).map((f) => f.trim());
    const checks = await t("found-checks").locator("li").allInnerTexts();
    if (checks.length !== 3) throw new Error(`the checks are: ${checks.join(" | ")}`);
    await plainWords();
    const shotStep2 = await shot(`add-step-2-${here.split(".")[0]}`);
    const pushes = [];
    const seen = (request) => request.method() === "POST" && new URL(request.url()).pathname.endsWith("/push_transaction") && pushes.push(request.url());
    context.on("request", seen);
    await t("connect").click();
    await until("Connect was not answered", async () => (await t("add-done").count()) > 0 || ((await t("add-said").getAttribute("data-bad").catch(() => "")) === "true"), 180000);
    context.off("request", seen);
    await tab.close().catch(() => {});
    if (!(await t("add-done").count())) throw new Error(`NOT CONNECTED: the page says “${await flat(t("add-said"))}”; the window said: “${windowSays.slice(0, 160)}”; step 2: ${facts.join(" | ")}; ${shotWindow}; ${shotStep2}; ${await shot("add-refused")}`);
    const finish = await t("finish-there").getAttribute("href");
    return { text: await flat(t("connected-text")), finish, pushes: pushes.length, out: `the window said: “${windowSays.slice(0, 160)}”; step 2: ${facts.join(" | ")}; ${pushes.length} transaction(s) pushed; “${await flat(t("connected-text"))}”; the way on: ${finish}; ${shotWindow}; ${shotStep2}; ${await shot(`add-done-${here.split(".")[0]}`)}` };
};

if (PHASE === "1") {
    await step("P1", "A FIRST VISIT, nobody signed in, no network connected: the welcome, one Sign in, “Connected networks (0)”, and the way to connect the first one", async () => {
        await page.goto(`${APP}/`);
        await portalDrawn();
        if ((await flat(t("welcome"))) !== "Welcome to Psibase Bridge") throw new Error(`the page opens with: ${await flat(t("welcome"))}`);
        if ((await flat(t("welcome-line"))) !== "Send and receive tokens between this network and other psibase networks.") throw new Error(`under it: ${await flat(t("welcome-line"))}`);
        if ((await flat(t("networks-title"))) !== "Connected networks (0)") throw new Error(`the networks' title: ${await flat(t("networks-title"))}`);
        if ((await flat(t("no-networks"))) !== "No networks are connected yet. Connect the first one.") throw new Error(`the empty state: ${await flat(t("no-networks"))}`);
        if (!(await t("portal-sign-in").isVisible())) throw new Error("no Sign in is offered to a visitor");
        if (await t("address").count()) throw new Error("an address is shown with nobody signed in");
        await plainWords();
        return await shot("first-visit");
    });

    await step("P2", `sign up as ${NAME} from the front page: back on it, the person's address is ${NAME}@${rootA}, and Copy copies it`, async () => {
        await signUp(rootA, NAME);
        const address = await flat(t("address"));
        if (address !== `${NAME}@${rootA}`) throw new Error(`the address shown is ${address}`);
        await t("copy-address").click();
        const copied = await page.evaluate(() => navigator.clipboard.readText()).catch(() => "(the clipboard could not be read)");
        if (copied !== address) throw new Error(`Copy put “${copied}” on the clipboard`);
        if (new URL(page.url()).pathname !== "/") throw new Error(`after signing in the page is at ${page.url()}`);
        return `${address}; ${await shot("signed-in")}`;
    });

    let finish = "";
    await step("P3", `ADD A NETWORK from the browser: “Add a network”, ${rootB} typed, “Look it up” opens that network's bridge's window, which says which network it is; the second step shows the address, how it is secured and what to check; “Connect” is ONE transaction, whose actions the relay app's plugin added itself`, async () => {
        await t("add-network").click();
        if (new URL(page.url()).pathname !== "/add") await page.waitForURL(/\/add$/, { timeout: T });
        const done = await addNetwork(rootA, rootB, false);
        finish = done.finish;
        if (done.pushes !== 1) throw new Error(`connecting pushed ${done.pushes} transactions: ${done.out}`);
        if (finish !== `https://bridge.${rootB}/add?network=${encodeURIComponent(rootA)}`) throw new Error(`“Finish on …” leads to ${finish}`);
        return done.out;
    });

    await step("P4", "back on the front page the network has a card: Proposed, waiting for this network's block producers, with no Send; its own page says what happens next", async () => {
        await page.goto(`${APP}/`);
        await portalDrawn();
        const cards = t("network-card");
        await until("no card for the network that was added", async () => (await cards.count()) === 1, 60000);
        const card = cards.first();
        const [name, status] = [await flat(t("network-name", card)), await flat(t("network-status", card))];
        if ((await t("network-status", card).getAttribute("data-status")) !== "proposed") throw new Error(`the card's status: ${status}`);
        if (await t("card-send", card).count()) throw new Error("a proposed network's card offers Send");
        if ((await flat(t("networks-title"))) !== "Connected networks (1)") throw new Error(`the title: ${await flat(t("networks-title"))}`);
        await plainWords();
        const shotCard = await shot("card-proposed");
        await t("card-details", card).click();
        await page.locator('[data-testid="network-page"][data-loaded="true"]').waitFor({ timeout: T });
        const next = await flat(t("what-next"));
        return `the card: “${name}” · “${status}”; its page: “${next.slice(0, 160)}”; ${shotCard}; ${await shot("network-proposed")}`;
    });

    await step("P5", "ANOTHER VISITOR, in a browser of their own and signed in nowhere, sees the same card: Proposed", async () => {
        const other = await browser.newContext({ viewport: { width: 1280, height: 1000 }, colorScheme: "dark" });
        const tab = await other.newPage();
        watch(tab, "visitor");
        await tab.goto(`${APP}/`);
        await portalDrawn(tab);
        const cards = t("network-card", tab);
        await until("the visitor sees no card", async () => (await cards.count()) === 1, 60000, tab);
        const status = await t("network-status", cards.first()).getAttribute("data-status");
        if (status !== "proposed") throw new Error(`the visitor's card says: ${await flat(t("network-status", cards.first()))}`);
        const out = `“${await flat(t("network-name", cards.first()))}” · “${await flat(t("network-status", cards.first()))}”; ${await shot("card-proposed-visitor", tab)}`;
        await other.close();
        return out;
    });

    const NAME_B = `pob${rand()}`;
    await step("P6", `“Finish on ${rootB}”: its own Add page with this network's address filled in; signed up there as ${NAME_B}, looked up and connected there the same way: Proposed on that network too`, async () => {
        if (!finish) throw new Error("the step before gave no way on");
        await page.goto(`https://bridge.${rootB}/`);
        await portalDrawn();
        await signUp(rootB, NAME_B);
        await page.goto(finish);
        const done = await addNetwork(rootB, rootA, true);
        if (done.pushes !== 1) throw new Error(`connecting there pushed ${done.pushes} transactions: ${done.out}`);
        await page.goto(`https://bridge.${rootB}/`);
        await portalDrawn();
        await until("no card on the other network", async () => (await t("network-card").count()) === 1, 60000);
        const status = await t("network-status", t("network-card").first()).getAttribute("data-status");
        if (status !== "proposed") throw new Error(`the card there says: ${await flat(t("network-status"))}`);
        return `${done.out}; its card there: “${await flat(t("network-name"))}” · “${await flat(t("network-status"))}”; ${await shot("card-proposed-there")}`;
    });
}

if (PHASE === "2") {
    await step("Q1", "AS A VISITOR, after tokens crossed both ways: the card is Connected, secured by its block producers, with each token and the transfers; Send is offered where this device knows the address", async () => {
        await page.goto(`${APP}/`);
        await portalDrawn();
        const card = t("network-card").first();
        await card.waitFor({ timeout: T });
        const status = await t("network-status", card).getAttribute("data-status");
        if (status !== "connected") throw new Error(`the card's status is ${status}: ${await flat(t("network-status", card))}`);
        const tokens = await t("network-token", card).allInnerTexts();
        const transfers = await flat(t("network-transfers", card));
        if (!tokens.length || !/^\d+ transfers? sent there · \d+ received$/.test(transfers)) throw new Error(`the card shows tokens ${tokens.join(" | ") || "none"} and “${transfers}”`);
        if (await page.locator('[data-testid="portal"] img').count()) throw new Error("the front page shows a picture: nothing confirms one");
        await plainWords();
        return `“${await flat(t("network-name", card))}” · “${await flat(t("network-status", card))}”; ${tokens.map((x) => x.trim()).join(" | ")}; “${transfers}”; ${await shot("card-connected")}`;
    });
    await step("Q2", "the network's own page: every token with which way it went, who issues it there, what stands behind it now, what moved and how many transfers", async () => {
        await t("card-details").first().click();
        await page.locator('[data-testid="network-page"][data-loaded="true"]').waitFor({ timeout: T });
        const rows = await t("token-row").evaluateAll((rows) => rows.map((row) => Array.from(row.children, (cell) => cell.textContent.replace(/\s+/g, " ").trim()).join(" ; ")));
        if (!rows.length) throw new Error("the network's page lists no token");
        await plainWords();
        return `${rows.join(" || ")}; facts: ${(await flat(t("network-facts"))).slice(0, 240)}; ${await shot("network-connected")}`;
    });
    // (The bridge inside the dock needs somebody signed in at the home page: ui/e2e/bridge.mjs walks it there, steps D1 to D4:
    // the Bridge opens on this front page in its frame, and Send is one press from it.)
    await step("Q4", "EVERY ADDRESS GIVEN OUT BEFORE still lands where it did: another app's link on Send, the wallet's return, /account and a transfer's link on History, the page about a token, and the window another network opens", async () => {
        const seen = [];
        const at = async (address, check, what) => {
            await page.goto(`${APP}${address}`);
            await until(`${address} did not show ${what}`, check, 60000);
            seen.push(`${address} -> ${what}`);
        };
        const current = (id) => async () => (await t(id).getAttribute("aria-current").catch(() => null)) === "page";
        await at("/?to=someone%40example.org&token=PSI&amount=2", current("nav-send"), "Send");
        await at("/send", current("nav-send"), "Send");
        await at("/history", current("nav-history"), "History");
        await at("/account", current("nav-history"), "History");
        await at("/receive", current("nav-history"), "History");
        await at("/token/1/terms", async () => (await t("about").getAttribute("data-loaded").catch(() => "")) === "true", "the page about a token");
        await at("/check.html", async () => (await t("check-title").count()) > 0, "the window's page");
        await at("/", async () => (await t("welcome").count()) > 0, "the front page");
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
