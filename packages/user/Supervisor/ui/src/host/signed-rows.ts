// THE LOG OF WHAT THIS BROWSER SENT TO BE PUT IN A BLOCK: the rows.
//
// A row is one transaction this origin pushed (noted before it left:
// ./signed-log.ts, which says why and where from), filed by
// [chain id, account, time sent, the note's name]:
//   - WHAT WAS SENT, read from the bytes themselves and not from anybody's
//     description of them: the transaction's id (the SHA-256 of the packed
//     `Transaction`, what was signed), each action's sender, service and
//     method, the reference block and the expiration it was signed with
//     (`tapos`), how many claims and proofs; and the bytes, where they are
//     no more than `KEPT_BYTES`;
//   - FOR WHOM: the app whose page it was sent for, the account it is filed
//     under (the first action's sender, or who the sender of the push said);
//   - WHAT THE NODE ANSWERED (`answer`): ITS WORD, not a proof. The block it
//     names is where it SAYS the transaction is. A proof that the block
//     holds the transaction is asked for later and checked against `id`
//     (gofractally/psibase: the transaction tree; not built yet).
// AND ONE THIS BROWSER DID NOT SEND: a transaction the chain's event says
// was applied as the account (./signed-applied.ts) that no row here has is
// a row too (`path` "elsewhere"): its id, the block the event named and
// when it was heard, and nothing else, for nothing else is known of it.
// The same event is written on a row this browser did send (`applied`).
// A ROW IS FOUND BY ITS TRANSACTION'S ID through a mark kept in the same
// store, under [chain id, ":" + account, id] (no text of an account has
// a ":" in it, neither a name nor the "#" form of a number with no
// spelling, so no reading of an account's rows meets one): the mark says
// the row's time and name.
// It is the person's own record. It is kept when they sign out and read only
// for who is signed in; "Erase what this browser kept" and a change of the
// network's chain remove it (storage-keys.ts). Nothing reads it on a timer.
//
// WHO MAY READ IT: no plugin and no page, except an app the person gave
// leave to (`readers`, by [chain id, account, app]); the leave is written on
// the dock's word only (./signed-dock.ts).
//
// The reading is TOLERANT, unlike the check's (./transaction.ts, which must
// refuse what is not exactly a transaction): the log records what was sent
// whatever it was. Bytes that cannot be read are a row all the same, with
// why (`unread`), no id and no actions.
import { sha256 } from "@noble/hashes/sha256";
import { bytesToHex } from "@noble/hashes/utils";

import * as psio from "../../../../../../external/psio/js/src/index";
import { appNamePattern } from "../../../../../shared-ui/lib/account-form.ts";
import { accountName, accountNumberFromString } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import { type Note, type NotedAnswer, type SeenApplied, type SignedPath, dropHeld, fromBase64, heldBytes, heldNotes, notedNames, readNote, removeNote } from "./signed-log";
import { HOST_SIGNED_DB, HOST_SIGNED_READERS, HOST_SIGNED_STORE } from "./storage-keys";

const { record, list, optional, nested } = psio;
const { bytes, u8, u16, u32, u64, i64 } = psio;

// As rust/psibase/src/block.rs, and as ./transaction.ts has them for the check.
const Tapos = record("Tapos", { expiration: i64, refBlockSuffix: u32, flags: u16, refBlockIndex: u8 }, { fixed: true });
const Action = record("Action", { sender: u64, service: u64, method: u64, rawData: bytes });
const Claim = record("Claim", { service: u64, rawData: bytes });
const Transaction = record("Transaction", { tapos: Tapos, actions: list(Action), claims: list(Claim) });
const SignedTransaction = record("SignedTransaction", {
    transaction: nested(Transaction, { deferred: true }),
    proofs: list(bytes),
    subjectiveData: optional(list(bytes)),
});

/** The most bytes of a transaction a row keeps; above it the row says the size and the actions, and not the bytes. */
export const KEPT_BYTES = 16 * 1024;
/** The most rows kept for one account on one network; the oldest go first. */
export const MOST_ROWS = 5000;
/** The most actions a row names (a transaction of more says how many it had). */
export const MOST_ACTIONS = 64;
/** The most rows one reading returns. */
export const MOST_LISTED = 200;
/** For how long a page keeps what it sent in memory while no answer has come: after it, a late answer is added to the row already written. */
export const HELD_FOR_MS = 10 * 60 * 1000;

