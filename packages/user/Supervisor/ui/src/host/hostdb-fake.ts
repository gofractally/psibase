// A FAKE of the node's `hostdb` service, for tests only (nothing a page
// loads imports this). It models the service as the team's PR #2134 has it
// (their main, packages/user/HostDb/service/src/: lib.rs, kv.rs, batch.rs,
// policy.rs, http/request.rs) PLUS the read route agreed for this line
// (gofractally/psibase#2376 "A read of several rows"; the reviewer's R3):
//
//   POST /kv/device            204. Mints the device when the request carries none; the ONLY route
//                              that does. Mints the session cookie when absent.
//   GET  /kv/persistent/<key>  200 raw bytes, or 404. Under a device the node has never seen: 404 AND
//                              the device's row is made (kv.rs `persistent_value` -> `touch_store`).
//   POST /kv/batch             JSON `{ops:[{duration,key,value?,expected?}]}`; 204; a mismatch of any
//                              `expected` is 409 and NOTHING is written; a bad body is 400; makes the
//                              device's row as `GET` does.
//   GET  /kv/read?k=<hex>,...  200 `{device:"known"|"new", rows:[{key,value:<base64>|null}|{key,deferred:true}]}`,
//                              `Cache-Control: no-store`. At most 16 keys (more, a duplicate, a key
//                              that is not 64 hex: 400). The values answered sum to at most 256 KB;
//                              rows past that are `deferred` (the first is always whole). It NEVER
//                              mints and never makes the device's row: a `new` device stays new.
//   every storage route        401 without a device cookie (and no Set-Cookie); 400 for a device cookie
//                              that is not 64 hex or is there twice; 403 for another `Origin`.
//
// Record names here have NO chain id and values are raw bytes: both are
// the callers' to get right, the node sees only 32-byte keys and sealed bytes.
//
// It is also a tiny browser: `browser()` gives a `fetch` that keeps a cookie
// jar, sends it when asked to (`credentials: "include"`), and records every
// request with whether the browser would have asked leave first (a
// preflight), so that a test can say "one simple request".
import { createHash, webcrypto } from "node:crypto";

import { type Fetch, KEY_FORM, MOST_KEYS, MOST_PLAIN_BYTES, SEAL_BYTES, fromBase64, toBase64, toHex } from "./hostdb-rows";

export const SUPERVISOR_ORIGIN = "https://supervisor.psibase.test";
export const HOSTDB_URL = "https://hostdb.psibase.test";
const DEVICE_COOKIE = "__Host-HOSTDB-DEVICE";
const SESSION_COOKIE = "__Host-HOSTDB-SESSION";
const MOST_VALUE_BYTES = MOST_PLAIN_BYTES + SEAL_BYTES;
/** The values of one read's answer sum to at most this. */
export const MOST_ANSWER_BYTES = 256 * 1024;

type Reply = { status: number; headers: Record<string, string>; setCookies: string[]; body?: Uint8Array | string };
export type Seen = { method: string; path: string; credentialed: boolean; preflighted: boolean; status: number | "failed"; headers: Record<string, string> };

// (Synchronous: the node applies a batch in one transaction, and so must this: nothing is awaited
// between a batch's checks and its writes.)
const sha256Hex = (bytes: Uint8Array) => createHash("sha256").update(bytes).digest("hex");

