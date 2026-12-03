// WHERE THE SEALED RECORDS ARE READ FROM, behind one interface
// (gofractally/psibase#2376; PLAN-HOSTDB-HOST-SIDE stage 0).
//
// Today (bytemaster/head) the legacy key store's records are items of the
// supervisor origin's localStorage and the readers (token-reader.ts,
// session-reader.ts) read them there: `localRows`, the ONE source used on
// head. The team's PR #2134 moves them to the node (the `hostdb` service).
// When that reaches this line the readers read through `nodeRows` instead;
// until then `nodeRows` is used by tests only, against the fake node
// (hostdb-fake.ts). NOTHING on head imports `nodeRows`.
//
// THE THREE STATES OF A ROW. A reader may say "nobody" only for a row the
// source POSITIVELY holds nothing under:
//   held        the bytes under that name (sealed: nonce || ciphertext || tag)
//   absent      the source positively holds nothing under that name
//   unanswered  the source did not say (a row deferred by the answer's size
//               bound; a 404 of a plain `GET`, which is also what a node
//               that has never seen this device answers, and which CREATES
//               the device there). Never "absent", never a stale value.
// and a read as a whole either answered or did not (`ok: false`: a 401, any
// other status, a failure, an answer of another shape). The readers turn
// `unanswered` and `ok: false` into NO ANSWER; this file never decides who
// is signed in.
//
// WHAT THE NODE CLIENT DOES AND DOES NOT DO. One kind of read
// (`GET /kv/read?k=<hex>,<hex>...`: a simple request, no preflight, sent
// with the cookies, never cached) and one kind of write (`POST /kv/batch`).
// It never mints a device (`POST /kv/device` is the legacy path's, under
// its lock), never sets or reads a cookie itself (the device cookie is
// HttpOnly: the browser sends it), never issues a synchronous request, and
// never retries: a status is the caller's to see. An accepted request
// renews the device's 400 days at the node as a side effect (the node
// sends the device cookie again): a read is not free of effects there.

/** One row, as the source has it now. */
export type Row = { state: "held"; sealed: Uint8Array } | { state: "absent" } | { state: "unanswered"; why: string };

/**
 * `device`: what the source says of this device. `known`: the node held a
 * row for it before this read; `new`: the node has never seen it (and this
 * read did not make it known); `local`: the records are this browser's own.
 * `unknown`: the route cannot say (the plain `GET`s).
 */
export type RowsRead =
    | { ok: true; device: "known" | "new" | "local" | "unknown"; rows: Row[] }
    /** `status`: the node's, where it answered with one. A reason never holds a secret. */
    | { ok: false; why: string; status?: number };

/** What a reader may use of a store: read by name, nothing else. */
export interface RecordSource {
    /**
     * `local`: this browser's localStorage, the legacy path's on head. A
     * record's plaintext name begins with the chain id, and a device with no
     * client key has sealed nothing (a reader may say "nobody" there).
     * `node`: the `hostdb` service. No chain id in a name (a node is of one
     * chain), and a device with no client key cannot ask at all.
     */
    readonly kind: "local" | "node";
    /** The rows under `keys` (stored names: 64 lowercase hex), in the order asked, one for each. */
    read(keys: string[]): Promise<RowsRead>;
}

/**
 * One operation of a batch. `value`: bytes to store, `null` to remove,
 * absent to only check. `expected`: lowercase hex SHA-256 of the sealed
 * bytes that were read, `null` if the row was absent then; absent: not
 * conditional. (The team's `BatchOp`, `duration` always "persistent".)
 */
export type BatchOp = { key: string; value?: Uint8Array | null; expected?: string | null };
/** `conflict`: an `expected` did not match (409): nothing was written; read again. */
export type BatchResult = { ok: true } | { ok: false; conflict: boolean; why: string; status?: number };

/** A store the host's own records are written to: all of a batch or none of it. */
export interface RowStore extends RecordSource {
    batch(ops: BatchOp[]): Promise<BatchResult>;
}

// ---------------------------------------------------------------------
// The node's bounds (the team's main: packages/user/HostDb/service/src/policy.rs; the read
// route's are the agreed ones, gofractally/psibase#2376 "A read of several rows").

