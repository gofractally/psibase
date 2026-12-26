// The sealed transport to a frame that does not share the vault's own
// storage (enter/transport.ts): the request, and who can open what.
import { describe, expect, it } from "vitest";

import {
    CARRIED_KEY,
    MAX_HELD,
    REQUEST,
    decodeCarriedKey,
    decodeRequest,
    encodeCarriedKey,
    encodeRequest,
    fromB64Url,
    heldTag,
    newRequestKey,
    openWith,
    sealFor,
    saysHeld,
    toB64Url,
} from "./transport";

const text = (s: string) => new TextEncoder().encode(s);
const read = (b: Uint8Array) => new TextDecoder().decode(b);

describe("a frame's request", () => {
    it("is 111 characters of the URL-safe alphabet, and reads back", async () => {
        const made = await newRequestKey();
        for (const shared of [false, true]) {
            const request = encodeRequest({ ...made, shared });
            expect(request).toMatch(REQUEST);
            expect(request).toMatch(/^[A-Za-z0-9_-]+$/);
            expect(request.length).toBe(111);
            expect(request.length).toBeLessThanOrEqual(512);
            const back = decodeRequest(request)!;
            expect(back.shared).toBe(shared);
            expect(back.publicHalf).toEqual(made.publicHalf);
            expect(back.nonce).toEqual(made.nonce);
        }
    });
    it("is not read when it is anything else: another version, flags this code does not know, another length, another alphabet", async () => {
        const made = await newRequestKey();
        const good = encodeRequest({ ...made, shared: false });
        const bytes = fromB64Url(good);
        const with_ = (at: number, v: number) => {
            const b = bytes.slice();
            b[at] = v;
            return toB64Url(b);
        };
        expect(decodeRequest(with_(0, 2))).toBeUndefined();
        expect(decodeRequest(with_(1, 2))).toBeUndefined();
        expect(decodeRequest(with_(2, 2))).toBeUndefined(); // (a compressed point's first byte)
        expect(decodeRequest(good.slice(1))).toBeUndefined();
        expect(decodeRequest(good + "A")).toBeUndefined();
        expect(decodeRequest(good.slice(0, -1) + "=")).toBeUndefined();
        expect(decodeRequest(undefined)).toBeUndefined();
        expect(decodeRequest(7)).toBeUndefined();
    });
    it("HELD GRANTS: a tag for each account, under the request's own nonce; the form without tags is the old one, byte for byte", async () => {
        const made = await newRequestKey();
        const plain = encodeRequest({ ...made, shared: false });
        expect(encodeRequest({ ...made, shared: false, held: [] })).toBe(plain);
        expect(decodeRequest(plain)!.held).toBeUndefined();
        expect(await saysHeld(decodeRequest(plain)!, "alice")).toBe(false);
        const held = [await heldTag(made.nonce, "alice"), await heldTag(made.nonce, "bob")];
        const request = encodeRequest({ ...made, shared: false, held });
        expect(request).toMatch(REQUEST);
        expect(fromB64Url(request).length).toBe(83 + 1 + 2 * 8);
        expect(fromB64Url(request)[0]).toBe(2);
        const back = decodeRequest(request)!;
        expect(back.publicHalf).toEqual(made.publicHalf);
        expect(back.nonce).toEqual(made.nonce);
        expect(await saysHeld(back, "alice")).toBe(true);
        expect(await saysHeld(back, "bob")).toBe(true);
        expect(await saysHeld(back, "carol")).toBe(false);
        // Another request's tag for the same account says nothing here.
        const other = await newRequestKey();
        expect(await saysHeld({ ...back, held: [await heldTag(other.nonce, "alice")] }, "alice")).toBe(false);
        // The most it carries is within what the entering page passes on (512 characters).
        const full = encodeRequest({ ...made, shared: false, held: await Promise.all(Array.from({ length: MAX_HELD }, (_, i) => heldTag(made.nonce, `a${i}`))) });
        expect(full.length).toBe(283);
        expect(decodeRequest(full)!.held!.length).toBe(MAX_HELD);
        // A count that does not match what follows, or none at all, is not read.
        const bytes = fromB64Url(request);
        bytes[83] = 3;
        expect(decodeRequest(toB64Url(bytes))).toBeUndefined();
        bytes[83] = 0;
        expect(decodeRequest(toB64Url(bytes.slice(0, 84)))).toBeUndefined();
        expect(decodeRequest(toB64Url(fromB64Url(request).slice(0, -1)))).toBeUndefined();
    });
    it("has a private half that the browser will not export", async () => {
        const made = await newRequestKey();
        expect(made.privateKey.extractable).toBe(false);
        await expect(crypto.subtle.exportKey("pkcs8", made.privateKey)).rejects.toThrow();
    });
});

