// THE STEPS OF "AN APP'S OWN PAGE ASKS THE DOCK FOR SIGN-IN": what a person sees, and what the dock's page must hold,
// when the page of an app that DID come up for somebody who is not signed in says it needs somebody (the library's
// own asking, common-lib `account.signIn()`: `{ dock: 1, type: "account", want: "sign-in" }`), pressed for or not.
//
// The rule (Home `main.ts`, the listener of what a frame says, `signInAsked`, `sendVisitor`; `arrive.ts`
// `pageAsksSignIn`, `pageAskGets`, `visitorRound`; README "Somebody who is not signed in"; the owner, 2026-12-19:
// "This should just take me to the signin page, not an error and after signin then redirect"): heard from the slot's
// own frame window at the app's own origin, for a visitor KNOWN to be one, the dock starts the bar's own round itself
// and says so over the place; ONCE FOR A PLACE: back there still nobody, the dock's line and no second round; an
// account gets its own panel, as before; NOTHING THE MESSAGE CARRIES IS USED.
//
// The steps are here and the runner beside them (visitor-asks.mjs: the dock's built page on a network the walk makes
// up, no node), so that a walk on a chain can take the same steps. A RUNNER HANDS EACH STEP `t`:
//
//   page                the tab
//   home                the dock's origin; `originOf(app)`: an app's
//   signIn(url)         whether an address is the network's sign-in page (a URL)
//   heard               what the tab told the walk as it happened (`ears`, below)
//   check(ok, what)     one thing held, said as a sentence: A CHECK OF THE LIST. Each is turned red by a fault planted in
//                       the dock's page (the comment over it says which kind), or it is not here
//   need(ok, what)      what the walk itself stands on (its own made-up page came up, its words arrived): said only
//                       where it does NOT hold, and no check of the list
//   asked()             every address this browser asked for, in order (`<host><path>`)
//   FOR_SOMEBODY        `{ app, place }`: a place of an app whose page comes up for nobody and asks by itself
//   PUBLIC              `{ app, place, press, asks }`: a place whose page comes up for anybody, and asks only when its
//                       own button (`press`, a selector in its page) is pressed; `asks`: a path of that same app
//                       whose page asks by itself
//   OWN, OWN_FOR_SOMEBODY  the same two kinds of place, of an app the dock frames for an account
//   ask(frame)          the page in `frame` asks for sign-in by the library's own call, with nobody's press
//   say(frame, words)   the window of `frame` says `words` to the top of its tab (the dock), as they are
//   inner(frame)        a frame of the app's own origin inside its page: a window that is no slot's
//   elsewhere(frame, words)  the page in `frame` takes its frame to a document of ANOTHER origin that says `words`
//                       to the dock as it starts, and whose load is held open; resolves with that origin and `release`
//   hold(app)           the app's own answers are held back until the returned function is called
//   picture(name)
//
// A step never waits a fixed time. That NOTHING happened is held by something that did: the tab's own ears heard
// the words arrive (they are told before the dock's listener runs, in the same turn), and what the dock does with an
// asking it does at once (the place it keeps, and its words that it is taking them, are there before it returns).

export const CALL = "Sign up / Sign in";
export const SENT_KEY = "psibase-home-visitor-sent";
export const T = 15000;
const GOING = /opens for somebody who is signed in\. Taking you to the sign-in page\./;
const LINE = /did not open here for somebody who is not signed in/;

/**
 * THE WALK'S EARS, in every top document of the context, before any script of the page: each press a top document
 * took; and, in the dock's document, each `account` word it was sent, with the origin the browser reports and the
 * slot whose own frame window sent it (null: no slot's), and each line the dock put over an app's place, with how the
 * frame in front stood at that moment (drawn or not, inert or not, whether the keys are in it, greeted or not, its
 * slot's cover).
 */
