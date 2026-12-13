// What a sign-in transaction's push says to the person (push-reply.ts).
import { describe, expect, it } from "vitest";

import { requireInBlock } from "./push-reply";

const ID = "cd".repeat(32);
const refused = (cause: string, bytes: string, text: string) =>
    new Response(JSON.stringify({ cause, error: { trxId: ID, actionIndex: 0, service: "auth-sig", method: "setKey", bytes }, text }), { status: 500 });

describe("the answer to a sign-in transaction's push", () => {
    it("a transaction in a block passes", async () => {
        await expect(requireInBlock(new Response(JSON.stringify({ level: "block", outcome: "ok" }), { status: 200 }))).resolves.toBeUndefined();
    });

    it("a service's refusal is shown in its own words, with no service name before them", async () => {
        await expect(requireInBlock(refused("service", "00", "the key is already the account's"))).rejects.toThrow(/^the key is already the account's$/);
    });

    it("the node's refusal is the sentence of its cause", async () => {
        await expect(requireInBlock(refused("node", "01000000", "timeout"))).rejects.toThrow("The transaction took too long to run.");
    });

    it("a 500 that is not the answer says so, and shows no raw body as the reason", async () => {
        await expect(requireInBlock(new Response("service 'auth-sig' aborted with message: no", { status: 500 }))).rejects.toThrow(/its answer could not be read/);
    });

    it("one accepted and then not applied says the reply's error", async () => {
        await expect(requireInBlock(new Response(JSON.stringify({ level: "block", outcome: "failed", error: "no fuel" }), { status: 200 }))).rejects.toThrow("no fuel");
    });
});
