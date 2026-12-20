// SOMEBODY WHO IS NOT SIGNED IN, AT THE PLACE OF AN APP THAT IS NOT PUBLIC, IS TAKEN TO SIGN IN BY THE DOCK: the half
// of it that needs no account and no passkey, so that it is walked in WebKit as well as in Chromium (visitor.mjs,
// which also signs in and comes back, needs a virtual passkey device, and only Chromium has one).
//
// The rule (Home `main.ts` `sendVisitor`, `signInAsked`; `arrive.ts` `signInAsksTab`, `visitorRound`; README
// "Somebody who is not signed in"; the owner, 2026-12-19): the node sends the frame of an app that answers only
// somebody to the network's sign-in page; that page, framed by the dock, asks the dock for the tab; heard from the
// slot's own frame window at that page's own origin, for a visitor and the app in front, the dock starts the bar's
// own round itself, at once, with the tab's own address to come back to. ONCE FOR A PLACE: back there still nobody,
// the dock's line and no second round; asked for again, the round again. Silence alone starts no round.
//
//   a page with no hello   (a page of a public app's, which the walk serves with no library) the dock's line when
//                          the wait runs out, and nobody taken: not by silence, not by the sign-in page's words
//                          said by that page (another origin), not by those words said at the sign-in page's
//                          origin by a window that is not the slot's own frame
//   at the gated place     the tab arrives at the network's sign-in page, asked for `home`, to come back to the
//                          place; nothing was pressed; the sign-in page asked from the slot's own frame; the dock
//                          said it was taking them there before the wait for a hello ran out, and never its line
//   Back                   at the place, nobody: the dock's line at once, no second round (held for longer than the
//                          dock's wait), no press of its own; the bar's control is the call; nothing is kept
//   a reload               the round again; Back: the line again
//   the same page asks     a second asking from the same document takes nobody
//   again
//   the welcome in front   the app's own answer is held back by the walk until the visitor is at the welcome: the
//                          sign-in page asks behind the welcome and nobody is taken anywhere (one press, on the
//                          network's button: run the press probe first in WebKit); back at its place, the dock
//                          takes them
//   the tab did not leave  the round's navigation is answered with "no content" by the walk; the dock says it is
//                          on its way; at the event a browser sends a page it shows again as it was (sent by the
//                          walk), the dock's line, nothing kept, nobody taken again
//
// THE IDENTITY GATE MUST BE ON (a chain made by tools/page-load/boot-chain.sh has it on): looked at first, as
// visitor.mjs looks. PUBLIC_APP (default `appstore`) is public; GATED_APP (default `tokens`) is not.
//
//   PSIBASE_HOST=<the network's name> NODE_EXTRA_CA_CERTS=<ca.pem> [WALK_BROWSER=webkit] node visitor-taken.mjs <port>
//
// Run from a directory that holds lib.mjs and node_modules/playwright-core. It changes nothing of the chain.
// Playwright's WebKit is not Safari.
import { ENGINE, HOME, T, browser, check, dockEars, done, originOf, root, shots, step } from "./lib.mjs";

const PUBLIC_APP = process.env.PUBLIC_APP ?? "appstore";
const GATED_APP = process.env.GATED_APP ?? "tokens";
const MUTE = "/page/mute";
const CALL = "Sign up / Sign in";
const PLACE = `/@${GATED_APP}/`;
const SIGN_IN_ORIGIN = `https://supervisor.${root}`;
const SIGN_IN = (u) => u.host === `supervisor.${root}` && u.pathname === "/sign-in.html";
/** The sign-in page's own words to the dock (Supervisor `sign-in/in-dock.ts` `leave`), for a window of the walk's choosing to say. */
const ASK = { dock: 1, type: "account", want: "go", href: `${SIGN_IN_ORIGIN}/sign-in.html?app=${GATED_APP}&path=/` };

{
    const probe = await browser.newContext();
    const asked = await probe.newPage();
    const reply = await asked.goto(`${originOf(GATED_APP)}/`, { waitUntil: "domcontentloaded" }).catch(() => null);
    const at = new URL(asked.url());
    const on = reply?.status() === 401 || reply?.status() === 403 || at.pathname === "/common/enter" || SIGN_IN(at);
    await probe.close();
    if (!on) {
        console.error(`NOT RUN: the identity gate is OFF on this chain, or @${GATED_APP} is public (a browser with no cookie was served its page: ${reply?.status() ?? "no answer"} at ${at.host}${at.pathname}). Name with GATED_APP an app that is not public.`);
        process.exit(2);
    }
}

