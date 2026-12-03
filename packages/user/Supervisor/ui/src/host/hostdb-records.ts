// THE HOST'S OWN RECORDS AS ROWS OF A `RowStore` (./hostdb-rows.ts): the
// standing permissions it saw given (vouches.ts) and the client plugins'
// persistent tables (tables.ts), in the form they take when their home is
// the node's `hostdb` (gofractally/psibase#2376; PLAN-HOSTDB-HOST-SIDE C).
//
// NOT USED ON THIS LINE. On bytemaster/head both stay in IndexedDB
// (deps.ts is unchanged); this file is run by tests only, against the fake
// node (hostdb-fake.ts), until the team's PR #2134 and the stage after it
// are here. Nothing is migrated from IndexedDB when that happens: a plugin
// finds an empty table and the user grants again.
//
// ONE FORMAT, THE LEGACY STORE'S (token-reader.ts states it): a row's name
// is the lowercase hex HMAC-SHA256 of a plaintext name, its value is
// nonce || AES-256-GCM ciphertext || tag with the hex name as associated
// data, both under keys derived from the device's client key. A row moved
// to another name does not open. The plaintext names (no chain id: a node
// is of one chain) are in a bucket of the `host` service that no legacy
// plugin can name (a plugin's bucket carries its OWN service):
//   non-trx:host:host-vouch:<user>:<service>:<app>    a marker and the time written
//   non-trx:host:host-table:<user>:<app>:<table>      the WHOLE table (`encodeTable`), at most 100 KB
//   non-trx:host:host-index                           every name above this device has written
//
// THE RULES (each has a test in hostdb-records.test.ts)
//   1. A RECORD THAT IS MISSING OR DOES NOT OPEN IS NEVER A GRANT. A vouch
//      is there only if its row is held, opens under its own name and is
//      the marker; not found, not opening, 401, a deferred row, a failure:
//      NOT standing. A table that could not be read FAILS the call: it is
//      never "empty" for a write (a plugin must not overwrite what it could
//      not read) nor for a read.
//   2. COMPARE-AND-SWAP IS THE ONLY EXCLUSION. A write sends, for every row
//      it read, the SHA-256 of the sealed bytes it read (`null` if absent),
//      in ONE batch that the node applies whole or not at all. 409: another
//      host wrote; everything is read again and decided again, at most
//      THREE rounds, then the call fails as busy. No lock is relied on.
//   3. ONE ROW PER TABLE, AT MOST 100 KB: `apply` REFUSES, before anything
//      is sent, a write that would make a table larger.
//   4. NO ROW WITHOUT ITS NAME IN THE INDEX: the first write of a row adds
//      its name to the index row IN THE SAME BATCH, so that signing out of
//      the browser can remove the host's rows (`clear`) without running any
//      plugin to learn its tables.
//   5. BOUNDED: at most 8 tables per (user, app) and 64 vouches per user; a
//      ninth table or a sixty-fifth vouch is refused.
//   6. No cache: every call reads what the store holds now. (Answering
//      `get` and `range` from one copy for the length of ONE plugin call is
//      the host's to add where a call is known; nothing here outlives a call.)
import { failure } from "./failure";
import { type BatchOp, MOST_KEYS, MOST_PLAIN_BYTES, type RowStore, toHex } from "./hostdb-rows";
import { type Connection, type Page, type TableStore, type Write, pageOf } from "./tables";
import { AES_INFO, HMAC_INFO, MODE_NON_TRANSACTIONAL, NONCE_BYTES, PLUGIN_SERVICE, TAG_BYTES } from "./token-reader";
import type { VouchStore } from "./vouches";

export const MOST_TABLES_PER_APP = 8;
export const MOST_VOUCHES_PER_USER = 64;
/** How often a write is decided again after another host wrote first. */
export const CAS_ROUNDS = 3;
/** Rows removed by one batch of `clear`. */
const CLEAR_BATCH = 64;

const HOST_PREFIX = `${MODE_NON_TRANSACTIONAL}:${PLUGIN_SERVICE}:`;
const INDEX = "host-index";
const vouchSuffix = (user: string, service: string, app: string) => `host-vouch:${user}:${service}:${app}`;
const tableSuffix = (user: string, app: string, table: string) => `host-table:${user}:${app}:${table}`;

