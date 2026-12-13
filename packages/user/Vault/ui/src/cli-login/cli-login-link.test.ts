// The sign-in's own vector, from the specification (the section "Signing in
// to the terminal client through the browser" of client-plugins.md; the
// same lines are rust/clpsi/tests/cli-login-vector.txt, which the terminal's
// Rust is held to). The numbers are copied from there.
import { describe, expect, it } from "vitest";

import {
    codeOf,
    deliveryUrl,
    parseLink,
    recordText,
    sameCode,
    sealRecord,
} from "./cli-login-link";
import { type Ephemeral } from "./hpke";

const VECTOR = {
    k: "BAIX5hfwtkQ5KCePlpmeaaI6TywVK99tbN9m5bgCgtTtGUp968uXcS0t2jyoWqh2Wlb0X8dYWZZS8ol8ZTBuV5Q",
    n: "AAECAwQFBgcICQoLDA0ODw",
    port: 49152,
    code: "TGW9-U6SL",
    ephemeralPrivateKey:
        "2222222222222222222222222222222222222222222222222222222222222222",
    plaintext:
        '{"v":1,"chain":"c0ffee","account":"alice","keyType":"secp256k1","privateKey":"KwDiBf89QgGbjEhKnhXJuH7LrciVrZi3qYjgd9M7rFU73sVHnoWn","expires":2000000000}',
    b:
        "BNZak5d8qj0bCBhS_1ennkZfFmBXcwS66tUF3TpIWJzzUBheiVNy32Ih6joTdVfkc_3bZ1XwW9UHw8Uz_OnJEoUqRFYOhzeA" +
        "1OIvtnhflq2JBn7SoEOKZX38q6mQR7doV5TRcbwPBnyNG4_MkcYmoOeOA9hMlNq1vlIjS9SP-f9kOtSInqMzz4kje7f2fBSj" +
        "GqHhAlPWsPU70MaEqR0Is5qsHOkUwL0aJymkRxXM10EZ793qDtRAbZsL1fOMbWDolnGD7h7fsPGya5cwu6xKnr8kdK2e-KPN" +
        "PrET888eI1mfgf3zhIXswLLF",
};

const fragment = (over: Record<string, string | undefined> = {}) => {
    const members: Record<string, string | undefined> = {
        v: "1",
        k: VECTOR.k,
        p: String(VECTOR.port),
        n: VECTOR.n,
        ...over,
    };
    return (
        "#" +
        Object.entries(members)
            .filter(([, value]) => value !== undefined)
            .map(([name, value]) => `${name}=${value}`)
            .join("&")
    );
};

const hex = (text: string) =>
    Uint8Array.from(text.match(/../g) ?? [], (pair) => parseInt(pair, 16));
