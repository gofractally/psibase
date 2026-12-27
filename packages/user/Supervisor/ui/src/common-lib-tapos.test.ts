// @vitest-environment node
// THE SHARED LIBRARY'S tapos.ts (packages/user/CommonApi/common/packages/common-lib/src/tapos.ts), held in this
// package's suite: the library's own tests run under plain `node`, and this module's run where a page's sources
// are read as its build reads them.
//
// A transaction's header as a page builds it (gofractally/psibase#2512, doc/consensus/claims.md): for the block the
// node's signing head names, counted from that head's time in one of two modes, with the budget for the proofs of
// its signatures. The head is the vector file's (read, not copied).
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { afterEach, expect, test } from "vitest";

import {
    NO_HEAD_YET,
    SEQUENCED_FLAG,
    fetchHead,
    hashTapos,
    isSequenceRefusal,
    nextSequence,
    raiseSequence,
    sequencedTapos,
    signedElsewhereText,
    timeText,
} from "../../../CommonApi/common/packages/common-lib/src/tapos";
import { readSigningHead } from "../../../CommonApi/common/packages/common-lib/src/transaction-bytes";

const file = JSON.parse(readFileSync(resolve(import.meta.dirname, "../../../../../doc/consensus/vectors/signed-transaction.json"), "utf8")) as { signingHead: { packed: string }[] };
const PACKED = Uint8Array.from(file.signingHead[0].packed.match(/../g)!, (pair) => parseInt(pair, 16));
// Head 390 at 1,800,000,000, which names block 387 by the index 3; the limit 4,294,967,296 and the setup 100,000.
const HEAD = readSigningHead(PACKED);
const AT = 1_800_000_000;

const realFetch = globalThis.fetch;
afterEach(() => {
    globalThis.fetch = realFetch;
});
/** The node answers `status` and `body`; what was asked of it is written to `seen`. */
const node = (status: number, body: string | Uint8Array, seen: unknown[] = []) => {
    globalThis.fetch = (async (url: unknown, init: unknown) => {
        seen.push([url, init]);
        return new Response(body as BodyInit, { status });
    }) as typeof fetch;
    return seen;
};
/** What a promise was refused with, as text: the error's name and its words. */
const refused = (promise: Promise<unknown>): Promise<string> =>
    promise.then(
        () => "it was not refused",
        (e) => String(e),
    );
/** What a call threw, as text: the error's name and its words. */
const thrown = (call: () => unknown): string => {
    try {
        call();
    } catch (e) {
        return String(e);
    }
    return "it did not throw";
};

test("the head is asked of the node as bytes, never out of a cache, and is the packed record it answers", async () => {
    const seen = node(200, PACKED);
    expect([await fetchHead("https://net.example/"), seen]).toStrictEqual([HEAD, [["https://net.example/common/tapos/head", { cache: "no-store" }]]]);
});

test("a chain with no head yet (404) is its own outcome, in its own words", async () => {
    node(404, "Not found");
    expect(await refused(fetchHead())).toBe(`Error: ${NO_HEAD_YET}`);
    expect(NO_HEAD_YET).toBe("the chain has no head block yet");
});

test("any other status is a request that failed, and says the status", async () => {
    node(503, PACKED);
    expect(await refused(fetchHead())).toMatch(/^Error: the network did not say where its chain is \(503\)$/);
});

test("an answer that is no packed head, or a head that contradicts itself, is no head: the reader's words are given", async () => {
    node(200, '{"refBlockIndex":3,"refBlockSuffix":1,"blockNum":390,"time":"2027-01-15T08:00:00Z"}');
    expect(await refused(fetchHead())).toMatch(/^Error: the network did not say where its chain is: not a packed signing head$/);
    // Under the head 390 the index 4 names block 388, and the head says 387 (the index is the byte at 1 + 4 + 8 = 13).
    node(200, Uint8Array.from([...PACKED.subarray(0, 13), 4, ...PACKED.subarray(14)]));
    expect(await refused(fetchHead())).toMatch(/^Error: the network did not say where its chain is: .*index does not name its block/);
});

