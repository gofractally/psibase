// The sealed transport to a frame that does not share the vault's own
// storage (enter/transport.ts): the request, and who can open what.
import { describe, expect, it } from "vitest";

import { REQUEST, decodeRequest, encodeRequest, fromB64Url, newRequestKey, openWith, sealFor, toB64Url } from "./transport";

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
        const sealed = await sealFor(request, "grant", "tokens2", text("the grant"));
        expect(sealed.message).toMatch(/^[A-Za-z0-9_-]+$/);
        expect(sealed.key).toMatch(/^[A-Za-z0-9_-]+$/);
        expect(sealed.key.length).toBeLessThanOrEqual(2048);
        expect(read(await openWith(frame.privateKey, request, "grant", "tokens2", sealed))).toBe("the grant");
    });
    it("FORGED REQUEST: sealed to a public half made by somebody else, the frame's own key opens nothing; and the forger, who has the private half, has no sealed key to open", async () => {
        const frame = await newRequestKey();
        const forger = await newRequestKey();
        const forged = decodeRequest(encodeRequest({ ...forger, shared: false }))!;
        const sealed = await sealFor(forged, "grant", "tokens2", text("the grant"));
        // The frame under the app's page: its key is not the one this was sealed to.
        const own = decodeRequest(encodeRequest({ ...frame, shared: false }))!;
        await expect(openWith(frame.privateKey, own, "grant", "tokens2", sealed)).rejects.toThrow();
        await expect(openWith(frame.privateKey, forged, "grant", "tokens2", sealed)).rejects.toThrow();
        // The forger holds the message and the private half. Without the sealed key (which only a
        // request of the vault's own code can take from the node) the message does not open:
        // any other key value fails.
        await expect(openWith(forger.privateKey, forged, "grant", "tokens2", { message: sealed.message, key: sealed.message })).rejects.toThrow();
        const other = await sealFor(forged, "grant", "tokens2", text("another"));
        await expect(openWith(forger.privateKey, forged, "grant", "tokens2", { message: sealed.message, key: other.key })).rejects.toThrow();
    });
    it("does not open for another app, another purpose, another nonce, or once a bit of the message or of the key is changed", async () => {
        const frame = await newRequestKey();
        const request = decodeRequest(encodeRequest({ ...frame, shared: false }))!;
        const sealed = await sealFor(request, "grant", "tokens2", text("the grant"));
        await expect(openWith(frame.privateKey, request, "grant", "evil", sealed)).rejects.toThrow();
        await expect(openWith(frame.privateKey, request, "passkey", "tokens2", sealed)).rejects.toThrow();
        const nonce = request.nonce.slice();
        nonce[0] ^= 1;
        await expect(openWith(frame.privateKey, { ...request, nonce }, "grant", "tokens2", sealed)).rejects.toThrow();
        const flip = (value: string, at: number) => {
            const b = fromB64Url(value);
            b[at] ^= 1;
            return toB64Url(b);
        };
        await expect(openWith(frame.privateKey, request, "grant", "tokens2", { ...sealed, message: flip(sealed.message, 20) })).rejects.toThrow();
        await expect(openWith(frame.privateKey, request, "grant", "tokens2", { ...sealed, message: flip(sealed.message, 0) })).rejects.toThrow();
        await expect(openWith(frame.privateKey, request, "grant", "tokens2", { ...sealed, key: flip(sealed.key, 70) })).rejects.toThrow();
    });
    it("is sealed anew each time: the same content twice is two different messages and keys", async () => {
        const frame = await newRequestKey();
        const request = decodeRequest(encodeRequest({ ...frame, shared: false }))!;
        const a = await sealFor(request, "grant", "tokens2", text("x"));
        const b = await sealFor(request, "grant", "tokens2", text("x"));
        expect(a.message).not.toBe(b.message);
        expect(a.key).not.toBe(b.key);
    });
});
