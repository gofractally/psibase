// THE LOG OF WHAT THIS BROWSER SENT TO BE PUT IN A BLOCK: the rows.
//
// A row is one transaction this origin pushed (noted before it left:
// ./signed-log.ts, which says why and where from), filed by
// [chain id, account, time sent, the note's name]:
//   - WHAT WAS SENT, read from the bytes themselves and not from anybody's
//     description of them: the transaction's id (the SHA-256 of the packed
//     `Transaction`, what was signed), each action's sender, service and
//     method, the reference block and the expiration it was signed with
//     (`tapos`), how many claims and proofs; and HOW MUCH OF IT IS KEPT:
//       WHOLE   the bytes that were sent, where they are no more than
//               `KEPT_BYTES` (and whatever their size where the browser
//               keeps this storage: `rowOf`);
//       PRUNED  above it: what is said above, and each named action's
//               arguments where they are no more than `SMALL_ARGUMENT`;
//               arguments of more are kept as their size and their SHA-256,
//               so that what was pruned can be checked against bytes shown
//               later. The row says that it holds this form (`pruned`);
//   - FOR WHOM: the app whose page it was sent for, the account it is filed
//     under (the first action's sender, or who the sender of the push said);
//   - WHAT THE NODE ANSWERED (`answer`): ITS WORD, not a proof. The block it
//     names is where it SAYS the transaction is. A proof that the block
//     holds the transaction is asked for later and checked against `id`
//     (gofractally/psibase: the transaction tree; not built yet).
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
import { bytesToHex, hexToBytes } from "@noble/hashes/utils";

import * as psio from "../../../../../../external/psio/js/src/index";
import { appNamePattern } from "../../../../../shared-ui/lib/account-form.ts";
import { accountName, accountNumberFromString } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import { type Note, type NotedAnswer, type SignedPath, dropHeld, fromBase64, heldBytes, heldNotes, notedNames, readNote, removeNote } from "./signed-log";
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

/** The most bytes of a transaction a row keeps WHOLE; a row of more keeps its pruned form. */
export const KEPT_BYTES = 1024 * 1024;
/** The most bytes of one action's arguments a pruned form keeps; arguments of more are kept as their size and their SHA-256. */
export const SMALL_ARGUMENT = 16 * 1024;
/** The most rows kept for one account on one network; the oldest go first. */
export const MOST_ROWS = 5000;
/** The most actions a row names (a transaction of more says how many it had). */
export const MOST_ACTIONS = 64;
/** The most rows one reading returns. */
export const MOST_LISTED = 200;
/** For how long a page keeps what it sent in memory while no answer has come: after it, a late answer is added to the row already written. */
export const HELD_FOR_MS = 10 * 60 * 1000;

export type SignedAction = {
    sender: string;
    service: string;
    method: string;
    /** The bytes of its arguments. */
    size: number;
    /** IN A PRUNED FORM ONLY (a whole row has them in its `bytes`): its arguments, where they are no more than `SMALL_ARGUMENT`. */
    data?: Uint8Array;
    /** IN A PRUNED FORM ONLY: the SHA-256 of its arguments, where they are more. */
    hash?: Uint8Array;
};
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
    /** When it was handed to be sent (ms). */
    at: number;
    path: SignedPath;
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
    /** What was sent, where the row is kept WHOLE. */
    bytes?: Uint8Array;
    /** The row holds the PRUNED FORM: no `bytes`, and each action it names has its `data` or its `hash`. */
    pruned?: true;
    /** Why the bytes could not be read as a signed transaction. */
    unread?: string;
    background?: true;
    words?: string;
    answer?: NotedAnswer;
};

export { type SignedState, idDiffers, stateOf } from "./signed-log";

type Read = Pick<SignedRow, "id" | "actions" | "actionCount" | "tapos" | "claims" | "proofs">;

