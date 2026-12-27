// SWITCHING AN APP TO ANOTHER OF ITS ACCOUNTS: the page in between
// (gofractally/psibase#2390, "Switching in two loads").
//
// An app's page sends the visitor here (common-lib `account.switchTo(name)`)
// when the app is entered as one account and the visitor picked another the
// app has been entered as before:
//
//     /switch.html?app=<app>&account=<name>&path=<path>&n=<one-use value>[&enter=<request>]
//
// This page is the supervisor's, and a top-level page: it reads the
// supervisor's own records, says what is about to happen, and does it. The
// app's page is handed nothing: no token, no code, nothing in an address.
//
// WHAT IT ASKS. "Switch account on <app>? You are signed in as alice.
// Switch to bob.", with "Stay as alice" and "Switch to bob", and a box
// "Don't ask again for <app>". The address that brought the visitor here
// was made by the app's page, so nothing in it is taken for the visitor's
// wish: an app's script can navigate here as easily as a press can.
//
// WHEN IT GOES ON BY ITSELF. Only when the visitor ticked the box for this
// app before (fast-switch.ts) AND the node says the navigation that loaded
// this page was started by the visitor's own action (`visitorStarted`), AND
// this address has not been used before in this tab (`n`: a reload carries
// the visitor's mark too, and Back shows an address again). Then it says
// "Switching to bob on <app>..." for a moment and goes on. In every other
// case it asks.
//
// HOW IT SWITCHES. As the sign-in page enters an app as an account this
// browser holds (main.ts `enterApp`), by the same calls: the account is
// logged in to the app through the plugins (`loginFor`: the vault signs the
// login, the app's host gets its session), and the device's record of who
// the app is entered as is written. What follows depends on the browser:
//   - storage shared: the account's session is posted to the app host's
//     `/common/enter` with `mode=switch`, which the node takes only from
//     this origin, only for a host an account is entered on, and only for
//     a live account's session; then the visitor is sent to the page they
//     were on, in place of this one. Two loads: this page, and the app.
//   - a framed origin's storage kept apart (Safari): the supervisor's and
//     the vault's frames under the app's pages do not see what was written
//     here, and follow a new account only when the vault's frame there
//     believes a statement signed with the account's own key, which it
//     takes from the app's ENTERING PAGE alone (Vault enter/statement.ts).
//     So the round ends as the sign-in page's does: the vault's frame here
//     signs the statement for the request the app's page fetched before the
//     visitor left it (`enter`), and the session goes to the entering page
//     with the statement in the address's fragment. `mode=switch` is not
//     used there: its answer goes straight to the app's page, the frames
//     under which would still act as the account that was left. Four
//     loads: this page, this page once more to post in place of itself
//     (last-step.ts), the entering page, the app.
//
// ANYTHING THIS PAGE CANNOT VOUCH FOR goes to the sign-in page's own round
// instead (`toSignIn`), which checks everything from the start: an app
// that is not entered, an account this browser does not hold or the app
// was never entered as, a name that only redirects, no request where one
// is needed, a login that fails.
//
// IN A WINDOW OF ITS OWN (`popup=1`, and a page that opened this window and
// answers for it). The app's page opens this page in a new window on the
// visitor's press and stays as it is: it does not unload, and is told the
// outcome. Then:
//   - WHO OPENED IT is established by the browser, not by the address: this
//     page posts a hello to `window.opener` (to any origin: it carries the
//     address's one-use value and nothing else), and the opener's origin is
//     the `origin` of the answer whose `source` is that very window. The
//     app is the app of THAT origin; the address's `app` must be it, and
//     its host must be the one that serves the app, or this page refuses
//     and does nothing. So a page can open this window only for its own
//     app. The vault's request follows from the same window, in a message
//     of its own, when the opener's page has had the vault's frame there
//     make it (it is made now, not before the press: common-lib account.ts
//     says why), so that nothing but names is in this window's address.
//   - the question is as ever. With the box set for the app it goes on by
//     itself WITHOUT the visitor's mark on the navigation: the mark is what
//     tells a press from a script in a navigation any page can make for any
//     app, and here neither is in doubt in that way. A browser opens a
//     window for a page only on the visitor's own action in that page, and
//     this window acts for the app of the page that opened it and no
//     other, which is the app the visitor set the box for. (The mark rule
//     stays for a visit in the same window.)
//   - the switch is made here as in the same window (`loginFor`, the
//     node's `mode=switch`), and then THE FRAMES UNDER THE OPENER'S PAGE
//     are told, directly: this page posts to each frame of the opener's
//     that is the supervisor's own (target origin: this origin, so no other
//     frame can receive it), the one message such a frame takes from a
//     window that is not its page (../entered-message.ts). Where a framed
//     origin's storage is kept apart (Safari) it carries the statement the
//     vault's frame here signed for the opener's request, which the vault's
//     frame there checks as it checks one from an entering page. The app's
//     page never holds the statement, and cannot withhold it.
//   - the opener is told the outcome (a word and the account's name, to
//     its own origin), and the window closes. A visitor who closes it
//     first changed nothing.
// Whatever this page cannot vouch for in a window of its own is handed
// back: the opener is told `fallback`, and its library makes the round in
// the same window, from the start.
//
// NOT IN A FRAME. A frame cannot tell that it is not covered, and a press
// here changes who an app acts as: the page does nothing when it is framed
// (and its content policy refuses to be).
import { settleArrivals } from "../arrived-list";
import { takeAsked } from "../asked-list";
import { ENTERED, ENTERED_DONE } from "../entered-message";
import { leaveBy, submitting } from "./last-step";
import { loadGuestSession, rootHost } from "../guest-session";
import { serviceFromOrigin } from "../host/origin";
import { lifeOf } from "../token-life";
import { accountNamePattern as ACCOUNT_NAME } from "../../../../../shared-ui/lib/account-form.ts";
import { readDestination, resolveAppOrigin, servedAsAsked, siblingOrigin } from "./destination";
import { accountFor, connectedAccounts, inHere, loginFor, rememberChoice, tokenFor } from "./device";
import { isFast, setFast } from "./fast-switch";
import { noteSent } from "./switch-sent";
import { vaultEnterAs, vaultSharesStorage } from "./passkey";

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;

