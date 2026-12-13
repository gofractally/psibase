// ONLY AN APP THE PERSON HAS INSTALLED IS OPENED IN THE DOCK (Home's README, decision 45; src/arrive.ts).
//
// An outside page can send a browser to `home.<network>/@<app>/<path>?<query>#<fragment>`. For an app the account
// has NOT installed the dock must load nothing of it: no frame, no request to its host, no entry as the account
// (the supervisor's device record). It shows that app's page in the App Store and keeps the place; the place is
// opened only after the person adds the app there.
//
//   signed out, at the address       nothing of the app is asked for; the dock says where the person was going
//   sign-up from there               comes back to the address, which is read again: the store's page of the app,
//                                    the dock's line with the place as text, no frame, no request, no record
//   "Not now"                        the line goes, the store stays, nothing loads
//   again, then Home                 the place is let go, nothing loads
//   again, then the store's "Add"    the dock goes on to the app at the place asked for
//   the same address once installed  opens at once, as before
//   an installed app's page asks for another that is not installed (`open-app`)   the store's page of it, naming
//                                    who asked; no frame
//   an account the store does not list   the dock's plain line, no frame
//   the line at 1280, 700 and 390 px, both schemes: sizes, and the stage starting under it
//
//   node arrive.mjs <port> [app that is listed and not pre-added] [another such app]   (default: exchange favor)
//
// Environment as for front.mjs: PSIBASE_HOST, PSIBASE_SCHEME, PLAYWRIGHT_CORE, CHROME, SHOTS. The chain must have
// sign-up open (the development provider) and the App Store with the app listed and NOT pre-added. Headless
// Chromium only. It changes nothing of the chain but the account it makes and the app that account adds.
import { createRequire } from "node:module";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const pwHome = process.env.PLAYWRIGHT_CORE ?? path.join(os.homedir(), "agents/psibase-page-load/tools/page-load");
const { chromium } = createRequire(path.join(pwHome, "package.json"))("playwright-core");

const port = process.argv[2];
if (!/^\d+$/.test(port ?? "")) {
    console.error("usage: node arrive.mjs <port> [app] [another app]   (there is no default port)");
    process.exit(2);
}
const APP = process.argv[3] ?? "exchange";
const HOST = process.env.PSIBASE_HOST ?? "psibase.localhost";
const SCHEME = process.env.PSIBASE_SCHEME ?? "https";
const root = `${HOST}:${port}`;
const originOf = (app) => `${SCHEME}://${app}.${root}`;
const HOME = originOf("home");
const shots = process.env.SHOTS;
if (shots) fs.mkdirSync(shots, { recursive: true });
const exe =
    process.env.CHROME ??
    path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
