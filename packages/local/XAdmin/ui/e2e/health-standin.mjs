// A STAND-IN FOR A NODE'S HEALTH ROUTES (gofractally/psibase#2396).
//
// IT IS NOT THE NODE'S CODE AND PROVES NOTHING ABOUT THE NODE. It was written
// from the format's description (doc/node-files/health-ring.md, version 1) so
// that the admin UI's "Database health" page can be developed and tested
// without a node: by the unit tests (test/health-standin.test.mjs holds it to
// the format's own example files) and by the browser test (e2e/health.mjs).
//
// What it serves, on one port:
//
//   the admin UI's built files (dist/), for any other path
//   /common/common-lib.js                     the library the node serves beside every UI (common-lib's own build)
//   GET  /admin-login/state                   404: a node without the passkey routes, so the pages are shown
//   GET  /native/admin/health/stream          the WebSocket: backfill, segments, a notice, then a record a second
//   GET  /native/admin/health/range           a range, reduced as the format says
//   GET, PUT /native/admin/health/recorder    the setting: off removes the ring and its records, on makes a new and empty one
//   GET  /native/admin/health/info            the ring's capacity and the store's sizes (404, 503, a ring of a day or of a minute, and a record that is off, by scenario)
//   GET  /native/admin/status, /keys, /keys/devices   []
//   GET  /native/admin/perf                   a C++ node's own answer, its 64-bit figures as numbers or as strings
//
// ITS FIGURES ARE MADE UP, and it says so: every answer of its health routes
// carries the header `X-Psibase-Stand-In: 1`, which the page shows as a
// "Sample data" badge (no node sends it). The figures are made to look like a
// node's and to agree with each other (the segments of the map are the ones
// the record counts; what the record calls reclaimable is the sum of what the
// map's segments have freed), in one of two scenarios:
//
//   cpp    a C++ node on a developer's chain: a store of 704 MiB in 22
//          segments (9 read-only, 4 being written, 8 prepared, 1 free), each
//          read-only one with about 13 MiB freed, which is under the
//          compactor's line of 16 MiB, so that nothing is compactable; every
//          four minutes one crosses the line, is compactable for a second and
//          is then free. No wasm memory or code (the engine reports none).
//   rust   a Rust node: 256 MiB in 8 segments, none prepared; wasm code and
//          a little wasm memory.
//   day, nostore, old   the C++ node's figures from a node that keeps 24 hours of records, from one that had no
//          store open when it started (503 for its sizes), and from one without the route that says them (404).
//   stuck  the C++ node's figures with a reader that is stuck for 45 seconds
//          in every ten minutes: the oldest reader's lag climbs by one a
//          second to 45 and is then gone.
//   off    a node whose recorder was turned off: it holds no ring. Its
//          info says `"capacity":0,"enabled":false,"span":604800`, a range
//          has no record, the backfill is empty, and the stream sends a
//          record a second all the same, after the notice `recorder off`.
//   nospan a node whose span is 0: the same, with no `span` in its info,
//          and 409 for turning the recorder on.
//   minute a node that keeps 60 seconds of records.
//   large  a store of 100 GiB: 3,200 segments, which the map draws in groups.
//   huge   200,000 segments (6.1 TiB). The segments of these two do not
//          change, so they are sent once to each subscriber.
//
// One block a second, a slowest block of about 2 ms with one of 12 ms now and
// then, and the operations a node's engine performs, led by cursor lower
// bound. The scenario is `cpp` unless the page is asked for with
// `?scenario=rust` (before the `#`), or a test sets it.
// It has two hours of history when it starts and a hole of twenty seconds
// in every ten minutes, so that a gap can be seen.
//
//   node health-standin.mjs <port> [<dist directory>]
//
// then open http://x-admin.psibase.localhost:<port>/#/health
//      or http://x-admin.psibase.localhost:<port>/?scenario=rust#/health
import crypto from "node:crypto";
import fs from "node:fs";
import http from "node:http";
import path from "node:path";
import { fileURLToPath } from "node:url";

const HERE = path.dirname(fileURLToPath(import.meta.url));
const FIXTURES = path.join(HERE, "../test/fixtures/health");
const COMMON = path.join(HERE, "../../../../user/CommonApi/common/packages/common-lib/dist");
export const RECORD = 384;
const HEADER = 4096;

/** The record's layout, from the format's example file: this file has no copy of its own. */
export const layout = () => JSON.parse(fs.readFileSync(path.join(FIXTURES, "records.json"), "utf8")).layout;

const get = (bytes, at, size) => {
    const v = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    if (size === 1) return v.getUint8(at);
    if (size === 2) return v.getUint16(at, true);
    if (size === 4) return v.getUint32(at, true);
    return v.getBigUint64(at, true);
};
const put = (bytes, at, size, value) => {
    const v = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    if (size === 1) v.setUint8(at, Number(value));
    else if (size === 2) v.setUint16(at, Number(value), true);
    else if (size === 4) v.setUint32(at, Number(value), true);
    else v.setBigUint64(at, BigInt(value), true);
};

export const checkOf = (bytes) => {
    let sum = 0;
    for (let i = 0; i < RECORD; ++i) if (i !== 14 && i !== 15) sum += bytes[i];
    return sum % 65536;
};
const sealed = (bytes) => {
    put(bytes, 14, 2, checkOf(bytes));
    return bytes;
};