const rootName = rootHost().replace(/:\d+$/, "");
const query = new URLSearchParams(window.location.search);
const destination = readDestination(query);
const wanted = query.get("account") ?? "";
/** How a person reads the app: its host, as the sign-in page names it. */
const appName = `${destination.app}.${rootName}`;

const show = (view: "ask" | "working") => {
    for (const v of ["ask", "working"]) $(`view-${v}`).hidden = v !== view;
};

/**
 * The sign-in page's own round for this switch: its account step, which
 * enters the app as the account if it may and shows the accounts if not.
 * The request the app's page fetched is carried on as it came.
 */
const toSignIn = (confirmed = false): Promise<never> => {
    // In a window of its own nothing is carried on here: the page that
    // opened it makes the round in its own window.
    if (by) return finish("fallback");
    const enter = query.get("enter");
    // The sign-in page is told, where no page of an app can write (this
    // tab's storage for this origin), that the visit comes from here and
    // whether the visitor has said yes: it then neither sends the visitor
    // back here nor asks a second time (switch-sent.ts).
    if (ACCOUNT_NAME.test(wanted) && destination.explicit) noteSent(destination.app, wanted, confirmed);
    const to = new URLSearchParams({
        step: "account",
        ...(ACCOUNT_NAME.test(wanted) ? { switch: wanted } : {}),
        ...(destination.explicit ? { app: destination.app, path: destination.path } : {}),
        // (ONE OF THE NODE'S OWN SERVICES, which this page took for no app (node-own.ts; gofractally/psibase#3386):
        // the sign-in page is given the name the address had, without its path, and says that it is no app.)
        ...(destination.refused ? { app: destination.refused } : {}),
        ...(enter ? { enter } : {}),
    });
    window.location.replace(`/sign-in.html?${to}`);
    return new Promise<never>(() => undefined);
};

