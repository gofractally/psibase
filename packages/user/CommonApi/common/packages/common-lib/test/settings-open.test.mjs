// An app's settings kept as its record (src/settings-open.ts): the file read with its id and written only over what
// was read, what this page changed put into what another writer wrote, the three writes, a later build's record,
// what is no record, and the device's copy. The store, the vault and the device are played here; the record and its
// bytes are psio's.
//
// Runs on Node's built-in TypeScript support, with psio's JavaScript read where it is (external/psio/js/src).
import assert from "node:assert/strict";
import { register } from "node:module";
import { test } from "node:test";

// (psio's files name each other with `.js`, and declare a class's members in its constructor's parameters: more
// than Node takes out by itself, so they are handed to Node's own transform.)
register(
    `data:text/javascript,${encodeURIComponent(`
        import { readFile } from "node:fs/promises";
        import { stripTypeScriptTypes } from "node:module";
        const PSIO = "/external/psio/js/src/";
        export async function resolve(specifier, context, next) {
            if (context.parentURL?.includes(PSIO) && specifier.startsWith("./") && specifier.endsWith(".js")) return next(specifier.slice(0, -3) + ".ts", context);
            return next(specifier, context);
        }
        export async function load(url, context, next) {
            if (!url.includes(PSIO)) return next(url, context);
            return { format: "module", shortCircuit: true, source: stripTypeScriptTypes(await readFile(new URL(url), "utf8"), { mode: "transform" }) };
        }
    `)}`,
);

const psio = await import("../../../../../../../external/psio/js/src/types.ts");
const { settingsRecord } = await import("../src/settings-record.ts");
const { SETTINGS_WRITES_MOST, openSettingsRecord, settingsAnewOffered } = await import("../src/settings-open.ts");
const { bool, field, map, optional, rawString, record, u8, u32 } = psio;

// WHAT AN APP KEEPS: a look, a flag for each of some things (a map whose key is a record, as an app's account is),
// and a short note. At most 4 flags.
const Id = record("Id", { value: u32 }, { fixed: true });
const members = { v: u8, look: optional(u8), flags: field(optional(map(Id, bool)), { max: 4 }), note: field(optional(rawString), { utf8: true, max: 8 }) };
const Kept = record("Kept", members, { maxDynamicData: 255 });
const kept = settingsRecord(psio, Kept, 1);
/** The same record as a LATER build declares it: one more member, at the end. */
const Grown = record("Kept", { ...members, more: optional(u8) }, { maxDynamicData: 255 });
const none = () => ({ v: 1, look: null, flags: null, note: null });
const flags = (given) => new Map(Object.entries(given).map(([id, flag]) => [{ value: Number(id) }, flag]));
/** A record as plain values: its flags by their numbers. */
const shape = (value) => ({ look: value.look, note: value.note, flags: value.flags && Object.fromEntries([...value.flags].map(([id, flag]) => [id.value, flag])) });
const plainOf = (value) => Kept.encodeChecked({ ...none(), ...value });