const context = await browser.newContext({ viewport: { width: 1280, height: 900 } });
await dockEars(context);
// (What the tab itself heard, told to the walk as it happens: every press a top document took, every line the dock
// put over an app's place with the cover of the slot in front at that moment, and every asking for the tab the
// dock's document was sent, with the origin the browser reports and the slot whose own frame window sent it. As in
// visitor.mjs.)
const heard = [];
await context.exposeBinding("__walkHeard", (_source, what) => void heard.push(what));
await context.addInitScript(() => {
    if (window.top !== window) return;
    window.addEventListener("pointerdown", (e) => window.__walkHeard?.({ press: window.location.host, on: e.target?.id || e.target?.tagName || "" }), true);
    if (!window.location.host.startsWith("home.")) return;
    window.addEventListener("pageshow", (e) => void (e.persisted && (window.__restored = true)));
    window.addEventListener(
        "message",
        (e) => {
            const m = e.data;
            if (!m || m.dock !== 1 || m.type !== "account" || m.want !== "go") return;
            let slot = null;
            for (const f of document.querySelectorAll("#stage > iframe")) if (f.contentWindow === e.source) slot = f.dataset.app ?? "";
            window.__walkHeard?.({ asksTab: e.origin, slot });
        },
        true,
    );
    const watch = () => {
        const note = document.getElementById("note");
        if (!note) return;
        const say = () => {
            const front = window.__home?.active;
            if (!note.hidden) window.__walkHeard?.({ note: note.innerText.replace(/\s+/g, " ").trim(), presses: note.querySelectorAll("button, a").length, at: window.location.pathname, cover: front ? (window.__home.slots?.[front]?.cover ?? null) : null });
        };
        new MutationObserver(say).observe(note, { childList: true, subtree: true, attributes: true, characterData: true });
        say();
    };
    if (document.readyState === "loading") window.addEventListener("DOMContentLoaded", watch);
    else watch();
});
// A page of the public app's that has no library: it says to the dock only what this walk tells it to.
await context.route(
    (url) => url.host === `${PUBLIC_APP}.${root}` && url.pathname === MUTE,
    (route) => route.fulfill({ status: 200, contentType: "text/html", body: '<!doctype html><title>no library</title><body><p id="bare">A page that says no hello of its own.</p></body>' }),
);
const page = await context.newPage();
const p = { context, page, log: [], navigations: [] };
page.on("console", (m) => p.log.push(`[console.${m.type()}] ${m.text().slice(0, 300)}`));
page.on("pageerror", (e) => p.log.push(`[pageerror] ${e.message.slice(0, 300)}`));
const shot = (name) => page.screenshot({ path: `${shots}/taken-${ENGINE}-${name}.png` }).catch(() => {});
const slotFrame = async (app) => (await page.locator(`#stage > iframe[data-app="${app}"]`).elementHandle({ timeout: T })).contentFrame();
const placeOf = (app) =>
    page.evaluate((a) => {
        const frame = document.querySelector(`#stage > iframe[data-app="${a}"]`);
        const note = document.getElementById("note");
        const me = document.getElementById("me");
        return {
            frame: !!frame,
            drawn: !!frame && getComputedStyle(frame).visibility !== "hidden" && getComputedStyle(frame).display !== "none",
            inert: !!frame?.inert,
            note: note.hidden ? "" : note.innerText.replace(/\s+/g, " ").trim(),
            presses: note.hidden ? 0 : note.querySelectorAll("button, a").length,
            call: me?.innerText.replace(/\s+/g, " ").trim() ?? "",
            kept: sessionStorage.getItem("psibase-home-visitor-sent"),
        };
    }, app);