export const ears = async (context, heard) => {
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
                if (!m || m.dock !== 1 || m.type !== "account") return;
                let slot = null;
                for (const f of document.querySelectorAll("#stage > iframe")) if (f.contentWindow === e.source) slot = f.dataset.app ?? "";
                window.__walkHeard?.({ asks: e.origin, slot, want: typeof m.want === "string" ? m.want : null, mark: m.walk ?? null, known: window.__home?.account === undefined ? "not yet" : window.__home.account === null ? "nobody" : "somebody" });
            },
            true,
        );
        const watch = () => {
            const note = document.getElementById("note");
            if (!note) return;
            const say = () => {
                if (note.hidden) return;
                const front = window.__home?.active;
                const frame = front ? document.querySelector(`#stage > iframe[data-app="${front}"]`) : null;
                window.__walkHeard?.({
                    note: note.innerText.replace(/\s+/g, " ").trim(),
                    presses: note.querySelectorAll("button, a").length,
                    at: window.location.pathname,
                    known: window.__home?.account === undefined ? "not yet" : window.__home.account === null ? "nobody" : "somebody",
                    cover: front ? (window.__home.slots?.[front]?.cover ?? null) : null,
                    greeted: front ? (window.__home.slots?.[front]?.greeted ?? null) : null,
                    drawn: !!frame && getComputedStyle(frame).visibility !== "hidden" && getComputedStyle(frame).display !== "none",
                    inert: !!frame?.inert,
                    keys: !!frame && document.activeElement === frame,
                });
            };
            new MutationObserver(say).observe(note, { childList: true, subtree: true, attributes: true, characterData: true });
            say();
        };
        if (document.readyState === "loading") window.addEventListener("DOMContentLoaded", watch);
        else watch();
    });
};

/** Waits, asking again and again, until `held()` answers something: no fixed time is waited. Undefined: it never did. */
export const until = async (held, ms = T) => {
    const end = Date.now() + ms;
    for (;;) {
        const now = await held();
        if (now) return now;
        if (Date.now() > end) return undefined;
        await new Promise((go) => setTimeout(go, 20));
    }
};

/** The slot's own frame of `app`, as the tab has it. */
export const slotFrame = async (t, app) => (await t.page.locator(`#stage > iframe[data-app="${app}"]`).elementHandle({ timeout: T })).contentFrame();

/**
 * The place of `app` as the dock's document has it now. (The tab is leaving, or has left, the dock's page: nothing of
 * the place is there, and `at` is the tab's address whole. So a tab that was taken away is read as that, and not as a
 * walk that could not go on.)
 */
export const placeOf = (t, app) =>
    spotOf(t, app).catch(() => ({ account: "not yet", active: null, frame: false, drawn: false, inert: false, covered: false, greeted: null, cover: null, note: "", presses: 0, call: "", panel: null, kept: null, restored: false, at: t.page.url() }));
const spotOf = (t, app) =>
    t.page.evaluate(
        ([a, key]) => {
            const frame = document.querySelector(`#stage > iframe[data-app="${a}"]`);
            const note = document.getElementById("note");
            const cover = document.getElementById("cover");
            const me = document.getElementById("me");
            if (!window.__home) throw new Error("not the dock's page");
            return {
                account: window.__home?.account === undefined ? "not yet" : window.__home.account,
                active: window.__home?.active ?? null,
                frame: !!frame,
                drawn: !!frame && getComputedStyle(frame).visibility !== "hidden" && getComputedStyle(frame).display !== "none",
                inert: !!frame?.inert,
                covered: !!cover && !cover.hidden,
                greeted: window.__home?.slots?.[a]?.greeted ?? null,
                cover: window.__home?.slots?.[a]?.cover ?? null,
                note: !note || note.hidden ? "" : note.innerText.replace(/\s+/g, " ").trim(),
                presses: !note || note.hidden ? 0 : note.querySelectorAll("button, a").length,
                call: me?.innerText.replace(/\s+/g, " ").trim() ?? "",
                panel: window.__home?.panel ?? null,
                kept: sessionStorage.getItem(key),
                restored: !!window.__restored,
                at: `${location.pathname}${location.search}`,
            };
        },
        [app, SENT_KEY],
    );

/**
 * The dock's page is up for nobody with `app` in front and its page come up: said hello, drawn, and its own script
 * done. `again`: the part held this once already, and here it is only what the next step stands on.
 */
const shownToNobody = async (t, { app, place }, where, again = false) => {
    const up = await t.page
        .waitForFunction((a) => window.__home?.account === null && window.__home.active === a && window.__home.slots?.[a]?.greeted === true, app, { timeout: T })
        .then(() => true)
        .catch(() => false);
    if (!t.need(up, `${where}: the page of @${app} did not come up for somebody who is not signed in (it said no hello to the dock)`)) return undefined;
    const frame = await slotFrame(t, app);
    // (Its own script has run to its end: it was told that nobody is signed in.)
    await frame.waitForFunction(() => document.body?.dataset.who !== undefined, null, { timeout: T }).catch(() => undefined);
    const told = await frame.evaluate(() => document.body.dataset.who).catch(() => undefined);
    if (!t.need(told === "null", `${where}: the page was not told at its hello that nobody is signed in (${told})`)) return undefined;
    const spot = await placeOf(t, app);
    const shown = spot.drawn && !spot.inert && !spot.covered && spot.note === "" && spot.at === place;
    if (again) return t.need(shown, `${where}: the page is not what is shown at ${place} (${JSON.stringify(spot)})`) ? frame : undefined;
    // FAULT CAUGHT: a visitor's page is covered, or takes no press, whether it asked for somebody or not.
    t.check(shown, `${where}: the page is what is shown at ${place}, with nothing of the dock's over it (${JSON.stringify(spot)})`);
    return frame;
};

