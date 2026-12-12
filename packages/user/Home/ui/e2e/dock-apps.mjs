// EVERY APP, OPENED THROUGH THE DOCK AS A PERSON OPENS IT (gofractally/psibase#2514: "several apps don't work in
// the iframe model, btcwallet is one, escrow is one"). One new account signs up at Home; then, for each app, it is
// opened FROM THE DOCK'S OWN PAGE (its row under "Your apps", or its row in the App Store part of the landing page:
// Add, then Open) and the test asserts on what the page SHOWS inside the dock's frame:
//
//   listed    the dock's landing page has a row for the app (an app the store does not list has none);
//   opens     the dock made a frame of the app's own host and the page drew its content in it (not refused by the
//             page's own `frame-ancestors`, not empty, not a sign-in card under a signed-in dock);
//   shows     the app's real first view, by words of its own (APPS below);
//   acts      one real action of the app works in the frame (APPS below; "-" where none is written yet);
//   header    the page draws no bar of its own (DOCK-APPS.md, section 10: "No header");
//   scheme    the page's ground follows the person's appearance, dark and light (section 10);
//   quiet     the browser said nothing of framing, storage or a handler that threw;
//   store     where the page's document came from. A site kept in Files (the `ipfs` service) is answered with a
//             `Psibase-Site-Version` header, the content id of the folder served; the old store (`sites`) sends none.
//             Said for every app; REQUIRED of the apps whose sites were moved to Files (FROM_FILES below), and of
//             their client plugin too (`/client/client-plugin.wasm`, the address the client host loads it from
//             (Supervisor's host/deps.ts), must be a file of the same folder: a light client proves an app's files
//             from the file store's event). The host's own fetch is not seen from here.
//
//   node dock-apps.mjs <port> [app ...]        no names: every app of APPS
//
// Environment:
//   PSIBASE_HOST      the network's host name (default psibase.localhost)
//   PSIBASE_SCHEME    https (default) or http (a chain that listens in plain HTTP on *.localhost)
//   PLAYWRIGHT_CORE   a directory that holds node_modules/playwright-core
//   SHOTS             where screenshots go (default /tmp/dock-apps/shots); LABEL, a prefix for them
//   CHROME            the browser to run (default: Chrome for Testing 1255)
//   NODE_EXTRA_CA_CERTS for https, the developer CA
//
// Prints one line an app (`PASS <app>` or `FAIL <app>: <the first thing wrong>`, then every check), a table, and a
// JSON line last. Exits 1 if any app failed. It changes nothing of the chain but what its own account does.
import fs from "node:fs";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";

const pwHome = process.env.PLAYWRIGHT_CORE ?? path.join(os.homedir(), "agents/psibase-page-load/tools/page-load");
const { chromium } = createRequire(path.join(pwHome, "package.json"))("playwright-core");

const port = process.argv[2];
if (!/^\d+$/.test(port ?? "")) {
    console.error("usage: node dock-apps.mjs <port> [app ...]   (there is no default port)");
    process.exit(2);
}
const HOST = process.env.PSIBASE_HOST ?? "psibase.localhost";
const SCHEME = process.env.PSIBASE_SCHEME ?? "https";
const root = `${HOST}:${port}`;
const originOf = (app) => `${SCHEME}://${app}.${root}`;
const shots = process.env.SHOTS ?? "/tmp/dock-apps/shots";
const label = process.env.LABEL ?? "dock";
fs.mkdirSync(shots, { recursive: true });
const exe =
    process.env.CHROME ??
    path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
