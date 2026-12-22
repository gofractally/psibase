// The dock's settings record as the page declares it (./settings-record.ts), HELD TO THE RUST DECLARATION
// (packages/user/Home/client-plugin/api/src/settings.rs) by the two files that crate's test writes and compares
// beside it (packages/user/Home/client-plugin/tests/record.rs, `UPDATE_VECTORS=1`): `settings-vectors.txt`, each
// record as psio's text and as its packed bytes, and `settings.schema.json`, psio's schema of the record. A change
// of the record on either side turns a test here or there red.
//
// The cases beyond the two files are that crate's own (tests/record.rs): the cap, every bound at its edge, the one
// written form of a map, and a new case under this version and the next.
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

import * as psio from "../../../../../external/psio/js/src/index";

import { accountNumber } from "../../../CommonApi/common/packages/common-lib/src/account-number";
import { type SettingsOutcome, settingsRefusedWords } from "../../../CommonApi/common/packages/common-lib/src/settings-record";
import { APPEARANCE, AccountNumber, Appearance, Folder, HomeRecord, Launcher, Slot, homeSettings, noHomeSettings } from "./settings-record";

const { bool, bytes, field, fromHex, list, optional, record, toHex, tuple, u8, u32, variant } = psio;

const API = join(dirname(fileURLToPath(import.meta.url)), "../../client-plugin/api");
const SCHEMA = readFileSync(join(API, "settings.schema.json"), "utf8");
/** The lines of the vectors file: a name, the record as psio's I-JSON, and its plain bytes in hex, with one space between. */
const VECTORS = readFileSync(join(API, "settings-vectors.txt"), "utf8")
    .split("\n")
    .filter((line) => line !== "")
    .map((line) => ({ name: line.slice(0, line.indexOf(" ")), text: line.slice(line.indexOf(" ") + 1, line.lastIndexOf(" ")), hex: line.slice(line.lastIndexOf(" ") + 1) }));
const line = (name: string) => {
    const found = VECTORS.find((vector) => vector.name === name);
    if (!found) throw new Error(`the vectors file has no line ${name}`);
    return found;
};
/** The lines for what a LATER build wrote, whose text and bytes hold what this build does not know; and all the others, which are this build's own. */
const isLater = (name: string) => name === "later" || name.startsWith("later-");

type Place = psio.Infer<typeof Slot>;
const CAP = { maxDynamicData: 65_535 };
const hexOf = (plain: Uint8Array) => toHex(plain).toUpperCase();
const textOf = (value: HomeRecord) => HomeRecord.valueToJson(value);
/** What was asked for, or the kind of the refusal. */
const kindOf = (outcome: SettingsOutcome<unknown>) => (outcome.ok ? "ok" : outcome.refused.kind);
/** The text of the record in `plain`, where it is this build's own and nothing of a later build's is in it; else the kind of the answer. */
const readText = (plain: Uint8Array) => {
    const got = homeSettings.get(plain);
    return got.ok ? (got.value.later ? "later" : textOf(got.value.shown)) : got.refused.kind;
};
/** The bytes of `value` in hex, or the kind of the refusal. */
const writtenHex = (value: HomeRecord) => {
    const set = homeSettings.set(value);
    return set.ok ? hexOf(set.value) : set.refused.kind;
};
const LATER = { ok: false, refused: { kind: "later" } };
const NEXT_VERSION = { ok: false, refused: { kind: "version", found: 2, known: 1 } };

const app = (name: string): AccountNumber => ({ value: accountNumber(name) });
/** `count` apps, each another account. */
const apps = (count: number) => Array.from({ length: count }, (_, n) => app(`app${n}`));
const flags = (count: number) => new Map(apps(count).map((each) => [each, true]));
/** `count` apps, each with `domains` refused domains of `length` bytes. */
const hosts = (count: number, domains: number, length: number) => new Map(apps(count).map((each) => [each, Array.from({ length: domains }, (_, n) => `${String(n).padStart(2, "0")}${"d".repeat(length - 2)}`)]));
const arranged = (pages: Place[][]): HomeRecord => ({ ...noHomeSettings(), launcher: { pages } });
const standing = (each: AccountNumber): Place => ({ type: "App", value: each });
const folder = (name: string, inside: AccountNumber[]): Place => ({ type: "Folder", value: { id: 1, name, apps: inside } });

