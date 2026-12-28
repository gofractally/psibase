// SOMEBODY WHO IS NOT SIGNED IN, IN THE DOCK, end to end in Chromium against a running node that answers only
// requests somebody answers for (the identity gate), with a browser that holds no cookie.
//
// THE IDENTITY GATE MUST BE ON, and the walk looks first: on a node that answers anybody, "a visitor's Home asks
// nothing of other apps" would hold of a Home that asks everything, since nothing is refused. A test chain made by
// tools/page-load/boot-chain.sh has it on (the boot's own `PUT http://x-http.<network>/identity_gate
// {"required":true}` over the node's socket). With the gate off the walk says so and runs nothing (exit status 2).
//
// HELD AT EVERY STEP WHERE NOBODY IS SIGNED IN: Home's own host was asked to pass nothing on to an app (no request
// under its `/proxy/`), and the node refused this browser nothing (no 401, no 403), whoever asked.
//
// The rule (Home `main.ts` `showVisitor`, `arrive.ts`): Home frames an app for a visitor as it does for anybody, in a
// slot under the same word gate, and tells its page that NOBODY is signed in. Which apps a visitor sees is not Home's
// to say: an app whose own host answers nobody (it made itself public, `http.setPublic`) comes up; any other is sent
// to the sign-in page by the node and stays covered; that page, framed by the dock, asks the dock for the tab, and
// the dock then takes the tab to the network's sign-in page itself, once for a place (`sendVisitor`, `signInAsked`).
// Silence alone starts no round. The bar's account control is, with nobody signed in, THE CALL TO SIGN IN, in the
// same place, and the only one.
//
//   the welcome            "Sign in", and no other press
//   a public app's address its page (the App Store's own, by default), framed, greeted, told nobody; it draws its
//                          own cards; Home asks nothing through its own host (/proxy/) for a visitor
//   a card                 the app's page of the store, in the store's slot, at the address that names it
//   that address, loaded   the same, loaded by itself
//   a page with no hello   not drawn, takes no press, told nothing; a hello with no word or a made-up one lifts
//                          nothing; the dock's line, which points to the bar's call and has no press of its own, AND
//                          NO ROUND: not from silence, not from the sign-in page's words said by the app's own page
//                          (another origin), not from those words said by a window that is not the slot's own frame
//   an app that is not     the node sends its frame to the sign-in page, which asks the dock for the tab: nothing of
//   public                 it is drawn, and THE DOCK TAKES THE TAB TO THE NETWORK'S SIGN-IN PAGE ITSELF, AT ONCE (not
//                          when the wait for a hello runs out), with no press, by the bar's own round, with the app's
//                          place to come back to (the owner, 2026-12-19). ONCE FOR A PLACE: back from there as
//                          nobody, the dock's line (at once too) and no second round; asked for again (a reload), again
//   signed in from there   later, as the account the walk made, in a browser that holds no session any more: left by
//                          the sign-in page's "Not now" first (the line, no round after it), then signed in: the tab
//                          is back at the app's place as the account, the page drawn and told the account, with as
//                          many presses at the sign-in page and answers of the passkey as the bar's own round takes
//   the bar's control      the call, where the account's control is, wide and narrow, light and dark; a press
//                          opens no menu and leads to the network's sign-in; signed up, the same spot is the
//                          account's menu; signed out and in again from an app's page of the store, the tab is back
//                          at that address and the page is loaded anew and told the account
//
// THE CHAIN must have the store public (`http.setPublic` as `appstore`: the package's install does it from
// claude/appstore-public on) and the apps named below listed in it. PUBLIC_APP (default `appstore`) and its
// PUBLIC_PAGE are the public app and a page of it; GATED_APP (default `tokens`) is one that is not public.
// FOR THE ACCOUNT THE WALK MAKES, PUBLIC_APP must be an account the producers speak for (the dock frames such a
// page for an account that has not added it: the steps after the sign-up open it by its address), and GATED_APP
// one of the apps a new account starts with.
//
//   PSIBASE_HOST=<the network's name> NODE_EXTRA_CA_CERTS=<ca.pem> node visitor.mjs <port>
//
// Run from a directory that holds lib.mjs and node_modules/playwright-core. Headless Chromium only. It changes
// nothing of the chain but the one account it makes.
import { HOME, T, browser, carryOn, check, done, originOf, person, rand, root, shots, signUpStatus, step } from "./lib.mjs";

const A = `vi${rand()}`;
const PUBLIC_APP = process.env.PUBLIC_APP ?? "appstore";
const LISTED = process.env.LISTED_APP ?? "tokens";
const PUBLIC_PAGE = process.env.PUBLIC_PAGE ?? `/app/${LISTED}`;
const GATED_APP = process.env.GATED_APP ?? "tokens";
const MUTE = "/page/mute";
const CALL = "Sign in";

// THE GATE, LOOKED AT BEFORE ANYTHING: a browser with no cookie asks for the page of an app that is not public.
// A node with the gate on sends it to the network's sign-in page (or refuses it); one with the gate off serves the page.
{
    const probe = await browser.newContext();
    const asked = await probe.newPage();
    const reply = await asked.goto(`${originOf(GATED_APP)}/`, { waitUntil: "domcontentloaded" }).catch(() => null);
    const at = new URL(asked.url());
    // (The node's way to the sign-in page is its own `/common/enter` at the app's host, which leads on to the network's sign-in.)
    const on = reply?.status() === 401 || reply?.status() === 403 || at.pathname === "/common/enter" || (at.host === `supervisor.${root}` && at.pathname === "/sign-in.html");
    await probe.close();
    if (!on) {
        console.error(
            `NOT RUN: the identity gate is OFF on this chain (a browser with no cookie was served @${GATED_APP}'s page: ${reply?.status() ?? "no answer"} at ${at.host}${at.pathname}).\n` +
                `This walk is of a node that answers only requests somebody answers for. Turn the gate on over the node's own socket:\n` +
                `  curl --unix-socket <chain-dir>/socket -X PUT http://x-http.${root.split(":")[0]}/identity_gate -H 'Content-Type: application/json' -d '{"required":true}'\n` +
                `(tools/page-load/boot-chain.sh does this for every chain it makes), or name with GATED_APP an app that is not public.`,
        );
        await browser.close();
        process.exit(2);
    }
}

const p = await person();
const { page, context } = p;

