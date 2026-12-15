// Finishing the hand-over at the return: the node writes and signs, the page pushes what it is given
// (src/lib/handover-finish.ts).
//
// yarn test (from packages/local/XAdmin/ui)
import assert from "node:assert/strict";
import test from "node:test";

import { beginAgain, cancelHandover, completeHandover } from "../src/lib/handover-finish.ts";

const STATE = "q7Vd0hJm2r_x-AbCdEfGhIjKlMnOpQrStUvWxYz01234";
const BLOCK = { account: "prod", owner: { key: "aa", seq: "0" }, active: { key: "bb", seq: "0" }, proof: { owner: "cc", active: "dd" } };
const SIGNED = Uint8Array.from([0, 1, 2, 250, 251, 252, 253, 254, 255, 62, 63]);
const b64 = (bytes) => Buffer.from(bytes).toString("base64url");
const json = (status, body) => new Response(body === undefined ? null : JSON.stringify(body), { status, headers: { "Content-Type": "application/json" } });

/** A node that answers each path from `answers`, and remembers what it was asked. */
const node = (answers) => {
    const asked = [];
    const pushed = [];
    return {
        asked,
        pushed,
        post: async (path, body) => {
            asked.push([path, body]);
            const answer = answers[path];
            if (answer instanceof Error) throw answer;
            return typeof answer === "function" ? answer() : (answer ?? new Response(null, { status: 204 }));
        },
        push: async (bytes) => {
            pushed.push(bytes);
            const answer = answers.push;
            if (answer instanceof Error) throw answer;
            return answer ?? {};
        },
    };
};
const signedAnswer = () => json(200, { id: "ab".repeat(32), transaction: b64(SIGNED) });

// FAULTS: the page pushing something it made itself, or the node's bytes changed on the way; the block changed
// before the node sees it; the request left out after the hand-over.
test("the node is given the block as it came with the request's value; the bytes it answers are pushed as they are; then the request is ended", async () => {
    const n = node({ "/handover/complete": signedAnswer() });
    assert.deepEqual(await completeHandover({ post: n.post, push: n.push, state: STATE, block: BLOCK }), { is: "done" });
    assert.deepEqual(n.asked, [
        ["/handover/complete", { state: STATE, block: BLOCK }],
        ["/handover/finish", { state: STATE }],
    ]);
    assert.equal(n.pushed.length, 1);
    assert.deepEqual([...n.pushed[0]], [...SIGNED]);
});

// FAULT: a consent that ran out shown as a failure with the node's words, or sent again by itself.
test("a consent that is no longer good is its own answer, and nothing is pushed", async () => {
    const n = node({ "/handover/complete": json(410, { error: "The time to finish this hand-over ran out, or it was finished already." }) });
    assert.deepEqual(await completeHandover({ post: n.post, push: n.push, state: STATE, block: BLOCK }), { is: "lapsed" });
    assert.equal(n.pushed.length, 0);
    assert.deepEqual(n.asked.map(([path]) => path), ["/handover/complete"]);
});

// FAULT: a refusal (keys nobody proved to hold) hidden, or the request ended as if the hand-over were done.
test("what the node refuses is said in the node's words, nothing is pushed and the request is not ended", async () => {
    const n = node({ "/handover/complete": json(403, { error: "The owner key was not taken: the proof does not show that the key is held." }) });
    assert.deepEqual(await completeHandover({ post: n.post, push: n.push, state: STATE, block: BLOCK }), {
        is: "failed",
        words: "The owner key was not taken: the proof does not show that the key is held.",
    });
    assert.equal(n.pushed.length, 0);
    assert.deepEqual(n.asked.map(([path]) => path), ["/handover/complete"]);
    // (An answer with no words: the status.)
    const bare = node({ "/handover/complete": new Response("no", { status: 500 }) });
    assert.deepEqual(await completeHandover({ post: bare.post, push: bare.push, state: STATE, block: BLOCK }), { is: "failed", words: "The node refused the request (500)." });
});

// FAULT: "is yours" said for a transaction the chain refused, or that was never in a block.
test("a transaction the chain does not take is a failure in the chain's words, and the request is not ended", async () => {
    for (const push of [{ error: "the account is paused" }, new Error("The chain did not answer.")]) {
        const n = node({ "/handover/complete": signedAnswer(), push });
        assert.deepEqual(await completeHandover({ post: n.post, push: n.push, state: STATE, block: BLOCK }), {
            is: "failed",
            words: push instanceof Error ? push.message : push.error,
        });
        assert.deepEqual(n.asked.map(([path]) => path), ["/handover/complete"]);
    }
});