const rand = () => Array.from({ length: 6 }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const T = 60000;

// ---------------------------------------------------------------------
// THE APPS. `shows`: words of the app's own first view, as the dock's account sees it. `act`: one real action in the
// frame; it gets the frame and the account's name, and throws with what the page showed if it did not work.

const textOf = async (frame) => ((await frame.locator("body").innerText().catch(() => "")) ?? "").replace(/\s+/g, " ").trim();
/** Waits until the frame's text matches, or throws with what it shows instead. */
const until = async (frame, pattern, what, ms = 30000) => {
    const end = Date.now() + ms;
    let text = "";
    while (Date.now() < end) {
        text = await textOf(frame);
        if (pattern.test(text)) return text;
        await sleep(300);
    }
    throw new Error(`${what}; the frame shows: ${JSON.stringify(text.slice(0, 200))}`);
};

const APPS = {
    // The dock's own list on a chain made from head (rust/psibase_client_plugin/apps.txt, in its order).
    tokens: { shows: /Balance|Wallet|Send|Receive/i },
    bridge: {
        shows: /Send|network/i,
        // Its two sections are in the page (the header is gone in the dock): History opens.
        act: async (frame) => {
            await frame.getByRole("link", { name: "History" }).or(frame.getByRole("button", { name: "History" })).first().click({ timeout: 15000 });
            await until(frame, /History|Nothing|sent|No /i, "History did not open");
            return "History opens";
        },
    },
    relay: { shows: /network/i },
    symbol: { shows: /symbol/i },
    ipfs: { shows: /file|folder/i },
    favor: { shows: /favor/i },
    exchange: { shows: /market|trade|exchange/i },
    contacts: { shows: /contact/i },
    profiles: { shows: /profile|name/i },
    forum: { shows: /communit/i },
    invite: { shows: /invite|account/i },
    // (The Terminal draws text screens; it is given a long wait, so that "empty" is not "slow".)
    cli: { shows: /\S/, canvas: true, wait: 60000 },
    vserver: { shows: /fuel|resource/i },
    appstore: { shows: /app/i },
    mining: {
        shows: /mining|mine|hash/i,
        act: async (frame) => {
            await until(frame, /difficulty|reward|block|hash/i, "the miner's figures did not come up");
            // MINING BEHIND ANOTHER APP (gofractally/psibase#2506). The dock keeps the frame of an app that is not in
            // front; the page must not go on hashing there. Start; leave for the dock's own page by the browser's
            // Back (no reload: the frame stays); no background thread of the page may be left; come back, and it
            // mines again; Stop, and none is left. (Only on a chain where mining was started.)
            const threads = () => page.workers().filter((w) => new URL(w.url()).host === `mining.${root}`).length;
            const none = async (when) => {
                const end = Date.now() + 1000;
                while (threads() > 0) {
                    if (Date.now() > end) throw new Error(`${threads()} background thread(s) of the miner still alive 1 s after ${when}`);
                    await sleep(20);
                }
            };
            // (On background threads, which the browser lists: the graphics processor's work cannot be seen from here.)
            await frame.locator("#graphics").waitFor({ state: "attached", timeout: 20000 });
            const graphics = frame.locator("#use-graphics");
            if ((await graphics.count()) && (await graphics.getAttribute("aria-checked")) === "true") await graphics.click();
            const says = async (pattern, what) => {
                const end = Date.now() + 15000;
                let status = "";
                while (!pattern.test((status = (await frame.locator("#status").textContent().catch(() => "")) ?? ""))) {
                    if (Date.now() > end) throw new Error(`${what}; its status line reads ${JSON.stringify(status)}`);
                    await sleep(50);
                }
            };
            await frame.locator("#start").click({ timeout: 15000 });
            const began = await until(frame, /Mining for|has not been started/, "Start neither started mining nor said why");
            if (/has not been started/.test(began)) return "the miner's figures are read (mining is not started on this chain: Start says so)";
            const some = async (when) => {
                const end = Date.now() + 20000;
                while (threads() === 0) {
                    if (Date.now() > end) throw new Error(`no background thread of the miner ${when}; the frame shows: ${JSON.stringify((await textOf(frame)).slice(0, 160))}`);
                    await sleep(100);
                }
            };
            await some("after Start");
            await page.goBack();
            await page.locator("#desktop:not([hidden])").waitFor({ timeout: 15000 });
            if (appFrame("mining") !== frame) throw new Error("going back to the dock's own page took the miner's frame away: the walk meant to leave it behind another view");
            await none("the dock's own page came to the front");
            await says(/Paused/, "behind the dock's own page the miner does not say it is paused");
            await sleep(2000);
            if (threads() > 0) throw new Error(`${threads()} background thread(s) of the miner behind the dock's own page`);
            await page.goForward();
            await says(/Mining for/, "brought back, the page does not say it mines");
            await some("when Mining was brought back to the front");
            await frame.locator("#stop").click({ timeout: 15000 });
            await none("Stop");
            return "the miner's figures are read; Start mines; behind the dock's own page it says it is paused and no thread is left; brought back it mines again; Stop leaves none";
        },
    },
    // gofractally/psibase#2514, the two the owner named.
    escrow: {
        shows: /My deals|You have no open deals/,
        act: async (frame, who) => {
            // The account's own list, read through the plugin as the dock's account...
            await frame.locator('[data-testid="whoami"]').filter({ hasText: who }).waitFor({ timeout: 30000 });
            await frame.locator('[data-testid="no-deals"], [data-testid="deals"]').first().waitFor({ timeout: 30000 });
            // ...and one transaction: the account registers as an agent and is then listed as one.
            await frame.getByRole("link", { name: "Agents" }).click();
            await frame.locator("#description").fill("dock walk");
            await frame.locator('[data-testid="register"]').click();
            await frame.locator('[data-testid="registered"]').waitFor({ timeout: 45000 }).catch(async () => {
                throw new Error(`"Become an agent" did not register the account; the frame shows: ${JSON.stringify((await textOf(frame)).slice(0, 300))}`);
            });
            await frame.locator(`[data-testid="agent"][data-agent="${who}"]`).waitFor({ timeout: 15000 });
            return `registered as an agent, listed as @${who}`;
        },
    },
    btcwallet: {
        // Its main view as the dock's account: the wallet itself (a balance, Receive), or the one step that stands
        // before it for a new account (the vault's keys: set up / unlock), never its signed-out card.
        shows: /Receive|Set up your wallet|Unlock your vault|Total balance/,
        act: async (frame, who) => {
            const text = await textOf(frame);
            if (/Your Bitcoin wallet/.test(text) && /Sign in/.test(text)) throw new Error(`the wallet shows its signed-out card under a signed-in dock: ${JSON.stringify(text.slice(0, 200))}`);
            // The account's state: the wallet's own first address, from the vault's key for this account.
            await frame.getByRole("link", { name: /Receive/ }).or(frame.getByRole("button", { name: /Receive/ })).first().click({ timeout: 30000 });
            const shown = await until(frame, /\b(bc1|tb1|bcrt1)[a-z0-9]{20,}/, "Receive showed no address of the wallet", 60000);
            const address = shown.match(/\b(bc1|tb1|bcrt1)[a-z0-9]{6}/)[0];
            // What only the vault's own page may do (it is never shown in a frame): "Show recovery phrase" in
            // Settings must end at the vault's question, at the top of the tab, by presses a person can make. The
            // wallet's page in the frame cannot go there itself; it must not be left an empty box.
            await frame.getByRole("link", { name: /Settings/ }).first().click({ timeout: 15000 });
            await frame.getByRole("button", { name: /Show recovery phrase/ }).click({ timeout: 30000 });
            const end = Date.now() + 90000;
            const pressed = [];
            for (;;) {
                const host = new URL(page.url()).host;
                const top = (await page.locator("body").innerText().catch(() => "")).replace(/\s+/g, " ");
                if (host === `vault.${root}` && /btcwallet asks to show you the recovery phrase/.test(top)) break;
                if (Date.now() > end) {
                    const inFrame = appFrame("btcwallet");
                    throw new Error(`"Show recovery phrase" pressed in the dock did not lead to the vault's page (pressed after it: ${pressed.join(", ") || "nothing"}); the tab is at ${page.url()}; the wallet's frame ${inFrame ? `shows ${JSON.stringify((await textOf(inFrame)).slice(0, 120))}` : "is gone"}`);
                }
                if (host === `btcwallet.${root}`) {
                    const again = page.getByRole("button", { name: /Show recovery phrase/ });
                    const signIn = page.getByRole("link", { name: /^Sign in$/ }).or(page.getByRole("button", { name: /^Sign in$/ }));
                    if (await visible(again)) {
                        await again.first().click().catch(() => {});
                        pressed.push("Show recovery phrase (the wallet's own address)");
                        await sleep(1500);
                    } else if (await visible(signIn)) {
                        await signIn.first().click().catch(() => {});
                        pressed.push("Sign in (the wallet's own address)");
                        await sleep(1500);
                    }
                } else if (host === `supervisor.${root}`) {
                    const go = page.locator("button.si-btn", { hasText: `Continue as ${who}` });
                    if (await visible(go)) {
                        await go.click().catch(() => {});
                        pressed.push(`Continue as ${who}`);
                        await sleep(1500);
                    }
                }
                await sleep(400);
            }
            // The vault shows the words on its own page (the passkey is this device's), and the way back from it
            // ends IN THE DOCK, at the wallet's Settings: not at the wallet's own address.
            await page.click("#act");
            await page.waitForSelector("#phrase:not([hidden])", { timeout: T });
            const words = await page.locator("#words li").count();
            if (words !== 24) throw new Error(`the vault's page shows ${words} words, not 24`);
            await page.click("#phrase-hide");
            const back = page.locator("#back:visible, a:has-text('Back'):visible, a:has-text('Continue to'):visible").first();
            const until2 = Date.now() + 45000;
            let settings;
            for (;;) {
                const at = new URL(page.url());
                settings = at.host === `home.${root}` ? appFrame("btcwallet") : undefined;
                if (settings && /Show recovery phrase/.test(await textOf(settings))) break;
                if (Date.now() > until2) throw new Error(`after the vault's page the tab did not come back to the wallet in the dock: it is at ${page.url()}, showing ${JSON.stringify((await page.locator("body").innerText().catch(() => "")).replace(/\s+/g, " ").slice(0, 160))}`);
                if (at.host === `vault.${root}` && (await visible(back))) await back.click().catch(() => {});
                await sleep(500);
            }
            if (!page.url().startsWith(`${originOf("home")}/@btcwallet/settings`)) throw new Error(`back in the dock, but at ${page.url()}`);
            return `Receive shows the wallet's address ${address}…; "Show recovery phrase" ends at the vault's own page${pressed.length ? ` (after: ${pressed.join(", ")})` : ""}, which shows 24 words and comes back to the wallet's Settings in the dock`;
        },
    },
    ethbridge: {
        shows: /ETH|Ethereum/i,
        act: async (frame) => {
            await until(frame, /deposit|withdraw|proof/i, "the bridge's own view did not come up");
            return "the bridge's view is read";
        },
    },
};

/** The apps whose site must be served from Files, and those of them whose client plugin is `/client/client-plugin.wasm` there. */
const FROM_FILES = new Set(["bridge", "relay", "mining", "escrow"]);
const PLUGIN_IN_FOLDER = new Set(["bridge", "relay", "mining"]);

// ---------------------------------------------------------------------
// A person: one browser profile, a virtual passkey device, and everything the page and its frames said.

const browser = await chromium.launch({ executablePath: exe, headless: true });
const context = await browser.newContext({ viewport: { width: 1360, height: 950 } });
const page = await context.newPage();
const log = [];
page.on("console", (m) => log.push(`[console.${m.type()}] ${m.text().slice(0, 400)}`));
page.on("pageerror", (e) => log.push(`[pageerror] ${e.message.slice(0, 300)}`));
page.on("response", (r) => {
    if (r.status() >= 400) log.push(`[http ${r.status()}] ${r.request().method()} ${r.url().slice(0, 160)}`);
});
page.on("requestfailed", (r) => log.push(`[failed] ${r.url().slice(0, 160)} ${r.failure()?.errorText}`));
/** For each host, the `Psibase-Site-Version` of the last document it answered a frame with ("" where it sent none). */
const siteVersion = new Map();
page.on("response", (r) => {
    if (r.request().resourceType() === "document" && r.status() === 200) siteVersion.set(new URL(r.url()).host, r.headers()["psibase-site-version"] ?? "");
});
const tops = [];
page.on("framenavigated", (f) => {
    if (f === page.mainFrame()) tops.push(f.url());
});
const cdp = await context.newCDPSession(page);
await cdp.send("WebAuthn.enable");
await cdp.send("WebAuthn.addVirtualAuthenticator", {
    options: { protocol: "ctap2", ctap2Version: "ctap2_1", transport: "internal", hasResidentKey: true, hasUserVerification: true, isUserVerified: true, hasPrf: true, hasLargeBlob: true, automaticPresenceSimulation: true },
});
const visible = (loc) => loc.first().isVisible().catch(() => false);

/** Sign-up through Home with the development provider. Ends at Home, signed in. */
const signUp = async (name) => {
    await page.goto(`${originOf("home")}/`);
    await page.locator('#welcome button[data-do="sign-in"]').click({ timeout: T });
    await page.waitForURL((u) => u.host === `supervisor.${root}`, { timeout: T });
    await sleep(800);
    const end = Date.now() + 150000;
    let started = false, how = false, named = false, kept = false, continued = 0;
    for (;;) {
        if (Date.now() > end) throw new Error(`the sign-up did not end; at ${page.url()}`);
        const host = new URL(page.url()).host;
        if (host === `home.${root}` && named) break;
        const signup = host.startsWith("x-signup.");
        const go = page.locator("button.si-btn", { hasText: `Continue as ${name}` });
        if (host === `supervisor.${root}` && named && continued < 3 && (await visible(go))) {
            await go.click().catch(() => {});
            continued++;
        } else if (!started && !signup && (await visible(page.locator("#view-welcome:not([hidden]) #start-providers button")))) {
            await page.locator("#start-providers button >> nth=0").click();
            started = true;
            await sleep(800);
        } else if (!how && signup && (await visible(page.locator("#providers button")))) {
            await page.locator("#providers button >> nth=0").click();
            how = true;
            await sleep(800);
        } else if (!named && signup && (await visible(page.locator("#form:not([hidden]) #create")))) {
            if ((await page.inputValue("#name")) !== name) await page.fill("#name", name);
            await page.waitForSelector("#create:not([disabled])", { timeout: T });
            await page.locator("#create").click();
            named = true;
            await sleep(1200);
        } else if (!kept && (await visible(page.locator("#fb-keep:not([hidden]) #fb-kept")))) {
            await page.click("#fb-kept");
            kept = true;
        }
        await sleep(300);
    }
    await sleep(1500);
};

/** The frame the dock made for `app` (not an approval page put on top). */
const appFrame = (app) => page.frames().find((f) => f.parentFrame() === page.mainFrame() && f.url().startsWith(`${originOf(app)}/`) && !f.url().includes("/approve.html"));

/**
 * Opens `app` from the dock's landing page, as a person does: its row under "Your apps", or its row in the App
 * Store part (Add, then Open). Returns how; throws if the dock's page has no row for it.
 */
const openFromDock = async (app) => {
    await page.goto(`${originOf("home")}/`);
    await page.locator("#desktop:not([hidden])").waitFor({ timeout: T });
    // (The store's answer fills the page in: wait for its rows, or for the line that says there are none.)
    await page.locator("#tiles [data-open], #store [data-open], #store [data-add], #store-said:not([hidden]), #none:not([hidden])").first().waitFor({ timeout: 30000 }).catch(() => {});
    await sleep(1500);
    const row = page.locator(`#desktop a.app-row[data-open="${app}"]:visible, #desktop a.app-open[data-open="${app}"]:visible`);
    if (await visible(row)) {
        await row.first().click();
        return "its row in the dock";
    }
    const add = page.locator(`#desktop [data-add="${app}"]:visible`);
    if (await visible(add)) {
        await add.first().click();
        const open = page.locator(`#desktop [data-open="${app}"]:visible`).first();
        await open.waitFor({ timeout: 30000 });
        await open.click();
        return "Add in the store's rows, then its row";
    }
    // Not on the front: asked of the search field, which looks in the account's apps and the whole store.
    if (await visible(page.locator("#find"))) {
        await page.fill("#find", app);
        await sleep(1500);
        const found = page.locator(`#desktop [data-open="${app}"]:visible, #desktop [data-add="${app}"]:visible`).first();
        if (await visible(found)) {
            if (await found.getAttribute("data-add")) {
                await found.click();
                const open = page.locator(`#desktop [data-open="${app}"]:not(.store-about):visible`).first();
                await open.waitFor({ timeout: 30000 });
                await open.click();
                return "found by search, Add, then Open";
            }
            await found.click();
            return "found by search";
        }
        const said = (await page.locator("#desktop").innerText().catch(() => "")).replace(/\s+/g, " ").match(/No app matches[^.]*\.?/)?.[0];
        throw new Error(`the dock has no row for it, under "Your apps" or in the App Store${said ? ` (search says: ${said})` : ""}`);
    }
    throw new Error('the dock has no row for it, under "Your apps" or in the App Store');
};

/** The luminance (0 dark .. 1 light) of the ground a page draws. */
const ground = (frame) =>
    frame.evaluate(() => {
        const made = document.createElement("canvas").getContext("2d");
        const lum = (color) => {
            made.clearRect(0, 0, 1, 1);
            made.fillStyle = "#000";
            made.fillStyle = color;
            made.fillRect(0, 0, 1, 1);
            const [r, g, b, a] = made.getImageData(0, 0, 1, 1).data;
            return a === 0 ? null : (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255;
        };
        for (const node of [document.querySelector("#root > *"), document.querySelector("main"), document.body, document.documentElement]) {
            if (!node) continue;
            const l = lum(getComputedStyle(node).backgroundColor);
            if (l !== null) return l;
        }
        return 1;
    });

/** A bar of the page's own across the top of the frame: a visible <header> or banner. (A line of sections in the page is not one.) */
const ownBars = (frame) =>
    frame.evaluate(() =>
        [...document.querySelectorAll("header, [role=banner]")]
            .filter((n) => {
                const r = n.getBoundingClientRect();
                return r.width > 200 && r.height > 20 && r.top < 80 && getComputedStyle(n).visibility !== "hidden";
            })
            .map((n) => (n.innerText ?? "").replace(/\s+/g, " ").trim().slice(0, 60)),
    );

const NOISE = /frame-ancestors|Refused to (frame|display)|X-Frame-Options|a handler threw|SecurityError|QuotaExceeded|storage|\[pageerror\]/i;

// ---------------------------------------------------------------------

const names = process.argv.slice(3).length ? process.argv.slice(3) : Object.keys(APPS);
const who = `dock${rand()}`;
await signUp(who);
console.log(`signed up as ${who} at ${originOf("home")}`);

const table = [];
for (const app of names) {
    const spec = APPS[app] ?? { shows: /\S/ };
    const row = { app, listed: "-", opens: "-", shows: "-", acts: "-", header: "-", scheme: "-", quiet: "-", store: "-", first: "" };
    const fail = (column, why) => {
        row[column] = `NO: ${why}`;
        row.first ||= `${column}: ${why}`;
    };
    log.length = 0;
    const began = Date.now();
    const from = tops.length;
    await page.emulateMedia({ colorScheme: "dark" });
    let frame;
    let text = "";
    try {
        row.listed = `yes (${await openFromDock(app)})`;
    } catch (e) {
        fail("listed", e.message.split("\n")[0]);
    }
    if (row.listed.startsWith("yes")) {
        // The dock's frame of the app's host, with something drawn in it.
        const end = Date.now() + (spec.wait ?? 20000);
        while (Date.now() < end) {
            frame = appFrame(app);
            text = frame ? await textOf(frame) : "";
            // A page that draws on a canvas (the Terminal: xterm) has no text to read. It is drawn if its canvas
            // holds a picture: a blank one of this size is a few kilobytes as PNG, a screen of text many times that.
            if (!text.length && frame && (await frame.locator("canvas").count().catch(() => 0))) {
                const picture = await frame.locator("canvas").last().screenshot({ timeout: 5000 }).catch(() => null);
                if (picture && picture.length > 12000) text = `[drawn on a canvas: ${picture.length} bytes as PNG]`;
            }
            if (text.length) break;
            await sleep(400);
        }
        const away = tops.slice(from).filter((u) => new URL(u).host !== `home.${root}`);
        const refused = log.find((l) => /frame-ancestors|Refused to (frame|display)|X-Frame-Options/i.test(l));
        const note = (await page.locator("#note:not([hidden])").innerText().catch(() => "")).replace(/\s+/g, " ").trim();
        if (away.length) fail("opens", `the tab left the dock for ${away[0]}`);
        else if (refused) fail("opens", `the browser refused the frame: ${refused.slice(0, 220)}`);
        else if (!frame) fail("opens", `the dock made no frame of ${originOf(app)}${note ? `; it says: ${JSON.stringify(note.slice(0, 160))}` : ""}`);
        else if (!text.length) {
            // What the empty frame holds, so that "empty" can be told from "drawn on a canvas" or "still loading".
            const holds = await frame
                .evaluate(() => ({
                    url: location.href,
                    ready: document.readyState,
                    elements: document.querySelectorAll("body *").length,
                    canvases: [...document.querySelectorAll("canvas")].map((c) => `${c.width}x${c.height}`),
                    frames: [...document.querySelectorAll("iframe")].map((f) => f.src.slice(0, 80)),
                    html: document.body?.innerHTML.replace(/\s+/g, " ").slice(0, 200) ?? "",
                }))
                .catch((e) => ({ error: String(e).slice(0, 160) }));
            const heard = log.filter((l) => !/^\[console\.(log|debug|info)\]/.test(l)).slice(0, 4).map((l) => l.slice(0, 200));
            fail("opens", `the frame is empty after ${Math.round((Date.now() - began) / 1000)} s${note ? `; the dock says: ${JSON.stringify(note.slice(0, 160))}` : ""}; it holds ${JSON.stringify(holds)}; the browser said: ${heard.length ? heard.join(" ;; ") : "nothing"}`);
        }
        else row.opens = "yes";
    }
    if (row.opens === "yes") {
        try {
            if (spec.canvas) {
                if (!/^\[drawn on a canvas/.test(text)) throw new Error(`the page was expected to draw on a canvas; it shows: ${JSON.stringify(text.slice(0, 120))}`);
                row.shows = `yes (${text.slice(1, -1)}; what it says is in the screenshot, not read here)`;
            } else {
                await until(frame, spec.shows, `the page does not show its first view (${spec.shows})`, 25000);
                row.shows = "yes";
            }
        } catch (e) {
            fail("shows", e.message);
        }
        if (row.shows === "yes" && spec.act) {
            try {
                row.acts = `yes (${await spec.act(frame, who)})`;
            } catch (e) {
                fail("acts", e.message.split("\n")[0]);
            }
        }
        // (An act may have taken the tab away on purpose: the bar and the ground are read with the app open again.)
        if (new URL(page.url()).host !== `home.${root}` || !appFrame(app)) {
            await page.goto(`${originOf("home")}/@${app}/`).catch(() => {});
            const end = Date.now() + 20000;
            while (Date.now() < end && !((frame = appFrame(app)) && (await textOf(frame)).length)) await sleep(400);
            await sleep(1500);
        }
        frame = appFrame(app) ?? frame;
        const bars = await ownBars(frame).catch(() => []);
        if (bars.length) fail("header", `a bar of its own: ${JSON.stringify(bars[0])}`);
        else row.header = "none";
        const dark = await ground(frame).catch(() => null);
        await page.emulateMedia({ colorScheme: "light" });
        await sleep(800);
        const light = await ground(frame).catch(() => null);
        if (dark === null || light === null) row.scheme = "?";
        else if (dark < 0.4 && light > 0.6) row.scheme = "follows";
        else fail("scheme", `does not follow (ground ${dark.toFixed(2)} in dark, ${light.toFixed(2)} in light)`);
    }
    // Where the page came from.
    const version = siteVersion.get(`${app}.${root}`);
    if (version) row.store = `Files (Psibase-Site-Version ${version})`;
    else if (FROM_FILES.has(app)) fail("store", version === undefined ? "no document of its host was answered" : "its document carries no Psibase-Site-Version: it is not served from Files");
    else row.store = version === undefined ? "-" : "not Files (no Psibase-Site-Version)";
    if (version && PLUGIN_IN_FOLDER.has(app)) {
        const plugin = await context.request.get(`${originOf(app)}/client/client-plugin.wasm`).catch((e) => ({ status: () => 0, headers: () => ({}), failed: String(e) }));
        const from = plugin.headers()["psibase-site-version"];
        if (plugin.status() !== 200) fail("store", `/client/client-plugin.wasm is answered ${plugin.status()}${plugin.failed ? ` (${plugin.failed.slice(0, 120)})` : ""}`);
        else if (from !== version) fail("store", `/client/client-plugin.wasm is not a file of the folder the page came from (Psibase-Site-Version ${from ?? "none"}, the page's ${version})`);
        else row.store += "; its client plugin is a file of the same folder";
    }
    await page.screenshot({ path: `${shots}/${label}-${app}.png` }).catch(() => {});
    const said = [...new Set(log.filter((l) => NOISE.test(l)).map((l) => l.slice(0, 240)))];
    if (said.length) fail("quiet", said[0]);
    else row.quiet = "yes";
    row.said = said.slice(0, 4);
    table.push(row);
    console.log(`${row.first ? "FAIL" : "PASS"} ${app}${row.first ? `: ${row.first}` : ""}   (${Math.round((Date.now() - began) / 1000)} s)`);
    for (const column of ["listed", "opens", "shows", "acts", "header", "scheme", "quiet", "store"]) console.log(`     ${column.padEnd(7)} ${row[column]}`);
}

const failed = table.filter((r) => r.first);
console.log(`\n| app | result | first thing wrong |\n|---|---|---|`);
for (const r of table) console.log(`| ${r.app} | ${r.first ? "FAIL" : "pass"} | ${r.first.replace(/\|/g, "/").slice(0, 260) || "-"} |`);
console.log(`\n${table.length - failed.length} passed, ${failed.length} failed`);
console.log(JSON.stringify(table));
await browser.close();
process.exit(failed.length ? 1 : 0);
