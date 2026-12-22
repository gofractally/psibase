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
//       REMEMBERED  of every transaction, whatever else is kept: the first
//               16 bytes of its id and the date it was sent (`Line`).
//   - WHAT IT WAS BILLED (`billed`), where the host heard the billing
//     service say so and the bill is that transaction's beyond doubt: THE
//     NETWORK'S WORD too, as its payer was told it, and heard only while
//     the billing app's plugin ran (`billsFor`). Where the bills of its
//     block cannot be told apart the row says that (`billShared`), and
//     where none was heard it says nothing.
//     HOW LONG AND HOW MUCH are the person's two settings (`SignedKeep`),
//     applied after every fold (`settle`); what is remembered is not
//     removed by them.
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
import { type Bill, type BilledGroup, type Note, type NotedAnswer, type SignedPath, billedHeld, billedSince, dropHeld, fromBase64, heldBytes, heldNotes, notedNames, readNote, removeNote, stateOf } from "./signed-log";
import { HOST_SIGNED_ACCOUNTS, HOST_SIGNED_DB, HOST_SIGNED_LARGE, HOST_SIGNED_LINES, HOST_SIGNED_READERS, HOST_SIGNED_STORE, HOST_SIGNED_VERSION, makeSignedStores } from "./storage-keys";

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
/** A day, in milliseconds. */
export const DAY_MS = 24 * 60 * 60 * 1000;
/** The space an account's records may use where the person set none and not everything is kept (`defaultKeep`). */
export const TAB_QUOTA = 256 * 1024 * 1024;
/** The most the space may be set to where not everything is kept (and "no limit" is more than it). Where everything is kept there is no such bound. */
export const TAB_CEILING = 1024 * 1024 * 1024;
/**
 * What a row is counted as beside what it keeps of the transaction, and what a remembered line is counted as (16
 * bytes of the id and the date). FIGURES, NOT MEASURES: what the browser's database uses for a row is not known to
 * a page. The count is of what the log put there.
 */
export const ROW_BYTES = 256;
export const LINE_BYTES = 24;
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
    /** What the transaction was billed: the one bill its payer got in its block, where this device sent one transaction of that payer in it. */
    billed?: Bill;
    /** The payer's bills of its block cannot be told apart: how many bills the account got in it, and how many of the payer's transactions this device sent in it. */
    billShared?: { bills: number; sent: number };
};
/** What is filed on a row of what its transaction was billed: the figures, or that its block's bills cannot be told apart. */
export type Billing = { billed: Bill } | { billShared: { bills: number; sent: number } };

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
 * hash as bytes too; hex is for where they are shown. (A database of an earlier form is made anew, not read:
 * storage-keys.ts `makeSignedStores`.)
 */
type KeptRow = Omit<SignedRow, "v" | "id"> & { v: 2; id: Uint8Array };
const toKept = (row: SignedRow): KeptRow => ({ ...row, v: 2, id: hexToBytes(row.id) });
const fromKept = (kept: KeptRow): SignedRow => ({ ...kept, v: 1, id: bytesToHex(kept.id) });

/** THE PERSON'S TWO SETTINGS for an account's records on this device. */
export type SignedKeep = {
    /** For how many days a transaction is kept; 0: no limit. */
    keepDays: number;
    /** How many bytes the account's records may use (as `weightOf` counts them); 0: no limit. */
    quota: number;
};
/** What the settings remove, or would: how many whole rows become their pruned form, how many rows become their remembered line, and the bytes that frees. */
export type SignedRemoves = { toPruned: number; toRemembered: number; bytes: number };
/**
 * WHAT AN ACCOUNT'S RECORDS USE: `bytes`, all that is counted, of which `rowBytes` is the rows' (WHAT THE QUOTA
 * BOUNDS; the rest is the remembered lines, `lines` of them, `LINE_BYTES` each, which no setting removes); how many
 * transactions are held whole, how many as less than whole (the pruned form, or what a row names), and how many
 * ONLY as their remembered line; when the oldest row was sent (ms; 0: there is no row); and the person's settings
 * (absent: they set none, and `defaultKeep` holds).
 */