const taken = async (from, where, atOnce = true) => {
    await page.waitForURL(SIGN_IN, { timeout: 20000 }).catch(() => undefined);
    const at = new URL(page.url());
    // FAULT CAUGHT: the dock leaves a visitor at its line (the round is not started).
    check(SIGN_IN(at), `${where}: THE DOCK DID NOT TAKE THE VISITOR TO THE SIGN-IN PAGE: the tab is at ${page.url().slice(0, 120)}`);
    // FAULT CAUGHT: the place to come back to is not the dock's own address for the app's place.
    check(at.searchParams.get("app") === "home" && at.searchParams.get("path") === PLACE && at.searchParams.get("asked") === "1", `${where}: the sign-in page was opened at ${page.url().slice(0, 200)}`);
    const since = heard.slice(from);
    const presses = since.filter((h) => h.press !== undefined);
    check(presses.length === 0, `${where}: something was pressed on the way: ${JSON.stringify(presses)}`);
    if (atOnce) {
        const asks = since.filter((h) => h.asksTab !== undefined);
        check(asks.some((a) => a.asksTab === SIGN_IN_ORIGIN && a.slot === GATED_APP), `${where}: the sign-in page did not ask the dock for the tab from @${GATED_APP}'s own frame: ${JSON.stringify(asks)}`);
    }
    const notes = since.filter((h) => h.note !== undefined);
    const going = notes.filter((n) => /opens for somebody who is signed in\. Taking you to the sign-in page\./.test(n.note));
    check(going.length > 0, `${where}: the dock did not say it was taking them to sign in: ${JSON.stringify(notes)}`);
    check(notes.every((n) => n.presses === 0 && !/did not open here/.test(n.note)), `${where}: the dock's lines on the way: ${JSON.stringify(notes)}`);
    // FAULT CAUGHT: the dock waits to hear nothing from the app (the whole wait for a hello) before it takes them.
    if (atOnce) check(going[0].cover !== "silent", `${where}: THE DOCK TOOK THEM ONLY WHEN THE WAIT FOR A HELLO RAN OUT: ${JSON.stringify(going[0])}`);
    // (The sign-in page is the network's own, with its form: not a page of the app's, and not the dock.)
    await page.locator("#view-welcome:not([hidden]) #start-name").waitFor({ state: "visible", timeout: T }).catch(() => undefined);
    check(await page.locator("#view-welcome:not([hidden]) #start-name").isVisible().catch(() => false), `${where}: the sign-in page shows no form to log in`);
};
const atTheLine = async (where) => {
    const first = await page
        .waitForFunction(
            (a) => {
                const note = document.getElementById("note");
                if (window.__home?.account !== null || !note || note.hidden || !/did not open here/.test(note.innerText)) return false;
                return { cover: window.__home.slots?.[a]?.cover ?? null, restored: !!window.__restored };
            },
            GATED_APP,
            { timeout: 15000 },
        )
        .then((seen) => seen.jsonValue())
        .catch(() => null);
    if (first === null) {
        const gone = new URL(page.url());
        // FAULT CAUGHT: back from the sign-in page the dock sends the visitor there again (a tab Back cannot leave).
        check(gone.host === `home.${root}` && `${gone.pathname}${gone.search}` === PLACE, `${where}: THE VISITOR WAS TAKEN AWAY AGAIN: the tab is at ${page.url().slice(0, 120)}`);
        check(false, `${where}: the dock's line never came over the place`);
    }
    // FAULT CAUGHT: back as nobody, the place is blank until the wait for a hello runs out.
    check(first.cover !== "silent" || first.restored, `${where}: THE DOCK'S LINE CAME ONLY WHEN THE WAIT FOR A HELLO RAN OUT: ${JSON.stringify(first)}`);
    await page.waitForFunction((a) => window.__home?.account === null && window.__home.slots?.[a]?.cover === "silent", GATED_APP, { timeout: 20000 });
    await page.waitForTimeout(4000);
    const at = new URL(page.url());
    // FAULT CAUGHT: back from the sign-in page the dock sends the visitor there again (a tab Back cannot leave).
    check(at.host === `home.${root}` && `${at.pathname}${at.search}` === PLACE, `${where}: THE VISITOR WAS TAKEN AWAY AGAIN: the tab is at ${page.url().slice(0, 120)}`);
    const spot = await placeOf(GATED_APP);
    check(spot.frame && !spot.drawn && spot.inert, `${where}: the place: ${JSON.stringify(spot)}`);
    check(/did not open here for somebody who is not signed in/.test(spot.note) && spot.note.includes(CALL) && spot.presses === 0, `${where}: the dock's line: ${JSON.stringify(spot)}`);
    check(spot.call === CALL, `${where}: the bar's account control: ${JSON.stringify(spot.call)}`);
    check(spot.kept === null, `${where}: what the dock kept of having taken them is still kept`);
    return { ...spot, restored: first.restored };
};
const notTaken = async (place, from, where) => {
    await page.waitForTimeout(1500);
    const at = new URL(page.url());
    check(at.host === `home.${root}` && `${at.pathname}${at.search}` === place, `${where}: THE VISITOR WAS TAKEN AWAY: the tab is at ${page.url().slice(0, 140)}`);
    const said = heard.slice(from).filter((h) => h.note !== undefined && /Taking you to the sign-in page/.test(h.note));
    check(said.length === 0, `${where}: the dock said it was taking them to sign in: ${JSON.stringify(said)}`);
    check((await page.evaluate(() => sessionStorage.getItem("psibase-home-visitor-sent"))) === null, `${where}: the dock kept a record of having taken them`);
};