// ---------------------------------------------------------------------
// Sealing

/** Names, opens and seals rows under the device's client key. Its keys cannot be taken out of it. */
export type Sealer = {
    nameOf(plain: string): Promise<string>;
    open(name: string, sealed: Uint8Array): Promise<Uint8Array | undefined>;
    seal(name: string, plain: Uint8Array): Promise<Uint8Array>;
    hash(sealed: Uint8Array): Promise<string>;
};

/**
 * The legacy format's two keys from the client key's 32 bytes, which are
 * zeroed here. (Where the frame gets those bytes is the stage that wires
 * this in: the same item `openStore` of token-reader.ts reads, under the
 * same lock. That reader's keys only open; these also seal.)
 */
export const sealerOf = async (clientKey: Uint8Array, subtle: SubtleCrypto, random: (bytes: Uint8Array) => Uint8Array): Promise<Sealer> => {
    if (clientKey.length !== 32) throw new Error("the client key is not 32 bytes");
    const text = new TextEncoder();
    let hmacKey: CryptoKey;
    let aesKey: CryptoKey;
    try {
        const base = await subtle.importKey("raw", clientKey as BufferSource, "HKDF", false, ["deriveKey"]);
        const derive = (info: string, algorithm: AesKeyGenParams | HmacKeyGenParams, usages: KeyUsage[]) =>
            subtle.deriveKey({ name: "HKDF", hash: "SHA-256", salt: new Uint8Array(0), info: text.encode(info) }, base, algorithm, false, usages);
        hmacKey = await derive(HMAC_INFO, { name: "HMAC", hash: "SHA-256", length: 256 }, ["sign"]);
        aesKey = await derive(AES_INFO, { name: "AES-GCM", length: 256 }, ["encrypt", "decrypt"]);
    } finally {
        clientKey.fill(0);
    }
    const gcm = (name: string, iv: Uint8Array) => ({ name: "AES-GCM", iv: iv as BufferSource, additionalData: text.encode(name), tagLength: TAG_BYTES * 8 });
    return {
        nameOf: async (plain) => toHex(await subtle.sign("HMAC", hmacKey, text.encode(plain))),
        open: async (name, sealed) => {
            if (sealed.length < NONCE_BYTES + TAG_BYTES) return undefined;
            try {
                return new Uint8Array(await subtle.decrypt(gcm(name, sealed.subarray(0, NONCE_BYTES)), aesKey, sealed.subarray(NONCE_BYTES) as BufferSource));
            } catch {
                return undefined;
            }
        },
        seal: async (name, plain) => {
            const nonce = random(new Uint8Array(NONCE_BYTES));
            const body = new Uint8Array(await subtle.encrypt(gcm(name, nonce), aesKey, plain as BufferSource));
            const sealed = new Uint8Array(NONCE_BYTES + body.length);
            sealed.set(nonce);
            sealed.set(body, NONCE_BYTES);
            return sealed;
        },
        hash: async (sealed) => toHex(await subtle.digest("SHA-256", sealed as BufferSource)),
    };
};

// ---------------------------------------------------------------------
// The three values, each stated once, each read STRICTLY (anything else is "does not read").

const VERSION = 1;
const text = new TextEncoder();
const utf8 = (bytes: Uint8Array): string | undefined => {
    try {
        return new TextDecoder("utf-8", { fatal: true }).decode(bytes);
    } catch {
        return undefined;
    }
};
const HEX_BYTES = /^(?:[0-9a-f]{2})*$/;
const unhex = (hex: string) => Uint8Array.from(hex.match(/../g) ?? [], (pair) => parseInt(pair, 16));

/** A vouch's value: the eight bytes "hvouch", 0, the version; then the time written, ms, as a little-endian f64. */
const VOUCH_MARK = Uint8Array.from([...text.encode("hvouch"), 0, VERSION]);
const encodeVouch = (at: number) => {
    const bytes = new Uint8Array(16);
    bytes.set(VOUCH_MARK);
    new DataView(bytes.buffer).setFloat64(8, at, true);
    return bytes;
};
const isVouch = (bytes: Uint8Array | undefined) => bytes?.length === 16 && VOUCH_MARK.every((b, i) => bytes[i] === b);

/**
 * A table's value: the version byte, then for each row, in the order of the
 * keys' bytes: u32 key length, the key, u32 row length, the row (lengths
 * little-endian). Keys strictly ascending. `rows` are [key hex, row hex].
 */