export type SignedSpace = { bytes: number; rowBytes: number; whole: number; pruned: number; remembered: number; lines: number; oldest: number; keep?: SignedKeep };

/** The settings where the person set none: no limit of age; no limit of space where everything is kept (`rowOf`), `TAB_QUOTA` where it is not. */
export const defaultKeep = (everything: boolean): SignedKeep => ({ keepDays: 0, quota: everything ? 0 : TAB_QUOTA });

/** An account's row beside its rows: the running count, written in the same transaction as every row's writing and removal, and the settings. */
type Account = { whole: number; pruned: number; remembered: number; lines: number; bytes: number; keep?: SignedKeep };
const accountOf = (kept: unknown): Account => (kept ? { ...(kept as Account) } : { whole: 0, pruned: 0, remembered: 0, lines: 0, bytes: 0 });
const spaceOf = ({ whole, pruned, remembered, lines, bytes, keep }: Account): SignedSpace => ({ bytes: bytes + lines * LINE_BYTES, rowBytes: bytes, whole, pruned, remembered, lines, oldest: 0, ...(keep ? { keep } : {}) });

const limit = (n: unknown): boolean => Number.isSafeInteger(n) && (n as number) >= 0;
/**
 * THE STORE'S OWN CHECK of what it is handed as settings (and as the time they are applied at): whole numbers, 0 or
 * more. Whatever a request checked before: a NaN, a negative or a fraction would read as "no limit" in `settle`.
 */
const checkKeep = (keep: SignedKeep, now: number = 0): void => {
    if (!limit(keep?.keepDays) || !limit(keep?.quota) || !limit(now)) throw new Error("a limit of the log is a whole number, 0 or more");
};

/** What a row is counted as: what it keeps of the transaction, and `ROW_BYTES`. */
export const weightOf = (row: SignedRow): number => ROW_BYTES + (row.bytes ? row.bytes.length : row.actions.reduce((sum, action) => sum + (action.data ?? action.hash ?? []).length, 0));
/** A row is counted (`by` 1) or no longer counted (-1). */
const tally = (count: Account, row: SignedRow | undefined, by: 1 | -1) => {
    if (!row) return;
    if (row.bytes) count.whole += by;
    else count.pruned += by;
    count.bytes += by * weightOf(row);
};

/**
 * WHETHER A WHOLE ROW HAS A LARGE PART: what its pruned form would not keep. An argument above `SMALL_ARGUMENT`,
 * actions past those it names, or bytes that are no transaction. Such rows are listed apart (`HOST_SIGNED_LARGE`), so
 * that the oldest of them is found without reading every row. (A whole row with none is not pruned: its pruned
 * form would save a signature's worth and lose the bytes.)
 */
const largePart = (row: SignedRow): boolean => !!row.bytes && (row.unread !== undefined || row.actionCount > row.actions.length || row.actions.some((action) => action.size > SMALL_ARGUMENT));
/**
 * THE PRUNED FORM OF A WHOLE ROW, when the quota is reached and it is among the oldest: as `rowOf` makes it for a
 * transaction too large to keep. Bytes that are no transaction leave their size and why. A row that is not whole is itself.
 */
export const prunedOf = (row: SignedRow): SignedRow => {
    if (!row.bytes) return row;
    const { bytes, ...rest } = row;
    try {
        const { read, data } = unpacked(bytes);
        return { ...rest, actions: prunedActions(read.actions, data), pruned: true };
    } catch {
        return rest;
    }
};

/**
 * WHAT IS REMEMBERED OF EVERY TRANSACTION, whatever else is kept and whatever the settings: at [chain, account, the
 * first 16 bytes of its id] the date it was first sent, and how many rows hold it now. None: it is remembered ONLY
 * (the count's `remembered`). Its use: a transaction seen as this account's is told from one this browser sent long
 * ago and no longer holds. Never removed by the age or the quota; "Erase what this browser kept" removes it.
 */
