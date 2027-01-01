// STAND-INS FOR WHAT A DOCUMENT OF THE VAULT'S HOST FINDS IN A BROWSER, the one set of them for the vault's tests:
// DATABASES BY NAME, whose object stores keep a row under its own id or UNDER A KEY GIVEN BESIDE IT and are walked
// with a CURSOR (passkey/held.ts keeps what a passkey unlocked that way); and THE HOST'S COOKIE JAR, WHICH READS A
// COOKIE'S ATTRIBUTES AND HAS A CLOCK (a cookie ends at its Max-Age, a write with Max-Age=0 takes it out, and a
// `__Host-` cookie is written only with what that prefix demands).
//
// A DATABASE KEEPS ONE TRANSACTION'S STEPS TOGETHER, as the browser's does:
//   - the transactions over an object store run ONE AT A TIME, in the order they were made, from whichever document
//     of the place: what one writes is seen by no other before it has ended. (Stricter than a browser in one point:
//     two that only read do not overlap either.)
//   - each request answers through its `onsuccess`, in the order the requests were made; a request made inside an
//     `onsuccess` belongs to the same transaction, which ends (`oncomplete`) when none is left;
//   - a request can be made only as the transaction is made and inside one of its `onsuccess` calls: one made later
//     (after an `await`) is refused, as the browser refuses it. (Stricter than a browser in a second point: a request
//     made after an `await` of something that is settled already, right after the transaction was made, is taken by
//     a browser, which ends a transaction's turn only once the waiting steps of that moment have all run. Refused
//     here. Stricter is the safe side: what passes here passes there. The direction that matters is the one this has
//     right: after an `await` of anything that takes its own time (WebCrypto, the network) the browser refuses.)
//   - a request that fails (an `add` over a row that is there) ends the transaction with `onerror` and `onabort`, and
//     what it wrote before is taken back.
//
// A ROW IS COPIED ON ITS WAY IN AND ON ITS WAY OUT, as the browser copies it (the structured clone: bytes, a key the
// browser will not export, what is nested): what a caller changes in a row it was handed, or in one it handed in, is
// not kept unless it is written. A stand-in that handed out the very row it keeps would take a change made in place
// for a write, and a writer that never wrote would pass. (A test that looks at `rowsOf`, or keeps the rows itself,
// has the kept rows themselves: it can change them as somebody with the browser's own tools can.)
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
    /** Called with a row's key as the row is about to be read (`fakeIndexedDBOver`). */
    reads?: (key: string) => void;
}
/** The object stores of one database, by name. */
type Tables = Pick<Map<string, Table>, "get" | "set">;
/** WHAT ONE PLACE STORES: its databases by name, each its object stores by name. Two documents that are handed the same one share storage. */
export type Stored = Map<string, Map<string, Table>>;
export const newStorage = (): Stored => new Map();
/** The rows a place keeps in `store` of the database `name`: what a test looks at, and what somebody with the browser's own tools can change. Empty where there is no such store yet. */
export const rowsOf = (stored: Stored, name: string, store: string): Map<string, unknown> => stored.get(name)?.get(store)?.rows ?? new Map();

/** One object store's lane, by its rows: whether a transaction over it runs now, and those that wait for it, in the order they were made. */
const lanes = new WeakMap<Map<string, unknown>, { busy: boolean; waiting: (() => void)[] }>();

/**
 * WHERE A TEST HAS THE STORE FAIL: asked before a row is written (`"put"`) or taken out (`"delete"`), with the row's
 * key. What it gives, where it gives anything, is the error the transaction ends with, and the row is as it was.
 * (A cursor's own `delete` is not asked: no test has the sweep of a cursor fail.)
 */
export type Fails = (op: "put" | "delete", key: string) => unknown;

/** A row as the browser hands it over, in or out: a copy of it, whole (the structured clone). */
const copyOf = <T>(row: T): T => structuredClone(row);

