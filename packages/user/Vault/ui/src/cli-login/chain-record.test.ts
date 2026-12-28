// What is taken from the node's answer about an account, and how two
// writings of a public key are compared (chain-record.ts).
import { secp256k1 } from "@noble/curves/secp256k1";
import { afterEach, describe, expect, it, vi } from "vitest";

import { publicKeyHex } from "../passkey/account-keys";
import { NotSignedIn, keyId, readEnded, readRecord, recordOf, sameKey } from "./chain-record";

const secret = new Uint8Array(32).fill(7);
const hexKey = publicKeyHex(secret);
// The same key as the node writes it: PEM, with the point uncompressed.
const pem = (() => {
    const der = Uint8Array.from([
        0x30, 0x56, 0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x05, 0x2b, 0x81, 0x04, 0x00, 0x0a, 0x03, 0x42, 0x00,
        ...secp256k1.getPublicKey(secret, false),
    ]);
    return `-----BEGIN PUBLIC KEY-----\n${btoa(String.fromCharCode(...der))}\n-----END PUBLIC KEY-----\n`;
})();

describe("an account's record", () => {
    it("gives the state and the two keys with their sequence numbers", () => {
        expect(
            recordOf({ data: { account: { state: "Normal", owner: { key: pem, seq: "0" }, active: { key: hexKey, seq: 3 } } } }),
        ).toEqual({ state: "normal", owner: { key: pem, seq: 0n }, active: { key: hexKey, seq: 3n } });
    });
    it("is nothing for a name that is no account", () => {
        expect(recordOf({ data: { account: null } })).toBeUndefined();
    });
    it("is refused when the answer says nothing about the account (that is not \"no such account\")", () => {
        expect(() => recordOf({})).toThrow();
        expect(() => recordOf({ data: null })).toThrow();
        expect(() => recordOf({ data: {} })).toThrow();
        expect(() => recordOf({ data: { account: undefined } })).toThrow();
        expect(() => recordOf({ data: { account: "x" } })).toThrow();
        expect(() => recordOf({ data: { account: {} } })).toThrow();
        expect(() => recordOf(null)).toThrow();
        expect(() => recordOf([])).toThrow();
    });
    it("is refused when the answer is an error or not a record", () => {
        expect(() => recordOf({ errors: [{ message: "no" }] })).toThrow("no");
        expect(() => recordOf("x")).toThrow();
        expect(() => recordOf({ data: { account: { state: "normal", owner: { key: pem }, active: { key: pem, seq: "0" } } } })).toThrow();
        expect(() => recordOf({ data: { account: { state: "normal", owner: { key: pem, seq: "-1" }, active: { key: pem, seq: "0" } } } })).toThrow();
        expect(() => recordOf({ data: { account: { owner: { key: pem, seq: "0" }, active: { key: pem, seq: "0" } } } })).toThrow();
    });
});

