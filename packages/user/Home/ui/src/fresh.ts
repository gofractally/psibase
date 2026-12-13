// WHAT THIS DEVICE REMEMBERS, AND WHETHER THE CHAIN SAYS IT IS STILL TRUE.
//
// The dock makes no app's frame from a copy the chain may have left behind: not from this device's copy of the
// account's list (arrive.ts `waitsForStore`), and not before the account's settings were read (desk.ts
// `frameGate`). Both answers come at the END of the dock's long chain (the supervisor's frame, its worker, the
// store's plugin and schema, the query; the settings through the dock's own plugin and the vault): at a distance
// that is most of an app's load time, and on almost every visit the answers are what the device already has.
//
// So the device keeps, beside each copy, A FACT THAT SAYS WHETHER THE COPY IS STILL THE CHAIN'S, and on opening
// asks only for the two facts, first, alone, side by side, from the page itself:
//
//   THE LIST    the store's public stamp for the account: the number of the block in which the account last changed
//               what is in its dock (0: never, or not known). The copy is still true when the stamp is not 0 and
//               not later than the block the copy was read at.
//   THE SETTINGS  the handle (content id) of the settings file in the account's files, as the Files app's public
//               query says it. The copy is still true when the handle is the one the copy was read under. An
//               account with no file has the handle "".
//
// When a fact says the copy holds, what waited for that answer goes on AT ONCE from the copy. When it does not, or
// nothing is remembered, or the fact cannot be had, the dock goes the long way exactly as before. The long way is
// ALWAYS gone as well (it is what refreshes the copy and the stamp); a frame made the short way is made again if
// the long way's answer then differs (main.ts `dropGone`, `narrowFrames`): that can only be a change made on
// another device between the fact's answer and the long answer.
//
// A NODE THAT LAGS must not vouch for an old copy: every answer of the node names its block (`Psibase-Block`), and
// the device remembers the latest block it has seen. A fact answered at an EARLIER block than that is not believed.
//
// THE BLOCK A COPY IS REMEMBERED WITH IS NEVER A CLOCK'S, and never later than the answer the copy came from: it is
// the block of an answer the page had ALREADY RECEIVED when it sent the question the copy came from (`floor`). A
// change made after that block and before the copy's answer makes the stamp later than the remembered block, and
// the next opening goes the long way once more than it had to: the safe side.

/** localStorage: `{ <account>: Fresh }`. */
export const FRESH_KEY = "home.fresh.v1";
const MAX_KEPT_ACCOUNTS = 12;
const MAX_HANDLE = 128;

/** What is remembered for one account. */
export interface Fresh {
    /** The block the copy of the list (store.ts `DOCK_KEY`) is known to be no older than. */
    list?: number;
    /** The settings file the device's copy of the settings was read from ("": the account has no file), and a block it is no older than. */
    settings?: { handle: string; block: number };
    /** The latest block this device has seen the node at. */
    seen?: number;
}

/** A fact as the node answered it: the value, and the block the answer was made at. */
export interface Fact<T> {
    value: T;
    block: number;
}

const blockOf = (x: unknown): number | undefined => (typeof x === "number" && Number.isSafeInteger(x) && x > 0 ? x : undefined);

/** What is kept for `account` in the text of `FRESH_KEY`; nothing that is not well formed. */
export const keptFresh = (text: string | null, account: string): Fresh => {
    try {
        const one = (JSON.parse(text ?? "null") as Record<string, unknown> | null)?.[account] as Record<string, unknown> | undefined;
        if (!one || typeof one !== "object") return {};
        const fresh: Fresh = {};
        const list = blockOf(one.list);
        if (list !== undefined) fresh.list = list;
        const settings = one.settings as Record<string, unknown> | undefined;
        const block = blockOf(settings?.block);
        if (settings && typeof settings.handle === "string" && settings.handle.length <= MAX_HANDLE && block !== undefined) fresh.settings = { handle: settings.handle, block };
        const seen = blockOf(one.seen);
        if (seen !== undefined) fresh.seen = seen;
        return fresh;
    } catch {
        return {};
    }
};

