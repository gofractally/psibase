// THE PLAYED WORLD OF THE SETTINGS TESTS (settings.test.mjs, settings-lost-update.test.mjs): one account's one file in
// its own files, the vault's key for it, any number of the account's devices, and a clock whose timers are run by hand.
//
// NOTHING HERE WAITS A NUMBER OF TURNS, OR ANY TIME. The vault's calls and the helper's digest of the file are the
// platform's WebCrypto, whose answers come back in a later turn of the event loop, and how many turns later is the
// machine's to say (a busy one, or one whose loop turns faster, takes more: these tests once looked 50 turns after a
// timer and were red on such a machine with nothing wrong in the helper). So:
//   - `pass(ms)` only moves the clock and runs the timers that are due; it says how many it ran;
//   - a write is waited for BY THE HELPER'S OWN WORD: `written(settings)`, or the promise of `flush()` / `load()`;
//   - "nothing was begun" is said by what was ASKED of the store and the vault, counted as it is asked (`reads`,
//     `writes`, `sealed`; a device's own in its `asked`), after something the test itself waited for.
import { openSettings } from "../src/settings.ts";

/**
 * A STAND-IN FOR THE VAULT'S TWO CALLS (the real ones: Vault `session.ts sealBytes / openBytes`, tested there): the key
 * stays inside it, and what it seals is bound to the account, the app and the name it was made for.
 */
export const vaultFor = (key, account, app, name) => {
    const aad = new TextEncoder().encode(`${account}\n${app}\n${name}`);
    const k = (use) => crypto.subtle.importKey("raw", key, "AES-GCM", false, [use]);
    return {
        seal: async (plain) => {
            const iv = crypto.getRandomValues(new Uint8Array(12));
            const data = new Uint8Array(await crypto.subtle.encrypt({ name: "AES-GCM", iv, additionalData: aad }, await k("encrypt"), plain));
            return Uint8Array.from([...iv, ...data]);
        },
        open: async (sealed) => new Uint8Array(await crypto.subtle.decrypt({ name: "AES-GCM", iv: sealed.slice(0, 12), additionalData: aad }, await k("decrypt"), sealed.slice(12))),
    };
};

export const KEY = Uint8Array.from({ length: 32 }, (_, i) => i + 1);
export const OTHER = Uint8Array.from({ length: 32 }, (_, i) => 255 - i);
export const DEFAULTS = { appearance: "auto", favourites: [] };
/** Whose file, and which app's, the world plays. */
export const ACCOUNT = "alice1";
export const APP = "home";
export const NAME = "preferences";

/** The user's files (one file), the vault's key, the account's devices, and a clock with timers run by hand. */
export const world = () => {
    const w = { file: null, writes: 0, reads: 0, sealed: 0, time: 1000, timers: [] };
    w.store = { read: async () => (w.reads++, w.file), write: async (bytes) => void (w.writes++, (w.file = bytes)) };
    const vault = vaultFor(KEY, ACCOUNT, APP, NAME);
    /** (`sealed`: how often the vault was ASKED to seal, counted as it is asked: a write that has begun, landed or not.) */
    w.seal = { seal: (plain) => (w.sealed++, vault.seal(plain)), open: vault.open };
    /** The file as stored, opened: its text, and that text as a document. */
    w.text = async () => new TextDecoder().decode(await vault.open(w.file));
    w.read = async () => JSON.parse(await w.text());
    /** A file put there by SOMETHING ELSE of the account's (another build of the app): any text, sealed as the app's. Not a write of the helper's: not counted. */
    w.put = async (text) => void (w.file = await vault.seal(new TextEncoder().encode(text)));
    /** Which device each opened page is on. */
    const on = new Map();
    /**
     * A device of the account's: its own copy of the settings, and its own way to the one store and the one vault.
     * `asked`: what THIS device asked of them, counted as it asks. `refuses`: set to a reason, the store refuses this
     * device's writes with it (no fuel, no connection) until it is null again.
     */
    w.device = () => {
        const d = { text: null, kept: new Set(), asked: { reads: 0, writes: 0, seals: 0, opens: 0 }, refuses: null };
        d.cache = {
            read: () => d.text,
            write: (text) => {
                d.text = text;
                for (const look of [...d.kept]) look();
            },
        };
        d.store = { read: () => (d.asked.reads++, w.store.read()), write: (bytes) => (d.asked.writes++, d.refuses ? Promise.reject(new Error(d.refuses)) : w.store.write(bytes)) };
        d.seal = { seal: (plain) => (d.asked.seals++, w.seal.seal(plain)), open: (sealed) => (d.asked.opens++, w.seal.open(sealed)) };
        /** A page of the app, opened on this device. */
        d.open = (more = {}) => {
            const s = openSettings({ account: ACCOUNT, app: APP, name: NAME, defaults: DEFAULTS, cache: d.cache, seal: d.seal, store: d.store, debounceMs: 1500, now: () => w.time, later: (fn, ms) => (w.timers.push({ fn, at: w.time + ms }), w.timers.at(-1)), cancel: (t) => void (w.timers = w.timers.filter((x) => x !== t)), ...more });
            on.set(s, d);
            return s;
        };
        return d;
    };
    /** Time passes: the clock moves on and the timers due by then are run. Says how many were run. Waits for nothing. */
    w.pass = (ms) => {
        w.time += ms;
        const due = w.timers.filter((t) => t.at <= w.time);
        for (const t of due) {
            w.timers = w.timers.filter((x) => x !== t);
            t.fn();
        }
        return due.length;
    };
    /**
     * THE WRITE ITSELF, WAITED FOR: the last thing the helper does in a write is to keep the device's copy again, and
     * from then `unwritten` is false (what Home's page goes by to say where the settings are kept). Resolves at that
     * keeping; at once where nothing is unwritten. A write that never ends is a test that never ends, which the
     * runner reports as that ("Promise resolution is still pending"), cancelling the tests after it in the file.
     */
    w.written = (s) =>
        new Promise((done) => {
            const d = on.get(s);
            const look = () => {
                if (s.unwritten) return;
                d.kept.delete(look);
                done();
            };
            d.kept.add(look);
            look();
        });
    return w;
};
