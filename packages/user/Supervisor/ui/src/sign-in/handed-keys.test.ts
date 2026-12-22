import { sha256 } from "@noble/hashes/sha256";
import { bytesToHex } from "@noble/hashes/utils";
import { describe, expect, it } from "vitest";

import { RECOVER, SHOW_KEYS, carriedPress, carryOf, handedWords, idLine, keysBlock, provenBlock, shortIdOf, standingOf } from "./handed-keys";

// Two DER SubjectPublicKeyInfo keys (P-256, compressed point), as the vault writes them: made up, and different.
const OWNER = "3039301306072a8648ce3d020106082a8648ce3d03010703220002" + "11".repeat(32);
const ACTIVE = "3039301306072a8648ce3d020106082a8648ce3d03010703220003" + "22".repeat(32);

describe("an account that is being handed to this passkey", () => {
    it("a name is no account, an account no key controls, or an account a key controls: three things", () => {
        expect(standingOf(false, false)).toBe("none");
        expect(standingOf(false, true)).toBe("unkeyed");
        expect(standingOf(true, true)).toBe("keyed");
    });
    it("THE COPIED BLOCK, to the character: one line with no space, account, owner, active, keys in lowercase hex, sequence numbers as decimal strings", () => {
        expect(keysBlock("prod", { key: OWNER, seq: "0" }, { key: ACTIVE, seq: "0" })).toBe(`{"account":"prod","owner":{"key":"${OWNER}","seq":"0"},"active":{"key":"${ACTIVE}","seq":"0"}}`);
    });
    it("THE BLOCK THAT GOES BACK TO AN ADMIN PAGE, to the character: the copied block's three members and `proof`, each key's signature; and nothing else", () => {
        const SO = "2598e193a3ad20171d6949b3b19ffdd49c1729752bed9ccf646dc065475bd97626ffda0d6f7fc714090160c8298b5e2934194fdcbea8e45d2cdc39948c18be5d";
        const SA = "e29a4cf52ed67e10583820a15cc5681395a2d2653071edea2f6f0a80c0fe7e0b41d8f8f554f01de723ca7aaa0aa1e796667dd839648d70f90abdf8e09aebf529";
        const block = provenBlock("prod", { key: OWNER, seq: "0" }, { key: ACTIVE, seq: "0" }, { owner: SO, active: SA });
        expect(block).toBe(`{"account":"prod","owner":{"key":"${OWNER}","seq":"0"},"active":{"key":"${ACTIVE}","seq":"0"},"proof":{"owner":"${SO}","active":"${SA}"}}`);
        // (A member the vault's answer may come to carry is not sent on.)
        expect(provenBlock("prod", { key: OWNER, seq: "0" }, { key: ACTIVE, seq: "0" }, { owner: SO, active: SA, more: "x" } as never)).toBe(block);
        // Not the account's first keys, or a proof that is not two signatures as they are written: nothing is sent.
        expect(() => provenBlock("prod", { key: OWNER, seq: "1" }, { key: ACTIVE, seq: "0" }, { owner: SO, active: SA })).toThrow();
        expect(() => provenBlock("prod", { key: OWNER, seq: "0" }, { key: ACTIVE, seq: "1" }, { owner: SO, active: SA })).toThrow();
        for (const bad of ["", SO.slice(2), `${SO}00`, SO.toUpperCase(), `0x${SO.slice(2)}`]) {
            expect(() => provenBlock("prod", { key: OWNER, seq: "0" }, { key: ACTIVE, seq: "0" }, { owner: bad, active: SA }), bad).toThrow();
            expect(() => provenBlock("prod", { key: OWNER, seq: "0" }, { key: ACTIVE, seq: "0" }, { owner: SO, active: bad }), bad).toThrow();
        }
    });
    it("owner and active are not exchanged, and each key keeps its own sequence number", () => {
        const block = JSON.parse(keysBlock("prod", { key: OWNER, seq: "3" }, { key: ACTIVE, seq: "7" }));
        expect(block.owner).toEqual({ key: OWNER, seq: "3" });
        expect(block.active).toEqual({ key: ACTIVE, seq: "7" });
        expect(Object.keys(block)).toEqual(["account", "owner", "active"]);
    });
    it("a key written in capitals is copied in lowercase: the same key gives the same block", () => {
        expect(keysBlock("prod", { key: OWNER.toUpperCase(), seq: "0" }, { key: ACTIVE, seq: "0" })).toBe(keysBlock("prod", { key: OWNER, seq: "0" }, { key: ACTIVE, seq: "0" }));
    });
    it("what is not a key in hex, or not a plain sequence number, is refused and not mended", () => {
        expect(() => keysBlock("prod", { key: "-----BEGIN PUBLIC KEY-----", seq: "0" }, { key: ACTIVE, seq: "0" })).toThrow();
        expect(() => keysBlock("prod", { key: OWNER.slice(1), seq: "0" }, { key: ACTIVE, seq: "0" })).toThrow();
        for (const seq of ["", " 0", "00", "-1", "1.0", "0x1"]) expect(() => keysBlock("prod", { key: OWNER, seq }, { key: ACTIVE, seq: "0" })).toThrow();
    });
    it("A KEY'S SHORT ID is the first 8 hex characters of SHA-256 over its DER bytes, in two groups of four", () => {
        const der = Uint8Array.from(OWNER.match(/.{2}/g)!, (byte) => parseInt(byte, 16));
        const digest = bytesToHex(sha256(der));
        expect(shortIdOf(OWNER)).toBe(`${digest.slice(0, 4)} ${digest.slice(4, 8)}`);
        expect(shortIdOf(OWNER)).toMatch(/^[0-9a-f]{4} [0-9a-f]{4}$/);
        // (The rule, held to a value worked out apart from this code: `printf` of the bytes into `shasum -a 256`.)
        expect(shortIdOf("00")).toBe("6e34 0b9c");
        expect(shortIdOf(OWNER.toUpperCase())).toBe(shortIdOf(OWNER));
        expect(shortIdOf(ACTIVE)).not.toBe(shortIdOf(OWNER));
    });
    it('a key is listed as the node\'s admin page lists it: "owner #0: xxxx xxxx", which key, its sequence number, its short id', () => {
        expect(idLine("owner", { key: OWNER, seq: "0" })).toBe(`owner #0: ${shortIdOf(OWNER)}`);
        expect(idLine("active", { key: ACTIVE, seq: "12" })).toBe(`active #12: ${shortIdOf(ACTIVE)}`);
        expect(idLine("owner", { key: "00", seq: "0" })).toBe("owner #0: 6e34 0b9c");
    });
    it("A PRESS IS CARRIED ACROSS THE VISIT TO THE VAULT'S PAGE: back from it, the keys are shown, or the account recovered, with no second press", () => {
        expect(carriedPress(carryOf(SHOW_KEYS, "prod"))).toEqual({ press: "keys", account: "prod" });
        expect(carriedPress(carryOf(RECOVER, "prod"))).toEqual({ press: "recover", account: "prod" });
    });
    it("nothing is carried on for no press, for another step's press, or for what is no account's name", () => {
        expect(carriedPress(undefined)).toBeUndefined();
        expect(carriedPress({ what: "rotate", account: "prod" })).toBeUndefined();
        expect(carriedPress({ what: SHOW_KEYS, account: "Prod" })).toBeUndefined();
        expect(carriedPress({ what: SHOW_KEYS, account: "" })).toBeUndefined();
        expect(carriedPress({ what: RECOVER, account: "a b" })).toBeUndefined();
    });
    it("the words say both things: nothing changes until the account's own authority sets the keys, and this is for an account being handed over, not taken", () => {
        const words = handedWords("prod");
        expect(words.show).toBe("Show this passkey's keys for prod");
        expect(words.shownLede).toMatch(/these are this passkey's keys for prod/i);
        expect(words.shownLede).toMatch(/nothing changes until prod's own authority sets them/i);
        expect(words.shownLede).toMatch(/being handed, not one you are trying to take/);
        expect(words.after).toBe("When they have been set, press Recover again.");
        expect(words.paste).toMatch(/into the node's admin page, under Producer account/);
    });
});

// NAMES, BY THE TREE'S SHARED RULE (gofractally/psibase#2845): the account that is recovered or handed over is an
// account, and its name may begin with a digit. One name that reads back from its number, one that is hashed, one of
// the longest.
describe("the press carried across the vault's page, for an account by the tree's shared rule (#2845)", () => {
    it("a person recovering, or being handed, an account whose name begins with a digit came back from the vault's page and nothing went on: the press is carried on", () => {
        for (const account of ["4you", "2fast4u-9", "4bcdefghijklmnopqrstuvwx"]) {
            expect(carriedPress(carryOf(SHOW_KEYS, account)), account).toEqual({ press: "keys", account });
            expect(carriedPress(carryOf(RECOVER, account)), account).toEqual({ press: "recover", account });
        }
    });
    it("what is no account's name was carried on as one: a hyphen at its end, two together; more than 24 characters is none", () => {
        for (const account of ["prod-", "prod--one", "a".repeat(25)]) {
            expect(carriedPress(carryOf(SHOW_KEYS, account)), account).toBeUndefined();
            expect(carriedPress(carryOf(RECOVER, account)), account).toBeUndefined();
        }
    });
});
