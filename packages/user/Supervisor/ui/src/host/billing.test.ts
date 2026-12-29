// @vitest-environment node
// WHO BILLS (billing.ts): the three answers of the chain's read, and one place's own reading of it, kept.
// One thing is held by each test; the fault it holds off is named over it.
import { describe, expect, it } from "vitest";

import { WHO_BILLS_QUERY, WHO_BILLS_SERVICE, type WhoBills, readWhoBills, whoBillsKept } from "./billing";

/** A node that answers every query with `body` (an object: as JSON; a string: as it is; undefined: no answer; "throws": the request fails). What is asked is recorded. */
const answering = (body: unknown) => {
    const asked: string[] = [];
    const ask = async (service: string, query: string) => {
        asked.push(`${service} ${query}`);
        if (body === "throws") throw new Error("the node was not reached");
        return body === undefined ? undefined : typeof body === "string" ? body : JSON.stringify(body);
    };
    return { ask, asked };
};
const read = (body: unknown) => readWhoBills(answering(body).ask);

describe("who bills, read from the chain (readWhoBills)", () => {
    // THE FAULT: the question goes to a service written down as the one that bills, or in other words than transact's read.
    it("asks `transact` its one read, once", async () => {
        const { ask, asked } = answering({ data: { billingService: "meter" } });
        expect([await readWhoBills(ask), asked]).toEqual(["meter", ["transact query { billingService }"]]);
        expect([WHO_BILLS_SERVICE, WHO_BILLS_QUERY]).toEqual(["transact", "query { billingService }"]);
    });
    // THE FAULT: one name is taken for an answer and any other app is not.
    it("AN APP: whichever app the chain names", async () => {
        const named: WhoBills[] = [];
        for (const app of ["meter", "ledger", "a-b2", "a"]) named.push(await read({ data: { billingService: app } }));
        expect(named).toEqual(["meter", "ledger", "a-b2", "a"]);
    });
    // THE FAULT: null is folded into "no answer" (and asked for again for ever), or read as an app.
    it("NOBODY: the member is there, and it is null", async () => {
        expect(await read({ data: { billingService: null } })).toBeNull();
    });
    // THE FAULT: a list of errors that is empty is read as an error, and a network that answers so is never billed on.
    it("an answer beside an EMPTY list of errors is an answer", async () => {
        expect([await read({ data: { billingService: "meter" }, errors: [] }), await read({ data: { billingService: null }, errors: [] })]).toEqual(["meter", null]);
    });
    // THE FAULT: what is not an answer is taken for "nobody bills", and a node that failed once ends the refill.
    it("NO ANSWER, never nobody: the node did not answer, refused, answered another shape or an error", async () => {
        const cases: [string, unknown][] = [
            ["the node did not answer", undefined],
            ["the request failed", "throws"],
            ["not JSON", "<html>401</html>"],
            ["JSON that is no object", "7"],
            ["JSON null", "null"],
            ["an empty object", {}],
            ["no data", { data: null }],
            ["data that is no object", { data: "meter" }],
            ["the member is missing: a service that does not know the question", { data: {} }],
            ["another member", { data: { snapshotInfo: null } }],
            ["an app beside an error", { data: { billingService: "meter" }, errors: [{ message: "unauthorized" }] }],
            ["nobody beside an error", { data: { billingService: null }, errors: [{ message: "unauthorized" }] }],
            ["errors that are no list", { data: { billingService: "meter" }, errors: "unauthorized" }],
        ];
        for (const [what, body] of cases) expect(await read(body), what).toBeUndefined();
    });
    // THE FAULT: whatever text the answer holds is named to the broker and written into the shape as an account.
    it("NO ANSWER: what is named is no app's name (and it is not made into one)", async () => {
        for (const named of ["", "Not An App", "METER", "meter ", " meter", "x-admin", "#1234", "9lives", "-meter", "meter-", "a".repeat(25), 7, true, { name: "meter" }, ["meter"]])
            expect(await read({ data: { billingService: named } }), JSON.stringify(named)).toBeUndefined();
    });
});

describe("one place's own reading, kept (whoBillsKept)", () => {
    /** A reader that answers `answers` in turn (the last one again after that; "throws": it rejects), and counts its readings. */
    const reader = (answers: (WhoBills | "throws")[]) => {
        let reads = 0;
        const read = async (): Promise<WhoBills> => {
            const answer = answers[Math.min(reads++, answers.length - 1)];
            if (answer === "throws") throw new Error("the node was not reached");
            return answer;
        };
        return { read, reads: () => reads };
    };
    // THE FAULT: the chain is asked again by every check of the place.
    it("an app is kept: read once, whoever asks later", async () => {
        const r = reader(["meter", "ledger"]);
        const kept = whoBillsKept();
        expect([await kept(r.read), await kept(r.read), r.reads()]).toEqual(["meter", "meter", 1]);
    });
    // THE FAULT: only a name is kept, and on a network nobody bills on every transaction asks the chain.
    it("that nobody bills is kept as well", async () => {
        const r = reader([null, "meter"]);
        const kept = whoBillsKept();
        expect([await kept(r.read), await kept(r.read), r.reads()]).toEqual([null, null, 1]);
    });
    // THE FAULT: a read that failed is kept (as nobody, or as no answer) for the place's life, and the refill never returns.
    it("NO ANSWER IS NOT KEPT: the next asking reads again, and what is read then is kept", async () => {
        const r = reader([undefined, "throws", "meter", "ledger"]);
        const kept = whoBillsKept();
        expect([await kept(r.read), await kept(r.read), await kept(r.read), await kept(r.read), r.reads()]).toEqual([undefined, undefined, "meter", "meter", 3]);
    });
    // THE FAULT: two that ask at once start two requests.
    it("while one reading is under way, who asks is given that reading", async () => {
        let open!: (bills: WhoBills) => void;
        const gate = new Promise<WhoBills>((resolve) => (open = resolve));
        let reads = 0;
        const read = () => (++reads, gate);
        const kept = whoBillsKept();
        const [first, second] = [kept(read), kept(read)];
        open("meter");
        expect([await first, await second, reads]).toEqual(["meter", "meter", 1]);
    });
    // THE FAULT: every reading is made with the reader of the FIRST asking (whose request carries the token of who was signed in then).
    it("a reading that starts uses the reader handed in THEN", async () => {
        const kept = whoBillsKept();
        const then: string[] = [];
        const earlier = async (): Promise<WhoBills> => (then.push("earlier"), undefined);
        const now = async (): Promise<WhoBills> => (then.push("now"), "meter");
        expect([await kept(earlier), await kept(now), then]).toEqual([undefined, "meter", ["earlier", "now"]]);
    });
    // THE FAULT: a reader that throws where it stands (before any promise) breaks who asked.
    it("a reader that throws at once gave no answer", async () => {
        const kept = whoBillsKept();
        const thrown = (): Promise<WhoBills> => {
            throw new Error("no door");
        };
        expect(await kept(thrown)).toBeUndefined();
    });
});
