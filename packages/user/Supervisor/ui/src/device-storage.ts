import { siblingUrl } from "@psibase/common-lib";

/**
 * The node's answer to a `keep`: whether a value stood under the name as the
 * request came, and the value the answer sets there: the one that stood, or
 * the request's.
 */
export type Kept = { stood: boolean; value: string };

/**
 * What a request of a storage throws where the node responded and the
 * response is not the one the request is made for. `status` is the
 * response's. A request that got no response throws what it failed with.
 */
export class ResponseFailure extends Error {
    readonly status: number;

    constructor(message: string, status: number) {
        super(message);
        this.status = status;
    }
}

/** Persistent string storage on this device, private to the supervisor origin. */
export interface DeviceStorage {
    get(name: string): Promise<string | undefined>;
    set(name: string, value: string): Promise<void>;
    delete(name: string): Promise<void>;
    /**
     * Sets `value` under `name` only where no value stands there: a value
     * that stands is set again as it is, and is the answer's value. Only a
     * storage whose node can say what stands has it.
     */
    keep?(name: string, value: string): Promise<Kept>;
}

/** The node's answer to a `keep` in a response's text, or nothing. */
function keptOf(text: string): Kept | undefined {
    let answer: unknown;
    try {
        answer = JSON.parse(text);
    } catch {
        return undefined;
    }
    if (typeof answer !== "object" || answer === null) {
        return undefined;
    }
    const { stood, value } = answer as Record<string, unknown>;
    return typeof stood === "boolean" && typeof value === "string"
        ? { stood, value }
        : undefined;
}

const HOST_COOKIE_MAX_AGE = 400 * 24 * 60 * 60;

// The database, its version (1, below) and the store are mirrored by the read-only
// reader host/token-reader.ts: change both or neither.
const IDB_NAME = "supervisor";
const IDB_STORE = "device-storage";

// Blink also sends AppleWebKit. Exclude Chrome/, Chromium/, and desktop Edg/.
// iOS tokens (CriOS/, EdgiOS/, FxiOS/) stay included.
function isWebKit(userAgent: string): boolean {
    return (
        userAgent.includes("AppleWebKit") &&
        !["Chrome/", "Chromium/", "Edg/"].some((token) =>
            userAgent.includes(token),
        )
    );
}

/**
 * WebKit partitions local storage and IndexedDB per top-level origin and
 * deletes script-written storage, including `document.cookie` cookies, after
 * 7 days without interaction. Server-set cookies are exempt, and every
 * `set` restarts the cookie's max-age.
 *
 * A `set` is done when the node has answered it. Which value stands is the
 * node's to say (`keep`): the node goes by the cookie the request carries.
 * The document's cookie text is the browser's to show, and a cookie that was
 * just set may not show in it yet. `get` reads that text, and takes a value
 * only where its name stands exactly once in it, as the reader
 * host/token-reader.ts takes it.
 */
class HostCookieStorage implements DeviceStorage {
    async get(name: string): Promise<string | undefined> {
        const shown = this.shown(name);
        return shown.length === 1 ? shown[0] : undefined;
    }

    async set(name: string, value: string): Promise<void> {
        await this.post(name, { value, maxAge: HOST_COOKIE_MAX_AGE });
    }

    async keep(name: string, value: string): Promise<Kept> {
        const response = await this.post(name, {
            value,
            maxAge: HOST_COOKIE_MAX_AGE,
            keep: true,
        });
        const kept = keptOf(await response.text());
        if (kept === undefined) {
            throw new ResponseFailure(
                `Failed to set ${name} cookie: the node did not say which value stands`,
                response.status,
            );
        }
        return kept;
    }

    async delete(name: string): Promise<void> {
        await this.post(name, { value: "", maxAge: 0 });
        if (this.shown(name).length > 0) {
            throw new Error(
                `Failed to delete ${name} cookie: cookie still present`,
            );
        }
    }

    /** Every value the document's cookie text shows under the name. */
    private shown(name: string): string[] {
        const prefix = `__Host-${name}=`;
        return document.cookie
            .split(";")
            .map((part) => part.trim())
            .filter((part) => part.startsWith(prefix))
            .map((part) => part.slice(prefix.length));
    }

    private async post(
        name: string,
        cookie: { value: string; maxAge: number; keep?: true },
    ): Promise<Response> {
        const verb = cookie.maxAge === 0 ? "delete" : "set";
        const url = siblingUrl(null, "supervisor", "/common/set-host-cookie");
        const response = await fetch(url, {
            method: "POST",
            credentials: "include",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ name, ...cookie, httpOnly: false }),
        });
        if (!response.ok) {
            throw new ResponseFailure(
                `Failed to ${verb} ${name} cookie: HTTP ${response.status}`,
                response.status,
            );
        }
        return response;
    }
}

class IndexedDbStorage implements DeviceStorage {
    private db?: Promise<IDBDatabase>;

    get(name: string): Promise<string | undefined> {
        return this.run(
            "readonly",
            (store) => store.get(name) as IDBRequest<string | undefined>,
        );
    }

    async set(name: string, value: string): Promise<void> {
        await this.run("readwrite", (store) => store.put(value, name));
    }

    delete(name: string): Promise<void> {
        return this.run("readwrite", (store) => store.delete(name));
    }

    private open(): Promise<IDBDatabase> {
        this.db ??= new Promise((resolve, reject) => {
            const request = indexedDB.open(IDB_NAME, 1);
            request.onupgradeneeded = () =>
                request.result.createObjectStore(IDB_STORE);
            request.onsuccess = () => resolve(request.result);
            request.onerror = () => reject(request.error);
        });
        return this.db;
    }

    private async run<T>(
        mode: IDBTransactionMode,
        op: (store: IDBObjectStore) => IDBRequest<T>,
    ): Promise<T> {
        const db = await this.open();
        return new Promise((resolve, reject) => {
            const tx = db.transaction(IDB_STORE, mode);
            const request = op(tx.objectStore(IDB_STORE));
            tx.oncomplete = () => resolve(request.result);
            tx.onabort = () => reject(tx.error);
        });
    }
}

export function createDeviceStorage(): DeviceStorage {
    return isWebKit(navigator.userAgent)
        ? new HostCookieStorage()
        : new IndexedDbStorage();
}
