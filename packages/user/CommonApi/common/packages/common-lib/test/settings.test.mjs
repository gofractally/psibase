// An app's settings for a user (src/settings.ts): a sealed file in the user's own files, a copy on the device for
// the first picture, one write for a burst of changes, and the file as the truth.
import assert from "node:assert/strict";
import { test } from "node:test";

const { APPS_FOLDER, openSettings, settingsPath } = await import("../src/settings.ts");

/**
 * A STAND-IN FOR THE VAULT'S TWO CALLS (the real ones: Vault `session.ts sealFor / openFor`, tested there): the key
 * stays inside it, and what it seals is bound to the account, the app and the name it was made for.
 */
const vaultFor = (key, account, app, name) => {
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

const KEY = Uint8Array.from({ length: 32 }, (_, i) => i + 1);
const OTHER = Uint8Array.from({ length: 32 }, (_, i) => 255 - i);
const DEFAULTS = { appearance: "auto", favourites: [] };

/** The user's files (one file), the vault's key, a device, and a clock with timers run by hand. */
const world = () => {
    const w = { file: null, writes: 0, reads: 0, time: 1000, timers: [] };
    w.store = { read: async () => (w.reads++, w.file), write: async (bytes) => void (w.writes++, (w.file = bytes)) };
    w.seal = vaultFor(KEY, "alice", "home", "preferences");
    w.read = async () => JSON.parse(new TextDecoder().decode(await w.seal.open(w.file)));
    w.device = () => {
        const d = { text: null };
        d.cache = { read: () => d.text, write: (text) => void (d.text = text) };
        d.open = (more = {}) => openSettings({ account: "alice", app: "home", name: "preferences", defaults: DEFAULTS, cache: d.cache, seal: w.seal, store: w.store, debounceMs: 1500, now: () => w.time, later: (fn, ms) => (w.timers.push({ fn, at: w.time + ms }), w.timers.at(-1)), cancel: (t) => void (w.timers = w.timers.filter((x) => x !== t)), ...more });
        return d;
    };
    w.tick = async (ms) => {
        w.time += ms;
        for (const t of w.timers.filter((t) => t.at <= w.time)) {
            w.timers = w.timers.filter((x) => x !== t);
            t.fn();
        }
        for (let i = 0; i < 50; i++) await new Promise((r) => setImmediate(r));
    };
    return w;
};

test("an app's file is in the folder kept for apps, in the account's own files", () => {
    assert.equal(APPS_FOLDER, "apps");
    assert.equal(settingsPath("home", "preferences"), "/apps/home/preferences");
});

test("the file is what the vault sealed: nothing of the settings is in it, and this helper never holds a key", async () => {
    const w = world();
    const s = w.device().open();
    s.set({ appearance: "dark" });
    await s.flush();
    const text = new TextDecoder().decode(w.file);
    assert.ok(!text.includes("appearance") && !text.includes("dark"), "the file's bytes say nothing of what is in it");
    assert.deepEqual((await w.read()).values, { appearance: "dark" });
});

test("a file sealed for another app, another account or by another key is not taken, and the device's copy stands", async () => {
    for (const other of [vaultFor(KEY, "alice", "forum", "preferences"), vaultFor(KEY, "bob", "home", "preferences"), vaultFor(OTHER, "alice", "home", "preferences")]) {
        const w = world();
        const a = w.device();
        a.text = JSON.stringify({ v: 1, at: 3, values: { appearance: "light" } });
        w.file = await other.seal(new TextEncoder().encode(JSON.stringify({ v: 1, at: 9, values: { appearance: "dark" } })));
        const s = a.open();
        assert.equal(await s.load(), false);
        assert.equal(s.get().appearance, "light");
        assert.equal(w.writes, 0, "and nothing is written over a file that could not be read");
    }
});

test("a vault that is locked never stops the page: the device's copy stands, and the next load reads the file", async () => {
    const w = world();
    const first = w.device().open();
    first.set({ appearance: "dark" });
    await first.flush();
    const b = w.device();
    b.text = JSON.stringify({ v: 1, at: 1, values: { appearance: "light" } });
    let locked = true;
    const seal = { seal: (x) => (locked ? Promise.reject(new Error("the vault is locked")) : w.seal.seal(x)), open: (x) => (locked ? Promise.reject(new Error("the vault is locked")) : w.seal.open(x)) };
    const s = b.open({ seal });
    assert.equal(s.get().appearance, "light", "at once, from the device");
    assert.equal(await s.load(), false);
    assert.equal(s.get().appearance, "light");
    locked = false;
    assert.equal(await s.load(), true);
    assert.equal(s.get().appearance, "dark");
});

test("a change is shown and kept on the device at once, and a burst of changes is ONE write", async () => {
    const w = world();
    const a = w.device();
    const s = a.open();
    const told = [];
    s.subscribe((v) => told.push(v.appearance));
    assert.deepEqual(s.get(), DEFAULTS);
    for (const appearance of ["dark", "light", "dark", "light"]) {
        s.set({ appearance });
        await w.tick(200);
    }
    assert.equal(s.get().appearance, "light");
    assert.deepEqual(told, ["dark", "light", "dark", "light"]);
    assert.equal(w.writes, 0, "nothing is written while the changes keep coming");
    assert.equal(s.unwritten, true);
    assert.equal(JSON.parse(a.text).values.appearance, "light", "the device's copy has it at once");
    await w.tick(1500);
    assert.equal(w.writes, 1);
    assert.equal(s.unwritten, false);
    // The same value again is no change and no write.
    s.set({ appearance: "light" });
    await w.tick(5000);
    assert.equal(w.writes, 1);
});

test("another device of the same account reads what the first wrote", async () => {
    const w = world();
    const s = w.device().open();
    s.set({ appearance: "light", favourites: ["forum", "tokens"] });
    await s.flush();
    const b = w.device().open();
    assert.deepEqual(b.get(), DEFAULTS, "before the file is read: the defaults (this device has no copy)");
    const told = [];
    b.subscribe((v) => told.push(v));
    assert.equal(await b.load(), true);
    assert.deepEqual(b.get(), { appearance: "light", favourites: ["forum", "tokens"] });
    assert.equal(told.length, 1);
    assert.equal(w.writes, 1, "reading writes nothing");
});

test("the next page on a device starts from its copy, and the file wins over a copy that has no change of its own", async () => {
    const w = world();
    const a = w.device();
    const b = w.device();
    a.open().set({ appearance: "dark" });
    await w.tick(2000);
    await b.open().load();
    // B changes it; A's next page starts with what A last knew, then takes the file's.
    w.time += 10_000;
    const onB = b.open();
    onB.set({ appearance: "light" });
    await onB.flush();
    const again = a.open();
    assert.equal(again.get().appearance, "dark");
    await again.load();
    assert.equal(again.get().appearance, "light");
    assert.equal(w.writes, 2);
});

test("a change this device never wrote is written when the file can be reached, unless the file is newer", async () => {
    const w = world();
    const a = w.device();
    // Changed while there was no file to write to (no key, no store).
    const offline = a.open({ seal: undefined, store: undefined });
    assert.equal(offline.remote, false);
    offline.set({ appearance: "dark" });
    await w.tick(5000);
    assert.equal(await offline.load(), false);
    assert.equal(w.writes, 0);
    assert.equal(offline.unwritten, true);
    // The next page has both: the change is written by its load.
    const online = a.open();
    assert.equal(online.unwritten, true);
    await online.load();
    assert.equal(w.writes, 1);
    assert.equal((await w.read()).values.appearance, "dark");
    // A device whose unwritten change is OLDER than the file takes the file.
    const c = w.device();
    c.text = JSON.stringify({ v: 1, at: 1, values: { appearance: "light" }, unwritten: true });
    const late = c.open();
    await late.load();
    assert.equal(late.get().appearance, "dark");
    assert.equal(w.writes, 1);
});

test("settings a device kept before there was a file are moved into it by the first load", async () => {
    const w = world();
    const a = w.device();
    a.text = JSON.stringify({ v: 1, at: 7, values: { favourites: ["forum"] } });
    const s = a.open();
    await s.load();
    assert.equal(w.writes, 1);
    await w.device().open().load();
    const b = w.device().open();
    await b.load();
    assert.deepEqual(b.get().favourites, ["forum"]);
});

test("a write that fails leaves the change marked, and the next one carries it", async () => {
    const w = world();
    const s = w.device().open();
    const write = w.store.write;
    w.store.write = async () => Promise.reject(new Error("not enough fuel"));
    s.set({ appearance: "dark" });
    await assert.rejects(s.flush());
    assert.equal(s.unwritten, true);
    w.store.write = write;
    await s.flush();
    assert.equal(s.unwritten, false);
    assert.equal(w.writes, 1);
});

test("what is read is cleaned: a value that is not one of a key's is its default", async () => {
    const w = world();
    const a = w.device();
    a.text = JSON.stringify({ v: 1, at: 1, values: { appearance: "sepia", favourites: ["forum"] } });
    const s = a.open({ clean: (v) => ({ ...(["dark", "auto", "light"].includes(v.appearance) ? { appearance: v.appearance } : {}), ...(Array.isArray(v.favourites) ? { favourites: v.favourites } : {}) }) });
    assert.deepEqual(s.get(), { appearance: "auto", favourites: ["forum"] });
});

test("THE VAULT IS ASKED ONLY WHEN THE FILE CHANGED: the same file as last time is not opened, locked or not", async () => {
    const w = world();
    const a = w.device();
    const first = a.open();
    first.set({ appearance: "dark" });
    await w.tick(1500);
    // The next page on this device: the file is the one this device wrote, and nothing is opened.
    let opened = 0;
    const counting = { seal: w.seal.seal, open: async (sealed) => (opened++, w.seal.open(sealed)) };
    assert.equal(await a.open({ seal: counting }).load(), true);
    assert.equal(opened, 0);
    // ... even where the vault is locked.
    const locked = { seal: async () => { throw new Error("locked"); }, open: async () => { throw new Error("locked"); } };
    assert.equal(await a.open({ seal: locked }).load(), true);
    // Another device writes: now the file is another, it is opened once, and then not again.
    const b = w.device().open();
    await b.load();
    b.set({ appearance: "light" });
    await w.tick(1500);
    const again = a.open({ seal: counting });
    assert.equal(await again.load(), true);
    assert.equal(opened, 1);
    assert.equal(again.get().appearance, "light");
    assert.equal(await a.open({ seal: counting }).load(), true);
    assert.equal(opened, 1);
    // A change made here while the file is the same is written without opening anything.
    const third = a.open({ seal: counting });
    third.set({ appearance: "auto" });
    assert.equal(await third.load(), true);
    assert.equal(opened, 1);
    assert.equal((await w.read()).values.appearance, "auto");
});

test("A DEVICE THAT HAS NOT READ THE FILE WRITES NOTHING OVER IT: its first change waits for the read, and keeps what the file has beside it", async () => {
    const w = world();
    const a = w.device().open();
    await a.load();
    a.set({ appearance: "light", favourites: ["forum", "tokens"] });
    await w.tick(1500);
    // A new device, changed before it ever loaded.
    const b = w.device().open();
    b.set({ appearance: "dark" });
    await w.tick(1500);
    assert.deepEqual((await w.read()).values, { appearance: "dark", favourites: ["forum", "tokens"] });
    assert.deepEqual(b.get(), { appearance: "dark", favourites: ["forum", "tokens"] });
    // ... and where the file cannot be opened (the vault is locked), nothing is written at all.
    const before = w.writes;
    const locked = { seal: w.seal.seal, open: async () => { throw new Error("locked"); } };
    const c = w.device().open({ seal: locked });
    c.set({ favourites: [] });
    await w.tick(1500);
    assert.equal(w.writes, before);
    assert.equal(c.unwritten, true);
});

// ---- AN OLDER FILE PUT BACK (the replay guard)

/** The sealed bytes of a document, as the vault of this world would have made them. */
const sealedAt = async (w, at, values) => w.seal.seal(new TextEncoder().encode(JSON.stringify({ v: 1, at, values })));

test("AN OLDER FILE PUT BACK IS NOT USED: the device's copy stands, the page can say so, and nothing is written by that alone", async () => {
    const w = world();
    const a = w.device();
    const first = a.open();
    first.set({ appearance: "dark", ring: { chat: true } });
    await first.flush();
    const old = w.file;
    w.time += 60_000;
    first.set({ ring: { chat: false } });
    await first.flush();
    assert.equal(w.writes, 2);
    // Something moves the OLD file back to the path (its bytes are public; the path is the user's to write).
    w.file = old;
    const page = a.open();
    assert.equal(page.older, false);
    assert.equal(await page.load(), false);
    assert.equal(page.older, true);
    assert.deepEqual(page.get().ring, { chat: false }, "the grant that was taken away came back with the old file");
    assert.equal(w.writes, 2, "the device wrote by itself");
    // The next page on the device says the same (it is found again), and still uses nothing of it.
    const next = a.open();
    assert.equal(await next.load(), false);
    assert.equal(next.older, true);
    assert.deepEqual(next.get().ring, { chat: false });
    // THE PERSON'S NEXT CHANGE is written over it, and then nothing is older any more.
    w.time += 1000;
    next.set({ appearance: "light" });
    await next.flush();
    assert.equal(next.older, false);
    assert.deepEqual((await w.read()).values, { appearance: "light", ring: { chat: false } });
    const after = a.open();
    assert.equal(await after.load(), true);
    assert.equal(after.older, false);
});

test("a file as new as, or newer than, the last one this device saw is taken", async () => {
    const w = world();
    const a = w.device();
    const page = a.open();
    page.set({ appearance: "dark" });
    await page.flush();
    const at = (await w.read()).at;
    // The same time, other bytes (another device wrote in the same millisecond): taken.
    w.file = await sealedAt(w, at, { appearance: "light" });
    const same = a.open();
    assert.equal(await same.load(), true);
    assert.equal(same.older, false);
    assert.equal(same.get().appearance, "light");
    // Newer: taken.
    w.file = await sealedAt(w, at + 5, { appearance: "dark" });
    const newer = a.open();
    assert.equal(await newer.load(), true);
    assert.equal(newer.get().appearance, "dark");
    // One below what it has now seen: not taken.
    w.file = await sealedAt(w, at + 4, { appearance: "light" });
    const below = a.open();
    assert.equal(await below.load(), false);
    assert.equal(below.older, true);
    assert.equal(below.get().appearance, "dark");
});

test("THE LIMIT: a device with no memory takes what is there, older or not; from then on it has a memory", async () => {
    const w = world();
    const a = w.device();
    const page = a.open();
    page.set({ ring: { chat: true } });
    await page.flush();
    const old = w.file;
    w.time += 60_000;
    page.set({ ring: { chat: false } });
    await page.flush();
    const latest = w.file;
    w.file = old;
    // A NEW DEVICE has nothing to compare with: it takes the old file.
    const b = w.device();
    const fresh = b.open();
    assert.equal(await fresh.load(), true);
    assert.equal(fresh.older, false);
    assert.deepEqual(fresh.get().ring, { chat: true });
    // It then sees the later file (taken), and after that the old one is refused there too.
    w.file = latest;
    assert.equal(await b.open().load(), true);
    w.file = old;
    const again = b.open();
    assert.equal(await again.load(), false);
    assert.equal(again.older, true);
    assert.deepEqual(again.get().ring, { chat: false });
});

test("a change the person made here that waits is written over an older file, with nothing of the old file in it", async () => {
    const w = world();
    const a = w.device();
    const page = a.open();
    page.set({ appearance: "dark", ring: { chat: true } });
    await page.flush();
    const old = w.file;
    w.time += 60_000;
    page.set({ ring: {} });
    await page.flush();
    w.file = old;
    // (A page of this device changes something before it has read the file.)
    w.time += 1000;
    const next = a.open();
    next.set({ appearance: "light" });
    await next.flush();
    assert.deepEqual((await w.read()).values, { appearance: "light", ring: {} });
    assert.equal(next.older, false);
});

test("a copy kept by the build before this (no memory of the file's time) goes by its own time", async () => {
    const w = world();
    const a = w.device();
    w.file = await sealedAt(w, 500, { appearance: "light" });
    // (As the build before kept it: made equal to a file of time 900, no change of its own, no `fileAt`.)
    a.text = JSON.stringify({ v: 1, at: 900, values: { appearance: "dark" } });
    const page = a.open();
    assert.equal(await page.load(), false);
    assert.equal(page.older, true);
    assert.equal(page.get().appearance, "dark");
});
