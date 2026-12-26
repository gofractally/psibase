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
// - NOTHING IS DRAWN IN A FRAME UNTIL THE DOCK SAYS IT OPENED THIS FRAME AS ITS KEYS VIEW (2026-12-13, the owner:
//   "the page draws its account and key controls only when the dock opened it as its own Keys view; in any other
//   frame it stays blank"). That the parent is the dock is not enough: an app's page in a slot of the dock can load
//   this address in its own frame, and its parent is the dock too. What that frame never gets is the dock's
//   `{ dock: 1, type: "keys-open", word }`: the dock posts it only to the frame it opened as "Account & keys", and
//   addressed to this origin. It is taken only from the parent's window at the dock's origin, as the browser
//   reports both (`keysOpenWord`), answered with `{ dock: 1, type: "keys-ready", word }`, and only then is the
//   page shown (`keysOpened`). Until then the whole document is hidden: no account's name, no control.
// - AND ONLY WHERE THE KEYS ARE IN THIS FRAME (gofractally/psibase#3338). A browser that keeps a framed origin's
//   storage apart (WebKit; an installed app) gives this frame none of what the sign-in pages kept: no session, no
//   list of accounts. The page then found nobody signed in and drew its first form, in the dock's frame, under the
//   name "Account & keys". So the answer to `keys-open` is `keys-ready` only where this frame's storage is the
//   sign-in pages' own AND holds a session AND the list of accounts (`keysAnswer`). Anywhere else the answer is
//   `{ dock: 1, type: "keys-not-here", word }`: NOTHING IS DRAWN, the document stays hidden for good, and the dock,
//   which knows where the person was, takes the tab to this page's own keys. This page does not leave by itself
//   from there: its own address for the tab says `dock=1`, which would bring the tab straight back to this frame.
//   The same is said if, after `keys-ready`, anything but the manage step would be drawn here (`showView`).
// - THE HELLO CARRIES THE WORD OF THIS LOAD AND THIS PAGE'S PATH, as an app's page's does (common-lib `dock.ts`):
//   the page asks for the word once as its script starts (`{ dock: 1, type: "ask-word" }`), the dock gives it
//   (`{ dock: 1, type: "word", word }`, then or at the frame's load), and the first word is answered with one
//   `{ dock: 1, type: "hello", word, path }`. It says no hello of its own.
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
const MAX_WORD = 128;
const isWord = (word: unknown): word is string => typeof word === "string" && word.length > 0 && word.length <= MAX_WORD;

/**
 * The word of the dock's `keys-open`, or undefined: not that message. Only from the parent's window, at the dock's
 * origin, both as the browser reports them; no other message of the dock's (its hello, a load's word) is it.
 */
export const keysOpenWord = (event: Pick<MessageEvent, "source" | "origin" | "data">, parent: unknown, dockOrigin: string): string | undefined => {
    if (event.source !== parent || event.origin !== dockOrigin) return undefined;
    const said = event.data as { dock?: unknown; type?: unknown; word?: unknown } | null;
    return said && typeof said === "object" && said.dock === 1 && said.type === "keys-open" && isWord(said.word) ? said.word : undefined;
};

const sayToDock = (message: object) => window.parent.postMessage({ dock: 1, ...message }, DOCK_ORIGIN);

/** What a framed manage step reads of its own storage before it answers the dock's `keys-open` (keys-here.ts reads them). */
export interface KeysFacts {
    /** The storage this frame sees is the sign-in pages' own (../signed-mark.ts `seesOwnPage`). */
    ownStorage: boolean;
    /** It holds this page's session (../guest-session.ts: one that has run out is none). */
    session: boolean;
    /** And the list of this browser's accounts (device.ts), with an account in it. */
    accounts: boolean;
}

/** The two answers to the dock's `keys-open`. */
export type KeysAnswer = "keys-ready" | "keys-not-here";

/**
 * WHETHER THE KEYS CAN BE SHOWN IN THIS FRAME: only with all three. Without the sign-in pages' own storage whatever
 * is found here under their names is a copy this frame made; without a session or the list the manage step has
 * nobody to show, and this page's next thing would be its first form, which is never drawn in a frame.
 */
export const keysAnswer = (facts: KeysFacts): KeysAnswer => (facts.ownStorage && facts.session && facts.accounts ? "keys-ready" : "keys-not-here");

/** The views of the sign-in page that are the manage step's own: the step, and its line while something is done. */
export const drawnInDock = (view: string): boolean => view === "manage" || view === "working";

/**
 * THE ONE PLACE A VIEW OF THE SIGN-IN PAGE BECOMES VISIBLE (main.ts `show` is this). `set` hides or shows one view.
 * IN THE DOCK'S FRAME (`framed`) ONLY THE MANAGE STEP'S OWN ARE EVER DRAWN (`drawnInDock`): for any other (the first
 * form, where no session was found after all; a step that cannot go on) every view is hidden and `notHere` is
 * called, which hides the document and tells the dock (`keysNotHere`).
 */