/** A database that is open: `tables`, its object stores. A row is copied as it is handed in and as it is handed out. */
const openDatabase = (name: string, tables: Tables, fails?: Fails) => ({
    createObjectStore: (store: string, options?: { keyPath?: string }) => void tables.set(store, { keyPath: options?.keyPath, rows: new Map() }),
    close: () => undefined,
    transaction: (store: string) => {
        const table = tables.get(store);
        if (!table) throw new Error(`NotFoundError: no object store ${store} in ${name}`);
        const lane = lanes.get(table.rows) ?? { busy: false, waiting: [] };
        lanes.set(table.rows, lane);
        const tx: { oncomplete?: () => void; onerror?: () => void; onabort?: () => void; error?: unknown; objectStore: () => unknown } = { objectStore: () => api };
        /** The requests that were made and have not answered yet, in order. */
        const steps: (() => void)[] = [];
        /** The rows as they were when this transaction's turn came: what a failure puts back. */
        let before = new Map<string, unknown>();
        /** Whether a request can be made now: as the transaction is made, and inside an `onsuccess` of its own. */
        let active = true;
        const end = (failed?: unknown) => {
            if (failed !== undefined) {
                table.rows.clear();
                for (const [key, row] of before) table.rows.set(key, row);
                tx.error = failed;
                tx.onerror?.();
                tx.onabort?.();
            } else tx.oncomplete?.();
            lane.busy = false;
            lane.waiting.shift()?.();
        };
        const pump = () => {
            const step = steps.shift();
            if (!step) return end();
            try {
                step();
            } catch (failed) {
                return end(failed ?? new Error("the request failed"));
            }
            queueMicrotask(pump);
        };
        const turn = () => {
            lane.busy = true;
            before = new Map(table.rows);
            queueMicrotask(pump);
        };
        // (Its turn is asked for once the code that made it has made its first requests: a moment on.)
        queueMicrotask(() => {
            active = false;
            if (lane.busy) lane.waiting.push(turn);
            else turn();
        });
        /** A step of this transaction is asked for: only as the transaction is made, or inside one of its answers. */
        const ask = (step: () => void) => {
            if (!active) throw new Error("TransactionInactiveError: a request is made as its transaction is made or inside one of its answers, not later");
            steps.push(step);
        };
        /** A request answers: its `onsuccess` is called, and requests can be made inside it. */
        const answered = (req: { onsuccess?: () => void }) => {
            active = true;
            try {
                req.onsuccess?.();
            } finally {
                active = false;
            }
        };
        /** A request: `run` is what it does when its turn in the transaction comes; its `onsuccess` is then called with the result in place. */
        const request = <T>(run: () => T) => {
            const req: { result: T | undefined; onsuccess?: () => void } = { result: undefined };
            ask(() => {
                req.result = run();
                answered(req);
            });
            return req;
        };
        /** The key a row is kept under: its own (`keyPath`), or the one given beside it. As the browser: one and only one of the two. */
        const keyOf = (row: unknown, key: unknown): string => {
            if ((table.keyPath !== undefined) === (key !== undefined)) throw new Error("DataError: a row is kept under its own key or under one given beside it, not both and not neither");
            return String(table.keyPath !== undefined ? (row as Record<string, unknown>)[table.keyPath] : key);
        };
        /** Where the test has the store fail at this: the request fails, and the transaction with it. */
        const refused = (op: "put" | "delete", key: string) => {
            const failed = fails?.(op, key);
            if (failed !== undefined) throw failed;
        };
        const api = {
            get: (key: string) => request(() => (table.reads?.(key), copyOf(table.rows.get(key)))),
            // (The copy is made as the row is handed in, as the browser makes it: what the caller changes in it after is not kept.)
            put: (row: unknown, key?: unknown) => {
                const at = keyOf(row, key);
                const kept = copyOf(row);
                return request(() => (refused("put", at), table.rows.set(at, kept), at));
            },
            // (As the browser's: where a row of that key is there already, the request fails and the transaction with it.)
            add: (row: unknown, key?: unknown) => {
                const at = keyOf(row, key);
                const kept = copyOf(row);
                return request(() => {
                    if (table.rows.has(at)) throw new Error("ConstraintError: a row of that key is there already");
                    return table.rows.set(at, kept), at;
                });
            },
            delete: (key: string) => request(() => (refused("delete", key), void table.rows.delete(key))),
            getAllKeys: () => request(() => [...table.rows.keys()]),
            /** A cursor over the rows that are there when its turn comes: `onsuccess` for each in turn, then once with nothing; each `continue` is a request of the same transaction. */
            openCursor: () => {
                const req: { result: unknown; onsuccess?: () => void } = { result: undefined };
                let keys: string[] | undefined;
                /** The cursor's one request answers for the row at `from`, or after it: with the row, or with nothing where none is left. */
                const answer = (from: number) => () => {
                    keys ??= [...table.rows.keys()];
                    let i = from;
                    // (A row that went since the cursor was opened is passed over.)
                    while (i < keys.length && !table.rows.has(keys[i])) ++i;
                    const key = keys[i];
                    req.result = i < keys.length ? { key, value: copyOf(table.rows.get(key)), delete: () => void table.rows.delete(key), continue: () => ask(answer(i + 1)) } : null;
                    answered(req);
                };
                ask(answer(0));
                return req;
            },
        };
        return tx;
    },
});

/** `indexedDB.open` over `tables`: `made` says whether the database is opened for the first time (`onupgradeneeded` runs then, and only then). */
const opened = (name: string, tables: Tables, made: boolean, fails?: Fails) => {
    const db = openDatabase(name, tables, fails);
    const req: { result: typeof db; onupgradeneeded?: () => void; onsuccess?: () => void } = { result: db };
    queueMicrotask(() => {
        if (made) req.onupgradeneeded?.();
        req.onsuccess?.();
    });
    return req;
};

