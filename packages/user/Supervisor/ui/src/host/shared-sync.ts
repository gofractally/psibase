import { boundedList, fixedBytes, optional, record, u8, u32 } from "../../../../../../external/psio/js/src/types";

import { isSharedTable, maxInlineValue, maxSharedValue } from "./device-policy";
import { createSharedStore, nameType, pageSize, Row, sharedRow, type Changes, type SharedRow, type SharedTableOptions } from "./shared-store";
import { BytesMap, equalBytes } from "./tables";

export type { SharedTableOptions };
export type SharedStatus = "syncing" | "synced" | "error";
export type SharedLink = { receive(data: Uint8Array): Promise<void>; close(): void };

const protocolVersion = 2;
const header = record("SharedHello", { version: u8, chain: nameType, user: nameType });
const summary = record("SharedSummary", { digest: optional(fixedBytes(32)) });
const page = record("SharedIndexPage", { previous: fixedBytes(32), app: nameType, table: nameType, rows: boundedList(Row, pageSize) });
const fragment = record("SharedFragment", { total: u32, offset: u32 }, { fixed: true });
export const SharedFrame = record("SharedFrame", {
    kind: u8, id: u32, app: nameType, table: nameType,
    rows: boundedList(Row, pageSize), want: boundedList(u8, pageSize), part: optional(fragment),
});
const OFFER = 1, DELTA = 2, ACK = 3, READY = 4;
const maxFrame = 48 * 1024;
type Incoming = { app: string; table: string; row: SharedRow; data: Uint8Array; next: number };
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
        const pending = new Map<string, { app: string; table: string; keys: BytesMap<true> }>();
        let incoming: Incoming | undefined;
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
            incoming = undefined;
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
            const value = rows.length === 1 ? rows[0].value : null;
            let bytes: Uint8Array;
            if (value && value.length > maxInlineValue) {
                const total = value.length;
                let offset = 0;
                const piece = () => SharedFrame.encodeChecked({
                    kind, id, app, table, want: [], part: { total, offset },
                    rows: [{ ...rows[0], value: value.subarray(offset, offset + maxInlineValue) }],
                });
                while (offset + maxInlineValue < total) {
                    await transmit(piece());
                    if (closed) return [];
                    offset += maxInlineValue;
                }
                bytes = piece();
            } else {
                bytes = SharedFrame.encodeChecked({ kind, id, app, table, rows, want: [], part: null });
            }
            const waiting = new Promise<number[]>((resolve) => { reply = resolve; });
            await transmit(bytes);
            const want = await waiting;
            if ((kind === DELTA && want.length) || want.some((i, j) => i >= rows.length || (j > 0 && i <= want[j - 1])))
                throw new Error("invalid sync acknowledgment");
            return want;
        };
        async function pushRows(app: string, table: string, keys: Uint8Array[]) {
            if (!keys.length || closed) return;
            let bytes = 0, batch: SharedRow[] = [];
            const readSize = isSharedTable(app, table) ? 4 : pageSize;
            for (let i = 0; i < keys.length && !closed; i += readSize) {
                const rows = await store.read(app, table, keys.slice(i, i + readSize));
                for (const row of rows) {
                    if (closed) return;
                    const size = row.key.length + (row.value?.length ?? 0) + 64;
                    const large = (row.value?.length ?? 0) > maxInlineValue;
                    if (batch.length && (large || bytes + size > maxFrame - 1024)) {
                        await request(DELTA, app, table, batch);
                        if (closed) return;
                        batch = [];
                        bytes = 0;
                    }
                    if (large) {
                        await request(DELTA, app, table, [row]);
                    } else {
                        batch.push(row);
                        bytes += size;
                    }
                }
            }
            if (batch.length && !closed) await request(DELTA, app, table, batch);
        }
        async function flush() {
            if (busy || closed || !ready) return;
            busy = true;
            update();
            while (pending.size && !closed) {
                const [name, { app, table, keys }] = pending.entries().next().value!;
                const next: Uint8Array[] = [];
                for (const key of keys.keys()) {
                    next.push(key);
                    if (next.length === pageSize) break;
                }
                for (const key of next) keys.delete(key);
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
                    await pushRows(app, table, want.map((i) => rows[i].key));
                }
            }
            names = [];
            if (closed) return;
            await transmit(SharedFrame.encodeChecked({ kind: READY, id: 0, app: "", table: "", rows: [], want: [], part: null }));
            if (closed) return;
            ready = true;
            await flush();
        }
        async function receive(data: Uint8Array) {
            if (closed) return;
            if (!hello) {
                const first = header.view(data);
                if (first.get("version") !== protocolVersion || first.get("chain") !== options.chain || first.get("user") !== options.user)
                    throw new Error("wrong sync identity");
                hello = true;
                await prepared;
                names = await store.names();
                digest = await summarize();
                if (!closed) void transmit(summary.encodeChecked({ digest })).catch(fail);
                return;
            }
            if (!compared) {
                const other = summary.view(data).get("digest");
                if (other === null && !summary.validate(data).ok) throw new Error("invalid sync summary");
                compared = true;
                void catchUp(!!digest && !!other && digest.every((b, i) => b === other[i])).catch(fail);
                return;
            }
            const frame = SharedFrame.view(data);
            const kind = frame.get("kind"), id = frame.get("id"), app = frame.get("app"), table = frame.get("table");
            const entries = frame.get("rows"), want = frame.get("want"), part = frame.get("part");
            // A view alone cannot distinguish pruned trailing optionals from noncanonical
            // absent fields. A fragment requires both optionals (part and row value)
            // and reads every field below, so it can skip a second pass over the payload.
            if (part === null && !SharedFrame.validate(data).ok) throw new Error("invalid sync frame");
            if (kind === ACK || kind === READY) {
                if (app || table || entries.length || part) throw new Error("invalid sync response");
                if (kind === ACK) {
                    if (!reply || id !== sent) throw new Error("unexpected sync response");
                    reply(Array.from(want));
                    reply = undefined;
                } else {
                    if (incoming || remoteReady || id || want.length) throw new Error("unexpected sync ready");
                    remoteReady = true;
                    update();
                }
                return;
            }
            if ((kind !== OFFER && kind !== DELTA) || (kind === OFFER && remoteReady) || id !== received + 1 || want.length)
                throw new Error("unexpected sync request");
            const rows = Array.from(entries, sharedRow);
            if (part) {
                const total = part.get("total"), offset = part.get("offset");
                const row = rows[0];
                if (kind !== DELTA || !isSharedTable(app, table) || rows.length !== 1 || !row.value ||
                    total <= maxInlineValue || total > maxSharedValue || offset >= total ||
                    row.value.length !== Math.min(total - offset, maxInlineValue))
                    throw new Error("invalid sync fragment");
                if (!incoming) {
                    if (offset !== 0) throw new Error("missing sync fragment");
                    incoming = { app, table, row, data: new Uint8Array(total), next: 0 };
                }
                const first = incoming.row;
                if (app !== incoming.app || table !== incoming.table || total !== incoming.data.length ||
                    offset !== incoming.next || !equalBytes(row.key, first.key) ||
                    row.stamp.clock !== first.stamp.clock || !equalBytes(row.stamp.writer, first.stamp.writer))
                    throw new Error("inconsistent sync fragment");
                incoming.data.set(row.value, offset);
                incoming.next += row.value.length;
            } else if (incoming) {
                throw new Error("incomplete sync row");
            }
            applying = true;
            update();
            if (closed) return;
            if (incoming) {
                if (incoming.next < incoming.data.length) return;
                rows[0] = { ...incoming.row, value: incoming.data };
                incoming = undefined;
            }
            ++received;
            const missing = await store.accept(app, table, rows, kind === OFFER, peer, () => !closed);
            if (closed) return;
            void transmit(SharedFrame.encodeChecked({ kind: ACK, id, app: "", table: "", rows: [], want: missing, part: null })).catch(fail);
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
                // WebRTC can recycle the transport buffer while an earlier frame is in flight.
                // Borrow all row bytes from this private snapshot until the commit finishes.
                const bytes = new Uint8Array(data);
                const result = inbound.then(() => receive(bytes));
                inbound = result.catch(fail);
                return result;
            },
            push({ app, table, keys }) {
                const name = app + "\0" + table;
                if (!pending.has(name)) pending.set(name, { app, table, keys: new BytesMap() });
                const queued = pending.get(name)!.keys;
                for (const key of keys) queued.set(key, true);
                void flush().catch(fail);
            },
        };
        peers.add(peer);
        const prepared = preparation ??= store.prepare().catch((error) => {
            preparation = undefined;
            throw error;
        });
        update();
        void prepared.then(() => transmit(header.encodeChecked({ version: protocolVersion, chain: options.chain, user: options.user }))).catch(fail);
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