// ------------------------------------------------- a window of its own

/** The page that opened this window and answered for it: its window, its origin as the browser gave it, and the vault's request it is having made (nothing: none came). */
interface Opener {
    window: Window;
    origin: string;
    request: Promise<string | undefined>;
}
let by: Opener | undefined;

/** How long the opener may take to say who it is. */
const OPENER_MS = 3000;
/** And to send the request: it asks the vault's frame under its page for one (common-lib account.ts waits 2.5 s for that). */
const REQUEST_MS = 6000;

/**
 * Who opened this window. Asked of the opener itself: the hello goes to
 * whatever page is there, and says nothing but the address's one-use
 * value; the answer is taken only from that window, and its origin is the
 * one the browser put on the message. Nothing when there is no opener, the
 * address does not ask for it, or no answer comes: the page then is as in
 * the same window.
 */
const openedBy = (): Promise<Opener | undefined> =>
    new Promise((resolve) => {
        const from = window.opener as Window | null;
        if (query.get("popup") !== "1" || !from || from === window) return resolve(undefined);
        /** The opener's origin, once it has said who it is: what follows is taken from that origin only. */
        let found: string | undefined;
        let gotRequest: (request?: string) => void = () => undefined;
        const request = new Promise<string | undefined>((got) => (gotRequest = got));
        const done = (opener?: Opener) => {
            window.clearTimeout(timer);
            if (!opener) window.removeEventListener("message", heard);
            resolve(opener);
        };
        const heard = (event: MessageEvent) => {
            if (event.source !== from) return;
            const said = event.data as { type?: unknown; v?: unknown; n?: unknown; request?: unknown } | null;
            if (!said || said.v !== 1 || said.n !== once) return;
            if (said.type === "psibase/switch-opener" && found === undefined) {
                found = event.origin;
                window.setTimeout(() => gotRequest(), REQUEST_MS);
                return done({ window: from, origin: event.origin, request });
            }
            if (said.type === "psibase/switch-request" && found !== undefined && event.origin === found) {
                window.removeEventListener("message", heard);
                gotRequest(typeof said.request === "string" && /^[A-Za-z0-9._~-]{1,512}$/.test(said.request) ? said.request : undefined);
            }
        };
        const timer = window.setTimeout(() => done(), OPENER_MS);
        window.addEventListener("message", heard);
        try {
            from.postMessage({ type: "psibase/switch-hello", v: 1, n: once }, "*");
        } catch {
            done();
        }
    });

/** Says something in place of the question, with nothing to press. */
const say = (title: string, detail = "") => {
    document.title = title;
    $("working-title").textContent = title;
    $("working-detail").textContent = detail;
    const spinner = document.querySelector<HTMLElement>("#view-working .si-spinner");
    if (spinner) spinner.hidden = true;
    show("working");
};

/**
 * The end, in a window of its own: the opener is told (a word and the
 * account's name, to its own origin and no other), and the window closes.
 * If the page that opened it is gone, or the browser does not close the
 * window, the visitor is told they may.
 */
const finish = (outcome: "switched" | "stayed" | "fallback"): Promise<never> => {
    const opener = by!;
    let told = false;
    try {
        if (!opener.window.closed) {
            opener.window.postMessage({ type: "psibase/switch-outcome", v: 1, n: once, outcome, account: wanted }, opener.origin);
            told = true;
        }
    } catch {
        // The window is gone.
    }
    if (outcome === "switched") say(`${appName} is now signed in as ${wanted}`, "You can close this window.");
    else if (!told) say("Nothing was changed", "You can close this window.");
    window.close();
    return new Promise<never>(() => undefined);
};

/** How long a supervisor frame under the opener's page may take to follow (it may sign the account in to the app there). */
const FRAME_MS = 20_000;

/**
 * Tells the supervisor's frames under the opener's page that the app was
 * entered as another account (../entered-message.ts). The frames are
 * those of the opener's that are documents of THIS origin (only such a
 * frame's address can be read from here; reading any other throws), and
 * each is posted to with this origin as the target, so that nothing else
 * can receive it. One after another: the statement goes to the first, and
 * is good once. `believed`: the vault's frame there believed the
 * statement; `frames`: how many answered.
 */
