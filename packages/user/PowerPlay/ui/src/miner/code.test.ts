// `codeNotCompressed` against the cases every writer of that form is held to
// (doc/consensus/vectors/stored-code.json, `notCompressed`): the Rust library the mining service calls
// reads the same file (rust/psibase/tests/claims_vectors.rs), so the page and the chain give one hash
// for one program.
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";

import { toHex } from "./bytes";
import { codeNotCompressed } from "./code";

type Case = { length: number; codeLength: number; codeHash: string; code?: string };
const FILE = path.resolve(__dirname, "../../../../../../doc/consensus/vectors/stored-code.json");
const cases: Case[] = JSON.parse(readFileSync(FILE, "utf8")).notCompressed.cases;

describe("a module in a stream, not compressed", () => {
    it("is the bytes the vector file has, at every length it has", () => {
        // Both sides of a piece's end are there (65,535 to 65,537 and 131,072 to 131,073), and no bytes.
        expect(cases.map((c) => c.length)).toEqual([0, 1, 41, 65535, 65536, 65537, 131072, 131073]);
        for (const c of cases) {
            const code = codeNotCompressed(new Uint8Array(c.length).fill(7));
            expect(code.length, `length ${c.length}`).toBe(c.codeLength);
            expect(createHash("sha256").update(code).digest("hex"), `length ${c.length}`).toBe(c.codeHash);
            if (c.code !== undefined) expect(toHex(code), `length ${c.length}`).toBe(c.code);
        }
    });

    it("holds the module's own bytes, in order", () => {
        const module = Uint8Array.from({ length: PIECE_AND_MORE }, (_, at) => (at * 31 + 5) & 0xff);
        const code = codeNotCompressed(module);
        expect(toHex(code.subarray(3, 3 + 65536))).toBe(toHex(module.subarray(0, 65536)));
        expect(toHex(code.subarray(65536 + 6, code.length - 1))).toBe(toHex(module.subarray(65536)));
        expect(code[code.length - 1]).toBe(0x03);
    });
});

const PIECE_AND_MORE = 65536 + 300;
