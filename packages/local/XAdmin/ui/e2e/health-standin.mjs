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
//   GET, PUT /native/admin/health/recorder    the setting
//   GET  /native/admin/status, /keys, /keys/devices   []
//
// Its records are the example ring's (test/fixtures/health/ring-small.bin),
// each played for 45 seconds and then the next, with the time, the sequence
// number and the head block moved on, and with the eleven kinds of store
// operation that a node's engine never performs set to 0 (the example file
// counts all 25, to exercise every field). Every other figure on the page is
// one the example file holds.
// It has two hours of history when it starts and a hole of twenty seconds
// in every ten minutes, so that a gap can be seen.
//
//   node health-standin.mjs <port> [<dist directory>]
//
// then open http://x-admin.psibase.localhost:<port>/#/health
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
            out.writeUInt32LE(((s.flags & 63) | (Math.floor(s.freed / 64) << 6)) >>> 0, 9 + i * 8);
            out.writeUInt32LE(s.age, 13 + i * 8);
        });
        return out;
    },
    notice: (text) => Buffer.concat([Buffer.from([4]), Buffer.from(text, "utf8")]),
};

// ------------------------------------------------------------ the "node"

const TYPES = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".svg": "image/svg+xml", ".wasm": "application/wasm", ".json": "application/json" };
const SEGMENT_BYTES = 33554432;
/** Seconds one example record is played for before the next. */
export const HOLD = 45;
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

/**
 * `now`: the time in whole unix seconds (the test may give its own).
 * `history`: seconds of records it has when it starts.
 */