/** A stored name: an HMAC-SHA256, lowercase hex. */
export const KEY_FORM = /^[0-9a-f]{64}$/;
/** Most rows of one read. */
export const MOST_KEYS = 16;
/** A row's plaintext is at most this (the node bounds the sealed bytes: this + `SEAL_BYTES`). */
export const MOST_PLAIN_BYTES = 100 * 1024;
/** What sealing adds: a 12-byte nonce and a 16-byte tag. */
export const SEAL_BYTES = 28;

const bytesOf = (binary: string) => Uint8Array.from(binary, (c) => c.charCodeAt(0));
/** Standard base64, or undefined. */
export const fromBase64 = (text: unknown): Uint8Array | undefined => {
    if (typeof text !== "string" || !/^[A-Za-z0-9+/]*={0,2}$/.test(text) || text.length % 4 !== 0) return undefined;
    try {
        return bytesOf(atob(text));
    } catch {
        return undefined;
    }
};
export const toBase64 = (bytes: Uint8Array): string => {
    let binary = "";
    // In pieces: a row may be 100 KB, more than one call takes as arguments.
    for (let at = 0; at < bytes.length; at += 0x2000) binary += String.fromCharCode(...bytes.subarray(at, at + 0x2000));
    return btoa(binary);
};
export const toHex = (bytes: ArrayBuffer | Uint8Array) =>
    Array.from(bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes), (b) => b.toString(16).padStart(2, "0")).join("");

// ---------------------------------------------------------------------
// TODAY'S SOURCE

/**
 * The supervisor origin's localStorage, read exactly as the readers read it
 * before there was an interface: every item in ONE synchronous step, before
 * anything is awaited (the legacy writer changes its items in one turn of
 * its own, so what is read is one state of the store, not half of two). An
 * item is standard base64 of the sealed bytes (`dbSet`,
 * ../plugin/plugin-host.ts); one that is not base64 is handed on as bytes
 * that cannot open (too short to be a record), so that it is "does not
 * open" as it always was, never "absent".
 */
export const localRows = (local: { getItem(name: string): string | null }): RecordSource => ({
    kind: "local",
    read: (keys) => {
        const values = keys.map((key) => local.getItem(key));
        return Promise.resolve({
            ok: true,
            device: "local",
            rows: values.map((value): Row => (value === null ? { state: "absent" } : { state: "held", sealed: fromBase64(value) ?? new Uint8Array(0) })),
        });
    },
});

// ---------------------------------------------------------------------
// THE NODE (after #2134; not used on head)

/** As much of `fetch` as is used. The browser's own `fetch` is one. */
export type Fetch = (
    url: string,
    init: { method: "GET" | "POST"; credentials: "include"; cache: "no-store"; headers?: Record<string, string>; body?: string },
) => Promise<{ status: number; json(): Promise<unknown>; arrayBuffer(): Promise<ArrayBuffer> }>;

/**
 * How rows are read:
 *   `kv-read`    `GET /kv/read?k=<hex>,<hex>...` (the agreed route, to be built on this line when #2134
 *                arrives: PLAN-HOSTDB-HOST-SIDE B.1 with the reviewer's answer R3). One request for all
 *                rows; the answer says whether the device is known and marks each row present, absent
 *                or deferred; it never mints anything.
 *   `plain-get`  `GET /kv/persistent/<hex>` for each row, together (#2134 as it is). A 200 is the row. A
 *                404 is UNANSWERED, never absent: a node that has never seen this device answers 404
 *                too and creates the device as it does (the team's kv.rs, `persistent_value`), so a 404
 *                cannot say "this node knows this device and holds nothing".
 */
export type ReadRoute = "kv-read" | "plain-get";

const failed = (why: string, status?: number): RowsRead => (status === undefined ? { ok: false, why } : { ok: false, why, status });

/**
 * The `hostdb` service as a store. `url(path)` is the address of `path` at
 * the node's `hostdb` (`siblingUrl(null, "hostdb", path)` in the frame).
 * Only a DOCUMENT of the supervisor's origin is to use it (the node takes
 * no other origin, and the frame is who opens what comes back).
 */