describe("the vectors beside the api crate", () => {
    it.each(VECTORS.filter(({ name }) => !isLater(name)))("$name: its bytes read back as exactly its text, and its text packs to exactly its bytes", ({ text, hex }) => {
        expect(readText(fromHex(hex))).toBe(text);
        expect(writtenHex(HomeRecord.jsonToValue(text))).toBe(hex);
    });

    it.each(VECTORS.filter(({ name }) => isLater(name)))("$name: what a later build wrote is read as far as this build knows it, told, not given to write, and left byte for byte", ({ hex }) => {
        const theirs = fromHex(hex);
        const got = homeSettings.get(theirs);
        if (!got.ok) throw new Error(`not read: ${got.refused.kind}`);
        // What this build knows of it is the fullest record of its own, and there is more.
        expect([got.value.later, textOf(got.value.shown)]).toEqual([true, line("fullest").text]);
        // There is no record to write back: not by asking for it, and not by handing in what was lent.
        expect([got.value.known(), homeSettings.set(got.value.shown)]).toEqual([LATER, LATER]);
        // Nothing was written into the bytes that were read...
        expect(hexOf(theirs)).toBe(hex);
        // ...and what this build writes of a COPY of what it was lent is its own record: the later build's members are lost.
        expect(writtenHex(structuredClone(got.value.shown))).toBe(line("fullest").hex);
    });
});

describe("each refusal", () => {
    it("more bytes than the cap are too large", () => {
        expect(homeSettings.get(new Uint8Array(65_536))).toEqual({ ok: false, refused: { kind: "too-large", bytes: 65_536, most: 65_535 } });
    });

    it("another version's record is neither read nor written", () => {
        const theirs = { ...HomeRecord.jsonToValue(line("fullest").text), v: 2 };
        expect([homeSettings.get(HomeRecord.encodeChecked(theirs)), homeSettings.set(theirs)]).toEqual([NEXT_VERSION, NEXT_VERSION]);
    });

    it("bytes that are no record are refused in psio's word", () => {
        // The fullest record less its last byte, and no bytes at all.
        expect([fromHex(line("fullest").hex).slice(0, -1), new Uint8Array(0)].map((plain) => kindOf(homeSettings.get(plain)))).toEqual(["pssz", "pssz"]);
    });
});

describe("the cap and the bounds", () => {
    it("the cap is the record's most and the last of its class: two bytes for the header and each offset, in the record and in the two records inside it", () => {
        expect([homeSettings.most, HomeRecord.width, Launcher.width, Folder.width]).toEqual([65_535, 2, 2, 2]);
    });

    /** A record that packs to exactly the cap and `past` bytes more: 4 full pages of apps, and a page of folders, 2 of them full and one whose apps and name are as many as that takes. */
    const filling = (past: number) =>
        arranged([...Array.from({ length: 4 }, () => apps(1024).map(standing)), [folder("", apps(1024)), folder("", apps(1024)), folder("n".repeat(7 + past), apps(502))]]);

    it("a record at the cap goes round, and a byte past it is not written", () => {
        const at = homeSettings.set(filling(0));
        if (!at.ok) throw new Error(`not written: ${at.refused.kind}`);
        // (One byte more is one more in the folder's name: nothing is written, and the answer is psio's refusal.)
        expect([at.value.length, readText(at.value), kindOf(homeSettings.set(filling(1)))]).toEqual([65_535, textOf(filling(0)), "pssz"]);
    });

    // WHAT THE CAP HOLDS: 1024 apps, each with one place on the home screen and its three flags set.
    it("the cap holds 1024 apps, each with a place and its three flags: 48,153 bytes", () => {
        const all = { ...arranged([apps(1024).map(standing)]), reach: flags(1024), media: flags(1024), asks: flags(1024) };
        const plain = homeSettings.set(all);
        if (!plain.ok) throw new Error(`not written: ${plain.refused.kind}`);
        expect([plain.value.length, readText(plain.value)]).toEqual([48_153, textOf(all)]);
    });

    // EVERY BOUND of the record, one by one: filled to it the record is written and read back, and with one more it
    // is refused. (None of these reaches the cap: it is the bound that refuses.)
    const none = noHomeSettings();
    it.each<[string, number, (count: number) => HomeRecord]>([
        ["apps of reach", 1024, (n) => ({ ...none, reach: flags(n) })],
        ["apps of media", 1024, (n) => ({ ...none, media: flags(n) })],
        ["apps of asks", 1024, (n) => ({ ...none, asks: flags(n) })],
        ["apps with refused domains", 1024, (n) => ({ ...none, hosts_refused: hosts(n, 1, 4) })],
        ["refused domains of an app", 16, (n) => ({ ...none, hosts_refused: hosts(1, n, 4) })],
        ["bytes of a domain", 253, (n) => ({ ...none, hosts_refused: hosts(1, 1, n) })],
        ["pages", 1024, (n) => arranged(Array.from({ length: n }, () => []))],
        ["places of a page", 1024, (n) => arranged([apps(n).map(standing)])],
        ["apps of a folder", 1024, (n) => arranged([[folder("f", apps(n))]])],
        ["bytes of a folder's name", 120, (n) => arranged([[folder("n".repeat(n), [])]])],
    ])("%s: %i are written and read back, and one more is refused", (_what, bound, filled) => {
        const at = homeSettings.set(filled(bound));
        expect(at.ok && readText(at.value)).toBe(textOf(filled(bound)));
        expect(kindOf(homeSettings.set(filled(bound + 1)))).toBe("pssz");
    });
});

