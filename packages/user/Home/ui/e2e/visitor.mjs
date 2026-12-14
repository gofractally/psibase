// SOMEBODY WHO IS NOT SIGNED IN, IN THE DOCK, end to end in Chromium against a running node that answers only
// requests somebody answers for (the identity gate), with a browser that holds no cookie.
//
// The rule (Home `main.ts` `showVisitor`, `arrive.ts`): Home frames an app for a visitor as it does for anybody, in a
// slot under the same word gate, and tells its page that NOBODY is signed in. Which apps a visitor sees is not Home's
// to say: an app whose own host answers nobody (it made itself public, `http.setPublic`) comes up; any other is sent
// to the sign-in page by the node, says no hello, and stays covered. The bar's account control is, with nobody
// signed in, THE CALL TO SIGN UP OR SIGN IN, in the same place, and the only one.
//
//   the welcome            its way to the apps: the store's page, framed, greeted, told nobody; the store draws
//                          its own cards; Home asks nothing through its own host (/proxy/) for a visitor
//   a card                 the app's page of the store, in the store's slot, at the address that names it
//   that address, loaded   the same, with no welcome first
//   a page with no hello   not drawn, takes no press, told nothing; a hello with no word or a made-up one lifts
//                          nothing; then the dock's line, which points to the bar's call and has no press of its own
//   an app that is not     the node sends its frame to the sign-in page: nothing of it is drawn, the same line
//   public
//   the bar's control      the call, where the account's control is, wide and narrow, light and dark; a press
//                          opens no menu and leads to the network's sign-in; signed up, the same spot is the
//                          account's menu; signed out and in again from an app's page of the store, the tab is back
//                          at that address and the page is loaded anew and told the account
//
// THE CHAIN must have the store public (`http.setPublic` as `appstore`: the package's install does it from
// claude/appstore-public on) and the apps named below listed in it. PUBLIC_APP (default `appstore`) and its
// PUBLIC_PAGE are the public app and a page of it; GATED_APP (default `tokens`) is one that is not public.
//
//   PSIBASE_HOST=<the network's name> NODE_EXTRA_CA_CERTS=<ca.pem> node visitor.mjs <port>
//
// Run from a directory that holds lib.mjs and node_modules/playwright-core. Headless Chromium only. It changes
// nothing of the chain but the one account it makes.
import { HOME, T, carryOn, check, done, originOf, person, rand, root, shots, step } from "./lib.mjs";

const A = `vi${rand()}`;
const PUBLIC_APP = process.env.PUBLIC_APP ?? "appstore";
const LISTED = process.env.LISTED_APP ?? "tokens";
const PUBLIC_PAGE = process.env.PUBLIC_PAGE ?? `/app/${LISTED}`;
const GATED_APP = process.env.GATED_APP ?? "tokens";
const MUTE = "/page/mute";
const CALL = "Sign up / Sign in";

const p = await person();
const { page, context } = p;
const shot = (name) => page.screenshot({ path: `${shots}/visitor-${name}.png` }).catch(() => {});

// What the dock told a frame's document at its hello, as the browser reports it (the library's own listener is the
// page's; this one only records).
await context.addInitScript(() => {
    if (window.top === window) return;
    window.__told = [];
    window.addEventListener("message", (e) => {
        if (e.source === window.parent && e.data?.dock === 1 && e.data.type === "hello") window.__told.push({ account: e.data.account, supervisor: e.data.supervisor });
    });
});
// A page of the public app's that has no library: it says to the dock only what this walk tells it to.
await context.route(
    (url) => url.host === `${PUBLIC_APP}.${root}` && url.pathname === MUTE,
    (route) => route.fulfill({ status: 200, contentType: "text/html", body: '<!doctype html><title>no library</title><body><p id="bare">A page that says no hello of its own.</p><button id="press">A press</button></body>' }),
);
/** Every request Home's own host was asked to pass on to an app (`/proxy/<app>/…`): none is a visitor's. */
const proxied = [];
/** Every answer that turned the visitor away from the public app's host. */
const turnedAway = [];
context.on("request", (r) => {
    const u = new URL(r.url());
    if (u.host === `home.${root}` && u.pathname.startsWith("/proxy/")) proxied.push(`${r.method()} ${u.pathname}`.slice(0, 120));
});
context.on("response", (r) => {
    const u = new URL(r.url());
    if (u.host === `${PUBLIC_APP}.${root}` && [401, 403].includes(r.status())) turnedAway.push(`${r.status()} ${u.pathname}`.slice(0, 120));
});