type Line = { at: number; rows: number };
const lineKey = (chain: string, account: string, id: string): IDBValidKey => [chain, account, hexToBytes(id.slice(0, 32)) as BufferSource];
/** A row is given its line when it first has an id. (A row's id does not change: a row is one note's, and a note is of one transaction's bytes.) */
const entersLine = (there: SignedRow | undefined, next: SignedRow) => next.id !== "" && (!there || there.id === "");
/** The line with one more row holding its transaction (`by` 1) or one fewer (-1), and the count told. */
const lineWith = (count: Account, line: Line | undefined, at: number, by: 1 | -1): Line => {
    const rows = (line?.rows ?? 0) + by;
    if (!line) ++count.lines;
    count.remembered += (rows === 0 ? 1 : 0) - (line?.rows === 0 ? 1 : 0);
    return { at: line ? Math.min(line.at, at) : at, rows };
};

/**
 * A row written again (its answer came after a first folding, or two pages folded the same note): what was READ of
 * the transaction is never lost to a later writing that could not read it, an answer is never lost to one that has
 * none, and A WRITING NEVER KEEPS LESS THAN WHAT IS THERE: two foldings can disagree on whether everything is kept
 * (the browser's answer changes while a page is open), and a row that has the bytes does not come back without
 * them. A later writing that has them does replace one that has not.
 */
export const merged = (there: SignedRow | undefined, row: SignedRow): SignedRow => {
    if (!there) return row;
    const base = (row.id !== "" || there.id === "") && (!!row.bytes || !there.bytes) ? row : { ...there, app: row.app || there.app };
    const answer = row.answer ?? there.answer;
    const kept = answer ? { ...base, answer } : base;
    // (What was filed of its bill stays: a note has none, and a row made from a note again would lose it.)
    return there.billed || there.billShared ? withBilling(kept, billingOf(there) as Billing) : kept;
};

/** What a row says of its bill: one of the two, or nothing. */
const billingOf = (row: SignedRow): Billing | Record<string, never> => (row.billed ? { billed: row.billed } : row.billShared ? { billShared: row.billShared } : {});
/** A row with `said` as what it says of its bill, and nothing else of one. */
const withBilling = <R extends { billed?: Bill; billShared?: { bills: number; sent: number } }>(row: R, said: Billing): R => {
    const { billed: _billed, billShared: _shared, ...rest } = row;
    return { ...rest, ...said } as R;
};
/** How many of an account's newest rows are looked at for a block's bills. (A bill is heard within moments of its transaction.) */
export const BILLED_ROWS = 32;
/**
 * WHAT A BLOCK'S BILLS SAY OF THIS DEVICE'S ROWS IN IT. The billing service tells the PAYER what each transaction
 * cost, and names no transaction. So a bill is tied to a row by its block alone, and only where that is beyond doubt:
 *   THE ROWS OF THE GROUP  those of `rows` that the node says are in that block (`in-block` or `final`) and whose
 *                          payer is the group's account. The payer of a transaction is the sender of its first
 *                          action (Transact names it to the billing service before that action's authority is checked).
 *   ONE BILL AND ONE ROW   the bill is that transaction's: the row gets its figures.
 *   ANYTHING ELSE          they are not told apart: each row gets how many bills the account got in the block and
 *                          how many of its transactions this device sent in it (another device of the account sent
 *                          the others). NOTHING IS GUESSED, by size, by order or by what is left over.
 * Returns each row whose filing changes, with what it then says. WHAT THIS RESTS ON: the payer gets one bill for
 * each of its transactions in a block (or none at all, where the account asked for none), so one bill and one row
 * are each other's. NOT SEEN FROM HERE: an account whose bills were turned off or on inside that very block, with
 * another device's transaction beside this one. ../../../SIGNED-LOG.md says so ("What a transaction was billed").
 */