/**
 * THE TAB ARRIVED AT THE NETWORK'S SIGN-IN PAGE, BY THE DOCK'S OWN ROUND: asked for `home`, to come back to `place`
 * (the tab's own address when it left, and nothing else), as a round somebody asked for. `from`: where in `heard` the
 * way there began. `own`: how many presses the walk itself made in the app's page on the way (a top document hears
 * none of them, and took none of its own).
 */
export const taken = async (t, from, { app, place }, where, { marked } = {}) => {
    await t.page.waitForURL((u) => t.signIn(u), { timeout: T }).catch(() => undefined);
    const at = new URL(t.page.url());
    // FAULT CAUGHT: the page's asking starts no round (the visitor is left at the app's own sentence, or at the dock's line).
    if (!t.check(t.signIn(at), `${where}: the dock took the visitor to the network's sign-in page (the tab is at ${t.page.url().slice(0, 140)})`)) return false;
    // FAULT CAUGHT: the place to come back to, or the app the round is for, is something the message said.
    t.check(at.searchParams.get("app") === "home" && at.searchParams.get("path") === place && at.searchParams.get("asked") === "1", `${where}: the round is the dock's own, to come back to ${place} (the sign-in page was opened with app=${at.searchParams.get("app")} path=${at.searchParams.get("path")} asked=${at.searchParams.get("asked")})`);
    const since = t.heard.slice(from);
    const presses = since.filter((h) => h.press !== undefined);
    t.need(presses.length === 0, `${where}: a top document took a press on the way (${JSON.stringify(presses)})`);
    const asks = since.filter((h) => h.asks !== undefined);
    t.need(
        asks.some((a) => a.asks === t.originOf(app) && a.slot === app && a.want === "sign-in" && (marked === undefined || a.mark === marked) && a.known === "nobody"),
        `${where}: the round came from something other than the asking of the page of @${app}, from its slot's own frame, at its own origin, with the dock knowing nobody is signed in (${JSON.stringify(asks)})`,
    );
    const notes = since.filter((h) => h.note !== undefined);
    const going = notes.filter((n) => GOING.test(n.note));
    // FAULT CAUGHT: the dock takes the tab away and says nothing over the place meanwhile.
    t.check(going.length > 0, `${where}: the dock said it was taking them to sign in (${JSON.stringify(notes.map((n) => n.note))})`);
    t.check(notes.every((n) => n.presses === 0 && !LINE.test(n.note)), `${where}: no other line of the dock's on the way, and no press in any (${JSON.stringify(notes.map((n) => n.note))})`);
    // FAULT CAUGHT: the page that asked stays drawn, or takes presses and keys, under the dock's words.
    if (going.length) t.check(going[0].greeted === true && !going[0].drawn && going[0].inert && !going[0].keys, `${where}: the page had come up (it said hello), and from its asking on it is not drawn and takes no press and no key (${JSON.stringify(going[0])})`);
    return true;
};

/**
 * BACK AT THE PLACE, NOBODY STILL: the dock's line is over it, no second round. Either the page was loaded anew and
 * asked again (the ears heard it, and the dock ruled "line"), or the browser showed the page again as it was.
 */