/** A ring file's capacity and a way to the record of a second, by the format's rule for a slot. */
export const ring = (file) => {
    const capacity = get(file, 16, 4);
    return {
        capacity,
        recordOf: (second) => {
            if (second < 0) return undefined;
            const at = HEADER + (second % capacity) * RECORD;
            const slot = file.subarray(at, at + RECORD);
            return Number(get(slot, 0, 8)) === second && get(slot, 14, 2) === checkOf(slot) ? slot : undefined;
        },
    };
};

/**
 * The answer to a range: `recordOf(second)` gives a record's 384 bytes or
 * nothing, `capacity` is the ring's. `seconds` may narrow the seconds that
 * are looked at (a stand-in with little history does not look at a week).
 */
export const range = ({ fields, recordOf, capacity, from, to, points, seconds }) => {
    if (to - from > capacity) from = to - capacity;
    const length = Math.max(1, Math.ceil((to - from) / points));
    const count = Math.ceil((to - from) / length);
    const out = new Uint8Array(16 + count * (8 + 3 * RECORD));
    put(out, 0, 8, from);
    put(out, 8, 4, length);
    put(out, 12, 4, count);
    for (let i = 0; i < count; ++i) {
        const start = from + i * length;
        const records = [];
        const first = seconds ? Math.max(start, seconds.from) : start;
        const last = seconds ? Math.min(start + length, seconds.to) : start + length;
        for (let t = first; t < last; ++t) {
            const record = recordOf(t);
            if (record) records.push(record);
        }
        const at = 16 + i * (8 + 3 * RECORD);
        put(out, at, 4, records.length);
        if (!records.length) continue;
        const min = out.subarray(at + 8, at + 8 + RECORD);
        const max = out.subarray(at + 8 + RECORD, at + 8 + 2 * RECORD);
        const mean = out.subarray(at + 8 + 2 * RECORD, at + 8 + 3 * RECORD);
        for (const f of fields) {
            const values = records.map((r) => BigInt(get(r, f.offset, f.size)));
            let low, high, mid;
            switch (f.reduce) {
                case "Time":
                    low = high = mid = BigInt(start);
                    break;
                case "FirstLast":
                    low = values[0];
                    high = mid = values[values.length - 1];
                    break;
                case "Flags":
                    low = values.reduce((a, b) => a & b);
                    high = mid = values.reduce((a, b) => a | b);
                    break;
                case "Last":
                    low = high = mid = values[values.length - 1];
                    break;
                case "Stat":
                    low = values.reduce((a, b) => (b < a ? b : a));
                    high = values.reduce((a, b) => (b > a ? b : a));
                    mid = values.reduce((a, b) => a + b) / BigInt(values.length);
                    break;
                default:
                    // Check (written last) and the reserved fields (zero).
                    continue;
            }
            put(min, f.offset, f.size, low);
            put(max, f.offset, f.size, high);
            put(mean, f.offset, f.size, mid);
        }
        sealed(min);
        sealed(max);
        sealed(mean);
    }
    return out;
};

/** Why a range is refused, in the node's words; nothing where it is not. */
export const refusal = (query) => {
    const seen = {};
    for (const [name, value] of new URLSearchParams(query)) {
        if (!["from", "to", "points"].includes(name)) return `Unknown parameter ${name}`;
        if (name in seen) return `${name} is given twice`;
        if (!/^\d+$/.test(value)) return `${name} must be a whole number`;
        seen[name] = Number(value);
    }
    if (!("from" in seen && "to" in seen && "points" in seen)) return "from, to and points are required";
    if (seen.from >= seen.to) return "from must be less than to";
    if (seen.points < 1 || seen.points > 2000) return "points must be 1 to 2000";
    return undefined;
};

export const frame = {
    record: (bytes) => Buffer.concat([Buffer.from([1]), bytes]),
    backfill: (records) => {
        const count = Buffer.alloc(5);
        count[0] = 2;
        count.writeUInt32LE(records.length, 1);
        return Buffer.concat([count, ...records]);
    },
    /** `segments`: `{ flags, freed, age }`. */
    segments: (unixSeconds, segments) => {
        const out = Buffer.alloc(9 + segments.length * 8);
        out[0] = 3;
        out.writeUInt32LE(unixSeconds, 1);
        out.writeUInt32LE(segments.length, 5);
        segments.forEach((s, i) => {
            out.writeUInt32LE((s.flags & 63) + Math.floor(s.freed / 64) * 64, 9 + i * 8);
            out.writeUInt32LE(s.age, 13 + i * 8);
        });
        return out;
    },
    notice: (text) => Buffer.concat([Buffer.from([4]), Buffer.from(text, "utf8")]),
};

// ------------------------------------------------------------ the "node"