/** The text of `FRESH_KEY` with `fresh` kept for `account` (the accounts kept longest go first when there are too many). */
export const keepFresh = (text: string | null, account: string, fresh: Fresh): string => {
    let all: Record<string, unknown> = {};
    try {
        const had = JSON.parse(text ?? "null") as Record<string, unknown> | null;
        if (had && typeof had === "object" && !Array.isArray(had)) all = had;
    } catch {
        // Nothing kept.
    }
    delete all[account];
    const names = Object.keys(all);
    for (const old of names.slice(0, Math.max(0, names.length - (MAX_KEPT_ACCOUNTS - 1)))) delete all[old];
    all[account] = fresh;
    return JSON.stringify(all);
};

/** Whether the node answered at a block this device can believe: not before the latest it has seen. */
const notBehind = (kept: Fresh, block: number): boolean => block >= (kept.seen ?? 0);

/**
 * WHETHER THE DEVICE'S COPY OF THE LIST IS STILL THE ACCOUNT'S. `stamp`: the store's answer (the block of the
 * account's last change; 0: never or not known), or nothing where it could not be had. Not without a remembered
 * block; not for a stamp of 0; not for a change later than the remembered block; not from a node that is behind.
 */
export const listHolds = (kept: Fresh, stamp: Fact<number> | undefined): boolean =>
    !!stamp && kept.list !== undefined && Number.isSafeInteger(stamp.value) && stamp.value > 0 && stamp.value <= kept.list && notBehind(kept, stamp.block) && stamp.block >= kept.list;

/**
 * WHETHER THE DEVICE'S COPY OF THE SETTINGS IS STILL THE ACCOUNT'S FILE. `handle`: the file's handle now ("": no
 * file), or nothing where it could not be had.
 */
export const settingsHold = (kept: Fresh, handle: Fact<string> | undefined): boolean =>
    !!handle && kept.settings !== undefined && handle.value === kept.settings.handle && notBehind(kept, handle.block) && handle.block >= kept.settings.block;

/** `kept` with `block` seen (the latest stays). */
export const withSeen = (kept: Fresh, block: number | undefined): Fresh => {
    const seen = blockOf(block);
    return seen === undefined || seen <= (kept.seen ?? 0) ? kept : { ...kept, seen };
};

/**
 * THE COPY OF THE LIST WAS JUST READ THE LONG WAY. `floor`: the latest block the page had seen an answer of WHEN IT
 * SENT that question (nothing: it had seen none, and nothing is remembered of this reading).
 */
export const withList = (kept: Fresh, floor: number | undefined): Fresh => {
    const list = blockOf(floor);
    if (list === undefined) {
        const { list: _gone, ...rest } = kept;
        return rest;
    }
    return { ...kept, list };
};

/**
 * THE COPY OF THE SETTINGS WAS JUST READ FROM THE FILE. `before` and `after`: the file's handle as the node said it
 * before the reading was asked for and after it was answered. Remembered only when both were had and are the same
 * file (then what was read between them is that file); with the EARLIER answer's block.
 */
export const withSettings = (kept: Fresh, before: Fact<string> | undefined, after: Fact<string> | undefined): Fresh => {
    if (!before || !after || before.value !== after.value || before.value.length > MAX_HANDLE || blockOf(before.block) === undefined) return withoutSettings(kept);
    return { ...kept, settings: { handle: before.value, block: before.block } };
};

/** The device's copy of the settings is no longer known to be a file's (this device changed them, or a reading failed). */
export const withoutSettings = (kept: Fresh): Fresh => {
    const { settings: _gone, ...rest } = kept;
    return rest;
};

// ---------------------------------------------------------------------
// The two questions. Each is one small request from the dock's own page, THROUGH THE DOCK'S OWN HOST
// (`/proxy/<app>/graphql`: the page's content policy lets it connect nowhere else, and the node hands such a request
// on to the app's service with NO user, so only what anybody is told can come back): both answers are public.
// `door`: that address for the app (`/proxy/ipfs`, `/proxy/appstore`). The text is GraphQL; where the service
// answers pql only, the node's own text door compiles it.
//
// THE DOCK'S OWN SESSION GOES WITH THEM (the cookie of the dock's host, as with every other request of its page): a
// network whose node lets nobody through that it cannot tell apart (the identity gate) answers a request with no
// session 401, and the dock asks these as the account it is signed in as. The app's service is still asked as nobody.
//
// ANYTHING BUT A WELL-FORMED ANSWER WITH STATUS 200 IS "could not be had", AND NOTHING IS SAID OR DONE ABOUT IT: a 401
// (a session the gate does not know), any other status, an answer of another form, no block, no network. The dock
// goes the long way for that copy; it does not ask again in this opening, writes nothing to the console and shows
// nothing. (The browser itself notes a request refused with 401 in its console; a page cannot ask without that.)