// WHAT THE TAB ITSELF HEARD, for the steps where the dock takes a visitor to sign in (main.ts `sendVisitor`): every
// press any top document of this browser took (`press`: where), every line the dock put over an app's place
// (`note`, with the presses in it and the cover of the slot in front at that moment), and every asking for the tab
// the dock's document was sent (`asksTab`: the origin the browser reports, and the slot whose own frame window sent
// it, null where it is no slot's), told to the walk as it happens: the document is gone a moment later.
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
const SIGN_IN = (u) => u.host === `supervisor.${root}` && u.pathname === "/sign-in.html";
/** The passkey device's count of answers, over all its passkeys (it goes up by one each time a passkey answers). */
const passkeyUses = async () => (await p.cdp.send("WebAuthn.getCredentials", { authenticatorId: p.authenticatorId })).credentials.reduce((n, c) => n + c.signCount, 0);
const SIGN_IN_ORIGIN = `https://supervisor.${root}`;
/** The sign-in page's own words to the dock (Supervisor `sign-in/in-dock.ts` `leave`), for a window of the walk's choosing to say. */
const ASK = { dock: 1, type: "account", want: "go", href: `${SIGN_IN_ORIGIN}/sign-in.html?app=${GATED_APP}&path=/` };
/**
 * THE DOCK TOOK THE TAB TO THE NETWORK'S SIGN-IN PAGE BY ITSELF: it is there, by the bar's own round (the same
 * address: asked for `home`, to come back to `place`, the dock's own path and nothing else), and since `from` (a
 * length of `heard`) nothing was pressed anywhere; the sign-in page, in the frame of `app`'s own slot, asked the dock
 * for the tab; and the dock said over the app's place that it was taking them there, with no press in that line, and
 * never its "did not open" line. `atOnce`: it said so before the wait for a hello ran out (not from silence).
 */
const takenToSignIn = async (app, place, from, where, atOnce = true) => {
    await page.waitForURL(SIGN_IN, { timeout: 20000 }).catch(() => undefined);
    const at = new URL(page.url());
    // FAULT CAUGHT: the dock leaves a visitor at its line (the round is not started).
    check(SIGN_IN(at), `${where}: THE DOCK DID NOT TAKE THE VISITOR TO THE SIGN-IN PAGE: the tab is at ${page.url().slice(0, 120)}`);
    // FAULT CAUGHT: the place to come back to is not the dock's own address for the app's place.
    check(at.searchParams.get("app") === "home" && at.searchParams.get("path") === place && at.searchParams.get("asked") === "1", `${where}: the sign-in page was opened at ${page.url().slice(0, 200)}`);
    const since = heard.slice(from);
    const presses = since.filter((h) => h.press !== undefined);
    check(presses.length === 0, `${where}: something was pressed on the way: ${JSON.stringify(presses)}`);
    if (atOnce) {
        const asks = since.filter((h) => h.asksTab !== undefined);
        check(asks.some((a) => a.asksTab === SIGN_IN_ORIGIN && a.slot === app), `${where}: the sign-in page did not ask the dock for the tab from @${app}'s own frame: ${JSON.stringify(asks)}`);
    }
    const notes = since.filter((h) => h.note !== undefined);
    const going = notes.filter((n) => /opens for somebody who is signed in\. Taking you to the sign-in page\./.test(n.note));
    check(going.length > 0, `${where}: the dock did not say it was taking them to sign in: ${JSON.stringify(notes)}`);
    check(notes.every((n) => n.presses === 0 && !/did not open here/.test(n.note)), `${where}: the dock's lines on the way: ${JSON.stringify(notes)}`);
    // FAULT CAUGHT: the dock waits to hear nothing from the app (the whole wait for a hello) before it takes them.
    if (atOnce) check(going[0].cover !== "silent", `${where}: THE DOCK TOOK THEM ONLY WHEN THE WAIT FOR A HELLO RAN OUT: ${JSON.stringify(going[0])}`);
    return at;
};
/**
 * BACK AT `place` AS NOBODY: the dock takes them nowhere a second time (held for longer than its wait), and says its
 * line. `atOnce`: the line is there before the wait for a hello runs out (the dock was told where the frame is; a page
 * the browser kept whole, shown again as it was, may have run the wait out before it left).
 */
const leftAtTheLine = async (app, place, where, atOnce = true) => {
    const first = await page
        .waitForFunction(
            (a) => {
                const note = document.getElementById("note");
                if (window.__home?.account !== null || !note || note.hidden || !/did not open here/.test(note.innerText)) return false;
                return { cover: window.__home.slots?.[a]?.cover ?? null, restored: !!window.__restored };
            },
            app,
            { timeout: 15000 },
        )
        .then((seen) => seen.jsonValue())
        .catch(() => null);
    if (first === null) {
        const gone = new URL(page.url());
        // FAULT CAUGHT: back from the sign-in page the dock sends the visitor there again (a tab Back cannot leave).
        check(gone.host === `home.${root}` && `${gone.pathname}${gone.search}` === place, `${where}: THE VISITOR WAS TAKEN AWAY AGAIN: the tab is at ${page.url().slice(0, 120)}`);
        check(false, `${where}: the dock's line never came over the place`);
    }
    // FAULT CAUGHT: back as nobody, the place is blank until the wait for a hello runs out.
    if (atOnce) check(first.cover !== "silent" || first.restored, `${where}: THE DOCK'S LINE CAME ONLY WHEN THE WAIT FOR A HELLO RAN OUT: ${JSON.stringify(first)}`);
    await page.waitForFunction((a) => window.__home?.account === null && window.__home.slots?.[a]?.cover === "silent", app, { timeout: 20000 });
    await page.waitForTimeout(4000);
    const at = new URL(page.url());
    // FAULT CAUGHT: back from the sign-in page the dock sends the visitor there again (a tab Back cannot leave).
    check(at.host === `home.${root}` && `${at.pathname}${at.search}` === place, `${where}: THE VISITOR WAS TAKEN AWAY AGAIN: the tab is at ${page.url().slice(0, 120)}`);
    const spot = await placeOf(app);
    check(spot.frame && !spot.drawn && spot.inert && !spot.welcome, `${where}: the place: ${JSON.stringify(spot)}`);
    check(/did not open here for somebody who is not signed in/.test(spot.note) && spot.note.includes(CALL) && spot.presses === 0, `${where}: the dock's line: ${JSON.stringify(spot)}`);
    check((await page.evaluate(() => sessionStorage.getItem("psibase-home-visitor-sent"))) === null, `${where}: what the dock kept of having taken them is still kept`);
    return spot;
};
/** NOBODY WAS TAKEN ANYWHERE: the tab is still at `place` of the dock, and since `from` the dock never said it was taking them. */
const notTaken = async (place, from, where) => {
    await page.waitForTimeout(1500);
    const at = new URL(page.url());
    check(at.host === `home.${root}` && `${at.pathname}${at.search}` === place, `${where}: THE VISITOR WAS TAKEN AWAY: the tab is at ${page.url().slice(0, 140)}`);
    const said = heard.slice(from).filter((h) => h.note !== undefined && /Taking you to the sign-in page/.test(h.note));
    check(said.length === 0, `${where}: the dock said it was taking them to sign in: ${JSON.stringify(said)}`);
    check((await page.evaluate(() => sessionStorage.getItem("psibase-home-visitor-sent"))) === null, `${where}: the dock kept a record of having taken them`);
};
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
/** EVERY REFUSAL (401, 403) THE NODE GAVE THIS BROWSER, whoever asked: Home, a frame, a worker. A visitor meets none but the one a step names. */
const refusals = [];
context.on("request", (r) => {
    const u = new URL(r.url());
    if (u.host === `home.${root}` && u.pathname.startsWith("/proxy/")) proxied.push(`${r.method()} ${u.pathname}`.slice(0, 120));
});
context.on("response", (r) => {
    const u = new URL(r.url());
    if (u.host === `${PUBLIC_APP}.${root}` && [401, 403].includes(r.status())) turnedAway.push(`${r.status()} ${u.pathname}`.slice(0, 120));
    if ([401, 403].includes(r.status())) refusals.push({ host: u.host, said: `${r.status()} ${r.request().method()} ${u.host}${u.pathname}`.slice(0, 160) });
});
/** What a visitor's step holds of the two lists: Home asked nothing of an app through its own host, and the node refused this browser nothing. */
const askedNothing = (where) => {
    check(proxied.length === 0, `${where}: asked through the dock's own host: ${proxied.join("; ")}`);
    check(refusals.length === 0, `${where}: the node refused the visitor: ${refusals.map((r) => r.said).join("; ")}`);
};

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

