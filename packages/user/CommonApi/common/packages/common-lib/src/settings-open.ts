// AN APP'S SETTINGS FOR A USER, KEPT AS THE APP'S RECORD (packages/user/Supervisor/DOCK-APPS.md, "An app's
// settings"): A FILE IN THE USER'S OWN FILES, `files.<network>/@<user>/apps/<app>/<name>`, SEALED BY THE VAULT WITH
// A KEY OF THAT APP'S OWN for that account (the sealing and the opening are done in the vault and the result passed
// back: no app, and not this file, ever holds the key), with the app's typed packed record in it
// (./settings-record.ts) and FILES' CONDITIONAL WRITE under it.
//
// `openSettingsRecord(...)` gives `get / set / subscribe`. A file that is no record (the text a build from before
// the record wrote, or any bytes that are none) is refused, as `state` says.
//
// MORE THAN ONE WRITER CHANGES THE FILE: the page on each of a person's devices, and the terminal. So:
//   - THE FILE IS READ WITH THE ID IT WAS READ AT, and written by naming that id (`store.writeIf(bytes, was)`). The
//     chain takes the write only while the file is still what this page read; a writer that came second is
//     answered `changed`, and nothing was written.
//   - WHAT THIS PAGE CHANGED IS KEPT AS CHANGES: the record as it was read, and the record as the page has it now.
//     What differs between the two is what the person changed here, MEMBER BY MEMBER, and in a member that is a map
//     ENTRY BY ENTRY (`entries`). Only that is ever put into a record that was read again: never this page's whole
//     record of before, which would undo what the other writer did.
//   - AFTER A WRITE THAT WAS NOT TAKEN the file is read again, and the record that is there NOW is opened and
//     judged. If it does not open, or is no record of this build's: nothing is written, and the page is told
//     (`state`). If a later build wrote it: the same. Otherwise this page's changes are put into it; if nothing is
//     left to change it is written already; else it is written, naming the id of that read.
//   - AT MOST THREE WRITES IN A ROW THAT WERE NOT TAKEN (`SETTINGS_WRITES_MOST`). Then the change is let go, what was
//     read last is what the page has, and the person is told (`notice`): nothing was written.
//
// WHAT A PAGE IS TOLD (`state`), and words itself:
//   - `own`: the record is this build's: shown, and changed with `set`.
//   - `later`: a later build wrote it. It is shown as far as this build knows it and NOT CHANGED: `set` answers so,
//     and the page shows what would write as off, with the reason beside it.
//   - `refused`: what the file holds is no record of this build's (too large, another version's, not valid:
//     `settingsRefusedWords`). Nothing of it is shown (`get` is the record with nothing set), nothing is written
//     over it by a change. THE PERSON MAY START ANEW over it (`anew`, where `settingsAnewOffered` says so): the
//     record with nothing set, written ONLY OVER THE REFUSED FILE AS IT WAS READ. Where somebody wrote meanwhile
//     nothing is written: what is there now is read and taken. Never over what may be a LATER build's (a version
//     above this build's, or more bytes than its cap, which is raised only with a new version).
// A VAULT THAT IS LOCKED, or a file that cannot be read now, is none of these and never stops the page: `load`
// resolves `false`, the device's copy stands, and the next load tries again.
//
// THE DEVICE'S COPY (`copy`) is what lets `get()` answer AT ONCE, before anything is fetched or the vault is asked
// anything: the plain bytes that were read, the id they were read at, and, where this page holds changes the file
// does not, the plain bytes of the record with them in it. Bytes: how a platform keeps them is the page's to say.
// A file with the id the copy was read at is not opened again (the vault is asked nothing).
//
// No moment of a change is kept, and nothing is compared as text: two records are the same where their packed
// bytes are. Nothing here packs a byte: the record does (`record.set`, `record.get`: psio's).
//
// This file imports nothing but types.
import type { SettingsOutcome, SettingsRecord, SettingsRefused } from "./settings-record";

