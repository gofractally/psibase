// @vitest-environment node
import { hmac } from "@noble/hashes/hmac";
import { sha256 } from "@noble/hashes/sha256";
import { concatBytes, utf8ToBytes } from "@noble/hashes/utils";
import { describe, expect, it } from "vitest";

import { accountNumber } from "../derive";
import { RECORD_OVERHEAD, openRecord, recordKey, sealRecord, sealedRunKey } from "./records";

const P = new Uint8Array(32).fill(0x11);
const CHAIN = new Uint8Array(32).fill(7);
const MODULE = sha256(utf8ToBytes("a module's bytes"));
const le = (value: bigint, bytes: number) => Uint8Array.from({ length: bytes }, (_, i) => Number((value >> BigInt(8 * i)) & 0xffn));
const key = (p = P, chainId = CHAIN, account = "alice", module = MODULE, app = "notes") => sealedRunKey(p, { chainId, account }, app, module);

describe("the sealed-run key", () => {
    it("is HMAC-SHA-256 under the vault secret of the suite, kind 15, the network, the account, the app and the module's hash", () => {
        const expected = hmac(sha256, P, concatBytes(le(1n, 4), Uint8Array.of(15), CHAIN, le(accountNumber("alice"), 8), le(accountNumber("notes"), 8), MODULE));
        expect(key()).toEqual(expected);
    });

    it("is another for another module, app, account, network or vault secret", () => {
        const others = [key(P, CHAIN, "alice", sha256(utf8ToBytes("another module's bytes"))), key(P, CHAIN, "alice", MODULE, "chat"), key(P, CHAIN, "bob"), key(P, new Uint8Array(32).fill(8)), key(new Uint8Array(32).fill(0x12))];
        const all = [key(), ...others].map((k) => Array.from(k).join());
        expect(new Set(all).size).toBe(6);
    });

    it("has the app and the account each in its own place: an account in an app is not that app's name as the account", () => {
        expect(key(P, CHAIN, "notes", MODULE, "alice")).not.toEqual(key(P, CHAIN, "alice", MODULE, "notes"));
    });

    it("is made for an app that is an account's name and nothing else", () => {
        expect(() => key(P, CHAIN, "alice", MODULE, "")).toThrow("not an account's name");
    });

    it("is made for a hash of 32 bytes and nothing else", () => {
        expect(() => key(P, CHAIN, "alice", MODULE.subarray(0, 31))).toThrow("32 bytes");
    });
});

describe("a sealed record", () => {
    const plain = utf8ToBytes("amount 250");

    it("opens under the key it was sealed with, and is the plain bytes and 29 more", async () => {
        const aes = await recordKey(key());
        const sealed = await sealRecord(aes, plain);
        expect(sealed.length).toBe(plain.length + RECORD_OVERHEAD);
        expect(RECORD_OVERHEAD).toBe(29);
        expect(await openRecord(aes, sealed)).toEqual(plain);
        expect(await openRecord(aes, await sealRecord(aes, new Uint8Array()))).toEqual(new Uint8Array());
    });

    it("is other bytes each time it is sealed, and never holds the plain bytes", async () => {
        const aes = await recordKey(key());
        const [one, two] = [await sealRecord(aes, plain), await sealRecord(aes, plain)];
        expect(one).not.toEqual(two);
        expect(Buffer.from(one).includes(Buffer.from(plain))).toBe(false);
    });

    it.each([
        ["another module", () => key(P, CHAIN, "alice", sha256(utf8ToBytes("another module's bytes")))],
        ["another app", () => key(P, CHAIN, "alice", MODULE, "chat")],
        ["another account", () => key(P, CHAIN, "bob")],
        ["another network", () => key(P, new Uint8Array(32).fill(8))],
    ])("does not open under the key of %s", async (_what, other) => {
        const sealed = await sealRecord(await recordKey(key()), plain);
        expect(await openRecord(await recordKey(other()), sealed)).toBeUndefined();
    });

    it("does not open once any byte of it is changed, or one is cut off or added", async () => {
        const aes = await recordKey(key());
        const sealed = await sealRecord(aes, plain);
        for (let at = 0; at < sealed.length; at++) {
            const changed = sealed.slice();
            changed[at] ^= 1;
            expect(await openRecord(aes, changed), `byte ${at}`).toBeUndefined();
        }
        expect(await openRecord(aes, sealed.subarray(0, sealed.length - 1))).toBeUndefined();
        expect(await openRecord(aes, concatBytes(sealed, Uint8Array.of(0)))).toBeUndefined();
        expect(await openRecord(aes, sealed.subarray(0, RECORD_OVERHEAD - 1))).toBeUndefined();
        expect(await openRecord(aes, new Uint8Array())).toBeUndefined();
    });
});