describe("one written form for a map from apps", () => {
    // The record with `reach` declared as what a map IS in bytes, the list of its pairs: what lets a test write
    // pairs in an order, and an app twice, that no map holds.
    const Listed = record("HomeSettings", { v: u8, appearance: optional(Appearance), reach: field(optional(list(tuple(AccountNumber, bool))), { max: 1024 }) }, CAP);
    const listed = (pairs: [AccountNumber, boolean][]) => Listed.encodeChecked({ v: 1, appearance: null, reach: pairs });
    // `bob` is before `tokens` by the alphabet and after it by the number.
    const [bob, tokens] = [app("bob"), app("tokens")];

    it("a map is written as its pairs in the order of the apps' numbers, whatever order it was given in", () => {
        const written = homeSettings.set({ ...noHomeSettings(), reach: new Map([[bob, true], [tokens, false]]) });
        expect(written.ok && hexOf(written.value)).toBe(hexOf(listed([[tokens, false], [bob, true]])));
    });

    it("bytes with the pairs in the order of the names, or with an app twice, are no record", () => {
        const noRecords = [listed([[bob, true], [tokens, false]]), listed([[tokens, false], [tokens, true]])];
        expect(noRecords.map((plain) => kindOf(homeSettings.get(plain)))).toEqual(["pssz", "pssz"]);
    });

    it("a text that is no account's is no app: psio refuses the record's text", () => {
        const naming = (key: string) => () => HomeRecord.jsonToValue(line("media").text.replace('"chat"', JSON.stringify(key)));
        expect(textOf(naming("chat")())).toBe(line("media").text);
        expect(naming("Not An Account")).toThrow();
    });
});