/**
 * THE VAULT'S TWO CALLS for this app's data of this account under this name: bytes in, bytes out. The key stays in
 * the vault. `open` rejects where the bytes were not sealed for this app, this account and this name, or were
 * changed; both reject where the vault is locked.
 */
export interface SettingsSeal {
    seal(plain: Uint8Array): Promise<Uint8Array>;
    open(sealed: Uint8Array): Promise<Uint8Array>;
}

/** The file as one read gave it: the vault's sealed bytes, and THE ID THEY WERE READ AT (the store's own for the file as it is; nothing is read out of it, it is handed back as it came). */
export interface SettingsFileRead {
    readonly id: Uint8Array;
    readonly bytes: Uint8Array;
}

/** What a conditional write answers; both are answers, not failures. `written`: the file's id now. `changed`: NOT written, nothing was changed: the file is not what the writer read (the id it has now; null: there is none). */
export type SettingsWriteAnswer = { readonly written: Uint8Array } | { readonly changed: Uint8Array | null };

/** The one file of the user's that holds the settings, read with its id and written only over what was read. */
export interface SettingsRecordStore {
    /** Null: there is no file. */
    read(): Promise<SettingsFileRead | null>;
    /** `was`: the id `read` answered, or null where it answered that there is no file (the write then makes the file, and is not done where one is there). */
    writeIf(bytes: Uint8Array, was: Uint8Array | null): Promise<SettingsWriteAnswer>;
}

/**
 * THE DEVICE'S COPY. `read`: the plain bytes of the record as the file had it (null: no file was read), and `id`
 * the id they were read at. `mine`: the plain bytes of the record as this page has it, where it holds changes the
 * file does not (null: it holds none).
 */
export interface SettingsCopy {
    readonly id: Uint8Array | null;
    readonly read: Uint8Array | null;
    readonly mine: Uint8Array | null;
}
/** Where the device's copy is kept. `read`: null where there is none. */
export interface SettingsCopyStore {
    read(): SettingsCopy | null;
    write(copy: SettingsCopy): void;
}

/** What the file holds, to this build (the top of this file). */
export type SettingsState = { readonly kind: "own" } | { readonly kind: "later" } | { readonly kind: "refused"; readonly refused: SettingsRefused };

/**
 * A CHANGE OF THE PERSON'S THAT WAS NOT WRITTEN, and is let go. `outrun`: the file was changed from somewhere else
 * each of the `writes` times it was written. `not-saved`: with what the other writer did, the change has no bytes
 * (a bound, the cap). It stands until the next change.
 */
export type SettingsNotice = { readonly kind: "outrun"; readonly writes: number } | { readonly kind: "not-saved"; readonly refused: SettingsRefused };

/**
 * WHETHER THE PERSON MAY START ANEW OVER WHAT THE FILE HOLDS: only where it is no record of this build's AND CANNOT
 * BE A LATER BUILD'S. Not valid bytes, or a version below this build's (which no later build wrote): yes. A version
 * above this build's, or more bytes than this build's cap (a cap is raised only together with a new version): no,
 * those are a later build's to keep, as a record of this version that a later build wrote is.
 */
export const settingsAnewOffered = (state: SettingsState): boolean =>
    state.kind === "refused" && (state.refused.kind === "pssz" || (state.refused.kind === "version" && state.refused.found < state.refused.known));

/**
 * What became of starting anew. `written`: the record with nothing set is in the file's place. `changed`: NOTHING
 * WAS WRITTEN, somebody wrote the file meanwhile; what is there now was read and is what `state` and `get` say.
 * `not-offered`: nothing was asked of anybody (`settingsAnewOffered`).
 */
export type SettingsAnew = "written" | "changed" | "not-offered";

/** The most writes in a row that were not taken, for one change. */
export const SETTINGS_WRITES_MOST = 3;