// THE READ FAILS CLOSED. Whatever the node answers that is not a record (or
// a plain "no such account"), `readRecord` throws: the page then hands over
// nothing (e2e/cli-login.mjs has the same answers given to the page itself).
describe("reading the record through this host", () => {
    afterEach(() => vi.unstubAllGlobals());
    const good = { data: { account: { state: "normal", owner: { key: pem, seq: "0" }, active: { key: hexKey, seq: "2" } } } };
    const answers = (make: () => Response | Promise<Response>) => {
        const fetched = vi.fn(async (..._: unknown[]) => make());
        vi.stubGlobal("fetch", fetched);
        return fetched;
    };
    const json = (body: unknown, status = 200) =>
        new Response(typeof body === "string" ? body : JSON.stringify(body), { status, headers: { "Content-Type": "application/json" } });

    it("asks this host, at /proxy/auth-sig/graphql, for the one account, and gives its record", async () => {
        const fetched = answers(() => json(good));
        expect(await readRecord("alice")).toEqual({ state: "normal", owner: { key: pem, seq: 0n }, active: { key: hexKey, seq: 2n } });
        expect(fetched).toHaveBeenCalledTimes(1);
        const [url, init] = fetched.mock.calls[0] as [string, RequestInit];
        expect(url).toBe("/proxy/auth-sig/graphql");
        expect(init.method).toBe("POST");
        expect(init.body).toBe('{ account(name: "alice") { state owner { key seq } active { key seq } } }');
    });
    it("401 (the node does not know this browser): NotSignedIn", async () => {
        answers(() => json({ error: "sign-in required" }, 401));
        await expect(readRecord("alice")).rejects.toBeInstanceOf(NotSignedIn);
    });
    it("401 with a record in its body is still a refusal", async () => {
        answers(() => json(good, 401));
        await expect(readRecord("alice")).rejects.toBeInstanceOf(NotSignedIn);
    });
    it.each([403, 404, 429, 500, 502, 503])("%i: refused, though the body is a good record", async (status) => {
        answers(() => json(good, status));
        const failed = await readRecord("alice").catch((e) => e);
        expect(failed).toBeInstanceOf(Error);
        expect(failed).not.toBeInstanceOf(NotSignedIn);
    });
    it("the request does not arrive (the network fails, or it is aborted): refused", async () => {
        answers(() => Promise.reject(new TypeError("Failed to fetch")));
        await expect(readRecord("alice")).rejects.toThrow("Failed to fetch");
    });
    it("200 with errors: refused, also when a record comes with them", async () => {
        answers(() => json({ errors: [{ message: "sign-in required" }] }));
        await expect(readRecord("alice")).rejects.toThrow("sign-in required");
        answers(() => json({ ...good, errors: [{ message: "partly" }] }));
        await expect(readRecord("alice")).rejects.toThrow("partly");
    });
    it.each([
        ["not JSON", "<html>sign in</html>"],
        ["an empty body", ""],
        ["an answer with nothing in it", {}],
        ["no data", { data: null }],
        ["data without the account", { data: {} }],
        ["an account that is no record", { data: { account: { name: "alice" } } }],
        ["a record without its signing key", { data: { account: { state: "normal", owner: { key: pem, seq: "0" } } } }],
        ["a record whose sequence number is no number", { data: { account: { state: "normal", owner: { key: pem, seq: "0" }, active: { key: pem, seq: "x" } } } }],
        ["a list", [good]],
        ["a word", '"normal"'],
    ])("200 with %s: refused", async (_what, body) => {
        answers(() => json(body));
        await expect(readRecord("alice")).rejects.toBeInstanceOf(Error);
    });
    it("only `account: null` is \"no such account\"", async () => {
        answers(() => json({ data: { account: null } }));
        expect(await readRecord("alice")).toBeUndefined();
    });

    // HOW THE READ ENDED, for the pages that say what became of it (`readEnded`): a read that failed is one of two
    // things, and they are not the same thing to a person. The node REFUSED it (it does not know this browser), which
    // asking again does not mend; or it COULD NOT BE ASKED, which asking again may.
    it("HOW IT ENDED, a record: the record, and nothing of a failure", async () => {
        answers(() => json(good));
        expect(await readEnded(readRecord("alice"))).toEqual({ chain: { state: "normal", owner: { key: pem, seq: 0n }, active: { key: hexKey, seq: 2n } } });
    });
    it("HOW IT ENDED, `account: null`: read, and no record; nothing of a failure", async () => {
        answers(() => json({ data: { account: null } }));
        expect(await readEnded(readRecord("alice"))).toEqual({ chain: undefined });
    });
    it("HOW IT ENDED, 401: REFUSED, and no record, also where a record is in its body", async () => {
        answers(() => json(good, 401));
        expect(await readEnded(readRecord("alice"))).toEqual({ chain: undefined, failed: "refused" });
    });
    it.each<[string, () => Response | Promise<Response>]>([
        ["403", () => json(good, 403)],
        ["500", () => json(good, 500)],
        ["503", () => json(good, 503)],
        ["the request does not arrive", () => Promise.reject(new TypeError("Failed to fetch"))],
        ["200 with errors", () => json({ ...good, errors: [{ message: "sign-in required" }] })],
        ["200 with what is no answer about an account", () => json({ data: {} })],
    ])("HOW IT ENDED, %s: IT COULD NOT BE ASKED, which is not a refusal; no record", async (_what, answer) => {
        answers(answer);
        expect(await readEnded(readRecord("alice"))).toEqual({ chain: undefined, failed: "unread" });
    });
});

describe("two writings of a key", () => {
    it("are the same key whether PEM or hex, compressed or not", () => {
        expect(keyId(pem)).toBe(keyId(hexKey));
        expect(sameKey(pem, hexKey)).toBe(true);
    });
    it("are not, for another key or for something that is no key", () => {
        expect(sameKey(pem, publicKeyHex(new Uint8Array(32).fill(8)))).toBe(false);
        expect(sameKey(pem, "zz")).toBe(false);
        expect(sameKey("", hexKey)).toBe(false);
    });
});
