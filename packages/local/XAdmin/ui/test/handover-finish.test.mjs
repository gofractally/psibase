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