test("hash mode: the head's block, eight seconds after the head's time whatever this computer's clock says, and the budget for its signatures", () => {
    // (A time as a header writes it: whole seconds.)
    expect(timeText(AT)).toBe("2027-01-15T08:00:00Z");
    // One signature under this head's pair is the pattern 12231 (common-lib test/transaction-bytes.test.mjs).
    expect(hashTapos(HEAD, 1)).toStrictEqual({ expiration: "2027-01-15T08:00:08Z", flags: 0, refBlockIndex: 3, claimBudget: 12231 });
});

test("a transaction with no signature states the budget 0, and one with two the budget for two", () => {
    expect([hashTapos(HEAD, 0).claimBudget, hashTapos(HEAD, 2).claimBudget]).toStrictEqual([0, 0x4000 + 4039]);
});

test("where the chain's limit does not cover the signatures no header is made: never a budget of 0 in its place", () => {
    expect(thrown(() => hashTapos({ ...HEAD, claimGasLimit: 10_000_000n }, 1))).toMatch(/^Error: the chain's limit for proofs does not cover one signature$/);
    expect(thrown(() => sequencedTapos({ ...HEAD, claimGasLimit: 100_000_000n }, "alice", 2, new Map()))).toMatch(/^Error: the chain's limit for proofs does not cover 2 signatures$/);
});

test("a header that could not be made does not use up a sequence", () => {
    const memory = new Map<string, number>();
    expect(() => sequencedTapos({ ...HEAD, claimGasLimit: 10_000_000n }, "alice", 1, memory)).toThrow();
    expect(sequencedTapos(HEAD, "alice", 1, memory).sequence).toBe(AT);
});

test("a sequence is the head's time or one above the last signed, per account; its header names the head's block and states the budget", () => {
    const memory = new Map<string, number>();
    expect(sequencedTapos(HEAD, "alice", 1, memory)).toStrictEqual({ expiration: "2027-01-15T08:00:00Z", flags: SEQUENCED_FLAG, refBlockIndex: 3, claimBudget: 12231, sequence: AT });
    // A burst within one second of the head runs ahead of it.
    expect([1, 2, 3].map(() => sequencedTapos(HEAD, "alice", 1, memory).sequence)).toStrictEqual([AT + 1, AT + 2, AT + 3]);
    expect(sequencedTapos(HEAD, "alice", 1, memory).expiration).toBe("2027-01-15T08:00:04Z");
    // Another account has its own.
    expect(sequencedTapos(HEAD, "bob", 1, memory).sequence).toBe(AT);
    // A later head is above the memory again.
    expect(sequencedTapos({ ...HEAD, headTime: HEAD.headTime + 60n }, "alice", 1, memory).sequence).toBe(AT + 60);
    // The chain's last, read after a refusal: the next is above it.
    raiseSequence("bob", AT + 9, memory);
    expect(sequencedTapos(HEAD, "bob", 1, memory).sequence).toBe(AT + 10);
    raiseSequence("bob", AT, memory);
    expect(sequencedTapos(HEAD, "bob", 1, memory).sequence).toBe(AT + 11);
});

test("a memory the chain could not hold is not believed", () => {
    expect(nextSequence(AT, AT + 3600)).toBe(AT + 3601);
    expect(nextSequence(AT, AT + 3601)).toBe(AT);
    expect(nextSequence(0)).toBe(1);
});

test("the node's refusals for a used sequence are known, and the person's sentence is plain", () => {
    expect(isSequenceRefusal("transaction sequence 1800000000 is not above the last of alice, 1800000000: this or a later transaction of the account was applied")).toBe(true);
    expect(isSequenceRefusal("This transaction, or another of its account with the same sequence, was applied.")).toBe(true);
    expect(isSequenceRefusal("A later transaction of this account was applied; sign it again.")).toBe(true);
    expect(isSequenceRefusal("transaction has expired")).toBe(false);
    expect(isSequenceRefusal("transaction's reference block is more than 120 blocks old")).toBe(false);
    expect(signedElsewhereText("alice")).toBe("Another transaction of alice was signed elsewhere a moment ago: try again.");
});
