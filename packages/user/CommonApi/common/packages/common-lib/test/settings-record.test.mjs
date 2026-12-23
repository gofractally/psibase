// A person's settings as one typed packed record (src/settings-record.ts): the size rule on the way in and on the
// way out, the version, the word about what a later build wrote, the one way from a record that was read to a
// record that is written, and what a record must be to be declared one. THE RULES ARE RUST'S
// (rust/psibase_client_plugin/src/settings.rs), and these are that crate's own cases (tests/settings.rs), record
// by record, as psio's typed definitions declare them.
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
const { settingsRefusedWords, settingsRecord } = await import("../src/settings-record.ts");
const { enumeration, field, i8, list, map, optional, rawString, record, u8, u16, u32, variant } = psio;

/** A text of at most `max` bytes, where set (no `max`: of any length). */
const text = (max) => field(optional(rawString), { utf8: true, ...(max === undefined ? {} : { max }) });

/** What a first build keeps. Packed it is 6 bytes, the tag and the note. */
const First = record("First", { v: u8, tag: text(8), note: text(100) }, { maxDynamicData: 64 });
const first = settingsRecord(psio, First, 1);
/** The same record as a LATER build declares it: one more member, at the end. */
const Grown = record("First", { v: u8, tag: text(8), note: text(100), more: optional(u32) }, { maxDynamicData: 64 });
const grown = settingsRecord(psio, Grown, 1);
/** `First` with room past its cap: the same packed layout (a cap of the same width), so its bytes are what `First`'s would be past the cap. */
const Roomy = record("First", { v: u8, tag: text(8), note: text(100) }, { maxDynamicData: 255 });
/** A record of the width of an app's real one (a cap past 255), whose members' bounds allow far more than its cap. */
const Wide = record("Wide", { v: u8, much: text(70000), tag: text(8) }, { maxDynamicData: 1024 });
const wide = settingsRecord(psio, Wide, 1);

/** A record with a note of `length` bytes: 6 bytes and the note. */
const noted = (length, v = 1) => ({ v, tag: null, note: "n".repeat(length) });

/** What `get` gives of bytes, as a test compares it: what is shown and whether a later build wrote more, or the refusal. */
const read = (kept, plain) => {
    const got = kept.get(plain);
    return got.ok ? { shown: got.value.shown, later: got.value.later } : got.refused;
};
/** What `set` gives of a record: its bytes, or the refusal. */
const written = (kept, value) => {
    const set = kept.set(value);
    return set.ok ? set.value : set.refused;
};
/** psio's own word for a value it does not write. */
const psiosWord = (type, value) => {
    try {
        type.encodeChecked(value);
    } catch (error) {
        return error.message;
    }
    return undefined;
};

test("the most is the cap a record declares, and not the size of today's members", () => {
    // A record whose members, all set, take far less than its cap; and the same as a later build declares it, with
    // a member that takes more.
    const Small = record("Small", { v: u8, flag: optional(u8) }, { maxDynamicData: 64 });
    const SmallGrown = record("Small", { v: u8, flag: optional(u8), note: text(40) }, { maxDynamicData: 64 });
    const small = settingsRecord(psio, Small, 1);
    const mine = { v: 1, flag: 2 };
    // All of `Small` set is a few bytes, and its most is its cap all the same...
    const size = written(small, mine).length;
    assert.deepEqual([small.most, size <= 8], [64, true], `${size} bytes`);
    // ...so what a later build wrote, with a member past that size, is read and shown, and told to be a later build's.
    const theirs = SmallGrown.encodeChecked({ v: 1, flag: 2, note: "n".repeat(40) });
    assert.deepEqual(read(small, theirs), { shown: mine, later: true });
});

test("more bytes than the most are refused before one of them is read", () => {
    // A frame of the record's own layout that is one byte past the most, and bytes that are no frame at all: both
    // are refused for their size.
    const framed = Roomy.encodeChecked(noted(59));
    for (const past of [framed, new Uint8Array(first.most + 1).fill(0xff)]) assert.deepEqual(read(first, past), { kind: "too-large", bytes: 65, most: 64 });
    // UNREAD: nothing but their length is asked of bytes that are refused for it.
    const asked = new Set();
    const watched = new Proxy(new Uint8Array(65), {
        get: (_bytes, what) => {
            asked.add(what);
            if (what === "length") return 65;
            throw new Error(`${String(what)} of the bytes was read`);
        },
    });
    assert.deepEqual(read(first, watched), { kind: "too-large", bytes: 65, most: 64 });
    assert.deepEqual([...asked], ["length"]);
    // Within the most, bytes that are no record are psio's to refuse: that refusal is not the size's and not the
    // version's. So are no bytes.
    for (const noRecord of [new Uint8Array(first.most).fill(0xff), new Uint8Array(0)]) assert.equal(read(first, noRecord).kind, "pssz");
});

