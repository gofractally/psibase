// @vitest-environment node
// A plugin's reads through the host (host.ts): every answer says its block
// (`read`), a read of a block or later is asked again while the node
// answers below it (`read_at`), no read is below the block of the session's
// own last applied transaction (the floor), a receipt names its block, and
// a service the host does not have is refused in the one form a plugin
// recognises. The rules are those of rust/clpsi/src/driver.rs.
import { describe, expect, it } from "vitest";

import type { HostCall } from "./broker";
import { ASK_AGAIN, type Channel, ClientHost, type HostDeps, type Stamped, type SubmitRequest, type Submitted, UNKNOWN_METHOD, toHex } from "./host";
import { memorySubscribed } from "./subscribed";
import { memoryVouches } from "./vouches";

const turns = () => new Promise((r) => setTimeout(r, 5));
const text = (s: string) => new TextEncoder().encode(s);
const ID = "ab".repeat(32);

/** A host whose node answers each read with the next of `answers` (the last one again when they run out). */
const made = (answers: Stamped[], submitted: Submitted = { id: "", block: 0 }) => {
    const reads: string[] = [];
    const waits: number[] = [];
    const replies: { id: number; method: string; json: string }[] = [];
    let next = 0;
    const host = new ClientHost({
        user: "alice",
        chain: "c0ffee",
        vouches: memoryVouches(),
        subscribed: memorySubscribed(),
        read: async (app: string, contentType: string, body: Uint8Array) => {
            reads.push(`${app} ${contentType} ${new TextDecoder().decode(body)}`);
            return answers[Math.min(next++, answers.length - 1)];
        },
        query: async () => {
            throw new Error("a plugin's read is not made unstamped");
        },
        submit: async (_request: SubmitRequest) => submitted,
        enteredAs: async () => "alice",
        now: () => 0,
        // (No time passes in the test: what is waited is counted.)
        setTimeout: (run: () => void, ms: number) => (waits.push(ms), queueMicrotask(run)),
        clearTimeout: () => undefined,
        log: () => undefined,
    } as unknown as HostDeps);
    const inner = host as unknown as {
        open: Map<number, { channel: Channel; id: number }>;
        hostCall(call: HostCall): void;
        answer(id: number, method: string, json: string): void;
    };
    inner.answer = (id, method, json) => void replies.push({ id, method, json });
    let last = 100;
    const call = (method: string, args: unknown, from = { app: "tokens2", origin: "tokens2", root: 7 }) => {
        const id = ++last;
        inner.hostCall({ id, from: from.app, notification: false, confirm: false, method, json: JSON.stringify(args), ...from } as HostCall);
        return id;
    };
    const answerTo = async (id: number) => {
        for (let i = 0; i < 200 && !replies.some((a) => a.id === id); ++i) await turns();
        const found = replies.find((a) => a.id === id)!;
        return { method: found.method, value: JSON.parse(found.json) };
    };
    const page = (app: string, root: number) => inner.open.set(root, { channel: { app, send: () => undefined }, id: 1 });
    return { call, answerTo, reads, waits, page };
};
const request = { content_type: "application/graphql", body: toHex(text("{ balances }")) };
const waitsToAskAgain = (waits: number[]) => waits.filter((ms) => ms === ASK_AGAIN.ms).length;

describe("a plugin's read says its block", () => {
    it("`read`: the answer's bytes with the block and its id, as the node stamped them", async () => {
        const h = made([{ body: text("answer"), block: 41, id: ID }]);
        const got = await h.answerTo(h.call("read", { request }));
        expect(got).toEqual({ method: "ok", value: { body: toHex(text("answer")), block: { number: 41, id: ID } } });
        expect(h.reads).toEqual(["tokens2 application/graphql { balances }"]);
    });
    it("`read` of a node that says no block: the bytes, and no block (never block 0)", async () => {
        const h = made([{ body: text("answer"), block: 0 }]);
        expect((await h.answerTo(h.call("read", { request }))).value).toEqual({ body: toHex(text("answer")), block: null });
    });
    it("`query` is the same read, answered with the bytes alone", async () => {
        const h = made([{ body: text("answer"), block: 41, id: ID }]);
        expect(await h.answerTo(h.call("query", { request }))).toEqual({ method: "ok", value: toHex(text("answer")) });
    });
    it("a read the node refuses fails with the node's reason", async () => {
        const refused = new ClientHost({
            user: "alice",
            read: async () => {
                throw new Error("refused: the node refused the query (400): bad");
            },
            now: () => 0,
            setTimeout: () => undefined,
            clearTimeout: () => undefined,
            log: () => undefined,
        } as unknown as HostDeps);
        const replies: { method: string; json: string }[] = [];
        (refused as unknown as { answer(id: number, method: string, json: string): void }).answer = (_id, method, json) => void replies.push({ method, json });
        (refused as unknown as { hostCall(call: HostCall): void }).hostCall({ id: 1, from: "tokens2", app: "tokens2", origin: "tokens2", root: 0, notification: false, confirm: false, method: "read", json: JSON.stringify({ request }) } as HostCall);
        await turns();
        expect(replies).toEqual([{ method: "error", json: JSON.stringify("refused: the node refused the query (400): bad") }]);
    });
});

