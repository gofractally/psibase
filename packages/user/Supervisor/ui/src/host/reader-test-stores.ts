// What the tests of the two readers of the legacy key store share
// (token-reader.test.ts, session-reader.test.ts): the supervisor origin's
// storage as far as a reader may see it, recording every use, and the legacy
// writer for records a test makes itself.
import { webcrypto } from "node:crypto";

import type { ReaderEnv } from "./token-reader";

export const subtle = webcrypto.subtle as unknown as SubtleCrypto;
export const text = new TextEncoder();
export const CHROME = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36";
export const SAFARI = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.4 Safari/605.1.15";

/** Everything that was done to the stores, by name. A test of "read-only" reads this. */
export type Trace = string[];

// The day token-reader.fixture.json was captured, while its token was live.
export const NOW = Date.parse("2026-12-02T12:00:00Z");
export const LATER = NOW / 1000 + 24 * 3600;

/** The supervisor origin's storage as far as the reader may see it, recording every use. */
export const stores = (options: {
    local: Record<string, string>;
    clientKey?: unknown;
    /** No database yet: the open is an upgrade from nothing. */
    noDatabase?: boolean;
    version?: number;
    store?: string;
    userAgent?: string;
    locks?: boolean;
    /** The document's cookie text (WebKit keeps the client key there); absent, there is no document. */
    cookie?: string;
    now?: number;
}) => {
    const trace: Trace = [];
    const local = new Proxy(
        { getItem: (name: string) => (trace.push("local.getItem"), options.local[name] ?? null) },
        {
            get: (target, property) => {
                if (property === "getItem") return target.getItem;
                trace.push(`local.${String(property)}`);
                return () => {
                    throw new Error(`the reader used localStorage.${String(property)}`);
                };
            },
        },
    );
    const idb = {
        open: (name: string, version?: number) => {
            trace.push(`idb.open ${name}${version === undefined ? "" : ` v${version}`}`);
            const request: any = { result: undefined, transaction: undefined };
            const db = {
                version: options.version ?? 1,
                objectStoreNames: { contains: (s: string) => s === (options.store ?? "device-storage") },
                createObjectStore: (s: string) => trace.push(`idb.createObjectStore ${s}`),
                close: () => trace.push("idb.close"),
                transaction: (store: string, mode: string) => {
                    trace.push(`idb.transaction ${store} ${mode}`);
                    const tx: any = {};
                    const get: any = { result: undefined };
                    tx.objectStore = () => ({
                        get: (key: string) => {
                            trace.push(`idb.get ${key}`);
                            get.result = options.clientKey;
                            queueMicrotask(() => tx.oncomplete?.());
                            return get;
                        },
                        put: () => trace.push("idb.put"),
                        delete: () => trace.push("idb.delete"),
                    });
                    return tx;
                },
            };
            queueMicrotask(() => {
                if (options.noDatabase) {
                    let aborted = false;
                    request.result = db;
                    request.transaction = { abort: () => ((aborted = true), trace.push("idb.abort-upgrade")) };
                    request.onupgradeneeded?.();
                    // An aborted upgrade ends in an error and no database; one that is not aborted makes it.
                    if (aborted) request.onerror?.({ preventDefault: () => undefined });
                    else {
                        trace.push("idb.database-made");
                        request.onsuccess?.();
                    }
                    return;
                }
                request.result = db;
                request.onsuccess?.();
            });
            return request;
        },
    };
    const locks =
        options.locks === false
            ? undefined
            : {
                  request: async (name: string, o: { mode: string }, run: () => Promise<unknown>) => {
                      trace.push(`lock ${name} ${o.mode}`);
                      return run();
                  },
              };
    const cookie = options.cookie;
    const env: ReaderEnv = {
        local,
        idb: idb as unknown as IDBFactory,
        locks,
        subtle,
        userAgent: options.userAgent ?? CHROME,
        now: () => options.now ?? NOW,
        ...(cookie === undefined ? {} : { cookie: () => (trace.push("cookie.read"), cookie) }),
    };
    return { env, trace };
};

// The legacy writer, as host:db seals a record (crypto.rs, encrypted.rs, aead.rs): for records this file makes itself.
export const writer = async (clientKeyText: string) => {
    const base = await subtle.importKey("raw", Buffer.from(clientKeyText, "base64url"), "HKDF", false, ["deriveKey"]);
    const derive = (info: string, algorithm: any, usage: KeyUsage) =>
        subtle.deriveKey({ name: "HKDF", hash: "SHA-256", salt: new Uint8Array(0), info: text.encode(info) }, base, algorithm, false, [usage]);
    const hmac = await derive("host:db hmac-sha256", { name: "HMAC", hash: "SHA-256", length: 256 }, "sign");
    const aes = await derive("host:db aes-256-gcm", { name: "AES-GCM", length: 256 }, "encrypt");
    const name = async (plain: string) => Buffer.from(await subtle.sign("HMAC", hmac, text.encode(plain))).toString("hex");
    const seal = async (plain: string, value: Uint8Array, as = plain) => {
        const stored = await name(plain);
        const nonce = webcrypto.getRandomValues(new Uint8Array(12));
        const sealed = new Uint8Array(await subtle.encrypt({ name: "AES-GCM", iv: nonce, additionalData: text.encode(await name(as)) }, aes, value as BufferSource));
        return [stored, Buffer.concat([nonce, sealed]).toString("base64")] as const;
    };
    return { name, seal };
};