export type SignedAction = { sender: string; service: string; method: string; /** The bytes of its arguments. */ size: number };
export type SignedTapos = {
    /** Seconds since the epoch. Of a SEQUENCED transaction (`flags & 2`, common-lib tapos.ts) it is not a time: it is the sender's sequence number. */
    expiration: number;
    refBlockIndex: number;
    refBlockSuffix: number;
    flags: number;
};

export type SignedRow = {
    v: 1;
    /** The note's name: with `at`, what the row is known by. */
    name: string;
    /** When it was handed to be sent (ms); of a row this browser did not send, when the chain's event was heard. */
    at: number;
    /** Which of this origin's pushes it was; "elsewhere": NOT SENT FROM THIS BROWSER, and only `id` and `applied` say anything of it. */
    path: SignedPath | "elsewhere";
    /** The app whose page it was sent for ("": the sender did not say). A page shown inside Home is its own app's. */
    app: string;
    /** The page that showed that app, where it is another's: Home ("home"), the network's terminal page. */
    shell?: string;
    /** The account it is filed under ("": the bytes named none). */
    account: string;
    /** The account the page was told it acts as, in a role. */
    as?: string;
    /** The origin it was posted to. */
    to: string;
    /** The transaction's id, 64 hex digits ("": the bytes could not be read). */
    id: string;
    actions: SignedAction[];
    /** How many actions the transaction had (more than `actions` names, past `MOST_ACTIONS`). */
    actionCount: number;
    tapos?: SignedTapos;
    claims: number;
    proofs: number;
    /** The size of what was sent. */
    size: number;
    /** What was sent, where it is no more than `KEPT_BYTES`. */
    bytes?: Uint8Array;
    /** Why the bytes could not be read as a signed transaction. */
    unread?: string;
    background?: true;
    words?: string;
    answer?: NotedAnswer;
    /** The chain's event named this id (./signed-applied.ts). */
    applied?: SeenApplied;
    /** On a row "elsewhere": when the dock said the person was told of it (ms; ./signed-dock.ts `signed-told`). None: nobody said so. */
    told?: number;
};

export { type SeenApplied, type SignedState, idDiffers, stateOf } from "./signed-log";

type Read = Pick<SignedRow, "id" | "actions" | "actionCount" | "tapos" | "claims" | "proofs">;

/** What the bytes are, read tolerantly. Throws, saying what is wrong, for bytes that are not a signed transaction. */
export const readSent = (sent: Uint8Array): Read => {
    if (!SignedTransaction.validate(sent).ok) throw new Error("not a packed signed transaction");
    const signed = SignedTransaction.decode(sent);
    const inner = signed.transaction as Uint8Array;
    if (!Transaction.validate(inner).ok) throw new Error("not a packed transaction");
    const tx = Transaction.decode(inner);
    const actions = tx.actions as { sender: bigint; service: bigint; method: bigint; rawData: Uint8Array }[];
    const tapos = tx.tapos as { expiration: bigint; refBlockSuffix: number; flags: number; refBlockIndex: number };
    return {
        id: bytesToHex(sha256(inner)),
        actions: actions.slice(0, MOST_ACTIONS).map((a) => ({
            sender: accountName(a.sender),
            service: accountName(a.service),
            method: psio.numberToMethod(a.method),
            size: a.rawData.length,
        })),
        actionCount: actions.length,
        tapos: { expiration: Number(tapos.expiration), refBlockIndex: tapos.refBlockIndex, refBlockSuffix: tapos.refBlockSuffix, flags: tapos.flags },
        claims: (tx.claims as unknown[]).length,
        proofs: (signed.proofs as unknown[]).length,
    };
};

/**
 * THE KEY AN ACCOUNT'S ROWS ARE UNDER: the one text of its number. A row is filed for whom a page said, by name
 * (`person`), or else for the sender its bytes name, which is a NUMBER; and it is read for who is signed in, by
 * name. A name too long to be spelled in its number is a hash of it there, and the text of such a number is "#" and
 * 13 characters (the account codec): that text and the name are one account, and both give this key. A short name
 * is its own key. (A text that is no account's is its own key too, and nobody is signed in as it.)
 */
export const filedAs = (account: string): string => {
    const number = accountNumberFromString(account);
    return (number !== 0n && accountName(number)) || account;
};

/**
 * A row as it is handed to whoever read it for `account`: under the name they asked by (it may have been filed under
 * the text of the number), and with that name where an action's sender is the same number: the bytes hold the number,
 * and who asked by a name that makes that number is who it is. (Nobody else's name is spelled: Accounts is not asked.)
 */