export const healthStandIn = ({ now = () => Math.floor(Date.now() / 1000), history = 7200 } = {}) => {
    const fields = layout();
    const by = Object.fromEntries(fields.map((f) => [f.name, f]));
    const example = ring(new Uint8Array(fs.readFileSync(path.join(FIXTURES, "ring-small.bin"))));
    // The example ring's ordinary records (no flags), in the order of their time.
    const templates = [];
    for (let t = 1800000000; t < 1800000016; ++t) {
        const record = example.recordOf(t);
        if (record && get(record, by.flags.offset, 2) === 0) templates.push(record);
    }
    const started = now() - history;
    const s = {
        routes: true,
        enabled: true,
        paused: false,
        empty: false,
        /** The second the recorder was last turned on in, for the flag of the record after. */
        resumed: undefined,
        clients: new Set(),
        /** The fields of the newest record sent on the stream, live or in a backfill. */
        last: undefined,
        segmentsSent: 0,
    };

    const hole = (t) => (t - started) % 600 >= 300 && (t - started) % 600 < 320;
    /** The record of second `t`: an example record, with its time, its number and the head block moved on. */
    const recordOf = (t) => {
        if (s.empty || t < started || t > now() || hole(t)) return undefined;
        const n = t - started;
        const out = new Uint8Array(templates[Math.floor(n / HOLD) % templates.length]);
        for (const kind of NEVER) put(out, by[kind].offset, 4, 0);
        put(out, by.time.offset, 8, t);
        put(out, by.seq.offset, 4, n);
        put(out, by.head_block.offset, 4, 4000 + n);
        put(out, by.head_block_time.offset, 4, t - 1);
        put(out, by.worst_block_number.offset, 4, 4000 + n);
        put(out, by.irreversible_block.offset, 4, 3998 + n);
        if (n === 0) put(out, by.flags.offset, 2, 1);
        if (s.resumed === t) put(out, by.flags.offset, 2, 128);
        return sealed(out);
    };
    const fieldsOf = (record) => Object.fromEntries(fields.map((f) => [f.name, Number(get(record, f.offset, f.size))]));

    /** Forty segments; one of them changes every ten seconds, so that they are sent again. */
    const segments = (t) =>
        Array.from({ length: 40 }, (_, i) => {
            if (i >= 34) return { flags: 16, freed: i === 36 ? SEGMENT_BYTES : 0, age: i === 36 ? 54 : 0 };
            if (i === 33) return { flags: 32, freed: 0, age: 0 };
            if (i === 31 || i === 32) return { flags: 4, freed: (i - 30) * 1048576, age: 3 };
            if (i === 30) return { flags: 9, freed: SEGMENT_BYTES, age: 12 };
            const turn = i === 7 ? Math.floor(t / 10) % 8 : 0;
            return { flags: i % 9 === 0 ? 3 : 1, freed: Math.floor((((i * 37) % 29) / 29) * SEGMENT_BYTES * 0.8) + turn * 1048576, age: 60 + i * 45 };
        });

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
        const records = [];
        for (let at = t - 299; at <= t; ++at) {
            const record = recordOf(at);
            if (record) records.push(Buffer.from(record));
        }
        send(socket, frame.backfill(records));
        // The newest of them may be newer than the last record sent live (the timer has not yet come to this second).
        const newest = records.length ? fieldsOf(records[records.length - 1]) : undefined;
        if (newest && (!s.last || newest.time > s.last.time)) s.last = newest;
        if (s.enabled) send(socket, frame.segments(t, segments(t)));
        if (!s.enabled) send(socket, frame.notice("recorder off"));
        s.clients.add(socket);
    };
    const all = (payload) => s.clients.forEach((socket) => send(socket, payload));

    /** One second's work: called by the timer of `listen`, or by a test. */
    const tick = () => {
        if (!s.enabled || s.paused) return;
        const t = now();
        const record = recordOf(t);
        if (record) {
            s.last = fieldsOf(record);
            all(frame.record(Buffer.from(record)));
        }
        if (t - s.segmentsSent >= 10) {
            s.segmentsSent = t;
            all(frame.segments(t, segments(t)));
        }
    };

    const answer = (request, response, dist) => {
        const url = new URL(request.url, "http://x");
        const reply = (status, body, type = "text/plain") => {
            response.writeHead(status, { "Content-Type": type, "Cache-Control": "no-store" });
            response.end(body);
        };
        // One host: the admin's. (A node answers each of its services on a host of its own.)
        if (!(request.headers.host ?? "").startsWith("x-admin.")) return reply(404, "Not found");
        if (url.pathname === "/admin-login/state") return reply(404, "Not found");
        // A node with no chain has no chain token to give.
        if (url.pathname === "/admin_login") return reply(503, "No chain");
        // What every admin page asks, whatever it shows: a node that is running, with no keys.
        if (["/native/admin/status", "/native/admin/keys", "/native/admin/keys/devices"].includes(url.pathname)) return reply(200, "[]", "application/json");
        if (url.pathname.startsWith("/native/admin/health/")) {
            if (!s.routes) return reply(404, "Not found");
            if (url.pathname === "/native/admin/health/range") {
                const why = refusal(url.search.slice(1));
                if (why) return reply(400, why);
                const q = url.searchParams;
                const body = range({
                    fields,
                    recordOf,
                    capacity: 604800,
                    from: Number(q.get("from")),
                    to: Number(q.get("to")),
                    points: Number(q.get("points")),
                    seconds: { from: started, to: now() + 1 },
                });
                return reply(200, Buffer.from(body), "application/octet-stream");
            }
            if (url.pathname === "/native/admin/health/recorder") {
                if (request.method === "GET") return reply(200, JSON.stringify({ enabled: s.enabled }), "application/json");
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
                    api.setRecorder(body.enabled);
                    reply(200, JSON.stringify({ enabled: s.enabled }), "application/json");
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
        const name = url.pathname === "/" ? "index.html" : path.normalize(url.pathname).replace(/^([/\\]|\.\.[/\\])+/, "");
        const file = path.join(dist, name);
        if (!file.startsWith(dist) || !fs.existsSync(file) || !fs.statSync(file).isFile()) return reply(404, "Not found");
        reply(200, fs.readFileSync(file), TYPES[path.extname(file)] ?? "application/octet-stream");
    };

    const api = {
        recordOf,
        fieldsOf,
        segments,
        templates: () => templates.map(fieldsOf),
        /** The fields of the newest record sent on the stream, live or in a backfill. */
        last: () => s.last,
        clients: () => s.clients.size,
        tick,
        /** As the node's setting: off sends the notice to every subscriber, on resumes at the next second. */
        setRecorder: (enabled) => {
            if (enabled === s.enabled) return;
            s.enabled = enabled;
            if (enabled) s.resumed = now() + 1;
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
    console.log(`  http://x-admin.psibase.localhost:${served.port}/#/health`);
}
