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
// bytes; or one row, by its time and name, with its bytes. Each row says what the node answered (its word) and what
// that comes to in one word (`state`). No key and no token is in a row.
//
// THE NODE'S PROOF NEVER LEAVES. A row may hold the node's proof that a block holds the transaction, where it checked
// (./signed-rows.ts). It is the sender's own assurance and is made for nobody else, so a row leaves with WHAT IS
// PROVEN, in words (`proven`: the block and when it was checked, or that the node's proof did not check and why;
// `unchecked`; `withdrawn`; `unplaced`), and never with the proof. And A ROW LEAVES AS A LIST OF NAMED MEMBERS (`SignedWire`,
// `wireOf`), written out here and not taken from the stored row's type: what a row gains later stays in the store
// until it is named here. Home's own page is given this same form: it carries an app's reading to the app's page.
//
// `signedWhose` is pure. `readSigned` is given the store and the fold.
import { keysRefusal } from "./acting";
import { DOCK_APP } from "./origin";
import { SHELL_APP } from "./shell";
import { type SignedProven, type SignedState, idDiffers, provenOf, stateOf } from "./signed-log";
import type { SignedRow, SignedStore } from "./signed-rows";

export type SignedCode = "another-account" | "refused" | "no-leave" | "unavailable";
export type SignedRequest = { action: "signed"; as: unknown; before?: unknown; limit?: unknown; at?: unknown; name?: unknown; ask?: unknown };
export type SignedChannel = { app: string; shell?: string; terminal?: boolean };
export type SignedQuery = { rows: true; before?: number; limit?: number } | { rows: false; at: number; name: string };
export type SignedWhose = { ok: true; account: string; app: string; query: SignedQuery } | { ok: false; code: SignedCode; message: string };

/**
 * A ROW AS IT LEAVES THIS FRAME, for a page or for anybody: EVERY MEMBER THAT LEAVES IS NAMED HERE, down to the
 * members of what a row holds, and `wireOf` copies these and nothing else. It is not made from the stored row's type
 * (a row that gains a member would then hand it out unasked).
 */
export type SignedWire = {
    /** With `at`, what the row is known by. */
    name: string;
    /** When it was handed to be sent (ms). */
    at: number;
    path: string;
    app: string;
    shell?: string;
    account: string;
    as?: string;
    to: string;
    /** The transaction's id, 64 hex digits ("": the bytes could not be read). */
    id: string;
    actions: { sender: string; service: string; method: string; size: number }[];
    actionCount: number;
    /** The transaction's header, its members named as the chain names them (./signed-rows.ts `SignedTapos`). */
    tapos?: { expiration: number; flags: number; refBlockIndex: number; claimBudget: number };
    claims: number;
    proofs: number;
    size: number;
    unread?: string;
    background?: true;
    words?: string;
    /** WHAT THE NODE ANSWERED: its word, not a proof. */
    answer?: {
        at: number;
        status: number;
        level?: string;
        outcome?: string;
        id?: string;
        block?: { number: number; id: string };
        error?: string;
        cause?: string;
        action?: { index?: number; service?: string; method?: string };
    };
    /** What the node's word comes to. */
    state: SignedState;
    /** The node named another transaction than the one sent. */
    differs: boolean;
    /**
     * WHAT IS PROVEN TO THE SENDER (signed-log.ts `provenOf`): the block the transaction was proven to be in and when
     * that was checked on this device, or that the node's proof did not check, the step and why. Never the proof.
     * `final` in it is the node's word that the proven block is irreversible: it is not proven.
     */
    proven?: SignedProven;
    /** The node gave a proof and nothing was checked on this device: why, and when. It says nothing of that proof. */
    unchecked?: { why: string; at: number };
    /** The blocks of earlier proofs that are the row's proof no longer, newest first: each with when its proof had been checked. */
    withdrawn?: { number: number; id: string; at: number }[];
    /**
     * WHERE THE TRANSACTION IS NOW IS NOT KNOWN: the row had a proof of the block `was` (its id; it is in `withdrawn`),
     * and a node that was asked named another block at that height (`named`: the node's word; `at`: when). It does
     * not say that the transaction is in no block.
     */
    unplaced?: { was: string; named: { number: number; id: string }; at: number };
    /** What was sent, as hex: only on the one row asked for by its time and name, where the log kept it. */
    bytes?: string;
};
export type SignedAnswer = { ok: true; rows: SignedWire[]; more: boolean } | { ok: false; code: SignedCode; message: string };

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
    if (request.at !== undefined || request.name !== undefined) {
        if (!time(request.at) || typeof request.name !== "string" || !NAME.test(request.name)) return no("refused", "a row is asked for by its time and its name");
        return { ok: true, account: user, app, query: { rows: false, at: request.at, name: request.name } };
    }
    if (request.before !== undefined && !time(request.before)) return no("refused", "`before` is a time in milliseconds");
    if (request.limit !== undefined && !(time(request.limit) && request.limit > 0)) return no("refused", "`limit` is a number of rows");
    const query: SignedQuery = { rows: true };
    if (request.before !== undefined) query.before = request.before as number;
    if (request.limit !== undefined) query.limit = request.limit as number;
    return { ok: true, account: user, app, query };
};