// THE VAULT AND THE STORE, played. Sealed bytes are the plain ones after one byte; a file's id is 36 bytes that say
// which write of this world made it.
const sealed = (plain) => Uint8Array.of(0xa5, ...plain);
const idOf = (n) => new Uint8Array(36).fill(n);
const world = () => {
    const w = { file: null, made: 0, reads: 0, opened: 0, asked: [], locked: false, away: false, meanwhile: [] };
    /** Another writer's write: whatever is there is replaced. */
    w.put = (plain) => void (w.file = { id: idOf(++w.made), bytes: sealed(plain) });
    w.seal = {
        seal: async (plain) => {
            if (w.locked) throw new Error("locked");
            return sealed(plain);
        },
        open: async (bytes) => {
            w.opened++;
            if (w.locked) throw new Error("locked");
            if (bytes[0] !== 0xa5) throw new Error("not sealed for this app");
            return bytes.slice(1);
        },
    };
    w.store = {
        read: async () => {
            w.reads++;
            if (w.away) throw new Error("away");
            return w.file && { id: w.file.id.slice(), bytes: w.file.bytes.slice() };
        },
        writeIf: async (bytes, was) => {
            if (w.away) throw new Error("away");
            // (What another writer does between this page's read and its write.)
            w.meanwhile.shift()?.();
            const now = w.file?.id ?? null;
            const taken = was === null ? now === null : now !== null && was.every((byte, at) => byte === now[at]);
            w.asked.push({ was: was && was[0], taken });
            if (!taken) return { changed: now && now.slice() };
            w.file = { id: idOf(++w.made), bytes };
            return { written: w.file.id.slice() };
        },
    };
    /** What the file holds, as plain values; null: no file. */
    w.holds = () => w.file && shape(Kept.decode(w.file.bytes.slice(1)));
    return w;
};
/** A device: its copy, and its timers (run by hand). */
const device = (w) => {
    const d = { copy: null, timers: [] };
    d.open = (more = {}) =>
        openSettingsRecord({
            record: kept,
            none,
            entries: { flags: (id) => id.value },
            copy: { read: () => d.copy, write: (copy) => void (d.copy = copy) },
            seal: w.seal,
            store: w.store,
            later: (fn) => (d.timers.push(fn), fn),
            cancel: (timer) => void (d.timers = d.timers.filter((one) => one !== timer)),
            ...more,
        });
    return d;
};
const asked = (w) => w.asked.map(({ was, taken }) => `${was ?? "none"}:${taken ? "taken" : "not"}`);

test("with no file and no copy the record is the one with nothing set; a change is shown at once, kept on the device, and written naming that there was no file", async () => {
    const w = world();
    const d = device(w);
    const s = d.open();
    assert.deepEqual([shape(s.get()), s.state, s.unwritten, s.remote, s.notice], [shape(none()), { kind: "own" }, false, true, undefined]);
    const told = [];
    s.subscribe((value) => told.push(shape(value)));
    const set = s.set({ look: 2 });
    assert.deepEqual([set.ok && shape(set.value), shape(s.get()), told, s.unwritten], [{ look: 2, note: null, flags: null }, { look: 2, note: null, flags: null }, [{ look: 2, note: null, flags: null }], true]);
    // The device's copy holds the change before anything is written: no file was read, and the record with the change in it.
    assert.deepEqual(d.copy, { id: null, read: null, mine: plainOf({ look: 2 }) });
    await s.flush();
    assert.deepEqual([asked(w), w.holds(), s.unwritten, d.timers.length], [["none:taken"], { look: 2, note: null, flags: null }, false, 0]);
    // Written: the copy is the file's, with the id the write answered, and holds no change of its own.
    assert.deepEqual(d.copy, { id: idOf(1), read: plainOf({ look: 2 }), mine: null });
});

test("a burst of changes is one write, after the last; a change that changes nothing is none", async () => {
    const w = world();
    const d = device(w);
    const s = d.open();
    await s.load();
    s.set({ look: 1 });
    s.set({ note: "a" });
    s.set({ look: 3 });
    assert.equal(d.timers.length, 1);
    // (What is set to what it is already changes nothing: nobody is told, and no write is asked for.)
    let told = 0;
    s.subscribe(() => told++);
    s.set({ look: 3 });
    d.timers.shift()();
    await s.flush();
    assert.deepEqual([asked(w), w.holds(), told, d.timers.length], [["none:taken"], { look: 3, note: "a", flags: null }, 0, 0]);
});

test("the file is read with its id: one with the id the copy was read at is not opened again, on this page or the next", async () => {
    const w = world();
    w.put(plainOf({ look: 1 }));
    const d = device(w);
    const s = d.open();
    assert.deepEqual([await s.load(), w.opened, shape(s.get()).look], [true, 1, 1]);
    assert.deepEqual([await s.load(), w.opened, w.reads], [true, 1, 2]);
    // The next page of this device: its first picture is the copy's, and the same file opens nothing.
    const next = d.open();
    assert.deepEqual([shape(next.get()).look, await next.load(), w.opened], [1, true, 1]);
    // Another writer's file has another id: it is opened and taken, and whoever listens is told.
    w.put(plainOf({ look: 2 }));
    const told = [];
    next.subscribe((value) => told.push(value.look));
    assert.deepEqual([await next.load(), w.opened, told, d.copy.id], [true, 2, [2], idOf(2)]);
});

