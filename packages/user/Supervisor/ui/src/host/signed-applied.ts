// NO SURPRISES: A TRANSACTION APPLIED AS THE ACCOUNT THAT THIS BROWSER DID NOT SEND.
//
// The chain says, to each account a transaction was applied as, that it was
// (`transact`'s history event `applied(Audience who, Checksum256 id)`:
// services/system/Transact.hpp; once for each transaction applied in a block,
// to its top-level senders, the first 64 of them; nothing for one that
// failed). A signed-in user's host hears it on its event socket (events.ts
// `register`) and holds it against THE LOG OF WHAT THIS BROWSER SENT
// (signed-rows.ts):
//   - an id the log has: the event is written on that row (`applied`): the
//     node's word by a second road, and the end of "sent, outcome not known"
//     for a push whose answer never came;
//   - an id the log does not have, that no page of this origin said it was
//     sending, and that is still not there after the pages were asked to
//     move their notes to the rows: NOT SENT FROM THIS BROWSER. A row says
//     so (`path` "elsewhere": its id, the block, when it was heard) and the
//     person is told (`elsewhere`: the host gives it to the dock).
//
// WHAT THAT MEANS AND DOES NOT. "Not sent from this browser" is said of every
// transaction sent as the account from another browser, another device or
// the command line: until a person's devices tell each other what they send,
// this browser cannot tell those from a transaction nobody of theirs sent.
// The event gives an id and nothing else: which app and which action is not
// known here. And it is THE NODE'S WORD, of the node this browser is
// connected to: a node that hides a transaction is not caught by this (the
// proof of what a block holds is: gofractally/psibase, the transaction tree).
//
// HOW A HOST KNOWS WHAT THIS BROWSER SENT, though it may run in a worker (no
// localStorage) and the page that sent is waiting in a synchronous push:
// every page says what it is about to send on this origin's channel
// (`HOST_SIGNED_SENDING`, signed-log.ts `noteSending`), with the bytes, and
// the host reads the id from them. For what was sent before this host
// listened it asks the pages to move their notes to the rows (`{ fold }`)
// and waits for one to say it did, or `LAST_MS` at most.
//
// ONE TELLING FOR A BROWSER, whatever number of hosts hear the event (one for
// each account and role, in the worker or in frames): the row is written by
// one find-or-insert in the log's database (`sawApplied`), and only the
// context whose call inserted it tells the person. An event handed twice
// (events.ts `Listener.event`) writes nothing the second time.
//
// NOT HERE: what was applied while no host of the account was listening (the
// socket was down, the browser was closed) is not noticed: it takes a
// reading of the history index when the socket is back, which is not written.
// An action a service made AS the account inside another's transaction
// (`runAs`) is not announced by the chain: the event is about who sent.
import { bytesToHex } from "@noble/hashes/utils";

import * as psio from "../../../../../../external/psio/js/src/index";
import { KIND_HISTORY, eventOf } from "./codec";
import type { Listener } from "./events";
import { type SeenApplied, type SignedSaid, fromBase64 } from "./signed-log";
import { MOST_ROWS, type SignedStore, elsewhereName, readSent } from "./signed-rows";
import { HOST_SIGNED_SENDING } from "./storage-keys";

const { record, list, tuple, bool, u64, fixedBytes } = psio;

/** psibase::transactionAppliedBit (psibase/UiEvent.hpp): `applied` is the second of transact's history events. */
export const APPLIED_BIT = 2n;
/** A history event's data begins with the name its service's schema knows it by (psibase::eventNameSize bytes), then its packed arguments. */
const NAME_SIZE = 8;
const APPLIED_NAME = psio.methodToNumber("applied");
// psibase::Audience and the event's argument list, as C++ packs them (`std::tuple<Audience, Checksum256>`).
const Audience = record("Audience", { readers: list(u64), everyone: bool });
const Applied = tuple(Audience, fixedBytes(32));