export const encodeTable = (rows: [string, string][]): Uint8Array => {
    const sorted = [...rows].sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0));
    if (sorted.flat().some((part) => !HEX_BYTES.test(part))) throw new Error(failure("refused", "a key or a row that is not bytes as hex"));
    const size = 1 + sorted.reduce((n, [k, v]) => n + 8 + k.length / 2 + v.length / 2, 0);
    const bytes = new Uint8Array(size);
    const view = new DataView(bytes.buffer);
    bytes[0] = VERSION;
    let at = 1;
    for (const part of sorted.flat()) {
        view.setUint32(at, part.length / 2, true);
        bytes.set(unhex(part), at + 4);
        at += 4 + part.length / 2;
    }
    return bytes;
};
export const decodeTable = (bytes: Uint8Array): [string, string][] | undefined => {
    if (bytes.length < 1 || bytes[0] !== VERSION) return undefined;
    const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    const rows: [string, string][] = [];
    let at = 1;
    const part = () => {
        if (at + 4 > bytes.length) return undefined;
        const length = view.getUint32(at, true);
        if (at + 4 + length > bytes.length) return undefined;
        at += 4 + length;
        return toHex(bytes.subarray(at - length, at));
    };
    while (at < bytes.length) {
        const key = part();
        const row = key === undefined ? undefined : part();
        if (key === undefined || row === undefined) return undefined;
        if (rows.length && !(rows[rows.length - 1][0] < key)) return undefined;
        rows.push([key, row]);
    }
    return rows;
};

/** The index's value: the version byte, then JSON: the list of name suffixes (what follows "non-trx:host:"), ascending, distinct. */
const encodeIndex = (names: Set<string>) => Uint8Array.from([VERSION, ...text.encode(JSON.stringify([...names].sort()))]);
const decodeIndex = (bytes: Uint8Array): Set<string> | undefined => {
    if (bytes.length < 1 || bytes[0] !== VERSION) return undefined;
    try {
        const list: unknown = JSON.parse(utf8(bytes.subarray(1)) ?? "");
        if (!Array.isArray(list) || list.some((name) => typeof name !== "string" || !/^host-(?:vouch|table):/.test(name))) return undefined;
        return new Set(list as string[]);
    } catch {
        return undefined;
    }
};

// ---------------------------------------------------------------------

/** What `clear` did. `ok: false`: the host's rows (or some) REMAIN on the node, and why. */
export type Cleared = { ok: true; removed: number } | { ok: false; why: string };

/** A row as one round read it. `plain`: undefined if the row is held and does not open. */
type Held = { key: string; sealed: Uint8Array | null; plain: Uint8Array | null | undefined };
/** What one round decides from what it read. `done`: nothing is to be written, this is the answer. */
type Decision<T> = { done: T } | { write: Map<string, Uint8Array | null>; answer: T };