const tellFrames = async (opener: Window, app: string, statement?: string): Promise<{ frames: number; believed: boolean }> => {
    const mine: Window[] = [];
    try {
        for (let i = 0; i < opener.frames.length; ++i) {
            const frame = opener.frames[i];
            try {
                if (frame.location.origin === window.location.origin && ["/host.html", "/", "/index.html"].includes(frame.location.pathname)) mine.push(frame);
            } catch {
                // Another origin's frame.
            }
        }
    } catch {
        // The opener is gone.
    }
    let frames = 0;
    let believed = false;
    let left = statement;
    for (const frame of mine) {
        const id = window.crypto.randomUUID();
        const answer = await new Promise<{ believed?: unknown } | undefined>((resolve) => {
            const done = (said?: { believed?: unknown }) => {
                window.clearTimeout(timer);
                window.removeEventListener("message", heard);
                resolve(said);
            };
            const heard = (event: MessageEvent) => {
                if (event.origin !== window.location.origin || event.source !== frame) return;
                if (event.data?.type === ENTERED_DONE && event.data.v === 1 && event.data.id === id) done(event.data);
            };
            const timer = window.setTimeout(() => done(), FRAME_MS);
            window.addEventListener("message", heard);
            try {
                frame.postMessage({ type: ENTERED, v: 1, id, app, ...(left ? { statement: left } : {}) }, window.location.origin);
            } catch {
                done();
            }
        });
        if (!answer) continue;
        ++frames;
        if (left) {
            // Handed over: believed or not, it is used up.
            believed = answer.believed === true;
            left = undefined;
        }
    }
    return { frames, believed };
};

// ---------------------------------------------------------------- one use

// Each address of this page is good once. It is noted when the page goes
// on or the visitor stays; shown again (a reload, Back, the same link),
// the page asks, whatever the box and the mark say. Kept for the tab.
const USED_KEY = "psibase.switch.used.v1";
const once = query.get("n") ?? "";

const usedBefore = (): boolean => {
    // (An address without the value cannot be noted: it is taken as used.)
    if (!/^[A-Za-z0-9_-]{8,64}$/.test(once)) return true;
    try {
        return (JSON.parse(window.sessionStorage.getItem(USED_KEY) ?? "[]") as unknown[]).includes(once);
    } catch {
        return true;
    }
};

const noteUsed = () => {
    try {
        const used = (JSON.parse(window.sessionStorage.getItem(USED_KEY) ?? "[]") as unknown[]).filter((v) => typeof v === "string" && v !== once);
        window.sessionStorage.setItem(USED_KEY, JSON.stringify([...used.slice(-31), once]));
    } catch {
        // Nowhere to note it: `usedBefore` then says it was used, and the page asks.
    }
};

// ------------------------------------------------------ the visitor's mark

/**
 * Whether the visitor's own action started the navigation that loaded this
 * page. A browser marks such a navigation (`Sec-Fetch-User: ?1`), which no
 * page's script can set; a page cannot read its own request, so the node
 * repeats the mark in a `Server-Timing` entry of this document's response
 * (`psibase-visitor`), and it is read here from the navigation's timing.
 *
 * THREE CASES:
 * - the entry is there: the visitor pressed;
 * - the browser gives the navigation's server timing and the entry is not
 *   there: the app's page navigated by itself (or the browser does not send
 *   the mark): false, and the page asks;
 * - THE BROWSER DOES NOT GIVE A NAVIGATION'S SERVER TIMING AT ALL (the
 *   feature is absent, not merely empty): nothing can be told here, and
 *   the box alone decides (the owner's decision for such browsers,
 *   3 December 2026). So: true.
 */
const visitorStarted = (): boolean => {
    const navigation = performance.getEntriesByType("navigation")[0] as PerformanceNavigationTiming | undefined;
    if (!navigation || !("serverTiming" in navigation) || !Array.isArray(navigation.serverTiming)) return true;
    return navigation.serverTiming.some((entry) => entry.name === "psibase-visitor");
};

