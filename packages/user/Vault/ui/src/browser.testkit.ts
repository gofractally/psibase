// STAND-INS FOR WHAT A DOCUMENT OF THE VAULT'S HOST FINDS IN A BROWSER, for the tests that need more of it than
// fake-database.ts gives: DATABASES BY NAME, whose object stores keep a row under its own id or UNDER A KEY GIVEN
// BESIDE IT and are walked with a CURSOR (passkey/held.ts keeps what a passkey unlocked that way); and THE HOST'S
// COOKIE JAR, WHICH READS A COOKIE'S ATTRIBUTES AND HAS A CLOCK (a cookie ends at its Max-Age, a write with Max-Age=0
// takes it out, and a `__Host-` cookie is written only with what that prefix demands).
//
// A stand-in that nobody checked proves nothing: browser.testkit.test.ts holds each of these, with what was turned in
// this file to see it fail.
//
// For tests only: no page imports this file.
import { vi } from "vitest";

/** One object store: its rows by key; `keyPath`: the field of a row that is its key (none: the key is given beside the row). */
interface Table {
    keyPath?: string;
    rows: Map<string, unknown>;
}
/** WHAT ONE PLACE STORES: its databases by name, each its object stores by name. Two documents that are handed the same one share storage. */
export type Stored = Map<string, Map<string, Table>>;
export const newStorage = (): Stored => new Map();
/** The rows a place keeps in `store` of the database `name`: what a test looks at, and what somebody with the browser's own tools can change. Empty where there is no such store yet. */
export const rowsOf = (stored: Stored, name: string, store: string): Map<string, unknown> => stored.get(name)?.get(store)?.rows ?? new Map();

/** The browser's `indexedDB` over what a place stores, as far as the vault's code uses it. Rows are kept as they are handed in, not copied. */
export const fakeIndexedDB = (stored: Stored) => ({
    open: (name: string) => {
        // (A database that is opened for the first time is made: `onupgradeneeded` runs then, and only then.)
        const made = !stored.has(name);
        const tables = stored.get(name) ?? new Map<string, Table>();
        stored.set(name, tables);
        const db = {
            createObjectStore: (store: string, options?: { keyPath?: string }) => void tables.set(store, { keyPath: options?.keyPath, rows: new Map() }),
            close: () => undefined,
            transaction: (store: string) => {
                const table = tables.get(store);
                if (!table) throw new Error(`NotFoundError: no object store ${store} in ${name}`);
                const tx: { oncomplete?: () => void; onerror?: () => void; onabort?: () => void; error?: unknown; objectStore: () => unknown } = { objectStore: () => api };
                const done = <T>(result: T) => {
                    const req = { result };
                    queueMicrotask(() => tx.oncomplete?.());
                    return req;
                };
                /** The key a row is kept under: its own (`keyPath`), or the one given beside it. As the browser: one and only one of the two. */
                const keyOf = (row: unknown, key: unknown): string => {
                    if ((table.keyPath !== undefined) === (key !== undefined)) throw new Error("DataError: a row is kept under its own key or under one given beside it, not both and not neither");
                    return String(table.keyPath !== undefined ? (row as Record<string, unknown>)[table.keyPath] : key);
                };
                const api = {
                    get: (key: string) => done(table.rows.get(key)),
                    put: (row: unknown, key?: unknown) => {
                        const at = keyOf(row, key);
                        table.rows.set(at, row);
                        return done(at);
                    },
                    // (As the browser's: a row of that key is there already, and the transaction fails.)
                    add: (row: unknown, key?: unknown) => {
                        const at = keyOf(row, key);
                        if (!table.rows.has(at)) return table.rows.set(at, row), done(at);
                        queueMicrotask(() => tx.onerror?.());
                        return { result: undefined };
                    },
                    delete: (key: string) => (table.rows.delete(key), done(undefined)),
                    getAllKeys: () => done([...table.rows.keys()]),
                    /** A cursor over the rows that were there when it was opened: `onsuccess` for each in turn, then once with nothing; the transaction is done when its handler asks for no further row. */
                    openCursor: () => {
                        const req: { result: unknown; onsuccess?: () => void } = { result: undefined };
                        const keys = [...table.rows.keys()];
                        const step = (from: number) => {
                            let i = from;
                            // (A row that went since the cursor was opened is passed over.)
                            while (i < keys.length && !table.rows.has(keys[i])) ++i;
                            const key = keys[i];
                            let goesOn = false;
                            req.result =
                                i < keys.length
                                    ? {
                                          key,
                                          value: table.rows.get(key),
                                          delete: () => void table.rows.delete(key),
                                          continue: () => {
                                              goesOn = true;
                                              queueMicrotask(() => step(i + 1));
                                          },
                                      }
                                    : null;
                            req.onsuccess?.();
                            if (!goesOn) queueMicrotask(() => tx.oncomplete?.());
                        };
                        queueMicrotask(() => step(0));
                        return req;
                    },
                };
                return tx;
            },
        };
        const req: { result: typeof db; onupgradeneeded?: () => void; onsuccess?: () => void } = { result: db };
        queueMicrotask(() => {
            if (made) req.onupgradeneeded?.();
            req.onsuccess?.();
        });
        return req;
    },
});

