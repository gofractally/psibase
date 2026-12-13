// AN APP'S SETTINGS FOR A USER (decided 2026-12-10; packages/user/Supervisor/DOCK-APPS.md, "An app's settings").
//
// THE RULE: what an app keeps for a user is A FILE IN THE USER'S OWN FILES, at
// `files.<network>/@<user>/apps/<app>/<name>` (`settingsPath`), SEALED BY THE VAULT WITH A KEY OF THAT APP'S OWN for
// that account. A user's files are readable by anybody, so the file is ciphertext. ALL ENCRYPTION AND DECRYPTION IS
// DONE IN THE VAULT AND THE RESULT PASSED BACK (the owner, 2026-12-10): no app, and not this file, ever holds the
// key. The vault takes the key from WHO ASKS (the app's origin, as the supervisor's host reports it), so an app
// cannot name another app, and binds the account, the app and the file's name into what it seals, so a file is
// good only where it was written for. Because the key comes from the passkey and the file is the account's, the
// settings follow the account to every device. Not a store of the browser, and not a table on chain.
//
// THIS FILE is the one way an app does that: `openSettings(...)` gives `get / set / subscribe`. It
//   - answers `get()` AT ONCE from a copy kept on the device (the cache), so that a page draws with the settings
//     before anything is fetched or the vault is asked anything;
//   - reads the file as the page loads and reconciles (`load`): the file is the truth, unless this device has a
//     change of its own that was never written, which is then written. A VAULT THAT IS LOCKED, or a file that
//     cannot be read, never stops the page: `load` resolves `false`, the device's copy stands, and the next load
//     tries again. Reading asks the person nothing;
//   - ASKS THE VAULT ONLY WHEN THE FILE CHANGED: the device's copy remembers which sealed bytes it was last made
//     equal to (`seen`: a digest of the file as stored, which anybody can compute), so a page that loads and finds
//     the same file opens nothing, and a locked vault is then no obstacle at all;
//   - writes ONCE for a burst of changes (`set` waits `debounceMs` after the last one): a write is a transaction
//     that the user's fuel pays for.
//
//   - REFUSES AN OLDER FILE PUT BACK (`older`). Every file carries the time it was written (`at`), and the device's
//     copy remembers the `at` of the last file it saw or wrote (`fileAt`). A file whose `at` is BELOW that is an
//     older copy of the settings that something put back at the path (the file's bytes are public and its path is
//     the user's to write: any transaction the person approves can move it): it is NOT USED, the device's copy
//     stands, `load` resolves `false`, and `older` is true so that the page can tell the person. Nothing is written
//     by that alone; the person's next change is written over it, as their word. Settings can hold what an app or
//     a page is allowed (the dock's grants; spending limits): an old file must not bring back what was taken away.
//     THE LIMITS, said plainly: A DEVICE WITH NO MEMORY (new, or its copy was cleared) TAKES WHAT IS THERE: it has
//     nothing to compare with. And two devices of the account whose clocks differ, writing within the same moments
//     without reading each other's file between, can leave a file with a lower `at` than one of them last saw:
//     that device then says "older" too, keeps its own, and its next change replaces the file.
//
// THE TWO THINGS IT IS GIVEN, each an interface so that this file holds no knowledge of the vault or of Files:
//   - `seal`: the vault's two calls for this app's data (`seal` and `open` of bytes), through the supervisor;
//   - `store`: the one file (`read` / `write` of its bytes): Files on the network now; a provider's store or the
//     person's own local app later.
// WHERE EITHER IS ABSENT (`remote` false) NOTHING IS WRITTEN ANYWHERE BUT THE DEVICE, and what was changed stays
// marked as not written, so that the first load that has both writes it. That is the state of things while the
// platform's parts are not built (DOCK-APPS.md says exactly which): it is not the rule, and no app should build
// on the device copy as if it were.
//
// THE DOCUMENT is pjson: `{ "v": 1, "at": <ms>, "values": { ... } }`, as UTF-8 text. What the vault makes of it is
// the vault's (Vault `session.ts sealFor`: pjson too). Nothing here packs bytes by hand, and nothing here encrypts.
//
// This file imports nothing.

/**
 * WHERE AN APP'S FILES ARE IN A USER'S FILES: the folder `apps` of the account's own files is kept for that, one
 * folder an app (the design book's Files page, IP-R15). ONE constant: the owner also said `@<user>/<app>/…`, without
 * this level, and which holds is being asked; a store is given the path by `settingsPath` and nothing else spells it.
 */
export const APPS_FOLDER = "apps";
/** The path of an app's settings file in the account's files: `/apps/<app>/<name>`. */
export const settingsPath = (app: string, name: string) => `/${APPS_FOLDER}/${app}/${name}`;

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
    /** Whether the last file read was OLDER than one this device had seen, and so was not used (the top of this file). */
    readonly older: boolean;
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
    /** The `at` of the last file this device saw or wrote: a file below it is an older one put back. */
    fileAt?: number;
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
        return { v: 1, at: said.at, values: said.values, ...(said.unwritten === true ? { unwritten: true } : {}), ...(typeof said.seen === "string" ? { seen: said.seen } : {}), ...(typeof said.fileAt === "number" ? { fileAt: said.fileAt } : {}) };
    } catch {
        return undefined;
    }
};

const textOf = (document: { v: 1; at: number; values: Record<string, unknown> }) => new TextEncoder().encode(JSON.stringify({ v: 1, at: document.at, values: document.values }));

/** An app's settings for one account (see the top of this file). */
export const openSettings = <T extends object>(options: SettingsOptions<T>): Settings<T> => {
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
    let older = false;
    /** The `at` of the last file this device saw or wrote. (A copy from before this was kept: its own `at`, where it has no change of its own.) */
    const lastSeen = () => held.fileAt ?? (held.unwritten ? 0 : held.at);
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
                if (held.at === sent.at) held = { ...sent, ...(seen ? { seen } : {}), fileAt: sent.at };
                else held = { ...held, ...(seen ? { seen } : {}), fileAt: sent.at };
                // (The file is this device's own now.)
                older = false;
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
                    older = false;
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
        if (file && file.at < lastSeen()) {
            // AN OLDER FILE THAN ONE THIS DEVICE SAW: put back. Not used, nothing of it is merged, and the device's
            // copy stands. (A change the person made here that waits is written over it: that is their word.)
            console.debug(`settings: ${app}/${name}: the file is older than the one this device last saw (${file.at} < ${lastSeen()}) and was not used`);
            older = true;
            await write();
            return false;
        }
        older = false;
        if (file) {
            // THE FILE IS THE TRUTH, unless this device changed something after it and never wrote it.
            if (!(held.unwritten && held.at > file.at)) {
                const changed = JSON.stringify(file.values) !== JSON.stringify(held.values);
                held = { v: 1, at: file.at, values: file.values, ...(seen ? { seen } : {}), fileAt: file.at };
                keep();
                if (changed) tell();
                return true;
            }
            // (This device's change is the later: it holds, OVER WHAT THE FILE HAS, key by key: a key this device
            // never had is the file's.)
            const merged = { ...file.values, ...held.values };
            const changed = JSON.stringify(merged) !== JSON.stringify(held.values);
            held = { ...held, values: merged, fileAt: file.at };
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
            held = { v: 1, at: Math.max(now(), held.at + 1, lastSeen() + 1), values: next, unwritten: true, ...(held.seen ? { seen: held.seen } : {}), fileAt: lastSeen() };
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
        get older() {
            return older;
        },
    };
};