describe("what is sealed for a frame", () => {
    it("opens in the frame that made the request, with the same purpose and context", async () => {
        const frame = await newRequestKey();
        const request = decodeRequest(encodeRequest({ ...frame, shared: false }))!;
        const sealed = await sealFor(request, "grant", "tokens", text("the grant"));
        expect(sealed.message).toMatch(/^[A-Za-z0-9_-]+$/);
        expect(sealed.key).toMatch(/^[A-Za-z0-9_-]+$/);
        expect(sealed.key.length).toBeLessThanOrEqual(2048);
        expect(read(await openWith(frame.privateKey, request, "grant", "tokens", sealed))).toBe("the grant");
    });
    it("FORGED REQUEST: sealed to a public half made by somebody else, the frame's own key opens nothing; and the forger, who has the private half, has no sealed key to open", async () => {
        const frame = await newRequestKey();
        const forger = await newRequestKey();
        const forged = decodeRequest(encodeRequest({ ...forger, shared: false }))!;
        const sealed = await sealFor(forged, "grant", "tokens", text("the grant"));
        // The frame under the app's page: its key is not the one this was sealed to.
        const own = decodeRequest(encodeRequest({ ...frame, shared: false }))!;
        await expect(openWith(frame.privateKey, own, "grant", "tokens", sealed)).rejects.toThrow();
        await expect(openWith(frame.privateKey, forged, "grant", "tokens", sealed)).rejects.toThrow();
        // The forger holds the message and the private half. Without the sealed key (which only a
        // request of the vault's own code can take from the node) the message does not open:
        // any other key value fails.
        await expect(openWith(forger.privateKey, forged, "grant", "tokens", { message: sealed.message, key: sealed.message })).rejects.toThrow();
        const other = await sealFor(forged, "grant", "tokens", text("another"));
        await expect(openWith(forger.privateKey, forged, "grant", "tokens", { message: sealed.message, key: other.key })).rejects.toThrow();
    });
    it("does not open for another app, another purpose, another nonce, or once a bit of the message or of the key is changed", async () => {
        const frame = await newRequestKey();
        const request = decodeRequest(encodeRequest({ ...frame, shared: false }))!;
        const sealed = await sealFor(request, "grant", "tokens", text("the grant"));
        await expect(openWith(frame.privateKey, request, "grant", "evil", sealed)).rejects.toThrow();
        await expect(openWith(frame.privateKey, request, "passkey", "tokens", sealed)).rejects.toThrow();
        const nonce = request.nonce.slice();
        nonce[0] ^= 1;
        await expect(openWith(frame.privateKey, { ...request, nonce }, "grant", "tokens", sealed)).rejects.toThrow();
        const flip = (value: string, at: number) => {
            const b = fromB64Url(value);
            b[at] ^= 1;
            return toB64Url(b);
        };
        await expect(openWith(frame.privateKey, request, "grant", "tokens", { ...sealed, message: flip(sealed.message, 20) })).rejects.toThrow();
        await expect(openWith(frame.privateKey, request, "grant", "tokens", { ...sealed, message: flip(sealed.message, 0) })).rejects.toThrow();
        await expect(openWith(frame.privateKey, request, "grant", "tokens", { ...sealed, key: flip(sealed.key, 70) })).rejects.toThrow();
    });
    it("is sealed anew each time: the same content twice is two different messages and keys", async () => {
        const frame = await newRequestKey();
        const request = decodeRequest(encodeRequest({ ...frame, shared: false }))!;
        const a = await sealFor(request, "grant", "tokens", text("x"));
        const b = await sealFor(request, "grant", "tokens", text("x"));
        expect(a.message).not.toBe(b.message);
        expect(a.key).not.toBe(b.key);
    });
});