test("a change back to what the file holds leaves nothing to write; a file that is gone is no file", async () => {
    const w = world();
    w.put(plainOf({ look: 1 }));
    const d = device(w);
    const s = d.open();
    await s.load();
    s.set({ look: 2 });
    s.set({ look: 1 });
    assert.deepEqual([s.unwritten, d.copy], [false, { id: idOf(1), read: plainOf({ look: 1 }), mine: null }]);
    await s.flush();
    assert.deepEqual(w.asked, []);
    // The file is gone: the record is the one with nothing set, the copy says that no file was read, and a change makes the file anew.
    w.file = null;
    assert.deepEqual([await s.load(), shape(s.get()), d.copy], [true, shape(none()), { id: null, read: null, mine: null }]);
    s.set({ note: "anew" });
    await s.flush();
    assert.deepEqual([asked(w), w.holds()], [["none:taken"], { look: null, note: "anew", flags: null }]);
});

test("two writers who each change another entry both keep theirs; an entry taken out here is taken out there", async () => {
    const w = world();
    w.put(plainOf({ flags: flags({ 1: true, 9: true }) }));
    const [a, b] = [device(w).open(), device(w).open()];
    await a.load();
    await b.load();
    const told = [];
    b.subscribe((value) => told.push(shape(value).flags));
    // Each hands in its whole map, as a page does: A sets entry 2; B sets entry 3 and takes entry 9 out.
    a.set({ flags: flags({ 1: true, 9: true, 2: true }) });
    await a.flush();
    b.set({ flags: flags({ 1: true, 3: false }) });
    await b.flush();
    // B's first write named the file it read and was not taken; it read again and wrote its two changes into what A wrote.
    assert.deepEqual([asked(w), w.holds().flags], [["1:taken", "1:not", "2:taken"], { 1: true, 2: true, 3: false }]);
    // B is told what it has now, and holds nothing more to write.
    assert.deepEqual([told, b.unwritten, b.state, b.notice], [[{ 1: true, 3: false }, { 1: true, 2: true, 3: false }], false, { kind: "own" }, undefined]);
});

test("a map this page set to none is none where the other writer left nothing in it, and the other writer's entries where it did", async () => {
    const w = world();
    w.put(plainOf({ look: 0, flags: flags({ 1: true }) }));
    const [a, b, c] = [device(w).open(), device(w).open(), device(w).open()];
    await a.load();
    await b.load();
    await c.load();
    a.set({ look: 1 });
    await a.flush();
    b.set({ flags: null });
    await b.flush();
    assert.deepEqual([w.holds(), Kept.decode(w.file.bytes.slice(1)).flags], [{ look: 1, note: null, flags: null }, null]);
    // A, who read the first file, adds an entry: B's taking out of entry 1 stands, and A's entry is there.
    a.set({ flags: flags({ 1: true, 2: true }) });
    await a.flush();
    assert.deepEqual(w.holds().flags, { 2: true });
    // C, who read the first file too, sets the map to none: its entry 1 is taken out (it is out already), and A's entry is A's.
    c.set({ flags: null });
    await c.flush();
    assert.deepEqual([w.holds().flags, shape(c.get()).flags, c.unwritten], [{ 2: true }, { 2: true }, false]);
});

test("two writers who change the same member: the later write wins, and nothing else is lost", async () => {
    const w = world();
    w.put(plainOf({ look: 0, flags: flags({ 1: true }) }));
    const [a, b] = [device(w).open(), device(w).open()];
    await a.load();
    await b.load();
    a.set({ look: 1, note: "from a", flags: flags({ 1: false }) });
    await a.flush();
    b.set({ look: 2, flags: flags({ 1: true, 4: true }) });
    // (B's entry 1 is as B read it: B did not change it, so A's word for it stands.)
    await b.flush();
    assert.deepEqual(w.holds(), { look: 2, note: "from a", flags: { 1: false, 4: true } });
    // The same entry changed by both: the later write's.
    a.set({ flags: flags({ 1: true }) });
    await a.flush();
    assert.deepEqual([w.holds().flags, asked(w).slice(-2)], [{ 1: true, 4: true }, ["2:not", "3:taken"]]);
});