/**
 * THE COOKIE JAR OF ONE HOST, with a clock of its own (the browser's, which no page's script moves). What a script
 * writes is read as the browser reads it: the name and the value, `Max-Age` (none: kept until the test ends; more than
 * zero: until then on the jar's clock; zero or less: the cookie is taken out), and for a name that begins `__Host-`
 * the two things that prefix demands (`Secure`, `Path=/`, and no `Domain`): a write without them changes nothing,
 * a removal among them.
 */
/** What a browser that refuses a cookie's write with an error says (the jar's `"throws"`). */
export const JAR_THREW = "SecurityError: the browser refused the cookie's write";
export const fakeJar = () => {
    let now = 0;
    const kept = new Map<string, { value: string; until?: number }>();
    const live = () => {
        for (const [name, cookie] of kept) if (cookie.until !== undefined && !(now < cookie.until)) kept.delete(name);
        return kept;
    };
    const jar = {
        /**
         * What this browser does with a script's writes. `"writes"`: it keeps none of them (a write changes nothing).
         * `"removals"`: it keeps what is written and does not take a cookie out when a script asks. `"throws"`: it
         * refuses every write WITH AN ERROR (the standard has a browser do so in a document of an opaque origin), and
         * goes on reading what is there.
         */
        refuses: "nothing" as "nothing" | "writes" | "removals" | "throws",
        /** The names of the cookies that live now. */
        names: (): string[] => [...live().keys()],
        /** The value of a cookie that lives now. */
        value: (name: string): string | undefined => live().get(name)?.value,
        /** SOMEBODY AT THE MACHINE WRITES A COOKIE with the browser's own tools: its value is this from now on; a cookie that was there keeps its time. */
        rewrite: (name: string, value: string) => void kept.set(name, { ...live().get(name), value }),
        /** The same hands take a cookie out. */
        remove: (name: string) => void kept.delete(name),
        /** The jar's clock moves on. */
        advance: (ms: number) => void (now += ms),
        /** `document`, as a document of the host finds it. `blind`: a document the browser does not show this jar: it reads no cookie, and what it writes is not kept. */
        document: (blind = false) => ({
            get cookie(): string {
                return blind ? "" : [...live()].map(([name, cookie]) => `${name}=${cookie.value}`).join("; ");
            },
            set cookie(text: string) {
                if (jar.refuses === "throws") throw new Error(JAR_THREW);
                if (blind || jar.refuses === "writes") return;
                const [pair, ...rest] = text.split(";");
                const eq = pair.indexOf("=");
                if (eq < 1) return;
                const name = pair.slice(0, eq).trim();
                const value = pair.slice(eq + 1).trim();
                const attributes = new Map(rest.map((part) => part.trim().split("=")).map(([key, said]) => [key.toLowerCase(), said ?? ""]));
                if (name.startsWith("__Host-") && !(attributes.has("secure") && attributes.get("path") === "/" && !attributes.has("domain"))) return;
                const age = attributes.get("max-age");
                if (age !== undefined && !(Number(age) > 0)) {
                    if (jar.refuses !== "removals") kept.delete(name);
                    return;
                }
                kept.set(name, { value, ...(age !== undefined ? { until: now + Number(age) * 1000 } : {}) });
            },
        }),
    };
    return jar;
};
export type Jar = ReturnType<typeof fakeJar>;

/** One document of the vault's host: what it stores, its window, and the `document` it finds. */
export interface Doc {
    stored: Stored;
    window: Record<string, unknown>;
    document: ReturnType<Jar["document"]>;
}

/** Everything that follows runs in `doc`: its window, its database and its `document` are the ones found. */
export const at = <D extends Doc>(doc: D): D => {
    vi.stubGlobal("indexedDB", fakeIndexedDB(doc.stored));
    vi.stubGlobal("window", doc.window);
    vi.stubGlobal("document", doc.document);
    return doc;
};

/**
 * A DOCUMENT OF THE VAULT'S HOST, its modules loaded anew (`load`: the modules the test uses, imported there): the
 * vault's own page (`"own"`), or a frame of it under another origin's page (`"frame"`). `stored`: what it stores; a
 * frame that is handed the storage of the vault's own page shares it (and finds that page's mark, once the page left
 * it: ./store.ts `markOwnPage`); one that is handed none is kept apart. `blind`: the browser does not show this
 * document the host's cookies.
 */
export const openDoc = async <M extends object>(jar: Jar, kind: "own" | "frame", load: () => Promise<M>, options: { stored?: Stored; blind?: boolean } = {}): Promise<Doc & M> => {
    const window: Record<string, unknown> = {};
    window.top = kind === "own" ? window : {};
    vi.resetModules();
    const doc = at({ stored: options.stored ?? newStorage(), window, document: jar.document(options.blind === true) });
    return Object.assign(doc, await load());
};