/** For how long an id a page said it is sending is remembered (a transaction is good for 120 blocks after its reference block: common-lib tapos.ts). */
export const SENDING_MS = 10 * 60 * 1000;
/** The most such ids, and the most events remembered as handled. */
export const MOST_REMEMBERED = 512;
/** For how long a page's "moved" is waited for, each time it is asked. */
export const ASK_MS = 1500;
/** After one page said it moved its notes: the others are given this long. */
export const SETTLE_MS = 400;
/** No page answered: how long after the event the log is read a last time before the transaction is said to be from elsewhere. */
export const LAST_MS = 5000;
/** A transaction a page SAID it is sending: when its row is looked for again (ms after the event), for the event to be written on it. */
export const OWN_MS = [ASK_MS, LAST_MS, 20_000];

/**
 * What `applied` says, if `body` is that event: the transaction's id (64 hex digits) and whom it was applied as (the
 * accounts' numbers). None: another event, or bytes that are not it.
 */
export const appliedOf = (body: Uint8Array): { id: string; readers: bigint[] } | undefined => {
    const event = eventOf(body);
    if (!event || (event.kinds & KIND_HISTORY) === 0 || event.event !== APPLIED_BIT) return undefined;
    const data = event.data;
    if (data.length <= NAME_SIZE) return undefined;
    if (new DataView(data.buffer, data.byteOffset, NAME_SIZE).getBigUint64(0, true) !== APPLIED_NAME) return undefined;
    const args = data.subarray(NAME_SIZE);
    if (!Applied.validate(args).ok) return undefined;
    const [who, id] = Applied.decode(args) as [{ readers: bigint[]; everyone: boolean }, Uint8Array];
    return { id: bytesToHex(id), readers: who.readers };
};

/** A transaction applied as `account` that this browser did not send: what is known of it. `at`: when this host heard the event (ms). */
/** `at` and `name`: the row's place in the log (what a page reads one row by). */
export type Elsewhere = { account: string; id: string; block: number; at: number; name: string };

/** This context's end of the channel of what is being sent (signed-log.ts). */
export type SaidChannel = { post(what: SignedSaid): void; listen(heard: (what: unknown) => void): void; close(): void };
/** The browser's; none where the context has no BroadcastChannel. */
export const saidChannel = (): SaidChannel | undefined => {
    if (typeof BroadcastChannel === "undefined") return undefined;
    const channel = new BroadcastChannel(HOST_SIGNED_SENDING);
    return { post: (what) => channel.postMessage(what), listen: (heard) => channel.addEventListener("message", (event) => heard((event as MessageEvent).data)), close: () => channel.close() };
};

export type AppliedDeps = {
    /** The chain's id and the account this host runs as, and that account's number (as the event's audience has it). */
    chain: string;
    account: string;
    number: bigint;
    /** The log (the browser's: signed-rows.ts `browserSigned`). */
    store: SignedStore;
    now(): number;
    setTimeout(run: () => void, ms: number): unknown;
    /** This context's end of the channel; none: nothing is heard of what pages send, and none can be asked to move its notes. */
    channel: SaidChannel | undefined;
    /** NOT SENT FROM THIS BROWSER, found by this context and no other: the person is to be told. */
    elsewhere(found: Elsewhere): void;
    log(line: string): void;
};

const remember = <V>(map: Map<string, V>, key: string, value: V) => {
    map.delete(key);
    map.set(key, value);
    if (map.size > MOST_REMEMBERED) map.delete(map.keys().next().value as string);
};

/**
 * The host's listener for `applied` (events.ts `register`), and `end` for when the host ends. `settled`: resolves
 * when every event handed so far has been dealt with (for a test).
 */