test("a member that is not named as a map is changed as a whole", async () => {
    const w = world();
    w.put(plainOf({ flags: flags({ 1: true }) }));
    const [a, b] = [device(w).open(), device(w).open({ entries: {} })];
    await a.load();
    await b.load();
    a.set({ flags: flags({ 1: true, 2: true }) });
    await a.flush();
    b.set({ flags: flags({ 1: true, 3: true }) });
    await b.flush();
    assert.deepEqual(w.holds().flags, { 1: true, 3: true });
});

test("where the other writer already wrote what this page changed, nothing is left to write", async () => {
    const w = world();
    const [a, b] = [device(w).open(), device(w).open()];
    await a.load();
    await b.load();
    a.set({ look: 2, note: "a" });
    await a.flush();
    b.set({ look: 2 });
    await b.flush();
    // B's one write was not taken; what it read then already says its look, and it writes nothing more.
    assert.deepEqual([asked(w), w.holds(), shape(b.get()), b.unwritten, w.made], [["none:taken", "none:not"], { look: 2, note: "a", flags: null }, { look: 2, note: "a", flags: null }, false, 1]);
});

test("outrun three times: the person is told, the change is let go and nothing was written", async () => {
    const w = world();
    w.put(plainOf({ note: "0" }));
    const d = device(w);
    const s = d.open();
    await s.load();
    // Before each of this page's writes somebody else writes the file.
    w.meanwhile = ["1", "2", "3"].map((note) => () => w.put(plainOf({ note })));
    const watched = [];
    s.watch(() => watched.push(s.notice?.kind ?? "none"));
    s.set({ look: 2 });
    await s.flush();
    assert.deepEqual([asked(w), SETTINGS_WRITES_MOST, s.notice, w.holds()], [["1:not", "2:not", "3:not"], 3, { kind: "outrun", writes: 3 }, { look: null, note: "3", flags: null }]);
    // What the page has is what it read last (after the second write that was not taken), with no change of its own; one read after each of the first two writes.
    assert.deepEqual([shape(s.get()), s.unwritten, w.reads, d.copy.mine, watched.at(-1)], [{ look: null, note: "2", flags: null }, false, 3, null, "outrun"]);
    // The next change is another change: the word about the last one goes, and it is written (after one read more, since the file is not what was read last).
    s.set({ look: 1 });
    assert.equal(s.notice, undefined);
    await s.flush();
    assert.deepEqual([w.holds(), asked(w).slice(3)], [{ look: 1, note: "3", flags: null }, ["3:not", "4:taken"]]);
});

test("the three writes are counted for one change: a write that was taken begins the count again", async () => {
    const w = world();
    w.put(plainOf({ note: "0" }));
    const s = device(w).open();
    await s.load();
    const other = (note) => () => w.put(plainOf({ ...Kept.decode(w.file.bytes.slice(1)), note }));
    // Not taken once; then taken, and a second change is made while that write is on its way; that one is not taken twice, then taken.
    w.meanwhile = [other("1"), () => void s.set({ look: 2 }), other("2"), other("3")];
    s.set({ flags: flags({ 1: true }) });
    await s.flush();
    assert.deepEqual([asked(w), s.notice, w.holds(), s.unwritten], [["1:not", "2:taken", "3:not", "4:not", "5:taken"], undefined, { look: 2, note: "3", flags: { 1: true } }, false]);
});

test("a later build's record is shown as far as this build knows it and is not changed: nothing is written", async () => {
    const w = world();
    const theirs = Grown.encodeChecked({ ...none(), look: 2, more: 9 });
    w.put(theirs);
    const d = device(w);
    const s = d.open();
    assert.deepEqual([await s.load(), s.state, shape(s.get()).look], [true, { kind: "later" }, 2]);
    const told = [];
    s.subscribe((value) => told.push(value.look));
    const set = s.set({ look: 1 });
    await s.flush();
    assert.deepEqual([set, shape(s.get()).look, told, s.unwritten, d.timers.length, w.asked, w.file.bytes], [{ ok: false, refused: { kind: "later" } }, 2, [], false, 0, [], sealed(theirs)]);
    // The device's copy is the later build's bytes as they were read: the next page shows the same, off, before any file is read.
    const next = d.open();
    assert.deepEqual([d.copy, next.state, shape(next.get()).look, next.set({ look: 1 }).ok], [{ id: idOf(1), read: theirs, mine: null }, { kind: "later" }, 2, false]);
});