test("a record of exactly the most is written and read back", () => {
    const plain = written(first, noted(58));
    assert.deepEqual([plain.length, read(first, plain)], [first.most, { shown: noted(58), later: false }]);
});

test("a record past its cap is refused in psio's word, and nothing is written", () => {
    assert.deepEqual(first.set(noted(59)), { ok: false, refused: { kind: "pssz", why: psiosWord(First, noted(59)) } });
});

test("a record past 65,535 bytes is refused the same, and nothing is thrown", () => {
    assert.equal(written(wide, { v: 1, much: "m".repeat(66_000), tag: "last" }).kind, "pssz");
});

test("what is thrown and is not psio's refusal is not made one", () => {
    // (A type whose writer has a defect: psio's own in all but that.)
    const defect = { name: First.name, width: First.width, schema: First.schema, validate: (bytes) => First.validate(bytes), decode: (bytes) => First.decode(bytes) };
    defect.encodeChecked = () => {
        throw new RangeError("a defect");
    };
    assert.throws(() => settingsRecord(psio, defect, 1).set(noted(1)), RangeError);
});

test("what a declaration does not allow is psio's refusal too", () => {
    // A tag past its bound, in a record well within its most.
    const tagged = { v: 1, tag: "too long.", note: null };
    assert.deepEqual(first.set(tagged), { ok: false, refused: { kind: "pssz", why: psiosWord(First, tagged) } });
    // ON THE WAY IN TOO: bytes of this build's `v` that hold such a tag (a declaration without the bound wrote them)
    // are no record, in psio's word.
    const loose = record("First", { v: u8, tag: text(), note: text(100) }, { maxDynamicData: 64 }).encodeChecked(tagged);
    assert.deepEqual(read(first, loose), { kind: "pssz", why: First.validate(loose).error.message });
});

test("a record of another version is neither read nor written", () => {
    // Bytes of the next version, and of version 0, whatever else they hold.
    for (const found of [2, 0]) {
        const theirs = First.encodeChecked({ v: found, tag: null, note: "theirs" });
        assert.deepEqual(read(first, theirs), { kind: "version", found, known: 1 });
    }
    // And no record of another version is written: not the next, and not version 0.
    assert.deepEqual(written(first, noted(4, 2)), { kind: "version", found: 2, known: 1 });
    assert.deepEqual(written(first, { v: 0, tag: null, note: null }), { kind: "version", found: 0, known: 1 });
    // The version is judged before psio is asked: another version's record that psio would not write either.
    assert.deepEqual(written(first, { v: 2, tag: "too long.", note: null }), { kind: "version", found: 2, known: 1 });
    // (A `v` that is no number at all is no version: psio refuses the record.)
    assert.equal(written(first, { tag: null, note: null }).kind, "pssz");
});

test("bytes that break the frame are psio's refusal, whatever stands where the v would", () => {
    // One byte of members, which is the `v`: another version's record.
    assert.deepEqual(read(first, Uint8Array.of(1, 2)), { kind: "version", found: 2, known: 1 });
    // Two bytes of members, a `v` of 2 and a slot that is no offset: no record at all, and so not version 2's. The
    // word is psio's, of the frame.
    const broken = Uint8Array.of(2, 2, 7);
    assert.deepEqual(read(first, broken), { kind: "pssz", why: First.validate(broken).error.message });
});

test("under a raised cap and a new v an older build says another version, or too large", () => {
    // `First` under a cap raised together with a new `v`, as a later build declares it.
    const Raised = record("First", { v: u8, tag: text(), note: text() }, { maxDynamicData: 128 });
    const theirs = (length) => Raised.encodeChecked(noted(length, 2));
    // What still fits the older build's own cap is another version's...
    assert.deepEqual([theirs(58).length, read(first, theirs(58))], [first.most, { kind: "version", found: 2, known: 1 }]);
    // ...and one byte more is too large to it: the size is judged first.
    assert.deepEqual(read(first, theirs(59)), { kind: "too-large", bytes: 65, most: 64 });
});

