import { describe, expect, it } from "vitest";

import { address, fromB64url, linkOf, lowS, make, open, sign, toHex } from "./link";

describe("an invite's link and key", () => {
    it("keeps the secret in the fragment", () => {
        const link = linkOf("https://invite.psibase.io", 46, "Zq7mXw0aB3cD9eF1gH2iJ4");
        expect(link).toBe("https://invite.psibase.io/i/1a#Zq7mXw0aB3cD9eF1gH2iJ4");
        const url = new URL(link);
        expect(url.pathname + url.search).toBe("/i/1a");
        expect(address(0xffffffff)).toBe("1z141z3");
    });

    it("seals the key so that only the link's secret opens it", async () => {
        const made = await make();
        expect(made.id).toBeGreaterThan(0);
        expect(made.fingerprint).toMatch(/^[0-9a-f]{64}$/);
        expect(fromB64url(made.secret)?.length).toBe(16);
        const opened = await open(made.sealed, made.secret);
        expect(opened).toBeDefined();
        // The public half it opens is the one whose fingerprint the chain was given.
        expect(toHex(new Uint8Array(await crypto.subtle.digest("SHA-256", opened!.publicKey)))).toBe(made.fingerprint);
        const other = await make();
        expect(await open(made.sealed, other.secret)).toBeUndefined();
        expect(await open(made.sealed, "")).toBeUndefined();
        expect(await open(made.sealed, "not a secret!")).toBeUndefined();
        expect(await open("AAAA", made.secret)).toBeUndefined();
    });

    it("signs in the form the chain's verifiers take", async () => {
        const made = await make();
        const opened = (await open(made.sealed, made.secret))!;
        const half = 0xffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551n / 2n;
        for (let i = 0; i < 12; i++) {
            const message = new Uint8Array([i, 1, 2, 3]);
            const signature = await sign(opened.sign, message);
            expect(signature).toMatch(/^[0-9a-f]{128}$/);
            expect(BigInt("0x" + signature.slice(64)) <= half).toBe(true);
            // (Either form of `s` verifies: the key is the one that signed.)
            const key = await crypto.subtle.importKey("spki", opened.publicKey, { name: "ECDSA", namedCurve: "P-256" }, false, ["verify"]);
            const bytes = Uint8Array.from(signature.match(/../g)!, (pair) => parseInt(pair, 16));
            expect(await crypto.subtle.verify({ name: "ECDSA", hash: "SHA-256" }, key, bytes, message)).toBe(true);
        }
        // A signature whose `s` is high comes out low, and one that is low stays.
        // (`s` = the group's order less 5: its low form is 5.)
        const high = new Uint8Array(64);
        high.set(Uint8Array.from("ffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc63254c".match(/../g)!, (pair) => parseInt(pair, 16)), 32);
        expect(BigInt("0x" + toHex(lowS(high).slice(32)))).toBe(5n);
        const low = new Uint8Array(64);
        low[63] = 5;
        expect(lowS(low)).toEqual(low);
    });
});
