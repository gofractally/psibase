// HOW AN ACCOUNT SIGNS, read from the chain: the answer decides who makes a client plugin's transaction.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

import { describe, expect, it } from "vitest";

import { recordRequest } from "../../../../Vault/ui/src/auth-record";
import { readSigner } from "./how-signed";

// THE AUTH SERVICE'S OWN ANSWERS (packages/system/AuthSig/test/vectors/record-pql.json; read, not copied): written by
// the running service, each beside the record it is of.
type Case = { account: string; record: null | { active: { checker: string; key: string } }; answer: string };
const file = JSON.parse(readFileSync(resolve(import.meta.dirname, "../../../../../system/AuthSig/test/vectors/record-pql.json"), "utf8")) as { cases: Case[] };
const bytes = (digits: string) => Uint8Array.from(digits.match(/../g) ?? [], (pair) => parseInt(pair, 16));
const the = (account: string) => file.cases.find((c) => c.account === account)!;
const chain = (authService: unknown, recorded?: Uint8Array) => {
    const asked: [string, string | Uint8Array][] = [];
    return {
        asked,
        ask: async (service: string, query: string) => (asked.push([service, query]), authService === undefined ? undefined : JSON.stringify({ data: { getAccount: authService === null ? null : { authService } } })),
        askPrepared: async (service: string, request: Uint8Array) => (asked.push([service, request]), recorded),
    };
};

describe("readSigner", () => {
    it("an account of auth-sig signs with the key its record holds for its devices, checked by the code whose hash the record holds beside it", async () => {
        for (const account of ["alice", "carol", "dave", "erin"]) {
            const { ask, askPrepared, asked } = chain("auth-sig", bytes(the(account).answer));
            const active = the(account).record!.active;
            expect(await readSigner(account, ask, askPrepared)).toEqual({ is: "key", key: bytes(active.key), verifier: bytes(active.checker) });
            expect(asked).toEqual([
                ["accounts", `query { getAccount(accountName: "${account}") { authService } }`],
                ["auth-sig", recordRequest(account)],
            ]);
        }
    });

    it("an account of auth-any signs with none, and its record is not asked for", async () => {
        const { ask, askPrepared, asked } = chain("auth-any");
        expect(await readSigner("alice", ask, askPrepared)).toEqual({ is: "none" });
        expect(asked).toHaveLength(1);
    });

    it("an account of any other auth service signs another way: the service is named, and no key is read", async () => {
        for (const service of ["auth-delg", "auth-multi", "auth-none", "auth-sigx"]) {
            const { ask, askPrepared, asked } = chain(service);
            expect(await readSigner("alice", ask, askPrepared)).toEqual({ is: "other", service });
            expect(asked).toHaveLength(1);
        }
    });

    it("WHERE THE CHAIN DID NOT SAY, NOTHING IS ASSUMED: no answer, no such account, an answer that is no answer; and for auth-sig no record, an unanswered question, bytes that are no record", async () => {
        for (const said of [undefined, null, "", 7])
            await expect(readSigner("alice", chain(said).ask, chain(said).askPrepared)).rejects.toThrow("host: how alice signs could not be read from the chain: nothing was signed");
        const garbled = chain("auth-sig");
        garbled.ask = async () => "not json";
        await expect(readSigner("alice", garbled.ask, garbled.askPrepared)).rejects.toThrow("host: how alice signs could not be read from the chain: nothing was signed");
        for (const recorded of [undefined, bytes(the("nobody").answer), Uint8Array.of(1, 2, 3)]) {
            const { ask, askPrepared } = chain("auth-sig", recorded);
            await expect(readSigner("alice", ask, askPrepared)).rejects.toThrow("host: alice's key could not be read from the chain: nothing was signed");
        }
    });
});