export const atTheLine = async (t, from, { app, place }, where) => {
    const line = t.page
        .waitForFunction(() => window.__home?.account === null && !document.getElementById("note")?.hidden && /did not open here/.test(document.getElementById("note").innerText), null, { timeout: T })
        .then(() => "line")
        .catch(() => "never");
    const away = t.page
        .waitForURL((u) => t.signIn(u), { timeout: T })
        .then(() => "away")
        .catch(() => "never");
    const first = await Promise.race([line, away]);
    // FAULT CAUGHT: back from the sign-in page the page's asking sends the visitor there again (a tab Back cannot leave).
    if (!t.check(first === "line", `${where}: no second round: the visitor is at the dock's line, not taken away again${first === "line" ? "" : first === "away" ? ` (THE TAB IS AT ${t.page.url().slice(0, 120)})` : " (the dock's line never came)"}`)) return undefined;
    const spot = await placeOf(t, app);
    const since = t.heard.slice(from);
    if (!spot.restored) {
        const asks = since.filter((h) => h.asks !== undefined);
        t.need(asks.some((a) => a.asks === t.originOf(app) && a.slot === app && a.want === "sign-in" && a.known === "nobody"), `${where}: loaded anew, the page did not ask again from its slot's own frame (${JSON.stringify(asks)})`);
    }
    t.need(spot.at === place, `${where}: the tab is not at ${place} (${spot.at})`);
    // FAULT CAUGHT: the dock's line does not point to the bar's call.
    t.check(LINE.test(spot.note) && spot.note.includes(CALL) && spot.presses === 0, `${where}: the dock's line stands, pointing to the bar's call, with no press of its own ("${spot.note}", ${spot.presses} presses)`);
    // FAULT CAUGHT: the page that asked is drawn, or takes presses and keys, under the dock's line.
    t.check(spot.frame && !spot.drawn && spot.inert && spot.covered, `${where}: the page under the line is not drawn and takes no press (${JSON.stringify({ frame: spot.frame, drawn: spot.drawn, inert: spot.inert, covered: spot.covered })})`);
    t.need(spot.call === CALL, `${where}: the bar's account control is not the call to sign in ("${spot.call}")`);
    // FAULT CAUGHT: the record of having taken them outlives the line (asked for again, they would not be taken).
    t.check(spot.kept === null, `${where}: nothing is kept of having taken them (${spot.kept})`);
    return spot;
};

/**
 * WORDS WERE SAID TO THE DOCK AND NOBODY WAS TAKEN: the ears heard them arrive (`from`: where in `heard`; `which`:
 * what tells them), and the dock, which rules on an asking at once, neither keeps a place nor said it was taking them.
 */
export const nothingStarted = async (t, from, app, place, which, where) => {
    const arrived = await until(() => t.heard.slice(from).find((h) => h.asks !== undefined && which(h)));
    // (Words that never reached the dock hold nothing.)
    if (!t.need(!!arrived, `${where}: the words did not reach the dock's document (${JSON.stringify(t.heard.slice(from).filter((h) => h.asks !== undefined))})`)) return undefined;
    const spot = await placeOf(t, app);
    const since = t.heard.slice(from);
    // FAULT CAUGHT (said where each use of this is): the dock starts a round for words it must not take.
    t.check(spot.at === place && !since.some((h) => h.note !== undefined && GOING.test(h.note)) && !GOING.test(spot.note) && spot.kept === null, `${where}: NOBODY IS TAKEN: the tab is where it was, the dock did not say it was taking them, and it keeps no place for a round (at ${spot.at}, "${spot.note}", kept ${spot.kept})`);
    return { spot, arrived };
};

// ---------------------------------------------------------------------
// The steps.

/** 1. A PAGE THAT ASKS BY ITSELF: taken once; back as nobody, the dock's line; the same document a second time; a reload: taken again. */
export const unpressed = async (t) => {
    const { app, place } = t.FOR_SOMEBODY;
    let from = t.heard.length;
    await t.page.goto(`${t.home}${place}`);
    if (!(await taken(t, from, t.FOR_SOMEBODY, "nobody signed in, at a place whose page asks for sign-in by itself"))) return;
    await t.picture("1-sign-in");

    from = t.heard.length;
    await t.page.goBack();
    const spot = await atTheLine(t, from, t.FOR_SOMEBODY, "Back from the sign-in page");
    if (!spot) return;
    await t.picture("2-line");

    // THE SAME DOCUMENT ASKS A SECOND TIME: ruled on once for a frame, it takes nobody. (The record was taken when the
    // line was shown, so a second ruling would start a round.)
    from = t.heard.length;
    await t.ask(await slotFrame(t, app));
    // FAULT CAUGHT: a second asking from the same document takes the visitor away after all.
    const twice = await nothingStarted(t, from, app, place, (h) => h.asks === t.originOf(app) && h.slot === app && h.want === "sign-in", "the same document asks a second time");
    if (twice) t.check(/did not open here/.test(twice.spot.note) && !twice.spot.drawn && twice.spot.inert, `the same document asks a second time: the dock's line still stands over the place ("${twice.spot.note}")`);

    // ASKED FOR AGAIN (a reload): the round again.
    from = t.heard.length;
    await t.page.reload();
    // FAULT CAUGHT: once the line was shown at a place, nobody is ever taken from it again.
    await taken(t, from, t.FOR_SOMEBODY, "the place loaded again after the line");
};