/** `First` under a cap of the next class: two bytes for its header and each offset, where `First` has one. (A record of its own too: what reads the class after it.) */
const NextClass = record("First", { v: u8, tag: text(), note: text() }, { maxDynamicData: 256 });
const nextClass = settingsRecord(psio, NextClass, 2);
/** `NextClass` under a cap of the class after its own: four bytes. */
const ClassAfter = record("First", { v: u8, tag: text(), note: text() }, { maxDynamicData: 65_536 });
const classAfter = settingsRecord(psio, ClassAfter, 2);

test("under a cap of the next class the older build does not read the writer's v", () => {
    // Every `v` from 1 to 5, with nothing set, the tag, the note, and both.
    const fillings = [
        [null, null],
        ["t", null],
        [null, "n"],
        ["t", "n"],
    ];
    for (let v = 1; v <= 5; v++) {
        for (const [tag, note] of fillings) {
            // FROM ONE BYTE TO TWO: psio refuses the frame the older build makes of the bytes, but for one. `v` 3
            // with the slot of the first optional member alone is a frame to it, and the `v` it reads there is the
            // upper half of the header: 0.
            const answer = read(first, NextClass.encodeChecked({ v, tag, note }));
            if (v === 3 && tag === "t" && note === null) assert.deepEqual(answer, { kind: "version", found: 0, known: 1 });
            else assert.equal(answer.kind, "pssz", `${v} ${tag} ${note}`);
            // FROM TWO BYTES TO FOUR: none is a frame.
            assert.equal(read(nextClass, ClassAfter.encodeChecked({ v, tag, note })).kind, "pssz", `${v} ${tag} ${note}`);
        }
    }
});

test("a record of each class is read by the v of its own class", () => {
    // One byte, two bytes and four for the header: each record reads its own bytes, and says of the next version's
    // that they are another version's.
    for (const [kept, type, width] of [
        [first, First, 1],
        [nextClass, NextClass, 2],
        [classAfter, ClassAfter, 4],
    ]) {
        const mine = { v: kept.v, tag: "t", note: "mine" };
        assert.deepEqual([type.width, read(kept, written(kept, mine))], [width, { shown: mine, later: false }]);
        assert.deepEqual(read(kept, type.encodeChecked({ ...mine, v: kept.v + 1 })), { kind: "version", found: kept.v + 1, known: kept.v });
    }
});

test("a refusal is a few plain words with its numbers in decimal", () => {
    assert.deepEqual(
        [
            settingsRefusedWords({ kind: "too-large", bytes: 16257, most: 16256 }),
            settingsRefusedWords({ kind: "version", found: 2, known: 1 }),
            settingsRefusedWords({ kind: "version", found: 0, known: 1 }),
            // (psio's refusal carries psio's own words, whatever they are.)
            settingsRefusedWords({ kind: "pssz", why: "psio's words" }),
            settingsRefusedWords({ kind: "later" }),
        ],
        [
            "too large (16257 bytes; at most 16256)",
            "written by a newer version (2; this one knows 1)",
            "written by another version (0; this one knows 1)",
            "not valid (psio's words)",
            "written by a later build (it holds more than this one knows)",
        ],
    );
});

/** A record inside the record: alone, in a list, as what one case of a variant holds, and as what a map holds for a key. */
const Inner = record("Inner", { a: u8, b: optional(u8) }, { maxDynamicData: 16 });
const Place = variant({ Bare: u8, Boxed: Inner });

test("a new case of a variant is no record under the same version, and another build's under the next", () => {
    // A record with an enum and a variant; and the same as a later build declares it, with ONE MORE CASE of each.
    const Styled = record("Styled", { v: u8, style: optional(enumeration(u8, { Plain: 0, Bold: 1 })), place: optional(Place) }, { maxDynamicData: 64 });
    const StyledGrown = record("Styled", { v: u8, style: optional(enumeration(u8, { Plain: 0, Bold: 1, Faint: 2 })), place: optional(variant({ Bare: u8, Boxed: Inner, Named: u8 })) }, { maxDynamicData: 64 });
    const styled = settingsRecord(psio, Styled, 1);
    const FAINT = 2;
    const placed = (v) => StyledGrown.encodeChecked({ v, style: null, place: { type: "Named", value: 7 } });
    // THE SAME `v`: this build cannot skip a case it does not know, and the bytes are no record to it. Only psio's
    // refusal can say so.
    assert.equal(read(styled, placed(1)).kind, "pssz");
    // THE NEXT `v`: another build's record, by its version, with the case never looked at. (The enum's too.)
    for (const another of [placed(2), StyledGrown.encodeChecked({ v: 2, style: FAINT, place: null })]) assert.deepEqual(read(styled, another), { kind: "version", found: 2, known: 1 });
    // The cases this build knows read as its own, from the later build's declaration too.
    const mine = { v: 1, style: 1, place: { type: "Boxed", value: { a: 1, b: null } } };
    assert.deepEqual(read(styled, StyledGrown.encodeChecked(mine)), { shown: mine, later: false });
});

