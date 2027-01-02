// Which app a page is, from its origin. This file imports nothing but the
// one rule of an app's name and the tree's one codec of an account's
// number (shared-ui account-form.ts and account-codec.ts, which import
// nothing outside that folder and touch no `window`): the host-only frame
// (../host-entry.ts) must not load the legacy supervisor's utilities
// (../utils.ts), which start its network queries when they are imported.
// That file takes `serviceFromOrigin` from here.
//
// THE SCHEME IS PART OF IT. An origin of another scheme is not of this
// network, whatever its host: on a network served over https the one
// origin somebody on the path can produce is `http://<app>.<root>`, and a
// page there must not be taken for the app. (A chain served over plain
// http has both sides http, and passes.)

import { appNamePattern } from "../../../../../shared-ui/lib/account-form.ts";
import { accountName, accountNumber } from "../../../../CommonApi/common/packages/common-lib/src/account-number";

/**
 * AN APP AS THIS HOST HOLDS IT WHERE IT READ THE NAME ITSELF (a page's origin's first label; the app the dock names
 * as a view): the NAME, and THE NUMBER the tree's one codec gives that name. The name is what a store is asked by
 * and what a sentence says; the number is what every rule compares (./consent.ts). The two are made together, by
 * `appOf`, once, where the name is read, and travel together: nobody numbers the name again, and nobody takes the
 * name back from the number (a name too long for the code is numbered by a hash, and that number spells no name).
 */
export type App = { name: string; number: bigint };

/** `name` as an app this host holds: with its number. Undefined for a text that is no account's literal name: it has no number. */
export const appOf = (name: string | undefined): App | undefined => {
    const number = typeof name === "string" ? accountNumber(name) : 0n;
    return typeof name === "string" && number !== 0n ? { name, number } : undefined;
};

/**
 * AN APP WRITTEN IN THIS HOST'S SOURCE (an entry of a list of the check, the dock's name): `appOf`, held besides to
 * a number that GIVES THE NAME BACK. A name that gives no number, or whose number does not spell it, is no entry of
 * a list: thrown, so THE MODULE THAT WRITES IT DOES NOT LOAD. (A rule that names an account by a list holds only for
 * a number that gives the name back: for a number made by hashing a name, another name with the same number can be
 * found by search.)
 */
export const listed = (name: string): App => {
    const app = appOf(name);
    if (!app || accountName(app.number) !== name) throw new Error(`host: ${JSON.stringify(name)} stands on a list and is not an account's spelled name`);
    return app;
};

const rootOf = (origin: string): { scheme: string; root: string; first: string } | undefined => {
    try {
        const url = new URL(origin);
        const parts = url.hostname.split(".");
        const first = parts.shift() ?? "";
        return { scheme: url.protocol, root: `${parts.join(".")}${url.port ? ":" + url.port : ""}`, first };
    } catch {
        return undefined;
    }
};

/**
 * The app whose page `callerOrigin` is: the first label of its host, if the
 * scheme, the rest of the host and the port are this document's own
 * network's. Undefined for an origin of another network or another scheme.
 * (`mine` is this document's origin; given only by tests.)
 */
export const serviceFromOrigin = (callerOrigin: string, mine: string = window.origin): string | undefined => {
    const caller = rootOf(callerOrigin);
    const me = rootOf(mine);
    if (!caller || !me || !caller.first) return undefined;
    return caller.scheme === me.scheme && caller.root === me.root ? caller.first : undefined;
};

/**
 * The origin of `app`'s pages on this document's own network: this document's
 * scheme, the app's name, and the rest of this document's host with its port.
 * What `serviceFromOrigin` reads back as `app`. Undefined for what is not an
 * app's name, or where this document's origin is none. (`mine` is given only
 * by tests.)
 *
 * AN APP'S NAME is what the one shared rule says (`appNamePattern`): 1 to 24
 * characters, a letter first, then letters and digits, with single hyphens
 * only between them. The origin is made of the NAME: an account whose number
 * does not give its name back (a hashed one, written `#...`) has no other
 * address, and the text of a number is no name.
 */
export const originOfApp = (app: string, mine: string = window.origin): string | undefined => {
    const me = rootOf(mine);
    if (!me || !me.root || !appNamePattern.test(app)) return undefined;
    return `${me.scheme}//${app}.${me.root}`;
};