await step(p, `A VISITOR, WITH NO COOKIE, AT THE DOCK: the welcome, with "Sign in" and no other press (NOT RUN (written by reading)); the bar's account control is the call "${CALL}" and not a menu; no app is framed and nothing was asked through the dock's own host`, async () => {
    check((await context.cookies()).length === 0, `the browser holds cookies: ${(await context.cookies()).map((c) => c.name).join(", ")}`);
    await page.goto(`${HOME}/`);
    await page.waitForFunction(() => window.__home && window.__home.account === null && !document.getElementById("welcome").hidden, null, { timeout: T });
    await nobody("at the welcome");
    const offered = await page.locator("#welcome button:visible, #welcome a:visible").allInnerTexts();
    check((await page.locator('#welcome [data-do="sign-in"]:visible').count()) === 1 && offered.length === 1, `the welcome does not offer Sign in alone: ${offered.join(" | ")}`);
    const c = await control();
    // FAULT CAUGHT: a visitor is shown the account's menu.
    check(c.visible && c.text === CALL && c.label === CALL && !c.menu, `a visitor's account control is not the call to sign in: ${JSON.stringify(c)}`);
    check((await page.locator("#stage iframe").count()) === 0, "a frame was made at the welcome");
    askedNothing("at the welcome");
    await shot("1-welcome");
    return `the welcome's presses: ${(await page.locator("#welcome button:visible").allInnerTexts()).join(" | ")}; the bar: "${c.text}"`;
});

await step(p, `NOBODY SIGNED IN, AT AN APP'S ADDRESS WITH NO PATH (/@${PUBLIC_APP}): the page that comes up is the app's first page, "/", and the tab's address still names the app alone; and at /@constructor, a name every object carries by itself, what the dock asks of that host is its first page, "/" (NOT RUN (written by reading))`, async () => {
    await page.goto(`${HOME}/@${PUBLIC_APP}`);
    await page.waitForFunction(() => window.__home && window.__home.account === null, null, { timeout: T });
    await shown(PUBLIC_APP, "/");
    const src = new URL(await page.locator(`#stage > iframe[data-app="${PUBLIC_APP}"]`).getAttribute("src"));
    check(src.host === `${PUBLIC_APP}.${root}` && src.pathname === "/" && src.search === "" && src.hash === "", `the frame was started at ${src.href}`);
    const at = new URL(page.url()).pathname;
    check(at === `/@${PUBLIC_APP}` || at === `/@${PUBLIC_APP}/`, `the tab is at ${page.url()}`);
    // (In a tab of its own, closed after: whatever the node answers at that host, and wherever the dock then takes
    // the tab, is nothing of the steps that follow. What is looked at is the first thing asked of the host.)
    const own = await context.newPage();
    const refusedBefore = refusals.length;
    const [first] = await Promise.all([own.waitForRequest((r) => new URL(r.url()).host === `constructor.${root}`, { timeout: T }), own.goto(`${HOME}/@constructor`)]);
    const asked = new URL(first.url());
    await own.close();
    // (What the node refused that tab at that host is this step's own: not counted against the steps that follow.)
    for (let i = refusals.length - 1; i >= refusedBefore; i--) if (refusals[i].host === `constructor.${root}`) refusals.splice(i, 1);
    check(asked.pathname === "/" && asked.search === "", `the first thing asked of constructor.${root} was ${asked.pathname}${asked.search}`);
    return `the frame of @${PUBLIC_APP} was started at ${src.pathname}, the tab at ${at}; of constructor.${root}: ${asked.pathname}`;
});

await step(p, `A PUBLIC APP'S OWN ADDRESS FRAMES ITS PAGE: @${PUBLIC_APP}'s page comes up in a slot, shown only when it has said hello with the word of its load; it is TOLD THAT NOBODY IS SIGNED IN and that no supervisor carries its calls; it draws its own cards; the node turned the visitor away from nothing of it and the dock asked nothing through its own host`, async () => {
    // (The address, as a person types it into the address bar: the welcome has no press that leads to an app.)
    await page.goto(`${HOME}/@${PUBLIC_APP}/`);
    await page.waitForFunction(() => window.__home && window.__home.account === null, null, { timeout: T });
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
    askedNothing("with the store framed");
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
    askedNothing("at the app's page of the store");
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
    askedNothing("at that address loaded by itself");
    await page.click("#net");
    await page.waitForFunction(() => !document.getElementById("welcome").hidden && location.pathname === "/", null, { timeout: T });
    check((await page.evaluate(() => window.__home.active ?? null)) === null, "the app is still in front at the welcome");
    await page.goBack();
    await shown(PUBLIC_APP, null);
    return `the slot: ${JSON.stringify(await slotOf(PUBLIC_APP))}`;
});

