// AN APP READS THE PERSON'S LOG OF WHAT THIS BROWSER SENT (./signed-rows.ts), by the person's leave.
//
// A page asks its supervisor's frame `signed` (common-lib messaging/client-plugin.ts). The log is the PERSON's: it
// names every app they used and every action they sent. So what this file decides, before a row is read, is
// WHOSE LOG and WHETHER THIS APP MAY:
//
//   WHICH APP      never the page's say-so: a request has no field for one. It is the app of the ORIGIN that
//                  posted, or, on a channel this frame made as the DOCK's for an app's page in it, the app the dock
//                  named (as for `seal`: ./seal.ts). The network's terminal page is given nothing.
//   WHICH ACCOUNT  the one this channel's host runs as, and the request says who it means (`as`): another, or
//                  nobody signed in, is refused. IN A ROLE nothing is read: the log is the person's, and an app that
//                  is told it acts as another account is not handed the person's record under that name.
//   THE LEAVE      a line [chain, account, app] in the log's own store, written ONLY on the dock's word
//                  (./signed-dock.ts) or from the frame's own context by a developer (host-entry.ts). No app has
//                  one until the person gives it; an app does not read even the rows it sent itself without it.
//                  WHEN THE PERSON IS ASKED is ./signed-ask.ts: once, by the dock, the first time a page of the app
//                  in the dock reads; this file never asks, and answers `no-leave` the same to all.
//
// WHAT IS HANDED OVER: rows of that one account on this network, newest first, at most 200 a request, WITHOUT their
// bytes and without any action's arguments; or ONE ROW, by its time and name, with each named action's arguments
// (`data`) where they are small, and their SHA-256 (`hash`) where they are large or were pruned; and, only where the
// request says `whole`, with the bytes that were sent as well (and nothing twice: a large argument is in those
// bytes). Each row says how much of it this device holds (`holds`), what the node answered (its word) and what that
// comes to in one word (`state`). No key and no token is in a row.
//
// THE SPACE THE RECORDS USE AND THE PERSON'S TWO SETTINGS (`space: true`; `keep: { keepDays, quota }`) are of the
// person's WHOLE record on this device: how many transactions of every app, how old, how much. So they are answered
// under the same leave as a reading and refused in a reading's own words: an app with no leave learns nothing from
// `space` and changes nothing with `keep`. `space` is answered here; a change of the settings is ./signed-keep.ts.
//
// `signedWhose` is pure. `readSigned` is given the store and the fold.
import { keysRefusal } from "./acting";
import { DOCK_APP } from "./origin";
import { SHELL_APP } from "./shell";
import { sha256 } from "@noble/hashes/sha256";

import { type SignedState, idDiffers, stateOf } from "./signed-log";
import { SMALL_ARGUMENT, type SignedKeep, type SignedRow, type SignedSpace, type SignedStore, TAB_CEILING, argumentsOf, defaultKeep } from "./signed-rows";

export type SignedCode = "another-account" | "refused" | "no-leave" | "unavailable";
export type SignedRequest = { action: "signed"; as: unknown; before?: unknown; limit?: unknown; at?: unknown; name?: unknown; whole?: unknown; ask?: unknown; space?: unknown; keep?: unknown };
export type SignedChannel = { app: string; shell?: string; terminal?: boolean };
/** A reading of rows: a list, or the one row by its time and name. */
export type SignedRowsQuery = { rows: true; before?: number; limit?: number } | { rows: false; at: number; name: string; whole: boolean };
/** What a request asks: rows; the space the records use and the settings; or a change of the settings. */
export type SignedQuery = SignedRowsQuery | { space: true } | { keep: SignedKeep };
export type SignedWhose = { ok: true; account: string; app: string; query: SignedQuery } | { ok: false; code: SignedCode; message: string };

/**
 * An action as a page is given it. On the one row asked for: `data` (hex), its arguments, where they are small;
 * `hash` (hex), their SHA-256, where they are not handed: they are large (a whole row has them in its bytes, which
 * `whole` hands) or they were pruned (this device does not have them). Neither: the row holds no arguments.
 */
export type SignedWireAction = { sender: string; service: string; method: string; size: number; data?: string; hash?: string };
/**
 * How much of a transaction this device holds: "whole", the bytes that were sent; "pruned", what it names and its
 * small arguments, large ones as their size and hash; "names", what it names and no arguments (a row written before
 * the pruned form, or one whose bytes were not kept or could not be read).
 */