const slotOf = (app) => page.evaluate((a) => window.__home.slots[a] ?? null, app);
const slotFrame = async (app) => (await page.locator(`#stage > iframe[data-app="${app}"]`).elementHandle({ timeout: T })).contentFrame();
const shown = (app, path) => page.waitForFunction(([a, at]) => window.__home.active === a && window.__home.slots[a]?.cover === "" && (at === null || window.__home.slots[a].path === at), [app, path ?? null], { timeout: T });
/** The app's place as a person has it: whether its frame is drawn and takes a press, and the dock's words over it. */
const placeOf = (app) =>
    page.evaluate((a) => {
        const frame = document.querySelector(`#stage > iframe[data-app="${a}"]`);
        const note = document.getElementById("note");
        return {
            frame: !!frame,
            drawn: !!frame && getComputedStyle(frame).visibility !== "hidden" && getComputedStyle(frame).display !== "none",
            inert: !!frame?.inert,
            note: note.hidden ? "" : note.innerText.replace(/\s+/g, " ").trim(),
            presses: note.hidden ? 0 : note.querySelectorAll("button, a").length,
            welcome: !document.getElementById("welcome").hidden,
        };
    }, app);
/** The bar's account control as a person has it. */
const control = () =>
    page.evaluate(() => {
        const me = document.getElementById("me");
        const top = document.getElementById("top").getBoundingClientRect();
        const box = me.getBoundingClientRect();
        const label = me.querySelector("b");
        return {
            text: me.innerText.replace(/\s+/g, " ").trim(),
            label: me.getAttribute("aria-label") ?? "",
            menu: me.getAttribute("aria-haspopup") === "true",
            panel: document.getElementById("panel-me").classList.contains("open"),
            visible: box.width > 0 && box.height > 0 && getComputedStyle(me).visibility !== "hidden",
            right: Math.round(window.innerWidth - box.right),
            height: Math.round(box.height),
            inBar: box.top >= top.top - 0.5 && box.bottom <= top.bottom + 0.5 && box.left >= 0,
            clipped: !!label && label.scrollWidth > label.clientWidth,
            ink: getComputedStyle(me).color,
            ground: getComputedStyle(document.getElementById("top")).backgroundColor,
        };
    });
const told = async (app) => (await slotFrame(app)).evaluate(() => window.__told ?? []);
const nobody = async (where) => {
    const account = await page.evaluate(() => window.__home.account);
    const sessions = (await context.cookies()).filter((c) => /session/i.test(c.name) && c.domain.endsWith(root.split(":")[0])).map((c) => `${c.name}@${c.domain}`);
    check(account === null, `${where}: the dock is signed in as ${account}`);
    return sessions;
};

await step(p, `A VISITOR, WITH NO COOKIE, AT THE DOCK: the welcome, with "Sign in" and a way to the apps; the bar's account control is the call "${CALL}" and not a menu; no app is framed and nothing was asked through the dock's own host`, async () => {
    check((await context.cookies()).length === 0, `the browser holds cookies: ${(await context.cookies()).map((c) => c.name).join(", ")}`);
    await page.goto(`${HOME}/`);
    await page.waitForFunction(() => window.__home && window.__home.account === null && !document.getElementById("welcome").hidden, null, { timeout: T });
    await nobody("at the welcome");
    check((await page.locator('#welcome [data-do="sign-in"]:visible').count()) === 1 && (await page.locator('#welcome [data-do="welcome-store"]:visible').count()) === 1, "the welcome does not offer Sign in and the way to the apps");
    const c = await control();
    // FAULT CAUGHT: a visitor is shown the account's menu.
    check(c.visible && c.text === CALL && c.label === CALL && !c.menu, `a visitor's account control is not the call to sign up or sign in: ${JSON.stringify(c)}`);
    check((await page.locator("#stage iframe").count()) === 0, "a frame was made at the welcome");
    check(proxied.length === 0, `asked through the dock's own host: ${proxied.join("; ")}`);
    await shot("1-welcome");
    return `the welcome's presses: ${(await page.locator("#welcome button:visible").allInnerTexts()).join(" | ")}; the bar: "${c.text}"`;
});