await step(p, `HOME'S PAGE OF WAYS (/ways.html), FOR A VISITOR: the page is there with its three ways and how the app is built; THE DOWNLOAD'S PART IS NOT (the list of downloads is in the network's Files, and a visitor's Home asks nothing of other apps), and nothing was asked or refused`, async () => {
    await page.goto(`${HOME}/ways.html`);
    await page.waitForSelector("#way-app #way-build", { timeout: T });
    // (The page asks its own host who it is open as, and would ask for the list after that: given time to.)
    await page.waitForTimeout(2500);
    const part = await page.evaluate(() => {
        const part = document.getElementById("way-download");
        const block = document.getElementById("get-downloads");
        return { part: !!part, drawn: !!part && part.getClientRects().length > 0, state: block?.dataset.state ?? null, cards: document.querySelectorAll(".w-card").length };
    });
    // FAULT CAUGHT: the list of downloads is asked for a visitor.
    check(part.part && !part.drawn && part.state === "nobody", `a visitor is shown the download's part: ${JSON.stringify(part)}`);
    check(part.cards === 3, `the page of ways has ${part.cards} cards`);
    askedNothing("at the page of ways");
    await shot("3b-ways");
    return `the download's part: ${JSON.stringify(part)}`;
});

await step(p, `A PAGE THAT SAYS NO HELLO IS NOT SHOWN TO A VISITOR EITHER: a page of @${PUBLIC_APP}'s with no library (${MUTE}) is not drawn and takes no press, and is told nothing; a hello with NO word and one with a MADE-UP word lift nothing; when the wait runs out the dock says so in its own line, which has no press of its own and points to "${CALL}", AND TAKES THE VISITOR NOWHERE: silence starts no round, nor do the sign-in page's own words said by this page (another origin than that page's), nor those words said at that page's origin by a window that is not the slot's own frame, nor by the slot's own frame once it has gone elsewhere by itself`, async () => {
    const from = heard.length;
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
    // WHEN THE WAIT RUNS OUT: the dock's line, and NO ROUND. Nothing says the node sent this page to sign in: it
    // only said no hello.
    await page.waitForFunction((a) => window.__home.slots[a]?.cover === "silent", PUBLIC_APP, { timeout: 20000 }).catch(() => undefined);
    // FAULT CAUGHT: a page that only says no hello has the visitor taken to sign in (the round is started from silence).
    await notTaken(`/@${PUBLIC_APP}${MUTE}`, from, "a page that says no hello, after the wait");
    const place = await notShown("after the wait");
    check(/did not open here for somebody who is not signed in/.test(place.note) && place.note.includes(CALL), `the dock's line: ${JSON.stringify(place.note)}`);
    check(place.presses === 0, `the dock's line carries ${place.presses} press(es) of its own: the one call to sign in is the bar's`);
    // THE SIGN-IN PAGE'S OWN WORDS, SAID BY THIS PAGE: from the slot's own frame window, at the app's origin and
    // not the sign-in page's. Nothing.
    const fromPage = heard.length;
    await f.evaluate((ask) => window.parent.postMessage(ask, "*"), ASK);
    // FAULT CAUGHT: the dock takes those words from any origin (the origin is not held).
    await notTaken(`/@${PUBLIC_APP}${MUTE}`, from, "the sign-in page's words from the app's own page");
    const saidByPage = heard.slice(fromPage).filter((h) => h.asksTab !== undefined);
    check(saidByPage.length === 1 && saidByPage[0].asksTab === originOf(PUBLIC_APP) && saidByPage[0].slot === PUBLIC_APP, `the walk's own message was not what the dock was sent: ${JSON.stringify(saidByPage)}`);
    // THOSE WORDS AT THE SIGN-IN PAGE'S OWN ORIGIN, FROM A WINDOW THAT IS NOT A SLOT'S OWN FRAME: a frame of that
    // origin which the dock's document holds for another purpose (its asking who is signed in; where none is left,
    // one the walk puts there). Nothing.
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
        const handle = await page.locator("#walk-other").elementHandle({ timeout: T });
        other = await handle.contentFrame();
        await other.waitForURL((u) => u.origin === SIGN_IN_ORIGIN, { timeout: T });
        await other.waitForLoadState("domcontentloaded");
    }
    // (Where that window is, as its own document says it.)
    const otherAt = await other.evaluate(() => window.location.origin);
    check(otherAt === SIGN_IN_ORIGIN, `the other window is at ${otherAt}, not at the sign-in page's origin`);
    const fromOther = heard.length;
    await other.evaluate((ask) => window.parent.postMessage(ask, "*"), ASK);
    // FAULT CAUGHT: the dock takes those words from any window (the slot's own frame window is not held).
    await notTaken(`/@${PUBLIC_APP}${MUTE}`, from, "the sign-in page's words from a window that is no slot's");
    const saidByOther = heard.slice(fromOther).filter((h) => h.asksTab !== undefined);
    check(saidByOther.length === 1 && saidByOther[0].asksTab === SIGN_IN_ORIGIN && saidByOther[0].slot === null, `the walk's own message was not what the dock was sent: ${JSON.stringify(saidByOther)}`);
    const after = await notShown("after both");
    check(/did not open here for somebody who is not signed in/.test(after.note), `the dock's line after both: ${JSON.stringify(after.note)}`);
    askedNothing("at a page that says no hello");
    await shot("4-no-hello");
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
    await notTaken(`/@${PUBLIC_APP}${MUTE}`, from, "the sign-in page's words from a page the dock did not load");
    const saidByGone = heard.slice(fromGone).filter((h) => h.asksTab !== undefined);
    check(saidByGone.length === 1 && saidByGone[0].asksTab === SIGN_IN_ORIGIN && saidByGone[0].slot === PUBLIC_APP, `the walk's own message was not what the dock was sent: ${JSON.stringify(saidByGone)}`);
    return `the dock's line: "${place.note}"; nobody taken: not by silence, not by the sign-in page's words from the page itself (${originOf(PUBLIC_APP)}), not by those words from ${whose}, not by them from the slot's own frame once it had gone elsewhere by itself`;
});

