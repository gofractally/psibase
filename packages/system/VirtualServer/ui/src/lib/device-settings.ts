// A SETTING KEPT AS ONE DOCUMENT, with a copy on the page and one write after a burst of changes: what ./auto-fill.ts
// keeps the account's auto-fill setting with.
//
// THIS IS THE HELPER THE PAGE HAD FROM THE SHARED LIBRARY (common-lib `settings.ts`, `openSettings`), AS IT STOOD,
// under a name of this package's own: the library's leaves with its last caller, and auto-fill is kept exactly as it
// was. Nothing was changed on the way here, so what it says of a vault and of a file in the user's files is what the
// library's said: HERE the "seal" seals nothing and the "file" is the plugin's row on this device (./auto-fill.ts).
//
// THE DOCUMENT is pjson: `{ "v": 1, "at": <ms>, "values": { ... } }`, as UTF-8 text.
//
// This file imports nothing.

/**
 * THE VAULT'S TWO CALLS for this app's data of this account under this name: bytes in, bytes out. The key stays in
 * the vault. `open` rejects where the bytes were not sealed for this app, this account and this name, or were
 * changed; both reject where the vault is locked.
 */
export interface SettingsSeal {
    seal(plain: Uint8Array): Promise<Uint8Array>;
    open(sealed: Uint8Array): Promise<Uint8Array>;
}

/** The one file of the user's that holds the settings. `read`: null where there is none yet. */
export interface SettingsFile {
    read(): Promise<Uint8Array | null>;
    write(bytes: Uint8Array): Promise<void>;
}

/** The copy kept on the device, for the page's first picture (a string, as `localStorage` keeps one). */
export interface SettingsCache {
    read(): string | null;
    write(text: string): void;
}

export interface SettingsOptions<T extends object> {
    /** Whose, which app's, and the file's name: `@<account>/apps/<app>/<name>` (`settingsPath`). */
    account: string;
    app: string;
    name: string;
    /** Every key's value where nothing was chosen. */
    defaults: T;
    /** What is taken of a value read from anywhere: each key that is not well made is its default. */
    clean?: (values: Record<string, unknown>) => Partial<T>;
    cache: SettingsCache;
    seal?: SettingsSeal;
    store?: SettingsFile;
    /** How long after the last change the one write is made. */
    debounceMs?: number;
    /** (For tests.) */
    now?: () => number;
    later?: (fn: () => void, ms: number) => unknown;
    cancel?: (timer: unknown) => void;
}

export interface Settings<T extends object> {
    /** The settings now: at once, from the device's copy until the file is read. */
    get(): T;
    /** Changes some. Shown and kept on the device at once; written to the file once, after the last of a burst. */
    set(patch: Partial<T>): void;
    /** Told whenever they change (a `set` here; the file said otherwise). Returns how to stop. */
    subscribe(fn: (values: T) => void): () => void;
    /** The file read and reconciled with the device's copy. Resolves `true` where that was done; `false` where there is no file to go by, or it could not be read now (the vault is locked): the device's copy stands. */
    load(): Promise<boolean>;
    /** Whatever waits to be written, written now. */
    flush(): Promise<void>;
    /** Whether there is a file at all (the vault's calls and a store were given). False: the device's copy only. */
    readonly remote: boolean;
    /** Whether the device has a change the file does not. */
    readonly unwritten: boolean;
}

interface Document {
    v: 1;
    at: number;
    values: Record<string, unknown>;
}
interface Cached extends Document {
    /** A change made here that the file does not have yet. */
    unwritten?: boolean;
    /** The sealed file this copy was last made equal to (or last written as): a digest of its bytes. */
    seen?: string;
}

/** A digest of the file's bytes as stored (they are public): only to tell "the same file as last time". Undefined where the browser has no digest to give. */
const markOf = async (sealed: Uint8Array): Promise<string | undefined> => {
    try {
        const digest = new Uint8Array(await crypto.subtle.digest("SHA-256", sealed as BufferSource));
        return Array.from(digest.subarray(0, 16), (b) => b.toString(16).padStart(2, "0")).join("");
    } catch {
        return undefined;
    }
};

const documentOf = (text: string | null): Cached | undefined => {
    try {
        const said = JSON.parse(text ?? "null") as Partial<Cached> | null;
        if (!said || said.v !== 1 || typeof said.at !== "number" || !said.values || typeof said.values !== "object" || Array.isArray(said.values)) return undefined;
        return { v: 1, at: said.at, values: said.values, ...(said.unwritten === true ? { unwritten: true } : {}), ...(typeof said.seen === "string" ? { seen: said.seen } : {}) };
    } catch {
        return undefined;
    }
};

const textOf = (document: { v: 1; at: number; values: Record<string, unknown> }) => new TextEncoder().encode(JSON.stringify({ v: 1, at: document.at, values: document.values }));

