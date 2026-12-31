// @vitest-environment node
// HOW THE VAULT'S TESTS ASK THE KEY STORE (wire.testkit.ts `overWire`), held to what it is relied on for: a test that
// writes and compares text sends bytes, and a compare of an answer as text cannot pass because the answer was bytes
// it did not look into.
import { describe, expect, it } from "vitest";

import { asText, overWire } from "./wire.testkit";

const B = (length: number, fill: number) => new Uint8Array(length).fill(fill);

describe("a test's request, written as text, is sent as the message carries it", () => {
    it("hex becomes bytes and the child's decimal a bigint, where the table names the member", async () => {
        const sent: unknown[] = [];
        const ask = overWire(async (request) => void sent.push(request));
        await ask({ op: "ks/sign", digest: "11".repeat(32), publicKey: "22".repeat(56), transient: true });
        await ask({ op: "ks/child-public", xpub: "33".repeat(65), child: "7" });
        expect(sent).toEqual([
            { op: "ks/sign", digest: B(32, 0x11), publicKey: B(56, 0x22), transient: true },
            { op: "ks/child-public", xpub: B(65, 0x33), child: 7n },
        ]);
    });

    it("A TEXT THE DOOR REFUSES IS NOT SENT: the test gets the door's refusal and its code, and the vault is never asked", async () => {
        const sent: unknown[] = [];
        const ask = overWire(async (request) => void sent.push(request));
        await expect(ask({ op: "ks/sign", digest: "11".repeat(31), publicKey: "22".repeat(56) })).rejects.toMatchObject({ name: "TextRefusal", code: "invalid-input", message: "digest: a digest is hex text, two small letters a byte, of 32 bytes" });
        await expect(ask({ op: "ks/child-public", xpub: "33".repeat(65), child: "007" })).rejects.toMatchObject({ name: "TextRefusal", code: "invalid-input", message: "child: a child is a decimal number from 1 to 2^64 - 1" });
        expect(sent).toEqual([]);
    });
});

describe("the answer is handed back as text a compare can read", () => {
    it("every byte member is its hex, and so is a typed array AT ANY DEPTH IN A MEMBER NO TABLE NAMES (as JSON, an array of bytes holds no hex at all)", async () => {
        const ask = overWire<Record<string, unknown>>(async () => ({ signature: B(64, 0xab), also: B(4, 0xcd), deeper: [{ words: new Uint16Array([0x1234]) }] }));
        const said = await ask({ op: "ks/sign" });
        expect(said).toEqual({ signature: "ab".repeat(64), also: "cdcdcdcd", deeper: [{ words: "1234" }] });
        expect(JSON.stringify(said)).toContain("cdcdcdcd");
        expect(asText({ list: [B(2, 1), [B(1, 2)]], n: 7, big: 7n, none: null })).toEqual({ list: ["0101", ["02"]], n: 7, big: 7n, none: null });
    });

    it("A MEMBER THE TABLE SAYS IS BYTES, ANSWERED AS TEXT OR IN ANOTHER SIZE, THROWS: the test does not go on with it", async () => {
        const answers = (value: unknown) => overWire(async () => value)({ op: "ks/sign" });
        await expect(answers({ signature: "ab".repeat(64) })).rejects.toThrow("ks/sign: the answer's `signature` did not come as bytes of its size");
        await expect(answers({ signature: B(63, 0xab) })).rejects.toThrow("ks/sign: the answer's `signature` did not come as bytes of its size");
        await expect(overWire(async () => ({ secrets: [B(32, 1), "02".repeat(32)] }))({ op: "ks/app-decap" })).rejects.toThrow("ks/app-decap: the answer's `secrets` did not come as bytes of its size");
        // (An answer the table does not name, and a refusal, pass as they are.)
        expect(await overWire(async () => ({ publicKey: "K1:abc" }))({ op: "ks/import" })).toEqual({ publicKey: "K1:abc" });
        await expect(overWire(async () => Promise.reject(new Error("refused")))({ op: "ks/sign" })).rejects.toThrow("refused");
    });
});