const asked = (row: SignedRow, account: string): SignedRow => {
    const key = filedAs(account);
    const spell = key !== account && row.actions.some((action) => action.sender === key);
    if (row.account === account && !spell) return row;
    return { ...row, account, ...(spell ? { actions: row.actions.map((action) => (action.sender === key ? { ...action, sender: account } : action)) } : {}) };
};

/** The row of a note and the bytes it was written for (`sent`: absent where neither the note nor a page holds them). */
export const rowOf = (name: string, note: Note, sent: Uint8Array | undefined): SignedRow => {
    const row: SignedRow = { v: 1, name, at: note.at, path: note.path, app: note.app ?? "", account: note.person ?? "", to: note.to ?? "", id: "", actions: [], actionCount: 0, claims: 0, proofs: 0, size: note.size };
    if (note.shell) row.shell = note.shell;
    if (note.as) row.as = note.as;
    if (note.background) row.background = true;
    if (note.words) row.words = note.words;
    if (note.answer) row.answer = note.answer;
    if (!sent) row.unread = "the bytes were not kept (the page that sent it ended first)";
    else {
        try {
            Object.assign(row, readSent(sent));
            if (!row.account) row.account = row.actions[0]?.sender ?? "";
        } catch (e) {
            row.unread = String((e as Error)?.message ?? e).slice(0, 200);
        }
        if (sent.length <= KEPT_BYTES) row.bytes = sent;
    }
    return row;
};

/**
 * A row written again (its answer came after a first folding, or two pages folded the same note): what was READ of
 * the transaction is never lost to a later writing that could not read it, and an answer is never lost to one that
 * has none.
 */
export const merged = (there: SignedRow | undefined, row: SignedRow): SignedRow => {
    if (!there) return row;
    let base = row.id !== "" || there.id === "" ? row : { ...there, app: row.app || there.app };
    const answer = row.answer ?? there.answer;
    if (answer) base = { ...base, answer };
    // (Nor is the chain's event lost to a note folded again: a note never has it.)
    const applied = row.applied ?? there.applied;
    if (applied) base = { ...base, applied };
    // (Nor what the dock said of it.)
    const told = row.told ?? there.told;
    return told === undefined ? base : { ...base, told };
};

/** The row of a transaction this browser did not send: what the chain's event said, and when. Its name is the start of its id (a name is hex digits: signed-reader.ts). */
export const elsewhereName = (id: string) => id.slice(0, 24);
export const elsewhereRow = (account: string, id: string, seen: SeenApplied): SignedRow => ({
    v: 1,
    name: elsewhereName(id),
    at: seen.at,
    path: "elsewhere",
    app: "",
    account,
    to: "",
    id,
    actions: [],
    actionCount: 0,
    claims: 0,
    proofs: 0,
    size: 0,
    applied: seen,
});

/**
 * What the event's word did to the log (`sawApplied`):
 *   known      a row this browser sent has that id: the event is written on it;
 *   elsewhere  a row says already that it was not sent from here (this context or another wrote it: nobody is told again);
 *   inserted   no row had it and one was written now, by THIS call and no other: whoever asked tells the person;
 *   missing    no row has it, and none was to be written.
 */
export type SawApplied = "known" | "elsewhere" | "inserted" | "missing";

/** Where a row is, as the mark of its transaction's id says it. */
type Mark = { at: number; name: string };
const markOf = (chain: string, account: string, id: string) => [chain, `:${filedAs(account)}`, id];

/**
 * AN APP THAT ASKED TO READ THE PERSON'S ROWS, as the dock's settings show it. A line is [chain, account, app]:
 *   no line        the app never asked: its first reading from a page in the dock is put to the person (signed-ask.ts);
 *   allowed false  the person was asked and did not give leave, or took it back: nothing is read;
 *   allowed true   the person gave leave, in the question or by the switch.
 * `at`: when the line was last written (ms). ONLY A LINE THAT SAYS `allowed: true` LETS ANYTHING BE READ.
 */
export type Reader = { app: string; allowed: boolean; at: number };