await step(p, `${ENGINE}: A PAGE THAT ONLY SAYS NO HELLO (a page of @${PUBLIC_APP}'s with no library) TAKES NOBODY ANYWHERE: the dock's line when the wait runs out, and no round from silence, none from the sign-in page's own words said by that page (another origin), none from those words said at the sign-in page's origin by a window that is not the slot's own frame, none from them said by the slot's own frame once it has gone elsewhere by itself`, async () => {
    const from = heard.length;
    const place = `/@${PUBLIC_APP}${MUTE}`;
    await page.goto(`${HOME}${place}`);
    await page.waitForFunction((a) => window.__home?.account === null && window.__home.slots?.[a]?.cover === "silent", PUBLIC_APP, { timeout: 20000 }).catch(() => undefined);
    // FAULT CAUGHT: a page that only says no hello has the visitor taken to sign in (the round is started from silence).
    await notTaken(place, from, "a page that says no hello, after the wait");
    const f = await slotFrame(PUBLIC_APP);
    await f.waitForSelector("#bare", { state: "attached", timeout: T });
    const spot = await placeOf(PUBLIC_APP);
    check(spot.frame && !spot.drawn && spot.inert, `the place: ${JSON.stringify(spot)}`);
    check(/did not open here for somebody who is not signed in/.test(spot.note) && spot.note.includes(CALL) && spot.presses === 0, `the dock's line: ${JSON.stringify(spot)}`);
    const fromPage = heard.length;
    await f.evaluate((ask) => window.parent.postMessage(ask, "*"), ASK);
    // FAULT CAUGHT: the dock takes those words from any origin (the origin is not held).
    await notTaken(place, from, "the sign-in page's words from the app's own page");
    const saidByPage = heard.slice(fromPage).filter((h) => h.asksTab !== undefined);
    check(saidByPage.length === 1 && saidByPage[0].asksTab === originOf(PUBLIC_APP) && saidByPage[0].slot === PUBLIC_APP, `the walk's own message was not what the dock was sent: ${JSON.stringify(saidByPage)}`);
    // (A window of the sign-in page's origin that is no slot's own frame: one the dock's document holds for another
    // purpose, or, where none is left, one the walk puts there.)
    let other = page.frames().find((fr) => fr.parentFrame() === page.mainFrame() && fr.url().startsWith(`${SIGN_IN_ORIGIN}/`));
    const whose = other ? `the dock's own frame of ${other.url().slice(SIGN_IN_ORIGIN.length).split("?")[0]}` : "a frame the walk put in the dock's document";
    if (!other) {
        await page.evaluate((src) => {
            const frame = document.createElement("iframe");
            frame.id = "walk-other";
            frame.hidden = true;
            frame.src = src;
            document.body.append(frame);
        }, `${SIGN_IN_ORIGIN}/signed-in.html`);
        other = await (await page.locator("#walk-other").elementHandle({ timeout: T })).contentFrame();
        await other.waitForURL((u) => u.origin === SIGN_IN_ORIGIN, { timeout: T });
        await other.waitForLoadState("domcontentloaded");
    }
    // (Where that window is, as its own document says it.)
    const otherAt = await other.evaluate(() => window.location.origin);
    check(otherAt === SIGN_IN_ORIGIN, `the other window is at ${otherAt}, not at the sign-in page's origin`);
    const fromOther = heard.length;
    await other.evaluate((ask) => window.parent.postMessage(ask, "*"), ASK);
    // FAULT CAUGHT: the dock takes those words from any window (the slot's own frame window is not held).
    await notTaken(place, from, "the sign-in page's words from a window that is no slot's");
    const saidByOther = heard.slice(fromOther).filter((h) => h.asksTab !== undefined);
    check(saidByOther.length === 1 && saidByOther[0].asksTab === SIGN_IN_ORIGIN && saidByOther[0].slot === null, `the walk's own message was not what the dock was sent: ${JSON.stringify(saidByOther)}`);
    await shot("0-no-hello");
    // A PAGE THE DOCK DID NOT LOAD HAS NO SAY: this page sends its own frame to another page of the sign-in page's
    // origin (one that asks for nothing); once the dock has seen that load, the sign-in page's words from the slot's
    // own frame window, at that origin, take nobody.
    await f.evaluate((to) => window.location.replace(to), `${SIGN_IN_ORIGIN}/signed-in.html`);
    await page.waitForFunction((a) => window.__home.slots[a]?.cover === "left", PUBLIC_APP, { timeout: 20000 });
    const gone = await slotFrame(PUBLIC_APP);
    const goneAt = await gone.evaluate(() => window.location.origin);
    check(goneAt === SIGN_IN_ORIGIN, `the frame that went elsewhere is at ${goneAt}, not at the sign-in page's origin`);
    const fromGone = heard.length;
    await gone.evaluate((ask) => window.parent.postMessage(ask, "*"), ASK);
    // FAULT CAUGHT: a page the dock did not load, at the sign-in page's origin, has the visitor taken to sign in.
    await notTaken(place, from, "the sign-in page's words from a page the dock did not load");
    const saidByGone = heard.slice(fromGone).filter((h) => h.asksTab !== undefined);
    check(saidByGone.length === 1 && saidByGone[0].asksTab === SIGN_IN_ORIGIN && saidByGone[0].slot === PUBLIC_APP, `the walk's own message was not what the dock was sent: ${JSON.stringify(saidByGone)}`);
    return `the dock's line: "${spot.note}"; nobody taken: not by silence, not by the words from ${originOf(PUBLIC_APP)}, not by the words from ${whose}, not by the words from the slot's own frame once it had gone elsewhere by itself`;
});

