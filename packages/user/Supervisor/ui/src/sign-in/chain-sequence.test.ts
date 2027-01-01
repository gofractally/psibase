// AN ACCOUNT'S LAST SEQUENCE AS A SIGN-IN PAGE ASKS IT (./owner-tx.ts `chainSequence`, asked after the node refused
// a transaction for its sequence): one prepared query at the accounts service's `/pql`, held to the service's own
// bytes. The two cases are of packages/system/Accounts/test/vectors/accounts-pql.json, read and not copied, each
// taken BY ITS NAME there (../test/held-sequence.ts, which also says how the number an answer holds is known here
// without this reader). The node is stood in for at `fetch`: what it is asked is logged, what it answers is set.
import { afterEach, describe, expect, it, vi } from "vitest";

import { heldSequence } from "../test/held-sequence";
import { chainSequence } from "./owner-tx";

// (The log of what this origin sent is not what is looked at here.)
vi.mock("../host/signed-log", () => ({ noteSending: () => undefined, noteResponse: () => undefined }));

const { account, nobody } = heldSequence;

const hex = (bytes: Uint8Array) => Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
const utf8 = (text: string) => new TextEncoder().encode(text);

const NET = { siblingOrigin: (service: string) => `https://${service}.net.example`, token: "a-token" };
const ADDRESS = "https://accounts.net.example/pql";
/**
 * The node: the question answered with `answer` (`status` other than 200: not answered). `asked`: each request as it
 * left (address, method, content type, who asks, how a cache is treated, body: bytes as hex, text as it is).
 */
const node = (answer: Uint8Array, status = 200) => {
    const asked: unknown[][] = [];
    vi.stubGlobal(
        "fetch",
        vi.fn(async (url: string, init: { method: string; headers: Record<string, string>; body: Uint8Array | string; cache?: string }) => {
            asked.push([url, init.method, init.headers["Content-Type"], init.headers.Authorization, init.cache, typeof init.body === "string" ? init.body : hex(init.body)]);
            // (Any other door: not the service's prepared one. A page that asks there is answered nothing it can read.)
            if (url !== ADDRESS) return { ok: false, status: 404, arrayBuffer: async () => new ArrayBuffer(0), json: async () => ({}) };
            return { ok: status === 200, status, arrayBuffer: async () => answer.slice().buffer, json: async () => JSON.parse(new TextDecoder().decode(answer)) as unknown };
        }),
    );
    return asked;
};
afterEach(() => vi.unstubAllGlobals());

describe("the question a sign-in page asks the accounts service for an account's last sequence", () => {
    it.each([
        ["AN ACCOUNT", account],
        ["A NAME THAT IS NO ACCOUNT'S", nobody],
    ])("THE FILE'S REQUEST FOR %s, BYTE FOR BYTE: POSTed once to the service's `/pql` as a prepared query, with the token of who asks and past every cache; nothing is asked as text", async (_of, held) => {
        const asked = node(held.answer());
        await chainSequence(NET, held.name);
        expect(asked).toEqual([[ADDRESS, "POST", "application/x-pql", "Bearer a-token", "no-store", held.request]]);
    });

    it("with no token nobody is named", async () => {
        const asked = node(account.answer());
        await chainSequence({ ...NET, token: "" }, account.name);
        expect(asked.map((request) => request[3])).toEqual([undefined]);
    });
});

describe("the service's answer, read", () => {
    it("THE FILE'S ANSWER FOR AN ACCOUNT: the sequence the answer holds, which is above zero", async () => {
        node(account.answer());
        expect(await chainSequence(NET, account.name)).toBe(account.last);
    });

    it("THE FILE'S ANSWER FOR A NAME THAT IS NO ACCOUNT'S: no sequence at all, and not zero", async () => {
        node(nobody.answer());
        expect(await chainSequence(NET, nobody.name)).toBeUndefined();
    });
});

describe("what is no answer to the question gives no sequence: it could not be read", () => {
    const whole = account.answer();

    it.each([401, 404, 500, 503])("NOT ANSWERED: status %i, though the body is the file's good answer", async (status) => {
        node(whole, status);
        expect(await chainSequence(NET, account.name)).toBeUndefined();
        // (The same world answers: what was read above was the failed question's, not the stand-in's.)
        node(whole);
        expect(await chainSequence(NET, account.name)).toBe(account.last);
    });

    // (No file holds a refusal or an answer "prepared for other definitions": the two are made here as the answer's
    // first byte says them, the refusal with words of this test's.)
    it.each([
        ["REFUSED by the service", Uint8Array.of(1, ...utf8("only for the account itself"))],
        ["PREPARED FOR OTHER DEFINITIONS than the service has", Uint8Array.of(2)],
        ["NO BYTES", new Uint8Array(0)],
        ["THE FILE'S ANSWER CUT after its first bytes", whole.subarray(0, 4)],
        ["THE FILE'S ANSWER CUT short of its end", whole.subarray(0, whole.length - 3)],
        ["AN ANSWER AS TEXT, which says the file's number", utf8(JSON.stringify({ data: { getAccount: { txSequence: account.last } } }))],
    ])("%s", async (_way, answer) => {
        node(answer);
        expect(await chainSequence(NET, account.name)).toBeUndefined();
    });

    it("A REQUEST THAT DID NOT REACH THE NODE", async () => {
        vi.stubGlobal(
            "fetch",
            vi.fn(async () => {
                throw new TypeError("Failed to fetch");
            }),
        );
        expect(await chainSequence(NET, account.name)).toBeUndefined();
    });
});
