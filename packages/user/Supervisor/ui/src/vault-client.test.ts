// Supervisor's one post to the vault's frame (vault-client.ts `vaultRequest`), with a stand-in for the frame. WHAT IS
// POSTED holds every typed array at exactly its own size, goes to the vault's origin and no other, and passes no
// transfer list; a request that cannot be made so is not posted. And A REPLY'S BYTES REACH WHOEVER ASKED: as they
// are for Supervisor's own code, as the hex of exactly those bytes through the door for another protocol's text
// (vault-door.ts), where text in their place is not understood.
import { siblingUrl } from "@psibase/common-lib";
import { afterAll, beforeAll, describe, expect, it, vi } from "vitest";

import { sealAnswer } from "./host/seal";
import { type VaultAnswer, vaultRequest } from "./vault-client";
import { hostAsksInText } from "./vault-door";

const hex = (bytes: Uint8Array) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
/** The vault's origin, as this page's own address gives it. */
const VAULT = siblingUrl(null, "vault", null);

/**
 * THE STAND-IN: the frame `vaultRequest` makes is a plain element, and its window is this object. Nothing is loaded.
 * As a browser, its `postMessage` refuses what cannot be copied to another window.
 */
const target = { postMessage: vi.fn((message: unknown, ..._more: unknown[]) => void structuredClone(message)) };
const posts = () => target.postMessage.mock.calls.length;
const make = document.createElement.bind(document);
/** The stand-in elements made here: each is in the document until this file takes it out again. */
const frames: HTMLElement[] = [];
beforeAll(() => {
    (vi.spyOn(document, "createElement") as unknown as { mockImplementation(to: (name: string) => HTMLElement): void }).mockImplementation((name) => {
        if (name !== "iframe") return make(name);
        const frame = make("div");
        Object.defineProperty(frame, "contentWindow", { value: target });
        frames.push(frame);
        return frame;
    });
});
afterAll(() => {
    for (const frame of frames) frame.remove();
    vi.restoreAllMocks();
});

/** A message as the browser hands this window one from the vault's frame. */
const fromVault = (data: unknown) => void window.dispatchEvent(new MessageEvent("message", { data, origin: VAULT, source: target as unknown as MessageEventSource }));

type Posted = { type: string; id: string; service: string; account: string; request: Record<string, unknown> };
/**
 * Has `ask` asked, the stand-in say that it is loaded, and answers what was posted for it (the message, the origin
 * it was posted to, and whatever else was passed to `postMessage`), with the way to reply to it.
 */
const asked = async (ask: () => Promise<VaultAnswer>) => {
    const before = posts();
    const answer = ask();
    fromVault({ type: "vault-ready" });
    await vi.waitFor(() => expect(posts()).toBe(before + 1));
    const [message, to, ...more] = target.postMessage.mock.calls[before] as [Posted, string, ...unknown[]];
    return { answer, message, to, more, reply: (said: Record<string, unknown>) => fromVault({ type: "vault-reply", id: message.id, ...said }) };
};