await step(p, `${ENGINE}: NOBODY SIGNED IN, AT /@${GATED_APP}/: the sign-in page asks from the slot's own frame, and the dock takes the tab to the network's sign-in page itself, at once (before the wait for a hello runs out), with no press, by the bar's own round, with the place to come back to`, async () => {
    const from = heard.length;
    await page.goto(`${HOME}${PLACE}`);
    await taken(from, "at the place");
    await shot("1-sign-in");
    return `the tab is at ${new URL(page.url()).host}/sign-in.html?app=home&path=${PLACE}`;
});

await step(p, `${ENGINE}: BACK FROM THERE, nobody still: no second round; the dock's line is over the place at once, with no press of its own, the bar's control is the call, and nothing is kept; the same document asking a second time takes nobody`, async () => {
    await page.goBack();
    const spot = await atTheLine("back at the place");
    await shot("2-line");
    // THE SAME DOCUMENT ASKS A SECOND TIME (the walk has the sign-in page in the slot's frame say its words again):
    // ruled on once for a frame, it takes nobody. (The record was taken when the line was shown: a second ruling
    // would start a round.)
    const twice = heard.length;
    await (await slotFrame(GATED_APP)).evaluate((ask) => window.parent.postMessage(ask, "*"), ASK);
    // FAULT CAUGHT: a second asking from the same document takes the visitor away after all.
    await notTaken(PLACE, twice, "the sign-in page asking a second time");
    const saidTwice = heard.slice(twice).filter((h) => h.asksTab !== undefined);
    check(saidTwice.length === 1 && saidTwice[0].asksTab === SIGN_IN_ORIGIN && saidTwice[0].slot === GATED_APP, `the walk's own message was not what the dock was sent: ${JSON.stringify(saidTwice)}`);
    return `"${spot.note}"${spot.restored ? " (the browser showed the page again as it was)" : " (the page was loaded anew)"}`;
});

await step(p, `${ENGINE}: ASKED FOR AGAIN (a reload): the round again; back once more: the line again`, async () => {
    const from = heard.length;
    await page.reload();
    await taken(from, "loaded again");
    await page.goBack();
    await atTheLine("back a second time");
});