/** What the bytes are, and the arguments of each action that is named. Throws as `readSent`. */
const unpacked = (sent: Uint8Array): { read: Read; data: Uint8Array[] } => {
    if (!SignedTransaction.validate(sent).ok) throw new Error("not a packed signed transaction");
    const signed = SignedTransaction.decode(sent);
    const inner = signed.transaction as Uint8Array;
    if (!Transaction.validate(inner).ok) throw new Error("not a packed transaction");
    const tx = Transaction.decode(inner);
    const actions = (tx.actions as { sender: bigint; service: bigint; method: bigint; rawData: Uint8Array }[]).slice(0, MOST_ACTIONS);
    const tapos = tx.tapos as { expiration: bigint; refBlockSuffix: number; flags: number; refBlockIndex: number };
    return {
        read: {
            id: bytesToHex(sha256(inner)),
            actions: actions.map((a) => ({
                sender: accountName(a.sender),
                service: accountName(a.service),
                method: psio.numberToMethod(a.method),
                size: a.rawData.length,
            })),
            actionCount: (tx.actions as unknown[]).length,
            tapos: { expiration: Number(tapos.expiration), refBlockIndex: tapos.refBlockIndex, refBlockSuffix: tapos.refBlockSuffix, flags: tapos.flags },
            claims: (tx.claims as unknown[]).length,
            proofs: (signed.proofs as unknown[]).length,
        },
        data: actions.map((a) => a.rawData),
    };
};

/** What the bytes are, read tolerantly. Throws, saying what is wrong, for bytes that are not a signed transaction. */
export const readSent = (sent: Uint8Array): Read => unpacked(sent).read;

/**
 * THE ARGUMENTS OF EACH ACTION A ROW NAMES, as the row holds them: read again from a whole row's bytes; a pruned
 * form's own (`undefined` for an action whose arguments it kept as their hash); none where the row holds neither
 * (`[]`: a row written before the pruned form, or one whose bytes were not kept or cannot be read).
 */
export const argumentsOf = (row: Pick<SignedRow, "bytes" | "pruned" | "actions">): (Uint8Array | undefined)[] => {
    if (row.bytes) {
        try {
            return unpacked(row.bytes).data;
        } catch {
            return [];
        }
    }
    return row.pruned ? row.actions.map((action) => action.data) : [];
};

/**
 * THE PRUNED FORM's actions: each with its arguments where they are small, and with their SHA-256 where they are
 * not. (What was read of the bytes is its own copy, not a view of them: a pruned row does not hold on to the bytes
 * it was pruned from. signed-depths.test.ts holds that.)
 */
const prunedActions = (actions: SignedAction[], data: Uint8Array[]): SignedAction[] =>
    actions.map(({ sender, service, method, size }, i) => ({ sender, service, method, size, ...(data[i].length <= SMALL_ARGUMENT ? { data: data[i] } : { hash: sha256(data[i]) }) }));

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

/**
 * The row of a note and the bytes it was written for (`sent`: absent where neither the note nor a page holds them).
 * `everything`: the browser keeps this storage, and the bytes are kept whole whatever their size.
 */
export const rowOf = (name: string, note: Note, sent: Uint8Array | undefined, everything = false): SignedRow => {
    const row: SignedRow = { v: 1, name, at: note.at, path: note.path, app: note.app ?? "", account: note.person ?? "", to: note.to ?? "", id: "", actions: [], actionCount: 0, claims: 0, proofs: 0, size: note.size };
    if (note.shell) row.shell = note.shell;
    if (note.as) row.as = note.as;
    if (note.background) row.background = true;
    if (note.words) row.words = note.words;
    if (note.answer) row.answer = note.answer;
    if (!sent) row.unread = "the bytes were not kept (the page that sent it ended first)";
    else {
        const whole = everything || sent.length <= KEPT_BYTES;
        try {
            const { read, data } = unpacked(sent);
            Object.assign(row, read);
            if (!row.account) row.account = row.actions[0]?.sender ?? "";
            if (!whole) {
                row.actions = prunedActions(row.actions, data);
                row.pruned = true;
            }
        } catch (e) {
            // (Bytes that are no transaction have no material points to keep: above the bound the row says their size and why.)
            row.unread = String((e as Error)?.message ?? e).slice(0, 200);
        }
        if (whole) row.bytes = sent;
    }
    return row;
};

