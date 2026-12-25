// The transport of a request for a proof (./signed-transport.ts): what is sent, what is not, and what comes back.
// The node here is a function that writes down what it is asked.
import { describe, expect, it } from "vitest";

import { MOST_ANSWER, askForProof } from "./signed-transport";

const ADDRESS = "https://transact.net.example/tx_proof";
const TOKEN = "the-token-of-alice";
/** Some bytes for a request: what they say is not this file's. */
const PACKED = Uint8Array.of(7, 0, 9, 250, 3);
const GOT = Uint8Array.of(1, 2, 3);

/** A NODE THAT WRITES DOWN WHAT IT IS ASKED, and answers as `answers` says (said nothing: 200 with three bytes). */
const node = (answers: () => Response | Promise<Response> = () => new Response(GOT, { status: 200 })) => {
    const calls: { url: unknown; init: RequestInit }[] = [];
    const ask = (async (url: unknown, init?: RequestInit) => {
        calls.push({ url, init: init ?? {} });
        return answers();
    }) as typeof fetch;
    return { calls, ask };
};
/** What one request to a node that answers was sent with. */
const sent = async () => {
    const { calls, ask } = node();
    await askForProof(ADDRESS, TOKEN, PACKED, ask);
    return calls;
};
/** An answer whose body comes in `parts`, one after the other; `pulled` counts how many were taken, `cancelled` says that the rest was let go. */
const inParts = (parts: Uint8Array[]) => {
    const seen = { pulled: 0, cancelled: false };
    const body = new ReadableStream<Uint8Array>({
        pull: (controller) => {
            if (seen.pulled >= parts.length) return controller.close();
            controller.enqueue(parts[seen.pulled++]);
        },
        cancel: () => void (seen.cancelled = true),
    });
    return { seen, reply: () => new Response(body, { status: 200 }) };
};

describe("what is sent", () => {
    it("one POST of the packed request, as it is, to the address given", async () => {
        expect((await sent()).map((call) => [call.url, call.init.method, call.init.body])).toStrictEqual([[ADDRESS, "POST", PACKED]]);
    });
    it.each([
        ["content-type", "application/octet-stream"],
        ["accept", "application/octet-stream"],
        ["authorization", `Bearer ${TOKEN}`],
    ])("its header %s: %s", async (name, value) => {
        expect(new Headers((await sent())[0].init.headers).get(name)).toBe(value);
    });
    it("and no other header", async () => {
        expect(Object.keys((await sent())[0].init.headers ?? {}).map((name) => name.toLowerCase()).sort()).toStrictEqual(["accept", "authorization", "content-type"]);
    });
    it("no cookie goes with it", async () => {
        expect((await sent())[0].init.credentials).toBe("omit");
    });
    it("nothing of it is kept by the browser", async () => {
        expect((await sent())[0].init.cache).toBe("no-store");
    });
});

describe("without a token", () => {
    it.each([
        ["none", undefined],
        ["an empty one", ""],
    ])("%s: the session is refused", async (_name, token) => {
        expect(await askForProof(ADDRESS, token, PACKED, node().ask)).toStrictEqual({ failed: "session" });
    });
    it.each([
        ["none", undefined],
        ["an empty one", ""],
    ])("%s: NOTHING IS SENT", async (_name, token) => {
        const { calls, ask } = node();
        await askForProof(ADDRESS, token, PACKED, ask);
        expect(calls).toHaveLength(0);
    });
});