await step(p, `THE WELCOME'S WAY TO THE APPS FRAMES THE STORE: @${PUBLIC_APP}'s page comes up in a slot, shown only when it has said hello with the word of its load; it is TOLD THAT NOBODY IS SIGNED IN and that no supervisor carries its calls; it draws its own cards; the node turned the visitor away from nothing of it and the dock asked nothing through its own host`, async () => {
    await page.click('#welcome [data-do="welcome-store"]');
    await shown(PUBLIC_APP, "/");
    check(new URL(page.url()).pathname === `/@${PUBLIC_APP}/`, `the tab is at ${page.url()}`);
    const slot = await slotOf(PUBLIC_APP);
    check(slot.greeted === true && slot.loads === 1, `the slot: ${JSON.stringify(slot)}`);
    const f = await slotFrame(PUBLIC_APP);
    check(new URL(f.url()).host === `${PUBLIC_APP}.${root}`, `the frame holds ${f.url()}`);
    for (const end = Date.now() + 5000; (await told(PUBLIC_APP)).length < 1 && Date.now() < end; ) await page.waitForTimeout(100);
    const said = await told(PUBLIC_APP);
    // FAULT CAUGHT: a visitor's page is given a user.
    check(said.length >= 1 && said.every((h) => h.account === null), `A VISITOR'S PAGE WAS GIVEN A USER: the dock's hello said ${JSON.stringify(said)}`);
    check(said.every((h) => h.supervisor === false), `a visitor's page was told a supervisor carries its calls: ${JSON.stringify(said)}`);
    await f.locator(`[data-testid="app-card"][data-app="${LISTED}"]`).waitFor({ timeout: T });
    const cards = await f.locator('[data-testid="app-card"]').evaluateAll((all) => all.map((c) => c.dataset.app));
    const place = await placeOf(PUBLIC_APP);
    check(place.drawn && !place.inert && !place.note && !place.welcome, `the store's place: ${JSON.stringify(place)}`);
    const c = await control();
    check(c.text === CALL && !c.menu, `with an app in front the account control is ${JSON.stringify(c)}`);
    check(turnedAway.length === 0, `the node turned the visitor away: ${turnedAway.join("; ")}`);
    check(proxied.length === 0, `asked through the dock's own host: ${proxied.join("; ")}`);
    await nobody("with the store framed");
    await shot("2-store");
    return `cards: ${cards.join(", ")}; the hello: ${JSON.stringify(said[0])}`;
});

await step(p, `A CARD LEADS TO THE APP'S PAGE, in the store's slot: the tab's address names it (/@${PUBLIC_APP}/app/${LISTED}), the page is greeted there and told nobody, and to add the app it says to sign in`, async () => {
    const f = await slotFrame(PUBLIC_APP);
    await f.locator(`[data-testid="app-card"][data-app="${LISTED}"]`).click();
    await page.waitForFunction((at) => `${location.pathname}` === at, `/@${PUBLIC_APP}/app/${LISTED}`, { timeout: T });
    await shown(PUBLIC_APP, null);
    const g = await slotFrame(PUBLIC_APP);
    await g.locator(`[data-testid="app-page"][data-app="${LISTED}"]`).waitFor({ timeout: T });
    check((await g.locator('[data-testid="sign-in-to-add"]').count()) === 1 && (await g.locator('[data-testid="add-app"], [data-testid="in-dock"]').count()) === 0, "the app's page offers a visitor more than signing in");
    const said = await told(PUBLIC_APP);
    check(said.every((h) => h.account === null && h.supervisor === false), `A VISITOR'S PAGE WAS GIVEN A USER: ${JSON.stringify(said)}`);
    check(proxied.length === 0, `asked through the dock's own host: ${proxied.join("; ")}`);
    await shot("3-app-page");
    return (await g.locator('[data-testid="app-page"]').innerText()).replace(/\s+/g, " ").slice(0, 100);
});