await step(p, `AN APP THAT IS NOT PUBLIC (@${GATED_APP}), NOBODY SIGNED IN: the node sends its frame to the sign-in page, which asks the dock for the tab from the slot's own frame; nothing of it is drawn, and THE DOCK TAKES THE TAB TO THE NETWORK'S SIGN-IN PAGE ITSELF, AT ONCE (before the wait for a hello runs out), with no press, by the bar's own round, with the app's place to come back to. BACK FROM THERE, nobody still: it does NOT take them again, its line is over the place at once, with no press of its own, and the one call is the bar's. ASKED FOR AGAIN (a reload): the sign-in page again; back from it once more: the line again, and no round after it. ONLY FOR THE APP IN FRONT: one whose frame is sent to sign in behind the welcome takes nobody anywhere until the visitor is back at its place`, async () => {
    const place = `/@${GATED_APP}/`;
    const from = heard.length;
    await page.goto(`${HOME}${place}`);
    const first = await takenToSignIn(GATED_APP, place, from, `at @${GATED_APP}`);
    // (THE ONE REFUSAL A VISITOR MEETS, and it is not Home's asking: the node's answer to the frame's own load of
    // an app that is not public, at that app's host. Named here, and then the list is empty again.)
    check(proxied.length === 0, `asked through the dock's own host: ${proxied.join("; ")}`);
    const others = refusals.filter((r) => r.host !== `${GATED_APP}.${root}`);
    check(others.length === 0, `at @${GATED_APP}: the node refused the visitor elsewhere than at that app's own host: ${others.map((r) => r.said).join("; ")}`);
    const gatedRefusals = refusals.splice(0).map((r) => r.said);
    await shot("5-taken-to-sign-in");
    // BACK, by the browser's own Back: at the app's place, nobody still.
    await page.goBack();
    const spot = await leftAtTheLine(GATED_APP, place, `back at @${GATED_APP}`);
    // THE SAME DOCUMENT ASKS A SECOND TIME (the walk has the sign-in page in the slot's frame say its words again):
    // ruled on once for a frame, it takes nobody. (The record was taken when the line was shown: a second ruling
    // would start a round.)
    const twice = heard.length;
    await (await slotFrame(GATED_APP)).evaluate((ask) => window.parent.postMessage(ask, "*"), ASK);
    // FAULT CAUGHT: a second asking from the same document takes the visitor away after all.
    await notTaken(place, twice, "the sign-in page asking a second time");
    const saidTwice = heard.slice(twice).filter((h) => h.asksTab !== undefined);
    check(saidTwice.length === 1 && saidTwice[0].asksTab === SIGN_IN_ORIGIN && saidTwice[0].slot === GATED_APP, `the walk's own message was not what the dock was sent: ${JSON.stringify(saidTwice)}`);
    const c = await control();
    check(c.text === CALL && !c.menu && c.visible, `the account control: ${JSON.stringify(c)}`);
    check((await page.locator('#stage button:visible, #note button:visible, #note a:visible').count()) === 0, "a second call to sign in was put in the app's place");
    refusals.length = 0;
    await nobody(`back at @${GATED_APP}`);
    await shot("5-not-public");
    // ASKED FOR AGAIN: the round again (the record was taken when the line was shown).
    const again = heard.length;
    await page.reload();
    await takenToSignIn(GATED_APP, place, again, `at @${GATED_APP}, loaded again`);
    // (Somebody new is offered no way out of the sign-in page but the browser's own: Back again.)
    await page.goBack();
    const left = await leftAtTheLine(GATED_APP, place, `back at @${GATED_APP} a second time`);
    refusals.length = 0;
    // ONLY FOR THE APP IN FRONT. Loaded again, with the app's own answer HELD BACK by the walk until the visitor
    // has gone to the welcome: the frame is sent to the sign-in page, which asks for the tab, BEHIND the welcome,
    // and the dock takes nobody anywhere. Back at the app's place, it does.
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
    // (The one press of this step, on the network's button, is before `front`.)
    await page.goBack();
    // FAULT CAUGHT: an app whose frame was sent to sign in before it came to the front leaves the visitor at the line.
    await takenToSignIn(GATED_APP, place, front, `back at @${GATED_APP}, whose frame was sent to sign in behind the welcome`, false);
    await page.goBack();
    await leftAtTheLine(GATED_APP, place, `back at @${GATED_APP} a third time`);
    refusals.length = 0;
    return `taken to ${first.host}${first.pathname}?app=${first.searchParams.get("app")}&path=${first.searchParams.get("path")} with no press; the node's refusals, all at that app's host: ${gatedRefusals.join("; ") || "none"}; back, the dock's line: "${spot.note}"; loaded again, taken again, and back again: "${left.note}"`;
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
    askedNothing("with a public app in front, before the press");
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

// WHETHER THIS NODE MAKES NEW ACCOUNTS is its sign-up service's word (`/status`). Where it does not, the rest of this
// walk (which needs a new account) cannot be walked here; what a visitor is told instead is held, and the walk ends.
const signUp = await signUpStatus();

await step(p, `THE SIGN-UP SERVICE CANNOT BE ASKED (its answer is cut, in a tab beside this one): the sign-in page says that it could not be asked and offers to try again; it does NOT say whom to ask for an account, and offers no "Create an account"; asked again once the service answers, it shows what the service says (${signUp.creates ? "the way to create an account" : "whom to ask for an account"})`, async () => {
    const cut = (route) => route.abort("connectionrefused");
    const tab = await context.newPage();
    // (Cut for that tab alone: the visitor's own tab is at the sign-in page too, and is asked nothing of this.)
    await tab.route(/x-signup\.[^/]+\/status/, cut);
    try {
        await tab.goto(`${originOf("supervisor")}/sign-in.html`);
        const block = tab.locator("#view-welcome:not([hidden]) #start-new");
        await tab.waitForFunction(() => document.getElementById("start-new")?.dataset.state === "unasked", null, { timeout: T });
        const words = (await tab.locator("#start-said").innerText()).trim();
        check(await block.isVisible(), "the page does not show its words");
        check(/could not be asked/.test(words) && !/administrator/.test(words) && !/x-signup/.test(words), `with no answer the page says: "${words}"`);
        check((await tab.locator("#start-providers button").count()) === 0, "with no answer the page offers a way to create an account");
        const again = tab.locator("#start-again button");
        check((await again.count()) === 1 && (await again.innerText()).trim() === "Try again", `the page's press to ask again: ${await again.allInnerTexts()}`);
        await tab.unroute(/x-signup\.[^/]+\/status/, cut);
        await again.click();
        const want = signUp.creates ? "offered" : "closed";
        await tab.waitForFunction((state) => document.getElementById("start-new")?.dataset.state === state, want, { timeout: T }).catch(() => undefined);
        const now = await tab.evaluate(() => ({ state: document.getElementById("start-new").dataset.state, said: document.getElementById("start-said").textContent, ways: [...document.querySelectorAll("#start-providers button")].map((b) => b.textContent), again: document.querySelectorAll("#start-again button").length }));
        check(now.state === want && now.again === 0 && (signUp.creates ? now.ways.join() === "Create an account" && now.said === "" : now.ways.length === 0 && /ask its administrator/.test(now.said)), `asked again, the page has ${JSON.stringify(now)}`);
        return `"${words}"; asked again: ${now.state}`;
    } finally {
        await tab.close();
    }
});
if (!signUp.creates) {
    await step(p, `SIGN-UP IS CLOSED ON THIS NODE (its sign-up service says ${JSON.stringify({ open: signUp.open, providers: signUp.providers })}): the bar's call led to the sign-in page, which SAYS whom to ask for an account (the network's administrator) and nothing of how accounts are made, offers no button to make one, and still has its Log in form; nobody was signed up`, async () => {
        const stopped = await carryOn(p, A, async () => false, 60000).then(
            () => undefined,
            (e) => e,
        );
        check(stopped?.signUpClosed === true, `the round did not end at the page's sentence: ${stopped?.message}`);
        // (This node's own host, said once: no service's address on it, "x-signup.…", is on a person's screen.)
        const host = root.split(":")[0];
        check(stopped.words === `To get an account on ${host}, ask its administrator.`, `the sign-in page says: "${stopped.words}"`);
        check(!/x-signup/.test(stopped.words), `the sentence names a service's address: "${stopped.words}"`);
        check(new URL(page.url()).host === `supervisor.${root}`, `the tab is at ${page.url().slice(0, 100)}`);
        check((await page.locator("#start-providers button").count()) === 0 && (await page.locator("#start-again button").count()) === 0, "the page offers a press under its sentence");
        check(await page.locator("#view-welcome:not([hidden]) #start-name").isVisible(), "the page has no Log in form");
        await shot("6-sign-up-closed");
        return `"${stopped.words}"`;
    });
    console.log("\nSIGN-UP IS CLOSED ON THIS NODE: the steps that need a new account (the account's menu, signing out and in, a slow line, a network that does not answer) were NOT RUN here.");
    await done();
}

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
    // AND WHAT WAS NOT ASKED FOR A VISITOR IS ASKED NOW, for the account: the page of ways, in a tab beside this one,
    // asks for the list of downloads through Home's own host and shows the download's part (whatever the list says).
    const ways = await context.newPage();
    await ways.goto(`${HOME}/ways.html`);
    await ways.waitForFunction(() => !["nobody", "asking", undefined].includes(document.getElementById("get-downloads")?.dataset.state), null, { timeout: T });
    const part = await ways.evaluate(() => ({ drawn: document.getElementById("way-download").getClientRects().length > 0, state: document.getElementById("get-downloads").dataset.state }));
    await ways.close();
    check(part.drawn && proxied.includes("GET /proxy/ipfs/@home/downloads/downloads.pjson"), `signed in, the download's part: ${JSON.stringify(part)}; asked through the dock's host: ${proxied.filter((x) => x.includes("downloads")).join("; ") || "nothing of the downloads"}`);
    await shot("6-menu");
    return `the menu's boxes: ${Object.entries(menu).map(([n, c]) => `${n} ${c.height}px, ${c.right}px from the right`).join("; ")}`;
});