/**
 * Whether `origin` is this network's root or one of its apps, in this
 * document's scheme: the origins a supervisor frame takes messages from.
 */
export const ofThisNetwork = (origin: string, mine: string = window.origin): boolean => {
    const me = rootOf(mine);
    if (!me) return false;
    try {
        const url = new URL(origin);
        const host = `${url.hostname}${url.port ? ":" + url.port : ""}`;
        return url.protocol === me.scheme && (host === me.root || host.endsWith("." + me.root));
    } catch {
        return false;
    }
};

// ---------------------------------------------------------------------
// THE DOCK (`home.<network>`, packages/user/Home; gofractally/psibase#2444,
// an experiment) and the ONE allowance made for it in this file's users.
//
// THE RULE IT IS AN ALLOWANCE TO: a supervisor frame answers the window
// that embeds it ONLY IF THAT WINDOW IS THE TOP WINDOW (host-entry.ts
// `accepted`, main.ts `shouldHandleMessage`). WHY THE RULE EXISTS: the
// frame acts for the app of its parent's origin, and signs that app's own
// actions without a question. That is safe only while the person is
// looking at that app's page under its own address. A page of an app that
// is drawn inside somebody else's page can be covered, shrunk or shown out
// of context so that a press meant for one thing lands on another
// (clickjacking), and the address bar names the other site. The node's
// default policy lets only the site itself and the dock frame a page
// (`frame-ancestors 'self' home.{{root}}`),
// but that policy is the app's own to set; the supervisor does not rely on
// each app having kept it.
//
// WHY THE DOCK IS ADMITTED: its page is not an app author's code. Like the
// supervisor it is the network's own client: a
// package of the network at an account no app can take. It is the page at
// the top, under its own address, and it shows the app's page whole, in a
// frame it made for that app's own origin, with the app named in its own
// chrome. So "the person is looking at the app's page" still holds.
//
// WHAT THE ALLOWANCE IS, and all of it: the frame also answers its parent
// when the browser lists this frame's ancestors as EXACTLY the app's page
// and, above it, the dock's page at the top (`location.ancestorOrigins`,
// the browser's word, not a message's). The app is still read from the
// origin of the window that posted, and every other rule of the host
// stands. THE SESSION there is the dock's (2026-12-10): the legacy frame
// under such a page enters the app as the account `home` is entered as,
// itself, before it serves the page (supervisor.ts `seedFromDock`, which
// says what that rests on), so that no app in the dock takes a round of
// its own. A browser
// that does not list ancestors (Firefox) admits nothing here: an app's
// page in the dock is refused there, as before.

/** The dock's account. The same name as common-lib's `DOCK_APP` (dock.ts): this file imports none of the library, so it is said again, and origin.test.ts holds the two equal. */
export const DOCK_APP = "home";

/**
 * THIS HOST'S OWN NAME among the network's apps: the account these pages are served at. The plugins know a page of
 * this origin by it (supervisor.ts `setParentOrigination`), the sign-in pages sign it in as each account they bring
 * to the browser (sign-in/device.ts `adoptFromVault("supervisor", ...)`), and the node takes a host's cookie from
 * its origin and no other (CommonApi `/common/set-host-cookie`).
 */
export const SUPERVISOR_APP = "supervisor";

/**
 * Whether the page this frame is embedded by is an app's page shown by the
 * dock: the browser lists exactly two ancestors, an origin of this network
 * and, at the top, the dock's. (`above` and `mine` are given only by tests.)
 */
export const underDock = (
    above: ArrayLike<string> | undefined = typeof window === "undefined" ? undefined : (window.location.ancestorOrigins as ArrayLike<string> | undefined),
    mine: string = window.origin,
): boolean => !!above && above.length === 2 && serviceFromOrigin(above[1], mine) === DOCK_APP && serviceFromOrigin(above[0], mine) !== undefined && serviceFromOrigin(above[0], mine) !== DOCK_APP;

/** Browser app sends must use the client host of the top-level dock. */
export function requireDockForSubmit(origin: string): void {
    if (window.parent === window || window.parent !== window.top ||
        origin !== originOfApp(DOCK_APP))
        throw Error("Open the app in Home to submit a transaction.");
}