await step(p, `THAT ADDRESS, LOADED BY ITSELF (${PUBLIC_PAGE}): no welcome first; the page is framed, greeted at the path the address names, told nobody; and the network's button leads back to the welcome`, async () => {
    await page.goto(`${HOME}/@${PUBLIC_APP}${PUBLIC_PAGE}`);
    await page.waitForFunction(() => window.__home && window.__home.account === null, null, { timeout: T });
    await shown(PUBLIC_APP, PUBLIC_PAGE);
    const place = await placeOf(PUBLIC_APP);
    check(place.drawn && !place.inert && !place.welcome && !place.note, `the place: ${JSON.stringify(place)}`);
    for (const end = Date.now() + 5000; (await told(PUBLIC_APP)).length < 1 && Date.now() < end; ) await page.waitForTimeout(100);
    const said = await told(PUBLIC_APP);
    check(said.length >= 1 && said.every((h) => h.account === null && h.supervisor === false), `A VISITOR'S PAGE WAS GIVEN A USER: ${JSON.stringify(said)}`);
    check(proxied.length === 0, `asked through the dock's own host: ${proxied.join("; ")}`);
    await page.click("#net");
    await page.waitForFunction(() => !document.getElementById("welcome").hidden && location.pathname === "/", null, { timeout: T });
    check((await page.evaluate(() => window.__home.active ?? null)) === null, "the app is still in front at the welcome");
    await page.goBack();
    await shown(PUBLIC_APP, null);
    return `the slot: ${JSON.stringify(await slotOf(PUBLIC_APP))}`;
});

await step(p, `A PAGE THAT SAYS NO HELLO IS NOT SHOWN TO A VISITOR EITHER: a page of @${PUBLIC_APP}'s with no library (${MUTE}) is not drawn and takes no press, and is told nothing; a hello with NO word and one with a MADE-UP word lift nothing; when the wait runs out the dock says so in its own line, which has no press of its own and points to "${CALL}"`, async () => {
    await page.goto(`${HOME}/@${PUBLIC_APP}${MUTE}`);
    await page.waitForFunction((a) => !!window.__home?.slots[a] && window.__home.slots[a].loads === 1, PUBLIC_APP, { timeout: T });
    const f = await slotFrame(PUBLIC_APP);
    await f.waitForSelector("#bare", { state: "attached", timeout: T });
    const notShown = async (what) => {
        await page.waitForTimeout(300);
        const place = await placeOf(PUBLIC_APP);
        const slot = await slotOf(PUBLIC_APP);
        // FAULT CAUGHT: a visitor's frame is shown without the hello that carries the word of its load.
        check(place.frame && !place.drawn && place.inert && slot.cover !== "" && slot.greeted !== true, `${what}, A VISITOR'S FRAME IS SHOWN WITHOUT ITS HELLO: ${JSON.stringify({ place, slot })}`);
        const said = await f.evaluate(() => window.__told);
        check(said.length === 0, `${what}, the page was told who is signed in: ${JSON.stringify(said)}`);
        const hit = await page.evaluate(() => {
            const box = document.getElementById("stage").getBoundingClientRect();
            const at = document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2);
            return at instanceof HTMLIFrameElement ? "the frame" : (at?.id ?? at?.tagName ?? "");
        });
        check(hit !== "the frame", `${what}, a press in the app's place lands on the frame`);
        return place;
    };
    await notShown("before any hello");
    await f.evaluate(() => window.parent.postMessage({ dock: 1, type: "hello", path: `${location.pathname}${location.search}${location.hash}` }, "*"));
    await notShown("after a hello with NO word");
    await f.evaluate((word) => window.parent.postMessage({ dock: 1, type: "hello", word, path: `${location.pathname}${location.search}${location.hash}` }, "*"), "0".repeat(48));
    await notShown("after a hello with a made-up word");
    await page.waitForFunction((a) => window.__home.slots[a]?.cover === "silent", PUBLIC_APP, { timeout: 10000 });
    const place = await notShown("when the wait ran out");
    check(/did not open here for somebody who is not signed in/.test(place.note) && place.note.includes(CALL) && place.presses === 0, `the dock's line: ${JSON.stringify(place)}`);
    await shot("4-no-hello");
    return `the dock's line: "${place.note}"`;
});

await step(p, `AN APP THAT IS NOT PUBLIC (@${GATED_APP}): the node sends its frame to the sign-in page, which says no hello; nothing of it is drawn, the dock's line is over its place with no press of its own, and the one call is the bar's`, async () => {
    await page.goto(`${HOME}/@${GATED_APP}/`);
    await page.waitForFunction((a) => window.__home?.slots[a]?.cover === "silent", GATED_APP, { timeout: 20000 });
    const place = await placeOf(GATED_APP);
    check(place.frame && !place.drawn && place.inert && !place.welcome, `the place: ${JSON.stringify(place)}`);
    check(/did not open here for somebody who is not signed in/.test(place.note) && place.presses === 0, `the dock's line: ${JSON.stringify(place)}`);
    const f = await slotFrame(GATED_APP);
    const held = new URL(f.url() || "about:blank");
    const c = await control();
    check(c.text === CALL && !c.menu && c.visible, `the account control: ${JSON.stringify(c)}`);
    check((await page.locator('#stage button:visible, #note button:visible, #note a:visible').count()) === 0, "a second call to sign in was put in the app's place");
    check(proxied.length === 0, `asked through the dock's own host: ${proxied.join("; ")}`);
    await nobody(`at @${GATED_APP}`);
    await shot("5-not-public");
    return `the frame holds ${held.host}${held.pathname} (not drawn); the dock's line: "${place.note}"`;
});

