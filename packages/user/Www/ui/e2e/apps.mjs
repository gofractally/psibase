// The landing page's apps section (gofractally/psibase#2438), end to end in
// Chromium with a virtual passkey against a running node booted with
// DevDefault (tools/apps-demo/demo-chain.sh): a visitor sees no apps; someone
// who signs up at www sees a tile for each app of the network; each tile
// opens its app as the same account with no second sign-in (the first time
// an app is opened the network asks "Continue as <account>", one press, no
// name and no passkey; the second time nothing); the app does one small
// thing; and its page leads back to www.
//
//   PSIBASE_HOST=<the network's name> \
//   PLAYWRIGHT_CORE=<dir holding node_modules/playwright-core> \
//   node apps.mjs <port>
//
// APPS=<accounts, comma separated> names the tiles expected, in order
// (default: ipfs,favor,exchange,contacts,profiles; the terminal's tile, `cli`,
// is expected after them and is not opened here). SHOTS=<dir> is where
// pictures go (default /tmp/apps-www/shots). Every step prints "ok" or
// "FAIL"; the first failure ends the run.
import fs from "node:fs";
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";

import { carryOn } from "../../../Supervisor/ui/e2e/signup-steps.mjs";

const pwHome = process.env.PLAYWRIGHT_CORE ?? path.join(os.homedir(), "psibase-page-load/tools/page-load");
const { chromium } = createRequire(path.join(pwHome, "package.json"))("playwright-core");