export const fakeHostDb = () => {
    /** A device the node has a row for, and its rows. A device absent here is one the node has never seen. */
    const devices = new Map<string, Map<string, Uint8Array>>();
    let nextSession = 1;
    /** What the next requests meet instead of the service: a status, or a failure of the request itself. */
    const faults: (number | "network")[] = [];
    const seen: Seen[] = [];

    const cookie = (header: string | undefined, name: string): { value?: string; malformed?: true } => {
        const found = (header ?? "")
            .split(";")
            .map((part) => part.trim())
            .filter((part) => part.startsWith(`${name}=`))
            .map((part) => part.slice(name.length + 1));
        if (found.length > 1) return { malformed: true };
        return found.length ? { value: found[0] } : {};
    };

    const serve = async (request: { method: string; path: string; origin: string; cookie?: string; body?: string }): Promise<Reply> => {
        const reply: Reply = { status: 404, headers: {}, setCookies: [] };
        const status = (code: number) => ((reply.status = code), reply);
        if (request.origin !== SUPERVISOR_ORIGIN) return status(403);
        reply.headers["Access-Control-Allow-Origin"] = request.origin;
        reply.headers["Access-Control-Allow-Credentials"] = "true";

        const deviceCookie = cookie(request.cookie, DEVICE_COOKIE);
        if (deviceCookie.malformed || (deviceCookie.value !== undefined && !KEY_FORM.test(deviceCookie.value))) return status(400);
        let device = deviceCookie.value;
        const sessionCookie = cookie(request.cookie, SESSION_COOKIE);
        const setDevice = (id: string) => reply.setCookies.push(`${DEVICE_COOKIE}=${id}`);
        const [path, query] = request.path.split("?");

        if (request.method === "POST" && path === "/kv/device") {
            if (sessionCookie.malformed) return status(400);
            device ??= toHex(webcrypto.getRandomValues(new Uint8Array(32)));
            setDevice(device);
            if (sessionCookie.value === undefined) reply.setCookies.push(`${SESSION_COOKIE}=${nextSession++}`);
            // (As the team's: the cookie is minted; the device's ROW is made by the first storage request.)
            return status(204);
        }
        const isRead = request.method === "GET" && path === "/kv/read";
        const persistent = request.method === "GET" && path.startsWith("/kv/persistent/") ? path.slice("/kv/persistent/".length) : undefined;
        const isBatch = request.method === "POST" && path === "/kv/batch";
        if (!isRead && persistent === undefined && !isBatch) return status(404);
        if (device === undefined) return status(401);
        // An accepted device is sent back: the cookie's lifetime starts again.
        setDevice(device);

        if (isRead) {
            reply.headers["Cache-Control"] = "no-store";
            const keys = new URLSearchParams(query ?? "").get("k")?.split(",") ?? [];
            if (keys.length === 0 || keys.length > MOST_KEYS || keys.some((k) => !KEY_FORM.test(k)) || new Set(keys).size !== keys.length) return status(400);
            // NEVER makes the device's row: a read does not make state.
            const store = devices.get(device);
            let answered = 0;
            let full = false;
            const rows = keys.map((key, i) => {
                const value = store?.get(key);
                if (value === undefined) return { key, value: null };
                if (full || (i > 0 && answered + value.length > MOST_ANSWER_BYTES)) return (full = true), { key, deferred: true };
                answered += value.length;
                return { key, value: toBase64(value) };
            });
            reply.body = JSON.stringify({ device: store ? "known" : "new", rows });
            return status(200);
        }

        if (persistent !== undefined) {
            if (!KEY_FORM.test(persistent)) return status(400);
            const value = devices.get(device)?.get(persistent);
            // The read touches the store: a device never seen is MADE here, by a GET.
            if (!devices.has(device)) devices.set(device, new Map());
            if (value === undefined) return status(404);
            reply.headers["Content-Type"] = "application/octet-stream";
            reply.body = value;
            return status(200);
        }

        // POST /kv/batch
        let ops: { duration?: unknown; key?: unknown; value?: unknown; expected?: unknown }[];
        try {
            const body = JSON.parse(request.body ?? "");
            if (typeof body !== "object" || body === null || Object.keys(body).join() !== "ops" || !Array.isArray(body.ops)) return status(400);
            ops = body.ops;
        } catch {
            return status(400);
        }
        const parsed: { key: string; write: Uint8Array | null | undefined; expected: string | null | undefined }[] = [];
        for (const op of ops) {
            if (typeof op !== "object" || op === null) return status(400);
            if (Object.keys(op).some((member) => !["duration", "key", "value", "expected"].includes(member))) return status(400);
            // (Session rows are not modelled: the host keeps none.)
            if (op.duration !== "persistent" || typeof op.key !== "string" || !KEY_FORM.test(op.key)) return status(400);
            let write: Uint8Array | null | undefined;
            if ("value" in op && op.value !== null) {
                write = fromBase64(op.value);
                if (!write || write.length > MOST_VALUE_BYTES) return status(400);
            } else if ("value" in op) write = null;
            let expected: string | null | undefined;
            if ("expected" in op) {
                if (op.expected !== null && (typeof op.expected !== "string" || !KEY_FORM.test(op.expected))) return status(400);
                expected = op.expected as string | null;
            }
            if (write === undefined && expected === undefined) return status(400);
            parsed.push({ key: op.key, write, expected });
        }
        const store = devices.get(device) ?? devices.set(device, new Map()).get(device)!;
        // All the checks, then all the writes: a mismatch writes nothing.
        for (const op of parsed) {
            if (op.expected === undefined) continue;
            const held = store.get(op.key);
            if (op.expected === null ? held !== undefined : held === undefined || sha256Hex(held) !== op.expected) return status(409);
        }
        for (const op of parsed) {
            if (op.write === null) store.delete(op.key);
            else if (op.write !== undefined) store.set(op.key, op.write);
        }
        return status(204);
    };

    /** A browser profile at the supervisor's origin: a cookie jar and a `fetch`. */
    const browser = (origin = SUPERVISOR_ORIGIN) => {
        const jar = new Map<string, string>();
        const fetch: Fetch = async (url, init) => {
            if (!url.startsWith(`${HOSTDB_URL}/`)) throw new Error(`a request to somewhere else: ${url}`);
            const path = url.slice(HOSTDB_URL.length);
            const credentialed = (init as { credentials?: string }).credentials === "include";
            // A request is "simple" (no leave asked first) only as a GET, or a POST with no header of its own.
            const preflighted = init.method !== "GET" && Object.keys(init.headers ?? {}).length > 0;
            const fault = faults.shift();
            if (fault === "network") {
                seen.push({ method: init.method, path, credentialed, preflighted, status: "failed", headers: {} });
                throw new TypeError("Failed to fetch");
            }
            const reply =
                fault !== undefined
                    ? { status: fault, headers: {}, setCookies: [], body: undefined }
                    : await serve({
                          method: init.method,
                          path,
                          origin,
                          cookie: credentialed && jar.size ? [...jar].map(([n, v]) => `${n}=${v}`).join("; ") : undefined,
                          body: init.body,
                      });
            seen.push({ method: init.method, path, credentialed, preflighted, status: reply.status, headers: reply.headers });
            if (credentialed)
                for (const set of reply.setCookies) {
                    const at = set.indexOf("=");
                    jar.set(set.slice(0, at), set.slice(at + 1));
                }
            const body = reply.body;
            return {
                status: reply.status,
                json: async () => JSON.parse(typeof body === "string" ? body : new TextDecoder().decode(body)),
                arrayBuffer: async () => new Uint8Array(typeof body === "string" ? new TextEncoder().encode(body) : (body ?? new Uint8Array())).buffer as ArrayBuffer,
            };
        };
        return {
            fetch,
            jar,
            /** The legacy path's device mint (`loadHostDbCookies` of the team's ui/hostdb.ts), as a request. */
            mint: () => fetch(`${HOSTDB_URL}/kv/device`, { method: "POST", credentials: "include", cache: "no-store" }),
            device: () => jar.get(DEVICE_COOKIE),
        };
    };

    return {
        browser,
        url: (path: string) => `${HOSTDB_URL}${path}`,
        /** The next requests, in order, meet these instead of the service. */
        fail: (...next: (number | "network")[]) => void faults.push(...next),
        seen,
        /** The node's own view, for a test's assertions. */
        knows: (device: string | undefined) => device !== undefined && devices.has(device),
        rowsOf: (device: string | undefined) => devices.get(device ?? "") ?? new Map<string, Uint8Array>(),
        /** Puts a row as another writer of the same device would (the device becomes known). */
        put: (device: string, key: string, value: Uint8Array | null) => {
            const store = devices.get(device) ?? devices.set(device, new Map()).get(device)!;
            if (value === null) store.delete(key);
            else store.set(key, new Uint8Array(value));
        },
        /** The node forgets a device (collected after its idle time; or this is another node). */
        forget: (device: string) => void devices.delete(device),
    };
};
export type FakeHostDb = ReturnType<typeof fakeHostDb>;