/** The control's box in each of the four looks, with the app's page of the store in front. */
const looks = async () => {
    const out = {};
    for (const [name, width, scheme] of [["wide light", 1280, "light"], ["wide dark", 1280, "dark"], ["narrow light", 390, "light"], ["narrow dark", 390, "dark"]]) {
        await page.emulateMedia({ colorScheme: scheme });
        await page.setViewportSize({ width, height: 844 });
        await page.waitForFunction((w) => document.body.dataset.width === w, width < 600 ? "narrow" : "wide", { timeout: T }).catch(() => undefined);
        await page.waitForTimeout(250);
        out[name] = await control();
        await shot(`bar-${name.replace(" ", "-")}-${out[name].menu ? "menu" : "call"}`);
    }
    await page.emulateMedia({ colorScheme: "light" });
    await page.setViewportSize({ width: 1280, height: 900 });
    await page.waitForTimeout(250);
    return out;
};
let callLooks;

await step(p, `THE BAR'S CALL, WITH A PUBLIC APP IN FRONT, wide and narrow, light and dark: "${CALL}" is whole, inside the bar, at its right end, as tall as the bar's controls (32 wide, 44 narrow), in ink that differs from its ground; A PRESS OPENS NO MENU and leaves for the network's sign-in, with this address to come back to`, async () => {
    await page.goto(`${HOME}/@${PUBLIC_APP}${PUBLIC_PAGE}`);
    await shown(PUBLIC_APP, PUBLIC_PAGE);
    callLooks = await looks();
    for (const [name, c] of Object.entries(callLooks)) {
        // FAULT CAUGHT: a visitor is shown the account's menu.
        check(c.text === CALL && !c.menu && !c.panel, `${name}: A VISITOR IS SHOWN THE ACCOUNT'S MENU, or not the call: ${JSON.stringify(c)}`);
        check(c.visible && c.inBar && !c.clipped && c.right >= 0 && c.right <= 16 && c.height === (name.startsWith("narrow") ? 44 : 32) && c.ink !== c.ground, `${name}: the call's box: ${JSON.stringify(c)}`);
    }
    check(callLooks["wide light"].ink !== callLooks["wide dark"].ink, `the call's ink is the same in light and dark: ${callLooks["wide light"].ink}`);
    await page.click("#me");
    const went = await page.waitForURL((u) => u.host === `supervisor.${root}` && u.pathname === "/sign-in.html", { timeout: 20000 }).then(() => true, () => false);
    if (!went) {
        const c = await control();
        // FAULT CAUGHT: a press on the call opens the account's panel for a visitor.
        check(!c.panel, `A VISITOR IS SHOWN THE ACCOUNT'S MENU: the press opened the account's panel: "${(await page.locator("#panel-me").innerText()).replace(/\s+/g, " ").slice(0, 120)}"`);
        check(false, `the press on the call did not lead to the sign-in page: the tab is at ${page.url()}`);
    }
    const at = new URL(page.url());
    check(at.searchParams.get("app") === "home" && at.searchParams.get("path") === `/@${PUBLIC_APP}${PUBLIC_PAGE}`, `the sign-in page was opened at ${page.url()}`);
    return `the call's boxes: ${Object.entries(callLooks).map(([n, c]) => `${n} ${c.height}px, ${c.right}px from the right`).join("; ")}; the press led to ${at.host}${at.pathname}?app=${at.searchParams.get("app")}&path=${at.searchParams.get("path")}`;
});

