// THE MANAGE STEP IN THE DOCK'S FRAME (2026-12-10, the owner: "account and keys app needs to be reworked to fit
// more naturally within the iframe layout").
//
// The dock (`home.<root>`) shows "Account & keys" in its frame, like any app: this page at `step=manage`, and no
// other step. What that changes, all of it here and in the few places that call this:
//
// - WHO MAY FRAME THIS PAGE is the node's word (the page's policy, `postinstall.json`: `frame-ancestors 'self'
//   home.<root>`), not this script's. `inDock` only tells the dock's frame from a page of its own in a tab.
// - NOTHING BUT THE MANAGE STEP IS SHOWN IN A FRAME. Signing in, choosing an account, recovering one, and every
//   question this page asks on the way into an app are asked in a tab of their own, where the address bar says who
//   asks: a step other than `manage` that finds itself framed shows nothing and asks the dock for the tab (`leave`).
// - NOTHING IS DONE WITH A PASSKEY FROM A FRAME. The vault's frame answers this page about a passkey only while
//   this page is the top of the tab (Vault `frame.ts`), and that rule stands. So what the visitor chose in the
//   frame (one of the owner-key actions, or showing the signing key) is KEPT FOR THE TAB and the dock is asked to
//   take the tab to this page (`sendToTab`: `dock=1`, and a one-time value the kept choice must match). There the
//   page does what was chosen exactly as it does without a dock: the passkey on the vault's own page, the owner key,
//   one transaction. Then it returns to the dock's frame with what it has to say, again kept for the tab
//   (`backToDock`, `takeNotice`). Nothing of this is in an address: a link can neither start an action nor make
//   this page say things.
//
// What the dock is asked: `{ dock: 1, type: "account", want: "go", href }`, to its own origin and nowhere else.
// The dock goes only to this page, the vault's passkey page or itself (Home `main.ts`).

import * as lib from "@psibase/common-lib";

const rootHost = () => window.location.host.slice(window.location.host.indexOf(".") + 1);

/** The dock's origin on this network. */
export const DOCK_ORIGIN = `${window.location.protocol}//home.${rootHost()}`;

/** The dock's address of this view. */
export const DOCK_PLACE = "/@supervisor/";

const MARK = "dock";
const NOTICE_KEY = "psibase.sign-in.dock-notice.v1";

/**
 * Whether this document is the dock's frame: framed, by a page of another origin that is the top of the tab. (The
 * page's policy lets only the dock and this origin frame it; where the browser lists its ancestors, the dock's
 * origin is asked for by name.)
 */
export const inDock: boolean = (() => {
    if (typeof window === "undefined" || window.parent === window) return false;
    const ancestors = window.location.ancestorOrigins;
    if (ancestors && ancestors.length) return ancestors.length === 1 && ancestors[0] === DOCK_ORIGIN;
    try {
        // A parent of this origin is one of this site's own pages (a probe), not the dock.
        void window.parent.location.href;
        return false;
    } catch {
        return window.parent === window.top;
    }
})();

/** This page in a tab of its own, reached from the dock's frame: it returns there when it has done what was chosen. */
export const fromDock = (): boolean =>
    !inDock && window.top === window && new URLSearchParams(window.location.search).get(MARK) === "1";

const askDock = (href: string) => window.parent.postMessage({ dock: 1, type: "account", want: "go", href }, DOCK_ORIGIN);

/**
 * THE USER'S PREFERENCES (Home's README, decision 24): this page takes them as every page does, from the shared
 * library as it is read (common-lib `preferences.ts`: the rules of this page's style that ask the device are answered
 * with the person's choice). In the dock's frame the dock also SAYS its account's, in its answer to this page's hello
 * and whenever they change, and that word is what holds here. Asked of the library by name at run time, so that a
 * node whose library is from before this still serves the page (in the device's scheme).
 */