describe("the carried key: an account's signing key for the vault's frame under the sign-in pages (gofractally/psibase#3252)", () => {
    const chainId = new Uint8Array(32).fill(7);
    const secret = Uint8Array.from({ length: 32 }, (_, i) => i + 1);
    const carried = { chainId, account: "4you-2", epoch: 3, curve: "k1" as const, secret };

    it("reads back as it was written, on either curve: the chain's id, the account's name, its epoch and the one key", () => {
        expect(decodeCarriedKey(encodeCarriedKey(carried))).toEqual(carried);
        expect(decodeCarriedKey(encodeCarriedKey({ ...carried, account: "alice", epoch: 0xffffffff, curve: "r1" }))).toEqual({ ...carried, account: "alice", epoch: 0xffffffff, curve: "r1" });
        expect(encodeCarriedKey(carried).length).toBe(1 + 32 + 1 + "4you-2".length + 4 + 1 + 32);
    });

    it("IS CLOSED: another version, a curve this code does not know, a name that is no account's, a field cut short at any length, and ANYTHING AFTER THE KEY are each refused", () => {
        const good = encodeCarriedKey(carried);
        const with_ = (at: number, v: number) => {
            const b = good.slice();
            b[at] = v;
            return b;
        };
        const curveAt = 1 + 32 + 1 + "4you-2".length + 4;
        expect(() => decodeCarriedKey(with_(0, 2))).toThrow("version");
        expect(() => decodeCarriedKey(with_(curveAt, 0))).toThrow("curve");
        expect(() => decodeCarriedKey(with_(curveAt, 3))).toThrow("curve");
        expect(() => decodeCarriedKey(with_(34, "A".charCodeAt(0)))).toThrow("no account");
        for (let length = 0; length < good.length; ++length) expect(() => decodeCarriedKey(good.slice(0, length)), String(length)).toThrow();
        expect(() => decodeCarriedKey(Uint8Array.of(...good, 0))).toThrow("more in it");
        // (What a passkey unlocked is 64 bytes and more: nothing of that length rides behind the key.)
        expect(() => decodeCarriedKey(Uint8Array.of(...good, ...new Uint8Array(64)))).toThrow("more in it");
    });

    it("is not written for what is no account, no 32-byte chain id, no 32-byte key, or an epoch that is no 32-bit number", () => {
        expect(() => encodeCarriedKey({ ...carried, account: "alice-" })).toThrow();
        expect(() => encodeCarriedKey({ ...carried, account: "" })).toThrow();
        expect(() => encodeCarriedKey({ ...carried, chainId: new Uint8Array(31) })).toThrow();
        expect(() => encodeCarriedKey({ ...carried, secret: new Uint8Array(64) })).toThrow();
        for (const epoch of [-1, 1.5, 0x100000000, Number.NaN]) expect(() => encodeCarriedKey({ ...carried, epoch }), String(epoch)).toThrow();
    });

    it("IS SEALED UNDER A PURPOSE OF ITS OWN: what was sealed as a carried key does not open as a grant, nor a grant as a carried key, nor either for another account", async () => {
        const made = await newRequestKey();
        const request = { publicHalf: made.publicHalf, nonce: made.nonce, shared: false };
        const sealed = await sealFor(request, CARRIED_KEY, "alice", encodeCarriedKey({ ...carried, account: "alice" }));
        expect(decodeCarriedKey(await openWith(made.privateKey, request, CARRIED_KEY, "alice", sealed)).account).toBe("alice");
        await expect(openWith(made.privateKey, request, "grant", "alice", sealed)).rejects.toThrow();
        await expect(openWith(made.privateKey, request, "passkey", "alice", sealed)).rejects.toThrow();
        await expect(openWith(made.privateKey, request, CARRIED_KEY, "bob", sealed)).rejects.toThrow();
        const grant = await sealFor(request, "grant", "alice", encodeCarriedKey({ ...carried, account: "alice" }));
        await expect(openWith(made.privateKey, request, CARRIED_KEY, "alice", grant)).rejects.toThrow();
    });
});