test("an enum's number that names no case is the record's own to refuse, both ways, as psio's refusal", () => {
    // psio's JavaScript reads and writes an enum as its number, whichever; the record says which numbers name a case.
    const Styled = record("Styled", { v: u8, style: optional(enumeration(u8, { Plain: 0, Bold: 1 })), more: optional(u8) }, { maxDynamicData: 64 });
    const StyledGrown = record("Styled", { v: u8, style: optional(enumeration(u8, { Plain: 0, Bold: 1 })), more: optional(u8), yet: optional(u8) }, { maxDynamicData: 64 });
    const NO_CASE = "pssz: value is not an enumerator";
    const closed = settingsRecord(psio, Styled, 1, (record) => (record.style === null || record.style === 0 || record.style === 1 ? undefined : NO_CASE));
    const refused = { kind: "pssz", why: NO_CASE };
    // A case the record names, and no case at all: read and written as ever.
    for (const fine of [{ v: 1, style: 1, more: 7 }, { v: 1, style: null, more: null }]) assert.deepEqual([read(closed, Styled.encodeChecked(fine)), written(closed, fine)], [{ shown: fine, later: false }, Styled.encodeChecked(fine)]);
    // A number that names none: psio packs it and reads it; the record refuses the bytes and the record, in the words it was handed.
    const none = { v: 1, style: 2, more: 7 };
    assert.deepEqual([read(closed, Styled.encodeChecked(none)), written(closed, none)], [refused, refused]);
    // In a later build's record too: it is no record, so nothing of it is shown.
    assert.deepEqual(read(closed, StyledGrown.encodeChecked({ ...none, yet: 1 })), refused);
    // ANOTHER VERSION'S RECORD IS ANOTHER VERSION'S FIRST: its numbers are not this build's to judge.
    const theirs = { v: 2, style: 2, more: null };
    assert.deepEqual([read(closed, Styled.encodeChecked(theirs)), written(closed, theirs)], [{ kind: "version", found: 2, known: 1 }, { kind: "version", found: 2, known: 1 }]);
});

test("what a later build wrote is read and told, and cannot be written back", () => {
    const mine = { v: 1, tag: null, note: "mine" };
    const theirs = written(grown, { ...mine, more: 7 });
    // This build reads what it knows and says there is more...
    const got = first.get(theirs);
    assert.deepEqual(read(first, theirs), { shown: mine, later: true });
    // ...and there is no record to write back: not by asking for it, and not by handing in what was lent.
    assert.deepEqual(got.value.known(), { ok: false, refused: { kind: "later" } });
    assert.deepEqual(first.set(got.value.shown), { ok: false, refused: { kind: "later" } });
    // Nothing later, nothing told, and the record is the caller's to change and write: this build's own bytes, and
    // a later build's whose new member is not set (they are the same bytes).
    const unset = written(grown, { ...mine, more: null });
    assert.deepEqual(unset, written(first, mine));
    for (const plain of [written(first, mine), unset]) {
        assert.deepEqual(read(first, plain), { shown: mine, later: false });
        const known = first.get(plain).value.known();
        assert.equal(known.ok, true);
        known.value.tag = "new";
        assert.deepEqual(read(first, written(first, known.value)), { shown: { ...mine, tag: "new" }, later: false });
    }
});

