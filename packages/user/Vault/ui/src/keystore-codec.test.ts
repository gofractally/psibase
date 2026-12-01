import { p256 } from "@noble/curves/p256";
import { secp256k1 } from "@noble/curves/secp256k1";
import { bytesToHex, concatBytes, hexToBytes } from "@noble/hashes/utils";
import crypto from "node:crypto";
import { describe, expect, it } from "vitest";

import { idOfPrivate, idOfPublic, parsePkcs8, parseSpki, pemBody, publicPem, publicSpki, signDigest, toPkcs8 } from "./keystore-codec";

// Keys as another implementation writes them (Node's, which is OpenSSL's).
const made = (namedCurve: "secp256k1" | "prime256v1") => {
    const pair = crypto.generateKeyPairSync("ec", { namedCurve });
    return {
        pair,
        pkcs8: new Uint8Array(pair.privateKey.export({ format: "der", type: "pkcs8" })),
        pkcs8Pem: pair.privateKey.export({ format: "pem", type: "pkcs8" }) as string,
        spki: new Uint8Array(pair.publicKey.export({ format: "der", type: "spki" })),
        spkiPem: pair.publicKey.export({ format: "pem", type: "spki" }) as string,
    };
};

describe.each([
    ["secp256k1", "k1", secp256k1],
    ["prime256v1", "r1", p256],
] as const)("a %s key", (namedCurve, curve, noble) => {
    const key = made(namedCurve);
    const parsed = parsePkcs8(key.pkcs8);

    it("is read from PKCS #8, in DER and in PEM", () => {
        expect(parsed.curve).toBe(curve);
        expect(bytesToHex(parsePkcs8(pemBody(key.pkcs8Pem)).secret)).toBe(bytesToHex(parsed.secret));
    });

    it("has the public key another implementation writes for it, byte for byte", () => {
        expect(bytesToHex(publicSpki(parsed))).toBe(bytesToHex(key.spki));
        expect(publicPem(parsed)).toBe(key.spkiPem);
    });

    it("is named the same however its public key is written", () => {
        const point = noble.ProjectivePoint.fromHex(key.spki.subarray(key.spki.length - 65));
        // The same SubjectPublicKeyInfo with the point compressed, as the chain keeps a passkey account's key.
        const head = curve === "k1" ? "3036301006072a8648ce3d020106052b8104000a032200" : "3039301306072a8648ce3d020106082a8648ce3d030107032200";
        const compressed = concatBytes(hexToBytes(head), point.toRawBytes(true));
        expect(idOfPublic(compressed)).toBe(idOfPublic(key.spki));
        expect(idOfPublic(key.spki)).toBe(idOfPrivate(parsed));
        expect(parseSpki(compressed).curve).toBe(curve);
    });

    it("comes back the same from the form without a public-key field", () => {
        const again = parsePkcs8(toPkcs8(parsed));
        expect(again.curve).toBe(curve);
        expect(bytesToHex(again.secret)).toBe(bytesToHex(parsed.secret));
    });

    it("signs a digest so that another implementation verifies it, always low-S", () => {
        for (let i = 0; i < 16; ++i) {
            const message = crypto.randomBytes(40);
            const digest = new Uint8Array(crypto.createHash("sha256").update(message).digest());
            const signature = signDigest(parsed, digest);
            expect(signature.length).toBe(64);
            expect(crypto.verify("sha256", message, { key: key.pair.publicKey, dsaEncoding: "ieee-p1363" }, signature)).toBe(true);
            const s = BigInt("0x" + bytesToHex(signature.subarray(32)));
            expect(s <= noble.CURVE.n / 2n).toBe(true);
        }
    });
});

describe("what is not a key", () => {
    it("is refused", () => {
        expect(() => parsePkcs8(new Uint8Array(40))).toThrow();
        expect(() => pemBody("hello")).toThrow();
        expect(() => idOfPublic(hexToBytes("3036301006072a8648ce3d020106052b8104000a032200" + "02" + "00".repeat(32)))).toThrow();
    });
});