describe("a new case needs a new v", () => {
    // What stands in a place as a LATER build may declare it: ONE MORE CASE. A member that is not set is written by
    // the kind of its type: no byte for the look and the home screen (`unset`), one byte for a map (`noMap`).
    const LaterLauncher = record("Launcher", { pages: field(list(list(variant({ App: AccountNumber, Folder, Link: u32 }))), { max: 1024, element: { max: 1024 } }) }, CAP);
    const unset = optional(u8);
    const noMap = optional(bytes);
    const LaterSettings = record("HomeSettings", { v: u8, appearance: unset, reach: noMap, media: noMap, asks: noMap, hosts_refused: noMap, launcher: optional(LaterLauncher) }, CAP);
    type Place = { type: "App"; value: AccountNumber } | { type: "Link"; value: number };
    const placed = (v: number, place: Place) => LaterSettings.encodeChecked({ v, appearance: null, reach: null, media: null, asks: null, hosts_refused: null, launcher: { pages: [[place]] } });
    const linked = (v: number) => placed(v, { type: "Link", value: 9 });
    // The record with its look as the number it is in bytes: what lets a test write a look by its number.
    const Looks = record("HomeSettings", { v: u8, appearance: optional(u8) }, CAP);
    const looking = (v: number, appearance: number) => Looks.encodeChecked({ v, appearance });

    it("a third thing in a place is no record under this version, and another version's under the next", () => {
        // THE SAME `v`: the bytes are no record to this build, in psio's word, and FOR THE THIRD CASE: the same
        // declaration's bytes with an app in that place are a record. THE NEXT `v`: another build's record, which
        // the page can word.
        const one = homeSettings.get(placed(1, { type: "App", value: app("chat") }));
        expect([one.ok && textOf(one.value.shown), homeSettings.get(linked(1)), homeSettings.get(linked(2))]).toEqual([
            '{"v":1,"appearance":null,"reach":null,"media":null,"asks":null,"hosts_refused":null,"launcher":{"pages":[[{"App":"chat"}]]}}',
            { ok: false, refused: { kind: "pssz", why: "pssz IR: variant selector out of range" } },
            NEXT_VERSION,
        ]);
    });

    it("a look this build knows, written as its number, is that look; a fourth under the next version is another version's", () => {
        const light = homeSettings.get(looking(1, 2));
        expect([light.ok && light.value.shown.appearance, homeSettings.get(looking(2, 3))]).toEqual([APPEARANCE.Light, NEXT_VERSION]);
    });

    // A LOOK IS ONE OF THE THREE. The bytes are `appearance-light` with 3 where its 2 stands: psio's JavaScript reads
    // them (an enum is its number on the wire), and the record refuses them in the words Rust's has.
    it("a fourth look under this version is no record, read or to be written: not valid, in the words of Rust's record", () => {
        const NOT_VALID = { ok: false, refused: { kind: "pssz", why: "pssz: value is not an enumerator" } };
        const fourth = fromHex("030001030003");
        const got = homeSettings.get(fourth);
        expect([hexOf(looking(1, 3)), got, homeSettings.set({ ...noHomeSettings(), appearance: 3 }), got.ok || settingsRefusedWords(got.refused)]).toEqual(["030001030003", NOT_VALID, NOT_VALID, "not valid (pssz: value is not an enumerator)"]);
        // In what a later build wrote as well (one member more, at the end): it is no record, so nothing of it is shown.
        const Later = record("HomeSettings", { v: u8, appearance: optional(u8), reach: noMap, media: noMap, asks: noMap, hosts_refused: noMap, launcher: unset, more: optional(u8) }, CAP);
        const later = (appearance: number) => kindOf(homeSettings.get(Later.encodeChecked({ v: 1, appearance, reach: null, media: null, asks: null, hosts_refused: null, launcher: null, more: 1 })));
        expect([later(2), later(3)]).toEqual(["ok", "pssz"]);
    });
});

describe("the schema beside the api crate", () => {
    const declared = psio.generateSchema({ HomeSettings: HomeRecord });

    it("is the same type as the page declares: psio's own comparison, bytes and text, both ways", () => {
        const theirs = psio.PsszSchema.fromJson(SCHEMA.trimEnd(), "json").type("HomeSettings");
        expect([psio.psszEquivalent(HomeRecord, theirs), psio.psszEquivalent(theirs, HomeRecord)]).toEqual([{ ok: true }, { ok: true }]);
    });

    // psio's typed definitions give an enum and a variant no name of their own (they are `@N` in the schema), where
    // Rust's declaration names them by their types. Those two names are the file's; all else is compared as it is.
    it("is, text for text, psio's schema of what the page declares, but for the names of the enum and the variant", () => {
        const nameOf = (kind: string) => JSON.stringify(declared.ir.types.find((entry) => entry.type.value.type === kind)?.name);
        expect(`${declared.toJson("json").replaceAll(nameOf("Enum"), '"Appearance"').replaceAll(nameOf("Variant"), '"Slot"')}\n`).toBe(SCHEMA);
    });
});