export type SignedStore = {
    /** Writes a row under [chain, its account, its time, its name], `merged` with what is there. */
    put(chain: string, row: SignedRow): Promise<void>;
    /** The account's rows, newest first: those sent before `before` (ms; absent: all), at most `limit` (and `MOST_LISTED`). */
    list(chain: string, account: string, options?: { before?: number; limit?: number }): Promise<SignedRow[]>;
    /** One row by its time and name; undefined: none. */
    get(chain: string, account: string, at: number, name: string): Promise<SignedRow | undefined>;
    /** Removes the account's oldest rows beyond `most`; says how many went. */
    trim(chain: string, account: string, most: number): Promise<number>;
    /**
     * THE CHAIN'S EVENT NAMED `id` AS APPLIED AS `account`. In one transaction of the store, so that of several
     * contexts that hear the same event exactly one is answered "inserted": the row with that id has the event
     * written on it; where there is none and `insert` is set, a row "elsewhere" is written.
     */
    sawApplied(chain: string, account: string, id: string, seen: SeenApplied, insert: boolean): Promise<SawApplied>;
    /**
     * The account's rows "elsewhere" that nobody has said the person was told of (`told` is not on them), newest
     * first, `most` at the most; `more`: there are others.
     */
    missed(chain: string, account: string, most: number): Promise<{ rows: SignedRow[]; more: boolean }>;
    /**
     * THE PERSON WAS TOLD of the transactions with these ids (the dock's word): `at` is written on each row
     * "elsewhere" of the account that has one of them and is not marked yet. Says how many were marked. A row this
     * browser sent is never marked, nor is an id with no row.
     */
    told(chain: string, account: string, ids: string[], at: number): Promise<number>;
    /** The apps that asked, of this account on this network, by name: those with leave and those without. */
    readers(chain: string, account: string): Promise<Reader[]>;
    /** The app's line; undefined: it never asked. */
    reader(chain: string, account: string, app: string): Promise<Reader | undefined>;
    /**
     * Writes the app's line. Leave given again keeps the time it was given; leave refused or taken back is written
     * with the time each time (it is what an app's asking again is held to: signed-ask.ts). Rejects for what is not an app.
     */
    setReader(chain: string, account: string, app: string, allowed: boolean): Promise<void>;
    /** Removes the app's line: as if it never asked. (A developer's and a test's; the dock has no action for it.) */
    forgetReader(chain: string, account: string, app: string): Promise<void>;
    mayRead(chain: string, account: string, app: string): Promise<boolean>;
    /** `changed` is called after every writing of a line, here or in another context of this origin. Returns how to stop. */
    watch(changed: () => void): () => void;
};

/** How a writing of a line is said to the other contexts of this origin, and heard from them. */
export type Told = { post(): void; listen(heard: () => void): void };
/** This origin's BroadcastChannel of the database's name; none where the context has no such thing. */
const broadcast = (): Told | undefined => {
    if (typeof BroadcastChannel === "undefined") return undefined;
    const channel = new BroadcastChannel(HOST_SIGNED_DB);
    return { post: () => channel.postMessage(0), listen: (heard) => channel.addEventListener("message", () => heard()) };
};
/** Who watches in this context, and the other contexts (reached when first written or watched). As background-store.ts. */
const watchers = (make: () => Told | undefined) => {
    const mine = new Set<() => void>();
    let others: Told | undefined;
    let made = false;
    const tell = () => mine.forEach((changed) => changed());
    const reach = () => {
        if (made) return others;
        made = true;
        try {
            others = make();
            others?.listen(tell);
        } catch {
            others = undefined;
        }
        return others;
    };
    return {
        wrote: () => {
            reach()?.post();
            tell();
        },
        watch: (changed: () => void) => {
            reach();
            mine.add(changed);
            return () => void mine.delete(changed);
        },
    };
};
/** A line as it is read: only `allowed: true` is leave. */
const readerOf = (app: string, value: unknown): Reader => {
    const kept = (value ?? {}) as { allowed?: unknown; at?: unknown };
    return { app, allowed: kept.allowed === true, at: Number(kept.at) || 0 };
};

const APP = appNamePattern;
/** Whether `name` can be an app's (an account's). */
export const isApp = (name: unknown): name is string => typeof name === "string" && APP.test(name);
const checkApp = (app: string) => {
    if (!isApp(app)) throw new Error(`${String(app)} is not an app`);
};
const limitOf = (limit: number | undefined) => (typeof limit === "number" && Number.isSafeInteger(limit) && limit > 0 ? Math.min(limit, MOST_LISTED) : MOST_LISTED);