/** 2. A PAGE THAT ASKS ONLY WHEN ITS OWN BUTTON IS PRESSED: the same rule, whoever pressed; and the bar's call after the line. */
export const pressed = async (t) => {
    const { app, place, press } = t.PUBLIC;
    await t.page.goto(`${t.home}${place}`);
    let frame = await shownToNobody(t, t.PUBLIC, "nobody signed in, at a place whose page shows its own button");
    if (!frame) return;
    t.need(!t.heard.some((h) => h.asks !== undefined), `the page asked for something by itself (${JSON.stringify(t.heard.filter((h) => h.asks !== undefined))})`);
    await t.picture("3-public");
    let from = t.heard.length;
    await frame.locator(press).click();
    // FAULT CAUGHT: a press on the app's own "Sign in" does nothing for a visitor.
    if (!(await taken(t, from, t.PUBLIC, "one press on the page's own button"))) return;

    from = t.heard.length;
    await t.page.goBack();
    await t.page.waitForFunction(() => window.__home?.account === null, null, { timeout: T }).catch(() => undefined);
    // THE SAME BUTTON AGAIN, at the same place, as nobody: once for a place, whoever pressed. The dock's line, which
    // points to the bar's call. (Where the browser showed the dock's page again as it was, the page that asked is
    // under the dock's line already and has no button to press: the line is held, and nothing is pressed.)
    if (await t.page.evaluate(() => !!window.__restored)) {
        if (!(await atTheLine(t, from, t.PUBLIC, "Back from the sign-in page, the page shown again as it was"))) return;
    } else {
        frame = await shownToNobody(t, t.PUBLIC, "Back from the sign-in page", true);
        if (!frame) return;
        if (!t.need((await placeOf(t, app)).kept !== null, "Back from the sign-in page: the dock does not keep that it took them from here")) return;
        from = t.heard.length;
        await frame.locator(press).click();
        const again = await nothingStarted(t, from, app, place, (h) => h.asks === t.originOf(app) && h.slot === app && h.want === "sign-in", "the page's own button pressed again at the same place");
        // FAULT CAUGHT: a page's asking is ruled once for a place only when nobody pressed.
        if (again) t.check(LINE.test(again.spot.note) && again.spot.note.includes(CALL) && !again.spot.drawn && again.spot.inert && again.spot.presses === 0, `the page's own button pressed again at the same place: the dock's line, pointing to the bar's call (${JSON.stringify(again.spot)})`);
        await t.picture("4-line-after-press");
    }
    // THE BAR'S OWN CALL, as the line says: one press, and the same round.
    from = t.heard.length;
    await t.page.locator("#me").click();
    await t.page.waitForURL((u) => t.signIn(u), { timeout: T }).catch(() => undefined);
    const at = new URL(t.page.url());
    // FAULT CAUGHT: after the dock's line the bar's own call takes nobody anywhere (the line points to a call that does nothing).
    t.check(t.signIn(at) && at.searchParams.get("app") === "home" && at.searchParams.get("path") === place, `the bar's call, pressed once, is the same round (${t.page.url().slice(0, 140)})`);
    t.need(t.heard.slice(from).filter((h) => h.press !== undefined).length === 1, `the bar's call did not take one press (${JSON.stringify(t.heard.slice(from).filter((h) => h.press !== undefined))})`);
};

