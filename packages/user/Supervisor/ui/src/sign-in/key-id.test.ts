import { describe, expect, it } from "vitest";
import { p256 } from "@noble/curves/p256";
import { secp256k1 } from "@noble/curves/secp256k1";
import { bytesToHex, concatBytes } from "@noble/hashes/utils";

import { keyId, keyName } from "./key-id";

// SubjectPublicKeyInfo headers, up to and including the point's first byte (04: uncompressed)
const P256 = Uint8Array.from([0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00]);
const K1 = Uint8Array.from([0x30, 0x56, 0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x05, 0x2b, 0x81, 0x04, 0x00, 0x0a, 0x03, 0x42, 0x00]);
const spki = (header: Uint8Array, point: Uint8Array) => concatBytes(header, point);
const pem = (der: Uint8Array) => `-----BEGIN PUBLIC KEY-----\n${btoa(String.fromCharCode(...der)).match(/.{1,64}/g)!.join("\n")}\n-----END PUBLIC KEY-----\n`;
const r1 = (n: number) => spki(P256, p256.getPublicKey(Uint8Array.from({ length: 32 }, (_, i) => (i === 31 ? n : 7)), false));
const k1 = (n: number) => spki(K1, secp256k1.getPublicKey(Uint8Array.from({ length: 32 }, (_, i) => (i === 31 ? n : 7)), false));

describe("a key's id on the keys screen", () => {
    it("a key is named for what it does and by its number, as #N", () => {
        expect(keyName("signing", 0n)).toBe("Signing key #0");
        expect(keyName("signing", 12n)).toBe("Signing key #12");
        expect(keyName("owner", 0n)).toBe("Owner key #0");
        // (The fault: "number 0", which reads as "no key".)
        expect(keyName("signing", 0n)).not.toMatch(/number/);
    });
    it("the short form is the start of the key's own text, after what every key of its kind begins with", () => {
        for (const make of [r1, k1]) {
            const a = keyId(pem(make(1)));
            const b = keyId(pem(make(2)));
            // (The fault: a short form taken from the constant beginning, the same for every key.)
            expect(a.short).not.toBe(b.short);
            expect(a.short).toHaveLength(5);
            // It is in the full text, where the key's own part begins
            const body = a.full.replace(/-----[A-Z ]+-----|\s/g, "");
            const fixed = keyId(pem(make(3))).full.replace(/-----[A-Z ]+-----|\s/g, "");
            let common = 0;
            while (body[common] === fixed[common]) common += 1;
            expect(body.indexOf(a.short)).toBeLessThanOrEqual(common);
            expect(body.slice(body.indexOf(a.short), body.indexOf(a.short) + 5)).toBe(a.short);
        }
    });
    it("the full form is exactly the key, as PEM, whichever way the node wrote it", () => {
        const der = r1(9);
        const asPem = keyId(pem(der));
        const asHex = keyId(bytesToHex(der));
        // (The fault: the page showing a key that is not the account's: another encoding's bytes, or a part of them.)
        expect(asPem.full).toBe(pem(der));
        expect(asHex.full).toBe(pem(der));
        expect(asHex.short).toBe(asPem.short);
        const back = Uint8Array.from(atob(asPem.full.replace(/-----[A-Z ]+-----|\s/g, "")), (c) => c.charCodeAt(0));
        expect(bytesToHex(back)).toBe(bytesToHex(der));
    });
    it("a key that is no key the page knows is shown as it came, and is not given a made-up id", () => {
        const odd = keyId("not a key");
        expect(odd.full).toBe("not a key");
        expect(odd.short).toBe("");
    });
});