const open = (idb: IDBFactory) =>
    new Promise<IDBDatabase>((resolve, reject) => {
        const request = idb.open(HOST_SIGNED_DB, 1);
        request.onupgradeneeded = () => {
            request.result.createObjectStore(HOST_SIGNED_STORE);
            request.result.createObjectStore(HOST_SIGNED_READERS);
        };
        request.onerror = () => reject(request.error ?? new Error("the log of what was sent could not be opened"));
        request.onblocked = () => reject(new Error("the log of what was sent is being removed"));
        request.onsuccess = () => {
            const db = request.result;
            db.onversionchange = () => db.close();
            resolve(db);
        };
    });

/** The store in IndexedDB. Each use opens, does one thing in one transaction, and closes. */
export const idbSigned = (idb: IDBFactory, told: () => Told | undefined = broadcast): SignedStore => {
    const { wrote, watch } = watchers(told);
    /** One transaction on one of the two stores: `run` starts its requests and may set what is resolved with. */
    const inStore = async <T>(name: string, mode: IDBTransactionMode, run: (store: IDBObjectStore, done: (value: T) => void) => void): Promise<T> => {
        const db = await open(idb);
        try {
            return await new Promise<T>((resolve, reject) => {
                let value: T;
                const tx = db.transaction(name, mode);
                run(tx.objectStore(name), (v) => void (value = v));
                tx.oncomplete = () => resolve(value);
                tx.onerror = tx.onabort = () => reject(tx.error ?? new Error("the log of what was sent could not be used"));
            });
        } finally {
            db.close();
        }
    };
    // (An array sorts after every number and string: the account's rows are between these two.)
    // (Under the account's key, `filedAs`: a row filed by its sender's number is found by the person's name.)
    const ofAccount = (chain: string, account: string, before?: number) => {
        const key = filedAs(account);
        return typeof before === "number" ? IDBKeyRange.bound([chain, key], [chain, key, before], false, true) : IDBKeyRange.bound([chain, key], [chain, key, []]);
    };
    return {
        put: (chain, row) =>
            inStore<void>(HOST_SIGNED_STORE, "readwrite", (store) => {
                const key = [chain, filedAs(row.account), row.at, row.name];
                const there = store.get(key);
                there.onsuccess = () => {
                    const now = merged(there.result as SignedRow | undefined, row);
                    if (now.id === "") return void store.put(now, key);
                    // The mark of its id: written with the first row that has it. Another row with it that says
                    // "not sent from this browser" WAS WRONG (the event was heard before any page had written this
                    // one down): it goes, and what it heard is this row's.
                    const mark = markOf(chain, now.account, now.id);
                    const marked = store.get(mark);
                    marked.onsuccess = () => {
                        const at = marked.result as Mark | undefined;
                        if (!at || (at.at === now.at && at.name === now.name)) {
                            store.put(now, key);
                            if (!at) store.put({ at: now.at, name: now.name } satisfies Mark, mark);
                            return;
                        }
                        const otherKey = [chain, filedAs(now.account), at.at, at.name];
                        const other = store.get(otherKey);
                        other.onsuccess = () => {
                            const that = other.result as SignedRow | undefined;
                            if (that && (that.path !== "elsewhere" || now.path === "elsewhere")) return void store.put(now, key);
                            if (that) store.delete(otherKey);
                            store.put(that?.applied && !now.applied ? { ...now, applied: that.applied } : now, key);
                            store.put({ at: now.at, name: now.name } satisfies Mark, mark);
                        };
                    };
                };
            }),
        list: (chain, account, options = {}) =>
            inStore<SignedRow[]>(HOST_SIGNED_STORE, "readonly", (store, done) => {
                const rows: SignedRow[] = [];
                const most = limitOf(options.limit);
                done(rows);
                const cursor = store.openCursor(ofAccount(chain, account, options.before), "prev");
                cursor.onsuccess = () => {
                    const at = cursor.result;
                    if (!at || rows.length >= most) return;
                    rows.push(asked(at.value as SignedRow, account));
                    at.continue();
                };
            }),
        get: (chain, account, at, name) =>
            inStore<SignedRow | undefined>(HOST_SIGNED_STORE, "readonly", (store, done) => {
                const got = store.get([chain, filedAs(account), at, name]);
                got.onsuccess = () => done(got.result ? asked(got.result as SignedRow, account) : undefined);
            }),
        trim: (chain, account, most) =>
            inStore<number>(HOST_SIGNED_STORE, "readwrite", (store, done) => {
                done(0);
                const range = ofAccount(chain, account);
                const count = store.count(range);
                count.onsuccess = () => {
                    let over = count.result - most;
                    if (over <= 0) return;
                    done(over);
                    // (Read with its value: the mark of a row that goes, goes with it, where it is that row's.)
                    const cursor = store.openCursor(range);
                    cursor.onsuccess = () => {
                        const at = cursor.result;
                        if (!at || over <= 0) return;
                        const gone = at.value as SignedRow;
                        store.delete(at.primaryKey);
                        if (gone.id) {
                            const mark = markOf(chain, account, gone.id);
                            const marked = store.get(mark);
                            marked.onsuccess = () => {
                                const said = marked.result as Mark | undefined;
                                if (said && said.at === gone.at && said.name === gone.name) store.delete(mark);
                            };
                        }
                        --over;
                        at.continue();
                    };
                };
            }),
        sawApplied: (chain, account, id, seen, insert) =>
            inStore<SawApplied>(HOST_SIGNED_STORE, "readwrite", (store, done) => {
                done("missing");
                const mark = markOf(chain, account, id);
                const add = () => {
                    if (!insert) return;
                    const row = elsewhereRow(account, id, seen);
                    store.put(row, [chain, filedAs(account), row.at, row.name]);
                    store.put({ at: row.at, name: row.name } satisfies Mark, mark);
                    done("inserted");
                };
                const marked = store.get(mark);
                marked.onsuccess = () => {
                    const at = marked.result as Mark | undefined;
                    if (!at) return add();
                    const key = [chain, filedAs(account), at.at, at.name];
                    const got = store.get(key);
                    got.onsuccess = () => {
                        const row = got.result as SignedRow | undefined;
                        // (A mark whose row is gone says nothing.)
                        if (!row) return add();
                        done(row.path === "elsewhere" ? "elsewhere" : "known");
                        // (Heard again, of the same block: nothing is written. Of another: the chain put it there since.)
                        if (row.applied?.block !== seen.block) store.put({ ...row, applied: seen }, key);
                    };
                };
            }),
        missed: (chain, account, most) =>
            inStore<{ rows: SignedRow[]; more: boolean }>(HOST_SIGNED_STORE, "readonly", (store, done) => {
                const found = { rows: [] as SignedRow[], more: false };
                done(found);
                const cursor = store.openCursor(ofAccount(chain, account), "prev");
                cursor.onsuccess = () => {
                    const at = cursor.result;
                    if (!at) return;
                    const row = at.value as SignedRow;
                    if (row.path === "elsewhere" && row.told === undefined) {
                        // (One past the most is enough to say there are others.)
                        if (found.rows.length >= most) return void (found.more = true);
                        found.rows.push(asked(row, account));
                    }
                    at.continue();
                };
            }),
        told: (chain, account, ids, at) =>
            inStore<number>(HOST_SIGNED_STORE, "readwrite", (store, done) => {
                let marked = 0;
                done(0);
                for (const id of new Set(ids)) {
                    const mark = store.get(markOf(chain, account, id));
                    mark.onsuccess = () => {
                        const place = mark.result as Mark | undefined;
                        if (!place) return;
                        const key = [chain, filedAs(account), place.at, place.name];
                        const got = store.get(key);
                        got.onsuccess = () => {
                            const row = got.result as SignedRow | undefined;
                            if (!row || row.path !== "elsewhere" || row.told !== undefined) return;
                            store.put({ ...row, told: at }, key);
                            done(++marked);
                        };
                    };
                }
            }),
        readers: (chain, account) =>
            inStore<Reader[]>(HOST_SIGNED_READERS, "readonly", (store, done) => {
                const found: Reader[] = [];
                done(found);
                const cursor = store.openCursor(ofAccount(chain, account));
                cursor.onsuccess = () => {
                    const at = cursor.result;
                    if (!at) return;
                    found.push(readerOf(String((at.key as unknown[])[2]), at.value));
                    at.continue();
                };
            }),
        reader: (chain, account, app) =>
            inStore<Reader | undefined>(HOST_SIGNED_READERS, "readonly", (store, done) => {
                const there = store.get([chain, filedAs(account), app]);
                there.onsuccess = () => done(there.result === undefined ? undefined : readerOf(app, there.result));
            }),
        setReader: async (chain, account, app, allowed) => {
            checkApp(app);
            await inStore<void>(HOST_SIGNED_READERS, "readwrite", (store) => {
                const key = [chain, filedAs(account), app];
                const there = store.get(key);
                there.onsuccess = () => {
                    // (Leave that is there keeps the time it was given.)
                    if (allowed && there.result !== undefined && readerOf(app, there.result).allowed) return;
                    store.put({ allowed, at: Date.now() }, key);
                };
            });
            wrote();
        },
        forgetReader: async (chain, account, app) => {
            checkApp(app);
            await inStore<void>(HOST_SIGNED_READERS, "readwrite", (store) => void store.delete([chain, filedAs(account), app]));
            wrote();
        },
        mayRead: (chain, account, app) =>
            inStore<boolean>(HOST_SIGNED_READERS, "readonly", (store, done) => {
                done(false);
                const there = store.get([chain, filedAs(account), app]);
                there.onsuccess = () => done(there.result !== undefined && readerOf(app, there.result).allowed);
            }),
        watch,
    };
};

