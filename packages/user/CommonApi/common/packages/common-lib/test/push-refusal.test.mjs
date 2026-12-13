// The refusal of a pushed transaction (src/push-refusal.ts;
// doc/consensus/host-api.md, section 16):
// { cause, error: { trxId, actionIndex, service, method, bytes }, text },
// the body of a status 500 and the `refusal` of a failed trial's PushReply.
import assert from "node:assert/strict";
import { test } from "node:test";

const { NODE_CAUSES, nodeCauseOf, readPushRefusal, refusalOfReply, refusalOfResponse, refusalStep, refusalWords } = await import("../src/push-refusal.ts");

const ID = "ab".repeat(32);
const hex = (text) => Buffer.from(text).toString("hex");
// Plain text is the bare words: no index byte before them.
const answer = (over = {}, error = {}) =>
    JSON.stringify({
        cause: "service",
        error: { trxId: ID, actionIndex: 1, service: "tokens", method: "credit", bytes: hex("insufficient balance"), ...error },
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
    assert.equal(new TextDecoder().decode(refusal.bytes), "insufficient balance");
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
    const timeout = readPushRefusal(answer({ cause: "node", text: "timeout" }, { bytes: "01" }));
    assert.equal(nodeCauseOf(timeout), 1);
    assert.equal(refusalWords(timeout), NODE_CAUSES[1].words);
    const unknown = readPushRefusal(answer({ cause: "node", text: "something new" }, { bytes: "e7" }));
    assert.equal(nodeCauseOf(unknown), 231);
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

// THE FOUR ANSWERS of doc/consensus/host-api.md, section 16, as RTransact is
// to send them, member for member.
const ONE = `{"cause":"service","error":{"trxId":"${ID}","actionIndex":1,"service":"tokens","method":"transfer","bytes":"${hex("insufficient balance")}"},"text":"insufficient balance"}`;
const TWO = `{"cause":"node","error":{"trxId":"${ID}","actionIndex":0,"service":"trade","method":"take","bytes":"01"},"text":"timeout"}`;
const THREE = `{"cause":"service","error":{"trxId":"${ID}","bytes":"${hex("duplicate transaction")}"},"text":"duplicate transaction"}`;

test("(1) a service's abort in the second top-level action", () => {
    const refusal = readPushRefusal(ONE);
    assert.deepEqual([refusal.cause, refusal.actionIndex, refusal.service, refusal.method], ["service", 1, "tokens", "transfer"]);
    assert.deepEqual(refusal.bytes, new Uint8Array(Buffer.from("insufficient balance")));
    assert.equal(refusalWords(refusal), "insufficient balance");
    assert.equal(refusalStep(refusal), "action 2 (tokens::transfer)");
});

test("(2) a node cause: one byte, the code; outside an action it names none", () => {
    const refusal = readPushRefusal(TWO);
    assert.deepEqual([refusal.cause, nodeCauseOf(refusal), refusal.bytes.length], ["node", 1, 1]);
    assert.equal(refusalWords(refusal), NODE_CAUSES[1].words);
    assert.equal(refusalStep(refusal), "action 1 (trade::take)");
    const outside = readPushRefusal(`{"cause":"node","error":{"trxId":"${ID}","bytes":"0c"},"text":"node"}`);
    assert.deepEqual([nodeCauseOf(outside), refusalStep(outside), "actionIndex" in outside], [12, undefined, false]);
});

test("(3) RTransact's own refusal: the id and the bytes, no action", () => {
    const refusal = readPushRefusal(THREE);
    assert.deepEqual(Object.keys(refusal).sort(), ["bytes", "cause", "text", "trxId"]);
    assert.equal(refusal.cause, "service");
    assert.equal(refusalWords(refusal), "duplicate transaction");
    assert.equal(new TextDecoder().decode(refusal.bytes), "duplicate transaction");
});

test("(4) a failed trial: status 200, a PushReply, and the same object as its `refusal`", () => {
    for (const object of [ONE, TWO, THREE]) {
        const reply = JSON.parse(`{"level":"none","outcome":"trial_failed","id":"${ID}","error":"words","refusal":${object}}`);
        // One reader: what it reads of the member is what it reads of the 500's body.
        assert.deepEqual(refusalOfReply(reply), readPushRefusal(object));
    }
    // The trial passed: the member is absent (null is read the same).
    assert.equal(refusalOfReply({ level: "block", outcome: "ok" }), undefined);
    assert.equal(refusalOfReply({ level: "block", outcome: "ok", refusal: null }), undefined);
    // A member that is not the object is an error, not a silence.
    assert.throws(() => refusalOfReply({ outcome: "trial_failed", refusal: "insufficient balance" }));
});

test("hex is read in either case", () => {
    assert.deepEqual(readPushRefusal(ONE.replace(ID, ID.toUpperCase())).trxId, readPushRefusal(ONE).trxId);
});