export interface SettingsRecordOptions<T> {
    /** The app's record: the one way between plain bytes and the record (`settingsRecord`). */
    record: SettingsRecord<T>;
    /** The record with nothing set, of the version this build knows: what there is where there is no file. */
    none(): T;
    /**
     * THE MEMBERS THAT ARE MAPS, each with what tells one key from another (a number, a text): what the person
     * changed in such a member is its entries one by one, so that two writers who each change another entry both
     * keep theirs. A member that is not named is changed as a whole.
     */
    entries?: { readonly [member: string]: (key: never) => unknown };
    copy: SettingsCopyStore;
    /** The vault's two calls for this app's data of this account under the file's name. */
    seal?: SettingsSeal;
    store?: SettingsRecordStore;
    /** How long after the last change the one write is made. */
    debounceMs?: number;
    /** (For tests.) */
    later?: (fn: () => void, ms: number) => unknown;
    cancel?: (timer: unknown) => void;
}

export interface OpenedSettings<T> {
    /** The record now: at once, from the device's copy until the file is read. The record with nothing set where the file is refused. */
    get(): T;
    /**
     * Changes some members. Shown and kept on the device at once; written once, after the last of a burst. Refused,
     * and nothing is changed: where a later build wrote the file or it is no record (`state`), and where the
     * record with the change in it has no bytes (a bound, the cap).
     */
    set(patch: Partial<T>): SettingsOutcome<T>;
    /** Told whenever the record may have changed (a `set` here; the file said otherwise). Returns how to stop. */
    subscribe(fn: (value: T) => void): () => void;
    /** Told whenever `state`, `notice` or `unwritten` may have changed. Returns how to stop. */
    watch(fn: () => void): () => void;
    /** The file read and taken. Resolves `true` where that was done; `false` where it could not be read now (the vault is locked): the device's copy stands. */
    load(): Promise<boolean>;
    /** Whatever waits to be written, written now. */
    flush(): Promise<void>;
    /**
     * THE PERSON STARTS WITH NEW SETTINGS over a file that is no record (`settingsAnewOffered`): ONE write, of the
     * record with nothing set, naming the id the refused file was read at. Called for a press of the person's and
     * never by itself. Rejects where the vault or the store could not be reached: nothing is changed then.
     */
    anew(): Promise<SettingsAnew>;
    /** Whether there is a file at all (the vault's calls and a store were given). False: the device's copy only. */
    readonly remote: boolean;
    /** Whether the device has a change the file does not. */
    readonly unwritten: boolean;
    readonly state: SettingsState;
    readonly notice: SettingsNotice | undefined;
}

const yes = <T>(value: T): SettingsOutcome<T> => ({ ok: true, value });
const no = <T>(refused: SettingsRefused): SettingsOutcome<T> => ({ ok: false, refused });
const OWN: SettingsState = { kind: "own" };
const LATER: SettingsState = { kind: "later" };

const sameBytes = (a: Uint8Array | null, b: Uint8Array | null): boolean => {
    if (a === null || b === null) return a === b;
    if (a.length !== b.length) return false;
    for (let at = 0; at < a.length; at++) if (a[at] !== b[at]) return false;
    return true;
};