/** The same in memory: for tests, and for a context with no IndexedDB (nothing is kept there, and nobody may read). */
export const memorySigned = (): SignedStore => {
    const rows = new Map<string, { chain: string; row: SignedRow }>();
    const marks = new Map<string, Mark>();
    const leave = new Map<string, { chain: string; account: string; app: string; allowed: boolean; at: number }>();
    const { wrote, watch } = watchers(() => undefined);
    const key = (...parts: (string | number)[]) => JSON.stringify(parts);
    const newest = (a: SignedRow, b: SignedRow) => (a.at !== b.at ? b.at - a.at : a.name < b.name ? 1 : a.name > b.name ? -1 : 0);
    const of = (chain: string, account: string) => [...rows.values()].filter((r) => r.chain === chain && filedAs(r.row.account) === filedAs(account)).map((r) => asked(r.row, account));
    return {
        put: async (chain, row) => {
            const filed = filedAs(row.account);
            const k = key(chain, filed, row.at, row.name);
            let now = merged(rows.get(k)?.row, row);
            if (now.id !== "") {
                const mark = key(chain, filed, now.id);
                const at = marks.get(mark);
                const otherKey = at && key(chain, filed, at.at, at.name);
                const that = otherKey === undefined || otherKey === k ? undefined : rows.get(otherKey)?.row;
                if (that && that.path === "elsewhere" && now.path !== "elsewhere") {
                    rows.delete(otherKey!);
                    if (that.applied && !now.applied) now = { ...now, applied: that.applied };
                }
                if (!that || (that.path === "elsewhere" && now.path !== "elsewhere")) marks.set(mark, { at: now.at, name: now.name });
            }
            rows.set(k, { chain, row: now });
        },
        list: async (chain, account, options = {}) =>
            of(chain, account)
                .filter((r) => options.before === undefined || r.at < options.before)
                .sort(newest)
                .slice(0, limitOf(options.limit)),
        get: async (chain, account, at, name) => {
            const row = rows.get(key(chain, filedAs(account), at, name))?.row;
            return row ? asked(row, account) : undefined;
        },
        trim: async (chain, account, most) => {
            const old = of(chain, account).sort(newest).slice(Math.max(0, most));
            const filed = filedAs(account);
            for (const r of old) {
                rows.delete(key(chain, filed, r.at, r.name));
                const said = r.id ? marks.get(key(chain, filed, r.id)) : undefined;
                if (said && said.at === r.at && said.name === r.name) marks.delete(key(chain, filed, r.id));
            }
            return old.length;
        },
        sawApplied: async (chain, account, id, seen, insert) => {
            const filed = filedAs(account);
            const mark = key(chain, filed, id);
            const at = marks.get(mark);
            const k = at && key(chain, filed, at.at, at.name);
            const there = k === undefined ? undefined : rows.get(k)?.row;
            if (there) {
                if (there.applied?.block !== seen.block) rows.set(k!, { chain, row: { ...there, applied: seen } });
                return there.path === "elsewhere" ? "elsewhere" : "known";
            }
            if (!insert) return "missing";
            const row = elsewhereRow(account, id, seen);
            rows.set(key(chain, filed, row.at, row.name), { chain, row });
            marks.set(mark, { at: row.at, name: row.name });
            return "inserted";
        },
        missed: async (chain, account, most) => {
            const all = of(chain, account)
                .filter((r) => r.path === "elsewhere" && r.told === undefined)
                .sort(newest);
            return { rows: all.slice(0, Math.max(0, most)), more: all.length > most };
        },
        told: async (chain, account, ids, at) => {
            const filed = filedAs(account);
            let marked = 0;
            for (const id of new Set(ids)) {
                const place = marks.get(key(chain, filed, id));
                const k = place && key(chain, filed, place.at, place.name);
                const row = k === undefined ? undefined : rows.get(k)?.row;
                if (!row || row.path !== "elsewhere" || row.told !== undefined) continue;
                rows.set(k!, { chain, row: { ...row, told: at } });
                ++marked;
            }
            return marked;
        },
        readers: async (chain, account) =>
            [...leave.values()]
                .filter((l) => l.chain === chain && l.account === filedAs(account))
                .map(({ app, allowed, at }) => ({ app, allowed, at }))
                .sort((a, b) => (a.app < b.app ? -1 : a.app > b.app ? 1 : 0)),
        reader: async (chain, account, app) => {
            const there = leave.get(key(chain, filedAs(account), app));
            return there && { app, allowed: there.allowed, at: there.at };
        },
        setReader: async (chain, account, app, allowed) => {
            checkApp(app);
            const k = key(chain, filedAs(account), app);
            if (!(allowed && leave.get(k)?.allowed)) leave.set(k, { chain, account: filedAs(account), app, allowed, at: Date.now() });
            wrote();
        },
        forgetReader: async (chain, account, app) => {
            checkApp(app);
            leave.delete(key(chain, filedAs(account), app));
            wrote();
        },
        mayRead: async (chain, account, app) => leave.get(key(chain, filedAs(account), app))?.allowed === true,
        watch,
    };
};