const takePreferences = (said: unknown) => {
    try {
        (lib as { takeDockPreferences?: (said: unknown) => void }).takeDockPreferences?.(said);
    } catch {
        // The look is not worth a page that does not come up.
    }
};
if (inDock) {
    window.addEventListener("message", (event: MessageEvent) => {
        // The dock's window at the dock's origin, as the browser reports them; only its word on the preferences.
        if (event.source !== window.parent || event.origin !== DOCK_ORIGIN) return;
        const said = event.data as { dock?: unknown; type?: unknown; preferences?: unknown } | null;
        if (said && said.dock === 1 && (said.type === "hello" || said.type === "preferences")) takePreferences(said.preferences);
    });
}

/** Says hello to the dock, as an app's page does: the dock then knows the page is there. */
export const helloDock = () => {
    if (inDock) window.parent.postMessage({ dock: 1, type: "hello" }, DOCK_ORIGIN);
};

/** Goes to `href`: the tab does, also from the dock's frame (the dock is asked). */
export const leave = (href: string, replace = false) => {
    const to = new URL(href, window.location.href).href;
    if (inDock) askDock(to);
    else if (replace) window.location.replace(to);
    else window.location.assign(to);
};

/** This page's address for a tab of its own: what the vault's page sends the visitor back to. */
export const topAddress = (): URL => {
    const here = new URL(window.location.href);
    if (inDock) here.searchParams.set(MARK, "1");
    return here;
};

/** Back into the dock's frame, with what there is to say (kept for the tab, said once). */
export const backToDock = (notice?: string) => {
    try {
        if (notice) window.sessionStorage.setItem(NOTICE_KEY, notice);
        else window.sessionStorage.removeItem(NOTICE_KEY);
    } catch {
        // Not said, then.
    }
    window.location.replace(`${DOCK_ORIGIN}${DOCK_PLACE}`);
};

/** What the page in a tab of its own left to be said here, once. */
export const takeNotice = (): string | undefined => {
    try {
        const said = window.sessionStorage.getItem(NOTICE_KEY);
        window.sessionStorage.removeItem(NOTICE_KEY);
        return said ? said.slice(0, 600) : undefined;
    } catch {
        return undefined;
    }
};

/** What the visitor chose in the dock's frame, for this page in a tab of its own to do. */
export interface DockAction {
    what: string;
    account: string;
    arg?: string;
}

const ACTION_KEY = "psibase.sign-in.dock-action.v1";
const ACTION_MARK = "dock_do";
const ACTION_GOOD_FOR_MS = 120_000;

/** From the dock's frame: keeps the choice for the tab and asks the dock to take the tab to this page. Never returns. */
export const sendToTab = (action: DockAction): Promise<never> => {
    const state = Array.from(crypto.getRandomValues(new Uint8Array(16)), (b) => b.toString(16).padStart(2, "0")).join("");
    window.sessionStorage.setItem(ACTION_KEY, JSON.stringify({ ...action, state, at: Date.now() }));
    const to = topAddress();
    to.searchParams.set(ACTION_MARK, state);
    leave(to.href, true);
    return new Promise<never>(() => undefined);
};

/**
 * In a tab of its own, reached from the dock's frame: what was chosen there, once. Only what this origin's own page
 * kept in this tab within two minutes, under the very value the address carries; the mark is taken out of the
 * address either way.
 */
export const takeDockAction = (): DockAction | undefined => {
    if (!fromDock()) return undefined;
    const here = new URL(window.location.href);
    const state = here.searchParams.get(ACTION_MARK);
    if (state === null) return undefined;
    here.searchParams.delete(ACTION_MARK);
    window.history.replaceState(null, "", here.href);
    try {
        const kept = window.sessionStorage.getItem(ACTION_KEY);
        window.sessionStorage.removeItem(ACTION_KEY);
        const said = JSON.parse(kept ?? "null") as (DockAction & { state?: unknown; at?: unknown }) | null;
        if (!said || said.state !== state || typeof said.at !== "number" || Date.now() - said.at < 0 || Date.now() - said.at > ACTION_GOOD_FOR_MS) return undefined;
        if (typeof said.what !== "string" || typeof said.account !== "string" || (said.arg !== undefined && typeof said.arg !== "string")) return undefined;
        return { what: said.what, account: said.account, ...(said.arg !== undefined ? { arg: said.arg } : {}) };
    } catch {
        return undefined;
    }
};