describe("what comes back", () => {
    it("the answer's bytes, as they are", async () => {
        expect(await askForProof(ADDRESS, TOKEN, PACKED, node().ask)).toStrictEqual(GOT);
    });
    it("an answer that comes in parts is its parts in their order", async () => {
        const { reply } = inParts([Uint8Array.of(1, 2), Uint8Array.of(3), Uint8Array.of(4, 5, 6)]);
        expect(await askForProof(ADDRESS, TOKEN, PACKED, node(reply).ask)).toStrictEqual(Uint8Array.of(1, 2, 3, 4, 5, 6));
    });
    it("an answer with no body is no bytes: an answer that says nothing, not a failed request", async () => {
        expect(await askForProof(ADDRESS, TOKEN, PACKED, node(() => new Response(null, { status: 200 })).ask)).toStrictEqual(new Uint8Array(0));
    });
    it.each([401, 403])("status %s: the session is refused, whatever the body says", async (status) => {
        expect(await askForProof(ADDRESS, TOKEN, PACKED, node(() => new Response(GOT, { status })).ask)).toStrictEqual({ failed: "session" });
    });
    it.each([201, 202, 206, 301, 400, 404, 429, 500, 503])("status %s: a failed request, though it has a body", async (status) => {
        expect(await askForProof(ADDRESS, TOKEN, PACKED, node(() => new Response(GOT, { status })).ask)).toStrictEqual({ failed: "request", why: `the node answered with status ${status}` });
    });
    it("status 204 (no body): a failed request", async () => {
        expect(await askForProof(ADDRESS, TOKEN, PACKED, node(() => new Response(null, { status: 204 })).ask)).toStrictEqual({ failed: "request", why: "the node answered with status 204" });
    });
    it("a request that could not be made: a failed request, with why", async () => {
        const ask = (async () => {
            throw new Error("offline");
        }) as typeof fetch;
        await expect(askForProof(ADDRESS, TOKEN, PACKED, ask)).resolves.toStrictEqual({ failed: "request", why: "offline" });
    });
    it("an answer whose body could not be read: a failed request", async () => {
        const body = new ReadableStream<Uint8Array>({ pull: (controller) => controller.error(new Error("cut off")) });
        await expect(askForProof(ADDRESS, TOKEN, PACKED, node(() => new Response(body, { status: 200 })).ask)).resolves.toStrictEqual({ failed: "request", why: "cut off" });
    });
    it.each([
        ["a refused session", () => new Response(GOT, { status: 401 })],
        ["a failed request", () => new Response(GOT, { status: 500 })],
        [
            "a request that could not be made",
            (): Response => {
                throw new Error("offline");
            },
        ],
    ])("the node is asked ONCE, whatever comes back: %s", async (_name, answers) => {
        const { calls, ask } = node(answers);
        await askForProof(ADDRESS, TOKEN, PACKED, ask);
        expect(calls).toHaveLength(1);
    });
});

describe("an answer that is too long", () => {
    it("of exactly the most bytes: it is the answer", async () => {
        const got = await askForProof(ADDRESS, TOKEN, PACKED, node(() => new Response(new Uint8Array(MOST_ANSWER).fill(5), { status: 200 })).ask);
        expect(got instanceof Uint8Array && [got.length, got[0], got[MOST_ANSWER - 1]]).toStrictEqual([MOST_ANSWER, 5, 5]);
    });
    it("of one byte more: a failed request", async () => {
        expect(await askForProof(ADDRESS, TOKEN, PACKED, node(() => new Response(new Uint8Array(MOST_ANSWER + 1), { status: 200 })).ask)).toStrictEqual({
            failed: "request",
            why: `the answer is longer than ${MOST_ANSWER} bytes`,
        });
    });
    it("the most bytes are 64 KiB", () => {
        expect(MOST_ANSWER).toBe(65536);
    });
    describe("one that goes on and on, in parts of 16 KiB (forty of them)", () => {
        const long = async () => {
            const { seen, reply } = inParts(Array.from({ length: 40 }, () => new Uint8Array(16 * 1024)));
            const got = await askForProof(ADDRESS, TOKEN, PACKED, node(reply).ask);
            return { seen, got };
        };
        it("is a failed request", async () => {
            expect((await long()).got).toStrictEqual({ failed: "request", why: `the answer is longer than ${MOST_ANSWER} bytes` });
        });
        it("is not read to its end: reading stops with the part that made it too long", async () => {
            // (four parts are the most bytes, the fifth is too many; the stream may have one more ready)
            expect((await long()).seen.pulled).toBeLessThanOrEqual(6);
        });
        it("and the rest is let go", async () => {
            expect((await long()).seen.cancelled).toBe(true);
        });
    });
});