/** This network's chain id, asked of the node once for this page (as host-entry.ts asks it). */
let chainOfPage: Promise<string> | undefined;
const pageChain = (): Promise<string> =>
    (chainOfPage ??= fetch("/common/chainid", { credentials: "same-origin" })
        .then(async (r) => {
            const id: unknown = r.ok ? await r.json() : undefined;
            if (typeof id !== "string" || id === "") throw new Error("the network did not say which chain it is");
            return id;
        })
        .catch((e) => {
            chainOfPage = undefined;
            throw e;
        }));

/** The store of this browser; where there is no IndexedDB, one in this page's memory. */
let pageStore: SignedStore | undefined;
export const browserSigned = (): SignedStore => (pageStore ??= globalThis.indexedDB ? idbSigned(globalThis.indexedDB) : memorySigned());

export type FoldDeps = { chain(): Promise<string>; store: SignedStore; notes?: Storage; most?: number };

/**
 * EVERY NOTE BECOMES A ROW (or is written over its row, when its answer came after a first folding), and is then
 * removed: the notes in the store, of whatever page, and those this page could not write there. A note with no
 * answer is folded too (its row says "sent"); the page that waits for the answer writes the note again when it
 * comes, and it is folded again. Then each account written to is trimmed to `MOST_ROWS`.
 * Returns how many rows were written. Rejects if the rows cannot be written (the notes stay).
 */