const TYPES = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".svg": "image/svg+xml", ".wasm": "application/wasm", ".json": "application/json" };
const MIB = 1048576;
const SEGMENT_BYTES = 32 * MIB;
/** The store's rule for compaction, as the page has it (src/health/store-rules.ts): freed bytes from which a read-only segment is taken. */
const COMPACT_AT = 16 * MIB;
/** The header by which the page knows its figures are made up. */
export const MARKER = "X-Psibase-Stand-In";
/** The kinds of store operation the engine a node uses never performs. */
export const NEVER = [
    "op_cursor_key_info",
    "op_txn_lower_bound",
    "op_txn_upper_bound",
    "op_txn_insert",
    "op_txn_update",
    "op_txn_upsert_sorted",
    "op_txn_remove_range_any",
    "op_tree_upsert",
    "op_tree_remove",
    "op_tree_remove_range_any",
    "op_tree_remove_range_counted",
];
const FLAGS = { readOnly: 1, pinned: 2, active: 4, pending: 8, free: 16, queued: 32 };
/** Operations a second by kind, as a live node shows them; a kind not named is 0. */
const OPERATIONS = {
    cpp: { op_cursor_lower_bound: 160, op_cursor_upper_bound: 21, op_cursor_next: 58, op_cursor_prev: 9, op_cursor_value: 100, op_txn_upsert: 37, op_txn_remove: 3 },
    rust: { op_cursor_lower_bound: 150, op_cursor_upper_bound: 18, op_cursor_seek: 12, op_cursor_next: 52, op_cursor_prev: 7, op_cursor_value: 95, op_txn_upsert: 34, op_txn_remove: 3 },
};
// A C++ node's figures again, for three more nodes: one that keeps a day of records, one that had no store open when it started
// (it does not know its store's sizes), and one from before the route that says them.
OPERATIONS.day = OPERATIONS.cpp;
OPERATIONS.nostore = OPERATIONS.cpp;
OPERATIONS.old = OPERATIONS.cpp;
// And three more: a reader that is stuck now and then, a node whose record is off, and one that keeps a minute of records.
OPERATIONS.stuck = OPERATIONS.cpp;
OPERATIONS.off = OPERATIONS.cpp;
OPERATIONS.nospan = OPERATIONS.cpp;
OPERATIONS.minute = OPERATIONS.cpp;
// And one whose store has segments pinned in memory.
OPERATIONS.pinned = OPERATIONS.cpp;
OPERATIONS.large = Object.fromEntries(Object.entries(OPERATIONS.cpp).map(([kind, rate]) => [kind, rate * 20]));
OPERATIONS.huge = Object.fromEntries(Object.entries(OPERATIONS.cpp).map(([kind, rate]) => [kind, rate * 60]));
export const SCENARIOS = Object.keys(OPERATIONS);
/** Segments of the two large stores: 100 GiB, and 6.1 TiB. */
const LARGE = { large: 3200, huge: 200000 };
/** The `stuck` scenario's reader: stuck from second 60 of every 600 for this many seconds. */
const STALL = { at: 60, seconds: 45 };

/** A number from 0 up to 1 that is the same for the same second and purpose. */
const chance = (t, purpose) => {
    const x = Math.sin(t * 12.9898 + purpose * 78.233) * 43758.5453;
    return x - Math.floor(x);
};
/** `about`, a few percent more or less. */
const near = (about, t, purpose, spread = 0.15) => Math.round(about * (1 - spread + 2 * spread * chance(t, purpose)));

/** The body of `GET /native/admin/health/info`: these members in this order, no spaces; `span` last, and only where it is not the capacity. */
export const infoBody = ({ version = 1, recordSize = RECORD, capacity = 604800, segmentSize = SEGMENT_BYTES, compactThreshold = COMPACT_AT, compactThresholdPinned = 4 * MIB, enabled = true, span = capacity } = {}) =>
    JSON.stringify({ version, recordSize, capacity, segmentSize, compactThreshold, compactThresholdPinned, enabled, ...(span !== capacity ? { span } : {}) });

/** A record's 384 bytes from its fields by name; a field not given is 0. The check is written last. */
export const encode = (fields, values) => {
    const out = new Uint8Array(RECORD);
    for (const f of fields) if (f.reduce !== "Check" && values[f.name]) put(out, f.offset, f.size, values[f.name]);
    return sealed(out);
};

/**
 * `now`: the time in whole unix seconds (the test may give its own).
 * `history`: seconds of records it has when it starts.
 */
