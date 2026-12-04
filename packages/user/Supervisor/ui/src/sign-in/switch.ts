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
// NOT IN A FRAME. A frame cannot tell that it is not covered, and a press
// here changes who an app acts as: the page does nothing when it is framed
// (and its content policy refuses to be).
import { leaveBy, submitting } from "./last-step";
import { loadGuestSession, rootHost } from "../guest-session";
import { ACCOUNT_NAME, readDestination, resolveAppOrigin } from "./destination";
import { accountFor, connectedAccounts, heldAccounts, loginFor, rememberChoice, tokenFor } from "./device";
import { isFast, setFast } from "./fast-switch";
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
const toSignIn = (): Promise<never> => {
    const enter = query.get("enter");
    const to = new URLSearchParams({
        step: "account",
        ...(ACCOUNT_NAME.test(wanted) ? { switch: wanted } : {}),
        ...(destination.explicit ? { app: destination.app, path: destination.path } : {}),
        ...(enter ? { enter } : {}),
    });
    window.location.replace(`/sign-in.html?${to}`);
    return new Promise<never>(() => undefined);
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

/** When a session's token runs out, in seconds from now; nothing if it does not say. */
const lifeOf = (token: string): number | undefined => {
    try {
        const body = token.split(".")[1].replace(/-/g, "+").replace(/_/g, "/");
        const exp: unknown = (JSON.parse(atob(body)) as { exp?: unknown }).exp;
        return typeof exp === "number" ? Math.max(0, Math.floor(exp - Date.now() / 1000)) : undefined;
    } catch {
        return undefined;
    }
};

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
        if (!(await connectedAccounts(app)).includes(wanted)) return await toSignIn();
        const shared = await vaultSharesStorage();
        const request = query.get("enter");
        const guest = loadGuestSession();
        // Kept apart: the statement answers the request, and the entering
        // page is posted to as the sign-in page posts (the browser's own
        // session, for the identity usage is counted under).
        if (!shared && (!request || !guest)) return await toSignIn();
        await loginFor(app, wanted);
        rememberChoice(app, wanted);
        if (!shared && request && guest) {
            const statement = await vaultEnterAs(app, wanted, request);
            // Nothing to state (the keys under the app's pages are gone or
            // no longer stand): they have to be fetched, by the vault's
            // own page, which the sign-in page's round goes by.
            if (!statement) return await toSignIn();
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
        const life = token ? lifeOf(token) : undefined;
        if (!token || life === undefined) return await toSignIn();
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
        await toSignIn();
    }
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

const start = async () => {
    // This load is the round's last step and has already left for the app (last-step.ts).
    if (submitting) return;
    if (window.top !== window) return;
    $("network").textContent = rootName;
    $<HTMLAnchorElement>("network").href = `${window.location.protocol}//${rootHost()}/`;
    const { app } = destination;
    if (!destination.explicit || !ACCOUNT_NAME.test(wanted)) return toSignIn();
    // Who the app is entered as now, by the supervisor's own record. Nobody
    // (never entered, logged out of, or an account this browser no longer
    // holds): the node would refuse a switch, and the first entry is the
    // sign-in page's.
    const now = accountFor(app);
    if (!now || !heldAccounts().includes(wanted)) return toSignIn();
    // The host that serves the app. A name that only redirects (the
    // network's bare name, a renamed app) is the sign-in page's to follow:
    // the records are kept under the name it ends at.
    const appOrigin = await resolveAppOrigin(app);
    if (new URL(appOrigin).host.split(".")[0] !== app) return toSignIn();
    // Already that account: there is nothing to switch.
    if (now === wanted) {
        noteUsed();
        window.location.replace(`${appOrigin}${destination.path}`);
        return;
    }
    if (isFast(app) && !usedBefore() && visitorStarted()) going(appOrigin, SHOWN_MS);
    else ask(now, appOrigin);
};

void start();