/** The browser's `indexedDB` over what a place stores, as far as the vault's code uses it. `fails`: where the test has the store fail. */
export const fakeIndexedDB = (stored: Stored, fails?: Fails) => ({
    open: (name: string) => {
        const made = !stored.has(name);
        const tables = stored.get(name) ?? new Map<string, Table>();
        stored.set(name, tables);
        return opened(name, tables, made, fails);
    },
});

/** The object store the vault keeps its records in (store.ts). */
const VAULTS = "vaults";
/** What a place whose test keeps the vault's rows itself stores beside them (`fakeIndexedDBOver`), by those rows. */
const beside = new WeakMap<Map<string, unknown>, Stored>();
/**
 * The browser's `indexedDB` FOR A TEST THAT KEEPS THE VAULT'S ROWS ITSELF: the object store `vaults` (store.ts: the
 * vaults and the records beside them, each under its own `id`) has `rows` for its rows, IN WHICHEVER DATABASE IT IS
 * MADE (the vault's database has another name in each place: place.ts). The test looks at `rows` and changes them as
 * somebody with the browser's own tools can. Every other object store (what a passkey unlocked: passkey/held.ts)
 * keeps rows of its own, which stay with `rows` from one document of the place to the next.
 * `reads`: called with a row's id as the row is about to be read, for a test that has something happen elsewhere
 * between two steps of one page; what it changes is what that read finds.
 */
export const fakeIndexedDBOver = (rows: Map<string, unknown>, reads?: (id: string) => void) => {
    const stored = beside.get(rows) ?? newStorage();
    beside.set(rows, stored);
    return {
        open: (name: string) => {
            const made = !stored.has(name);
            const own = stored.get(name) ?? new Map<string, Table>();
            stored.set(name, own);
            const tables: Tables = {
                // (The hook is this document's own: another document over the same rows has its own, or none.)
                get: (store) => (store === VAULTS && own.has(store) ? { ...own.get(store)!, reads } : own.get(store)),
                set: (store, table) => own.set(store, store === VAULTS ? { ...table, rows } : table),
            };
            return opened(name, tables, made);
        },
    };
};

/**
 * THE COOKIE JAR OF ONE HOST, with a clock of its own (the browser's, which no page's script moves). What a script
 * writes is read as the browser reads it: the name and the value, `Max-Age` (none: kept until the test ends; more than
 * zero: until then on the jar's clock; zero or less: the cookie is taken out), and for a name that begins `__Host-`
 * the two things that prefix demands (`Secure`, `Path=/`, and no `Domain`): a write without them changes nothing,
 * a removal among them.
 */
/** What a browser that refuses a cookie's write with an error says (the jar's `"throws"`). */
export const JAR_THREW = "SecurityError: the browser refused the cookie's write";
/**
 * THE DEVICE'S CLOCK FOR A TEST THAT HOLDS AN ACCOUNT'S EPOCH BY ITS NUMBER (`Date.now()`; it is not the jar's clock):
 * ten seconds into the first day of 2027, UTC. An epoch is begun at the clock where the account has none
 * (enter/epoch.ts), so a test that says which number that is sets the clock first:
 * `vi.spyOn(Date, "now").mockReturnValue(CLOCK_MS)`.
 */
export const CLOCK_MS = Date.UTC(2027, 0, 1, 0, 0, 10);
/**
 * WHAT AN ACCOUNT'S EPOCH IS BEGUN AT BY THAT CLOCK: its seconds since the first day of 2026, UTC (365 days and ten
 * seconds), an even number. WRITTEN OUT, not worked out from the vault's own figure for that day, so that a change
 * of that figure is seen. A raise where the account has none leaves one more (`RAISED_FIRST`), and a raise of
 * `FIRST_EPOCH` leaves that too.
 */
export const FIRST_EPOCH = 31_536_010;
export const RAISED_FIRST = FIRST_EPOCH + 1;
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
        /**
         * Called as a document the jar is shown to is about to read its cookies, for a test that has another
         * document write between two statements of one: what it changes is what that read finds. (The test's own
         * looks, `names` and `value`, do not call it.)
         */
        reads: undefined as (() => void) | undefined,
        /**
         * Called as a document the jar is shown to is about to write a cookie, for a test that has another document
         * write between a read of one and the write that follows it: what that other leaves is what this write
         * lands on. A removal is such a write, and so is one the browser then refuses or keeps nothing of. (The
         * test's own hands, `rewrite` and `remove`, do not call it.)
         */
        writes: undefined as (() => void) | undefined,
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
                if (blind) return "";
                jar.reads?.();
                return [...live()].map(([name, cookie]) => `${name}=${cookie.value}`).join("; ");
            },
            set cookie(text: string) {
                if (!blind) jar.writes?.();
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
