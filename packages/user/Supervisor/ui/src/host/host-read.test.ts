// @vitest-environment node
// A plugin's reads through the host (host.ts): every answer says its block
// (`read`), a read of a block or later is asked again while the node
// answers below it (`read_at`), no read is below the block of the session's
// own last applied transaction (the floor), a receipt names its block, and
// a service the host does not have is refused in the one form a plugin
// recognises. The rules are those of rust/psicl/src/driver.rs.
import { describe, expect, it } from "vitest";

import type { HostCall } from "./broker";
import { ASK_AGAIN as READ_AGAIN } from "./floor";
import { ASK_AGAIN, type Channel, ClientHost, type HostDeps, type Stamped, type SubmitRequest, type Submitted, UNKNOWN_METHOD, toHex } from "./host";
import { memorySubscribed } from "./subscribed";
import { appliedOf, handedOut } from "../test/handed-out";

const turns = () => new Promise((r) => setTimeout(r, 5));
const text = (s: string) => new TextEncoder().encode(s);
const ID = "ab".repeat(32);

/** A host whose node answers each read with the next of `answers` (the last one again when they run out). */
const made = (answers: Stamped[], submitted: Submitted = { id: "", block: 0 }) => {
    const reads: string[] = [];
    const waits: number[] = [];
    const replies: { id: number; method: string; json: string }[] = [];
    let next = 0;
    /** The node's head as `headStamp` answers it, turn by turn (the last one again), and what was asked and sent. */
    const extra = { heads: [0] as number[], stamps: 0, submits: 0 };
    const host = new ClientHost({
        user: "alice",
        chain: "c0ffee",
        subscribed: memorySubscribed(),
        read: async (app: string, contentType: string, body: Uint8Array) => {
            reads.push(`${app} ${contentType} ${new TextDecoder().decode(body)}`);
            return answers[Math.min(next++, answers.length - 1)];
        },
        query: async () => {
            throw new Error("a plugin's read is not made unstamped");
        },
        submit: async (_request: SubmitRequest) => (++extra.submits, submitted),
        headStamp: async () => (++extra.stamps, extra.heads[Math.min(extra.stamps - 1, extra.heads.length - 1)] ?? 0),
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
        applied(id: number, packed: Uint8Array): void;
    };
    inner.answer = (id, method, json) => void replies.push({ id, method, json });
    // (A transaction that was applied is answered by one packed `Applied`, the receipt: noted as `applied`, with the members the record has.)
    inner.applied = (id, packed) => void replies.push({ id, method: "applied", json: JSON.stringify(appliedOf(packed)) });
    let last = 100;
    // (A transaction is handed over as the broker hands one out, one packed record: ../test/handed-out.ts writes it from the arguments.)
    const call = (method: string, args: unknown, from = { app: "tokens", origin: "tokens", root: 7 }) => {
        const id = ++last;
        inner.hostCall(handedOut({ id, from: from.app, own: from.origin === from.app && from.root !== 0, notification: false, confirm: false, method, json: JSON.stringify(args), ...from }));
        return id;
    };
    const answerTo = async (id: number) => {
        for (let i = 0; i < 200 && !replies.some((a) => a.id === id); ++i) await turns();
        const found = replies.find((a) => a.id === id)!;
        return { method: found.method, value: JSON.parse(found.json) };
    };
    const page = (app: string, root: number) => inner.open.set(root, { channel: { app, send: () => undefined }, id: 1 });
    return { call, answerTo, reads, waits, page, extra, host };
};
const request = { content_type: "application/graphql", body: toHex(text("{ balances }")) };
/** The pauses before asking again: a read's (floor.ts) and the head's before a write (host.ts). */
const waitsToAskAgain = (waits: number[]) => waits.filter((ms) => ms === READ_AGAIN.ms || ms === ASK_AGAIN.ms).length;

describe("a plugin's read says its block", () => {
    it("`read`: the answer's bytes with the block and its id, as the node stamped them", async () => {
        const h = made([{ body: text("answer"), block: 41, id: ID }]);
        const got = await h.answerTo(h.call("read", { request }));
        expect(got).toEqual({ method: "ok", value: { body: toHex(text("answer")), block: { number: 41, id: ID } } });
        expect(h.reads).toEqual(["tokens application/graphql { balances }"]);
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
        (refused as unknown as { hostCall(call: HostCall): void }).hostCall({ id: 1, from: "tokens", app: "tokens", origin: "tokens", root: 0, own: false, notification: false, method: "read", json: JSON.stringify({ request }) });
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
        expect(h.reads).toHaveLength(1 + READ_AGAIN.times);
        expect(waitsToAskAgain(h.waits)).toBe(READ_AGAIN.times);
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
        h.page("tokens", 7);
        return h.call("submit", { actions: [{ service: "tokens", method: "transfer", data: "010203" }] });
    };
    it("a receipt names the block the transaction is in", async () => {
        const h = made([], { id: "", block: 60 });
        expect(await h.answerTo(send(h))).toEqual({ method: "applied", value: { block: { number: 60, id: "" } } });
    });
    it("a receipt of a node that did not say the block names none", async () => {
        for (const block of [0, undefined, NaN, -1]) {
            const h = made([], { id: "", block: block as number });
            // (The record has no block: not one numbered 0.)
            expect(await h.answerTo(send(h)), String(block)).toEqual({ method: "applied", value: {} });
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
        expect((await h.answerTo(send(h))).value).toEqual({});
        const got = await h.answerTo(h.call("read", { request }));
        expect(h.reads).toHaveLength(2);
        expect(got.value.block.number).toBe(60);
    });
    it("`read_at` of a later block than the floor waits for that block", async () => {
        const h = made([{ body: text("x"), block: 60, id: ID }, { body: text("y"), block: 62, id: ID }], { id: "", block: 60 });
        await h.answerTo(send(h));
        const got = await h.answerTo(h.call("read_at", { request, at_least: 62 }));
        expect(got.value.block.number).toBe(62);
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

describe("the floor holds for a WRITE: a transaction is not sent while the node's head is below the block of the one before", () => {
    const send = (h: ReturnType<typeof made>) => {
        h.page("tokens", 7);
        return h.call("submit", { actions: [{ service: "tokens", method: "transfer", data: "010203" }] });
    };
    it("the first transaction of a session asks nothing", async () => {
        const h = made([], { id: "", block: 60 });
        expect((await h.answerTo(send(h))).method).toBe("applied");
        expect(h.extra).toMatchObject({ stamps: 0, submits: 1 });
    });
    it("the next one right after the receipt: the head is asked for until it is at that block, and only then is it sent", async () => {
        const h = made([], { id: "", block: 60 });
        h.extra.heads = [59, 59, 60];
        await h.answerTo(send(h));
        const second = send(h);
        // (While the head is asked for, nothing more has been sent.)
        expect(h.extra.submits).toBe(1);
        expect((await h.answerTo(second)).method).toBe("applied");
        expect(h.extra).toMatchObject({ stamps: 3, submits: 2 });
        expect(waitsToAskAgain(h.waits)).toBe(2);
    });
    it("normally one request: the head is already there when it is asked", async () => {
        const h = made([], { id: "", block: 60 });
        h.extra.heads = [60];
        await h.answerTo(send(h));
        expect((await h.answerTo(send(h))).method).toBe("applied");
        expect(h.extra).toMatchObject({ stamps: 1, submits: 2 });
        expect(waitsToAskAgain(h.waits)).toBe(0);
    });
    it("NO request when a stamp at or above the floor was already seen (a read after the receipt)", async () => {
        const h = made([{ body: text("after"), block: 61, id: ID }], { id: "", block: 60 });
        await h.answerTo(send(h));
        await h.answerTo(h.call("read", { request }));
        expect((await h.answerTo(send(h))).method).toBe("applied");
        expect(h.extra).toMatchObject({ stamps: 0, submits: 2 });
    });
    it("a receipt that named no block gave the reply's own stamp: the head was there, nothing is asked", async () => {
        const h = made([], { id: "", block: 0, floor: 60 });
        await h.answerTo(send(h));
        expect((await h.answerTo(send(h))).method).toBe("applied");
        expect(h.extra).toMatchObject({ stamps: 0, submits: 2 });
    });
    it("at the bound it FAILS as the host's (the node has not reached the block), it was not sent, and nothing is re-sent", async () => {
        const h = made([], { id: "", block: 60 });
        h.extra.heads = [59];
        await h.answerTo(send(h));
        const got = await h.answerTo(send(h));
        expect(got.method).toBe("error");
        expect(String(got.value)).toMatch(/^host: the node has not reached block 60.*last seen at block 59.*not sent/);
        expect(h.extra.submits).toBe(1);
        expect(h.extra.stamps).toBe(ASK_AGAIN.times);
    });
    it("a head that cannot be learned is not taken for reached", async () => {
        const h = made([], { id: "", block: 60 });
        h.extra.heads = [0, 0, 60];
        await h.answerTo(send(h));
        expect((await h.answerTo(send(h))).method).toBe("applied");
        expect(h.extra).toMatchObject({ stamps: 3, submits: 2 });
    });
});

describe("a host told the block of the user's transaction of a moment ago (a frame's hello: the host that held the floor ended with its only tab)", () => {
    const send = (h: ReturnType<typeof made>) => {
        h.page("tokens", 7);
        return h.call("submit", { actions: [{ service: "tokens", method: "transfer", data: "010203" }] });
    };
    it("holds its FIRST read while the node answers below that block, and answers when the head reaches it", async () => {
        const below = { body: text("no profile yet"), block: 59, id: ID };
        const at = { body: text("what was saved"), block: 60, id: ID };
        for (const [method, args] of [
            ["read", { request }],
            ["query", { request }],
            ["read_at", { request, at_least: 10 }],
        ] as const) {
            const h = made([below, below, at]);
            h.host.notBelow(60);
            const got = await h.answerTo(h.call(method, args));
            expect(h.reads, method).toHaveLength(3);
            expect(waitsToAskAgain(h.waits), method).toBe(2);
            expect(method === "query" ? got.value : got.value.body, method).toBe(toHex(text("what was saved")));
        }
    });
    it("holds nothing once the node is there: a read at that block or later is answered at once, and so is every read after it", async () => {
        const h = made([{ body: text("a"), block: 60, id: ID }]);
        h.host.notBelow(60);
        await h.answerTo(h.call("read", { request }));
        await h.answerTo(h.call("read", { request }));
        expect(h.reads).toHaveLength(2);
        expect(waitsToAskAgain(h.waits)).toBe(0);
    });
    it("holds its first WRITE too: not sent until the head is at that block", async () => {
        const h = made([], { id: "", block: 61 });
        h.extra.heads = [59, 60];
        h.host.notBelow(60);
        const first = send(h);
        expect(h.extra.submits).toBe(0);
        expect((await h.answerTo(first)).method).toBe("applied");
        expect(h.extra).toMatchObject({ stamps: 2, submits: 1 });
    });
    it("is BOUNDED as the session's own floor is: a node that never reaches it is answered from as it is, its stamp saying so", async () => {
        const h = made([{ body: text("old"), block: 58, id: ID }]);
        h.host.notBelow(60);
        const got = await h.answerTo(h.call("read", { request }));
        expect(got.value.block.number).toBe(58);
        expect(h.reads).toHaveLength(1 + READ_AGAIN.times);
        // And then no longer held to it: the next read is one request.
        await h.answerTo(h.call("read", { request }));
        expect(h.reads).toHaveLength(2 + READ_AGAIN.times);
    });
    it("a stated block FAR above what the node has (a record of another chain's) holds nothing: one request, the answer is taken", async () => {
        const h = made([{ body: text("old"), block: 48, id: ID }]);
        h.host.notBelow(60);
        const got = await h.answerTo(h.call("read", { request }));
        expect(got.value.block.number).toBe(48);
        expect(h.reads).toHaveLength(1);
        expect(waitsToAskAgain(h.waits)).toBe(0);
    });
    it("only raises the floor: a lower block than the session's own, and anything that is not a block number, change nothing", async () => {
        const h = made([{ body: text("a"), block: 60, id: ID }], { id: "", block: 60 });
        await h.answerTo(send(h));
        for (const stated of [59, 0, -1, 1.5, NaN, Infinity, 2 ** 32, "70" as unknown as number, undefined as unknown as number]) h.host.notBelow(stated);
        await h.answerTo(h.call("read", { request }));
        expect(h.reads).toHaveLength(1);
        // (And what is not a block number does not make a floor where there was none.)
        const none = made([{ body: text("a"), block: 3, id: ID }]);
        for (const stated of [0, -1, 1.5, NaN, Infinity, 2 ** 32, "70" as unknown as number]) none.host.notBelow(stated);
        await none.answerTo(none.call("read", { request }));
        expect(none.reads).toHaveLength(1);
    });
});