const b64url = (bytes: Uint8Array) =>
    btoa(String.fromCharCode(...bytes))
        .replace(/\+/g, "-")
        .replace(/\//g, "_")
        .replace(/=+$/, "");

/** The vector's sender key, which in use is random: the key pair of its scalar. */
const vectorEphemeral = async (): Promise<Ephemeral> => {
    const { p256 } = await import("@noble/curves/p256");
    const scalar = hex(VECTOR.ephemeralPrivateKey);
    const point = p256.getPublicKey(scalar, false);
    const privateKey = await crypto.subtle.importKey(
        "jwk",
        {
            kty: "EC",
            crv: "P-256",
            d: b64url(scalar),
            x: b64url(point.subarray(1, 33)),
            y: b64url(point.subarray(33)),
        },
        { name: "ECDH", namedCurve: "P-256" },
        false,
        ["deriveBits"],
    );
    return { privateKey, publicPoint: point };
};

describe("a terminal's link", () => {
    it("is read as its key, its nonce and its port", async () => {
        const link = await parseLink(fragment());
        expect(link?.port).toBe(VECTOR.port);
        expect(link?.n).toBe(VECTOR.n);
        expect(link?.key.length).toBe(65);
        expect(Array.from(link!.nonce)).toEqual(Array.from({ length: 16 }, (_, i) => i));
    });

    it("has the code the terminal shows, and a person may type it loosely", async () => {
        const link = await parseLink(fragment());
        const code = await codeOf(link!);
        expect(code).toBe(VECTOR.code);
        expect(sameCode("tgw9u6sl", code)).toBe(true);
        expect(sameCode(" TGW9 - U6SL ", code)).toBe(true);
        expect(sameCode("TGW9-U6SM", code)).toBe(false);
        expect(sameCode("", code)).toBe(false);
    });

    it("has another code when its port, its nonce or its key was changed", async () => {
        const code = async (over: Record<string, string>) =>
            codeOf((await parseLink(fragment(over)))!);
        expect(await code({ p: "49153" })).not.toBe(VECTOR.code);
        expect(await code({ n: "AQECAwQFBgcICQoLDA0ODw" })).not.toBe(VECTOR.code);
        // Another point of the curve: the RFC's recipient key.
        const other = b64url(
            hex(
                "04fe8c19ce0905191ebc298a9245792531f26f0cece2460639e8bc39cb7f70" +
                    "6a826a779b4cf969b8a0e539c7f62fb3d30ad6aa8f80e30f1d128aafd68a2ce72ea0",
            ),
        );
        expect(await code({ k: other })).not.toBe(VECTOR.code);
    });

    it("is refused when it is not exactly what a terminal writes", async () => {
        const refused = async (text: string) => expect(await parseLink(text)).toBeUndefined();
        await refused("");
        await refused("#");
        await refused(fragment({ v: "2" }));
        await refused(fragment({ v: undefined }));
        await refused(fragment({ k: undefined }));
        await refused(fragment({ n: undefined }));
        await refused(fragment({ p: undefined }));
        // Nothing a person would read may ride along.
        await refused(fragment() + "&account=alice");
        await refused(fragment() + "&p=49153");
        // Ports the terminal never listens on, or that are not plain numbers.
        for (const p of ["80", "1023", "65536", "049152", "49152.0", "0xC000", " 49152", "-49152"]) {
            await refused(fragment({ p }));
        }
        // A key of the wrong length, with padding, or that is no point of the curve.
        await refused(fragment({ k: VECTOR.k.slice(0, -2) }));
        await refused(fragment({ k: VECTOR.k + "=" }));
        const off = Uint8Array.from(
            atob(VECTOR.k.replace(/-/g, "+").replace(/_/g, "/")),
            (c) => c.charCodeAt(0),
        );
        off[64] ^= 1;
        await refused(fragment({ k: b64url(off) }));
        // A nonce of the wrong length.
        await refused(fragment({ n: VECTOR.n.slice(0, -2) }));
    });

    it("is delivered to this computer and the terminal's port, and nowhere else", async () => {
        const link = await parseLink(fragment());
        expect(deliveryUrl(link!)).toBe("http://127.0.0.1:49152/cli-login");
    });
});

describe("the record a terminal is handed", () => {
    it("is the specification's text, member for member", () => {
        expect(
            recordText({
                chain: "c0ffee",
                account: "alice",
                privateKey: "KwDiBf89QgGbjEhKnhXJuH7LrciVrZi3qYjgd9M7rFU73sVHnoWn",
                expires: 2000000000,
                roots: { enc: "aa".repeat(64), sig: "bb".repeat(64), master: "cc".repeat(32) },
            }),
        ).toBe(`${VECTOR.plaintext.slice(0, -1)},"roots":{"enc":"${"aa".repeat(64)}","sig":"${"bb".repeat(64)}","master":"${"cc".repeat(32)}"}}`);
    });

    it("seals to the specification's bytes", async () => {
        const link = await parseLink(fragment());
        expect(await sealRecord(link!, VECTOR.plaintext, await vectorEphemeral())).toBe(VECTOR.b);
    });

    it("seals differently for another sign-in of the same terminal", async () => {
        const other = await parseLink(fragment({ n: "AQECAwQFBgcICQoLDA0ODw" }));
        const sealed = await sealRecord(other!, VECTOR.plaintext, await vectorEphemeral());
        // The sender's point is the same; what follows it is not.
        expect(sealed.slice(0, 86)).toBe(VECTOR.b.slice(0, 86));
        expect(sealed.slice(88)).not.toBe(VECTOR.b.slice(88));
    });
});
