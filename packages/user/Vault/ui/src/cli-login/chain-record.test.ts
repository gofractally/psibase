// What is taken from the node's answer about an account, and how two
// writings of a public key are compared (chain-record.ts).
import { secp256k1 } from "@noble/curves/secp256k1";
import { describe, expect, it } from "vitest";

import { publicKeyHex } from "../passkey/account-keys";
import { keyId, recordOf, sameKey } from "./chain-record";

const secret = new Uint8Array(32).fill(7);
const hexKey = publicKeyHex(secret);
// The same key as the node writes it: PEM, with the point uncompressed.
const pem = (() => {
    const der = Uint8Array.from([
        0x30, 0x56, 0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x05, 0x2b, 0x81, 0x04, 0x00, 0x0a, 0x03, 0x42, 0x00,
        ...secp256k1.getPublicKey(secret, false),
    ]);
    return `-----BEGIN PUBLIC KEY-----\n${btoa(String.fromCharCode(...der))}\n-----END PUBLIC KEY-----\n`;
})();

describe("an account's record", () => {
    it("gives the state and the two keys with their sequence numbers", () => {
        expect(
            recordOf({ data: { account: { state: "Normal", owner: { key: pem, seq: "0" }, active: { key: hexKey, seq: 3 } } } }),
        ).toEqual({ state: "normal", owner: { key: pem, seq: 0n }, active: { key: hexKey, seq: 3n } });
    });
    it("is nothing for a name that is no account", () => {
        expect(recordOf({ data: { account: null } })).toBeUndefined();
        expect(recordOf({ data: {} })).toBeUndefined();
    });
    it("is refused when the answer is an error or not a record", () => {
        expect(() => recordOf({ errors: [{ message: "no" }] })).toThrow("no");
        expect(() => recordOf("x")).toThrow();
        expect(() => recordOf({ data: { account: { state: "normal", owner: { key: pem }, active: { key: pem, seq: "0" } } } })).toThrow();
        expect(() => recordOf({ data: { account: { state: "normal", owner: { key: pem, seq: "-1" }, active: { key: pem, seq: "0" } } } })).toThrow();
        expect(() => recordOf({ data: { account: { owner: { key: pem, seq: "0" }, active: { key: pem, seq: "0" } } } })).toThrow();
    });
});

describe("two writings of a key", () => {
    it("are the same key whether PEM or hex, compressed or not", () => {
        expect(keyId(pem)).toBe(keyId(hexKey));
        expect(sameKey(pem, hexKey)).toBe(true);
    });
    it("are not, for another key or for something that is no key", () => {
        expect(sameKey(pem, publicKeyHex(new Uint8Array(32).fill(8)))).toBe(false);
        expect(sameKey(pem, "zz")).toBe(false);
        expect(sameKey("", hexKey)).toBe(false);
    });
});
