// The live feed of a user's installed apps (gofractally/psibase#2311,
// sections 8 and 10), for the home page and for pages the user granted it
// to. The whole of it in the supervisor is this directory, entered from
// `registerLiveApps` (main.ts) and using one method of the supervisor,
// `Supervisor.asPage`.
//
//   home-page.ts  who is asking, and what a turn with the plugins gives
//   grants.ts     which apps may use it: the home page, and those the
//                 user said yes to
//   psio.ts       the packed records of the node's socket (the psio import)
//   socket.ts     the one socket: what may be sent on it, reconnecting
//   installed.ts  the installed list
//   apps.ts       each installed app's state, from its plugin
//   plugin-output.ts  what a plugin returned, checked
//   feed.ts       the page's requests, and what the page is told
//
// This file: the rules about WHO.
import { networkNamePromise, serviceFromOrigin } from "../utils";

/**
 * The network's home page, the app `www` (served at www.<root>): the one
 * app that may use the feed without the user being asked, and the only one
 * that may take another app's access away. This is the one place the
 * supervisor writes the name. Plugins that open their reads to the home
 * page name it too (for tokens2: `HOME_PAGE_APP` in
 * Tokens2/plugin/src/logic.rs).
 *
 * The older `homepage` app, which is served under the network's own name,
 * is NOT this app.
 */
export const HOME_PAGE_APP = "www";

/**
 * The apps that may know every user without the user having opened them:
 * the supervisor makes the user's token for them itself (a signed login,
 * no prompt) when the home page shows them. Any other app is shown only
 * after the user signed in to it on this device. What such an app's plugin
 * tells the home page is still that plugin's decision.
 */
export const KNOWS_EVERY_USER: ReadonlySet<string> = new Set(["tokens2"]);

/** The interface an app's plugin exports for the feed (host:home/view). */
export const VIEW_PLUGIN = "plugin";
// TODO: match `host:home/view` by its fully qualified name once the loader
// exposes it. Today a plugin's interface is found by its short name, so a
// plugin's own interface called `view` would be called instead (its output
// is still checked, in plugin-output.ts).
export const VIEW_INTERFACE = "view";

/**
 * The app a page belongs to, from the page's ORIGIN and nothing else. The
 * origin is the one the browser put on the page's message
 * (`MessageEvent.origin`); a page cannot choose it, and no field of a
 * message is ever read to find out who is asking.
 *
 * This is the same reading `Supervisor.setParentOrigination` makes for
 * plugin calls: the first label of the host under this network's root (the
 * network's own name standing for the older `homepage` app). A page that
 * is not under this network's root is no app, and is refused before
 * anything is done for it.
 */
export const appOfOrigin = async (
    origin: string,
): Promise<string | undefined> => {
    const network = await networkNamePromise;
    const service = serviceFromOrigin(origin);
    return service === network ? "homepage" : service;
};

/**
 * The account that serves the permissions plugin (`permissions:plugin`):
 * the plugin every app's authorization asks, and the one `askUser` asks.
 */
export const PERMISSIONS_SERVICE = "perms";

/**
 * The code of the error a plugin's authorization gives when it says no
 * (psibase_plugin::trust, UNAUTHORIZED_CODE).
 */
export const UNAUTHORIZED_CODE = 900;

/** A plugin would not let the calling page read (it refused, or would ask). */
export class NotAllowed extends Error {
    constructor() {
        super("not allowed");
    }
}

/**
 * The user has to be asked, in the supervisor's own prompt page. The
 * question is stored; the page that asked is told to send the user there.
 */
export class NeedsUser extends Error {
    constructor() {
        super("the user has to be asked");
    }
}

/**
 * One turn with the plugins, as the page that asked: what
 * `Supervisor.asPage` hands to the function it runs. Everything in it is
 * synchronous and the plugin instances are gone when the function returns.
 */
export type PageTurn = {
    /**
     * The app of the page, as the supervisor read it from the page's
     * origin: the same reading that every plugin's authorization is given.
     */
    caller: string;
    /** Who is signed in at that app; none: nobody. */
    user: string | undefined;
    /**
     * The entries of the supervisor's storage that `user` was read from,
     * as they were (a missing one: null). While every one of them is as it
     * was, `user` is who is signed in; looking at them costs no plugin
     * turn. What they hold is not readable here (it is encrypted): they
     * only say "changed" or "not".
     */
    userKeys: StorageMark;
    /**
     * `user`'s query token for the app the turn was asked for: that app
     * and no other. None if the turn names no app, nobody is signed in, or
     * the user has not signed in to that app on this device.
     */
    token: string | undefined;
    /**
     * A token the node admits the events socket with, under which the
     * block event is read: the guest's, or the user's for `transact`. It
     * reads nothing of any app. May make that token (a signed login).
     */
    admission: () => string | undefined;
    /** How long the plugins took to be ready for this turn, in ms. */
    loadMs: number;
    /**
     * Calls `host:home/view.<method>` of the turn's app, as a call from
     * the page: the plugin's own authorization decides, and a plugin that
     * refuses or would ask the user throws `NotAllowed`.
     */
    view: (method: string, params: unknown[]) => unknown;
    /**
     * Asks whether `user` lets `caller` do what `words` say, with the
     * permission prompt every plugin uses (permissions:plugin, with the
     * supervisor as the one asked about). True: the user said yes before.
     * False: refused. Throws `NeedsUser` when the user has to be asked: the
     * question is then waiting on the supervisor's prompt page.
     */
    askUser: (words: string) => boolean;
};

export type StorageMark = { key: string; value: string | null }[];

/** Whether everything a mark was taken of is still as it was. */
export const unchanged = (mark: StorageMark): boolean =>
    // An empty mark means "cannot tell", never "unchanged": if finding the
    // current user ever stops reading localStorage, this must say so
    // rather than pass for ever.
    mark.length > 0 && mark.every(({ key, value }) => localStorage.getItem(key) === value);

/**
 * Runs `read` (synchronous) and gives its answer with the entries of
 * localStorage it read. For `Supervisor.asPage` only.
 */
// TODO: replace the prototype wrap with a hook in plugin-host.ts ("the
// storage keys this call read"), with that file's owner's agreement.
export const withStorageMark = <T>(read: () => T): [T, StorageMark] => {
    const reads: StorageMark = [];
    // Storage.prototype, in a browser. (Never assign to `localStorage`
    // itself: that would store an entry called "getItem".)
    const storage: Storage = Object.getPrototypeOf(localStorage);
    const original = storage.getItem;
    storage.getItem = function (key: string) {
        const value = original.call(this, key);
        reads.push({ key, value });
        return value;
    };
    let answer: T;
    try {
        answer = read();
    } finally {
        storage.getItem = original;
    }
    // Of what was read, what localStorage holds (session storage is this
    // tab's alone and is not where who is signed in is kept).
    const mark = reads.filter(({ key, value }) => localStorage.getItem(key) === value);
    // Finding who is signed in reads at least one entry even when nobody
    // is (the missing entry is recorded as null). If it read none, the
    // way the current user is kept has changed and this check would no
    // longer notice a change of user: fail the turn rather than go on.
    if (mark.length === 0)
        throw new Error("live apps: finding the current user read nothing from localStorage");
    return [answer, mark];
};

/**
 * `Supervisor.asPage`, as the modules here are given it. `run` is
 * synchronous: the plugin instances it calls are gone when it returns.
 */
export type AsPage = <T>(
    pageOrigin: string,
    app: string | undefined,
    run: (turn: PageTurn) => T,
) => Promise<T>;
