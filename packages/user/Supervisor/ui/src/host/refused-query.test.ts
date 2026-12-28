// @vitest-environment node
// A query the node did not answer, as a client plugin is told it
// (refused-query.ts; deps.ts for a query over HTTP, host.ts for a
// subscription's answer). A run of `serve` that failed is answered by the
// node with status 500, application/json and the refusal
// (doc/consensus/host-api.md, section 16); an older node sends the words as
// text; a service's own error keeps its status and body.
import { afterEach, describe, expect, it, vi } from "vitest";

import { type Environment, makeDeps } from "./deps";
import { PQL } from "./door";
import { refusedQuery } from "./refused-query";

const hex = (text: string) => Array.from(new TextEncoder().encode(text), (b) => b.toString(16).padStart(2, "0")).join("");
// (a) a service's abort, (b) the node's cause with its words: as the node writes them (psinode-http `serve_refusal`; (b) is its tests' own body).
const ABORT = `{"cause":"service","error":{"trxId":"","actionIndex":null,"service":null,"method":null,"bytes":"${hex("the thread is not known here")}"},"text":"the thread is not known here"}`;
const TIMED_OUT = `{"cause":"node","error":{"trxId":"","actionIndex":null,"service":null,"method":null,"bytes":"01000000"},"text":"transaction timed out"}`;

describe("the failure a plugin is given for a query the node did not answer", () => {
    it("(a) a service's abort: its plain words after the status", () => {
        expect(refusedQuery(500, ABORT)).toBe("refused: the node refused the query (500): the thread is not known here");
        // As the bytes of a subscription's answer.
        expect(refusedQuery(500, new TextEncoder().encode(ABORT))).toBe("refused: the node refused the query (500): the thread is not known here");
    });
    it("(b) the node's cause: the node's words; with none, the sentence of its code", () => {
        expect(refusedQuery(500, TIMED_OUT)).toBe("refused: the node refused the query (500): transaction timed out");
        expect(refusedQuery(500, TIMED_OUT.replace("transaction timed out", ""))).toBe("refused: the node refused the query (500): The transaction took too long to run.");
    });
    it("(c) an older node's 500: the words as they are", () => {
        expect(refusedQuery(500, "the thread is not known here\n")).toBe("refused: the node refused the query (500): the thread is not known here");
    });
    it("(d) a service's own error: its body as it is, under its own status", () => {
        expect(refusedQuery(404, "The resource '/graphql' was not found")).toBe("refused: the node refused the query (404): The resource '/graphql' was not found");
        expect(refusedQuery(400, `{"errors":[{"message":"no field wallet"}]}`)).toBe(`refused: the node refused the query (400): {"errors":[{"message":"no field wallet"}]}`);
        expect(refusedQuery(503, "")).toBe("refused: the node refused the query (503): ");
        // The refusal's form under another status is not read as one.
        expect(refusedQuery(400, TIMED_OUT)).toBe(`refused: the node refused the query (400): ${TIMED_OUT}`);
    });
    it("at most 200 characters of the words are given", () => {
        expect(refusedQuery(500, "x".repeat(700))).toBe(`refused: the node refused the query (500): ${"x".repeat(200)}`);
    });
});

describe("a query over HTTP whose answer is not ok (deps.ts)", () => {
    afterEach(() => vi.unstubAllGlobals());

    /** The words a compiled query failed with, answered `status` and `body`; `challenges`: the answer's `WWW-Authenticate` (none: no such header). */
    const asked = async (status: number, body: string, challenges?: string) => {
        vi.stubGlobal(
            "fetch",
            vi.fn(async () => new Response(body, { status, headers: { "Content-Type": status === 500 ? "application/json" : "text/plain", ...(challenges === undefined ? {} : { "WWW-Authenticate": challenges }) } })),
        );
        const deps = await makeDeps({
            user: "alice",
            token: () => "a-token",
            chain: "c0ffee",
            session: 1,
            sibling: (app: string, path: string) => `https://${app}.example${path}`,
            submit: async () => ({ id: "", block: 0, floor: 0 }),
            refused: () => {},
            outside: () => Promise.reject(new Error("no outside request in this test")),
        } as unknown as Environment);
        return deps.read("forum", PQL, new Uint8Array([1])).then(
            () => "answered",
            (e: Error) => e.message,
        );
    };

    it("rejects with the plain words of the refusal, of an older node's text, and of a service's own error", async () => {
        expect(await asked(500, ABORT)).toBe("refused: the node refused the query (500): the thread is not known here");
        expect(await asked(500, TIMED_OUT)).toBe("refused: the node refused the query (500): transaction timed out");
        expect(await asked(500, "the thread is not known here")).toBe("refused: the node refused the query (500): the thread is not known here");
        expect(await asked(400, "bad")).toBe("refused: the node refused the query (400): bad");
    });
    it("a sign-in the node no longer takes (its sign is on the answer: host/passed-over.ts) is still told as that", async () => {
        expect(await asked(401, "sign-in required", 'Bearer error="invalid_token"')).toMatch(/^not-signed-in: /);
    });
});
