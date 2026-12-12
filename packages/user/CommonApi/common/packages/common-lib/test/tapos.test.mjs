// A transaction's header as a page builds it (src/tapos.ts,
// gofractally/psibase#2512): counted from the head block's time, in one of
// two modes.
import assert from "node:assert/strict";
import { test } from "node:test";

const { HASH_SIGN_AHEAD_SECONDS, SEQUENCED_FLAG, hashTapos, isSequenceRefusal, nextSequence, raiseSequence, readHead, secondsOf, sequencedTapos, signedElsewhereText, timeText } = await import("../src/tapos.ts");

// What the node answers (CommonApi `/common/tapos/head`): the time has the six digits of its unit.
const HEAD = { refBlockIndex: 7, refBlockSuffix: 3141592653, blockNum: 135, time: "2027-01-15T08:00:00.750000Z" };
const AT = Date.UTC(2027, 0, 15, 8, 0, 0) / 1000;

test("the head's time is read in whole seconds, rounded down", () => {
    assert.equal(secondsOf(HEAD.time), AT);
    assert.equal(secondsOf("2027-01-15T08:00:00Z"), AT);
    assert.equal(secondsOf("2027-01-15T08:00:00.999999Z"), AT);
    assert.ok(Number.isNaN(secondsOf("soon")));
    assert.equal(timeText(AT), "2027-01-15T08:00:00Z");
});

test("an answer without the head's time or number is no head", () => {
    assert.deepEqual(readHead({ ...HEAD, more: 1 }), HEAD);
    for (const said of [undefined, null, "x", {}, { refBlockIndex: 7, refBlockSuffix: 1 }, { ...HEAD, time: undefined }, { ...HEAD, blockNum: "135" }, { ...HEAD, time: "soon" }])
        assert.throws(() => readHead(said), /did not say where its chain is/);
});

test("hash mode expires eight seconds after the head's time, whatever this computer's clock says", () => {
    const tapos = hashTapos(HEAD);
    assert.deepEqual(tapos, { refBlockIndex: 7, refBlockSuffix: 3141592653, flags: 0, expiration: "2027-01-15T08:00:08Z" });
    assert.equal(secondsOf(tapos.expiration) - AT, HASH_SIGN_AHEAD_SECONDS);
});

test("a sequence is the head's time or one above the last signed, per account", () => {
    const memory = new Map();
    const first = sequencedTapos(HEAD, "alice", memory);
    assert.equal(first.flags, SEQUENCED_FLAG);
    assert.equal(first.sequence, AT);
    assert.equal(first.expiration, "2027-01-15T08:00:00Z");
    // A burst within one second of the head runs ahead of it.
    assert.deepEqual([1, 2, 3].map(() => sequencedTapos(HEAD, "alice", memory).sequence), [AT + 1, AT + 2, AT + 3]);
    assert.equal(sequencedTapos(HEAD, "alice", memory).expiration, "2027-01-15T08:00:04Z");
    // Another account has its own.
    assert.equal(sequencedTapos(HEAD, "bob", memory).sequence, AT);
    // A later head is above the memory again.
    assert.equal(sequencedTapos({ ...HEAD, time: "2027-01-15T08:01:00.000000Z" }, "alice", memory).sequence, AT + 60);
    // The chain's last, read after a refusal: the next is above it.
    raiseSequence("bob", AT + 9, memory);
    assert.equal(sequencedTapos(HEAD, "bob", memory).sequence, AT + 10);
    raiseSequence("bob", AT, memory);
    assert.equal(sequencedTapos(HEAD, "bob", memory).sequence, AT + 11);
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