test("a change that meets a later build's record at the second read is let go: nothing is written over it", async () => {
    const w = world();
    const s = device(w).open();
    await s.load();
    const theirs = Grown.encodeChecked({ ...none(), look: 2, more: 9 });
    w.meanwhile = [() => w.put(theirs)];
    s.set({ note: "mine" });
    await s.flush();
    assert.deepEqual([asked(w), w.file.bytes, s.state, shape(s.get()), s.unwritten], [["none:not"], sealed(theirs), { kind: "later" }, { look: 2, note: null, flags: null }, false]);
});

test("what is no record of this build's is not shown and nothing is written over it; it is said by its kind", async () => {
    const w = world();
    const another = Kept.encodeChecked({ ...none(), v: 2, look: 2 });
    w.put(another);
    const d = device(w);
    d.copy = { id: idOf(7), read: plainOf({ look: 1 }), mine: null };
    const s = d.open();
    // (The first picture is the copy's.)
    assert.equal(shape(s.get()).look, 1);
    const refused = { kind: "refused", refused: { kind: "version", found: 2, known: 1 } };
    assert.deepEqual([await s.load(), s.state, shape(s.get()), d.copy], [true, refused, shape(none()), { id: null, read: null, mine: null }]);
    assert.deepEqual([s.set({ look: 0 }), s.unwritten, d.timers.length], [{ ok: false, refused: refused.refused }, false, 0]);
    await s.flush();
    assert.deepEqual([w.asked, w.file.bytes], [[], sealed(another)]);
    // Bytes that are no record at all: psio's word, as a kind of its own.
    w.put(Uint8Array.of(1, 2, 3));
    assert.deepEqual([await s.load(), s.state.kind === "refused" && s.state.refused.kind], [true, "pssz"]);
    // Once the file is this build's again it is shown and changed as ever.
    w.put(plainOf({ look: 2 }));
    assert.deepEqual([await s.load(), s.state, shape(s.get()).look, s.set({ look: 0 }).ok], [true, { kind: "own" }, 2, true]);
});

test("a change that meets what is no record at the second read is let go: nothing is written over it", async () => {
    const w = world();
    const s = device(w).open();
    await s.load();
    const another = Kept.encodeChecked({ ...none(), v: 2 });
    w.meanwhile = [() => w.put(another)];
    s.set({ note: "mine" });
    await s.flush();
    assert.deepEqual([asked(w), w.file.bytes, s.state.kind, shape(s.get()), s.unwritten], [["none:not"], sealed(another), "refused", shape(none()), false]);
});

test("a locked vault or a store that is away never stops the page: the copy stands, a change is kept on the device and written when it can be", async () => {
    const w = world();
    w.put(plainOf({ look: 1 }));
    const d = device(w);
    const s = d.open();
    await s.load();
    w.put(plainOf({ look: 2 }));
    w.locked = true;
    assert.deepEqual([await s.load(), shape(s.get()).look, s.state], [false, 1, { kind: "own" }]);
    w.locked = false;
    w.away = true;
    s.set({ note: "kept" });
    assert.deepEqual([await s.load(), s.unwritten, d.copy], [false, true, { id: idOf(1), read: plainOf({ look: 1 }), mine: plainOf({ look: 1, note: "kept" }) }]);
    // A write that fails is said to whoever asked for it, and the change waits.
    w.away = false;
    w.locked = true;
    await assert.rejects(s.flush(), /locked/);
    assert.deepEqual([s.unwritten, w.asked], [true, []]);
    // The next page of the device has the change at once, and writes it into what the file holds by then.
    w.locked = false;
    const next = d.open();
    assert.deepEqual([shape(next.get()), next.unwritten], [{ look: 1, note: "kept", flags: null }, true]);
    assert.deepEqual([await next.load(), w.holds(), next.unwritten, asked(w)], [true, { look: 2, note: "kept", flags: null }, false, ["2:taken"]]);
});

