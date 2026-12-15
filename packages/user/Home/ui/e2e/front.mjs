// SHOWN OR NOT (Home's README, decision 40; DOCK-APPS.md, section 13): the dock tells each page it frames whether it
// is shown to the person, and a page that asks the library (`dock.visible`, `dock.onVisibility`, `dock.every`) stops
// what it repeats in the back and reads once when it comes to the front again.
//
// One new account signs up at Home and opens app A from the bar, then B, then A again, as a person does (the
// network's panel). In each app's own frame the walk asks THE PAGE'S OWN LIBRARY (`/common/common-lib.js`, the copy
// the page loaded) for the three calls and counts; beside them it runs a bare `setInterval` and reads
// `document.visibilityState`, which is what a page had before: both go on in the back, which is the fault.
//
//   A in front        told nothing yet; `visible()` true; its periodic work counts
//   B opened          A is told `false`, its count stops (the bare timer does not, and A's document still says
//                     "visible"); B, loaded in front, says `true`
//   A again           A is told `true` and its work ran ONCE at once; B is told `false`
//   the tab hidden    the app in front is told `false`; the one in the back hears nothing new and stays `false`
//   the tab shown     the app in front is told `true`; the one in the back stays `false`
//   the WHOLE tab hidden, then shown (every document of it, the frames' own too, in both orders of the two
//                     words): the app in front is told once each way and its work runs once on return
//   the dock's own page in front (Home)   both are `false`
//
//   node front.mjs <port> [appA appB]     (default: forum tokens)
//
// Environment: PSIBASE_HOST (default psibase.localhost), PSIBASE_SCHEME (https, or http for a chain that listens in
// plain HTTP on *.localhost), PLAYWRIGHT_CORE (a directory that holds node_modules/playwright-core), CHROME,
// NODE_EXTRA_CA_CERTS for https. The chain must have sign-up open (the development provider).
// Prints `ok` / `FAIL` a line a check and a count last; exits 1 if any failed. It changes nothing of the chain but
// the account it makes.
import { createRequire } from "node:module";
import os from "node:os";
import path from "node:path";

const pwHome = process.env.PLAYWRIGHT_CORE ?? path.join(os.homedir(), "agents/psibase-page-load/tools/page-load");
const { chromium } = createRequire(path.join(pwHome, "package.json"))("playwright-core");

const port = process.argv[2];
if (!/^\d+$/.test(port ?? "")) {
    console.error("usage: node front.mjs <port> [appA appB]   (there is no default port)");
    process.exit(2);
}
const [A, B] = [process.argv[3] ?? "forum", process.argv[4] ?? "tokens"];
const HOST = process.env.PSIBASE_HOST ?? "psibase.localhost";
const SCHEME = process.env.PSIBASE_SCHEME ?? "https";
const root = `${HOST}:${port}`;
const originOf = (app) => `${SCHEME}://${app}.${root}`;
const exe =
    process.env.CHROME ??
    path.join(os.homedir(), "Library/Caches/ms-playwright/chromium-1255/chrome-mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing");
const rand = () => Array.from({ length: 6 }, () => String.fromCharCode(97 + Math.floor(Math.random() * 26))).join("");
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const T = 60000;
/** The period of the work the walk gives each page, and how long it watches a count. */
const EVERY = 100;
const WATCH = 1500;

let passed = 0;
let failed = 0;
const hold = (ok, what, seen = "") => {
    if (ok) passed++;
    else failed++;
    console.log(`${ok ? "ok  " : "FAIL"} ${what}${ok || !seen ? "" : `  [${seen}]`}`);
};

const browser = await chromium.launch({ executablePath: exe, headless: true });
const context = await browser.newContext({ viewport: { width: 1280, height: 900 } });
const page = await context.newPage();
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
            if ((await page.inputValue("#handle")) !== name) await page.fill("#handle", name);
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

/** The frame the dock made for `app`. */
const appFrame = (app) => page.frames().find((f) => f.parentFrame() === page.mainFrame() && f.url().startsWith(`${originOf(app)}/`) && !f.url().includes("/approve.html"));

/** Brings `app` to the front as a person does: the network's panel in the bar (its list of every app if it is not among the favourites). */
const bringForward = async (app) => {
    await page.click("#net");
    await sleep(250);
    let entry = page.locator(`#panel-net [data-open="${app}"]:visible`);
    if (!(await visible(entry))) {
        await page.locator('#panel-net [data-do="net-all"]:visible').first().click();
        await sleep(200);
        entry = page.locator(`#panel-net [data-open="${app}"]:visible`);
    }
    await entry.first().click();
    const end = Date.now() + T;
    while (!appFrame(app)) {
        if (Date.now() > end) throw new Error(`the dock made no frame for ${app}`);
        await sleep(100);
    }
    await page.waitForFunction((app) => document.querySelector(`#stage iframe[data-app="${app}"]`)?.classList.contains("on") && !document.querySelector(`#stage iframe[data-app="${app}"]`)?.dataset.waiting, app, { timeout: T });
};

