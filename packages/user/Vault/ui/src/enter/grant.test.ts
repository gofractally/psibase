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
        bytes[0] = 3;
        expect(() => decodeGrant(bytes)).toThrow(/version 3/);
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

// THE DOCK'S GRANT (version 2): version 1 and P, the vault secret from the passkey, after the settings key. It is the
// dock's and no other app's, in what is written and in what is read.
describe("the dock's grant", () => {
    const dock = (): Grant => ({ ...grant(), app: "home", portable: fill(6) });
    it("has this encoding (version 2): version 1's fields, with P after the settings key", () => {
        expect(hex(encodeGrant(dock()))).toBe(
            "02" +
                "07".repeat(32) +
                "05616c696365" +
                "04686f6d65" +
                "03000000" +
                "00d2496b00000000" +
                "01".repeat(32) +
                "01" +
                "02".repeat(32) +
                "03".repeat(32) +
                "04".repeat(32) +
                "06".repeat(32) +
                "0100" + "0a696d706f727465642f31" + "0f00" + "6162616e646f6e206162696c697479" +
                "0100" + "0a6572617361626c652f61" + "05".repeat(32),
        );
    });
    it("is read back as it was written, and without P it is version 1 as any app's", () => {
        expect(decodeGrant(encodeGrant(dock()))).toEqual(dock());
        const { portable: _, ...plain } = dock();
        const bytes = encodeGrant(plain);
        expect(bytes[0]).toBe(1);
        expect(decodeGrant(bytes)).toEqual(plain);
        expect("portable" in decodeGrant(bytes)).toBe(false);
    });
    it("NO OTHER APP'S GRANT CARRIES P: one is not written, and bytes that say so are not read", () => {
        expect(() => encodeGrant({ ...dock(), app: "btcwallet" })).toThrow(/only the dock's grant/);
        expect(() => encodeGrant({ ...dock(), app: "homes" })).toThrow(/only the dock's grant/);
        // The dock's grant's bytes with another app's name in them (same length: `hom3`).
        const bytes = encodeGrant(dock());
        const nameAt = 1 + 32 + 6 + 1;
        expect(new TextDecoder().decode(bytes.slice(nameAt, nameAt + 4))).toBe("home");
        bytes[nameAt + 3] = "3".charCodeAt(0);
        expect(() => decodeGrant(bytes)).toThrow(/not the dock's/);
        // And an app's version 1 grant that is called version 2 is not read as one with P in it.
        const called = encodeGrant(grant());
        called[0] = 2;
        expect(() => decodeGrant(called)).toThrow(/not the dock's/);
    });
    it("P is 32 bytes; cut short anywhere, or with anything after its last field, it is an error", () => {
        expect(() => encodeGrant({ ...dock(), portable: new Uint8Array(31) })).toThrow(/32 bytes/);
        const bytes = encodeGrant(dock());
        for (let n = 0; n < bytes.length; ++n) expect(() => decodeGrant(bytes.slice(0, n)), `at ${n}`).toThrow();
        const more = new Uint8Array(bytes.length + 1);
        more.set(bytes);
        expect(() => decodeGrant(more)).toThrow(/more in it/);
        // (The dock's version 1 grant called version 2: its phrases are read where P would be, and it does not end where it should.)
        const { portable: _, ...plain } = dock();
        const called = encodeGrant(plain);
        called[0] = 2;
        expect(() => decodeGrant(called)).toThrow();
    });
});