export const billsFor = (group: BilledGroup, rows: SignedRow[]): { row: SignedRow; said: Billing }[] => {
    const these = rows.filter((row) => row.actions[0]?.sender === group.account && row.answer?.block?.number === group.block && ["in-block", "final"].includes(stateOf(row)));
    const said: Billing = group.count === 1 && group.bill && these.length === 1 ? { billed: group.bill } : { billShared: { bills: group.count, sent: these.length } };
    return these.filter((row) => JSON.stringify(billingOf(row)) !== JSON.stringify(said)).map((row) => ({ row, said }));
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
    /** Writes a row under [chain, its account, its time, its name], `merged` with what is there; with it, in the same transaction, its remembered line and the account's count. */
    put(chain: string, row: SignedRow): Promise<void>;
    /** The account's rows, newest first: those sent before `before` (ms; absent: all), at most `limit` (and `MOST_LISTED`). */
    list(chain: string, account: string, options?: { before?: number; limit?: number }): Promise<SignedRow[]>;
    /** One row by its time and name; undefined: none. */
    get(chain: string, account: string, at: number, name: string): Promise<SignedRow | undefined>;
    /** Files what a row's transaction was billed (`billsFor`) on the row that is there: in place of what it said of its bill before. No row: nothing. Nothing else of the row changes, and no count. */
    bill(chain: string, account: string, at: number, name: string, said: Billing): Promise<void>;
    /** What the account's records use, from the running count: no row is read. */
    space(chain: string, account: string): Promise<SignedSpace>;
    /** Writes the person's settings for the account. (Nothing is removed by this: `settle` does that.) */
    setKeep(chain: string, account: string, keep: SignedKeep): Promise<void>;
    /**
     * WHAT THE SETTINGS REMOVE, at `now` (ms), in this order, and no more than they must:
     *   1. THE AGE: every row sent more than `keepDays` days ago becomes its remembered line.
     *   2. THE QUOTA: while the count is above it, the OLDEST whole rows that have a large part become their pruned
     *      form; then, while it still is, the OLDEST rows become their remembered lines. Never a newer row before an
     *      older one of its kind; a row says the form it holds; a remembered line is never removed.
     * `dry`: nothing is written, and what would be removed is said. Says what was (or would be) removed.
     */
    settle(chain: string, account: string, keep: SignedKeep, now: number, dry?: boolean): Promise<SignedRemoves>;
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
        const request = idb.open(HOST_SIGNED_DB, HOST_SIGNED_VERSION);
        request.onupgradeneeded = () => makeSignedStores(request.result);
        request.onerror = () => reject(request.error ?? new Error("the log of what was sent could not be opened"));
        request.onblocked = () => reject(new Error("the log of what was sent is being removed"));
        request.onsuccess = () => {
            const db = request.result;
            db.onversionchange = () => db.close();
            resolve(db);
        };
    });

/** What a request answered, handed on when it has. */
const got = <T>(request: IDBRequest<T>, then: (value: T) => void) => void (request.onsuccess = () => then(request.result));
/** A cursor's places one after another: `each` goes on with `next` or ends the walk with `stop`; `then` runs when it is over. */
const walk = <C extends IDBCursor>(request: IDBRequest<C | null>, each: (at: C, next: () => void, stop: () => void) => void, then: () => void) =>
    void (request.onsuccess = () => {
        const at = request.result;
        if (!at) return then();
        each(at, () => at.continue(), then);
    });
/** The four stores a row's writing or removal is counted in: one transaction on all of them. */
const COUNTED = [HOST_SIGNED_STORE, HOST_SIGNED_LINES, HOST_SIGNED_ACCOUNTS, HOST_SIGNED_LARGE];