/** 3. WORDS THAT START NOTHING: another window, another word, another origin, a page the dock did not load. */
export const startsNothing = async (t) => {
    const { app, place } = t.PUBLIC;
    const words = (mark) => ({ dock: 1, type: "account", want: "sign-in", walk: mark });
    await t.page.goto(`${t.home}${place}`);
    const frame = await shownToNobody(t, t.PUBLIC, "nobody signed in, at a page that asks for nothing by itself");
    if (!frame) return;
    const shown = (spot, where) => t.check(spot.drawn && !spot.inert && !spot.covered && spot.note === "", `${where}: the app's page is still what is shown (${JSON.stringify({ drawn: spot.drawn, inert: spot.inert, covered: spot.covered, note: spot.note })})`);

    // A WINDOW OF THE APP'S OWN ORIGIN THAT IS NO SLOT'S: a frame inside the app's page says the library's words.
    let from = t.heard.length;
    await t.say(await t.inner(frame), words("inner"));
    // FAULT CAUGHT: the dock takes the asking by its origin alone (the slot's own frame window is not held).
    const inner = await nothingStarted(t, from, app, place, (h) => h.mark === "inner" && h.asks === t.originOf(app) && h.slot === null, "the library's words from a window of the app's origin that is no slot's");
    if (inner) shown(inner.spot, "the library's words from a window that is no slot's");

    // THE SIGN-IN PAGE'S OWN WORDS, SAID BY THE APP'S PAGE, with an address of the page's choosing: nothing, and the
    // address is asked of nobody.
    from = t.heard.length;
    await t.say(frame, { dock: 1, type: "account", want: "go", href: `${t.originOf("evil7")}/taken?by=go`, walk: "go" });
    // FAULT CAUGHT: an app's page sends the tab to an address it names.
    const go = await nothingStarted(t, from, app, place, (h) => h.mark === "go" && h.slot === app, "the sign-in page's own words, said by the app's page with an address");
    if (go) shown(go.spot, "the sign-in page's own words from the app's page");
    t.check(!t.asked().some((a) => a.startsWith("evil7.")), `the sign-in page's own words from the app's page: the address they named was asked of nobody (${JSON.stringify(t.asked().filter((a) => a.startsWith("evil7.")))})`);

    // A DOCUMENT OF ANOTHER ORIGIN IN THE SLOT'S OWN FRAME, BEFORE THE DOCK HAS SEEN ITS LOAD: the page takes its frame
    // elsewhere, and what is there says the library's words as it starts. The window is the slot's own; the origin is
    // not the app's.
    from = t.heard.length;
    const other = await t.elsewhere(frame, words("elsewhere"));
    // FAULT CAUGHT: the dock takes the asking by the window alone (the origin the browser reports is not held).
    const elsewhere = await nothingStarted(t, from, app, place, (h) => h.mark === "elsewhere" && h.asks === other.origin && h.slot === app, "the library's words from another origin in the slot's own frame");
    // (The dock had not yet seen that load when they came: so it is the origin alone that refused them.)
    if (elsewhere) t.need(elsewhere.spot.cover !== "left", `the library's words from another origin: the dock had seen that load before they came (cover "${elsewhere.spot.cover}")`);
    await other.release();
    await t.page.waitForFunction((a) => window.__home.slots?.[a]?.cover === "left", app, { timeout: T }).catch(() => undefined);
    if (!t.need((await placeOf(t, app)).cover === "left", "the frame that went elsewhere by itself is not covered once the dock has seen its load")) return;

    // A PAGE THE DOCK DID NOT LOAD HAS NO SAY, though it is of the app's own origin in the slot's own frame: the frame
    // comes back to the app by itself, and that page asks by the library.
    const gone = await slotFrame(t, app);
    await gone.evaluate((to) => window.location.replace(to), `${t.originOf(app)}${t.PUBLIC.asks}`).catch(() => undefined);
    from = t.heard.length;
    // FAULT CAUGHT: a page the dock did not load, at the app's own origin, has the visitor taken to sign in.
    await nothingStarted(t, from, app, place, (h) => h.asks === t.originOf(app) && h.slot === app && h.want === "sign-in" && h.mark === null, "the library's own asking from a page the dock did not load");
};

/** 4. NOTHING THE MESSAGE CARRIES IS USED: an asking dressed with an address, a path, an app and a name is the plain asking. */
export const planted = async (t) => {
    const { app, place } = t.PUBLIC;
    await t.page.goto(`${t.home}${place}`);
    const frame = await shownToNobody(t, t.PUBLIC, "nobody signed in, before the dressed asking");
    if (!frame) return;
    const from = t.heard.length;
    await t.say(frame, { dock: 1, type: "account", want: "sign-in", walk: "dressed", href: `${t.originOf("evil7")}/taken?by=href`, path: "/@evil7/after?x=1", app: "evil7", account: "mallory7", to: `${t.originOf("evil7")}/to` });
    const there = await taken(t, from, t.PUBLIC, "an asking that carries an address, a path, an app and a name", { marked: "dressed" });
    // FAULT CAUGHT: the tab goes where the message says.
    const asked = t.asked();
    t.check(!asked.some((a) => a.startsWith("evil7.")), `the planted address was asked of nobody (${JSON.stringify(asked.filter((a) => a.startsWith("evil7.")))})`);
    if (!there) return;
    const at = new URL(t.page.url());
    // FAULT CAUGHT: the round comes back to the place the message names.
    t.check(![...at.searchParams.values()].some((v) => /evil7|mallory7/.test(v)), `nothing the message carried is in the sign-in page's address (${at.search})`);
};