const hex = (bytes: Uint8Array) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");

/** The node's word as it leaves: its named members. */
const answerOf = (said: NonNullable<SignedRow["answer"]>): NonNullable<SignedWire["answer"]> => {
    const answer: NonNullable<SignedWire["answer"]> = { at: said.at, status: said.status };
    if (said.level !== undefined) answer.level = said.level;
    if (said.outcome !== undefined) answer.outcome = said.outcome;
    if (said.id !== undefined) answer.id = said.id;
    if (said.block) answer.block = { number: said.block.number, id: said.block.id };
    if (said.error !== undefined) answer.error = said.error;
    if (said.cause !== undefined) answer.cause = said.cause;
    if (said.action) {
        answer.action = {};
        if (said.action.index !== undefined) answer.action.index = said.action.index;
        if (said.action.service !== undefined) answer.action.service = said.action.service;
        if (said.action.method !== undefined) answer.action.method = said.action.method;
    }
    return answer;
};

/**
 * A stored row AS IT LEAVES (`SignedWire`): each member copied by its name, and what the row holds copied member by
 * member too. Nothing is spread: a member this does not name does not leave. OF A PROOF, what is proven and no
 * more (`provenOf`): the proof itself, and its bytes, stay in the store.
 */
export const wireOf = (row: SignedRow, withBytes: boolean): SignedWire => {
    const wire: SignedWire = {
        name: row.name,
        at: row.at,
        path: row.path,
        app: row.app,
        account: row.account,
        to: row.to,
        id: row.id,
        actions: row.actions.map((action) => ({ sender: action.sender, service: action.service, method: action.method, size: action.size })),
        actionCount: row.actionCount,
        claims: row.claims,
        proofs: row.proofs,
        size: row.size,
        state: stateOf(row),
        differs: idDiffers(row),
    };
    if (row.shell !== undefined) wire.shell = row.shell;
    if (row.as !== undefined) wire.as = row.as;
    if (row.tapos) wire.tapos = { expiration: row.tapos.expiration, flags: row.tapos.flags, refBlockIndex: row.tapos.refBlockIndex, claimBudget: row.tapos.claimBudget };
    if (row.unread !== undefined) wire.unread = row.unread;
    if (row.background === true) wire.background = true;
    if (row.words !== undefined) wire.words = row.words;
    if (row.answer) wire.answer = answerOf(row.answer);
    const proven = provenOf(row);
    if (proven) wire.proven = proven;
    if (row.proofUnchecked) wire.unchecked = { why: row.proofUnchecked.why, at: row.proofUnchecked.at };
    if (row.withdrawn?.length) wire.withdrawn = row.withdrawn.map((block) => ({ number: block.number, id: block.id, at: block.at }));
    if (row.unplaced) wire.unplaced = { was: row.unplaced.was, named: { number: row.unplaced.named.number, id: row.unplaced.named.id }, at: row.unplaced.at };
    if (withBytes && row.bytes) wire.bytes = hex(row.bytes);
    return wire;
};

/**
 * A stored row as a developer or a test is handed it in this frame's own context (host-entry.ts `signedLog.rows`):
 * as it leaves for a page, and its bytes as the log keeps them. Not the proof either.
 */
export type SignedOwn = Omit<SignedWire, "bytes"> & { bytes?: Uint8Array };
export const ownOf = (row: SignedRow): SignedOwn => {
    const { bytes: _hex, ...wire } = wireOf(row, false);
    return row.bytes ? { ...wire, bytes: row.bytes } : wire;
};
/** The account's rows for that reading (`ownOf` each), newest first. */
export const ownRows = async (store: SignedStore, chain: string, account: string, options?: { before?: number; limit?: number }): Promise<SignedOwn[]> => (await store.list(chain, account, options)).map(ownOf);

export type ReadDeps = {
    chain(): Promise<string>;
    store(): Promise<SignedStore>;
    /** Moves what was noted and is not yet a row into the rows (signed-rows.ts `foldNoted`). A failure is not the reader's: what is there is read. */
    fold(): Promise<unknown>;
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

/** Reads for a request `signedWhose` passed: the leave first, then the rows. Never rejects. */
export const readSigned = async (whose: Extract<SignedWhose, { ok: true }>, deps: ReadDeps): Promise<SignedAnswer> => {
    try {
        const [chain, store] = await Promise.all([deps.chain(), deps.store()]);
        if (!(await store.mayRead(chain, whose.account, whose.app))) return { ok: false, code: "no-leave", message: NO_LEAVE };
        await deps.fold().catch(() => undefined);
        if (!whose.query.rows) {
            const row = await store.get(chain, whose.account, whose.query.at, whose.query.name);
            return { ok: true, rows: row ? [wireOf(row, true)] : [], more: false };
        }
        const rows = await store.list(chain, whose.account, { before: whose.query.before, limit: whose.query.limit });
        return { ok: true, rows: rows.map((row) => wireOf(row, false)), more: await earlierThan(store, chain, whose.account, rows) };
    } catch (e) {
        return { ok: false, code: "unavailable", message: `the log could not be read: ${String((e as Error)?.message ?? e).slice(0, 160)}` };
    }
};