export const appliedReader = (deps: AppliedDeps): { listener: Listener; end(): void; settled(): Promise<void> } => {
    /** The ids pages said they are sending, and when. */
    const sending = new Map<string, number>();
    /** The events dealt with: id to block. */
    const handled = new Map<string, number>();
    /** The askings a page has not answered yet. */
    const asks = new Map<number, () => void>();
    let asked = Math.floor(Math.random() * 0x7fff_ffff);
    let ended = false;
    const work = new Set<Promise<void>>();

    deps.channel?.listen((what) => {
        if (!what || typeof what !== "object") return;
        const said = what as { sending?: unknown; note?: { bytes?: unknown }; bytes?: unknown; folded?: unknown };
        if (typeof said.folded === "number") return void asks.get(said.folded)?.();
        if (typeof said.sending !== "string") return;
        // What it is, read from the bytes themselves (as the row's id is): a note without them names nothing.
        try {
            const sent = said.bytes instanceof Uint8Array ? said.bytes : typeof said.note?.bytes === "string" ? fromBase64(said.note.bytes) : undefined;
            if (!sent) return;
            const now = deps.now();
            for (const [id, at] of sending) if (now - at > SENDING_MS) sending.delete(id);
            remember(sending, readSent(sent).id, now);
        } catch {
            /* not a transaction this can read: its row will say so, and has no id either */
        }
    });

    const wait = (ms: number) => new Promise<void>((resolve) => void deps.setTimeout(resolve, Math.max(0, ms)));
    /** Asks the pages to move their notes to the rows. Whether one said it did, within `ASK_MS`. */
    const askFold = () =>
        new Promise<boolean>((resolve) => {
            if (!deps.channel) return resolve(false);
            const number = ++asked;
            asks.set(number, () => {
                asks.delete(number);
                resolve(true);
            });
            try {
                deps.channel.post({ fold: number });
            } catch {
                asks.delete(number);
                return resolve(false);
            }
            deps.setTimeout(() => {
                if (asks.delete(number)) resolve(false);
            }, ASK_MS);
        });

    const settle = async (id: string, block: number) => {
        const seen: SeenApplied = { block, at: deps.now() };
        const since = (ms: number) => wait(seen.at + ms - deps.now());
        const write = (insert: boolean) => deps.store.sawApplied(deps.chain, deps.account, id, seen, insert);
        // A row has it (it was written down before the event came).
        if ((await write(false)) !== "missing") return;
        // A PAGE SAID IT IS SENDING IT: it is this browser's, and never called anything else. Its row is written
        // when the page that sent it has its answer (or by whoever is asked now); the event waits for it.
        const own = async () => {
            for (const at of OWN_MS) {
                // (A page that says it moved the notes has written the row, if the note was in the store: looked for at once, and again at the time.)
                if ((await Promise.race([askFold(), since(at).then(() => false)])) && (ended || (await write(false)) !== "missing")) return;
                await since(at);
                if (ended || (await write(false)) !== "missing") return;
            }
            deps.log(`transaction ${id} was applied in block ${block}; this browser sent it, and its row was not written in time for that to be said on it`);
        };
        if (sending.has(id)) return own();
        // NOBODY SAID IT. A page may have sent it before this host listened: its note is in the store, and any
        // page can move it. One that says it did has moved every note there is; the others get a moment.
        if (await askFold()) await wait(SETTLE_MS);
        else await since(LAST_MS);
        if (ended) return;
        // (Said meanwhile: the page's saying and the chain's event travel by different roads.)
        if (sending.has(id)) return own();
        // The row that has it by now has the event written on it; where there is none, it is NOT FROM HERE, and the
        // one context whose writing made the row tells the person.
        if ((await write(true)) !== "inserted") return;
        await deps.store.trim(deps.chain, deps.account, MOST_ROWS).catch(() => 0);
        deps.elsewhere({ account: deps.account, id, block, at: seen.at, name: elsewhereName(id) });
    };

    return {
        listener: {
            service: "transact",
            bits: APPLIED_BIT,
            kinds: KIND_HISTORY,
            event: (block, body) => {
                if (ended) return;
                const applied = appliedOf(body);
                // (The node sends an account only what it is among the readers of; what it is not, is not this account's.
                // A transaction with more senders than one event names is said in SEVERAL events of the same id, each
                // sender in one of them, gofractally/psibase#2720: so this is asked BEFORE the id is remembered below,
                // and an event of that id for the other senders takes nothing from the one that names this account.)
                if (!applied || !applied.readers.includes(deps.number)) return;
                // Handed again (events.ts `Listener.event`): nothing is done twice for one block.
                if (handled.get(applied.id) === block) return;
                remember(handled, applied.id, block);
                const done: Promise<void> = settle(applied.id, block)
                    .catch((e) => deps.log(`transaction ${applied.id}, applied in block ${block}, could not be held against the log of what this browser sent: ${String((e as Error)?.message ?? e)}`))
                    .finally(() => void work.delete(done));
                work.add(done);
            },
        },
        end: () => {
            ended = true;
            try {
                deps.channel?.close();
            } catch {
                /* it is closed */
            }
        },
        settled: async () => {
            while (work.size > 0) await Promise.all([...work]);
        },
    };
};