// ------------------------------------------------------------- switching

/** How long "Switching to ..." is shown where nothing was asked (as the vault's page shows what it did unasked). */
const SHOWN_MS = 1500;

/**
 * Switches the app to the account and leaves for the page the visitor was
 * on. `said`: resolves when what the page says has been shown long enough.
 */
const proceed = async (appOrigin: string, said: Promise<unknown>): Promise<void> => {
    const { app, path } = destination;
    try {
        // The app was entered as this account before, by the supervisor's
        // own record of it: an app is never made an account the visitor
        // has not chosen for it (as the sign-in page's `switch` checks).
        if (!(await connectedAccounts(app)).includes(wanted)) return await toSignIn(true);
        const shared = await vaultSharesStorage();
        if (by) return await proceedHere(by, appOrigin, shared, said);
        const request = query.get("enter");
        const guest = loadGuestSession();
        // Kept apart: the statement answers the request, and the entering
        // page is posted to as the sign-in page posts (the browser's own
        // session, for the identity usage is counted under).
        if (!shared && (!request || !guest)) return await toSignIn(true);
        await loginFor(app, wanted);
        rememberChoice(app, wanted);
        if (!shared && request && guest) {
            const statement = await vaultEnterAs(app, wanted, request);
            // Nothing to state (the keys under the app's pages are gone or
            // no longer stand): they have to be fetched, by the vault's
            // own page, which the sign-in page's round goes by.
            if (!statement) return await toSignIn(true);
            await said;
            leaveBy(`${appOrigin}/common/enter#grant=${statement}`, {
                token: guest.token,
                path,
                maxAge: String(Math.max(0, guest.exp - Math.floor(Date.now() / 1000))),
                visitorOnly: "1",
            });
            return await new Promise<never>(() => undefined);
        }
        const token = await tokenFor(app, wanted);
        // (A session with no life left, like one that does not say when it runs out, is no session: nothing is posted
        // for it, as an arriving account's is not set. arrive.ts.)
        const life = token ? lifeOf(token) : undefined;
        if (!token || !life) return await toSignIn(true);
        // The node's switch: the form the entering route takes with
        // `mode=switch`, posted from this origin (the browser writes the
        // Origin, and the route takes it from no other) to the app named
        // and no other host. Posted by this page and not as a form that
        // takes the page's place: a form submitted after a press adds an
        // entry to the tab's history, and Back from the app would land
        // here; loading this page once more to post in place of itself
        // (last-step.ts) is a third load. The answer cannot be read from
        // here and is not needed: the visitor goes to the app either way,
        // and its host says who it is entered as. The route answers with a
        // redirect to `path`, which a request of this kind has to follow:
        // it is given the host's smallest answer to follow to, not the
        // app's page, which the visitor is about to load themselves.
        await fetch(`${appOrigin}/common/enter`, {
            method: "POST",
            mode: "no-cors",
            credentials: "include",
            headers: { "Content-Type": "application/x-www-form-urlencoded" },
            body: new URLSearchParams({ token, path: "/common/rootdomain", maxAge: String(life), mode: "switch" }).toString(),
        }).catch((e) => console.warn("The app's host was not told of the switch by its entering route:", e));
        await said;
        window.location.replace(`${appOrigin}${path}`);
        await new Promise<never>(() => undefined);
    } catch (e) {
        // The account could not be logged in (its key was replaced, its
        // vault is locked, the network refused): the sign-in page says
        // what is wrong and what can be done.
        console.warn(e);
        await toSignIn(true);
    }
};

/**
 * The same, IN A WINDOW OF ITS OWN: the app's page stays where it is, the
 * frames under it are told, and this window closes. Anything that cannot
 * be done from here is handed back to the opener's page (`toSignIn`).
 */