await step(p, `${ENGINE}: ONLY FOR THE APP IN FRONT: loaded again with the app's own answer held back until the visitor is at the welcome, the sign-in page asks behind the welcome and nobody is taken anywhere; back at its place, the dock takes them`, async () => {
    let letGo;
    const heldBack = new Promise((resolve) => (letGo = resolve));
    const gatedHost = (url) => url.host === `${GATED_APP}.${root}`;
    const holdBack = async (route) => {
        await heldBack;
        await route.continue();
    };
    await context.route(gatedHost, holdBack);
    const behind = heard.length;
    // (Not waited for whole: the app's frame is part of the page's load, and its answer is what is held back.)
    await page.reload({ waitUntil: "domcontentloaded" });
    await page.waitForFunction((a) => window.__home?.account === null && !!window.__home.slots?.[a], GATED_APP, { timeout: T });
    await page.click("#net");
    await page.waitForFunction(() => !document.getElementById("welcome").hidden && location.pathname === "/", null, { timeout: T });
    letGo();
    // (Where the dock took the tab away after all, there is no dock to wait for: said below, as what it is.)
    await page.waitForFunction((a) => window.__home.slots?.[a]?.cover === "silent", GATED_APP, { timeout: 20000 }).catch(() => undefined);
    await context.unroute(gatedHost, holdBack);
    const askedBehind = heard.slice(behind).filter((h) => h.asksTab !== undefined);
    check(askedBehind.some((a) => a.asksTab === SIGN_IN_ORIGIN && a.slot === GATED_APP), `behind the welcome, the sign-in page did not ask for the tab from @${GATED_APP}'s frame (the step holds nothing then): ${JSON.stringify(askedBehind)}`);
    // FAULT CAUGHT: an app whose frame is sent to sign in behind the welcome takes the visitor away from the welcome.
    await notTaken("/", behind, "with the welcome in front");
    check(await page.evaluate(() => !document.getElementById("welcome").hidden), "with the welcome in front, the welcome is gone");
    const front = heard.length;
    await page.goBack();
    // FAULT CAUGHT: an app whose frame was sent to sign in before it came to the front leaves the visitor at the line.
    await taken(front, "back at the place, whose frame was sent to sign in behind the welcome", false);
    await page.goBack();
    await atTheLine("back a third time");
});

await step(p, `${ENGINE}: THE TAB DID NOT LEAVE, AND THE PAGE IS SHOWN AGAIN AS IT WAS (the walk answers the round's own navigation with "no content", so the dock's document stays; then it sends the event a browser sends a page it kept whole and shows again): while on its way the dock says so; shown again, it says its line, keeps nothing, and takes nobody a second time`, async () => {
    // (Whether a browser keeps the dock's page whole across the round is the browser's to say, and neither engine
    // did in this walk's Back: the event is the walk's own here, and that is all that is the walk's.)
    const signInPage = (url) => SIGN_IN(url);
    const noContent = (route) => (route.request().isNavigationRequest() && route.request().frame() === page.mainFrame() ? route.fulfill({ status: 204, body: "" }) : route.continue());
    await context.route(signInPage, noContent);
    const from = heard.length;
    await page.reload();
    await page.waitForFunction(() => /Taking you to the sign-in page/.test(document.getElementById("note")?.innerText ?? "") && !document.getElementById("note").hidden, null, { timeout: 20000 });
    await page.waitForFunction(() => sessionStorage.getItem("psibase-home-visitor-sent") !== null, null, { timeout: T });
    await page.waitForTimeout(3500);
    const onItsWay = await placeOf(GATED_APP);
    const still = new URL(page.url());
    check(still.host === `home.${root}` && `${still.pathname}${still.search}` === PLACE, `the tab left after all: ${page.url().slice(0, 120)}`);
    check(/Taking you to the sign-in page/.test(onItsWay.note) && onItsWay.presses === 0 && onItsWay.kept !== null, `while the round is on its way: ${JSON.stringify(onItsWay)}`);
    await context.unroute(signInPage, noContent);
    await page.evaluate(() => window.dispatchEvent(new PageTransitionEvent("pageshow", { persisted: true })));
    // FAULT CAUGHT: shown again as it was, the dock goes on saying that it is taking them to sign in.
    await page.waitForFunction(() => /did not open here/.test(document.getElementById("note")?.innerText ?? ""), null, { timeout: 5000 }).catch(() => undefined);
    const shownAgain = await placeOf(GATED_APP);
    check(/did not open here for somebody who is not signed in/.test(shownAgain.note) && shownAgain.presses === 0, `shown again as it was, the dock's line: ${JSON.stringify(shownAgain)}`);
    check(shownAgain.kept === null, "shown again as it was, what the dock kept of having taken them is still kept");
    await page.waitForTimeout(1500);
    const after = new URL(page.url());
    check(after.host === `home.${root}` && `${after.pathname}${after.search}` === PLACE, `shown again as it was, THE VISITOR WAS TAKEN AWAY: ${page.url().slice(0, 120)}`);
    check(heard.slice(from).filter((h) => h.press !== undefined).length === 0, "something was pressed");
    return `on its way: "${onItsWay.note}"; shown again: "${shownAgain.note}"`;
});

await done();
