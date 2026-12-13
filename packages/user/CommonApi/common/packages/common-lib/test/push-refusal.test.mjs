// The node's answer to a push it refused (src/push-refusal.ts;
// doc/consensus/host-api.md, section 4): status 500 and
// { cause, error: { trxId, actionIndex, service, method, bytes }, text }.
import assert from "node:assert/strict";
import { test } from "node:test";

const { NODE_CAUSES, nodeCauseOf, readPushRefusal, refusalOfResponse, refusalStep, refusalWords } = await import("../src/push-refusal.ts");

const ID = "ab".repeat(32);
// Alternative 0 (text) of a service's error: the variant's index, then the text.
const answer = (over = {}, error = {}) =>
    JSON.stringify({
        cause: "service",
        error: { trxId: ID, actionIndex: 1, service: "tokens", method: "credit", bytes: "00696e73756666696369656e742062616c616e6365", ...error },
        text: "insufficient balance",
        ...over,
    });

test("a service's refusal: its words as they are, the action that failed, the bytes as bytes", () => {
    const refusal = readPushRefusal(answer());
    assert.equal(refusal.cause, "service");
    assert.equal(refusal.text, "insufficient balance");
    assert.equal(refusalWords(refusal), "insufficient balance");
    assert.deepEqual([refusal.actionIndex, refusal.service, refusal.method], [1, "tokens", "credit"]);
    assert.equal(refusalStep(refusal), "action 2 (tokens::credit)");
    assert.ok(refusal.trxId instanceof Uint8Array && refusal.trxId.length === 32 && refusal.trxId[0] === 0xab);
    assert.ok(refusal.bytes instanceof Uint8Array);
    assert.equal(new TextDecoder().decode(refusal.bytes.slice(1)), "insufficient balance");
    assert.equal(nodeCauseOf(refusal), undefined);
    // The same answer as bytes.
    assert.deepEqual(readPushRefusal(new TextEncoder().encode(answer())), refusal);
});

test("no service name stands before the words", () => {
    assert.ok(!refusalWords(readPushRefusal(answer())).includes("aborted with message"));
});

test("a failure outside an action names none", () => {
    for (const none of [{ actionIndex: null, service: null, method: null }, { actionIndex: undefined, service: undefined, method: undefined }]) {
        const refusal = readPushRefusal(answer({ text: "transaction has expired" }, none));
        assert.equal(refusal.actionIndex, undefined);
        assert.equal(refusal.service, undefined);
        assert.equal(refusalStep(refusal), undefined);
        assert.equal(refusalWords(refusal), "transaction has expired");
    }
});

test("the node's cause: the sentence of its code; an unknown code shows the node's text", () => {
    const timeout = readPushRefusal(answer({ cause: "node", text: "timeout" }, { bytes: "01000000" }));
    assert.equal(nodeCauseOf(timeout), 1);
    assert.equal(refusalWords(timeout), NODE_CAUSES[1].words);
    const unknown = readPushRefusal(answer({ cause: "node", text: "something new" }, { bytes: "e7030000" }));
    assert.equal(nodeCauseOf(unknown), 999);
    assert.equal(refusalWords(unknown), "something new");
    // Every code of the table (doc/consensus/host-api.json) has a sentence.
    for (let code = 1; code <= 12; code++) assert.ok(NODE_CAUSES[code].words.length > 0, String(code));
});

test("a typed error that is not text says who refused what", () => {
    assert.equal(refusalWords(readPushRefusal(answer({ text: "" }, { bytes: "0203" }))), "tokens refused credit.");
});

test("what is not the answer is refused, old forms included", () => {
    for (const body of [
        "service 'tokens' aborted with message: insufficient balance",
        "{}",
        "null",
        JSON.stringify({ cause: "service", text: "x" }),
        JSON.stringify({ cause: "other", error: { trxId: ID, bytes: "" }, text: "x" }),
        answer({}, { bytes: "0g" }),
        answer({}, { bytes: "abc" }),
        answer({}, { actionIndex: "1" }),
        answer({ text: undefined }),
    ])
        assert.throws(() => readPushRefusal(body), body);
});

test("only a status 500 is a refusal", async () => {
    assert.equal(await refusalOfResponse(new Response("{}", { status: 200 })), undefined);
    assert.equal(await refusalOfResponse(new Response("no", { status: 503 })), undefined);
    assert.equal((await refusalOfResponse(new Response(answer(), { status: 500 }))).text, "insufficient balance");
});