// FAULT: an answer that is not a transaction pushed anyway.
test("an answer that holds no transaction is a failure and nothing is pushed", async () => {
    for (const body of [{}, { transaction: 7 }, { transaction: "" }, { transaction: "not base64url!" }]) {
        const n = node({ "/handover/complete": json(200, body) });
        assert.deepEqual(await completeHandover({ post: n.post, push: n.push, state: STATE, block: BLOCK }), { is: "failed", words: "The node's answer was not a transaction." });
        assert.equal(n.pushed.length, 0);
    }
    const down = node({ "/handover/complete": new Error("Failed to fetch") });
    assert.deepEqual(await completeHandover({ post: down.post, push: down.push, state: STATE, block: BLOCK }), { is: "failed", words: "Failed to fetch" });
});

// FAULTS: the one press making a NEW request (the proof that came back names the old one, so the keys would be
// refused); the touch kept or sent anywhere but to the node's begin; the hand-over sent although the node refused
// the touch.
test("the one press: the passkey once, the SAME request and account begun again with that touch, then finished with the keys already here", async () => {
    const touch = { nonce: "n1", box: "b1" };
    let touched = 0;
    const n = node({ "/handover/complete": signedAnswer() });
    const how = { post: n.post, push: n.push, state: STATE, account: "prod", block: BLOCK, touch: async () => (++touched, touch) };
    assert.deepEqual(await beginAgain(how), { is: "done" });
    assert.equal(touched, 1);
    assert.deepEqual(n.asked, [
        ["/handover/begin", { account: "prod", state: STATE, touch }],
        ["/handover/complete", { state: STATE, block: BLOCK }],
        ["/handover/finish", { state: STATE }],
    ]);
    // (A test node asks for no touch: none is sent.)
    const test = node({ "/handover/complete": signedAnswer() });
    await beginAgain({ ...how, post: test.post, push: test.push, touch: async () => undefined });
    assert.deepEqual(test.asked[0], ["/handover/begin", { account: "prod", state: STATE }]);
    // (The node refuses the touch: its words, and nothing more is asked.)
    const refused = node({ "/handover/begin": json(403, { error: "this passkey cannot unlock the node's vault" }) });
    assert.deepEqual(await beginAgain({ ...how, post: refused.post, push: refused.push }), { is: "failed", words: "this passkey cannot unlock the node's vault" });
    assert.deepEqual(refused.asked.map(([path]) => path), ["/handover/begin"]);
    // (A passkey that was not touched is the caller's to say: it is not swallowed here.)
    await assert.rejects(beginAgain({ ...how, touch: async () => Promise.reject(new Error("closed")) }), /closed/);
});

// FAULTS: "Cancel" that leaves the keys that came back in the tab (a load of the hand-over's page then offers them
// again); the node not told, so that the link that began the request still offers.
test("Cancel: the tab keeps nothing of the hand-over, and the node is told the request is over", async () => {
    const held = new Map([
        ["x-admin.handover-returned", JSON.stringify({ account: "prod", state: STATE, text: "{}", expires: 9 })],
        ["x-admin.handover-request", JSON.stringify({ account: "prod", state: STATE, expires: 9 })],
        ["something-else", "kept"],
    ]);
    const store = { getItem: (k) => held.get(k) ?? null, setItem: (k, v) => void held.set(k, v), removeItem: (k) => void held.delete(k) };
    const n = node({});
    await cancelHandover({ post: n.post, store, state: STATE });
    assert.deepEqual([...held.keys()], ["something-else"]);
    assert.deepEqual(n.asked, [["/handover/finish", { state: STATE }]]);
    assert.equal(n.pushed.length, 0);
    // The node not reached: the tab has let go all the same.
    held.set("x-admin.handover-returned", "{}");
    await cancelHandover({ post: async () => Promise.reject(new Error("Failed to fetch")), store, state: STATE });
    assert.deepEqual([...held.keys()], ["something-else"]);
});