export type SignedHolds = "whole" | "pruned" | "names";
/** How much of a row is handed: in a list; as the one row asked for; and that row where the request says `whole`. */
export type SignedDepth = "list" | "row" | "whole";
/** A row as a page is given it: the stored row without its bytes (`bytes`: hex, for the one row asked for `whole`), and what its answer comes to. */
export type SignedWire = Omit<SignedRow, "bytes" | "v" | "actions" | "pruned"> & {
    actions: SignedWireAction[];
    holds: SignedHolds;
    state: SignedState;
    /** The node named another transaction than the one sent. */
    differs: boolean;
    bytes?: string;
};
/**
 * What an account's records use, as a page is given it: the count (signed-rows.ts `SignedSpace`); the two settings
 * that hold (the person's, or those that hold where they set none); `ceiling`, the most the space may be set to
 * here (0: no such bound); and `kept`, whether this storage is kept (absent: nobody said, which is not "no").
 */
export type SignedSpaceWire = Omit<SignedSpace, "keep"> & SignedKeep & { ceiling: number; kept?: boolean };
export type SignedRefusal = { ok: false; code: SignedCode; message: string };
export type SignedRowsAnswer = { ok: true; rows: SignedWire[]; more: boolean } | SignedRefusal;
/** The answer to `space`, and to a change of the settings (./signed-keep.ts): the space as it then is. */
export type SignedSpaceAnswer = { ok: true; space: SignedSpaceWire } | SignedRefusal;
export type SignedAnswer = SignedRowsAnswer | SignedSpaceAnswer;

const NAME = /^[0-9a-f]{8,64}$/;
const no = (code: SignedCode, message: string): SignedWhose => ({ ok: false, code, message });
const time = (value: unknown): value is number => typeof value === "number" && Number.isSafeInteger(value) && value >= 0;

/**
 * Whose log a request is for and what it asks, or why it is not read. `sessionApp`: the app of the origin that
 * posted; `channel`: what this frame made the channel as; `user`: whom the channel's host runs as ("" or
 * undefined: nobody); `told`: the account this page is told, in a role.
 */
export const signedWhose = (sessionApp: string, channel: SignedChannel, user: string | undefined, request: SignedRequest, told?: string): SignedWhose => {
    const inRole = keysRefusal("reads the person's record", told === undefined ? undefined : { as: told });
    if (inRole !== undefined) return no("refused", `The log of what you sent is not read while acting as ${told ?? "another account"}`);
    if (sessionApp === SHELL_APP || channel.shell === SHELL_APP || channel.terminal === true) return no("refused", "the terminal page is not given the log");
    // (A channel names another app than its origin's only as the dock's: frame.ts `viewOf`.)
    if (channel.app !== sessionApp && !(channel.shell === DOCK_APP && sessionApp === DOCK_APP)) return no("refused", "this page is not that app's");
    const app = channel.shell === DOCK_APP ? channel.app : sessionApp;
    if (!user) return no("another-account", "nobody is signed in on this page");
    if (typeof request.as !== "string" || request.as !== user) return no("another-account", "this page is not signed in as that account");
    if (request.space !== undefined) {
        if (request.space !== true) return no("refused", "`space` is true or absent");
        return { ok: true, account: user, app, query: { space: true } };
    }
    if (request.keep !== undefined) {
        const keep = request.keep as { keepDays?: unknown; quota?: unknown } | null;
        if (!keep || !time(keep.keepDays) || !time(keep.quota)) return no("refused", "`keep` is how many days and how many bytes: whole numbers, 0 or more");
        return { ok: true, account: user, app, query: { keep: { keepDays: keep.keepDays, quota: keep.quota } } };
    }
    if (request.at !== undefined || request.name !== undefined) {
        if (!time(request.at) || typeof request.name !== "string" || !NAME.test(request.name)) return no("refused", "a row is asked for by its time and its name");
        if (request.whole !== undefined && request.whole !== true) return no("refused", "`whole` is true or absent");
        return { ok: true, account: user, app, query: { rows: false, at: request.at, name: request.name, whole: request.whole === true } };
    }
    if (request.before !== undefined && !time(request.before)) return no("refused", "`before` is a time in milliseconds");
    if (request.limit !== undefined && !(time(request.limit) && request.limit > 0)) return no("refused", "`limit` is a number of rows");
    const query: SignedQuery = { rows: true };
    if (request.before !== undefined) query.before = request.before as number;
    if (request.limit !== undefined) query.limit = request.limit as number;
    return { ok: true, account: user, app, query };
};

const hex = (bytes: Uint8Array) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");