// WHAT THE DOC OF `SettingsGot` WARNS OF: a copy of what was lent is the caller's own record, `set` takes it, and what is
// written has lost the later build's member.
test("a copy of what was lent is written, and has lost the later build's member", () => {
    // (The later build's member: four bytes that stand nowhere else in the record.)
    const MORE = 0xa1b2c3d4;
    const holds = (plain) => plain.some((_, at) => plain[at] === 0xd4 && plain[at + 1] === 0xc3 && plain[at + 2] === 0xb2 && plain[at + 3] === 0xa1);
    const more = (plain) => read(grown, plain).shown.more;
    // (This build's own record and the later build's, as psio packs them.)
    const mine = First.encodeChecked({ v: 1, tag: null, note: "mine" });
    const theirs = Grown.encodeChecked({ v: 1, tag: null, note: "mine", more: MORE });
    // This build is lent the record, and writes a copy of what it was lent: that is taken.
    const back = written(first, { ...first.get(theirs).value.shown });
    // What was written is, byte for byte, this build's own record. The later member's bytes were in what was read
    // and are not in what was written; the later build reads its member out of the one and none out of the other.
    assert.deepEqual(back, mine);
    assert.deepEqual([holds(theirs), more(theirs), holds(back), more(back)], [true, MORE, false, null]);
});

test("a later member of a record inside the record is told wherever it is", () => {
    // The same records as a later build declares them: the INNER record has one more member.
    const InnerGrown = record("Inner", { a: u8, b: optional(u8), c: optional(u8) }, { maxDynamicData: 16 });
    const outer = (inner, place) => record("Outer", { v: u8, one: optional(inner), many: field(optional(list(inner)), { max: 4 }), place: optional(place), by: field(optional(map(u8, inner)), { max: 4 }) }, { maxDynamicData: 64 });
    const kept = settingsRecord(psio, outer(Inner, Place), 1);
    const OuterGrown = outer(InnerGrown, variant({ Bare: u8, Boxed: InnerGrown }));
    const none = { v: 1, one: null, many: null, place: null, by: null };
    const known = { a: 1, b: null };
    const theirs = (c) => ({ ...known, c });
    for (const [where, later, mine] of [
        ["alone", { one: theirs(2) }, { one: known }],
        ["in a list", { many: [theirs(2), theirs(3)] }, { many: [known, known] }],
        ["in a case of a variant", { place: { type: "Boxed", value: theirs(2) } }, { place: { type: "Boxed", value: known } }],
        ["in a map, for a key", { by: new Map([[4, theirs(2)]]) }, { by: new Map([[4, known]]) }],
    ])
        assert.deepEqual(read(kept, OuterGrown.encodeChecked({ ...none, ...later })), { shown: { ...none, ...mine }, later: true }, where);
    // (The variant's other case, with no record in it, has nothing later.)
    const bare = { ...none, place: { type: "Bare", value: 3 } };
    assert.deepEqual(read(kept, OuterGrown.encodeChecked(bare)), { shown: bare, later: false });
});

test("a record that breaks a rule of settings records is not declared: the page that names it does not load", () => {
    const capped = { maxDynamicData: 64 };
    const refusedFor = (rule, type, v = 1) => assert.throws(() => settingsRecord(psio, type, v), (error) => error instanceof TypeError && rule.test(error.message), String(rule));
    // A first member that is no `u8` (wider, signed, or under another name), a record that is never to change, a
    // member after `v` that is not optional, a record with no member, and one that is no record at all.
    refusedFor(/first member/, record("WideV", { v: u16 }, capped));
    refusedFor(/first member/, record("Signed", { v: i8 }, capped));
    refusedFor(/first member/, record("Named", { version: u8 }, capped));
    refusedFor(/first member/, record("Empty", {}, capped));
    refusedFor(/not fixed/, record("Fixed", { v: u8 }, { fixed: true }));
    refusedFor(/optional: always is not/, record("Needed", { v: u8, later: optional(u8), always: u8 }, capped));
    refusedFor(/a record to psio/, list(u8));
    // A record that declares no cap.
    refusedFor(/declares its cap/, record("NoCap", { v: u8 }));
    // A version that is 0, which is no version's, or no number a `u8` holds.
    for (const v of [0, 256, 1.5]) refusedFor(/never 0/, record("Sound", { v: u8, later: optional(u8) }, capped), v);
    // The same with the faults taken out is declared, and is read.
    const sound = settingsRecord(psio, record("Sound", { v: u8, later: optional(u8) }, capped), 1);
    assert.deepEqual([sound.v, sound.most], [1, 64]);
    assert.deepEqual(read(sound, Uint8Array.of(1, 1)), { shown: { v: 1, later: null }, later: false });
});