/** 5. ONLY FOR THE APP IN FRONT: a page that asks behind the welcome takes nobody anywhere until its place is in front. */
export const behind = async (t) => {
    const { app, place } = t.FOR_SOMEBODY;
    const letGo = await t.hold(app);
    let from = t.heard.length;
    // (Not waited for whole: the app's frame is part of the page's load, and its answer is what is held back.)
    await t.page.goto(`${t.home}${place}`, { waitUntil: "domcontentloaded" });
    await t.page.waitForFunction((a) => window.__home?.account === null && !!window.__home.slots?.[a], app, { timeout: T });
    await t.page.locator("#net").click();
    const welcomed = await t.page
        .waitForFunction(() => !document.getElementById("welcome").hidden && location.pathname === "/", null, { timeout: T })
        .then(() => true)
        .catch(() => false);
    if (!t.need(welcomed, "one press on the network's button: the welcome is not in front")) return;
    await letGo();
    // FAULT CAUGHT: a page that asks behind the welcome takes the visitor away from the welcome.
    const asked = await nothingStarted(t, from, app, "/", (h) => h.asks === t.originOf(app) && h.slot === app && h.want === "sign-in", "the page asks behind the welcome");
    if (!asked) return;
    from = t.heard.length;
    await t.page.goBack();
    await t.page.waitForURL((u) => t.signIn(u), { timeout: T }).catch(() => undefined);
    const at = new URL(t.page.url());
    // FAULT CAUGHT: a page that asked before it was in front is forgotten: in front, the visitor is left where they are.
    t.check(t.signIn(at) && at.searchParams.get("app") === "home" && at.searchParams.get("path") === place, `back at its place, whose page asked behind the welcome: the dock takes them (${t.page.url().slice(0, 140)})`);
    const going = t.heard.slice(from).filter((h) => h.note !== undefined && GOING.test(h.note));
    t.check(going.length > 0 && !going[0].drawn && going[0].inert, `back at its place: the dock said it was taking them, over a page that is not drawn (${JSON.stringify(going[0] ?? null)})`);
};

/**
 * 6. AN ACCOUNT'S PAGE ASKS, pressed for and not: its own panel in the bar, as before, and never a round. `name`: who
 * is signed in; `same(a, b)`: whether two names are one account (by number).
 */
export const account = async (t, name, same) => {
    const { app, place, press } = t.OWN;
    const settled = async (where) => {
        const up = await t.page
            .waitForFunction((a) => typeof window.__home?.account === "string" && window.__home.active === a && window.__home.slots?.[a]?.greeted === true, app, { timeout: T })
            .then(() => true)
            .catch(() => false);
        if (!t.need(up, `${where}: the dock is not open as an account with the page of @${app} in front`)) return undefined;
        const frame = await slotFrame(t, app);
        await frame.waitForFunction(() => document.body?.dataset.who !== undefined, null, { timeout: T }).catch(() => undefined);
        const told = await frame.evaluate(() => document.body.dataset.who).catch(() => "");
        const spot = await placeOf(t, app);
        // (Who is signed in is compared by the account's number, never by its text.)
        if (!t.need(same(String(spot.account), name) && same(String(told), name), `${where}: the dock, or the page at its hello, does not have the account that is signed in (by number)`)) return undefined;
        if (!t.need(spot.panel === null && spot.drawn && !spot.inert && spot.note === "", `${where}: the page is not what is shown, or the bar has something open (${JSON.stringify({ panel: spot.panel, drawn: spot.drawn, inert: spot.inert, note: spot.note })})`)) return undefined;
        return frame;
    };
    const panelOnly = async (from, which, where) => {
        const heard = await until(() => t.heard.slice(from).find((h) => h.asks !== undefined && which(h)));
        if (!t.need(!!heard && heard.known === "somebody", `${where}: the words did not reach the dock's document while it knew somebody is signed in (${JSON.stringify(heard ?? null)})`)) return;
        // FAULT CAUGHT: an account's page asking for sign-in no longer opens the account's panel.
        const open = await t.page
            .waitForFunction(() => window.__home.panel === "me" && document.body.dataset.panel === "me", null, { timeout: T })
            .then(() => true)
            .catch(() => false);
        t.check(open, `${where}: the account's own panel is open in the bar`);
        const spot = await placeOf(t, app);
        // FAULT CAUGHT: somebody who is signed in is taken to the sign-in page by an app's page, or to an address it names.
        t.check(spot.at === place && !t.heard.slice(from).some((h) => h.note !== undefined) && spot.note === "" && spot.kept === null && !t.asked().some((a) => /\/sign-in\.html/.test(a)), `${where}: NOBODY IS TAKEN ANYWHERE: the tab is where it was, the dock said nothing over the place and keeps no place for a round (${JSON.stringify({ at: spot.at, note: spot.note, kept: spot.kept, signIn: t.asked().filter((a) => /\/sign-in\.html/.test(a)) })})`);
        // FAULT CAUGHT: an account's page that asked is covered as a visitor's is.
        t.check(spot.drawn && !spot.inert && !spot.covered, `${where}: the app's page is still drawn under the panel, and not covered (${JSON.stringify({ drawn: spot.drawn, inert: spot.inert, covered: spot.covered })})`);
    };

    await t.page.goto(`${t.home}${place}`);
    let frame = await settled("signed in, at the place of an app");
    if (!frame) return;
    let from = t.heard.length;
    await frame.locator(press).click();
    await panelOnly(from, (h) => h.asks === t.originOf(app) && h.slot === app && h.want === "sign-in", "one press on the page's own button");
    await t.picture(`5-panel-${name.length}`);

    // NOT PRESSED FOR, and dressed with an address: the same, and the address is asked of nobody.
    await t.page.reload();
    frame = await settled("loaded again");
    if (!frame) return;
    from = t.heard.length;
    await t.say(frame, { dock: 1, type: "account", want: "sign-in", walk: "unpressed", href: `${t.originOf("evil7")}/taken?by=account` });
    await panelOnly(from, (h) => h.mark === "unpressed" && h.slot === app, "the page asks with nobody's press, and an address");
    // FAULT CAUGHT: an account's page sends the tab to an address its asking names.
    t.check(!t.asked().some((a) => a.startsWith("evil7.")), `the planted address was asked of nobody (${JSON.stringify(t.asked().filter((a) => a.startsWith("evil7.")))})`);
};