/**
 * In `app`'s frame: the page's own library is asked for the dock's word, and counts. `told`: every change it was
 * told of; `work`: how often its periodic work ran; `bare`: a plain timer of the same period, for comparison.
 */
const watch = async (app) => {
    const frame = appFrame(app);
    await frame.evaluate(async (every) => {
        const { dock } = await import("/common/common-lib.js");
        await dock.ready;
        const seen = (window.__front = { told: [], work: 0, bare: 0, first: dock.visible(), visible: () => dock.visible() });
        // (`burst`: how often the work ran within the 60 ms after each time the page was told it is shown: less than a period.)
        seen.burst = [];
        dock.onVisibility((visible) => {
            seen.told.push(visible);
            const at = seen.work;
            if (visible) setTimeout(() => seen.burst.push(seen.work - at), 60);
        });
        dock.every(every, () => seen.work++);
        setInterval(() => seen.bare++, every);
    }, EVERY);
};
const read = (app) => appFrame(app).evaluate(() => ({ burst: [...window.__front.burst], told: [...window.__front.told], work: window.__front.work, bare: window.__front.bare, first: window.__front.first, visible: window.__front.visible(), document: document.visibilityState }));
/** How much each count of `app`'s page moved while the walk watched. */
const moved = async (app) => {
    const before = await read(app);
    await sleep(WATCH);
    const after = await read(app);
    return { ...after, work: after.work - before.work, bare: after.bare - before.bare };
};
/** The dock's own tab hidden or shown: what the browser does when the tab goes to the back or the installed app is put away. */
const tab = (state) =>
    page.evaluate((state) => {
        Object.defineProperty(document, "visibilityState", { configurable: true, get: () => state });
        Object.defineProperty(document, "hidden", { configurable: true, get: () => state === "hidden" });
        document.dispatchEvent(new Event("visibilitychange"));
    }, state);
const some = (n) => n >= WATCH / EVERY / 3;