// THE HAND-OVER WENT THROUGH AND THE PAGE WAS TOLD OTHERWISE (the transaction was applied and its answer was lost;
// the tab was loaded again after it): the chain is asked before anything is said or offered.
// FAULTS: "not handed over" said after a success; the passkey taken again and a transaction signed that the chain
// can only refuse; the hand-over called done on the chain's silence.
test("a hand-over the chain already has is done, whatever the page was told: nothing is said to have failed, and no touch is taken again", async () => {
    const yes = async () => true;
    // The push's answer was lost.
    let n = node({ "/handover/complete": signedAnswer(), push: new Error("Failed to fetch") });
    assert.deepEqual(await completeHandover({ post: n.post, push: n.push, state: STATE, block: BLOCK, already: yes }), { is: "done" });
    assert.deepEqual(n.asked.map(([path]) => path), ["/handover/complete", "/handover/finish"]);
    // The chain's own refusal of a second sending.
    n = node({ "/handover/complete": signedAnswer(), push: { error: "transaction was already applied" } });
    assert.deepEqual(await completeHandover({ post: n.post, push: n.push, state: STATE, block: BLOCK, already: yes }), { is: "done" });
    // The tab loaded again: the node says the consent was used.
    n = node({ "/handover/complete": json(410, { error: "used" }) });
    assert.deepEqual(await completeHandover({ post: n.post, push: n.push, state: STATE, block: BLOCK, already: yes }), { is: "done" });
    assert.equal(n.pushed.length, 0);
    assert.deepEqual(n.asked.at(-1), ["/handover/finish", { state: STATE }]);
    // The chain does not have the keys, or cannot be asked: as the page was told.
    for (const already of [async () => false, async () => Promise.reject(new Error("the chain did not answer"))]) {
        n = node({ "/handover/complete": json(410, { error: "used" }) });
        assert.deepEqual(await completeHandover({ post: n.post, push: n.push, state: STATE, block: BLOCK, already }), { is: "lapsed" });
        n = node({ "/handover/complete": signedAnswer(), push: { error: "transaction has expired" } });
        assert.deepEqual(await completeHandover({ post: n.post, push: n.push, state: STATE, block: BLOCK, already }), { is: "failed", words: "transaction has expired" });
        assert.deepEqual(n.asked.map(([path]) => path), ["/handover/complete"]);
    }
    // A hand-over that went through is not asked about.
    let asked = 0;
    n = node({ "/handover/complete": signedAnswer() });
    await completeHandover({ post: n.post, push: n.push, state: STATE, block: BLOCK, already: async () => (++asked, true) });
    assert.equal(asked, 0);
    // THE ONE PRESS, where the chain has the keys by then: done, with no touch, no request begun, nothing signed.
    let touched = 0;
    n = node({ "/handover/complete": signedAnswer() });
    assert.deepEqual(await beginAgain({ post: n.post, push: n.push, state: STATE, account: "prod", block: BLOCK, touch: async () => (++touched, { nonce: "n", box: "b" }), already: yes }), { is: "done" });
    assert.equal(touched, 0);
    assert.equal(n.pushed.length, 0);
    assert.deepEqual(n.asked, [["/handover/finish", { state: STATE }]]);
});

// WHAT "the chain has the keys" IS: the account on auth-sig, its owner key and its active key exactly the two that
// came back, each in its place, at their numbers.
// FAULTS: "is yours" said of an account on other keys (one key right, the two swapped, another account's service).
test("the keys are on the chain only where the account is on them exactly", async () => {
    const { keysOnChain: keysAreOnChain } = await import("../src/lib/producer-standing.ts");
    const owner = Uint8Array.from({ length: 56 }, (_, i) => i);
    const active = Uint8Array.from({ length: 56 }, (_, i) => 255 - i);
    const pem = (der) => `-----BEGIN PUBLIC KEY-----\n${Buffer.from(der).toString("base64")}\n-----END PUBLIC KEY-----\n`;
    const block = { account: "prod", owner: { key: owner, seq: 0n }, active: { key: active, seq: 0n } };
    const chain = (authService, keys) => async (query, { service }) => {
        assert.match(query, /"prod"/);
        return service === "accounts" ? { getAccount: authService === null ? null : { authService } } : { account: keys };
    };
    const on = (o, a, seqs = ["0", "0"]) => ({ owner: { key: pem(o), seq: seqs[0] }, active: { key: pem(a), seq: seqs[1] } });
    assert.equal(await keysAreOnChain(block, chain("auth-sig", on(owner, active))), true);
    assert.equal(await keysAreOnChain(block, chain("auth-sig", on(owner, active, [0, 0]))), true);
    const other = Uint8Array.from({ length: 56 }, () => 7);
    assert.equal(await keysAreOnChain(block, chain("auth-sig", on(owner, other))), false, "another active key");
    assert.equal(await keysAreOnChain(block, chain("auth-sig", on(other, active))), false, "another owner key");
    assert.equal(await keysAreOnChain(block, chain("auth-sig", on(active, owner))), false, "the two swapped");
    assert.equal(await keysAreOnChain(block, chain("auth-sig", on(owner, active, ["0", "1"]))), false, "another number");
    assert.equal(await keysAreOnChain(block, chain("auth-delg", on(owner, active))), false, "held by the node still");
    assert.equal(await keysAreOnChain(block, chain("auth-sig", null)), false, "no record");
    assert.equal(await keysAreOnChain(block, chain(null, on(owner, active))), false, "no account");
    assert.equal(await keysAreOnChain(block, chain("auth-sig", { owner: on(owner, active).owner, active: null })), false, "one key only");
});
