// An app's settings for a user (src/settings.ts): a sealed file in the user's own files, a copy on the device for
// the first picture, one write for a burst of changes, and the file as the truth.
import assert from "node:assert/strict";
import { test } from "node:test";

// (The played world, the file, the vault, the devices and the clock: settings-world.mjs, which says how a write is waited for.)
import { ACCOUNT, APP, DEFAULTS, KEY, NAME, OTHER, vaultFor, world } from "./settings-world.mjs";

const { APPS_FOLDER, settingsPath } = await import("../src/settings.ts");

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
    for (const other of [vaultFor(KEY, ACCOUNT, "forum", NAME), vaultFor(KEY, "bob2", APP, NAME), vaultFor(OTHER, ACCOUNT, APP, NAME)]) {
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
    let last = 0;
    for (const appearance of ["dark", "light", "dark", "light"]) {
        s.set({ appearance });
        last = w.time;
        assert.equal(w.pass(200), 0, "200 ms after a change no write is started");
    }
    assert.equal(s.get().appearance, "light");
    assert.deepEqual(told, ["dark", "light", "dark", "light"]);
    // NOTHING IS WRITTEN WHILE THE CHANGES KEEP COMING. Said by what the helper asked for, which is so at once on any
    // machine: nothing of the store (a write here starts by reading the file, which this device never has), and of the
    // clock ONE write, 1500 ms after the LAST change (each change took back the one asked for before it).
    assert.deepEqual({ reads: w.reads, writes: w.writes }, { reads: 0, writes: 0 }, "the store is asked nothing while the changes keep coming");
    assert.deepEqual(w.timers.map((t) => t.at), [last + 1500], "one write waits, 1500 ms after the last change");
    assert.equal(s.unwritten, true);
    assert.equal(JSON.parse(a.text).values.appearance, "light", "the device's copy has it at once");
    assert.equal(w.pass(1500 - 200 - 1), 0, "1 ms short of 1500 ms after the last change: not yet");
    assert.equal(w.pass(1), 1, "the one write is started");
    await w.written(s);
    assert.equal(w.writes, 1);
    assert.equal(s.unwritten, false);
    assert.equal((await w.read()).values.appearance, "light", "and it is the last of the burst that is written");
    // The same value again is no change and no write: none is asked for, and asked for outright there is none to make.
    s.set({ appearance: "light" });
    assert.equal(w.timers.length, 0);
    assert.equal(w.pass(5000), 0);
    await s.flush();
    assert.equal(w.writes, 1);
    // A SECOND BURST, now that there is a file to look at between the changes. Looking is an answer of the vault's,
    // and by the time one has come back the helper has done all it can do unasked: a write begun by the change itself
    // (and not by the clock) has asked the vault to seal by then, on any machine.
    for (const appearance of ["dark", "auto"]) {
        s.set({ appearance });
        last = w.time;
        assert.equal(w.pass(200), 0);
        const file = await w.read();
        assert.equal(w.sealed, 1, "the vault is asked to seal nothing while the changes keep coming");
        assert.equal(file.values.appearance, "light", "and the file still has what was written before them");
    }
    assert.deepEqual(w.timers.map((t) => t.at), [last + 1500]);
    assert.equal(w.pass(1500 - 200), 1);
    await w.written(s);
    assert.deepEqual({ writes: w.writes, sealed: w.sealed }, { writes: 2, sealed: 2 }, "one write for the second burst");
    assert.equal((await w.read()).values.appearance, "auto");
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
    const first = a.open();
    first.set({ appearance: "dark" });
    assert.equal(w.pass(2000), 1);
    await w.written(first);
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
    assert.equal(w.pass(5000), 0, "with no file to write to, no write is asked for");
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
    assert.equal(w.pass(1500), 1);
    await w.written(first);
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
    assert.equal(w.pass(1500), 1);
    await w.written(b);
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
    assert.equal(w.pass(1500), 1);
    await w.written(a);
    // A new device, changed before it ever loaded.
    const b = w.device().open();
    b.set({ appearance: "dark" });
    assert.equal(w.pass(1500), 1);
    await w.written(b);
    assert.deepEqual((await w.read()).values, { appearance: "dark", favourites: ["forum", "tokens"] });
    assert.deepEqual(b.get(), { appearance: "dark", favourites: ["forum", "tokens"] });
    assert.equal(w.writes, 2, "one write each");
    // ... and where the file cannot be opened (the vault is locked), nothing is written at all.
    const locked = { seal: w.seal.seal, open: async () => { throw new Error("locked"); } };
    const c = w.device().open({ seal: locked });
    c.set({ favourites: [] });
    assert.equal(w.pass(1500), 1);
    // (The write that was due reads the file first and cannot open it. `flush` asks for it again, goes the same way,
    // and is this page's own promise for the try: that is what is waited for.)
    await c.flush();
    assert.equal(w.writes, 2);
    assert.equal(c.unwritten, true);
    assert.deepEqual((await w.read()).values, { appearance: "dark", favourites: ["forum", "tokens"] }, "the file is as it was");
});
