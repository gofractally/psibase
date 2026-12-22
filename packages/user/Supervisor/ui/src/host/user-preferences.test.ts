// An account's preferences read for a page at its own address (./user-preferences.ts), HELD TO THE DOCK'S OWN
// RECORD by the lines its Rust declaration writes (packages/user/Home/client-plugin/api/settings-vectors.txt: a
// name, the record as text, and its plain bytes in hex): what this frame tells of each line's bytes is how things
// look in that line's text, and nothing else of it.
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

import { PREFERENCES_PATH, preferencesIn, readPreferences } from "./user-preferences";

const VECTORS = readFileSync(join(dirname(fileURLToPath(import.meta.url)), "../../../../Home/client-plugin/api/settings-vectors.txt"), "utf8")
    .split("\n")
    .filter((line) => line !== "")
    .map((line) => ({ name: line.slice(0, line.indexOf(" ")), text: line.slice(line.indexOf(" ") + 1, line.lastIndexOf(" ")), hex: line.slice(line.lastIndexOf(" ") + 1) }));
const hexOfLine = (name: string) => {
    const found = VECTORS.find((vector) => vector.name === name);
    if (!found) throw new Error(`the vectors file has no line ${name}`);
    return found.hex;
};
const bytesOf = (hex: string) => Uint8Array.from(hex.match(/../g) ?? [], (pair) => parseInt(pair, 16));
/** What every page is told for a look as the record's text names it. */
const WORD: Record<string, string> = { Dark: "dark", Auto: "auto", Light: "light" };
/** What the dock wrote before its settings were a record: a document as text. */
const OLD_TEXT = JSON.stringify({ v: 1, at: 5, values: { appearance: "light", favourites: ["forum"] } });

describe("an account's preferences, read for a page at its own address", () => {
    it("the three looks by their words, and none where the person never chose", () => {
        expect(["none", "appearance-dark", "appearance-auto", "appearance-light"].map((name) => preferencesIn(bytesOf(hexOfLine(name))))).toStrictEqual([{}, { appearance: "dark" }, { appearance: "auto" }, { appearance: "light" }]);
    });

    it("ONLY how things look is told, of every record the dock's declaration writes (a later build's too): the rest of the dock's settings is not", () => {
        const told = VECTORS.map(({ name, hex }) => [name, preferencesIn(bytesOf(hex))]);
        const looks = VECTORS.map(({ name, text }) => {
            const look = (JSON.parse(text) as { appearance: string | null }).appearance;
            return [name, look === null ? {} : { appearance: WORD[look] }];
        });
        expect(told).toStrictEqual(looks);
    });

    it("what is no record of this version's is not read: a fourth look, another version's record, what was kept as text before", () => {
        const fourth = bytesOf("030001030003");
        const next = bytesOf(hexOfLine("appearance-light").replace(/^030001/, "030002"));
        expect([preferencesIn(fourth), preferencesIn(next), preferencesIn(new TextEncoder().encode(OLD_TEXT))]).toStrictEqual([undefined, undefined, undefined]);
    });

    it("the dock's file of THAT account, opened as the dock's data; the bytes are taken as the vault says them, in either case of hex", async () => {
        const asked: unknown[] = [];
        const full = hexOfLine("fullest");
        if (full.toUpperCase() === full.toLowerCase()) throw new Error("the line has no letter among its hex digits");
        const got = await readPreferences("alice", {
            file: async (account, path) => (asked.push([account, path]), "c1"),
            open: async (account, app, name, sealed) => (asked.push([account, app, name, sealed]), full),
        });
        expect(got).toStrictEqual({ appearance: "light" });
        expect(PREFERENCES_PATH).toBe("/apps/home/preferences");
        expect(asked).toEqual([["alice", "/apps/home/preferences"], ["alice", "home", "preferences", "c1"]]);
        const said = (hex: string) => readPreferences("alice", { file: async () => "c1", open: async () => hex });
        expect([await said(full.toUpperCase()), await said(full.toLowerCase())]).toStrictEqual([{ appearance: "light" }, { appearance: "light" }]);
    });

    it("what the vault said is no bytes: not now, and nothing is read out of it", async () => {
        const said = (hex: string) => readPreferences("alice", { file: async () => "c1", open: async () => hex });
        expect([await said("0300010300zz"), await said("030001030002f")]).toStrictEqual([undefined, undefined]);
    });

    it("no file: it keeps none; not fetched, or the vault locked: not now (and the vault is not asked without a file)", async () => {
        let opened = 0;
        const open = async () => (++opened, undefined);
        expect(await readPreferences("alice", { file: async () => null, open })).toEqual({});
        expect(await readPreferences("alice", { file: async () => undefined, open })).toBeUndefined();
        expect(opened).toBe(0);
        expect(await readPreferences("alice", { file: async () => "c1", open })).toBeUndefined();
    });
});