/** An app's settings record for one account (see the top of this file). */
export const openSettingsRecord = <T extends { readonly v: number }>(options: SettingsRecordOptions<T>): OpenedSettings<T> => {
    const { record, none, copy, seal, store } = options;
    const entries = (options.entries ?? {}) as { readonly [member: string]: ((key: unknown) => unknown) | undefined };
    const later = options.later ?? ((fn: () => void, ms: number) => setTimeout(fn, ms));
    const cancel = options.cancel ?? ((timer: unknown) => clearTimeout(timer as ReturnType<typeof setTimeout>));
    const debounceMs = options.debounceMs ?? 1500;
    const remote = !!seal && !!store;
    const listeners = new Set<(value: T) => void>();
    const watchers = new Set<() => void>();

    type Members = Record<string, unknown>;
    /** The one packed form of a record of this build's, or nothing. */
    const packed = (value: T): Uint8Array | undefined => {
        const set = record.set(value);
        return set.ok ? set.value : undefined;
    };
    /** The record with nothing set but one member: what two values of a member are compared as (their packed bytes). */
    const only = (member: string, value: unknown): Uint8Array | undefined => packed({ ...(none() as Members), [member]: value } as T);
    const same = (member: string, a: unknown, b: unknown): boolean => {
        if (Object.is(a, b)) return true;
        const [one, other] = [only(member, a), only(member, b)];
        return !!one && !!other && sameBytes(one, other);
    };
    const isMap = (value: unknown): value is Map<unknown, unknown> | null => value === null || value instanceof Map;
    /**
     * WHAT THIS PAGE CHANGED BETWEEN `read` AND `mine`, PUT INTO `theirs`: a member the page did not change is
     * theirs; one it changed is the page's, and where it is a map, entry by entry: an entry the page set or changed
     * is set, one it took out is taken out, and every other entry is theirs.
     */
    const mergeOf = (read: T, mine: T, theirs: T): T => {
        const [was, now, out] = [read as Members, mine as Members, { ...(theirs as Members) }];
        for (const member of Object.keys(none() as Members)) {
            if (member === "v" || same(member, was[member], now[member])) continue;
            const keyOf = entries[member];
            if (!keyOf || !isMap(was[member]) || !isMap(now[member]) || !isMap(out[member])) {
                out[member] = now[member];
                continue;
            }
            const index = (map: unknown) => new Map([...((map as Map<unknown, unknown> | null) ?? [])].map((entry) => [keyOf(entry[0]), entry] as const));
            const [before, after, merged] = [index(was[member]), index(now[member]), index(out[member])];
            for (const [key, entry] of after) {
                const old = before.get(key);
                if (!old || !same(member, new Map([old]), new Map([entry]))) merged.set(key, entry);
            }
            for (const key of before.keys()) if (!after.has(key)) merged.delete(key);
            out[member] = merged.size === 0 && now[member] === null ? null : new Map(merged.values());
        }
        return out as T;
    };

    /**
     * THE RECORD AS THE FILE HAD IT at the last read or write. `id`: null where there is no file. `bytes`: its plain
     * bytes as they were read (the device's copy keeps them). `plain`: its one packed form, which records are
     * compared by; none for a later build's record, which this build does not pack.
     */
    interface Read {
        id: Uint8Array | null;
        bytes: Uint8Array | null;
        plain: Uint8Array | null;
        value: T;
    }
    const noFile = (): Read => {
        const value = none();
        const plain = packed(value);
        if (!plain) throw new TypeError("settings: the record with nothing set is no record of this build's");
        return { id: null, bytes: null, plain, value };
    };

    let base: Read = noFile();
    let mine: T = base.value;
    let minePlain: Uint8Array | null = base.plain;
    let state: SettingsState = OWN;
    let notice: SettingsNotice | undefined;
    let unwritten = false;

    // THE DEVICE'S COPY, for the first picture. What is no record of this build's is as no copy: the file says.
    {
        let kept: SettingsCopy | null = null;
        try {
            kept = copy.read();
        } catch {
            // Not read: as no copy.
        }
        let taken = !!kept && kept.read === null && kept.id === null;
        if (kept?.read) {
            const got = record.get(kept.read);
            const plain = got.ok && !got.value.later ? packed(got.value.shown) : undefined;
            if (got.ok && got.value.later) {
                base = { id: kept.id, bytes: kept.read, plain: null, value: got.value.shown };
                [mine, minePlain, state] = [base.value, null, LATER];
            } else if (got.ok && plain) {
                base = { id: kept.id, bytes: kept.read, plain, value: got.value.shown };
                [mine, minePlain, taken] = [base.value, plain, true];
            }
        }
        // (What this page had changed and not written, only over the record it was changed from.)
        if (taken && kept?.mine) {
            const got = record.get(kept.mine);
            const known = got.ok ? got.value.known() : undefined;
            const plain = known?.ok ? packed(known.value) : undefined;
            if (known?.ok && plain) {
                [mine, minePlain] = [known.value, plain];
                unwritten = !sameBytes(plain, base.plain);
            }
        }
    }

    const keep = () => {
        try {
            copy.write({ id: base.id, read: base.bytes, mine: unwritten ? minePlain : null });
        } catch {
            // Not kept on the device: the file still is.
        }
    };
    const tell = () => {
        const said = mine;
        for (const fn of [...listeners]) {
            try {
                fn(said);
            } catch (e) {
                console.error(e);
            }
        }
    };
    const told = () => {
        for (const fn of [...watchers]) {
            try {
                fn();
            } catch (e) {
                console.error(e);
            }
        }
    };

    type Found = { kind: "same" } | { kind: "refused"; refused: SettingsRefused; id: Uint8Array } | { kind: "own" | "later"; read: Read };
    /** The id the file that is no record was read at: what starting anew names (null: no such file was read). */
    let refusedAt: Uint8Array | null = null;
    /** One read of the file, opened and judged. */
    const found = async (): Promise<Found> => {
        const file = await store!.read();
        if (!file) return { kind: "own", read: noFile() };
        // THE SAME FILE AS THE DEVICE'S COPY WAS READ AT: nothing to open, and the vault is asked nothing.
        if (base.id && sameBytes(file.id, base.id)) return { kind: "same" };
        const plain = await seal!.open(file.bytes);
        const got = record.get(plain);
        if (!got.ok) return { kind: "refused", refused: got.refused, id: file.id };
        if (got.value.later) return { kind: "later", read: { id: file.id, bytes: plain, plain: null, value: got.value.shown } };
        const again = record.set(got.value.shown);
        if (!again.ok) return { kind: "refused", refused: again.refused, id: file.id };
        return { kind: "own", read: { id: file.id, bytes: plain, plain: again.value, value: got.value.shown } };
    };
    /** What was read is taken as what the file holds; where this page has changes of its own they are put into it. */
    const take = (now: Exclude<Found, { kind: "same" }>) => {
        if (now.kind === "refused") {
            // NO RECORD OF THIS BUILD'S: nothing of it is shown, nothing is written over it, and what this page had changed is let go.
            base = noFile();
            [mine, minePlain, unwritten, state, refusedAt] = [base.value, base.plain, false, { kind: "refused", refused: now.refused }, now.id];
            return;
        }
        refusedAt = null;
        if (now.kind === "later") {
            // A LATER BUILD'S: shown as far as this build knows it, and not changed.
            base = now.read;
            [mine, minePlain, unwritten, state] = [base.value, null, false, LATER];
            return;
        }
        const theirs = now.read;
        const merged = unwritten ? mergeOf(base.value, mine, theirs.value) : theirs.value;
        const set = unwritten ? record.set(merged) : undefined;
        if (set && !set.ok) notice = { kind: "not-saved", refused: set.refused };
        [mine, minePlain] = set?.ok ? [merged, set.value] : [theirs.value, theirs.plain];
        base = theirs;
        state = OWN;
        unwritten = !sameBytes(minePlain, base.plain);
    };

    let timer: unknown;
    /** Whether this page has read the file (or found there is none) yet. Until then nothing is written: the first write would only be answered that the file is not what the page read. */
    let reconciled = false;
    /** One thing at a time is done with the file: a read and what it brings, or the writes of what waits. */
    let queue: Promise<unknown> = Promise.resolve();
    const turn = <R>(run: () => Promise<R>): Promise<R> => {
        const next = queue.catch(() => undefined).then(run);
        queue = next;
        return next;
    };
    const write = (): Promise<void> => {
        if (timer !== undefined) cancel(timer);
        timer = undefined;
        if (!remote) return Promise.resolve();
        return turn(async () => {
            let outrun = 0;
            while (unwritten && state.kind === "own" && minePlain) {
                const [sent, plain] = [mine, minePlain];
                const sealed = await seal!.seal(plain);
                const answer = await store!.writeIf(sealed, base.id);
                if ("written" in answer) {
                    // (Changed meanwhile: that change's own write follows, as another change.)
                    outrun = 0;
                    base = { id: answer.written, bytes: plain, plain, value: sent };
                    unwritten = !sameBytes(minePlain, plain);
                    keep();
                    told();
                    continue;
                }
                // NOT TAKEN, and nothing was changed: the file is not what this page read.
                if (++outrun >= SETTINGS_WRITES_MOST) {
                    [mine, minePlain, unwritten] = [base.value, base.plain, false];
                    notice = { kind: "outrun", writes: outrun };
                    keep();
                    tell();
                    told();
                    return;
                }
                // (The id in the answer is the file's at another moment: the read's own is what the next write names.)
                const now = await found();
                if (now.kind !== "same") take(now);
                keep();
                tell();
                told();
            }
        });
    };
    /** The load that is on its way, if one is. */
    let loading: Promise<boolean> | undefined;
    const load = (): Promise<boolean> => {
        if (!remote) return Promise.resolve(false);
        const run = turn(async () => {
            let now: Found;
            try {
                now = await found();
            } catch (e) {
                // (The vault is locked, the file is not ours or was changed, the store could not be reached: the
                // device's copy stands, nothing is written over, and the next load tries again.)
                console.debug(`settings: the file was not read: ${e instanceof Error ? e.message : e}`);
                return false;
            }
            reconciled = true;
            if (now.kind !== "same") {
                take(now);
                keep();
                tell();
                told();
            }
            return true;
        }).then(async (done) => {
            if (done) await write();
            return done;
        });
        loading = run;
        const over = () => void (loading === run && (loading = undefined));
        run.then(over, over);
        return run;
    };
    const anew = (): Promise<SettingsAnew> =>
        turn(async () => {
            if (!refusedAt || !settingsAnewOffered(state)) return "not-offered";
            const fresh = noFile();
            const sealed = await seal!.seal(fresh.plain!);
            const answer = await store!.writeIf(sealed, refusedAt);
            if ("written" in answer) {
                base = { ...fresh, id: answer.written, bytes: fresh.plain };
                [mine, minePlain, unwritten, state, notice, refusedAt] = [base.value, base.plain, false, OWN, undefined, null];
            } else {
                // SOMEBODY WROTE MEANWHILE: nothing is written over it. What is there now is read and taken, whatever it is.
                const now = await found();
                if (now.kind !== "same") take(now);
            }
            keep();
            tell();
            told();
            return "written" in answer ? "written" : "changed";
        });
    /** What waits is written: after the file was read, if this page has not read it yet (by the read that is on its way, where one is). */
    const send = (): Promise<void> => (reconciled ? write() : (loading ?? load()).then(() => undefined));

    return {
        get: () => mine,
        set(patch) {
            if (state.kind === "later") return no({ kind: "later" });
            if (state.kind === "refused") return no(state.refused);
            const next = { ...mine, ...patch };
            const set = record.set(next);
            if (!set.ok) return no(set.refused);
            if (sameBytes(set.value, minePlain)) return yes(mine);
            [mine, minePlain, notice] = [next, set.value, undefined];
            unwritten = !sameBytes(minePlain, base.plain);
            keep();
            tell();
            told();
            if (!remote) return yes(mine);
            if (timer !== undefined) cancel(timer);
            timer = later(() => void send().catch((e) => console.debug(`settings: the file was not written: ${e instanceof Error ? e.message : e}`)), debounceMs);
            return yes(mine);
        },
        subscribe(fn) {
            listeners.add(fn);
            return () => void listeners.delete(fn);
        },
        watch(fn) {
            watchers.add(fn);
            return () => void watchers.delete(fn);
        },
        load,
        flush: send,
        anew,
        remote,
        get unwritten() {
            return unwritten;
        },
        get state() {
            return state;
        },
        get notice() {
            return notice;
        },
    };
};