test("the device's copy: bytes that are no record are as no copy, and a change is taken only over the record it was made from", () => {
    const w = world();
    const d = device(w);
    d.copy = { id: idOf(3), read: Uint8Array.of(9, 9, 9), mine: plainOf({ look: 2 }) };
    const s = d.open();
    assert.deepEqual([shape(s.get()), s.unwritten, s.state], [shape(none()), false, { kind: "own" }]);
    // A change with no file read before it is the device's own from before there was a file.
    d.copy = { id: null, read: null, mine: plainOf({ look: 2 }) };
    const from = d.open();
    assert.deepEqual([shape(from.get()).look, from.unwritten], [2, true]);
    // What is handed in as the record with nothing set is a record of this build's, or nothing is opened.
    assert.throws(() => device(w).open({ none: () => ({ ...none(), v: 2 }) }), /the record with nothing set is no record/);
    // A copy that throws is no copy.
    const broken = openSettingsRecord({ record: kept, none, copy: { read: () => { throw new Error("no storage"); }, write: () => { throw new Error("no storage"); } } });
    assert.deepEqual([shape(broken.get()), broken.set({ look: 1 }).ok, shape(broken.get()).look], [shape(none()), true, 1]);
});

test("a change whose record has no bytes is refused and changes nothing; so is what the other writer's record cannot take", async () => {
    const w = world();
    w.put(plainOf({ flags: flags({ 1: true, 2: true }) }));
    const [a, d] = [device(w).open(), device(w)];
    const b = d.open();
    await a.load();
    await b.load();
    // Five flags where the record takes four: psio's refusal, and nothing was changed or kept.
    const five = b.set({ flags: flags({ 1: true, 2: true, 3: true, 4: true, 5: true }) });
    assert.deepEqual([five.ok || five.refused.kind, shape(b.get()).flags, b.unwritten, d.timers.length, d.copy.mine], ["pssz", { 1: true, 2: true }, false, 0, null]);
    // A fills the record; B, who read before that, adds one more: with A's it would be five.
    a.set({ flags: flags({ 1: true, 2: true, 3: true, 4: true }) });
    await a.flush();
    b.set({ flags: flags({ 1: true, 2: true, 5: true }) });
    await b.flush();
    assert.deepEqual([b.notice?.kind, b.notice?.kind === "not-saved" && b.notice.refused.kind, shape(b.get()).flags, b.unwritten], ["not-saved", "pssz", { 1: true, 2: true, 3: true, 4: true }, false]);
    assert.deepEqual([asked(w), w.holds().flags], [["1:taken", "1:not"], { 1: true, 2: true, 3: true, 4: true }]);
});

test("with no vault or no store the record is the device's alone: kept, never loaded, never written", async () => {
    const w = world();
    const d = device(w);
    const s = d.open({ seal: undefined });
    assert.deepEqual([s.remote, await s.load(), s.set({ look: 2 }).ok, d.timers.length, s.unwritten], [false, false, true, 0, true]);
    await s.flush();
    assert.deepEqual([w.reads, w.asked, d.copy], [0, [], { id: null, read: null, mine: plainOf({ look: 2 }) }]);
    assert.equal(d.open({ store: undefined }).remote, false);
});

test("a change made while a write is on its way is written next, over what that write made", async () => {
    const w = world();
    const d = device(w);
    const s = d.open();
    await s.load();
    const watched = [];
    s.watch(() => watched.push(s.unwritten));
    w.meanwhile = [() => void s.set({ note: "then" })];
    s.set({ look: 1 });
    await s.flush();
    assert.deepEqual([asked(w), w.holds(), s.unwritten, watched], [["none:taken", "1:taken"], { look: 1, note: "then", flags: null }, false, [true, true, true, false]]);
});

test("a first change on a page that has not read the file yet waits for the read, and goes into what the file holds", async () => {
    const w = world();
    w.put(plainOf({ note: "theirs" }));
    const d = device(w);
    const s = d.open();
    s.set({ look: 2 });
    d.timers.shift()();
    await s.flush();
    assert.deepEqual([asked(w), w.holds(), w.reads], [["1:taken"], { look: 2, note: "theirs", flags: null }, 1]);
    // A listener that stops is told no more; one that throws stops nobody else.
    const told = [];
    const stop = s.subscribe(() => told.push("a"));
    s.subscribe(() => {
        throw new Error("a listener's own");
    });
    s.subscribe(() => told.push("b"));
    const seen = [];
    const unwatch = s.watch(() => seen.push(1));
    stop();
    unwatch();
    const error = console.error;
    console.error = () => undefined;
    try {
        s.set({ look: 0 });
    } finally {
        console.error = error;
    }
    assert.deepEqual([told, seen], [["b"], []]);
});

