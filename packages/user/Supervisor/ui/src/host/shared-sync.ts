import { toHex } from "../../../../../../external/psio/js/src/hex";
import { boundedList, fixedBytes, optional, record, u8, u32 } from "../../../../../../external/psio/js/src/types";

import { createSharedStore, nameType, pageSize, Row, type Changes, type SharedRow, type SharedTableOptions } from "./shared-store";

export type { SharedTableOptions };
export type SharedStatus = "syncing" | "synced" | "error";
export type SharedLink = { receive(data: Uint8Array): Promise<void>; close(): void };

const header = record("SharedHello", { version: u8, chain: nameType, user: nameType });
const summary = record("SharedSummary", { digest: optional(fixedBytes(32)) });
const page = record("SharedIndexPage", { previous: fixedBytes(32), app: nameType, table: nameType, rows: boundedList(Row, pageSize) });
const frame = record("SharedFrame", {
    kind: u8, id: u32, app: nameType, table: nameType,
    rows: boundedList(Row, pageSize), want: boundedList(u8, pageSize),
});
const OFFER = 1, DELTA = 2, ACK = 3, READY = 4;
const maxFrame = 48 * 1024;
type Peer = SharedLink & { push(change: Changes): void };

export function createSharedTables(options: SharedTableOptions) {
    const peers = new Set<Peer>();
    const store = createSharedStore(options, (change, source) => {
        for (const peer of peers) if (source !== peer) peer.push(change);
    });
    let stopped = false;
    let preparation: Promise<void> | undefined;

    function connect(send: (data: Uint8Array) => Promise<void> | void, onStatus?: (s: SharedStatus) => void): SharedLink {
        if (stopped) throw new Error("closed shared store");
        let closed = false, hello = false, ready = false, remoteReady = false;
        let digest: Uint8Array | null = null, compared = false;
        let names: { app: string; table: string }[] = [];
        let sent = 0, received = 0, busy = false, applying = false;
        const pending = new Map<string, { app: string; table: string; keys: Set<string> }>();
        let reply: ((want: number[]) => void) | undefined;
        let status: SharedStatus | undefined;
        const update = () => {
            const next = closed ? "error" : ready && remoteReady && !busy && !applying && !pending.size ? "synced" : "syncing";
            if (status !== next) onStatus?.(status = next);
        };
        function close() {
            if (closed) return;
            closed = true;
            peers.delete(peer);
            pending.clear();
            reply?.([]);
            reply = undefined;
        }
        const fail = () => {
            if (closed) return;
            close();
            update();
        };
        async function transmit(bytes: Uint8Array) {
            if (closed) return;
            if (bytes.length > maxFrame) throw new Error("oversized sync frame");
            await send(bytes);
        }
        const request = async (kind: number, app: string, table: string, rows: SharedRow[]) => {
            const id = ++sent;
            const bytes = frame.encodeChecked({ kind, id, app, table, rows, want: [] });
            const waiting = new Promise<number[]>((resolve) => { reply = resolve; });
            await transmit(bytes);
            const want = await waiting;
            if ((kind === DELTA && want.length) || want.some((i, j) => i >= rows.length || (j > 0 && i <= want[j - 1])))
                throw new Error("invalid sync acknowledgment");
            return want;
        };
        async function pushRows(app: string, table: string, keys: string[]) {
            if (!keys.length || closed) return;
            const rows = await store.read(app, table, keys);
            let bytes = 0, batch: SharedRow[] = [];
            for (const row of rows) {
                const size = row.key.length + (row.value?.length ?? 0) + 64;
                if (bytes + size > maxFrame - 1024) {
                    if (closed) return;
                    await request(DELTA, app, table, batch);
                    batch = [];
                    bytes = 0;
                }
                batch.push(row);
                bytes += size;
            }
            if (!closed) await request(DELTA, app, table, batch);
        }
        async function flush() {
            if (busy || closed || !ready) return;
            busy = true;
            update();
            while (pending.size && !closed) {
                const [name, { app, table, keys }] = pending.entries().next().value!;
                const next: string[] = [];
                for (const key of keys) {
                    next.push(key);
                    keys.delete(key);
                    if (next.length === pageSize) break;
                }
                if (!keys.size) pending.delete(name);
                await pushRows(app, table, next);
            }
            busy = false;
            if (!closed) update();
        }
        async function summarize(): Promise<Uint8Array | null> {
            if (!crypto.subtle) return null;
            let previous = new Uint8Array(32);
            for (const { app, table } of names) {
                for await (const rows of store.inventory(app, table)) {
                    if (closed) return null;
                    const bytes = page.encodeChecked({ previous, app, table, rows });
                    previous = new Uint8Array(await crypto.subtle.digest("SHA-256", new Uint8Array(bytes)));
                }
            }
            return previous;
        }
        async function catchUp(matched: boolean) {
            for (const { app, table } of matched ? [] : names) {
                for await (const rows of store.inventory(app, table)) {
                    if (closed) return;
                    const want = await request(OFFER, app, table, rows);
                    await pushRows(app, table, want.map((i) => toHex(rows[i].key).toUpperCase()));
                }
            }
            names = [];
            if (closed) return;
            await transmit(frame.encodeChecked({ kind: READY, id: 0, app: "", table: "", rows: [], want: [] }));
            if (closed) return;
            ready = true;
            await flush();
        }
        async function receive(data: Uint8Array) {
            if (closed) return;
            if (!hello) {
                if (!header.validate(data).ok) throw new Error("invalid sync hello");
                const first = header.decode(data);
                if (first.version !== 1 || first.chain !== options.chain || first.user !== options.user)
                    throw new Error("wrong sync identity");
                hello = true;
                await prepared;
                names = await store.names();
                digest = await summarize();
                if (!closed) void transmit(summary.encodeChecked({ digest })).catch(fail);
                return;
            }
            if (!compared) {
                if (!summary.validate(data).ok) throw new Error("invalid sync summary");
                const other = summary.decode(data).digest;
                compared = true;
                void catchUp(!!digest && !!other && digest.every((b, i) => b === other[i])).catch(fail);
                return;
            }
            if (!frame.validate(data).ok) throw new Error("invalid sync frame");
            const { kind, id, app, table, rows, want } = frame.decode(data);
            if (kind === ACK || kind === READY) {
                if (app || table || rows.length) throw new Error("invalid sync response");
                if (kind === ACK) {
                    if (!reply || id !== sent) throw new Error("unexpected sync response");
                    reply(want);
                    reply = undefined;
                } else {
                    if (remoteReady || id || want.length) throw new Error("unexpected sync ready");
                    remoteReady = true;
                    update();
                }
                return;
            }
            if ((kind !== OFFER && kind !== DELTA) || (kind === OFFER && remoteReady) || id !== ++received || want.length)
                throw new Error("unexpected sync request");
            applying = true;
            update();
            const missing = await store.accept(app, table, rows, kind === OFFER, peer, () => !closed);
            if (closed) return;
            void transmit(frame.encodeChecked({ kind: ACK, id, app: "", table: "", rows: [], want: missing })).catch(fail);
            applying = false;
            update();
        }
        let inbound = Promise.resolve();
        const peer: Peer = {
            close,
            receive(data) {
                if (closed) return Promise.resolve();
                if (!(data instanceof Uint8Array) || data.length > maxFrame) {
                    fail();
                    return Promise.reject(new Error("invalid sync frame size"));
                }
                const bytes = data.slice();
                const result = inbound.then(() => receive(bytes));
                inbound = result.catch(fail);
                return result;
            },
            push({ app, table, keys }) {
                const name = app + "\0" + table;
                if (!pending.has(name)) pending.set(name, { app, table, keys: new Set() });
                const queued = pending.get(name)!.keys;
                for (const key of keys) queued.add(key);
                void flush().catch(fail);
            },
        };
        peers.add(peer);
        const prepared = preparation ??= store.prepare().catch((error) => {
            preparation = undefined;
            throw error;
        });
        update();
        void prepared.then(() => transmit(header.encodeChecked({ version: 1, chain: options.chain, user: options.user }))).catch(fail);
        return peer;
    }
    return {
        tables: store.tables, connect,
        close() {
            stopped = true;
            for (const peer of peers) peer.close();
            store.close();
        },
    };
}
