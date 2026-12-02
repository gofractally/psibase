// RFC 9180, appendix A.3.1: DHKEM(P-256, HKDF-SHA256), HKDF-SHA256,
// AES-128-GCM, base mode. The numbers are the RFC's, copied from its
// published text; nothing here was computed by the code under test.
import { describe, expect, it } from "vitest";

import { type Ephemeral, encap, keySchedule, seal } from "./hpke";

const hex = (text: string) =>
    Uint8Array.from(text.match(/../g) ?? [], (pair) => parseInt(pair, 16));
const toHex = (bytes: Uint8Array) =>
    Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
const b64url = (bytes: Uint8Array) =>
    btoa(String.fromCharCode(...bytes))
        .replace(/\+/g, "-")
        .replace(/\//g, "_")
        .replace(/=+$/, "");

const RFC = {
    info: "4f6465206f6e2061204772656369616e2055726e",
    pkEm:
        "04a92719c6195d5085104f469a8b9814d5838ff72b60501e2c4466e5e67b32" +
        "5ac98536d7b61a1af4b78e5b7f951c0900be863c403ce65c9bfcb9382657222d18c4",
    skEm: "4995788ef4b9d6132b249ce59a77281493eb39af373d236a1fe415cb0c2d7beb",
    pkRm:
        "04fe8c19ce0905191ebc298a9245792531f26f0cece2460639e8bc39cb7f70" +
        "6a826a779b4cf969b8a0e539c7f62fb3d30ad6aa8f80e30f1d128aafd68a2ce72ea0",
    sharedSecret:
        "c0d26aeab536609a572b07695d933b589dcf363ff9d93c93adea537aeabb8cb8",
    key: "868c066ef58aae6dc589b6cfdd18f97e",
    baseNonce: "4e0bc5018beba4bf004cca59",
    pt: "4265617574792069732074727574682c20747275746820626561757479",
    aad: "436f756e742d30",
    ct:
        "5ad590bb8baa577f8619db35a36311226a896e7342a6d836d8b7bcd2f20b6c7f" +
        "9076ac232e3ab2523f39513434",
};

/** The RFC's sender key, which in use is random: imported from its scalar and point. */
const rfcEphemeral = async (): Promise<Ephemeral> => {
    const point = hex(RFC.pkEm);
    const privateKey = await crypto.subtle.importKey(
        "jwk",
        {
            kty: "EC",
            crv: "P-256",
            d: b64url(hex(RFC.skEm)),
            x: b64url(point.subarray(1, 33)),
            y: b64url(point.subarray(33)),
        },
        { name: "ECDH", namedCurve: "P-256" },
        false,
        ["deriveBits"],
    );
    return { privateKey, publicPoint: point };
};

describe("HPKE, against RFC 9180 appendix A.3.1", () => {
    it("derives the RFC's shared secret, and sends the sender's point as enc", async () => {
        const { enc, sharedSecret } = await encap(
            await rfcEphemeral(),
            hex(RFC.pkRm),
        );
        expect(toHex(enc)).toBe(RFC.pkEm);
        expect(toHex(sharedSecret)).toBe(RFC.sharedSecret);
    });

    it("derives the RFC's key and base nonce from that secret and the info", async () => {
        const { key, baseNonce } = await keySchedule(
            hex(RFC.sharedSecret),
            hex(RFC.info),
        );
        expect(toHex(key)).toBe(RFC.key);
        expect(toHex(baseNonce)).toBe(RFC.baseNonce);
    });

    it("seals the RFC's first message to the RFC's ciphertext", async () => {
        const sealed = await seal(
            hex(RFC.pkRm),
            hex(RFC.info),
            hex(RFC.pt),
            hex(RFC.aad),
            await rfcEphemeral(),
        );
        expect(toHex(sealed)).toBe(RFC.pkEm + RFC.ct);
    });

    it("uses a fresh sender key each time, so the same message never seals the same way twice", async () => {
        const once = await seal(hex(RFC.pkRm), hex(RFC.info), hex(RFC.pt));
        const again = await seal(hex(RFC.pkRm), hex(RFC.info), hex(RFC.pt));
        expect(once.length).toBe(65 + hex(RFC.pt).length + 16);
        expect(toHex(once)).not.toBe(toHex(again));
    });

    it("refuses a recipient that is not an uncompressed point on the curve", async () => {
        await expect(
            seal(hex(RFC.pkRm).subarray(1), hex(RFC.info), hex(RFC.pt)),
        ).rejects.toThrow();
        const off = hex(RFC.pkRm);
        off[64] ^= 1;
        await expect(seal(off, hex(RFC.info), hex(RFC.pt))).rejects.toThrow();
    });
});