export const showView = <V extends string>(view: V, views: readonly V[], set: (view: V, hidden: boolean) => void, framed: boolean, notHere: () => void): void => {
    const drawn = !framed || drawnInDock(view);
    for (const v of views) set(v, !drawn || v !== view);
    if (!drawn) notHere();
};

/** What the keys view's rule does to its own document and says to the dock: handed in, so that the rule is tested without a frame. */
export interface KeysDoor {
    /** Says `message` to the dock. */
    say(message: { type: string; word: string; path?: string }): void;
    /** The whole document is hidden, or shown. */
    hide(): void;
    show(): void;
    /** This document's path, query and fragment: what its hello says. */
    path(): string;
}

/**
 * THE FRAMED PAGE'S SIDE OF THE DOCK'S KEYS VIEW, as a rule of its own.
 *
 * `word`: the dock gave the word of this load; the first is answered with the one hello of this document.
 * `keysOpen`: the dock said it opened this frame as its keys view, with a word of its own. `opened`: the page has
 * started and hands in how its storage is read; the promise resolves when the page is shown, and NEVER where the keys
 * are not here. The answer is made ONCE, when both have come (`keysAnswer`), and said with the dock's word:
 * `keys-ready` shows the document; `keys-not-here` leaves it hidden. `notHere`: something other than the manage step
 * would be drawn after all: hidden again, and the dock is told `keys-not-here` with the same word (once).
 * (Not keys-view.ts `keysView`, which draws an account's keys on the manage step.)
 */
export const keysInDock = (door: KeysDoor) => {
    // (One hello for this document: the first word the dock gives is this load's.)
    let greeted = false;
    const hello = (word: string) => {
        if (greeted) return;
        greeted = true;
        door.say({ type: "hello", word, path: door.path() });
    };
    /** The word of the dock's `keys-open`, once it has come. */
    let key: string | undefined;
    /** How this page reads its own storage, once it has started. */
    let facts: (() => KeysFacts) | undefined;
    let answer: KeysAnswer | undefined;
    let shown: (() => void) | undefined;
    const settle = () => {
        if (key === undefined || !facts || answer !== undefined) return;
        answer = keysAnswer(facts());
        door.say({ type: answer, word: key });
        if (answer !== "keys-ready") return;
        door.show();
        shown?.();
    };
    return {
        word: (word: string): void => hello(word),
        keysOpen: (word: string): void => {
            // (A dock that gave the word only here is greeted with it too.)
            hello(word);
            // (Said again by the dock: answered again as it was answered, and nothing else changes.)
            if (key !== undefined) return void (answer !== undefined && door.say({ type: answer, word }));
            key = word;
            // (Something else than the manage step was to be drawn before the dock's word came: that is the answer.)
            if (answer !== undefined) return door.say({ type: answer, word });
            settle();
        },
        opened: (read: () => KeysFacts): Promise<void> =>
            new Promise<void>((resolve) => {
                facts = read;
                shown = resolve;
                settle();
            }),
        notHere: (): void => {
            door.hide();
            if (answer === "keys-not-here") return;
            answer = "keys-not-here";
            if (key !== undefined) door.say({ type: answer, word: key });
        },
    };
};

const view = keysInDock({
    say: (message) => sayToDock(message),
    hide: () => void (document.documentElement.style.visibility = "hidden"),
    show: () => void (document.documentElement.style.visibility = ""),
    path: () => `${window.location.pathname}${window.location.search}${window.location.hash}`,
});
if (inDock) {
    // (Hidden from the first line of this script: what the document holds before anything is drawn is not shown either.)
    document.documentElement.style.visibility = "hidden";
    window.addEventListener("message", (event: MessageEvent) => {
        // The dock's window at the dock's origin, as the browser reports them.
        if (event.source !== window.parent || event.origin !== DOCK_ORIGIN) return;
        const said = event.data as { dock?: unknown; type?: unknown; preferences?: unknown; word?: unknown } | null;
        if (!said || said.dock !== 1) return;
        // Its word on the preferences.
        if (said.type === "hello" || said.type === "preferences") return takePreferences(said.preferences);
        // The word of this load: the hello carries it back.
        if (said.type === "word" && isWord(said.word)) return view.word(said.word);
        const word = keysOpenWord(event, window.parent, DOCK_ORIGIN);
        if (word !== undefined) view.keysOpen(word);
    });
    sayToDock({ type: "ask-word" });
}

/**
 * THE DOCK OPENED THIS FRAME AS ITS KEYS VIEW, AND THE KEYS ARE HERE (`facts`: how this page reads its own storage,
 * read when the dock's word has come): resolves then, and never in any other frame (an app's slot that loaded this
 * address, a frame the dock made for something else), nor where the keys are not in this frame (`keysAnswer`: the
 * dock is told, and takes the tab). On a page of its own: never; nothing waits for it there. Until it resolves a
 * framed page is hidden whole.
 */
export const keysOpened = (facts: () => KeysFacts): Promise<void> => (inDock ? view.opened(facts) : new Promise<void>(() => undefined));

/** In the dock's frame, something other than the manage step would be drawn: nothing is, and the dock is told. On a page of its own: nothing. */
export const keysNotHere = (): void => {
    if (inDock) view.notHere();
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