let code = 0;
try {
    const who = `front${rand()}`;
    await signUp(who);
    console.log(`signed up as ${who}; A = ${A}, B = ${B}`);

    // --- A in front.
    await bringForward(A);
    await watch(A);
    let a = await moved(A);
    hold(a.first === true && a.visible === true && a.told.length === 0, `${A} in front: the library says it is shown, and it was told of no change`, JSON.stringify(a));
    hold(some(a.work), `${A} in front: its periodic work runs`, `${a.work} in ${WATCH} ms`);

    // --- B is opened: A goes to the back.
    await bringForward(B);
    await watch(B);
    await sleep(300);
    a = await moved(A);
    let b = await moved(B);
    hold(a.told.join() === "false" && a.visible === false, `${B} opened: ${A} is told it is not shown, once`, JSON.stringify(a.told));
    hold(a.work === 0, `${A} in the back: its periodic work has stopped`, `${a.work} runs in ${WATCH} ms`);
    hold(a.document === "visible" && some(a.bare), `(what a page had before: in the back ${A}'s document still says "visible" and a bare timer goes on)`, `document ${a.document}, bare timer ${a.bare}`);
    hold(b.first === true && b.visible === true && b.told.length === 0 && some(b.work), `${B}, loaded in front, starts shown and works`, JSON.stringify(b));

    // --- A again.
    const atBack = (await read(A)).work;
    await bringForward(A);
    // (The dock's word is a message: the page has it a moment after the dock drew.)
    for (const end = Date.now() + 5000; Date.now() < end && (await read(A)).told.length < 2; ) await sleep(20);
    const atOnce = (await read(A)).work;
    a = await moved(A);
    b = await moved(B);
    hold(a.told.join() === "false,true" && a.visible === true, `${A} brought back: it is told it is shown`, JSON.stringify(a.told));
    hold(atOnce - atBack >= 1 && some(a.work), `${A} brought back: its work ran again as it came to the front, and goes on`, `${atOnce - atBack} by the time it was in front, then ${a.work} in ${WATCH} ms`);
    hold(b.told.join() === "false" && b.visible === false && b.work === 0, `${A} brought back: ${B} is told it is not shown, and stops`, JSON.stringify(b));

    // --- The dock's own tab is hidden (the tab goes to the back, the installed app is put away).
    await tab("hidden");
    await sleep(300);
    a = await moved(A);
    b = await moved(B);
    hold(a.told.join() === "false,true,false" && a.visible === false && a.work === 0, `the tab hidden: the app in front (${A}) is told it is not shown, and stops`, JSON.stringify(a));
    hold(b.told.join() === "false" && b.visible === false && b.work === 0, `the tab hidden: the app in the back (${B}) stays not shown and hears nothing twice`, JSON.stringify(b));
    hold(a.document === "visible", `(the frames' own documents were not touched: it is the dock's word that stopped them)`, a.document);
    await tab("visible");
    await sleep(300);
    a = await moved(A);
    b = await moved(B);
    hold(a.told.join() === "false,true,false,true" && a.visible === true && some(a.work), `the tab shown again: the app in front is told, and works`, JSON.stringify(a));
    hold(b.told.join() === "false" && b.visible === false && b.work === 0, `the tab shown again: the app in the back stays not shown`, JSON.stringify(b));

    // --- THE WHOLE TAB hidden as a browser hides it: EVERY document of the tab changes, the frames' as well as the
    // dock's, each with its own `visibilitychange`, and the page in front then hears of it twice over: from its own
    // document and from the dock. The two race; both orders are made here, and either way the page is told once.
    // (A hide by the browser itself is not to be had from this headless Chromium: a second page brought to the
    // front, a second tab of the same profile activated, the window minimised, focus emulation off and
    // Page.setWebLifecycleState all leave `document.visibilityState` "visible", in the old headless mode and the
    // new. So each document is given the state a real hide gives it, in the order named.)
    const say = (target, state) =>
        target.evaluate((state) => {
            Object.defineProperty(document, "visibilityState", { configurable: true, get: () => state });
            Object.defineProperty(document, "hidden", { configurable: true, get: () => state === "hidden" });
            document.dispatchEvent(new Event("visibilitychange"));
        }, state);
    const whole = async (state, order) => {
        const frames = [appFrame(A), appFrame(B)];
        if (order === "frames first") for (const frame of frames) await say(frame, state);
        await say(page, state);
        if (order === "dock first") for (const frame of frames) await say(frame, state);
    };
    let told = "false,true,false,true";
    for (const order of ["frames first", "dock first"]) {
        await whole("hidden", order);
        await sleep(300);
        a = await moved(A);
        b = await moved(B);
        told += ",false";
        hold(a.told.join() === told && a.visible === false && a.work === 0 && a.document === "hidden", `the whole tab hidden (${order}): the app in front (${A}) is told ONCE that it is not shown, and stops`, JSON.stringify(a));
        hold(b.told.join() === "false" && b.visible === false && b.work === 0, `the whole tab hidden (${order}): the app in the back (${B}) is told nothing more`, JSON.stringify(b));
        await whole("visible", order);
        for (const end = Date.now() + 5000; Date.now() < end && (await read(A)).told.join() !== `${told},true`; ) await sleep(20);
        a = await moved(A);
        b = await moved(B);
        told += ",true";
        hold(a.told.join() === told && a.visible === true && some(a.work), `the whole tab shown again (${order}): the app in front is told ONCE, and works`, JSON.stringify(a));
        hold(a.burst.at(-1) === 1, `the whole tab shown again (${order}): its work ran once as it was shown, not once for each of the two words`, `runs within 60 ms of each return: ${a.burst.join()}`);
        hold(b.told.join() === "false" && b.visible === false && b.work === 0, `the whole tab shown again (${order}): the app in the back stays not shown, though its own document says visible again`, JSON.stringify(b));
    }

    // --- The dock's own page in front.
    await page.click("#net");
    await sleep(250);
    await page.locator('#panel-net [data-do="desktop"]:visible').first().click();
    await page.locator("#desktop:not([hidden])").waitFor({ timeout: T });
    await sleep(300);
    a = await moved(A);
    b = await moved(B);
    hold(!!appFrame(A) && !!appFrame(B), `Home in front: both frames are kept`);
    hold(a.visible === false && a.work === 0 && b.visible === false && b.work === 0, `Home in front: neither app is shown, and neither works`, JSON.stringify({ a, b }));
} catch (error) {
    failed++;
    code = 1;
    console.log(`FAIL the walk stopped: ${error?.message ?? error}`);
}
console.log(`${passed} held, ${failed} broken`);
await browser.close();
process.exit(failed || code ? 1 : 0);