/** A setting kept as one document, for one account (see the top of this file). */
export const openDeviceSettings = <T extends object>(options: SettingsOptions<T>): Settings<T> => {
    const { app, name, defaults, cache, seal, store } = options;
    const now = options.now ?? (() => Date.now());
    const later = options.later ?? ((fn: () => void, ms: number) => setTimeout(fn, ms));
    const cancel = options.cancel ?? ((timer: unknown) => clearTimeout(timer as ReturnType<typeof setTimeout>));
    const clean = options.clean ?? ((values: Record<string, unknown>) => values as Partial<T>);
    const debounceMs = options.debounceMs ?? 1500;
    const remote = !!seal && !!store;
    const listeners = new Set<(values: T) => void>();

    let held: Cached = documentOf(cache.read()) ?? { v: 1, at: 0, values: {} };
    const values = (): T => ({ ...defaults, ...clean(held.values) });
    const keep = () => {
        try {
            cache.write(JSON.stringify(held));
        } catch {
            // Not kept on the device: the file still is.
        }
    };
    const tell = () => {
        const said = values();
        for (const fn of [...listeners]) {
            try {
                fn(said);
            } catch (e) {
                console.error(e);
            }
        }
    };

    let timer: unknown;
    /** Whether this page has read the file (or found there is none) yet. UNTIL THEN NOTHING IS WRITTEN: a device that has not seen what the account keeps would write over it. */
    let reconciled = false;
    let writing: Promise<void> = Promise.resolve();
    const write = (): Promise<void> => {
        if (timer !== undefined) cancel(timer);
        timer = undefined;
        if (!remote || !held.unwritten) return writing;
        // (One at a time, each of what is held when its turn comes: a change made while one is under way is in the next.)
        writing = writing
            .catch(() => undefined)
            .then(async () => {
                if (!held.unwritten) return;
                const sent = { v: 1 as const, at: held.at, values: held.values };
                const sealed = await seal!.seal(textOf(sent));
                await store!.write(sealed);
                const seen = await markOf(sealed);
                // Still what is held: it is written. (Changed meanwhile: that change's own write follows.)
                if (held.at === sent.at) held = { ...sent, ...(seen ? { seen } : {}) };
                else held = { ...held, ...(seen ? { seen } : {}) };
                keep();
            });
        return writing;
    };

    const load = async (): Promise<boolean> => {
        if (!remote) return false;
        let file: Cached | undefined;
        let none = false;
        let seen: string | undefined;
        try {
            const bytes = await store!.read();
            if (bytes) {
                seen = await markOf(bytes);
                // THE SAME FILE AS THIS COPY WAS LAST MADE EQUAL TO: nothing to open. (A change made here since is written.)
                if (seen !== undefined && seen === held.seen) {
                    reconciled = true;
                    await write();
                    return true;
                }
                file = documentOf(new TextDecoder().decode(await seal!.open(bytes)));
                if (!file) throw new Error("not a settings document");
            } else none = true;
        } catch (e) {
            // (The vault is locked, the file is not ours or was changed, the store could not be reached: the
            // device's copy stands, nothing is overwritten, and the next load tries again.)
            console.debug(`settings: ${app}/${name} was not read: ${e instanceof Error ? e.message : e}`);
            return false;
        }
        reconciled = true;
        if (file) {
            // THE FILE IS THE TRUTH, unless this device changed something after it and never wrote it.
            if (!(held.unwritten && held.at > file.at)) {
                const changed = JSON.stringify(file.values) !== JSON.stringify(held.values);
                held = { v: 1, at: file.at, values: file.values, ...(seen ? { seen } : {}) };
                keep();
                if (changed) tell();
                return true;
            }
            // (This device's change is the later: it holds, OVER WHAT THE FILE HAS, key by key: a key this device
            // never had is the file's.)
            const merged = { ...file.values, ...held.values };
            const changed = JSON.stringify(merged) !== JSON.stringify(held.values);
            held = { ...held, values: merged };
            keep();
            if (changed) tell();
        } else if (none && !held.unwritten && Object.keys(held.values).length) {
            // No file yet, and this device has settings from before there was one: they are written (the first load moves them).
            held = { ...held, unwritten: true };
            keep();
        }
        await write();
        return true;
    };
    /** What waits is written: after the file was read, if this page has not read it yet. */
    const send = (): Promise<void> => (reconciled ? write() : load().then(() => undefined));

    return {
        get: values,
        set(patch) {
            const next = { ...held.values, ...(patch as Record<string, unknown>) };
            if (JSON.stringify(next) === JSON.stringify(held.values)) return;
            held = { v: 1, at: Math.max(now(), held.at + 1), values: next, unwritten: true, ...(held.seen ? { seen: held.seen } : {}) };
            keep();
            tell();
            if (!remote) return;
            if (timer !== undefined) cancel(timer);
            timer = later(() => void send().catch((e) => console.debug(`settings: ${app}/${name} was not written: ${e instanceof Error ? e.message : e}`)), debounceMs);
        },
        subscribe(fn) {
            listeners.add(fn);
            return () => void listeners.delete(fn);
        },
        load,
        flush: () => {
            if (timer !== undefined) cancel(timer);
            timer = undefined;
            return send();
        },
        remote,
        get unwritten() {
            return held.unwritten === true;
        },
    };
};