// TWO PLAYS OF A PERSON'S TWO DEVICES, as a person meets them: each is the two things above together (a write that
// was not taken, after a write the store refused, and after a burst).
const twoDevices = async () => {
    const w = world();
    w.put(plainOf({ look: 0, flags: flags({ 1: true }) }));
    const [phone, laptop] = [device(w), device(w)];
    const [onPhone, onLaptop] = [phone.open(), laptop.open()];
    await onPhone.load();
    await onLaptop.load();
    return { w, phone, onPhone, onLaptop };
};

test("a write the store refused, then the other device writes: when this page writes again its change goes beside the other's, not over it", async () => {
    const { w, onPhone, onLaptop } = await twoDevices();
    w.away = true;
    onPhone.set({ look: 1 });
    await assert.rejects(onPhone.flush(), /away/);
    w.away = false;
    onLaptop.set({ note: "laptop" });
    await onLaptop.flush();
    await onPhone.flush();
    // The phone's write named the file it had read, was not taken, and went into what the laptop wrote.
    const both = { look: 1, note: "laptop", flags: { 1: true } };
    assert.deepEqual([asked(w), w.holds(), shape(onPhone.get()), onPhone.unwritten, onPhone.notice], [["1:taken", "1:not", "2:taken"], both, both, false, undefined]);
    // The laptop shows both after its next read, and has nothing to write.
    assert.deepEqual([await onLaptop.load(), shape(onLaptop.get()), onLaptop.unwritten, w.asked.length], [true, both, false, 3]);
});

test("a burst of changes on one device while the other writes in the middle of it: the burst's last choice and the other's change are both kept", async () => {
    const { w, phone, onPhone, onLaptop } = await twoDevices();
    onPhone.set({ look: 1 });
    onPhone.set({ look: 2 });
    onLaptop.set({ note: "laptop" });
    await onLaptop.flush();
    // (The laptop's write was waited for: by then the phone had asked the store for nothing, and one write of its own waits.)
    assert.deepEqual([asked(w), w.reads, phone.timers.length], [["1:taken"], 2, 1]);
    onPhone.set({ look: 1 });
    assert.equal(phone.timers.length, 1);
    phone.timers.shift()();
    await onPhone.flush();
    const both = { look: 1, note: "laptop", flags: { 1: true } };
    assert.deepEqual([asked(w), w.holds(), shape(onPhone.get()), onPhone.unwritten], [["1:taken", "1:not", "2:taken"], both, both, false]);
});

// STARTING ANEW, by the person, over what is no record.
const NOT_VALID = Uint8Array.of(1, 2, 3);
/** A page that has read a file that is no record: what it shows, and the file as it was read (id 1). */
const refusedPage = async (bytes = NOT_VALID) => {
    const w = world();
    w.put(bytes);
    const d = device(w);
    const s = d.open();
    await s.load();
    return { w, d, s };
};

test("what is no record is started anew by the person: the record with nothing set is written, naming the file that was read, and is this build's from then", async () => {
    const { w, d, s } = await refusedPage();
    const told = [];
    let watched = 0;
    s.subscribe((value) => told.push(shape(value)));
    s.watch(() => watched++);
    assert.deepEqual([s.state.kind, settingsAnewOffered(s.state), w.asked], ["refused", true, []]);
    assert.deepEqual([await s.anew(), asked(w), w.holds(), s.state, s.unwritten, s.notice], ["written", ["1:taken"], shape(none()), { kind: "own" }, false, undefined]);
    // Whoever listens is told, and the device's copy is the new file's: read at the id the write answered.
    assert.deepEqual([told, watched, d.copy], [[shape(none())], 1, { id: idOf(2), read: plainOf({}), mine: null }]);
    // From then it is changed as ever: the next write names the new file.
    assert.equal(s.set({ look: 2 }).ok, true);
    await s.flush();
    assert.deepEqual([asked(w), w.holds().look], [["1:taken", "2:taken"], 2]);
    // Once it is this build's there is nothing to start anew: nobody is asked anything.
    assert.deepEqual([await s.anew(), w.asked.length, w.holds().look], ["not-offered", 2, 2]);
});