export const nodeRows = (fetch: Fetch, url: (path: string) => string, route: ReadRoute = "kv-read"): RowStore => {
    const get = (path: string) => fetch(url(path), { method: "GET", credentials: "include", cache: "no-store" });

    const kvRead = async (keys: string[]): Promise<RowsRead> => {
        const answer = await get(`/kv/read?k=${keys.join(",")}`);
        if (answer.status !== 200) return failed(answer.status === 401 ? "the node does not know this device" : `the node answered ${answer.status}`, answer.status);
        // Read STRICTLY: an answer of another shape is no answer.
        const body = (await answer.json()) as { device?: unknown; rows?: unknown } | null;
        if (typeof body !== "object" || body === null) return failed("the node's answer is not the read's");
        if (body.device !== "known" && body.device !== "new") return failed("the node's answer does not say whether it knows the device");
        if (!Array.isArray(body.rows) || body.rows.length !== keys.length) return failed("the node's answer is not one row for each asked");
        const rows: Row[] = [];
        for (const [i, row] of (body.rows as { key?: unknown; value?: unknown; deferred?: unknown }[]).entries()) {
            if (typeof row !== "object" || row === null || row.key !== keys[i]) return failed("the node's answer is not the rows asked, in order");
            if (row.deferred === true && row.value === undefined) rows.push({ state: "unanswered", why: "deferred: the answer's size bound was reached" });
            else if (row.deferred !== undefined) return failed("the node's answer has a row of another form");
            else if (row.value === null) rows.push({ state: "absent" });
            else {
                const sealed = fromBase64(row.value);
                if (!sealed) return failed("the node's answer has a row that is not base64");
                rows.push({ state: "held", sealed });
            }
        }
        return { ok: true, device: body.device, rows };
    };

    const plainGet = async (keys: string[]): Promise<RowsRead> => {
        const answers = await Promise.all(keys.map((key) => get(`/kv/persistent/${key}`)));
        const rows: Row[] = [];
        for (const answer of answers) {
            if (answer.status === 200) rows.push({ state: "held", sealed: new Uint8Array(await answer.arrayBuffer()) });
            else if (answer.status === 404) rows.push({ state: "unanswered", why: "a 404 of this route does not say that the node knows this device" });
            else return failed(answer.status === 401 ? "the node does not know this device" : `the node answered ${answer.status}`, answer.status);
        }
        return { ok: true, device: "unknown", rows };
    };

    return {
        kind: "node",
        read: async (keys) => {
            // Nothing is asked that the node would refuse: a refusal must mean something.
            if (keys.length === 0) return { ok: true, device: "unknown", rows: [] };
            if (keys.length > MOST_KEYS) return failed(`more than ${MOST_KEYS} rows in one read`);
            if (keys.some((key) => !KEY_FORM.test(key)) || new Set(keys).size !== keys.length) return failed("not the names of distinct rows");
            try {
                return await (route === "kv-read" ? kvRead(keys) : plainGet(keys));
            } catch (e) {
                return failed(`the node could not be asked: ${(e as Error)?.message ?? e}`);
            }
        },
        batch: async (ops) => {
            const no = (why: string, status?: number): BatchResult => ({ ok: false, conflict: status === 409, why, ...(status === undefined ? {} : { status }) });
            if (ops.some((op) => !KEY_FORM.test(op.key))) return no("not the name of a row");
            if (ops.some((op) => op.value === undefined && op.expected === undefined)) return no("an operation that neither writes nor checks");
            if (ops.some((op) => op.value && op.value.length > MOST_PLAIN_BYTES + SEAL_BYTES)) return no("a row over the node's bound");
            const body = JSON.stringify({
                ops: ops.map((op) => ({
                    duration: "persistent",
                    key: op.key,
                    ...(op.value === undefined ? {} : { value: op.value === null ? null : toBase64(op.value) }),
                    ...(op.expected === undefined ? {} : { expected: op.expected }),
                })),
            });
            try {
                // (A JSON body: the browser asks leave first, one more round trip. Writes are rare and
                // off the load path; the body's type is the team's route's.)
                const answer = await fetch(url("/kv/batch"), {
                    method: "POST",
                    credentials: "include",
                    cache: "no-store",
                    headers: { "Content-Type": "application/json" },
                    body,
                });
                if (answer.status === 204) return { ok: true };
                if (answer.status === 409) return no("another host wrote first", 409);
                return no(answer.status === 401 ? "the node does not know this device" : `the node answered ${answer.status}`, answer.status);
            } catch (e) {
                return no(`the node could not be asked: ${(e as Error)?.message ?? e}`);
            }
        },
    };
};