describe("what Supervisor posts to the vault's frame", () => {
    it("EVERY TYPED ARRAY IN IT IS OF EXACTLY ITS OWN SIZE, at any depth: bytes cut out of a larger buffer leave without their neighbours. It goes to the vault's origin and no other, with NO TRANSFER LIST, and the request handed in is not changed", async () => {
        const larger = Uint8Array.from({ length: 200 }, (_, at) => at);
        const [digest, publicKey, deep] = [larger.subarray(10, 42), larger.subarray(50, 106), larger.subarray(120, 125)];
        const request = { op: "ks/sign", digest, publicKey, made: { up: [{ here: deep }] } };
        const { answer, message, to, more, reply } = await asked(() => vaultRequest("host", "host", request));
        expect(message).toEqual({ type: "vault-request", id: expect.any(String), service: "host", account: "host", request: { op: "ks/sign", digest: Uint8Array.from(digest), publicKey: Uint8Array.from(publicKey), made: { up: [{ here: Uint8Array.from(deep) }] } } });
        const sent = message.request as { digest: Uint8Array; publicKey: Uint8Array; made: { up: { here: Uint8Array }[] } };
        // THE FAULT: the request is posted as it was handed in (a browser then copies the whole buffer of 200 bytes with each array).
        expect([sent.digest, sent.publicKey, sent.made.up[0].here].map((array) => [array.byteLength, array.buffer.byteLength, array.byteOffset])).toEqual([
            [32, 32, 0],
            [56, 56, 0],
            [5, 5, 0],
        ]);
        // THE FAULTS: posted to every origin; a transfer list passed.
        expect([to, more]).toEqual([VAULT, []]);
        expect([request.digest === digest, digest.buffer.byteLength, hex(larger.subarray(0, 4))]).toEqual([true, 200, "00010203"]);
        reply({ ok: true, value: {} });
        expect((await answer).ok).toBe(true);
    });

    it.each([
        ["a bare ArrayBuffer", () => new ArrayBuffer(8), /is an ArrayBuffer: bytes are posted as a Uint8Array of their own size, and nothing was posted$/],
        ["a DataView", () => new DataView(new ArrayBuffer(8)), /is a DataView: .*nothing was posted$/],
        ["what cannot be looked into (a Map)", () => new Map([["digest", new Uint8Array(32)]]), /nothing was posted$/],
    ])("A REQUEST THAT HOLDS %s IS NOT POSTED: whoever asked is answered that in words, `invalid-input`, and the answer is not waited for", async (_name, thing, words) => {
        const before = posts();
        // (`50`: how long a posted request would wait for its answer. THE FAULT, the request posted, ends as `unavailable` then, not as this.)
        const answer = vaultRequest("host", "host", { op: "ks/sign", digest: new Uint8Array(32), made: { up: [thing()] } }, 50);
        // (The frame is loaded, so that the request comes to the post: the refusal is the walk's, there.)
        fromVault({ type: "vault-ready" });
        expect(await answer).toEqual({ ok: false, code: "invalid-input", message: expect.stringMatching(words) });
        expect(posts()).toBe(before);
    });

    it.each([
        ["a function", () => () => "what a function holds"],
        ["a symbol", () => Symbol("what a symbol is named")],
    ])("A REQUEST THAT HOLDS %s, which the walk lets through and a browser refuses to copy: whoever asked is answered `invalid-input` in words that repeat nothing of the request, and `vaultRequest` does not reject", async (_name, thing) => {
        // (`50`: as above. THE FAULTS: the post outside what answers the refusal (the call rejects); the browser's own words handed on (they repeat the value).)
        const answer = vaultRequest("host", "host", { op: "ks/sign", digest: new Uint8Array(32), made: { up: [thing()] } }, 50);
        fromVault({ type: "vault-ready" });
        expect(await answer).toEqual({ ok: false, code: "invalid-input", message: "the message cannot be copied to another window, and nothing was posted" });
    });
});

describe("what the vault's frame replies", () => {
    const SEAL = { op: "ks/seal", account: "alice", app: "chat", name: "notes", data: "00ff10" };
    const known = Uint8Array.from({ length: 37 }, (_, at) => (200 + 3 * at) & 0xff);

    it("SUPERVISOR'S OWN CODE IS HANDED THE REPLY'S BYTES AS THEY ARE: nothing in `vaultRequest` converts a member", async () => {
        const signature = Uint8Array.from({ length: 64 }, (_, at) => at);
        const own = await asked(() => vaultRequest("host", "host", { op: "ks/sign", digest: new Uint8Array(32), publicKey: new Uint8Array(56) }));
        own.reply({ ok: true, value: { signature } });
        // THE FAULT: the reply's value turned on its way, by the table to hex or into a copy.
        expect(((await own.answer).value as { signature: unknown }).signature).toBe(signature);
        // (And text is handed on as text: what reads it says what it is.)
        const text = await asked(() => vaultRequest("host", "host", { op: "ks/sign", digest: new Uint8Array(32), publicKey: new Uint8Array(56) }));
        text.reply({ ok: true, value: { signature: hex(signature) } });
        expect((await text.answer).value).toEqual({ signature: hex(signature) });
    });

    it("A PAGE'S `seal`, THROUGH THE DOOR: the page's hex is posted as bytes, and the reply's bytes are handed on as the hex of exactly those bytes", async () => {
        const door = await asked(() => hostAsksInText(SEAL));
        expect([door.message.service, door.message.account, door.message.request]).toEqual(["host", "host", { ...SEAL, data: Uint8Array.of(0, 255, 16) }]);
        // (The reply's bytes are cut out of a larger buffer here: the hex is of those bytes alone.)
        door.reply({ ok: true, value: { sealed: Uint8Array.of(0xee, ...known, 0xee).subarray(1, 38) } });
        // THE FAULT: the door hands the answer on as it came (the page's reader is handed bytes, and takes none).
        expect(sealAnswer("ks/seal", await door.answer)).toEqual({ ok: true, data: hex(known) });
    });

    it("A REPLY HOLDING TEXT WHERE BYTES BELONG IS NOT UNDERSTOOD: the door makes no bytes of it and passes no text on as the vault's bytes", async () => {
        const door = await asked(() => hostAsksInText(SEAL));
        door.reply({ ok: true, value: { sealed: hex(known) } });
        // THE FAULT: the door hands the answer on as it came (the text is taken for the sealed data).
        expect(sealAnswer("ks/seal", await door.answer)).toEqual({ ok: false, code: "unavailable", message: "the vault's answer was not understood" });
    });

    it("TEXT THE DOOR REFUSES IS NOT POSTED", async () => {
        const before = posts();
        expect(await hostAsksInText({ ...SEAL, data: "00FF10" })).toEqual({ ok: false, code: "invalid-input", message: "data: the data is hex text, two small letters a byte" });
        expect(posts()).toBe(before);
    });
});