/** A stored row as it is handed to a page. */
export const wireOf = (row: SignedRow, depth: SignedDepth): SignedWire => {
    const { bytes, v: _v, actions, pruned, ...rest } = row;
    // (Read once, and only for the one row: a list hands no arguments, and does not read 200 transactions to hand none.)
    const held = depth === "list" ? undefined : argumentsOf(row);
    const wire: SignedWire = {
        ...rest,
        actions: actions.map(({ sender, service, method, size, hash }, i) => {
            const action: SignedWireAction = { sender, service, method, size };
            if (!held) return action;
            const data = held[i];
            if (data && data.length <= SMALL_ARGUMENT) action.data = hex(data);
            else if (data) action.hash = hex(sha256(data));
            else if (hash) action.hash = hex(hash);
            return action;
        }),
        holds: bytes ? "whole" : pruned ? "pruned" : "names",
        state: stateOf(row),
        differs: idDiffers(row),
    };
    if (depth === "whole" && bytes) wire.bytes = hex(bytes);
    return wire;
};

export type ReadDeps = {
    chain(): Promise<string>;
    store(): Promise<SignedStore>;
    /** Moves what was noted and is not yet a row into the rows (signed-rows.ts `foldNoted`). A failure is not the reader's: what is there is read. */
    fold(): Promise<unknown>;
};
export type SpaceDeps = ReadDeps & {
    /** What is said of whether this storage is kept (signed-rows.ts `keptSaid`). */
    kept(): Promise<boolean | undefined>;
};

/** The count as a page is given it, with the settings that hold. `kept`: what is said of this storage (`ReadDeps.kept`). */
export const spaceWire = (space: SignedSpace, kept: boolean | undefined): SignedSpaceWire => {
    const { keep, ...count } = space;
    return { ...count, ...(keep ?? defaultKeep(kept === true)), ceiling: kept === true ? 0 : TAB_CEILING, ...(kept === undefined ? {} : { kept }) };
};

/** What the app is not told apart from: it has no leave. One sentence, for the app to show. */
export const NO_LEAVE = "This app has not been given leave to read the log of what you sent. Home asks you once, and its settings have the switch.";

/**
 * Whether the account has rows after the last one handed over. Two rows can be of the same millisecond, and a
 * reading can end between them: so what is counted is the rows AT the last one's time and before it, against how
 * many of that time were handed over. (A page that reads on asks from the last row's time + 1 and leaves out
 * what it has: `before` bounds the time, not the row.)
 */
const earlierThan = async (store: SignedStore, chain: string, account: string, handed: SignedRow[]): Promise<boolean> => {
    if (!handed.length) return false;
    const last = handed[handed.length - 1].at;
    const ofThatTime = handed.filter((row) => row.at === last).length;
    return (await store.list(chain, account, { before: last + 1, limit: ofThatTime + 1 })).length > ofThatTime;
};

/** A request `signedWhose` passed. */
export type SignedPassed = Extract<SignedWhose, { ok: true }>;

/** THE SPACE THE ACCOUNT'S RECORDS USE, and the settings that hold, for a request `signedWhose` passed: the leave first, as for a reading. Never rejects. */
export const spaceSigned = async (whose: { account: string; app: string }, deps: SpaceDeps): Promise<SignedSpaceAnswer> => {
    try {
        const [chain, store] = await Promise.all([deps.chain(), deps.store()]);
        if (!(await store.mayRead(chain, whose.account, whose.app))) return { ok: false, code: "no-leave", message: NO_LEAVE };
        await deps.fold().catch(() => undefined);
        return { ok: true, space: spaceWire(await store.space(chain, whose.account), await deps.kept().catch(() => undefined)) };
    } catch (e) {
        return { ok: false, code: "unavailable", message: `the log could not be read: ${String((e as Error)?.message ?? e).slice(0, 160)}` };
    }
};

/** Reads rows for a request `signedWhose` passed: the leave first, then the rows. Never rejects. */
export const readSigned = async (whose: { account: string; app: string; query: SignedRowsQuery }, deps: ReadDeps): Promise<SignedRowsAnswer> => {
    try {
        const [chain, store] = await Promise.all([deps.chain(), deps.store()]);
        if (!(await store.mayRead(chain, whose.account, whose.app))) return { ok: false, code: "no-leave", message: NO_LEAVE };
        await deps.fold().catch(() => undefined);
        const query = whose.query;
        if (!query.rows) {
            const row = await store.get(chain, whose.account, query.at, query.name);
            return { ok: true, rows: row ? [wireOf(row, query.whole ? "whole" : "row")] : [], more: false };
        }
        const rows = await store.list(chain, whose.account, { before: query.before, limit: query.limit });
        return { ok: true, rows: rows.map((row) => wireOf(row, "list")), more: await earlierThan(store, chain, whose.account, rows) };
    } catch (e) {
        return { ok: false, code: "unavailable", message: `the log could not be read: ${String((e as Error)?.message ?? e).slice(0, 160)}` };
    }
};
