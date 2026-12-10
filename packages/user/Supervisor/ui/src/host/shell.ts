// THE NETWORK'S TERMINAL PAGE (`cli.<network>`, packages/user/Cli;
// gofractally/psibase#2439) and the ONE allowance made for it.
//
// THE RULE IT IS AN ALLOWANCE TO: "a page reaches its own app's client
// plugin and no other; the app is read from the ORIGIN of the window that
// posted, never from a message" (frame.ts), and "a transaction for a page
// of app p is signed unasked only if every action's service is p"
// (consent.ts, OWN). WHY THE RULE EXISTS: an app's page is the app
// author's code. The origin is the only thing about a page the browser
// vouches for, so it is the only thing that says whose code is asking.
// A page that could NAME the app it speaks for could ask any app's plugin
// for the user's data and have any app's actions signed without a
// question.
//
// WHY `cli` IS ADMITTED: its page is not an app author's code. It is the
// network's own client, as this supervisor is: installed at boot as a
// system package, its files shipped by the network, at an account no app
// can take. It is the browser's `clpsi`: it runs each app's terminal view
// (the app's own `/cli.view.wasm`) as a wasm module with no access to the
// page, and carries what THAT view sends to THAT app's plugin, refusing
// anything else itself (packages/user/Cli/host/src/shell.rs, `route`).
// So for a page of `cli`, and of no other origin, the app a channel is
// the view of is the one the page names (`view`), as clpsi's own host
// says which app's view sent a message.
//
// WHAT THE ALLOWANCE IS, and all of it:
//   - `viewOf`: a channel opened by a page of `cli` with `view: <app>` is
//     that app's view. From ANY OTHER ORIGIN a request that names a view
//     is refused whole (`undefined`): it is not served as the origin's own
//     app either, so that a page that tries is seen to fail.
//   - The session is still the page's own: who the channel acts as is who
//     `cli` is entered as in this browser, never who the named app is
//     entered as, and the key store is asked to sign as `cli`'s user
//     (consent.ts: `shell`).
//   - Signed unasked for such a channel: the named app's OWN actions and
//     the pinned fuel prefix, nothing else. No standing permission, no
//     evidence, and never an action of an account-control service
//     (consent.ts DENYLIST): those stay with their own apps' pages.
//   - It is given, on such a channel, the app's terminal view file
//     (`/cli.view.wasm` of the app's own site, fetched by the host as the
//     user, as the app's client plugin is) and the plugin's schema (its
//     interface: what the page converts a view's packed messages by).
//     Both are what the app publishes; neither is the user's data.
//   - The user's own files (`pick_files` and the calls that go with it)
//     are served to a plugin only for such a channel: the page shows the
//     browser's chooser, after its own question (host.ts, FILES).
// Nothing else differs: the token, the key and every other app's data
// stay where they are for every page.

import { DOCK_APP } from "./origin";

/** The account of the network's terminal page. One name, said here only. */
export const SHELL_APP = "cli";

// THE DOCK AS A SECOND HOST OF VIEWS (gofractally/psibase#2444). The dock
// (`home.<network>`, packages/user/Home) holds ONE frame of this host for
// every app it shows, and carries each app's page's requests on a channel
// it opens as that app's view: it names the app, by the window it made for
// the app's own origin (Home ui/src/carry.ts). It is admitted for the
// terminal page's reason (the network's own client, at an account no app
// can take). WHAT DIFFERS from the terminal page:
//   - the code that asks is THE APP'S OWN PAGE in a frame, so what the
//     app's own page may have signed, its page in the dock may: its own
//     actions, a transaction several apps' plugins built (JOINED), a
//     standing permission, evidence (consent.ts, "THE DOCK"). Never an
//     account-control service's action;
//   - the session is the dock's own: who `home` is entered as is the ONE
//     account for every app there, and every "entered as" the check asks
//     is asked of it;
//   - a request made on a dock's channel is one for which ANOTHER app's
//     view can be shown: the dock puts that app's approval page on top
//     and nobody navigates (host.ts `dock-present`).
// The dock carries only `open`, `call`, `close`, `network-name` and its
// own `undecided`; it is admitted here by name.

/** The pages of the network's own that may name the app a channel is the view of. */
const SHELLS: ReadonlySet<string> = new Set([SHELL_APP, DOCK_APP]);

const APP = /^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$/;
const isApp = (name: unknown): name is string => typeof name === "string" && name.length <= 10 && APP.test(name) && !name.startsWith("x-");

/**
 * The app a channel is the view of: for a request that names none, the
 * app of the origin that posted, as for every page. For one that names a
 * view: that app, IF the origin's app is `SHELL_APP` (or, the spike, the
 * dock's); undefined (the request is refused) from every other origin,
 * and for a name that cannot be an app's.
 */
export const viewOf = (originApp: string, named: unknown): { app: string; shell: string | undefined } | undefined => {
    // (The terminal page's channel that names no view is still the terminal page's: the frame's own answers,
    // and which apps have a terminal view, are asked on it. No plugin's transaction is ever signed for it.)
    if (named === undefined) return { app: originApp, shell: originApp === SHELL_APP ? SHELL_APP : undefined };
    if (!SHELLS.has(originApp) || !isApp(named)) return undefined;
    return { app: named, shell: originApp };
};

/** Whether `shell` (a channel's or a claim's) is the mark of a page that may speak for an app it names. */
export const isShell = (shell: unknown): shell is string => typeof shell === "string" && SHELLS.has(shell);

/**
 * WHICH APPS MUST THEMSELVES BE ENTERED as the dock's account before a channel the dock opened is served at all
 * (frame.ts) or has anything signed (consent.ts): the app the channel is the view of, and for the terminal page in
 * the dock, the terminal page too. The dock's own entry gives an app nothing: "an app learns of an account only at
 * the visitor's word" is each app's own entry, in the dock as at the app's own address. For a channel that is not
 * the dock's: none (its own rule is its own).
 */
export const mustBeEntered = (channel: { app: string; shell?: string; terminal?: boolean }): string[] =>
    channel.shell !== DOCK_APP ? [] : channel.terminal === true ? [SHELL_APP, channel.app] : [channel.app];