test("started anew while somebody else wrote: nothing is written over theirs, and what is there now is shown", async () => {
    // Another writer's record of this build's.
    const one = await refusedPage();
    one.w.meanwhile = [() => one.w.put(plainOf({ look: 2 }))];
    assert.deepEqual([await one.s.anew(), asked(one.w), one.w.holds().look, one.s.state, shape(one.s.get()).look, one.w.reads], ["changed", ["1:not"], 2, { kind: "own" }, 2, 2]);
    assert.deepEqual(one.d.copy, { id: idOf(2), read: plainOf({ look: 2 }), mine: null });
    // A later build's record: shown, and not to be changed or started anew.
    const two = await refusedPage();
    const theirs = Grown.encodeChecked({ ...none(), look: 1, more: 9 });
    two.w.meanwhile = [() => two.w.put(theirs)];
    assert.deepEqual([await two.s.anew(), two.w.file.bytes, two.s.state, shape(two.s.get()).look], ["changed", sealed(theirs), { kind: "later" }, 1]);
    assert.deepEqual([await two.s.anew(), asked(two.w)], ["not-offered", ["1:not"]]);
    // What is no record again, under another id: still refused, and the next press names THAT file.
    const three = await refusedPage();
    three.w.meanwhile = [() => three.w.put(Uint8Array.of(4, 5))];
    assert.deepEqual([await three.s.anew(), three.s.state.kind, three.w.file.bytes], ["changed", "refused", sealed(Uint8Array.of(4, 5))]);
    assert.deepEqual([await three.s.anew(), asked(three.w), three.w.holds()], ["written", ["1:not", "2:taken"], shape(none())]);
    // The file is gone: there is none, and nothing is written to make one.
    const four = await refusedPage();
    four.w.meanwhile = [() => void (four.w.file = null)];
    assert.deepEqual([await four.s.anew(), four.w.file, four.s.state, asked(four.w)], ["changed", null, { kind: "own" }, ["1:not"]]);
});

test("starting anew is not offered over what may be a later build's, and asks nobody anything there", async () => {
    const offered = (refused) => settingsAnewOffered({ kind: "refused", refused });
    assert.deepEqual(
        [offered({ kind: "pssz", why: "x" }), offered({ kind: "version", found: 0, known: 1 }), offered({ kind: "version", found: 2, known: 1 }), offered({ kind: "too-large", bytes: 300, most: 255 }), settingsAnewOffered({ kind: "later" }), settingsAnewOffered({ kind: "own" })],
        [true, true, false, false, false, false],
    );
    // A version above this build's; more bytes than its cap; a record a later build wrote; this build's own.
    for (const bytes of [Kept.encodeChecked({ ...none(), v: 2 }), new Uint8Array(300), Grown.encodeChecked({ ...none(), more: 1 }), plainOf({ look: 1 })]) {
        const { w, s } = await refusedPage(bytes);
        const was = w.file;
        assert.deepEqual([await s.anew(), w.asked, w.file, w.reads], ["not-offered", [], was, 1]);
    }
    // Before the file was read there is nothing it could name: it is not read for this, and nothing is written.
    const w = world();
    w.put(NOT_VALID);
    const unread = device(w).open();
    assert.deepEqual([await unread.anew(), w.asked, w.reads], ["not-offered", [], 0]);
});

test("starting anew where the vault or the store cannot be reached is said to whoever asked, and the file stays refused", async () => {
    const { w, s } = await refusedPage();
    w.locked = true;
    await assert.rejects(s.anew(), /locked/);
    w.locked = false;
    w.away = true;
    await assert.rejects(s.anew(), /away/);
    w.away = false;
    assert.deepEqual([s.state.kind, w.asked, w.file.bytes], ["refused", [], sealed(NOT_VALID)]);
    // The next press goes through, naming the same file.
    assert.deepEqual([await s.anew(), asked(w)], ["written", ["1:taken"]]);
});
