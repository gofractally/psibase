// A grant's encoding (enter/grant.ts): versioned and closed.
import { describe, expect, it } from "vitest";

import { type Grant, decodeGrant, encodeGrant } from "./grant";

const hex = (b: Uint8Array) => Array.from(b, (x) => x.toString(16).padStart(2, "0")).join("");
const fill = (v: number) => new Uint8Array(32).fill(v);
const grant = (): Grant => ({
    chainId: fill(7),
    account: "alice",
    app: "btcwallet",
    epoch: 3,
    time: 1_800_000_000,
    partitionSecret: fill(1),
    signingKey: { curve: "k1", secret: fill(2) },
    serviceSecret: fill(3),
    settingsKey: fill(4),
    imported: { "imported/1": "abandon ability" },
    erasable: { "erasable/a": fill(5) },
});

describe("a grant", () => {
    it("has this encoding (version 1)", () => {
        expect(hex(encodeGrant(grant()))).toBe(
            "01" +
                "07".repeat(32) +
                "05616c696365" +
                "09627463" + "77616c6c6574" +
                "03000000" +
                "00d2496b00000000" +
                "01".repeat(32) +
                "01" +
                "02".repeat(32) +
                "03".repeat(32) +
                "04".repeat(32) +
                "0100" + "0a696d706f727465642f31" + "0f00" + "6162616e646f6e206162696c697479" +
                "0100" + "0a6572617361626c652f61" + "05".repeat(32),
        );
    });
    it("is read back as it was written, entries in any order", () => {
        const g = grant();
        g.imported = { "imported/2": "b", "imported/1": "a" };
        g.erasable = {};
        g.signingKey.curve = "r1";
        expect(decodeGrant(encodeGrant(g))).toEqual(g);
        expect(decodeGrant(encodeGrant(grant()))).toEqual(grant());
    });
    it("of another version is not read, and nothing of it is guessed", () => {
        const bytes = encodeGrant(grant());
        bytes[0] = 2;
        expect(() => decodeGrant(bytes)).toThrow(/version 2/);
        bytes[0] = 0;
        expect(() => decodeGrant(bytes)).toThrow(/version 0/);
    });
    it("with anything after its last field is an error, not a grant with something ignored", () => {
        const bytes = encodeGrant(grant());
        const more = new Uint8Array(bytes.length + 1);
        more.set(bytes);
        expect(() => decodeGrant(more)).toThrow(/more in it than its version has/);
        // (As a newer version's added field would look to this one, had it kept the number.)
        const field = new Uint8Array(bytes.length + 32);
        field.set(bytes);
        expect(() => decodeGrant(field)).toThrow(/more in it/);
    });
    it("cut short anywhere is an error", () => {
        const bytes = encodeGrant(grant());
        for (let n = 0; n < bytes.length; ++n) expect(() => decodeGrant(bytes.slice(0, n)), `at ${n}`).toThrow();
    });
    it("is refused when a name is not a name, a curve is unknown or an entry is named twice", () => {
        const g = grant();
        expect(() => encodeGrant({ ...g, app: "Not An App" })).toThrow();
        expect(() => encodeGrant({ ...g, account: "" })).toThrow();
        expect(() => encodeGrant({ ...g, settingsKey: new Uint8Array(31) })).toThrow();
        const bytes = encodeGrant(g);
        const curveAt = 1 + 32 + 6 + 10 + 4 + 8 + 32;
        expect(bytes[curveAt]).toBe(1);
        const other = bytes.slice();
        other[curveAt] = 3;
        expect(() => decodeGrant(other)).toThrow(/curve/);
        const twice = encodeGrant({ ...g, imported: { "imported/1": "a", "imported/2": "b" }, erasable: {} });
        // The second entry's name is made the first's.
        const at = twice.length - 2 - (1 + 10 + 2 + 1) + 1 + 9;
        twice[at] = "1".charCodeAt(0);
        expect(() => decodeGrant(twice)).toThrow(/twice/);
    });
});
