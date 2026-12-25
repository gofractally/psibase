// A transaction's header as a page builds it (src/tapos.ts; gofractally/psibase#2512, doc/consensus/claims.md):
// for the block the node's signing head names, counted from that head's time in one of two modes, with the budget
// for the proofs of its signatures. The head is the vector file's (read, not copied).
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { register } from "node:module";
import { afterEach, test } from "node:test";

// (tapos.ts names its neighbours as the bundler finds them, without `.ts`.)
register(
    `data:text/javascript,${encodeURIComponent(`
        export async function resolve(specifier, context, next) {
            if (/^\\.\\/[a-z-]+$/.test(specifier) && context.parentURL?.includes("/common-lib/src/")) return next(specifier + ".ts", context);
            return next(specifier, context);
        }
    `)}`,
);

const { NO_HEAD_YET, SEQUENCED_FLAG, fetchHead, hashTapos, isSequenceRefusal, nextSequence, raiseSequence, sequencedTapos, signedElsewhereText, timeText } =
    await import("../src/tapos.ts");
const { readSigningHead } = await import("../src/transaction-bytes.ts");

const file = JSON.parse(readFileSync(new URL("../../../../../../../doc/consensus/vectors/signed-transaction.json", import.meta.url), "utf8"));
const PACKED = Uint8Array.from(file.signingHead[0].packed.match(/../g), (pair) => parseInt(pair, 16));
// Head 390 at 1,800,000,000, which names block 387 by the index 3; the limit 4,294,967,296 and the setup 100,000.
const HEAD = readSigningHead(PACKED);
const AT = 1_800_000_000;

const realFetch = globalThis.fetch;
afterEach(() => {
    globalThis.fetch = realFetch;
});
/** The node answers `status` and `body`; what was asked of it is written to `seen`. */
const node = (status, body, seen = []) => {
    globalThis.fetch = async (url, init) => {
        seen.push([url, init]);
        return new Response(body, { status });
    };
    return seen;
};

test("the head is asked of the node as bytes, never out of a cache, and is the packed record it answers", async () => {
    const seen = node(200, PACKED);
    assert.deepEqual([await fetchHead("https://net.example/"), seen], [HEAD, [["https://net.example/common/tapos/head", { cache: "no-store" }]]]);
});

test("a chain with no head yet (404) is its own outcome, in its own words", async () => {
    node(404, "Not found");
    await assert.rejects(fetchHead(), (e) => e.message === NO_HEAD_YET);
    assert.equal(NO_HEAD_YET, "the chain has no head block yet");
});

test("any other status is a request that failed, and says the status", async () => {
    node(503, PACKED);
    await assert.rejects(fetchHead(), /^Error: the network did not say where its chain is \(503\)$/);
});

test("an answer that is no packed head, or a head that contradicts itself, is no head: the reader's words are given", async () => {
    node(200, '{"refBlockIndex":3,"refBlockSuffix":1,"blockNum":390,"time":"2027-01-15T08:00:00Z"}');
    await assert.rejects(fetchHead(), /^Error: the network did not say where its chain is: not a packed signing head$/);
    // Under the head 390 the index 4 names block 388, and the head says 387 (the index is the byte at 1 + 4 + 8 = 13).
    node(200, Uint8Array.from([...PACKED.subarray(0, 13), 4, ...PACKED.subarray(14)]));
    await assert.rejects(fetchHead(), /^Error: the network did not say where its chain is: .*index does not name its block/);
});

test("hash mode: the head's block, eight seconds after the head's time whatever this computer's clock says, and the budget for its signatures", () => {
    // (A time as a header writes it: whole seconds.)
    assert.equal(timeText(AT), "2027-01-15T08:00:00Z");
    // One signature under this head's pair is the pattern 12231 (test/transaction-bytes.test.mjs).
    assert.deepEqual(hashTapos(HEAD, 1), { expiration: "2027-01-15T08:00:08Z", flags: 0, refBlockIndex: 3, claimBudget: 12231 });
});

test("a transaction with no signature states the budget 0, and one with two the budget for two", () => {
    assert.deepEqual([hashTapos(HEAD, 0).claimBudget, hashTapos(HEAD, 2).claimBudget], [0, 0x4000 + 4039]);
});

test("where the chain's limit does not cover the signatures no header is made: never a budget of 0 in its place", () => {
    assert.throws(() => hashTapos({ ...HEAD, claimGasLimit: 10_000_000n }, 1), /^Error: the chain's limit for proofs does not cover one signature$/);
    assert.throws(() => sequencedTapos({ ...HEAD, claimGasLimit: 100_000_000n }, "alice", 2, new Map()), /^Error: the chain's limit for proofs does not cover 2 signatures$/);
});

test("a header that could not be made does not use up a sequence", () => {
    const memory = new Map();
    assert.throws(() => sequencedTapos({ ...HEAD, claimGasLimit: 10_000_000n }, "alice", 1, memory));
    assert.equal(sequencedTapos(HEAD, "alice", 1, memory).sequence, AT);
});

test("a sequence is the head's time or one above the last signed, per account; its header names the head's block and states the budget", () => {
    const memory = new Map();
    assert.deepEqual(sequencedTapos(HEAD, "alice", 1, memory), { expiration: "2027-01-15T08:00:00Z", flags: SEQUENCED_FLAG, refBlockIndex: 3, claimBudget: 12231, sequence: AT });
    // A burst within one second of the head runs ahead of it.
    assert.deepEqual(
        [1, 2, 3].map(() => sequencedTapos(HEAD, "alice", 1, memory).sequence),
        [AT + 1, AT + 2, AT + 3],
    );
    assert.equal(sequencedTapos(HEAD, "alice", 1, memory).expiration, "2027-01-15T08:00:04Z");
    // Another account has its own.
    assert.equal(sequencedTapos(HEAD, "bob", 1, memory).sequence, AT);
    // A later head is above the memory again.
    assert.equal(sequencedTapos({ ...HEAD, headTime: HEAD.headTime + 60n }, "alice", 1, memory).sequence, AT + 60);
    // The chain's last, read after a refusal: the next is above it.
    raiseSequence("bob", AT + 9, memory);
    assert.equal(sequencedTapos(HEAD, "bob", 1, memory).sequence, AT + 10);
    raiseSequence("bob", AT, memory);
    assert.equal(sequencedTapos(HEAD, "bob", 1, memory).sequence, AT + 11);
});

test("a memory the chain could not hold is not believed", () => {
    assert.equal(nextSequence(AT, AT + 3600), AT + 3601);
    assert.equal(nextSequence(AT, AT + 3601), AT);
    assert.equal(nextSequence(0), 1);
});

test("the node's refusals for a used sequence are known, and the person's sentence is plain", () => {
    assert.ok(isSequenceRefusal("transaction sequence 1800000000 is not above the last of alice, 1800000000: this or a later transaction of the account was applied"));
    assert.ok(isSequenceRefusal("This transaction, or another of its account with the same sequence, was applied."));
    assert.ok(isSequenceRefusal("A later transaction of this account was applied; sign it again."));
    assert.ok(!isSequenceRefusal("transaction has expired"));
    assert.ok(!isSequenceRefusal("transaction's reference block is more than 120 blocks old"));
    assert.equal(signedElsewhereText("alice"), "Another transaction of alice was signed elsewhere a moment ago: try again.");
});