const port = process.argv[2];
if (!/^\d+$/.test(port ?? "")) {
    console.error("usage: the first argument is the port of the chain under test (there is no default)");
    process.exit(2);
}
const rand = () => Array.from({ length: 6 }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
const A = process.argv[3] ?? `ap${rand()}`;
const root = `${process.env.PSIBASE_HOST ?? "psibase.localhost"}:${port}`;
const WWW = `https://www.${root}`;
const EXPECTED = (process.env.APPS ?? "ipfs,favor,exchange,contacts,profiles").split(",").filter(Boolean);
const NAMES = { ipfs: "Files", favor: "Favor", exchange: "Exchange", contacts: "Contacts", profiles: "Profile", vserver: "Resources", cli: "Terminal" };
// The tiles shown: the apps opened here, then the web terminal (gofractally/psibase#2439), whose tile and page
// packages/user/Cli/ui/e2e/terminal.mjs goes through. TERMINAL=0: a network without the `Cli` package.
// Resources (`vserver`, gofractally/psibase#2445) has a tile too; its page is gone through by
// packages/system/VirtualServer/ui/e2e/page.mjs, not here. RESOURCES=0: a network whose resource service has no page.
const SHOWN = process.env.RESOURCES === "0" ? EXPECTED : [...EXPECTED, "vserver"];
const TILES = process.env.TERMINAL === "0" ? SHOWN : [...SHOWN, "cli"];
const shots = process.env.SHOTS ?? "/tmp/apps-www/shots";
fs.mkdirSync(shots, { recursive: true });
const exe =
    process.env.CHROME ??
    path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
const browser = await chromium.launch({ executablePath: exe, headless: true });
const T = 60000;

const log = [];
const enter = async () => {
    const context = await browser.newContext({ viewport: { width: 1280, height: 900 } });
    const page = await context.newPage();
    page.on("console", (m) => log.push(`[console.${m.type()}] ${m.text().slice(0, 300)}`));
    page.on("pageerror", (e) => log.push(`[pageerror] ${e.message.slice(0, 300)}`));
    page.on("response", (r) => {
        if (r.status() >= 400) log.push(`[http ${r.status()}] ${r.request().method()} ${r.url().slice(0, 150)}`);
    });
    const cdp = await context.newCDPSession(page);
    await cdp.send("WebAuthn.enable");
    const { authenticatorId } = await cdp.send("WebAuthn.addVirtualAuthenticator", {
        options: { protocol: "ctap2", ctap2Version: "ctap2_1", transport: "internal", hasResidentKey: true, hasUserVerification: true, isUserVerified: true, hasPrf: true, hasLargeBlob: true, automaticPresenceSimulation: true },
    });
    return { context, page, device: { cdp, authenticatorId } };
};

let { context, page, device } = await enter();
let passed = 0;
const step = async (label, fn) => {
    log.length = 0;
    try {
        const out = await fn();
        passed++;
        console.log(`ok   ${label}${out ? " — " + out : ""}`);
    } catch (e) {
        const shot = `${shots}/fail.png`;
        await page.screenshot({ path: shot }).catch(() => {});
        console.log(`FAIL ${label} — ${e.message.split("\n")[0]}`);
        console.log(`     at ${page.url()}  (${shot})`);
        const text = await page.locator("body").innerText().catch(() => "");
        console.log("     text: " + text.replace(/\s+/g, " ").slice(0, 600));
        for (const l of log.slice(-25)) console.log("     " + l);
        console.log(`\n${passed} passed, 1 failed`);
        await browser.close();
        process.exit(1);
    }
};
const check = (ok, what) => {
    if (!ok) throw new Error(what);
};
const shot = (name) => page.screenshot({ path: `${shots}/${name}.png` }).catch(() => {});
const hostOf = () => new URL(page.url()).host;
const tiles = () =>
    page.locator("#network-apps a[data-network-app]").evaluateAll((list) =>
        list.map((a) => ({ app: a.dataset.networkApp, name: a.querySelector("h3")?.textContent, about: a.querySelector(".about")?.textContent, href: a.getAttribute("href") })),
    );

// Signing up at the landing page (gofractally/psibase#2532: every new
// account enters by an invite): the sign-in page's provider button, the
// sign-up service's page, the invite's own page where the name is chosen,
// the vault's window where the passkey is made, Home, and back to www
// (Supervisor e2e/signup-steps.mjs). THE VISITOR'S PAGE IS THE VAULT'S
// WINDOW FROM THERE ON: the passkey is that window's.
//
// THE LANDING PAGE'S "Sign in" IS THE SIGN-IN FOR HOME: the sign-up ends in Home. This walk is of www's own
// signed-in view, which is still reached by a visit to www from a browser that is signed in (the account module
// enters www as them: `carryOn` goes there, `host`). THAT VIEW IS DUE TO BE CUT; this walk goes with it.
const signUp = async (name) => {
    await page.goto(`${WWW}/`);
    const link = page.locator("[data-sign-in]").first();
    await page.waitForFunction(() => document.querySelector("[data-sign-in]")?.href.includes("/sign-in.html?"), null, { timeout: T });
    // (The control pressed is in the window as the page loads, nothing scrolled.)
    const box = await link.boundingBox();
    const size = page.viewportSize();
    check(box && (await page.evaluate(() => window.scrollY)) === 0 && box.x >= 0 && box.y >= 0 && box.x + box.width <= size.width && box.y + box.height <= size.height, `the landing page's "Sign in" is at ${JSON.stringify(box)}: not in the window without scrolling`);
    check(new URL(await link.getAttribute("href")).searchParams.get("app") === "home", `the landing page's "Sign in" goes to ${await link.getAttribute("href")}`);
    await link.click();
    await page.waitForSelector("#view-welcome:not([hidden]) #start-providers button", { timeout: T });
    await page.click("#start-providers button >> nth=0");
    // (What the window says and is refused goes to the same log.)
    const visitor = { context, page, ...device, log, visited: [], hasPrf: true, handle: name };
    await carryOn(visitor, name, { host: `www.${root}` });
    page = visitor.page;
    device = { cdp: visitor.cdp, authenticatorId: visitor.authenticatorId };
};

/** At www, signed in, with the tiles drawn. */
const atHome = async () => {
    await page.waitForFunction(() => document.documentElement.dataset.view === "home", null, { timeout: T });
    await page.waitForSelector(`#account-button[data-user="${A}"]`, { timeout: T });
    await page.waitForSelector("#network-apps:not([hidden]) a[data-network-app]", { timeout: T });
};

/**
 * Presses an app's tile and waits for the app's own page. On the way the
 * network's sign-in page may ask ONE thing: "Continue to <app>", with
 * "Continue as <account>" for the account that is signed in (an app is
 * shown an account only at the visitor's word, once for each app). That
 * button is pressed, and it is said that it was. Anything else there (a
 * name to type, a passkey, a provider) is a second sign-in: nothing of it
 * is answered, and the app's page is then never reached.
 */
const open = async (app) => {
    await page.click(`#network-apps a[data-network-app="${app}"]`);
    let asked = false;
    const end = Date.now() + T;
    // (The app's host is passed through once before its page is there: the
    // node's entering page is served at it. The app's own page is the one
    // that shows the account.)
    const there = async () => hostOf() === `${app}.${root}` && (await page.evaluate(APPS[app].shows, A).catch(() => false));
    while (!(await there())) {
        if (Date.now() > end) throw new Error(`the tile did not reach ${app}'s page showing ${A}`);
        const go = page.locator("button.si-btn", { hasText: `Continue as ${A}` });
        if (!asked && hostOf() === `supervisor.${root}` && (await go.isVisible().catch(() => false))) {
            const text = (await page.locator("body").innerText()).replace(/\s+/g, " ");
            check(text.includes(`Continue to ${app}`), `the question is not about ${app}: ${text.slice(0, 120)}`);
            await go.click();
            asked = true;
        }
        await page.waitForTimeout(150);
    }
    return asked;
};

/** Back at www by the app's own link, with the tiles there again. */
const back = async (press) => {
    await press();
    await page.waitForURL((u) => u.host === `www.${root}`, { timeout: T });
    await atHome();
};
/** The shared account menu's "Network home" (Files, Contacts). */
const menuHome = async () => {
    await page.click('button[aria-label="Account menu"]');
    const link = page.locator('[role="menu"] a[data-home-link]');
    await link.waitFor({ state: "visible", timeout: T });
    check((await link.getAttribute("href")) === `${WWW}/`, `the menu's link is ${await link.getAttribute("href")}`);
    await link.click();
};

// How each app's page shows the account (`shows`), the one small thing done
// there, and its way back.
const APPS = {
    ipfs: {
        shows: (who) => document.querySelector('[data-testid="whoami"]')?.textContent === who,
        act: async () => {
            await page.click('[data-testid="new-folder"]');
            await page.fill('[data-testid="name-field"]', "from-www");
            await page.press('[data-testid="name-field"]', "Enter");
            await page.locator('[data-testid="file-row"][data-name="from-www"]').waitFor({ state: "visible", timeout: T });
            return "made the folder from-www";
        },
        home: menuHome,
    },
    contacts: {
        shows: (who) => document.querySelector('[data-testid="whoami"]')?.textContent === who,
        act: async () => {
            await page.waitForSelector('[data-testid="no-contacts"]', { timeout: T });
            await page.click('[data-testid="add"]');
            await page.fill('[data-testid="add-form"] #account', "prod");
            await page.fill('[data-testid="add-form"] #nickname', "The producer");
            await page.click('[data-testid="add-form"] button[type="submit"]');
            const row = page.locator('[data-testid="contact-row"]');
            await row.first().waitFor({ state: "visible", timeout: T });
            const text = (await row.first().innerText()).replace(/\s+/g, " ");
            check(/The producer/.test(text) && /prod/.test(text), `the row reads: ${text}`);
            return `added a contact: ${text}`;
        },
        home: menuHome,
    },
    profiles: {
        shows: (who) => document.getElementById("who")?.textContent === `@${who}`,
        act: async () => {
            await page.waitForFunction(() => !document.getElementById("display-name").disabled, null, { timeout: T });
            await page.fill("#display-name", "Opened from www");
            await page.click("#save");
            await page.waitForFunction(() => document.getElementById("save-status")?.textContent === "Saved", null, { timeout: T });
            await page.reload();
            await page.waitForFunction(() => document.getElementById("display-name")?.value === "Opened from www", null, { timeout: T });
            return "set the display name; it is there after a reload";
        },
        home: async () => {
            check((await page.getAttribute("#home-link", "href")) === `${WWW}/`, `the link is ${await page.getAttribute("#home-link", "href")}`);
            await page.click("#home-link");
        },
    },
    exchange: {
        shows: (who) => (document.getElementById("account-name")?.textContent ?? "").includes(who),
        act: async () => {
            await page.click('nav [data-view="markets"]');
            await page.waitForSelector("#markets-view:not([hidden])", { timeout: T });
            const text = (await page.locator("#markets-view").innerText()).replace(/\s+/g, " ");
            check(/market/i.test(text), `the markets view reads: ${text.slice(0, 200)}`);
            return `the markets list: ${text.slice(0, 90)}`;
        },
        home: async () => {
            await page.waitForFunction(() => /^https:/.test(document.getElementById("network-link")?.href ?? ""), null, { timeout: T });
            await page.click("#network-link");
        },
    },
    favor: {
        // (In a tab of its own the page has a header of its own, with the account; in the dock it has none.)
        shows: (who) => document.querySelector("header.own-header .dim")?.textContent === `@${who}`,
        act: async () => {
            // Its first screen, People, with no failure said, and on it the one tie a new account has: whoever
            // invited them (every new account enters by an invite, whose gift is a favor shown).
            await page.waitForSelector('[data-testid="people"] h1', { timeout: T });
            const errors = await page.locator('[data-testid="people"] .problem[role="alert"]').allInnerTexts();
            check(errors.length === 0, `the first screen shows an error: ${errors.join(" | ")}`);
            const people = page.locator('[data-testid="people"]');
            await people.getByText("Invited you").first().waitFor({ timeout: T });
            const text = (await people.innerText()).replace(/\s+/g, " ");
            return `its first screen: ${text.slice(0, 90)}`;
        },
        // FAVOR'S PAGE HAS NO LINK TO THE NETWORK'S HOME (its header in a tab
        // of its own is its name and the account; the dock's bar is where
        // one goes elsewhere). The visitor goes back by the address.
        home: null,
    },
};

await step("a visitor who is not signed in sees the landing page and no apps section", async () => {
    await page.goto(`${WWW}/`);
    await page.waitForSelector("#landing", { timeout: T });
    await page.waitForTimeout(3000);
    check((await page.evaluate(() => document.documentElement.dataset.view)) !== "home", "the home view shows to a visitor");
    check(!(await page.locator("#network-apps").isVisible()), "the apps section shows to a visitor");
    check((await tiles()).length === 0, "there are tiles for a visitor");
    check(!(await page.locator("#iframe-supervisor, #iframe-client-host").count()), "a visitor's page has a supervisor frame");
    await shot("0-visitor");
});

await step(`signing up at www shows the network's apps: ${TILES.map((a) => NAMES[a]).join(", ")}`, async () => {
    await signUp(A);
    await atHome();
    // (The tiles are drawn in one go; a moment for a second drawing to show itself if there were one.)
    await page.waitForTimeout(500);
    const got = await tiles();
    check(JSON.stringify(got.map((t) => t.app)) === JSON.stringify(TILES), `tiles: ${got.map((t) => t.app)}`);
    for (const t of got) {
        check(t.name === NAMES[t.app], `${t.app} is named ${t.name}`);
        check(t.about && !t.about.includes("\n") && t.about.length > 10, `${t.app} has no line saying what it is`);
        check(t.href === `https://${t.app}.${root}/`, `${t.app} leads to ${t.href}`);
    }
    await shot("1-apps");
    return `${A}: ${got.map((t) => `${t.name} (${t.href})`).join(", ")}`;
});

for (const app of EXPECTED) {
    const its = APPS[app];
    await step(`${NAMES[app]}: the tile opens ${app}.${root} as ${A}, with no second sign-in`, async () => {
        const asked = await open(app);
        await shot(`2-${app}`);
        return asked ? `the network asked once: "Continue as ${A}" (one press; no name, no passkey)` : "nothing was asked";
    });
    await step(`${NAMES[app]}: one small thing`, async () => {
        const did = await its.act();
        await shot(`3-${app}-did`);
        return did;
    });
    await step(its.home ? `${NAMES[app]}: its page leads back to www, signed in, with the apps` : `${NAMES[app]}: back at www by its address, signed in, with the apps (its page has no link there)`, async () => {
        await back(its.home ?? (() => page.goto(`${WWW}/`)));
        check(JSON.stringify((await tiles()).map((t) => t.app)) === JSON.stringify(TILES), "the tiles are not the same");
    });
    await step(`${NAMES[app]}: opened a second time, nothing is asked`, async () => {
        const asked = await open(app);
        check(!asked, "the network asked again");
        await page.goto(`${WWW}/`);
        await atHome();
    });
}

console.log(`\n${passed} passed, 0 failed`);
await browser.close();