/**
 * 7. WHILE IT IS NOT KNOWN WHO IS SIGNED IN: a page that asks takes nobody anywhere and gets none of the dock's words;
 * when the network answers that somebody is, they are at the app's page as themselves. `answer()`: the network's
 * answer is let go. Resolves false where this browser made no frame before the answer (the step then holds nothing).
 */
export const notKnownYet = async (t, name, same, answer) => {
    const { app, place } = t.OWN_FOR_SOMEBODY;
    const from = t.heard.length;
    await t.page.goto(`${t.home}${place}`, { waitUntil: "domcontentloaded" });
    await t.page.waitForFunction(() => window.__home !== undefined, null, { timeout: T });
    // (A person at the address bar: the same address with a mark after `#`. The dock reads its address again, and
    // frames the app for who it has, which is nobody so far.)
    await t.page.goto(`${t.home}${place}#again`, { waitUntil: "commit" }).catch(() => undefined);
    const framed = await until(() => t.heard.slice(from).find((h) => h.asks !== undefined && h.slot === app && h.want === "sign-in"), 4000);
    if (!framed) {
        await answer();
        return false;
    }
    if (!t.need(framed.known === "not yet", `the page did not ask while the dock did not yet know who is signed in (${JSON.stringify(framed)})`)) {
        await answer();
        return true;
    }
    const spot = await placeOf(t, app);
    // FAULT CAUGHT: the dock rules on a page's asking by who it has so far (nobody) instead of who it KNOWS is there.
    t.check(spot.account === "not yet" && spot.at.startsWith(place) && spot.kept === null && spot.note === "" && !t.heard.slice(from).some((h) => h.note !== undefined), `NOTHING: the tab is where it was, no place is kept, and the dock put no words over the place (at ${spot.at}, "${spot.note}", ${JSON.stringify(t.heard.slice(from).filter((h) => h.note !== undefined).map((n) => n.note))})`);
    await answer();
    const up = await t.page
        .waitForFunction((a) => typeof window.__home?.account === "string" && window.__home.active === a && window.__home.slots?.[a]?.greeted === true, app, { timeout: T })
        .then(() => true)
        .catch(() => false);
    const after = await placeOf(t, app);
    // FAULT CAUGHT: somebody who is signed in, on a slow line, is sent to the sign-in page by an app's page.
    t.check(up && same(String(after.account), name) && after.at.startsWith(place) && after.drawn && after.note === "" && after.kept === null, `the network answered that somebody is signed in: they are at the app's page as themselves, taken nowhere (${JSON.stringify({ at: after.at, drawn: after.drawn, note: after.note, kept: after.kept })})`);
    t.check(!t.asked().some((a) => /\/sign-in\.html/.test(a)), "the sign-in page was asked for by nobody");
    return true;
};