const proceedHere = async (opener: Opener, appOrigin: string, shared: boolean, said: Promise<unknown>): Promise<void> => {
    const { app } = destination;
    // Kept apart: the frames under the app's page follow only a statement
    // that answers the request the app's page had the vault's frame make.
    const request = shared ? undefined : await opener.request;
    if (!shared && !request) return await toSignIn();
    await loginFor(app, wanted);
    rememberChoice(app, wanted);
    const statement = request ? await vaultEnterAs(app, wanted, request) : undefined;
    if (!shared && !statement) return await toSignIn();
    const token = await tokenFor(app, wanted);
    // (No life left is no session here too, as in the same window.)
    const life = token ? lifeOf(token) : undefined;
    if (!token || !life) return await toSignIn();
    // The node's switch, as in the same window (`proceed`): from this origin, to the app named, which is the opener's.
    await fetch(`${appOrigin}/common/enter`, {
        method: "POST",
        mode: "no-cors",
        credentials: "include",
        headers: { "Content-Type": "application/x-www-form-urlencoded" },
        body: new URLSearchParams({ token, path: "/common/rootdomain", maxAge: String(life), mode: "switch" }).toString(),
    }).catch((e) => console.warn("The app's host was not told of the switch by its entering route:", e));
    const told = await tellFrames(opener.window, app, statement);
    // Kept apart and the statement was not believed (the request was
    // replaced in the moment since it was made, or the keys under the
    // app's pages no longer stand): the frames there
    // still act as the account that was left. The round in the opener's
    // own window puts that right, by the app's entering page.
    if (!shared && !told.believed) return await toSignIn();
    await said;
    await finish("switched");
};

const going = (appOrigin: string, shownFor: number) => {
    noteUsed();
    document.title = `Switching to ${wanted}`;
    $("working-title").textContent = `Switching to ${wanted} on ${appName}…`;
    $("working-detail").textContent = "";
    show("working");
    void proceed(appOrigin, new Promise((r) => setTimeout(r, shownFor)));
};

// ------------------------------------------------------------ the question

/** How long "Switch" is not active after the page is shown or comes back into view (as the approve control of the vault's page: Vault enter/page.ts). */
const SETTLE_MS = 1000;

const ask = (now: string, appOrigin: string) => {
    document.title = `Switch account on ${appName}?`;
    $("ask-title").textContent = `Switch account on ${appName}?`;
    $("ask-now").textContent = now;
    $("ask-to").textContent = wanted;
    $("ask-fast-label").textContent = `Don't ask again for ${appName}`;
    const box = $<HTMLInputElement>("ask-fast");
    box.checked = isFast(destination.app);
    const stay = $<HTMLButtonElement>("ask-stay");
    const act = $<HTMLButtonElement>("ask-switch");
    stay.textContent = `Stay as ${now}`;
    act.textContent = `Switch to ${wanted}`;
    let timer: number | undefined;
    const settle = () => {
        act.disabled = true;
        window.clearTimeout(timer);
        timer = window.setTimeout(() => {
            if (document.visibilityState === "visible" && document.hasFocus()) act.disabled = false;
        }, SETTLE_MS);
    };
    const over = () => {
        window.clearTimeout(timer);
        window.removeEventListener("focus", settle);
        window.removeEventListener("blur", settle);
        window.removeEventListener("pageshow", settle);
        document.removeEventListener("visibilitychange", settle);
    };
    window.addEventListener("focus", settle);
    window.addEventListener("blur", settle);
    window.addEventListener("pageshow", settle);
    document.addEventListener("visibilitychange", settle);
    stay.onclick = () => {
        // Nothing is changed, the box included: back to the page the visitor was on, in place of this one.
        over();
        noteUsed();
        if (by) return void finish("stayed");
        window.location.replace(`${appOrigin}${destination.path}`);
    };
    act.onclick = () => {
        if (act.disabled) return;
        over();
        // The box is the visitor's word for this app from now on, either way.
        setFast(destination.app, box.checked);
        going(appOrigin, 0);
    };
    show("ask");
    settle();
};

// ------------------------------------------------------------------ start

