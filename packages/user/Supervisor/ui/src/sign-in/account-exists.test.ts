// WHETHER A NAME IS AN ACCOUNT, AS THE SIGN-IN PAGES ASK IT (./device.ts `accountsExist`, `accountExists`): one prepared
// query at the accounts service's `/pql`, held to the service's own bytes. The case is of
// packages/system/Accounts/test/vectors/accounts-pql.json (read, not copied, and taken BY ITS NAME there): its
// `prepared` pair is the request for the file's names and the answer the running service wrote to it. The node is
// stood in for at `fetch`: what it is asked is logged, what it answers is the case's.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

import { afterEach, describe, expect, it, vi } from "vitest";

import { authServicesQuery } from "../generated/accounts/auth-services.pql";
import { accountExists, accountsExist } from "./device";

type Case = { name: string; prepared: { values: { accountNames: string[] }; request: string; answer: string } };
const file = JSON.parse(readFileSync(resolve(import.meta.dirname, "../../../../../system/Accounts/test/vectors/accounts-pql.json"), "utf8")) as { cases: Case[] };
/** The file's case of several names asked at once, by its name there, word for word. */
const CASE = "the auth service of two accounts and of a name that is no account's";
const found = file.cases.find((c) => c.name === CASE);
if (!found) throw new Error(`accounts-pql.json has no case named "${CASE}"`);
const { prepared } = found;
const names = prepared.values.accountNames;
/** The file's rule: `nobody` is no account's name, and every other name of the case is an account's. */
const there = (asked: string[]) => asked.map((name) => name !== "nobody");

const hex = (bytes: Uint8Array) => Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
const bytesOf = (text: string) => Uint8Array.from(text.match(/../g) ?? [], (pair) => parseInt(pair, 16));
const utf8 = (text: string) => new TextEncoder().encode(text);

const ORIGIN = "https://accounts.example";
const SENTENCE = /^Could not read the account\.$/;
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
            if (url !== `${ORIGIN}/pql`) return { ok: false, status: 404, arrayBuffer: async () => new ArrayBuffer(0), json: async () => ({}) };
            return { ok: status === 200, status, arrayBuffer: async () => answer.slice().buffer, json: async () => JSON.parse(new TextDecoder().decode(answer)) as unknown };
        }),
    );
    return asked;
};
afterEach(() => vi.unstubAllGlobals());

describe("the question the sign-in pages ask the accounts service for names", () => {
    it("THE FILE'S REQUEST, BYTE FOR BYTE: for the file's names the page POSTs `prepared.request` to the service's `/pql` as a prepared query, with the token of who asks and past every cache; nothing is asked as text", async () => {
        const asked = node(bytesOf(prepared.answer));
        await accountsExist(ORIGIN, names, "t0k");
        expect(asked).toEqual([[`${ORIGIN}/pql`, "POST", "application/x-pql", "Bearer t0k", "no-store", prepared.request]]);
    });

    it("with no token nobody is named: the service answers this question to a visitor", async () => {
        const asked = node(bytesOf(prepared.answer));
        await accountsExist(ORIGIN, names);
        expect(asked.map((request) => request[3])).toEqual([undefined]);
    });

    it("ONE NAME (`accountExists`) IS ASKED BY THE SAME PREPARED QUERY, for that name and no other; and the file's answer, which is for three names, is not its answer: neither 'there' nor 'no account'", async () => {
        for (const name of names) {
            const asked = node(bytesOf(prepared.answer));
            await expect(accountExists(ORIGIN, name, "t0k"), name).rejects.toThrow(SENTENCE);
            expect(asked, name).toEqual([[`${ORIGIN}/pql`, "POST", "application/x-pql", "Bearer t0k", "no-store", hex(authServicesQuery.request({ accountNames: [utf8(name)] }))]]);
        }
    });
});

describe("the service's answer, read", () => {
    it("THE FILE'S ANSWER: each name in its place, in the order asked, and the name that is no account's is not there", async () => {
        node(bytesOf(prepared.answer));
        expect(await accountsExist(ORIGIN, names)).toEqual(there(names));
    });
});

describe("what is no answer to the question is never 'no account'", () => {
    const whole = bytesOf(prepared.answer);

    it.each([401, 404, 500, 503])("NOT ANSWERED: status %i, though the body is the file's good answer, is said in the pages' sentence", async (status) => {
        node(whole, status);
        await expect(accountsExist(ORIGIN, names)).rejects.toThrow(SENTENCE);
        // (The same world answers: the sentence above was the failed question's, not the stand-in's.)
        node(whole);
        expect(await accountsExist(ORIGIN, names)).toEqual(there(names));
    });

    // (No file holds a refusal or an answer "prepared for other definitions": the two are made here as the answer's
    // first byte says them, the refusal with words of this test's.)
    it.each([
        ["REFUSED by the service", Uint8Array.of(1, ...utf8("only for the account itself"))],
        ["PREPARED FOR OTHER DEFINITIONS than the service has", Uint8Array.of(2)],
        ["NO BYTES", new Uint8Array(0)],
        ["THE FILE'S ANSWER CUT after its first bytes", whole.subarray(0, 4)],
        ["THE FILE'S ANSWER CUT short of its end", whole.subarray(0, whole.length - 3)],
        ["AN ANSWER AS TEXT, which says no name is an account", utf8('{"data":{"getAccounts":[null,null,null]}}')],
    ])("%s: said in the pages' sentence", async (_way, answer) => {
        node(answer);
        await expect(accountsExist(ORIGIN, names)).rejects.toThrow(SENTENCE);
    });

    it("AN ANSWER FOR ANOTHER NUMBER OF NAMES THAN WERE ASKED: the file's answer is not an answer to fewer names, nor to more", async () => {
        for (const other of [names.slice(0, 1), names.slice(0, names.length - 1), [...names, names[0]]]) {
            node(bytesOf(prepared.answer));
            await expect(accountsExist(ORIGIN, other), other.join(" ")).rejects.toThrow(SENTENCE);
        }
    });

    it("A REQUEST THAT DID NOT REACH THE NODE fails as it failed", async () => {
        vi.stubGlobal(
            "fetch",
            vi.fn(async () => {
                throw new TypeError("Failed to fetch");
            }),
        );
        await expect(accountsExist(ORIGIN, names)).rejects.toThrow(/^Failed to fetch$/);
    });
});