export type Fetch = (url: string, init: { method: string; headers?: Record<string, string>; body?: string; credentials: "same-origin"; cache: "no-store" }) => Promise<{ status: number; headers: { get(name: string): string | null }; json(): Promise<unknown> }>;

const blockHeader = (reply: { headers: { get(name: string): string | null } }): number | undefined => {
    const text = reply.headers.get("Psibase-Block");
    return text && /^[0-9]{1,15}$/.test(text) ? blockOf(Number(text)) : undefined;
};

/** `path` of the dock's folder in the account's files, as the Files app's query takes it. */
export const settingsQuery = (account: string, path: string): string => `{ resolve(account: ${JSON.stringify(account)}, folder: "", path: ${JSON.stringify(path)}) { handle } }`;

/**
 * THE SETTINGS FILE'S HANDLE, of the Files app's own query (`resolve`, Ipfs query-service): `POST <door>/graphql`.
 * "": the account has no such file.
 */
export const askSettingsHandle = async (fetch: Fetch, door: string, account: string, path: string): Promise<Fact<string> | undefined> => {
    try {
        const reply = await fetch(`${door}/graphql`, { method: "POST", headers: { "Content-Type": "application/graphql" }, body: settingsQuery(account, path), credentials: "same-origin", cache: "no-store" });
        const block = blockHeader(reply);
        if (reply.status !== 200 || block === undefined) return undefined;
        const answer = (await reply.json()) as { data?: { resolve?: { handle?: unknown } | null }; errors?: unknown };
        if (!answer || typeof answer !== "object" || answer.errors || !answer.data || !("resolve" in answer.data)) return undefined;
        const found = answer.data.resolve;
        if (found === null) return { value: "", block };
        return typeof found?.handle === "string" && found.handle && found.handle.length <= MAX_HANDLE ? { value: found.handle, block } : undefined;
    } catch {
        return undefined;
    }
};

/** The store's query for the stamp, as GraphQL text. */
export const stampQuery = (account: string): string => `{ myAppsStamp(account: ${JSON.stringify(account)}) }`;

/**
 * WHETHER THE DOCK ASKS THE STORE'S STAMP AT ALL. OFF until the store on the network's head has the query
 * (psibase-ea's claude/page-load-caching, gofractally/psibase#2315): asked of a store without it, every opening
 * would get an answer with an error in it and learn nothing. Off, no request is made, the list's fact is never
 * had, and the list always goes the long way. THIS CONSTANT IS ALL THAT CHANGES when the query is on head. The walk
 * and the measurements, which answer the request themselves, turn it on for their own page
 * (`__homeAsksListStamp`, set before the page's scripts run); that switch goes away with this constant.
 */
export const LIST_STAMP_ASKED = false;
export const listStampAsked = (page: object): boolean => LIST_STAMP_ASKED || (page as { __homeAsksListStamp?: unknown }).__homeAsksListStamp === true;

/**
 * THE LIST'S STAMP, of the store's own query (AppStore query-service): `myAppsStamp(account: String): Int`, PUBLIC.
 * The number of the block in which the list the account sees last changed: by its own act (added, removed, hidden,
 * taken back) or because the apps everybody has were set anew, whichever is later; so an account that never touched
 * its list reads the block those were set in. 0: not known. `POST <door>/graphql`, with the block of the answer.
 */
export const askListStamp = async (fetch: Fetch, door: string, account: string): Promise<Fact<number> | undefined> => {
    try {
        const reply = await fetch(`${door}/graphql`, { method: "POST", headers: { "Content-Type": "application/graphql" }, body: stampQuery(account), credentials: "same-origin", cache: "no-store" });
        const block = blockHeader(reply);
        if (reply.status !== 200 || block === undefined) return undefined;
        const answer = (await reply.json()) as { data?: { myAppsStamp?: unknown } | null; errors?: unknown };
        if (!answer || typeof answer !== "object" || answer.errors || !answer.data) return undefined;
        const stamp = answer.data.myAppsStamp;
        return typeof stamp === "number" && Number.isSafeInteger(stamp) && stamp >= 0 ? { value: stamp, block } : undefined;
    } catch {
        return undefined;
    }
};