/**
 * A ROW AS IT IS KEPT: the transaction's id as its 32 bytes (none: the bytes could not be read), and every other
 * hash as bytes too; hex is for where they are shown. A row kept before this form (`v: 1`, its id as text) is read
 * as it is.
 */
type KeptRow = Omit<SignedRow, "v" | "id"> & { v: 2; id: Uint8Array };
const toKept = (row: SignedRow): KeptRow => ({ ...row, v: 2, id: hexToBytes(row.id) });
const fromKept = (kept: SignedRow | KeptRow): SignedRow => (kept.v === 2 ? { ...kept, v: 1, id: bytesToHex(kept.id) } : kept);

/**
 * A row written again (its answer came after a first folding, or two pages folded the same note): what was READ of
 * the transaction is never lost to a later writing that could not read it, and an answer is never lost to one that
 * has none.
 */
export const merged = (there: SignedRow | undefined, row: SignedRow): SignedRow => {
    if (!there) return row;
    const base = row.id !== "" || there.id === "" ? row : { ...there, app: row.app || there.app };
    const answer = row.answer ?? there.answer;
    return answer ? { ...base, answer } : base;
};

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
                there.onsuccess = () => void store.put(toKept(merged(there.result === undefined ? undefined : fromKept(there.result as KeptRow), row)), key);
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
                    rows.push(asked(fromKept(at.value as KeptRow), account));
                    at.continue();
                };
            }),
        get: (chain, account, at, name) =>
            inStore<SignedRow | undefined>(HOST_SIGNED_STORE, "readonly", (store, done) => {
                const got = store.get([chain, filedAs(account), at, name]);
                got.onsuccess = () => done(got.result ? asked(fromKept(got.result as KeptRow), account) : undefined);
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
                    const cursor = store.openKeyCursor(range);
                    cursor.onsuccess = () => {
                        const at = cursor.result;
                        if (!at || over <= 0) return;
                        store.delete(at.primaryKey);
                        --over;
                        at.continue();
                    };
                };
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
    const leave = new Map<string, { chain: string; account: string; app: string; allowed: boolean; at: number }>();
    const { wrote, watch } = watchers(() => undefined);
    const key = (...parts: (string | number)[]) => JSON.stringify(parts);
    const newest = (a: SignedRow, b: SignedRow) => (a.at !== b.at ? b.at - a.at : a.name < b.name ? 1 : a.name > b.name ? -1 : 0);
    const of = (chain: string, account: string) => [...rows.values()].filter((r) => r.chain === chain && filedAs(r.row.account) === filedAs(account)).map((r) => asked(r.row, account));
    return {
        put: async (chain, row) => {
            const k = key(chain, filedAs(row.account), row.at, row.name);
            rows.set(k, { chain, row: merged(rows.get(k)?.row, row) });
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
            for (const r of old) rows.delete(key(chain, filedAs(account), r.at, r.name));
            return old.length;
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

/**
 * WHETHER THE BROWSER KEEPS THIS ORIGIN'S STORAGE (`navigator.storage.persisted()`): true, false, or undefined where
 * it has no such call or the call failed. NOT KNOWN IS NOT "NO": whoever is told must not say that the storage may
 * be cleared when the browser did not say so. Asked each time: the answer can change while a page is open.
 */
export const browserKeeps = async (): Promise<boolean | undefined> => {
    try {
        const storage = globalThis.navigator?.storage;
        if (typeof storage?.persisted !== "function") return undefined;
        const kept: unknown = await storage.persisted();
        return typeof kept === "boolean" ? kept : undefined;
    } catch {
        return undefined;
    }
};

export type FoldDeps = {
    chain(): Promise<string>;
    store: SignedStore;
    notes?: Storage;
    most?: number;
    /** Whether a transaction is kept whole whatever its size (`rowOf`). Absent: where the browser says it keeps this storage. */
    everything?(): Promise<boolean>;
};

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
    const everything = await (deps.everything?.() ?? browserKeeps().then((kept) => kept === true)).catch(() => false);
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
        const row = rowOf(name, note, sent, everything);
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
