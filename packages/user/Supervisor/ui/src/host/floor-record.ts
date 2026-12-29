// THE SESSION'S FLOOR, KEPT ACROSS THE END OF A HOST.
//
// A receipt through the host is of APPLICATION: it names the block the
// transaction is IN while the node's head is still the block before. The
// host therefore keeps a floor (host.ts: `floor`, `pushed`), asks every read
// for that block (floor.ts) and sends no transaction while the node is
// below it. But the floor is in the
// host's memory, and a host ENDS with its last tab: the user's only tab
// reloaded right after "Saved" starts a NEW host, whose first read would be
// answered as of the block before the write (seen: the Profiles page showed
// an empty profile after saving one).
//
// So the frame that had the transaction signed writes down the receipt's
// block and the time, at the supervisor's origin, and a frame that greets a
// host soon after states it (remote.ts: the hello's `floor`); the host takes
// the higher of that and its own. The same covers a host that lives in the
// frame (no SharedWorker): every reload ends that one.
//
// WHAT IS WRITTEN: `{ floor, at }`, a block number and a time in
// milliseconds, under `HOST_FLOOR_PREFIX<chain id>:<user>`. NOT A
// CREDENTIAL and nothing of a page: no token, no key, no action, no
// amount; the account's name in the item's name is what the device's
// record of accounts already says there.
//
// AN OLD RECORD IS NEVER STATED. The node's head passes the receipt's block
// within about a block's time, so the record matters for a moment only;
// past `FLOOR_STATED_MS` it is absent. A stale number must never be taken:
// on a network whose head is below it (a development chain made again)
// a read would be asked for again for nothing, and the next transaction held
// until the bound (host.ts, `ASK_AGAIN`). (A read is never held long: a
// floor far above what the node answers is dropped, floor.ts.) What is
// read is checked (two whole numbers in range, a time not in the future);
// anything else is absent. `forgetHostSession()` removes the records.
//
// ON SAFARI (checked on Safari itself, 26.3.1: gofractally/psibase#2376) localStorage at this origin is
// per TOP-LEVEL origin: the record is seen by frames under pages of the SAME
// app (the reload it was made for) and not under another app's page, whose
// host may read one block below the write once. Nothing may depend on this
// record being one for all apps; a miss is a stale read, never a grant.
import { HOST_FLOOR_PREFIX } from "./storage-keys";

/** For how long after a receipt a new host is told its block. */
export const FLOOR_STATED_MS = 10_000;
/** A block number is a u32. */
const MAX_BLOCK = 0xffff_ffff;

type Store = Pick<Storage, "getItem" | "setItem">;

export const hostFloorKey = (chain: string, user: string) => `${HOST_FLOOR_PREFIX}${chain}:${user}`;

const whole = (n: unknown, max: number): n is number => typeof n === "number" && Number.isSafeInteger(n) && n > 0 && n <= max;

/** A block number a host may be told: a whole number in a block number's range; anything else is none. */
export const statedBlock = (n: unknown): number => (whole(n, MAX_BLOCK) ? n : 0);

/** The record's block, if the record is well formed and was written less than `FLOOR_STATED_MS` before `now`. */
const fresh = (text: string | null, now: number): number | undefined => {
    if (!text || text.length > 100) return undefined;
    let record: unknown;
    try {
        record = JSON.parse(text);
    } catch {
        return undefined;
    }
    if (!record || typeof record !== "object" || Array.isArray(record)) return undefined;
    const { floor, at } = record as { floor?: unknown; at?: unknown };
    if (!whole(floor, MAX_BLOCK) || !whole(at, Number.MAX_SAFE_INTEGER)) return undefined;
    const age = now - at;
    return age >= 0 && age < FLOOR_STATED_MS ? floor : undefined;
};

/**
 * Writes down the block of `user`'s transaction that was just applied (the
 * receipt's `block`, or where the node named none the block to read from,
 * `floor`: as host.ts takes them). It only rises while the record before it
 * is still young. A guest, a receipt that names no block and a store that
 * refuses are nothing: never throws.
 */
export const recordFloor = (
    store: Store | undefined,
    chain: string,
    user: string,
    receipt: { block?: unknown; floor?: unknown },
    now: number,
): void => {
    const block = statedBlock(receipt.block) || statedBlock(receipt.floor);
    if (!store || !user || !block) return;
    try {
        const name = hostFloorKey(chain, user);
        const before = fresh(store.getItem(name), now) ?? 0;
        // A block number and a time: no credential.
        store.setItem(name, JSON.stringify({ floor: Math.max(block, before), at: now }));
    } catch {
        /* storage refused: a host started in the next moment reads as it did before there was a record */
    }
};

/** The block a host that starts (or is joined) now is told for `user`: the record's, if it is young and well formed; otherwise none. */
export const freshFloor = (store: Store | undefined, chain: string, user: string, now: number): number | undefined => {
    if (!store || !user) return undefined;
    try {
        return fresh(store.getItem(hostFloorKey(chain, user)), now);
    } catch {
        return undefined;
    }
};