export const foldNoted = async (deps: FoldDeps = { chain: pageChain, store: browserSigned() }): Promise<number> => {
    const held = new Map(heldNotes());
    const names = [...new Set([...notedNames(deps.notes), ...held.keys()])];
    if (names.length === 0) return 0;
    const chain = await deps.chain();
    const touched = new Set<string>();
    let written = 0;
    for (const name of names) {
        // (The store's is the later writing where both are there: the page that sent it writes the answer to both.)
        const kept = readNote(name, deps.notes);
        const note = kept ?? held.get(name);
        if (!note) {
            // Not a note (another form, or damaged): it is not one this can ever fold.
            removeNote(name, deps.notes);
            continue;
        }
        let sent = heldBytes(name);
        if (!sent && note.bytes !== undefined) {
            try {
                sent = fromBase64(note.bytes);
            } catch {
                sent = undefined;
            }
        }
        const row = rowOf(name, note, sent);
        await deps.store.put(chain, row);
        ++written;
        touched.add(row.account);
        // Only what was folded is removed: a note written again meanwhile (its answer came) stays for the next fold.
        const now = readNote(name, deps.notes);
        if (!now || JSON.stringify(now) === JSON.stringify(note)) removeNote(name, deps.notes);
        // (This page keeps the bytes of a note that waits for its answer; not for ever.)
        if (note.answer || Date.now() - note.at > HELD_FOR_MS) dropHeld(name);
    }
    for (const account of touched) await deps.store.trim(chain, account, deps.most ?? MOST_ROWS);
    return written;
};