export const healthStandIn = ({ now = () => Math.floor(Date.now() / 1000), history = 7200, scenario = "cpp" } = {}) => {
    const fields = layout();
    const started = now() - history;
    const s = {
        scenario,
        routes: true,
        /** The recorder's setting. The record is on when this is and the span is not 0. */
        enabled: scenario !== "off",
        /** The second the ring was made in, where the recorder was turned on while this ran: it holds nothing older. */
        ringSince: undefined,
        /** Whether the "node" can write its settings: where not, its answer to a PUT says so. */
        persisted: true,
        paused: false,
        empty: false,
        noChain: false,
        /** `/native/admin/perf`: "numbers", "strings", "broken", or nothing for 404. */
        perf: "numbers",
        /** `/native/admin/health/info`: nothing, as the scenario has it; `false`, 404; an object, served with these members over the usual ones. */
        info: undefined,
        /** Nothing: a segment crosses the compactor's line every four minutes. `true`: one is over it now. `false`: none ever is. */
        cross: undefined,
        /** The second of the first record after the recorder was last turned on or off, for that record's flag. */
        resumed: undefined,
        clients: new Set(),
        /** The fields of the newest record sent on the stream, live or in a backfill. */
        last: undefined,
        segmentsSent: 0,
    };

    const hole = (t) => (t - started) % 600 >= 300 && (t - started) % 600 < 320;
    /** Whether the `stuck` scenario's reader is stuck in second `n` since the start. */
    const stalled = (n) => s.scenario === "stuck" && ((n % 600) + 600) % 600 >= STALL.at && ((n % 600) + 600) % 600 < STALL.at + STALL.seconds;
    /** Whether the record is on (the node holds a ring): the span is not 0 and the recorder is on. Off, the sampler runs and nothing is written. */
    const kept = () => span() !== 0 && s.enabled;
    /** The record the ring holds of second `t`: none where there is no ring, and none from before the ring was made. */
    const held = (t) => (kept() && (s.ringSince === undefined || t >= s.ringSince) ? recordOf(t) : undefined);

    /**
     * The store's segments at second `t`, in the file's order. In the C++
     * scenario read-only segment 5 crosses the compactor's line at second 200
     * of every 240, is compactable for that second, and is free for the 39
     * after it; then it is a read-only segment again, as the others are.
     */
    const segments = (t) => {
        const n = t - started;
        // (A test holds the crossing off, or makes it happen now.)
        const turn = s.cross === true ? 200 : s.cross === false ? 0 : ((n % 240) + 240) % 240;
        const freed = (i) => Math.floor((11 + ((i * 7) % 5) + chance(Math.floor(t / 30), i)) * MIB);
        const readOnly = (i) => ({ flags: FLAGS.readOnly, freed: freed(i), age: 90 + i * 140 + (n % 600) });
        const active = (i) => ({ flags: FLAGS.active, freed: Math.floor((9 + (i % 3) + chance(Math.floor(t / 10), 40 + i)) * MIB), age: 2 + (i % 4) });
        const prepared = { flags: FLAGS.queued, freed: 0, age: 0 };
        // A free segment keeps what the store last said of it: neither is to be drawn.
        const free = { flags: FLAGS.free, freed: SEGMENT_BYTES, age: 54 };
        if (LARGE[s.scenario]) return large(s.scenario).segments;
        if (s.scenario === "rust") return [readOnly(0), readOnly(1), readOnly(2), readOnly(3), readOnly(4), active(5), active(6), { ...free }];
        const out = [];
        for (let i = 0; i < 9; ++i) out.push(readOnly(i));
        // The `pinned` scenario: the C++ one with two of its read-only
        // segments pinned in memory (no node pins anything yet).
        if (s.scenario === "pinned") for (const i of [1, 6]) out[i].flags |= FLAGS.pinned;
        if (turn === 200) out[5] = { flags: FLAGS.readOnly, freed: 17 * MIB, age: out[5].age };
        else if (turn > 200) out[5] = { ...free, age: turn - 200 };
        for (let i = 9; i < 13; ++i) out.push(active(i));
        for (let i = 13; i < 21; ++i) out.push({ ...prepared });
        out.push({ ...free });
        return out;
    };

    /**
     * A large store's segments, made once: mostly read-only with 2 to 15 MiB
     * freed; one in 160 over the compactor's line; near the end a run being
     * written, a run prepared and the free ones; here and there a free or an
     * emptied one.
     */
    const made = {};
    const large = (name) => {
        if (made[name]) return made[name];
        const n = LARGE[name];
        const list = new Array(n);
        for (let i = 0; i < n; ++i) {
            const r = chance(i, 50);
            if (i >= n - Math.floor(n / 40)) list[i] = { flags: FLAGS.free, freed: SEGMENT_BYTES, age: 54 };
            else if (i >= n - Math.floor(n / 40) - 64) list[i] = { flags: FLAGS.queued, freed: 0, age: 0 };
            else if (i >= n - Math.floor(n / 40) - 72) list[i] = { flags: FLAGS.active, freed: Math.floor((6 + 6 * r) * MIB), age: 3 };
            else if (i % 97 === 13) list[i] = { flags: FLAGS.free, freed: 0, age: 0 };
            else if (i % 401 === 7) list[i] = { flags: FLAGS.readOnly | FLAGS.pending, freed: SEGMENT_BYTES, age: 12 };
            else if (i % 160 === 5) list[i] = { flags: FLAGS.readOnly, freed: Math.floor((17 + 12 * r) * MIB), age: 4000 + (i % 977) };
            else list[i] = { flags: FLAGS.readOnly, freed: Math.floor((2 + 13 * r) * MIB), age: 600 + (i % 5000) };
        }
        made[name] = { segments: list };
        return made[name];
    };
    /** The counts and sums of `segments(t)` that a record carries; a large store's are worked out once. */
    const tally = (t) => {
        const fixed = LARGE[s.scenario] ? large(s.scenario) : undefined;
        if (fixed?.tally) return fixed.tally;
        const all = segments(t);
        const count = (bit) => all.filter((x) => x.flags & bit).length;
        const out = {
            segments: all.length,
            free: count(FLAGS.free),
            active: count(FLAGS.active),
            readOnly: all.filter((x) => x.flags & FLAGS.readOnly && !(x.flags & FLAGS.pending)).length,
            pending: count(FLAGS.pending),
            queued: count(FLAGS.queued),
            // (A pinned read-only segment is taken from 4 MiB freed, as the store's rules have it.)
            compactable: all.filter((x) => (x.flags & ~FLAGS.pinned) === FLAGS.readOnly && x.freed >= (x.flags & FLAGS.pinned ? 4 * MIB : COMPACT_AT)).length,
            // Freed bytes of every segment that is not free, to the 64 below as the map has them.
            reclaimable: all.filter((x) => !(x.flags & FLAGS.free)).reduce((sum, x) => sum + Math.floor(x.freed / 64) * 64, 0),
        };
        if (fixed) fixed.tally = out;
        return out;
    };

    /** The fields of the record of second `t`, made to agree with `segments(t)`. */
    const valuesOf = (t) => {
        const n = t - started;
        const rust = s.scenario === "rust";
        const store = tally(t);
        const spike = chance(t, 1) > 0.975;
        const transactions = chance(t, 2) > 0.6 ? near(3, t, 3, 0.6) : 0;
        const values = {
            time: t,
            seq: n,
            flags: n === 0 ? 1 : s.resumed === t ? 128 : 0,
            head_block: 4000 + n,
            blocks_applied: 1,
            transactions_applied: transactions,
            head_block_time: t - 1,
            worst_block_us: spike ? near(12000, t, 4, 0.1) : near(2000, t, 4, 0.25),
            worst_block_number: 4000 + n,
            largest_block_bytes: 1400 + transactions * 520 + near(200, t, 5, 0.5),
            irreversible_block: 3998 + n,
            peers: 2,
            http_connections: 12,
            websockets: 3,
            requests: near(40, t, 6, 0.4),
            request_time_us: near(14000, t, 7, 0.4),
            // Measured for every record on a small store; they move a little.
            memory_database: (rust ? 388 : Math.min(520, store.segments * 24)) * MIB + near(64, Math.floor(t / 20), 8, 1) * 4096,
            memory_code: (rust ? 10 : 12) * MIB,
            memory_data: rust ? 524288 : 2 * MIB,
            memory_wasm_memory: rust ? near(2 * MIB, t, 9, 0.25) : 0,
            memory_wasm_code: rust ? 50 * MIB : 0,
            memory_unclassified: (rust ? 400 : 685) * MIB + near(256, Math.floor(t / 15), 10, 1) * 4096,
            cpu_user_us: spike ? near(310000, t, 11) : near(120000, t, 11),
            cpu_system_us: near(20000, t, 12),
            threads: rust ? 28 : 35,
            major_page_faults: chance(t, 13) > 0.97 ? 1 : 0,
            // A volume of 1 TiB, or of four times the store where that is more; 400 GiB of it are others'.
            volume_size: Math.max(1024, store.segments / 8) * 1024 * MIB,
            volume_free: Math.max(1024, store.segments / 8) * 1024 * MIB - 400 * 1024 * MIB - store.segments * SEGMENT_BYTES - n * 4096,
            read_bytes: chance(t, 14) > 0.9 ? 16384 : 0,
            written_bytes: near(600 * 1024, t, 15, 0.2),
            machine_memory_mib: 131072,
            machine_memory_free_mib: 61900 + near(100, Math.floor(t / 30), 16, 1),
            load_x100: 290 + near(40, Math.floor(t / 20), 17, 1),
            cpus: 18,
            store_size: store.segments * SEGMENT_BYTES,
            store_limit: Math.max(64 * 1024 * MIB, 2 * store.segments * SEGMENT_BYTES),
            limit_kind: 1,
            cannot_grow: 0,
            compactor: 1,
            prior_shutdown: 0,
            sessions: 7,
            recycled_queue: Math.min(1024, store.pending + (chance(t, 18) > 0.8 ? 1 : 0)),
            segments: store.segments,
            segments_free: store.free,
            segments_active: store.active,
            segments_read_only: store.readOnly,
            segments_pending: store.pending,
            segments_queued: store.queued,
            segments_pinned: segments(t).filter((x) => x.flags & FLAGS.pinned).length,
            segments_compactable: store.compactable,
            reclaimable: store.reclaimable,
            // A reader that is stuck holds back one position more each second, until it lets go.
            oldest_reader_lag: stalled(n) ? (((n % 600) + 600) % 600) - STALL.at + 1 : chance(t, 19) > 0.85 ? 1 + Math.floor(chance(t, 20) * 2) : 0,
            compactor_heartbeat_age_ms: near(40, t, 21, 0.9),
            store_written: near(500 * 1024, t, 22, 0.2),
            mlock_failures: 0,
            control_block_zones: 1,
            cache_difficulty: 4290772992,
            // The compactor copies in bursts, and less than the store syncs (its copies are synced too).
            store_compacted: chance(t, 23) > 0.6 ? near(200 * 1024, t, 24, 0.5) : 0,
        };
        for (const [kind, rate] of Object.entries(OPERATIONS[s.scenario])) values[kind] = near(rate, t, 30 + fields.findIndex((f) => f.name === kind));
        if (values.flags & (1 | 128)) {
            // The first record after a start, or after the recorder was off: nothing to take a difference from.
            for (const f of fields) if (f.name.startsWith("op_")) values[f.name] = 0;
            for (const name of ["blocks_applied", "transactions_applied", "worst_block_us", "worst_block_number", "largest_block_bytes", "requests", "request_time_us", "cpu_user_us", "cpu_system_us", "major_page_faults", "read_bytes", "written_bytes", "store_written", "store_compacted"])
                values[name] = 0;
        }
        if (s.noChain) {
            // A node with no chain: both nodes number their empty head 1, hold 1 as irreversible, and have no head time.
            Object.assign(values, { flags: values.flags | 4, head_block: 1, irreversible_block: 1, head_block_time: 0, blocks_applied: 0, transactions_applied: 0, worst_block_us: 0, worst_block_number: 0, largest_block_bytes: 0 });
        }
        return values;
    };
    /** The record of second `t`, or nothing: before it started, after now, and in the hole of every ten minutes. */
    const recordOf = (t) => (s.empty || t < started || t > now() || hole(t) ? undefined : encode(fields, valuesOf(t)));
    const fieldsOf = (record) => Object.fromEntries(fields.map((f) => [f.name, Number(get(record, f.offset, f.size))]));

    // --- the WebSocket, as much of it as a server that only writes needs
    const send = (socket, payload, opcode = 2) => {
        const n = payload.length;
        const head = n < 126 ? Buffer.from([0x80 | opcode, n]) : n < 65536 ? Buffer.from([0x80 | opcode, 126, n >> 8, n & 255]) : Buffer.alloc(10);
        if (n >= 65536) {
            head[0] = 0x80 | opcode;
            head[1] = 127;
            head.writeBigUInt64BE(BigInt(n), 2);
        }
        if (!socket.destroyed) socket.write(Buffer.concat([head, payload]));
    };
    const close = (socket, code, reason) => {
        const body = Buffer.alloc(2 + Buffer.byteLength(reason));
        body.writeUInt16BE(code, 0);
        body.write(reason, 2);
        send(socket, body, 8);
        socket.end();
        s.clients.delete(socket);
    };
    const upgrade = (request, socket) => {
        const url = new URL(request.url, "http://x");
        const origin = request.headers.origin;
        const own = origin !== undefined && origin !== "null" && new URL(origin).host === request.headers.host;
        if (!s.routes || url.pathname !== "/native/admin/health/stream" || !own || !request.headers["sec-websocket-key"]) {
            socket.end(`HTTP/1.1 ${s.routes && url.pathname === "/native/admin/health/stream" ? "400 Bad Request" : "404 Not Found"}\r\nContent-Length: 0\r\n\r\n`);
            return;
        }
        const accept = crypto.createHash("sha1").update(`${request.headers["sec-websocket-key"]}258EAFA5-E914-47DA-95CA-C5AB0DC85B11`).digest("base64");
        socket.write(`HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: ${accept}\r\n\r\n`);
        socket.on("error", () => s.clients.delete(socket));
        socket.on("close", () => s.clients.delete(socket));
        // What a client sends is ignored, but for its close.
        socket.on("data", (data) => {
            if ((data[0] & 15) === 8) {
                socket.end();
                s.clients.delete(socket);
            }
        });
        const t = now();
        const records = backfill(t);
        send(socket, frame.backfill(records));
        // The newest of them may be newer than the last record sent live (the timer has not yet come to this second).
        const newest = records.length ? fieldsOf(records[records.length - 1]) : undefined;
        if (newest && (!s.last || newest.time >= s.last.time)) s.last = newest;
        // The segments whether the record is on or off; then the notice to one who connects while it is off.
        send(socket, frame.segments(t, segments(t)));
        if (!kept()) send(socket, frame.notice("recorder off"));
        s.clients.add(socket);
    };
    const all = (payload) => s.clients.forEach((socket) => send(socket, payload));
    /** The records of a backfill at second `t`: those the ring holds of the 300 seconds up to it (none where no record is kept). */
    const backfill = (t) => {
        const records = [];
        if (!kept()) return records;
        for (let at = t - Math.min(300, span()) + 1; at <= t; ++at) {
            const record = held(at);
            if (record) records.push(Buffer.from(record));
        }
        return records;
    };

    /** One second's work: called by the timer of `listen`, or by a test. */
    const tick = () => {
        // (A record a second whether the record is on or off: off, it is written nowhere.)
        if (s.paused) return;
        const t = now();
        const record = recordOf(t);
        if (record) {
            s.last = fieldsOf(record);
            all(frame.record(Buffer.from(record)));
        }
        // Again when at least 10 seconds have passed and they have changed (flags or freed; ages alone do not count).
        if (t - s.segmentsSent >= 10 && s.clients.size) {
            const mark = LARGE[s.scenario] ? s.scenario : segments(t).map((x) => `${x.flags}.${Math.floor(x.freed / 64)}`).join();
            if (mark !== s.segmentsMark) {
                s.segmentsSent = t;
                s.segmentsMark = mark;
                all(frame.segments(t, segments(t)));
            }
        }
    };

    /** The node's span: a day in the `day` scenario, a minute in `minute`, 0 in `nospan`, seven days otherwise; a test's `setInfo({ capacity })` over all. */
    function span() {
        return s.info?.capacity ?? (s.scenario === "day" ? 86400 : s.scenario === "minute" ? 60 : s.scenario === "nospan" ? 0 : 604800);
    }
    /** The body of the info route: the ring's capacity (0 with no ring), whether the record is on, and the span where it is not the capacity; a test's other members over them. */
    const info = (members = {}) => infoBody({ ...members, capacity: kept() ? span() : 0, enabled: kept(), span: span() });
    /** A range's answer: from what the ring holds, clipped to the span (to seven days on a node whose span is 0). */
    const rangeOf = (from, to, points) => range({ fields, recordOf: held, capacity: span() || 604800, from, to, points, seconds: { from: started, to: now() + 1 } });
    /** The setting, as `GET /native/admin/health/recorder` gives it. */
    const recorder = () => JSON.stringify({ enabled: kept() });
    /** A `PUT` of the setting, by the format's table: the status and the body. */
    const putRecorder = (enabled) => {
        if (enabled && span() === 0) return { status: 409, body: "health-span is 0: this node keeps no health record" };
        const removed = !enabled && kept();
        api.setRecorder(enabled);
        return { status: 200, body: JSON.stringify({ enabled: kept(), ...(removed ? { removed: true } : {}), ...(s.persisted ? {} : { persisted: false }) }) };
    };

    const answer = (request, response, dist) => {
        const url = new URL(request.url, "http://x");
        const reply = (status, body, type = "text/plain") => {
            const health = url.pathname.startsWith("/native/admin/health/");
            response.writeHead(status, { "Content-Type": type, "Cache-Control": "no-store", ...(health ? { [MARKER]: "1" } : {}) });
            response.end(body);
        };
        // One host: the admin's. (A node answers each of its services on a host of its own.)
        if (!(request.headers.host ?? "").startsWith("x-admin.")) return reply(404, "Not found");
        if (url.pathname === "/admin-login/state") return reply(404, "Not found");
        // A node with no chain has no chain token to give.
        if (url.pathname === "/admin_login") return reply(503, "No chain");
        // What every admin page asks, whatever it shows: a node that is running, with no keys.
        // (The status is a running node's with this storage engine: the one flag it has says only that the engine gives no word on its own pressure.)
        if (url.pathname === "/native/admin/status") return reply(200, '["storage-pressure-unavailable"]', "application/json");
        if (["/native/admin/keys", "/native/admin/keys/devices"].includes(url.pathname)) return reply(200, "[]", "application/json");
        if (url.pathname === "/native/admin/perf") {
            // A C++ node's own answer (read from a running one, shortened), its 64-bit figures as numbers,
            // as strings of digits, or (for a page that has to say so) in a form no page reads.
            if (!s.perf) return reply(404, "Not found");
            const text = (v) => (s.perf === "strings" ? String(v) : v);
            const task = (id, group, user, system) => ({ id, group, user: text(user), system: text(system), pageFaults: text(0), read: text(0), written: text(0) });
            const answer = {
                timestamp: s.perf === "broken" ? "soon" : text(546446400457),
                memory: { database: text(638812160), databaseAttribution: "file-backed", code: text(16023552), data: text(9633792), wasmMemory: text(0), wasmCode: text(0), unclassified: text(551354368) },
                tasks: [task(44197028, "chain", 3449677, 826869), task(44197031, "", 11, 67), task(44197036, "", 3816848, 12518368)],
            };
            return reply(200, JSON.stringify(answer), "application/json");
        }
        if (url.pathname.startsWith("/native/admin/health/")) {
            if (!s.routes) return reply(404, "Not found");
            // The stream and a range are GET only.
            if (["/native/admin/health/range", "/native/admin/health/stream"].includes(url.pathname) && request.method !== "GET") return reply(405, "Method not allowed");
            // The stream without the WebSocket upgrade.
            if (url.pathname === "/native/admin/health/stream") return reply(400, "Bad request");
            if (url.pathname === "/native/admin/health/range") {
                const why = refusal(url.search.slice(1));
                if (why) return reply(400, why);
                const q = url.searchParams;
                const body = rangeOf(Number(q.get("from")), Number(q.get("to")), Number(q.get("points")));
                return reply(200, Buffer.from(body), "application/octet-stream");
            }
            if (url.pathname === "/native/admin/health/info") {
                // What the node says of its record and its store. `old`: a node from before this route (404).
                // `nostore`: one that had no store open when it started (503). `day`: a ring of 24 hours.
                const members = s.info === undefined ? (s.scenario === "old" ? null : {}) : s.info;
                if (!members) return reply(404, "Not found");
                if (request.method !== "GET") return reply(405, "Method not allowed");
                if (s.scenario === "nostore" && s.info === undefined) return reply(503, "The store's sizes are not known");
                return reply(200, info(members), "application/json");
            }
            if (url.pathname === "/native/admin/health/recorder") {
                if (request.method === "GET") return reply(200, recorder(), "application/json");
                if (request.method !== "PUT") return reply(405, "Method not allowed");
                if (!(request.headers["content-type"] ?? "").startsWith("application/json")) return reply(415, "Unsupported media type");
                let text = "";
                request.on("data", (chunk) => (text += chunk));
                request.on("end", () => {
                    let body;
                    try {
                        body = JSON.parse(text);
                    } catch {
                        body = undefined;
                    }
                    if (!body || typeof body !== "object" || Object.keys(body).join() !== "enabled" || typeof body.enabled !== "boolean")
                        return reply(400, "The body is {\"enabled\": true} or {\"enabled\": false}");
                    const put = putRecorder(body.enabled);
                    reply(put.status, put.body, put.status === 200 ? "application/json" : "text/plain");
                });
                return;
            }
            return reply(404, "Not found");
        }
        if (url.pathname.startsWith("/common/")) {
            const file = path.join(COMMON, path.basename(url.pathname));
            return fs.existsSync(file) ? reply(200, fs.readFileSync(file), TYPES[path.extname(file)] ?? "text/plain") : reply(404, "Not found");
        }
        if (url.pathname.startsWith("/native/") || url.pathname.startsWith("/admin")) return reply(404, "Not found");
        if (!dist) return reply(404, "Not found");
        // The files of the admin UI, and nothing for a path it does not have: a
        // request of the pages that this stand-in does not answer is refused,
        // not answered with the page.
        // The page asked for with a scenario: this stand-in plays it from now on.
        if (url.pathname === "/" && SCENARIOS.includes(url.searchParams.get("scenario"))) api.setScenario(url.searchParams.get("scenario"));
        const name = url.pathname === "/" ? "index.html" : path.normalize(url.pathname).replace(/^([/\\]|\.\.[/\\])+/, "");
        const file = path.join(dist, name);
        if (!file.startsWith(dist) || !fs.existsSync(file) || !fs.statSync(file).isFile()) return reply(404, "Not found");
        reply(200, fs.readFileSync(file), TYPES[path.extname(file)] ?? "application/octet-stream");
    };

    const api = {
        recordOf,
        fieldsOf,
        segments,
        valuesOf,
        /** The info route's body, a range's answer and a backfill's records, as the routes give them. */
        info: () => info(s.info ?? {}),
        range: rangeOf,
        backfill,
        /** The setting as the route gives it, and a `PUT` of it: `{ status, body }`. */
        recorder,
        put: putRecorder,
        /** Whether the "node" can write its settings; where not, its answers to a `PUT` end with `"persisted":false`. */
        setPersisted: (persisted) => {
            s.persisted = persisted;
        },
        scenario: () => s.scenario,
        /** One of `SCENARIOS`: what its figures look like from now on (its history changes with it). */
        setScenario: (name) => {
            if (!SCENARIOS.includes(name)) throw new Error(`no scenario ${name}`);
            s.scenario = name;
            // The recorder is on but in `off`, and the ring is the scenario's whole history.
            s.enabled = name !== "off";
            s.ringSince = undefined;
            s.resumed = undefined;
            s.segmentsMark = undefined;
            s.last = undefined;
        },
        /** The C++ scenario's crossing of the compactor's line: `true` now, `false` never, nothing as the clock has it. */
        setCross: (cross) => {
            s.cross = cross;
        },
        /** `/native/admin/health/info`: `false` for 404, an object of members to serve (`{}`: the usual ones), nothing for the scenario's own. */
        setInfo: (info) => {
            s.info = info === false ? null : info;
        },
        /** `GET /native/admin/perf`: its 64-bit figures as "numbers" or "strings", "broken" (not an answer a page reads), or nothing (404). */
        setPerf: (form) => {
            s.perf = form;
        },
        /** A node with no chain yet. */
        setNoChain: (none) => {
            s.noChain = none;
        },
        /** The fields of the newest record sent on the stream, live or in a backfill. */
        last: () => s.last,
        clients: () => s.clients.size,
        tick,
        /**
         * The recorder turned on or off, as the node does it: off removes the
         * ring and tells every subscriber; on makes a new and empty ring. The
         * records go on either way, and the next has the flag of an interruption.
         */
        setRecorder: (enabled) => {
            if (enabled === s.enabled) return;
            const was = kept();
            s.enabled = enabled;
            if (kept() === was) return;
            s.resumed = now() + 1;
            if (kept()) s.ringSince = now() + 1;
            else all(frame.notice("recorder off"));
        },
        /** No records are sent while paused (the "node" hangs); the connections stay. */
        pause: (paused) => {
            s.paused = paused;
        },
        /** A node whose ring holds nothing and that writes nothing (it has only just started). */
        setEmpty: (empty) => {
            s.empty = empty;
        },
        /** A node without the routes. */
        setRoutes: (present) => {
            s.routes = present;
        },
        notice: (text) => all(frame.notice(text)),
        /** Closes every subscriber, as the node closes one that does not keep up. */
        drop: (code = 1008, reason = "too slow") => [...s.clients].forEach((socket) => close(socket, code, reason)),
        /** Serves on `port` (0: any); `dist`: the admin UI's built files. Resolves with the port and a way to stop. */
        listen: (port, dist) =>
            new Promise((resolve) => {
                const server = http.createServer((request, response) => answer(request, response, dist));
                server.on("upgrade", upgrade);
                let timer;
                const beat = () => {
                    tick();
                    timer = setTimeout(beat, 1000 - (Date.now() % 1000));
                };
                server.listen(port, "127.0.0.1", () => {
                    timer = setTimeout(beat, 1000 - (Date.now() % 1000));
                    resolve({
                        port: server.address().port,
                        stop: () => {
                            clearTimeout(timer);
                            s.clients.forEach((socket) => socket.destroy());
                            return new Promise((done) => server.close(done));
                        },
                    });
                });
            }),
    };
    return api;
};

if (process.argv[1] === fileURLToPath(import.meta.url)) {
    const port = process.argv[2];
    if (!/^\d+$/.test(port ?? "")) {
        console.error("usage: node health-standin.mjs <port> [<dist directory>]   (there is no default port)");
        process.exit(2);
    }
    const dist = path.resolve(process.argv[3] ?? path.join(HERE, "../dist"));
    const served = await healthStandIn().listen(Number(port), dist);
    console.log(`A stand-in for a node's health routes, with the admin UI of ${dist}:`);
    console.log(`  http://x-admin.psibase.localhost:${served.port}/#/health                  a C++ node's figures`);
    console.log(`  http://x-admin.psibase.localhost:${served.port}/?scenario=rust#/health    a Rust node's`);
    console.log("The figures are made up; the page says \"Sample data\".");
}
