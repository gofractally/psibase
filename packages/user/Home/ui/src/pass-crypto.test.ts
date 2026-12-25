import { describe, expect, it } from "vitest";
import { qr, versionFor } from "../../../Invite/ui/src/qr";
import { canonical, derive, makeKey, open, present, remaining, saltOf, seal, statement } from "./pass-crypto";

describe("Home's offline ticket", () => {
    it("keeps the admission signing key nonextractable and emits exactly 72 bytes", async () => {
        const { privateKey, publicKey } = await makeKey();
        expect(privateKey.extractable).toBe(false);
        expect(privateKey.usages).toEqual(["sign"]);
        expect(publicKey).toMatch(/^0[23][a-f0-9]{64}$/);
        await expect(crypto.subtle.exportKey("pkcs8", privateKey)).rejects.toThrow();
        const { payload, issuedAt } = await present(privateKey, 0xff000011, "55".repeat(32));
        expect(payload.byteLength).toBe(72);
        expect(Array.from(payload.subarray(0, 4))).toEqual([0x11, 0, 0, 255]);
        expect(new DataView(payload.buffer).getUint32(4, true)).toBe(issuedAt);
        expect(versionFor(payload.length)).toBe(5);
        expect(qr(payload)).toHaveLength(37);
        expect(qr("ASCII")).toEqual(qr(new TextEncoder().encode("ASCII")));
    });
    it("binds the fixed domain, 32-byte context and exact little-endian timestamp", () => {
        const value = statement("ef".repeat(32), 0x33221100);
        expect(value.byteLength).toBe(52);
        expect(new TextDecoder().decode(value.subarray(0, 16))).toBe("tickets/admit/v1");
        expect(value.subarray(16, 48)).toEqual(new Uint8Array(32).fill(0xef));
        expect(Array.from(value.subarray(48))).toEqual([0, 0x11, 0x22, 0x33]);
        expect(() => statement("x".repeat(64), 123)).toThrow();
        expect(() => statement("ef".repeat(32), 2 ** 32)).toThrow();
    });
    it("normalizes high S and retains low S", () => {
        const value = new Uint8Array(64);
        value[31] = 17;
        const high = "ffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc63254f";
        for (let i = 0; i < 32; i++) value[i + 32] = parseInt(high.slice(2 * i, 2 * i + 2), 16);
        const normalized = canonical(value.buffer);
        expect(normalized[31]).toBe(17);
        expect(normalized.subarray(32)).toEqual(Uint8Array.from([...new Uint8Array(31), 2]));
        expect(canonical(normalized.slice().buffer)).toEqual(normalized);
        expect(() => canonical(new ArrayBuffer(63))).toThrow();
    });
    it("checks the original timestamp after a sleep and expires at exactly 60 seconds", () => {
        expect(remaining(29, 29999)).toBe(60);
        expect(remaining(29, 79000)).toBe(10);
        expect(remaining(29, 88999)).toBe(1);
        expect(remaining(29, 89000)).toBe(0);
        expect(remaining(29, 28000)).toBe(0);
    });
    it("protects presentation metadata with the passcode and its particular slot", async () => {
        const salt = saltOf();
        await expect(derive("12345", salt)).rejects.toThrow();
        const key = await derive("846091", salt);
        expect(key.extractable).toBe(false);
        const box = await seal(key, "owner1/ticket1", "the venue");
        expect(await open(key, "owner1/ticket1", box)).toBe("the venue");
        await expect(open(key, "owner1/ticket2", box)).rejects.toThrow();
        await expect(open(await derive("789456", salt), "owner1/ticket1", box)).rejects.toThrow();
    });
});