/** The store in IndexedDB. Each use opens, does one thing in one transaction, and closes. */
export const idbSigned = (idb: IDBFactory, told: () => Told | undefined = broadcast): SignedStore => {
    const { wrote, watch } = watchers(told);
    /** One transaction on some of the stores: `run` starts its requests and may set what is resolved with. */
    const inStores = async <T>(names: string | string[], mode: IDBTransactionMode, run: (of: (name: string) => IDBObjectStore, done: (value: T) => void) => void): Promise<T> => {
        const db = await open(idb);
        try {
            return await new Promise<T>((resolve, reject) => {
                let value: T;
                const tx = db.transaction(names, mode);
                run(
                    (name) => tx.objectStore(name),
                    (v) => void (value = v),
                );
                tx.oncomplete = () => resolve(value);
                tx.onerror = tx.onabort = () => reject(tx.error ?? new Error("the log of what was sent could not be used"));
            });
        } finally {
            db.close();
        }
    };
    const inStore = <T>(name: string, mode: IDBTransactionMode, run: (store: IDBObjectStore, done: (value: T) => void) => void): Promise<T> => inStores<T>(name, mode, (of, done) => run(of(name), done));
    // (An array sorts after every number and string: the account's rows are between these two.)
    // (Under the account's key, `filedAs`: a row filed by its sender's number is found by the person's name.)
    const ofAccount = (chain: string, account: string, before?: number) => {
        const key = filedAs(account);
        return typeof before === "number" ? IDBKeyRange.bound([chain, key], [chain, key, before], false, true) : IDBKeyRange.bound([chain, key], [chain, key, []]);
    };
    return {
        put: (chain, row) =>
            inStores<void>(COUNTED, "readwrite", (of) => {
                const [sent, lines, accounts, large] = COUNTED.map(of);
                const account = filedAs(row.account);
                const key = [chain, account, row.at, row.name];
                got(accounts.get([chain, account]), (kept) => {
                    const count = accountOf(kept);
                    got(sent.get(key), (held) => {
                        const there = held === undefined ? undefined : fromKept(held as KeptRow);
                        const next = merged(there, row);
                        sent.put(toKept(next), key);
                        // (A row that has a large part keeps it when written again: a writing never keeps less.)
                        if (largePart(next)) large.put(1, key);
                        tally(count, there, -1);
                        tally(count, next, 1);
                        if (!entersLine(there, next)) return void accounts.put(count, [chain, account]);
                        const at = lineKey(chain, account, next.id);
                        got(lines.get(at), (line) => {
                            lines.put(lineWith(count, line as Line | undefined, next.at, 1), at);
                            accounts.put(count, [chain, account]);
                        });
                    });
                });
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
        bill: (chain, account, at, name, said) =>
            inStore<void>(HOST_SIGNED_STORE, "readwrite", (store) => {
                const key = [chain, filedAs(account), at, name];
                got(store.get(key), (held) => {
                    if (held !== undefined) store.put(withBilling(held as KeptRow, said), key);
                });
            }),
        space: (chain, account) =>
            inStores<SignedSpace>([HOST_SIGNED_STORE, HOST_SIGNED_ACCOUNTS], "readonly", (of, done) =>
                got(of(HOST_SIGNED_ACCOUNTS).get([chain, filedAs(account)]), (kept) => {
                    const space = spaceOf(accountOf(kept));
                    done(space);
                    // (The oldest row is the first key of the account's: no row is read for it.)
                    got(of(HOST_SIGNED_STORE).openKeyCursor(ofAccount(chain, account)), (first) => void (space.oldest = first ? Number((first.primaryKey as unknown[])[2]) : 0));
                }),
            ),
        setKeep: async (chain, account, keep) => {
            checkKeep(keep);
            await inStore<void>(HOST_SIGNED_ACCOUNTS, "readwrite", (store) => {
                const at = [chain, filedAs(account)];
                got(store.get(at), (kept) => void store.put({ ...accountOf(kept), keep: { keepDays: keep.keepDays, quota: keep.quota } }, at));
            });
        },
        settle: async (chain, account, keep, now, dry = false) => {
            checkKeep(keep, now);
            return inStores<SignedRemoves>(COUNTED, dry ? "readonly" : "readwrite", (of, done) => {
                const [sent, lines, accounts, large] = COUNTED.map(of);
                const key = filedAs(account);
                const removes: SignedRemoves = { toPruned: 0, toRemembered: 0, bytes: 0 };
                done(removes);
                got(accounts.get([chain, key]), (kept) => {
                    const count = accountOf(kept);
                    const before = count.bytes;
                    /** In a dry run nothing is written: what would have been, by a row's key (undefined: the row would be gone). */
                    const would = new Map<string, SignedRow | undefined>();
                    const over = () => keep.quota > 0 && count.bytes > keep.quota;
                    /** A row becomes its remembered line: the row goes, and its line says one row fewer holds it. */
                    const remember = (at: IDBValidKey, row: SignedRow, then: () => void) => {
                        tally(count, row, -1);
                        ++removes.toRemembered;
                        if (dry) return would.set(JSON.stringify(at), undefined), then();
                        sent.delete(at);
                        large.delete(at);
                        if (row.id === "") return then();
                        const line = lineKey(chain, key, row.id);
                        got(lines.get(line), (held) => {
                            lines.put(lineWith(count, held as Line | undefined, row.at, -1), line);
                            then();
                        });
                    };
                    /** 1. THE AGE: every row sent before the day the person set. */
                    const aged = (then: () => void) => {
                        if (!(keep.keepDays > 0)) return then();
                        walk(sent.openCursor(ofAccount(chain, account, now - keep.keepDays * DAY_MS)), (at, next) => remember(at.primaryKey, fromKept(at.value as KeptRow), next), then);
                    };
                    /** 2. THE QUOTA, FIRST: the oldest whole rows that have a large part keep their pruned form. */
                    const prune = (then: () => void) =>
                        walk(
                            large.openKeyCursor(ofAccount(chain, account)),
                            (at, next, stop) => {
                                if (!over()) return stop();
                                if (would.has(JSON.stringify(at.primaryKey))) return next();
                                got(sent.get(at.primaryKey), (held) => {
                                    // (A key with no row under it should not be there. It must not end this fold
                                    // and every later one: it goes, and the next is looked at.)
                                    if (held === undefined) {
                                        if (!dry) large.delete(at.primaryKey);
                                        return next();
                                    }
                                    const row = fromKept(held as KeptRow);
                                    const less = prunedOf(row);
                                    tally(count, row, -1);
                                    tally(count, less, 1);
                                    ++removes.toPruned;
                                    if (dry) would.set(JSON.stringify(at.primaryKey), less);
                                    else {
                                        sent.put(toKept(less), at.primaryKey);
                                        large.delete(at.primaryKey);
                                    }
                                    next();
                                });
                            },
                            then,
                        );
                    /** 3. THE QUOTA, THEN: the oldest rows become their remembered lines. */
                    const drop = (then: () => void) =>
                        walk(
                            sent.openCursor(ofAccount(chain, account)),
                            (at, next, stop) => {
                                if (!over()) return stop();
                                const name = JSON.stringify(at.primaryKey);
                                if (would.has(name) && !would.get(name)) return next();
                                remember(at.primaryKey, would.get(name) ?? fromKept(at.value as KeptRow), next);
                            },
                            then,
                        );
                    aged(() =>
                        prune(() =>
                            drop(() => {
                                removes.bytes = before - count.bytes;
                                if (!dry) accounts.put(count, [chain, key]);
                            }),
                        ),
                    );
                });
            });
        },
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
    const lines = new Map<string, Line>();
    const accounts = new Map<string, Account>();
    const leave = new Map<string, { chain: string; account: string; app: string; allowed: boolean; at: number }>();
    const { wrote, watch } = watchers(() => undefined);
    const key = (...parts: (string | number)[]) => JSON.stringify(parts);
    const newest = (a: SignedRow, b: SignedRow) => (a.at !== b.at ? b.at - a.at : a.name < b.name ? 1 : a.name > b.name ? -1 : 0);
    /** The account's rows as they are kept, with the key of each. */
    const kept = (chain: string, account: string) => [...rows].filter(([, r]) => r.chain === chain && filedAs(r.row.account) === filedAs(account)).map(([at, r]) => ({ at, row: r.row }));
    const of = (chain: string, account: string) => kept(chain, account).map((r) => asked(r.row, account));
    const countOf = (chain: string, account: string) => accountOf(accounts.get(key(chain, filedAs(account))));
    return {
        put: async (chain, row) => {
            const account = filedAs(row.account);
            const k = key(chain, account, row.at, row.name);
            const there = rows.get(k)?.row;
            const next = merged(there, row);
            const count = countOf(chain, account);
            rows.set(k, { chain, row: next });
            tally(count, there, -1);
            tally(count, next, 1);
            if (entersLine(there, next)) {
                const line = key(chain, account, next.id.slice(0, 32));
                lines.set(line, lineWith(count, lines.get(line), next.at, 1));
            }
            accounts.set(key(chain, account), count);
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
        bill: async (chain, account, at, name, said) => {
            const k = key(chain, filedAs(account), at, name);
            const there = rows.get(k);
            if (there) rows.set(k, { chain, row: withBilling(there.row, said) });
        },
        space: async (chain, account) => {
            const sent = kept(chain, account).map((r) => r.row.at);
            return { ...spaceOf(countOf(chain, account)), oldest: sent.length ? Math.min(...sent) : 0 };
        },
        setKeep: async (chain, account, keep) => {
            checkKeep(keep);
            accounts.set(key(chain, filedAs(account)), { ...countOf(chain, account), keep: { keepDays: keep.keepDays, quota: keep.quota } });
        },
        settle: async (chain, account, keep, now, dry = false) => {
            checkKeep(keep, now);
            const count = countOf(chain, account);
            const before = count.bytes;
            const removes: SignedRemoves = { toPruned: 0, toRemembered: 0, bytes: 0 };
            // (Oldest first. A dry run works on this list and writes nothing.)
            let held = kept(chain, account).sort((a, b) => newest(b.row, a.row));
            const over = () => keep.quota > 0 && count.bytes > keep.quota;
            const remember = ({ at, row }: { at: string; row: SignedRow }) => {
                tally(count, row, -1);
                ++removes.toRemembered;
                held = held.filter((h) => h.at !== at);
                if (dry) return;
                rows.delete(at);
                if (row.id === "") return;
                const line = key(chain, filedAs(account), row.id.slice(0, 32));
                lines.set(line, lineWith(count, lines.get(line), row.at, -1));
            };
            if (keep.keepDays > 0) for (const old of held.filter((h) => h.row.at < now - keep.keepDays * DAY_MS)) remember(old);
            for (const large of held.filter((h) => largePart(h.row))) {
                if (!over()) break;
                const less = prunedOf(large.row);
                tally(count, large.row, -1);
                tally(count, less, 1);
                ++removes.toPruned;
                large.row = less;
                if (!dry) rows.set(large.at, { chain, row: less });
            }
            for (const old of [...held]) {
                if (!over()) break;
                remember(old);
            }
            removes.bytes = before - count.bytes;
            if (!dry) accounts.set(key(chain, filedAs(account)), count);
            return removes;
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

/** What Home says the window it runs in is: a browser tab, the installed app, or a node of the person's own (light or full). */
export type Level = "web" | "installed" | "light" | "full";
const LEVELS: ReadonlySet<unknown> = new Set(["web", "installed", "light", "full"]);
/**
 * WHAT HOME TOLD THIS WINDOW it runs in. In this window's memory and nowhere else: the level is a window's (the
 * installed app's window and a plain tab of the same browser share this origin's storage, and each is told its
 * own), so it is not written where another window would read it. A word that is none of the four: not told.
 */
let told: Level | undefined;
export const tellLevel = (word: unknown): void => void (told = LEVELS.has(word) ? (word as Level) : undefined);
/**
 * WHETHER EVERYTHING IS KEPT HERE (a transaction whole whatever its size; no limit of space until the person sets
 * one): the browser says it keeps this storage, OR Home said this window is more than a browser tab. Either is
 * enough, and "web" takes nothing back: a visit in a plain tab does not put the tab's quota on what the installed
 * app kept under a browser that keeps the storage.
 */
export const keptHere = (persisted: boolean | undefined, level: Level | undefined): boolean => persisted === true || (level !== undefined && level !== "web");
export const keepsEverything = async (): Promise<boolean> => keptHere(await browserKeeps(), told);
/**
 * WHAT IS SAID OF WHETHER THIS STORAGE IS KEPT, for whoever shows it: true where everything is kept here
 * (`keptHere`); false where the browser said it may clear this storage or Home said this window is a browser tab;
 * undefined where nobody said. NOT KNOWN IS NOT "NO": it is not shown as "may be cleared".
 */
export const keptSaid = async (): Promise<boolean | undefined> => {
    const persisted = await browserKeeps();
    return keptHere(persisted, told) ? true : persisted === false || told === "web" ? false : undefined;
};

export type FoldDeps = {
    chain(): Promise<string>;
    store: SignedStore;
    notes?: Storage;
    /** The time the settings are applied at (ms). Absent: now. */
    now?(): number;
    /** Whether a transaction is kept whole whatever its size (`rowOf`). Absent: `keepsEverything`. */
    everything?(): Promise<boolean>;
};

/**
 * EVERY NOTE BECOMES A ROW (or is written over its row, when its answer came after a first folding), and is then
 * removed: the notes in the store, of whatever page, and those this page could not write there. A note with no
 * answer is folded too (its row says "sent"); the page that waits for the answer writes the note again when it
 * comes, and it is folded again. Then the person's settings are applied to each account written to (`settle`).
 * Returns how many rows were written. Rejects if the rows cannot be written (the notes stay).
 */
export const foldNoted = async (deps: FoldDeps = { chain: pageChain, store: browserSigned() }): Promise<number> => {
    const held = new Map(heldNotes());
    const names = [...new Set([...notedNames(deps.notes), ...held.keys()])];
    if (names.length === 0) return fileBilled(deps, 0).then(() => 0);
    const chain = await deps.chain();
    const everything = await (deps.everything?.() ?? keepsEverything()).catch(() => false);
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
    for (const account of touched) await deps.store.settle(chain, account, (await deps.store.space(chain, account)).keep ?? defaultKeep(everything), deps.now?.() ?? Date.now());
    await fileBilled(deps, written);
    return written;
};

/**
 * THE BILLS THIS PAGE HOLDS ARE TIED TO THE ROWS (`billsFor`), after a fold: when it wrote a row (an answer may have
 * named the block a bill is of) or a bill came since the last one. Otherwise nothing is read: a fold before a
 * reading costs nothing more. A bill is held until its time is up (signed-log.ts `billedHeld`), so a second row of
 * its block, folded later, takes the first row's figures back. NEVER REJECTS: a bill that cannot be filed is not
 * filed, and the rows are as the fold left them.
 */
const fileBilled = async (deps: FoldDeps, written: number): Promise<void> => {
    try {
        const groups = billedHeld(deps.now?.() ?? Date.now());
        // (Asked whether or not a row was written: what came is then looked at now.)
        const came = billedSince();
        if (groups.length === 0 || (written === 0 && !came)) return;
        const chain = await deps.chain();
        for (const account of new Set(groups.map((group) => group.account))) {
            const rows = await deps.store.list(chain, account, { limit: BILLED_ROWS });
            for (const group of groups) {
                if (group.account !== account) continue;
                for (const { row, said } of billsFor(group, rows)) await deps.store.bill(chain, account, row.at, row.name, said);
            }
        }
    } catch {
        // (Said nowhere: the log is as it was, and the next fold that has reason to looks again.)
    }
};