const rand = () => Array.from({ length: 6 }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const T = 60000;
const PLACE = "/x?y=1#z";

let passed = 0;
let failed = 0;
const hold = (ok, what, seen = "") => {
    if (ok) passed++;
    else failed++;
    console.log(`${ok ? "ok  " : "FAIL"} ${what}${ok || seen === "" ? "" : `  [${typeof seen === "string" ? seen : JSON.stringify(seen)}]`}`);
};

const browser = await chromium.launch({ executablePath: exe, headless: true });
const context = await browser.newContext({ viewport: { width: 1280, height: 900 } });
const page = await context.newPage();
const errors = [];
page.on("pageerror", (e) => errors.push(e.message.slice(0, 200)));
const cdp = await context.newCDPSession(page);
await cdp.send("WebAuthn.enable");
await cdp.send("WebAuthn.addVirtualAuthenticator", {
    options: { protocol: "ctap2", ctap2Version: "ctap2_1", transport: "internal", hasResidentKey: true, hasUserVerification: true, isUserVerified: true, hasPrf: true, hasLargeBlob: true, automaticPresenceSimulation: true },
});
const visible = (loc) => loc.first().isVisible().catch(() => false);

/** EVERY request this browser made, of any kind, by host: what "nothing of the app was loaded" is read from. */
const asked = [];
context.on("request", (r) => {
    try {
        asked.push({ host: new URL(r.url()).host, url: r.url(), type: r.resourceType() });
    } catch {
        // Not an address.
    }
});
const askedOf = (app) => asked.filter((r) => r.host === `${app}.${root}`);
/** The frames the dock made for `app` (the browser's own list of the tab's frames, not the dock's word). */
const framesOf = (app) => page.frames().filter((f) => f !== page.mainFrame() && f.url().startsWith(`${originOf(app)}/`));
const dock = () => page.evaluate(() => ({ account: window.__home.account, active: window.__home.active ?? null, carried: window.__home.carried, frames: window.__home.frames, stray: window.__home.stray ?? null, store: window.__home.store, at: `${location.pathname}${location.search}${location.hash}` }));
/** Who the supervisor's device record says each app is entered as (`rememberChoice`): read in the dock's one frame of the supervisor's host. */
const entered = async () => {
    const frame = page.frames().find((f) => f.parentFrame() === page.mainFrame() && f.url().startsWith(`${originOf("supervisor")}/`));
    if (!frame) return undefined;
    return frame.evaluate(() => {
        try {
            return JSON.parse(localStorage.getItem("psibase.accounts.v1") ?? "{}").apps ?? {};
        } catch {
            return {};
        }
    });
};
/** An OUTSIDE page (no origin of the network's) with a link to `url`, which is followed: a cross-site navigation of the tab. */
const fromOutside = async (url) => {
    await page.goto("about:blank");
    await page.setContent(`<a id="l" href="${url}">a link somewhere on the web</a>`);
    await Promise.all([page.waitForURL((u) => u.host === `home.${root}`, { timeout: T }), page.click("#l")]);
};
const until = async (fn, ms = T) => {
    const end = Date.now() + ms;
    for (;;) {
        const got = await fn().catch(() => undefined);
        if (got) return got;
        if (Date.now() > end) return undefined;
        await sleep(150);
    }
};
const atStoreFor = (app, place) => until(async () => {
    const d = await dock();
    return d.active === "appstore" && d.carried?.app === app && d.carried.path === place ? d : undefined;
});

/** Sign-up with the development provider, begun by the dock's own "Sign in". Ends back at Home, signed in. */
const signUp = async (name) => {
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

try {
    const name = `arr${rand()}`;

    // ---- signed out, at the app's address ----
    await fromOutside(`${HOME}/@${APP}${PLACE}`);
    await page.waitForSelector("#welcome:not([hidden])", { timeout: T });
    await sleep(2500);
    hold(framesOf(APP).length === 0, `signed out at /@${APP}${PLACE}: no frame of ${APP}`);
    hold(askedOf(APP).length === 0, `signed out: nothing was asked of ${APP}'s host`, askedOf(APP).slice(0, 3));
    const going = await page.locator("#welcome-to").innerText().catch(() => "");
    hold(going.includes(`@${APP}`) && going.includes(PLACE), "signed out: the dock says where the person was going, as text", going);
    hold(await visible(page.locator('#welcome button[data-do="sign-in"]')), "signed out: Sign in is offered");

    // ---- sign-up from there: back at the address, read again ----
    await signUp(name);
    let d = await atStoreFor(APP, PLACE);
    hold(!!d, `signed in as a new account: the address is read again, and the dock shows the App Store with the place kept`, await dock());
    d = await dock();
    hold(d.account === name, "the dock is the new account's", d.account);
    hold(!d.store.apps.includes(APP), `${APP} is not installed for the new account (the chain under test must not pre-add it)`, d.store.apps);
    const storeFrame = await until(async () => framesOf("appstore").find((f) => new URL(f.url()).pathname === `/app/${APP}`));
    hold(!!storeFrame, `the frame in front is the store's page of ${APP}`, framesOf("appstore").map((f) => f.url()));
    hold(d.at === `/@appstore/app/${APP}`, "the tab's address is the store's page of the app: a reload or Back does not ask for the app again", d.at);
    await sleep(2500);
    hold(framesOf(APP).length === 0 && !(await dock()).frames.includes(APP), `no frame of ${APP}`);
    hold(askedOf(APP).length === 0, `nothing was asked of ${APP}'s host`, askedOf(APP).slice(0, 3));
    const record = await entered();
    hold(record !== undefined && !(APP in record), `the supervisor's device record enters ${APP} as nobody (no login-for)`, record);
    const line = await page.locator("#carried").innerText().catch(() => "");
    hold(await visible(page.locator("#carried")), "the dock's line is shown over the store's page");
    hold(line.includes(`@${APP}`) && line.includes(PLACE) && line.includes("Nothing of it has been loaded"), "the line names the account and the place, as text", line);
    hold((await page.locator("#here").innerText()).trim() === "App Store", "the bar says App Store: nothing of the app is in it", await page.locator("#here").innerText());
    {
        const box = await page.evaluate(() => {
            const line = document.getElementById("carried").getBoundingClientRect();
            const stage = document.getElementById("stage").getBoundingClientRect();
            return { lineBottom: line.bottom, stageTop: stage.top };
        });
        hold(Math.abs(box.lineBottom - box.stageTop) <= 1, "the stage starts under the line: nothing of the store's page is covered", box);
    }
    if (shots) await page.screenshot({ path: `${shots}/arrive-1280-store.png` });

    // ---- the line at three widths, both schemes ----
    for (const [width, scheme] of [[1280, "dark"], [1280, "light"], [700, "dark"], [700, "light"], [390, "dark"], [390, "light"]]) {
        await page.setViewportSize({ width, height: 844 });
        await page.emulateMedia({ colorScheme: scheme });
        await sleep(400);
        const m = await page.evaluate(() => {
            const line = document.getElementById("carried");
            const no = line.querySelector("button").getBoundingClientRect();
            const box = line.getBoundingClientRect();
            const stage = document.getElementById("stage").getBoundingClientRect();
            const code = line.querySelector("code").getBoundingClientRect();
            return { width: document.body.dataset.width, noH: no.height, noW: no.width, right: box.right, codeRight: code.right, vw: innerWidth, gap: Math.abs(box.bottom - stage.top), font: parseFloat(getComputedStyle(line).fontSize), bg: getComputedStyle(line).backgroundColor, sw: document.documentElement.scrollWidth };
        });
        const narrow = width <= 700;
        hold(m.width === (narrow ? "narrow" : "wide"), `${width} px ${scheme}: the ${narrow ? "narrow" : "wide"} layout`, m);
        hold(narrow ? m.noH >= 44 && m.noW >= 44 && m.font >= 15 : m.noH >= 28, `${width} px ${scheme}: "Not now" is ${narrow ? "at least 44 pt, the text at least 15" : "a button of the bar's size"}`, m);
        hold(m.codeRight <= m.vw + 0.5 && m.sw <= m.vw && m.gap <= 1, `${width} px ${scheme}: the place fits the window, and the stage starts under the line`, m);
        if (shots) await page.screenshot({ path: `${shots}/arrive-${width}-${scheme}.png` });
    }
    {
        const dark = await page.evaluate(() => getComputedStyle(document.getElementById("carried")).backgroundColor);
        await page.emulateMedia({ colorScheme: "dark" });
        await sleep(300);
        const other = await page.evaluate(() => getComputedStyle(document.getElementById("carried")).backgroundColor);
        hold(dark !== other, "the line follows the person's scheme (Auto: the device's)", { light: dark, dark: other });
    }
    await page.emulateMedia({ colorScheme: null });
    await page.setViewportSize({ width: 1280, height: 900 });
    await sleep(300);

    // ---- "Not now" ----
    await page.click('#carried [data-do="carried-no"]');
    await sleep(600);
    d = await dock();
    hold(d.carried === null && !(await visible(page.locator("#carried"))), `"Not now": the place is let go and the line is gone`, d);
    hold(d.active === "appstore", `"Not now": the person stays in the store`, d.active);
    hold(framesOf(APP).length === 0 && askedOf(APP).length === 0, `"Not now": nothing of ${APP} was loaded`);

    // ---- again from outside, then Home: declined by going elsewhere ----
    await fromOutside(`${HOME}/@${APP}${PLACE}`);
    hold(!!(await atStoreFor(APP, PLACE)), "the same link again, signed in: the store's page, the place kept");
    await page.click("#net");
    await sleep(300);
    await page.locator('#panel-net [data-do="desktop"]:visible').first().click();
    await sleep(800);
    d = await dock();
    hold(d.active === null && d.carried === null, "Home: the place is let go", d);
    await sleep(1500);
    hold(framesOf(APP).length === 0 && askedOf(APP).length === 0, `declined: nothing of ${APP} was ever loaded`, askedOf(APP).slice(0, 3));
    hold(!(APP in ((await entered()) ?? {})), `declined: ${APP} is still entered as nobody on this device`);

    // ---- again, and the person adds the app in the store's own page ----
    await fromOutside(`${HOME}/@${APP}${PLACE}`);
    hold(!!(await atStoreFor(APP, PLACE)), "the same link a third time: the store's page, the place kept");
    const store = await until(async () => framesOf("appstore").find((f) => new URL(f.url()).pathname === `/app/${APP}`));
    await store.locator('[data-testid="add-app"]').click({ timeout: T });
    hold(askedOf(APP).length === 0, "at the press of Add: still nothing asked of the app's host");
    d = await until(async () => {
        const now = await dock();
        return now.active === APP ? now : undefined;
    }, 90000);
    hold(!!d, `after the store's "Add app": the dock goes on to ${APP}`, await dock());
    d = await dock();
    hold(d.store.apps.includes(APP), `${APP} is in the account's list, as the store says it`, d.store.apps);
    hold(d.carried === null && !(await visible(page.locator("#carried"))), "the place is no longer kept and the line is gone", d.carried);
    const appFrame = await until(async () => framesOf(APP)[0]);
    const firstAsked = askedOf(APP).find((r) => r.type === "document");
    hold(!!appFrame && firstAsked?.url === `${originOf(APP)}${PLACE.split("#")[0]}`, `the app's frame was loaded at the place asked for (${PLACE})`, { first: firstAsked?.url, frame: appFrame?.url() });
    hold((await page.evaluate((app) => document.querySelector(`#stage iframe[data-app="${app}"]`)?.getAttribute("src"), APP)) === `${originOf(APP)}${PLACE}`, "the frame's address is the app's origin and exactly the place the dock kept");
    hold(d.at === `/@${APP}${PLACE}` || d.at.startsWith(`/@${APP}/`), "the tab's address is the app's", d.at);

    // ---- installed: the address opens at once ----
    const PLACE2 = "/?q=2#w";
    await fromOutside(`${HOME}/@${APP}${PLACE2}`);
    d = await until(async () => {
        const now = await dock();
        return now.active === APP ? now : undefined;
    });
    hold(!!d && d.carried === null, `installed: an outside link to /@${APP}${PLACE2} opens the app at once`, await dock());
    hold((await page.evaluate((app) => document.querySelector(`#stage iframe[data-app="${app}"]`)?.getAttribute("src"), APP)) === `${originOf(APP)}${PLACE2}`, "installed: at the place asked for");

    // ---- an installed app's page asks for another app that is not installed ----
    d = await dock();
    const other = process.argv[4] ?? "favor";
    if (d.store.apps.includes(other)) hold(false, `${other} is not installed, for the app-asks step (name a listed app that is not pre-added as the second argument)`, d.store.apps);
    else {
        const frame = await until(async () => framesOf(APP)[0]);
        await page.waitForFunction((app) => !document.querySelector(`#stage iframe[data-app="${app}"]`)?.dataset.waiting, APP, { timeout: T }).catch(() => {});
        const before = askedOf(other).length;
        // (Nobody pressed anything: the page asks by itself, which a page can.)
        await frame.evaluate(({ app }) => window.parent.postMessage({ dock: 1, type: "open-app", app, path: "/pay?to=mallory" }, "*"), { app: other });
        d = await atStoreFor(other, "/pay?to=mallory");
        hold(!!d, `${APP}'s page asks for ${other} (not installed): the store's page of ${other}, the place kept`, await dock());
        hold((await dock()).carried?.asker === APP, "the dock knows who asked, by the frame that said it", (await dock()).carried);
        const said = await page.locator("#carried").innerText().catch(() => "");
        hold(said.includes("wants to open") && said.includes(`@${other}`) && said.includes("/pay?to=mallory"), "the line names who asked, the app and the place", said);
        await sleep(2000);
        hold(framesOf(other).length === 0 && askedOf(other).length === before, `no frame of ${other}, and nothing asked of its host`, askedOf(other).slice(before, before + 3));
        hold(!(other in ((await entered()) ?? {})), `${other} is entered as nobody on this device`);
        // (The same by a link the page hands over.)
        await page.click('#carried [data-do="carried-no"]');
        await sleep(300);
    }

    // ---- an account the store does not list ----
    await fromOutside(`${HOME}/@nosuchapp${rand().slice(0, 4)}/x?y`);
    const stray = await until(async () => ((await dock()).stray ? await dock() : undefined));
    hold(!!stray && stray.active === null && stray.carried === null, "an account the store does not list: the dock's plain line, no store page, nothing kept", await dock());
    hold(await visible(page.locator("#stray")), "the line says it is not one of the apps here");
    hold(page.frames().every((f) => f === page.mainFrame() || !f.url().includes("nosuchapp")), "no frame of it");

    hold(errors.length === 0, "no page raised an error", errors.slice(0, 3));
} catch (e) {
    hold(false, `the walk stopped: ${e.message.split("\n")[0]}`, page.url());
    if (shots) await page.screenshot({ path: `${shots}/arrive-stopped.png` }).catch(() => {});
}
console.log(`\n${passed} held, ${failed} broken`);
await browser.close();
process.exit(failed ? 1 : 0);
