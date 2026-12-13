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

    it("the node's refusal is the node's own words; with none (or only the cause's name) the sentence of its cause", async () => {
        await expect(requireInBlock(refused("node", "0a000000", "unknown service account: alice"))).rejects.toThrow(/^unknown service account: alice$/);
        await expect(requireInBlock(refused("node", "01000000", ""))).rejects.toThrow("The transaction took too long to run.");
        await expect(requireInBlock(refused("node", "01000000", "timeout"))).rejects.toThrow("The transaction took too long to run.");
    });

    it("a 500 that is not JSON is the node's words for a refusal (a failed serve run), shown as they are", async () => {
        await expect(requireInBlock(new Response("transaction has expired\n", { status: 500 }))).rejects.toThrow(/^transaction has expired$/);
        // The same refusal as the node is to send it: the object, `trxId` the empty string.
        const object = { cause: "service", error: { trxId: "", actionIndex: null, service: null, method: null, bytes: "6e6f" }, text: "no" };
        await expect(requireInBlock(new Response(JSON.stringify(object), { status: 500 }))).rejects.toThrow(/^no$/);
    });

    it("a 500 with no body, or with JSON that is not the answer, says its answer could not be read", async () => {
        await expect(requireInBlock(new Response("", { status: 500 }))).rejects.toThrow(/its answer could not be read/);
        await expect(requireInBlock(new Response("{}", { status: 500 }))).rejects.toThrow(/its answer could not be read/);
    });

    it("a failed trial (status 200) carries the same object as `refusal`, read by the same reader", async () => {
        const refusal = { cause: "node", error: { trxId: ID, actionIndex: 0, service: "auth-sig", method: "setKey", bytes: "01000000" }, text: "timeout" };
        const reply = { level: "none", outcome: "trial_failed", id: ID, error: "timeout", refusal };
        await expect(requireInBlock(new Response(JSON.stringify(reply), { status: 200 }))).rejects.toThrow("The transaction took too long to run.");
        // RTransact's own refusal: the id and the bytes, no action.
        const own = { cause: "service", error: { trxId: ID, bytes: "6475706c6963617465207472616e73616374696f6e" }, text: "duplicate transaction" };
        await expect(requireInBlock(new Response(JSON.stringify({ ...reply, error: "duplicate transaction", refusal: own }), { status: 200 }))).rejects.toThrow(/^duplicate transaction$/);
    });

    it("one accepted and then not applied says the reply's error", async () => {
        await expect(requireInBlock(new Response(JSON.stringify({ level: "block", outcome: "failed", error: "no fuel" }), { status: 200 }))).rejects.toThrow("no fuel");
    });
});