await step(p, `SIGNED OUT, A VISITOR AGAIN at the store's page of an app; SIGNED IN FROM THE BAR'S CALL: the tab is back at that address, the spot is ${A}'s menu, and THE APP'S PAGE IS LOADED ANEW AND TOLD THE ACCOUNT: it no longer says to sign in`, async () => {
    await page.locator('#panel-me.open [data-do="sign-out"]:visible').first().click({ timeout: T });
    const out = async () => new URL(page.url()).host === `home.${root}` && (await page.evaluate(() => window.__home && window.__home.account === null).catch(() => false));
    await carryOn(p, "", out, 60000).catch(async () => check(await out(), `signing out did not end at the dock as nobody: ${page.url()}`));
    // (A VISITOR AGAIN, in a browser that was somebody's a moment ago: what Home kept of that account on this
    // device asks nothing either. The two lists start anew here: what was asked as the account is not a visitor's.)
    await page.waitForTimeout(500);
    proxied.length = 0;
    refusals.length = 0;
    await page.goto(`${HOME}/@${PUBLIC_APP}${PUBLIC_PAGE}`);
    await page.waitForFunction(() => window.__home && window.__home.account === null, null, { timeout: T });
    await shown(PUBLIC_APP, PUBLIC_PAGE);
    const before = await slotFrame(PUBLIC_APP);
    await before.locator('[data-testid="sign-in-to-add"]').waitFor({ timeout: T });
    const saidBefore = await told(PUBLIC_APP);
    check(saidBefore.length >= 1 && saidBefore.every((h) => h.account === null && h.supervisor === false), `signed out, A VISITOR'S PAGE WAS GIVEN A USER: ${JSON.stringify(saidBefore)}`);
    const c = await control();
    check(c.text === CALL && !c.menu, `signed out, the account control is ${JSON.stringify(c)}`);
    askedNothing("signed out, a visitor again");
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

await step(p, `SIGNED OUT, IN A BROWSER THAT HOLDS NO SESSION OF THE NETWORK'S ANY MORE, AT THE PLACE OF AN APP THAT IS NOT PUBLIC (/@${GATED_APP}/): the dock takes the tab to the sign-in page with no press; LEFT THERE BY "Not now" (where the page offers it) and at the place again, the dock's line and no round after it; loaded again and taken again, ONE sign-in there, and THE TAB IS BACK AT THAT PLACE AS ${A}, the app's page drawn and told the account; the dock keeps nothing of having taken them. THE SAME FROM THE BAR'S CALL takes as many presses at the sign-in page and as many answers of the passkey: the dock's own round asks for nothing more, and for one press less in the dock`, async () => {
    const place = `/@${GATED_APP}/`;
    const signedOut = async () => {
        if (!(await page.locator("#panel-me.open").isVisible().catch(() => false))) await page.click("#me");
        await page.waitForSelector("#panel-me.open", { timeout: T });
        await page.locator('#panel-me.open [data-do="sign-out"]:visible').first().click({ timeout: T });
        const out = async () => new URL(page.url()).host === `home.${root}` && (await page.evaluate(() => window.__home && window.__home.account === null).catch(() => false));
        await carryOn(p, "", out, 60000).catch(async () => check(await out(), `signing out did not end at the dock as nobody: ${page.url()}`));
        await page.waitForTimeout(500);
        // (NOTHING OF THE NETWORK'S IS LEFT IN THIS BROWSER, as in one that was never anybody here. Signed out of the
        // dock, the browser still carries the network's billing identity (`__Secure-VISITOR`), and the node serves the
        // document of a frame of the dock on that (README, "The http service serves the document of a frame of the
        // dock on the browser's billing identity"): an app that is not public then comes up for the dock's visitor,
        // is told nobody, and says in its own page to sign in. That is the app's page, not the dock's line, and no
        // round is the dock's to start there. Seen on head 1a5a44bcba with the Wallet.)
        await context.clearCookies();
        proxied.length = 0;
        refusals.length = 0;
    };
    /** At the sign-in page: one sign-in as the account, by whichever of its two ways the page shows, until the tab is back in the dock as that account. */
    const signIn = async () => {
        const back = async () => new URL(page.url()).host === `home.${root}` && (await page.evaluate((a) => window.__home?.account === a, A).catch(() => false));
        const row = page.locator("button.si-btn", { hasText: new RegExp(`^\\s*(Continue|Log in) as ${A}\\s*$`) });
        const name = page.locator("#view-welcome:not([hidden]) #start-name");
        await Promise.race([row.waitFor({ state: "visible", timeout: T }), name.waitFor({ state: "visible", timeout: T })]).catch(() => undefined);
        if (!(await row.isVisible().catch(() => false)) && (await name.isVisible().catch(() => false))) {
            await name.fill(A);
            await page.locator('#start-form button[type="submit"]').click();
        }
        await carryOn(p, A, back, 90000);
    };
    const took = (from, uses, now) => ({ pressesAtSignIn: heard.slice(from).filter((h) => h.press === `supervisor.${root}`).length, pressesInDock: heard.slice(from).filter((h) => h.press === `home.${root}`).length, passkey: now - uses });

    await signedOut();
    // A ROUND THEY LEAVE BY THE SIGN-IN PAGE'S OWN "Not now" (offered where the browser knows an account).
    const first = heard.length;
    await page.goto(`${HOME}${place}`);
    await takenToSignIn(GATED_APP, place, first, `signed out at @${GATED_APP}`);
    const notNow = page.locator("a, button", { hasText: /^\s*Not now\s*$/ }).first();
    await notNow.waitFor({ state: "visible", timeout: 5000 }).catch(() => undefined);
    const offered = await notNow.isVisible().catch(() => false);
    let leftThere;
    let wentTo = "";
    if (offered) {
        await notNow.click();
        await page.waitForURL((u) => !SIGN_IN(u), { timeout: T });
        await page.waitForLoadState("domcontentloaded");
        const landed = new URL(page.url());
        wentTo = `${landed.host}${landed.pathname}`;
        // ("Not now" is the sign-in page's own, and so is where it leads: the network's front page, where this was
        // written. Wherever that is: at the place again within ten minutes, nobody still, the dock takes them
        // nowhere a second time.)
        if (!(landed.host === `home.${root}` && `${landed.pathname}${landed.search}` === place)) await page.goto(`${HOME}${place}`);
        leftThere = await leftAtTheLine(GATED_APP, place, `after "Not now" at @${GATED_APP}`);
    } else {
        await page.goBack();
        leftThere = await leftAtTheLine(GATED_APP, place, `back at @${GATED_APP}`);
    }
    refusals.length = 0;
    // ASKED FOR AGAIN, AND THIS TIME SIGNED IN.
    const from = heard.length;
    const uses = await passkeyUses();
    await page.reload();
    await takenToSignIn(GATED_APP, place, from, `signed out at @${GATED_APP}, loaded again`);
    await signIn();
    const at = new URL(page.url());
    // FAULT CAUGHT: signed in, the tab is not at the place they were going to.
    check(`${at.pathname}${at.search}` === place, `signed in, the tab is at ${page.url()}`);
    const docks = took(from, uses, await passkeyUses());
    await shown(GATED_APP, null);
    for (const end = Date.now() + 5000; (await told(GATED_APP)).length < 1 && Date.now() < end; ) await page.waitForTimeout(100);
    const said = await told(GATED_APP);
    check(said.length >= 1 && said.every((h) => h.account === A && h.supervisor === true), `signed in, the app's page was told ${JSON.stringify(said)}`);
    const spot = await placeOf(GATED_APP);
    check(spot.frame && spot.drawn && !spot.inert && spot.note === "", `signed in, the app's place: ${JSON.stringify(spot)}`);
    check((await page.evaluate(() => sessionStorage.getItem("psibase-home-visitor-sent"))) === null, "signed in, what the dock kept of having taken them is still kept");
    const c = await control();
    check(c.menu && c.label.includes(A), `signed in, the account control is ${JSON.stringify(c)}`);
    await shot("8-taken-and-back");

    // THE BAR'S OWN ROUND, from the same state, counted the same way.
    await signedOut();
    await page.goto(`${HOME}/@${PUBLIC_APP}${PUBLIC_PAGE}`);
    await page.waitForFunction(() => window.__home && window.__home.account === null, null, { timeout: T });
    await shown(PUBLIC_APP, PUBLIC_PAGE);
    const fromBar = heard.length;
    const usesBar = await passkeyUses();
    await Promise.all([page.waitForURL(SIGN_IN, { timeout: T }), page.click("#me")]);
    await signIn();
    const bars = took(fromBar, usesBar, await passkeyUses());
    // FAULT CAUGHT: the round the dock starts asks for a press or a passkey more than the bar's own.
    check(docks.pressesAtSignIn === bars.pressesAtSignIn && docks.passkey === bars.passkey && docks.pressesInDock === 0 && bars.pressesInDock === 1 && docks.passkey >= 1, `the round the dock started took ${JSON.stringify(docks)}; the bar's own took ${JSON.stringify(bars)}`);
    return `left by ${offered ? `"Not now" (which led to ${wentTo}); at the place again` : "Back"}: "${leftThere.note}"; then back at ${at.pathname} as ${A}; the dock's round took ${docks.pressesAtSignIn} press(es) at the sign-in page and ${docks.passkey} answer(s) of the passkey, the bar's own ${bars.pressesAtSignIn} and ${bars.passkey}; in the dock: none against the bar's one (the call)`;
});

await step(p, `SOMEBODY SIGNED IN IS NEVER TAKEN: with ${A} in the dock, the walk sends @${GATED_APP}'s frame to the sign-in page as the node sends a visitor's, and that page asks the dock for the tab from the slot's own frame: the tab stays where it is, ${A} is still the dock's account, and nothing is kept`, async () => {
    const place = `/@${GATED_APP}/`;
    const to = `${SIGN_IN_ORIGIN}/sign-in.html?app=${GATED_APP}&path=/`;
    const gatedHost = (url) => url.host === `${GATED_APP}.${root}`;
    const sendAway = (route) => (route.request().isNavigationRequest() ? route.fulfill({ status: 302, headers: { location: to } }) : route.continue());
    await context.route(gatedHost, sendAway);
    const from = heard.length;
    await page.goto(`${HOME}${place}`);
    await page.waitForFunction((who) => window.__home?.account === who, A, { timeout: T });
    const asked = () => heard.slice(from).some((h) => h.asksTab === SIGN_IN_ORIGIN && h.slot === GATED_APP);
    for (const end = Date.now() + 20000; !asked() && Date.now() < end; ) await page.waitForTimeout(100);
    await context.unroute(gatedHost, sendAway);
    check(asked(), `the sign-in page did not ask the dock for the tab from @${GATED_APP}'s own frame (the step holds nothing then): ${JSON.stringify(heard.slice(from).filter((h) => h.asksTab !== undefined))}`);
    // FAULT CAUGHT: somebody who is signed in is taken to the sign-in page.
    await notTaken(place, from, `${A}, whose app's frame was sent to the sign-in page`);
    check((await page.evaluate(() => window.__home.account)) === A, `the dock's account is no longer ${A}`);
    const spot = await placeOf(GATED_APP);
    check(!/did not open here for somebody who is not signed in/.test(spot.note), `${A} was given a visitor's line: ${JSON.stringify(spot.note)}`);
    proxied.length = 0;
    refusals.length = 0;
    return `the tab stayed at ${place} as ${A}`;
});

await step(p, `ON A SLOW LINE, ${A} IS NOT TAKEN FOR A VISITOR: while the network has not yet said who is signed in, the dock says of nobody that they are one (no welcome, no "Sign in", the account control empty and taking no press, and the tab stays); when the answer comes it is ${A}'s menu`, async () => {
    // (The network's answer to "who is signed in", held back for a while: a line of a few seconds.)
    let release;
    const held = new Promise((go) => (release = go));
    const hold = async (route) => {
        await held;
        await route.continue();
    };
    await p.context.route(/\/common\/whoami/, hold);
    try {
        await page.goto(`${HOME}/`);
        await page.waitForFunction(() => window.__home !== undefined, null, { timeout: T });
        await page.waitForTimeout(1500);
        const seen = () =>
            page.evaluate(() => ({
                account: window.__home.account === undefined ? "not known" : window.__home.account,
                label: document.getElementById("me").textContent,
                takesPress: !document.getElementById("me").disabled,
                welcome: !document.getElementById("welcome").hidden,
                signIn: [...document.querySelectorAll('[data-do="sign-in"]')].filter((b) => b.offsetParent).length,
            }));
        const early = await seen();
        check(early.account === "not known", `before the answer the dock says the account is ${JSON.stringify(early.account)}`);
        check(!early.welcome && early.signIn === 0, `before the answer the visitor's welcome is shown: ${JSON.stringify(early)}`);
        check(early.label === "" && !early.takesPress, `before the answer the account control is ${JSON.stringify(early)}`);
        // A press that comes early (as a script's does, which waits for nothing): no round to the sign-in page.
        await page.evaluate(() => document.getElementById("me").click());
        await page.waitForTimeout(700);
        check(new URL(page.url()).host === `home.${root}`, `an early press on the account control took the tab to ${page.url().slice(0, 100)}`);
        release();
        await page.waitForFunction((a) => window.__home.account === a, A, { timeout: T });
        const late = await seen();
        check(late.label.includes(A) && late.takesPress && !late.welcome, `after the answer: ${JSON.stringify(late)}`);
        return `before: ${JSON.stringify(early)}; after: "${late.label.replace(/\s+/g, " ").trim()}"`;
    } finally {
        release();
        await p.context.unroute(/\/common\/whoami/, hold);
    }
});

await step(p, `THE NETWORK DOES NOT ANSWER WHO IS SIGNED IN: the dock concludes nothing (${A} is not taken for a visitor: no welcome, no "Sign in"), after a few seconds its own page says one line that it cannot reach the network and is trying again, and when the network answers again the line goes and it is ${A}'s menu`, async () => {
    let down = true;
    let asked = 0;
    const cut = async (route) => {
        asked++;
        if (down) return route.abort("connectionrefused");
        await route.continue();
    };
    await p.context.route(/\/common\/whoami/, cut);
    try {
        await page.goto(`${HOME}/`);
        const line = page.locator("#unreached");
        await line.waitFor({ state: "visible", timeout: 12000 });
        const words = (await line.innerText()).trim();
        check(/^Can't reach .+\. Trying again…$/.test(words), `the dock's line is "${words}"`);
        const while_ = await page.evaluate(() => ({
            account: window.__home.account === undefined ? "not known" : window.__home.account,
            welcome: !document.getElementById("welcome").hidden,
            signIn: [...document.querySelectorAll('[data-do="sign-in"]')].filter((b) => b.offsetParent).length,
            takesPress: !document.getElementById("me").disabled,
        }));
        check(while_.account === "not known" && !while_.welcome && while_.signIn === 0 && !while_.takesPress, `with no answer the dock has ${JSON.stringify(while_)}`);
        check(new URL(page.url()).host === `home.${root}`, `with no answer the tab went to ${page.url().slice(0, 100)}`);
        const before = asked;
        check(before >= 2, `the network was asked ${before} time(s) while it did not answer`);
        down = false;
        await page.waitForFunction((a) => window.__home.account === a, A, { timeout: T });
        check(await line.isHidden(), "the network answered, and the dock still says it cannot reach it");
        check((await page.locator("#me").innerText()).includes(A), "the network answered, and the account control is not the account's");
        return `"${words}"; asked ${before} times unanswered, then answered`;
    } finally {
        down = false;
        await p.context.unroute(/\/common\/whoami/, cut);
    }
});

await done();