describe("`read_at`: a read of a block or later", () => {
    it("is answered at once when the node's answer is of that block or later", async () => {
        const h = made([{ body: text("a"), block: 50, id: ID }]);
        const got = await h.answerTo(h.call("read_at", { request, at_least: 50 }));
        expect(got.value.block).toEqual({ number: 50, id: ID });
        expect(h.reads).toHaveLength(1);
        expect(waitsToAskAgain(h.waits)).toBe(0);
    });
    it("is asked again while the node answers below it, then answered with the first answer that is not", async () => {
        const h = made([
            { body: text("old"), block: 48, id: ID },
            { body: text("old"), block: 49, id: ID },
            { body: text("new"), block: 51, id: ID },
        ]);
        const got = await h.answerTo(h.call("read_at", { request, at_least: 50 }));
        expect(got.value).toEqual({ body: toHex(text("new")), block: { number: 51, id: ID } });
        expect(h.reads).toHaveLength(3);
        expect(waitsToAskAgain(h.waits)).toBe(2);
    });
    it("is BOUNDED: after the last asking the answer is given as it is, and its stamp says it is earlier", async () => {
        const h = made([{ body: text("old"), block: 48, id: ID }]);
        const got = await h.answerTo(h.call("read_at", { request, at_least: 50 }));
        expect(got).toEqual({ method: "ok", value: { body: toHex(text("old")), block: { number: 48, id: ID } } });
        expect(h.reads).toHaveLength(1 + ASK_AGAIN.times);
        expect(waitsToAskAgain(h.waits)).toBe(ASK_AGAIN.times);
    });
    it("an answer with no stamp is taken as it is: nothing says it is too early", async () => {
        const h = made([{ body: text("a"), block: 0 }]);
        const got = await h.answerTo(h.call("read_at", { request, at_least: 50 }));
        expect(got.value.block).toBeNull();
        expect(h.reads).toHaveLength(1);
    });
});

describe("the session's floor: nothing is read below the block of its own last applied transaction", () => {
    const send = (h: ReturnType<typeof made>) => {
        h.page("tokens2", 7);
        return h.call("submit", { actions: [{ service: "tokens2", method: "transfer", data: "010203" }] });
    };
    it("a receipt names the block the transaction is in", async () => {
        const h = made([], { id: "", block: 60 });
        expect(await h.answerTo(send(h))).toEqual({ method: "ok", value: { id: "", block: { number: 60, id: "" } } });
    });
    it("a receipt of a node that did not say the block names none", async () => {
        for (const block of [0, undefined, NaN, -1]) {
            const h = made([], { id: "", block: block as number });
            expect((await h.answerTo(send(h))).value).toEqual({ id: "", block: null });
        }
    });
    it("after it, `read` and `query` are asked again while the node answers below that block; `read_at` of an earlier block too", async () => {
        const below = { body: text("before"), block: 59, id: ID };
        const at = { body: text("after"), block: 60, id: ID };
        for (const [method, args] of [
            ["read", { request }],
            ["query", { request }],
            ["read_at", { request, at_least: 10 }],
        ] as const) {
            const h = made([below, below, at], { id: "", block: 60 });
            await h.answerTo(send(h));
            const got = await h.answerTo(h.call(method, args));
            expect(h.reads, method).toHaveLength(3);
            expect(method === "query" ? got.value : got.value.body, method).toBe(toHex(text("after")));
        }
    });
    it("a receipt that names no block but says where to read from (the node named none: the reply's stamp): no block in the receipt, and reads are not below that block", async () => {
        const h = made([{ body: text("before"), block: 59, id: ID }, { body: text("after"), block: 60, id: ID }], { id: "", block: 0, floor: 60 });
        expect((await h.answerTo(send(h))).value).toEqual({ id: "", block: null });
        const got = await h.answerTo(h.call("read", { request }));
        expect(h.reads).toHaveLength(2);
        expect(got.value.block.number).toBe(60);
    });
    it("`read_at` of a later block than the floor waits for that block", async () => {
        const h = made([{ body: text("x"), block: 60, id: ID }, { body: text("y"), block: 70, id: ID }], { id: "", block: 60 });
        await h.answerTo(send(h));
        const got = await h.answerTo(h.call("read_at", { request, at_least: 70 }));
        expect(got.value.block.number).toBe(70);
    });
    it("before any transaction there is no floor: an answer of any block is taken", async () => {
        const h = made([{ body: text("a"), block: 3, id: ID }]);
        await h.answerTo(h.call("read", { request }));
        expect(h.reads).toHaveLength(1);
    });
    it("the floor only rises", async () => {
        const h = made([{ body: text("a"), block: 60, id: ID }], { id: "", block: 60 });
        await h.answerTo(send(h));
        // (A later receipt that names an earlier block, or none, does not lower it.)
        const lower = made([{ body: text("a"), block: 59, id: ID }, { body: text("b"), block: 60, id: ID }], { id: "", block: 60 });
        await lower.answerTo(send(lower));
        await lower.answerTo(lower.call("read", { request }));
        expect(lower.reads).toHaveLength(2);
    });
});

describe("a service the host does not have", () => {
    it("is refused in the form a plugin recognises as an unknown method, with no kind before it", async () => {
        const h = made([]);
        const got = await h.answerTo(h.call("read_through_time", { request }));
        expect(got).toEqual({ method: "error", value: "no such method: read_through_time" });
        expect(UNKNOWN_METHOD).toBe("no such method: ");
    });
});