export const hostRecords = (rows: RowStore, sealer: Sealer, now: () => number = Date.now) => {
    const keyOf = (suffix: string) => sealer.nameOf(HOST_PREFIX + suffix);

    /** The rows under `suffixes`, read in one read; throws if the store did not answer for every one. */
    const readAll = async (suffixes: string[]): Promise<Map<string, Held>> => {
        const keys: string[] = [];
        for (const suffix of suffixes) keys.push(await keyOf(suffix));
        const read = await rows.read(keys);
        if (!read.ok) throw new Error(failure("unavailable", `the device's records could not be read: ${read.why}`));
        const held = new Map<string, Held>();
        for (const [i, suffix] of suffixes.entries()) {
            const row = read.rows[i];
            if (row?.state === "held") held.set(suffix, { key: keys[i], sealed: row.sealed, plain: await sealer.open(keys[i], row.sealed) });
            else if (row?.state === "absent") held.set(suffix, { key: keys[i], sealed: null, plain: null });
            else throw new Error(failure("unavailable", `the device's records could not be read: ${row?.why ?? "no answer for a row"}`));
        }
        return held;
    };

    /**
     * Read `suffixes` and the index, decide, and write what was decided in
     * ONE batch that also checks every row read and keeps the index true;
     * again from the start when another host wrote first.
     */
    const change = async <T>(suffixes: string[], decide: (held: Map<string, Held>, index: Set<string>) => Decision<T>): Promise<T> => {
        if (suffixes.length + 1 > MOST_KEYS) throw new Error(failure("refused", "too many of the device's records in one change"));
        for (let round = 0; round < CAS_ROUNDS; ++round) {
            const held = await readAll([...suffixes, INDEX]);
            const indexRow = held.get(INDEX)!;
            // An index that does not open is not an empty index: a row written now could never be removed.
            const index = indexRow.plain === null ? new Set<string>() : indexRow.plain && decodeIndex(indexRow.plain);
            if (!index) throw new Error(failure("unavailable", "the device's list of the host's records does not read"));
            const decision = decide(held, index);
            if ("done" in decision) return decision.done;

            const next = new Set(index);
            for (const [suffix, value] of decision.write) {
                if (value === null) next.delete(suffix);
                else next.add(suffix);
            }
            const indexChanged = next.size !== index.size || [...next].some((name) => !index.has(name));
            const write = new Map(decision.write);
            if (indexChanged) {
                const encoded = next.size ? encodeIndex(next) : null;
                if (encoded && encoded.length > MOST_PLAIN_BYTES) throw new Error(failure("refused", "the device holds too many of the host's records"));
                write.set(INDEX, encoded);
            }
            const ops: BatchOp[] = [];
            for (const [suffix, row] of held) {
                const expected = row.sealed === null ? null : await sealer.hash(row.sealed);
                const value = write.get(suffix);
                if (value === undefined) ops.push({ key: row.key, expected });
                else ops.push({ key: row.key, value: value === null ? null : await sealer.seal(row.key, value), expected });
            }
            const result = await rows.batch(ops);
            if (result.ok) return decision.answer;
            // The node said no (or nothing): nothing was stored, and it is said as that.
            if (!result.conflict) throw new Error(failure("not-stored", `the device's records could not be written: ${result.why}`));
        }
        throw new Error(failure("busy", "the device's records are being changed elsewhere; nothing was stored"));
    };

    const vouches: VouchStore = {
        // (`chain` is not in a name: a node is of one chain, and its rows are that chain's.)
        has: async (_chain, user, service, app) => {
            try {
                const row = (await readAll([vouchSuffix(user, service, app)])).get(vouchSuffix(user, service, app))!;
                return isVouch(row.plain ?? undefined);
            } catch {
                // Could not be read: NOT standing. Never a grant.
                return false;
            }
        },
        put: (_chain, user, service, app) =>
            change<void>([vouchSuffix(user, service, app)], (held, index) => {
                const suffix = vouchSuffix(user, service, app);
                // Said again, nothing changes.
                if (isVouch(held.get(suffix)!.plain ?? undefined) && index.has(suffix)) return { done: undefined };
                const others = [...index].filter((name) => name.startsWith(`host-vouch:${user}:`) && name !== suffix).length;
                if (others >= MOST_VOUCHES_PER_USER) throw new Error(failure("refused", `more than ${MOST_VOUCHES_PER_USER} standing permissions on this device`));
                // (A row there that does not open is replaced: nothing is read out of it.)
                return { write: new Map([[suffix, encodeVouch(now())]]), answer: undefined };
            }),
        remove: (_chain, user, service, app) =>
            change<void>([vouchSuffix(user, service, app)], (held, index) => {
                const suffix = vouchSuffix(user, service, app);
                if (held.get(suffix)!.sealed === null && !index.has(suffix)) return { done: undefined };
                return { write: new Map([[suffix, null]]), answer: undefined };
            }),
    };

    /** A table's rows from what was read of it; throws if it is held and does not read. Absent: empty. */
    const tableOf = (row: Held): [string, string][] => {
        if (row.plain === null) return [];
        const decoded = row.plain && decodeTable(row.plain);
        if (!decoded) throw new Error(failure("unavailable", "a table on this device does not read"));
        return decoded;
    };

    const tables = (user: string): TableStore => {
        const read = async (app: string, table: string) => tableOf((await readAll([tableSuffix(user, app, table)])).get(tableSuffix(user, app, table))!);
        return {
            get: async (app, table, key) => (await read(app, table)).find(([k]) => k === key)?.[1] ?? null,
            range: async (app: string, table: string, page: Page): Promise<Connection> => pageOf(await read(app, table), page),
            apply: (app, writes: Write[]) => {
                const names = [...new Set(writes.map((w) => w.table))];
                return change<boolean>(
                    names.map((table) => tableSuffix(user, app, table)),
                    (held, index) => {
                        const next = new Map(names.map((table) => [table, new Map(tableOf(held.get(tableSuffix(user, app, table))!))]));
                        // The plugin's own checks, on what the store holds NOW.
                        for (const w of writes) if (w.check && (next.get(w.table)!.get(w.key) ?? null) !== (w.expect ?? null)) return { done: false };
                        for (const w of writes) {
                            if (w.value === null) next.get(w.table)!.delete(w.key);
                            else next.get(w.table)!.set(w.key, w.value);
                        }
                        const write = new Map<string, Uint8Array | null>();
                        const prefix = `host-table:${user}:${app}:`;
                        const kept = new Set([...index].filter((name) => name.startsWith(prefix)));
                        for (const [table, contents] of next) {
                            const suffix = tableSuffix(user, app, table);
                            // An empty table is no row.
                            const encoded = contents.size ? encodeTable([...contents]) : null;
                            if (encoded && encoded.length > MOST_PLAIN_BYTES)
                                throw new Error(failure("too-large", `the table ${table} would be over ${MOST_PLAIN_BYTES} bytes on this device; nothing was stored`));
                            if (encoded) kept.add(suffix);
                            else kept.delete(suffix);
                            if (encoded || held.get(suffix)!.sealed !== null || index.has(suffix)) write.set(suffix, encoded);
                        }
                        if (kept.size > MOST_TABLES_PER_APP) throw new Error(failure("refused", `more than ${MOST_TABLES_PER_APP} tables of one app on this device`));
                        if (write.size === 0) return { done: true };
                        return { write, answer: true };
                    },
                );
            },
        };
    };

    /**
     * Removes every row the index names, and the index (sign-out of the
     * browser). Never throws. The index goes LAST and by compare-and-swap:
     * if a host wrote a row meanwhile, the index it added to is read again
     * and that row goes too. `ok: false`: rows remain on the node (they stay
     * sealed, and lapse with the device); the caller SAYS so.
     */
    const clear = async (): Promise<Cleared> => {
        try {
            for (let round = 0; round < CAS_ROUNDS; ++round) {
                const indexRow = (await readAll([INDEX])).get(INDEX)!;
                if (indexRow.sealed === null) return { ok: true, removed: 0 };
                const index = indexRow.plain && decodeIndex(indexRow.plain);
                if (!index) return { ok: false, why: "the device's list of the host's records does not read" };
                const keys: string[] = [];
                for (const suffix of index) keys.push(await keyOf(suffix));
                // All but the last batch are plain removals; the last carries the index, checked.
                while (keys.length > CLEAR_BATCH - 1) {
                    const result = await rows.batch(keys.splice(0, CLEAR_BATCH - 1).map((key) => ({ key, value: null })));
                    if (!result.ok) return { ok: false, why: result.why };
                }
                const result = await rows.batch([
                    ...keys.map((key) => ({ key, value: null })),
                    { key: indexRow.key, value: null, expected: await sealer.hash(indexRow.sealed) },
                ]);
                if (result.ok) return { ok: true, removed: index.size };
                if (!result.conflict) return { ok: false, why: result.why };
            }
            return { ok: false, why: "the device's records are being changed elsewhere" };
        } catch (e) {
            return { ok: false, why: (e as Error)?.message ?? String(e) };
        }
    };

    return { vouches, tables, clear };
};

/**
 * "Sign out of this browser" with the host's rows on the node
 * (PLAN-HOSTDB-HOST-SIDE C.6): the node's rows first, then everything kept
 * in this browser (`clearLocal`: `clearHostState` of storage-keys.ts, which
 * imports nothing and is given, not imported, for the same reason). The
 * local state is cleared WHATEVER the node answered, and what is returned
 * says whether rows remain on the node.
 */
export const clearEverywhere = async (clearNode: () => Promise<Cleared>, clearLocal: () => Promise<void>): Promise<Cleared> => {
    let node: Cleared;
    try {
        node = await clearNode();
    } catch (e) {
        node = { ok: false, why: (e as Error)?.message ?? String(e) };
    }
    await clearLocal();
    return node;
};