/**
 * Whether the app's own page asked for this switch (the frame's note is taken). In a window of its own the page
 * that opened it asks its frame as it opens the window, and the note may come a moment after this page has loaded:
 * it is looked for a few times before the question is shown instead.
 */
const ASKED_WAIT_MS = 2500;
const appAsked = async (app: string, inWindow: boolean): Promise<boolean> => {
    for (const end = Date.now() + (inWindow ? ASKED_WAIT_MS : 0); ; ) {
        if (takeAsked(app, wanted, once)) return true;
        if (Date.now() >= end) return false;
        await new Promise((later) => window.setTimeout(later, 50));
    }
};

const start = async () => {
    // An account made on the vault's own page, which came by none of these pages: taken up, and the passkey's guest login exchanged here (arrived-list.ts).
    if (window.top === window) await settleArrivals(`${siblingOrigin("transact")}/guest-login`);
    // This load is the round's last step and has already left for the app (last-step.ts).
    if (submitting) return;
    if (window.top !== window) return;
    $("network").textContent = rootName;
    $<HTMLAnchorElement>("network").href = `${window.location.protocol}//${rootHost()}/`;
    const { app } = destination;
    const opener = await openedBy();
    if (opener) {
        // WHICH APP MAY BE SWITCHED FROM THIS WINDOW: the app of the page
        // that opened it, by the origin the browser gave for that page,
        // and it must be the host that serves the app the address names
        // (scheme, host and port, exactly). Anything else is refused: no
        // question, no switch, and nothing said to the page that opened it.
        const refuse = () => say("This window cannot switch accounts", "It was not opened by the app it names. You can close it.");
        if (!destination.explicit || !ACCOUNT_NAME.test(wanted) || serviceFromOrigin(opener.origin) !== app) return refuse();
        if ((await resolveAppOrigin(app)) !== opener.origin) return refuse();
        by = opener;
    }
    if (!destination.explicit || !ACCOUNT_NAME.test(wanted)) return toSignIn();
    // Who the app is entered as now, by the supervisor's own record. Nobody
    // (never entered, logged out of, or an account this browser no longer
    // holds): the node would refuse a switch, and the first entry is the
    // sign-in page's.
    // AND THE ACCOUNT ASKED FOR MUST BE IN (device.ts `inHere`; gofractally/psibase#3409): one the dock signed out is
    // in again only by its own log-in, though the record may still say its key is held. No question is asked for it
    // and nothing is switched: the sign-in page shows the accounts, that one with its log-in, and is not told that
    // the visitor said yes.
    const now = accountFor(app);
    if (!now || !inHere(wanted)) return toSignIn();
    // The host that serves the app. A name that only redirects (the
    // network's bare name, a renamed app) is the sign-in page's to follow:
    // the records are kept under the name it ends at.
    // (destination.ts `servedAsAsked`: the origin, only where the app is served under the name asked.)
    const appOrigin = await servedAsAsked(app);
    if (appOrigin === undefined) return toSignIn();
    // Already that account: there is nothing to switch.
    if (now === wanted) {
        noteUsed();
        if (by) return void finish("switched");
        window.location.replace(`${appOrigin}${destination.path}`);
        return;
    }
    // (In a window of its own the visitor's mark is not asked for: see the top of this file.)
    // "DON'T ASK AGAIN" IS FOR THE APP'S OWN SWITCH, and only the supervisor's frame under the app's page can say
    // that the app's page asked: it notes the switch (../asked-list.ts), and that note, for this app, this account
    // and this address's one-use value, is taken here. Any other arrival (another app's page, another site, an
    // address written by hand, a frame that did not answer) gets the question, whatever the box says.
    const quick = isFast(app) && !usedBefore() && (by || visitorStarted());
    if (quick && (await appAsked(app, !!by))) return going(appOrigin, SHOWN_MS);
    // (Not noted, where the box would have had the page go on: an account the app was never entered as is still
    // not asked about here, as it was not when the page went on by itself; the round is the sign-in page's.)
    if (quick && !(await connectedAccounts(app).catch(() => [] as string[])).includes(wanted)) return void (await toSignIn());
    ask(now, appOrigin);
};

void start();