await step(p, `SIGNED UP FROM THERE (${A}): the same spot is now the ACCOUNT'S MENU: it names @${A}, a press opens the account's panel; in each of the four looks it ends where the call ended`, async () => {
    p.arrived = undefined;
    await carryOn(p, A, async () => p.arrived !== undefined && new URL(page.url()).host === `home.${root}` && (await page.evaluate((a) => window.__home?.account === a, A).catch(() => false)), 120000);
    await page.goto(`${HOME}/@${PUBLIC_APP}${PUBLIC_PAGE}`);
    await shown(PUBLIC_APP, null);
    const menu = await looks();
    for (const [name, c] of Object.entries(menu)) {
        check(c.menu && c.text !== CALL && c.label.includes(A), `${name}: signed in, the account control is ${JSON.stringify(c)}`);
        check(c.visible && c.inBar && Math.abs(c.right - callLooks[name].right) <= 1 && c.height === callLooks[name].height, `${name}: the menu's box ${JSON.stringify(c)} is not where the call was ${JSON.stringify(callLooks[name])}`);
    }
    await page.click("#me");
    await page.waitForSelector("#panel-me.open", { timeout: T });
    check((await page.locator("#panel-me.open").innerText()).includes(A), "the account's panel does not name the account");
    await shot("6-menu");
    return `the menu's boxes: ${Object.entries(menu).map(([n, c]) => `${n} ${c.height}px, ${c.right}px from the right`).join("; ")}`;
});

await step(p, `SIGNED OUT, A VISITOR AGAIN at the store's page of an app; SIGNED IN FROM THE BAR'S CALL: the tab is back at that address, the spot is ${A}'s menu, and THE APP'S PAGE IS LOADED ANEW AND TOLD THE ACCOUNT: it no longer says to sign in`, async () => {
    await page.locator('#panel-me.open [data-do="sign-out"]:visible').first().click({ timeout: T });
    const out = async () => new URL(page.url()).host === `home.${root}` && (await page.evaluate(() => window.__home && window.__home.account === null).catch(() => false));
    await carryOn(p, "", out, 60000).catch(async () => check(await out(), `signing out did not end at the dock as nobody: ${page.url()}`));
    await page.goto(`${HOME}/@${PUBLIC_APP}${PUBLIC_PAGE}`);
    await page.waitForFunction(() => window.__home && window.__home.account === null, null, { timeout: T });
    await shown(PUBLIC_APP, PUBLIC_PAGE);
    const before = await slotFrame(PUBLIC_APP);
    await before.locator('[data-testid="sign-in-to-add"]').waitFor({ timeout: T });
    const saidBefore = await told(PUBLIC_APP);
    check(saidBefore.length >= 1 && saidBefore.every((h) => h.account === null && h.supervisor === false), `signed out, A VISITOR'S PAGE WAS GIVEN A USER: ${JSON.stringify(saidBefore)}`);
    const c = await control();
    check(c.text === CALL && !c.menu, `signed out, the account control is ${JSON.stringify(c)}`);
    await before.evaluate(() => (window.__visitorDocument = true));
    await Promise.all([page.waitForURL((u) => u.host === `supervisor.${root}`, { timeout: T }), page.click("#me")]);
    const back = async () => new URL(page.url()).host === `home.${root}` && (await page.evaluate((a) => window.__home?.account === a, A).catch(() => false));
    await carryOn(p, A, back, 90000);
    check(`${new URL(page.url()).pathname}` === `/@${PUBLIC_APP}${PUBLIC_PAGE}`, `signed in, the tab is at ${page.url()}`);
    await shown(PUBLIC_APP, null);
    const after = await slotFrame(PUBLIC_APP);
    check((await after.evaluate(() => window.__visitorDocument === true)) === false, "the app's page is the visitor's document still");
    for (const end = Date.now() + 5000; (await told(PUBLIC_APP)).length < 1 && Date.now() < end; ) await page.waitForTimeout(100);
    const said = await told(PUBLIC_APP);
    check(said.length >= 1 && said.every((h) => h.account === A && h.supervisor === true), `signed in, the app's page was told ${JSON.stringify(said)}`);
    await after.locator('[data-testid="add-app"], [data-testid="in-dock"]').first().waitFor({ timeout: T });
    check((await after.locator('[data-testid="sign-in-to-add"]').count()) === 0, "signed in, the app's page still says to sign in");
    const now = await control();
    check(now.menu && now.label.includes(A) && Math.abs(now.right - callLooks["wide light"].right) <= 1, `signed in, the account control is ${JSON.stringify(now)}`);
    await shot("7-signed-in");
    return `back at ${new URL(page.url()).pathname}; the page was told ${JSON.stringify(said[0])}; it now offers "${(await after.locator('[data-testid="app-actions"]').innerText()).replace(/\s+/g, " ").slice(0, 60)}"`;
});

await done();
