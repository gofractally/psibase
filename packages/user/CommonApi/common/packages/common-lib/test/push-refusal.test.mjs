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
    const timeout = readPushRefusal(answer({ cause: "node", text: "timeout" }, { bytes: "01000000" }));
    assert.equal(nodeCauseOf(timeout), 1);
    assert.equal(refusalWords(timeout), NODE_CAUSES[1].words);
    const unknown = readPushRefusal(answer({ cause: "node", text: "something new" }, { bytes: "e7000000" }));
    assert.equal(nodeCauseOf(unknown), 231);
    assert.equal(refusalWords(unknown), "something new");
    // Every code of the table (doc/consensus/host-api.json) has a sentence.
    for (let code = 1; code <= 12; code++) assert.ok(NODE_CAUSES[code].words.length > 0, String(code));
});

test("a typed error that is not text says who refused what", () => {
    assert.equal(refusalWords(readPushRefusal(answer({ text: "" }, { bytes: "0203" }))), "tokens refused credit.");
});

test("JSON that is not the answer, and an empty body, are refused", () => {
    for (const body of [
        "",
        "  \n",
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
const TWO = `{"cause":"node","error":{"trxId":"${ID}","actionIndex":0,"service":"trade","method":"take","bytes":"01000000"},"text":"timeout"}`;
const THREE = `{"cause":"service","error":{"trxId":"${ID}","bytes":"${hex("duplicate transaction")}"},"text":"duplicate transaction"}`;

test("(1) a service's abort in the second top-level action", () => {
    const refusal = readPushRefusal(ONE);
    assert.deepEqual([refusal.cause, refusal.actionIndex, refusal.service, refusal.method], ["service", 1, "tokens", "transfer"]);
    assert.deepEqual(refusal.bytes, new Uint8Array(Buffer.from("insufficient balance")));
    assert.equal(refusalWords(refusal), "insufficient balance");
    assert.equal(refusalStep(refusal), "action 2 (tokens::transfer)");
});

test("(2) a node cause: the code as a u32, low byte first; outside an action it names none", () => {
    const refusal = readPushRefusal(TWO);
    assert.deepEqual([refusal.cause, nodeCauseOf(refusal), refusal.bytes.length], ["node", 1, 4]);
    assert.equal(refusalWords(refusal), NODE_CAUSES[1].words);
    assert.equal(refusalStep(refusal), "action 1 (trade::take)");
    const outside = readPushRefusal(`{"cause":"node","error":{"trxId":"${ID}","bytes":"0c000000"},"text":"node"}`);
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

// THE BODIES RTRANSACT REALLY GAVE on the Rust tester (the C++ RTransact of
// facceabd4c; its builder's report 0135, section 2), verbatim. The same
// fixtures are in the transact plugin's refusal.rs and clpsi's refusal.rs.
const REAL_ABORT = `{"cause":"service","error":{"trxId":"f85d91a855ce6dc30c085e5393be4b433bc79981188eb61c3e912fa9476bc439","actionIndex":1,"service":"accounts","method":"newaccount","bytes":"6163636f756e7420616c726561647920657869737473"},"text":"account already exists"}`;
const REAL_NODE = `{"cause":"node","error":{"trxId":"a53465ce787260e30eb5dddb7d6fd3a885abcb3167dc11a95d9c4e8879f54c1c","actionIndex":1,"service":"alice","method":"nop","bytes":"0a000000"},"text":"unknown service account: alice"}`;
const REAL_SEQUENCE = `{"cause":"service","error":{"trxId":"cff91f2a6cddd6aeb1026305e5bf00cc44ca150edf593b1e83f504f96e59a22a","actionIndex":null,"service":null,"method":null,"bytes":"7472616e73616374696f6e2073657175656e6365203439206973206e6f742061626f766520746865206c617374206f6620616c6963652c2035393a2074686973206f722061206c61746572207472616e73616374696f6e206f6620746865206163636f756e7420776173206170706c696564"},"text":"transaction sequence 49 is not above the last of alice, 59: this or a later transaction of the account was applied"}`;
const REAL_PROOFS = `{"cause":"service","error":{"trxId":"def61367323d408456c7e7cb34b9e3f3ee83fd8c344317d86f837e5ed6763391","actionIndex":null,"service":null,"method":null,"bytes":"70726f6f667320616e6420636c61696d73206d75737420686176652073616d652073697a65"},"text":"proofs and claims must have same size"}`;
// A failed trial (status 200); of its trace, which the report cut, only the end is here.
const REAL_TRIAL = `{"level":"speculative","outcome":"trial_failed","id":"f85d91a855ce6dc30c085e5393be4b433bc79981188eb61c3e912fa9476bc439","head":{"number":38,"id":"00000026d571afdcd6216b2cc17dc35a1eb0ee6eb53b5e62237f26717553f863"},"block":null,"trace":{"actionTraces":[],"error":"account already exists","cause":0},"error":"account already exists","refusal":${REAL_ABORT}}`;
const REAL_PASSED_END = `{"level":"speculative","outcome":"ok","id":"f85d91a855ce6dc30c085e5393be4b433bc79981188eb61c3e912fa9476bc439","error":null,"refusal":null}`;
const REAL_DUPLICATE = `{"level":"speculative","outcome":"trial_failed","id":"a0a1a2a3a4a5a6a7a8a9aaabacadaeafb0b1b2b3b4b5b6b7b8b9babbbcbdbebf","head":null,"block":null,"trace":null,"error":"duplicate transaction","refusal":{"cause":"service","error":{"trxId":"a0a1a2a3a4a5a6a7a8a9aaabacadaeafb0b1b2b3b4b5b6b7b8b9babbbcbdbebf","actionIndex":null,"service":null,"method":null,"bytes":"6475706c6963617465207472616e73616374696f6e"},"text":"duplicate transaction"}}`;

test("real (1): a service's abort in the second action; the method is shown as the node gives it", () => {
    const refusal = readPushRefusal(REAL_ABORT);
    assert.equal(refusalWords(refusal), "account already exists");
    assert.equal(refusalStep(refusal), "action 2 (accounts::newaccount)");
    assert.equal(new TextDecoder().decode(refusal.bytes), "account already exists");
    assert.equal(refusal.trxId.length, 32);
});

test("real (2): a node cause, its code four bytes low byte first", () => {
    const refusal = readPushRefusal(REAL_NODE);
    assert.deepEqual([...refusal.bytes], [10, 0, 0, 0]);
    assert.equal(nodeCauseOf(refusal), 10);
    assert.equal(refusalWords(refusal), NODE_CAUSES[10].words);
    assert.equal(refusal.text, "unknown service account: alice");
    assert.equal(refusalStep(refusal), "action 2 (alice::nop)");
});

test("real (3): RTransact's own refusals (status 500): null members are no action", async () => {
    const sequence = await refusalOfResponse(new Response(REAL_SEQUENCE, { status: 500, headers: { "Content-Type": "application/json" } }));
    assert.deepEqual([sequence.cause, sequence.actionIndex, sequence.service, sequence.method, refusalStep(sequence)], ["service", undefined, undefined, undefined, undefined]);
    assert.equal(refusalWords(sequence), "transaction sequence 49 is not above the last of alice, 59: this or a later transaction of the account was applied");
    assert.equal(new TextDecoder().decode(sequence.bytes), sequence.text);
    const proofs = readPushRefusal(REAL_PROOFS);
    assert.deepEqual([refusalWords(proofs), refusalStep(proofs)], ["proofs and claims must have same size", undefined]);
});

test("real (4): a failed trial, a passed one, and a duplicate (status 200)", () => {
    assert.deepEqual(refusalOfReply(JSON.parse(REAL_TRIAL)), readPushRefusal(REAL_ABORT));
    assert.equal(refusalOfReply(JSON.parse(REAL_PASSED_END)), undefined);
    const duplicate = refusalOfReply(JSON.parse(REAL_DUPLICATE));
    assert.deepEqual([duplicate.cause, refusalWords(duplicate), refusalStep(duplicate)], ["service", "duplicate transaction", undefined]);
    assert.equal(duplicate.trxId[0], 0xa0);
});

// A FAILED `serve` RUN (section 16): Transact's own refusals inside the
// push request. Today the node answers the words as text; proposed, the
// object with `trxId` the empty string. Both are read.
test("a 500 that is not JSON is a service's refusal in the body's words, with no id and no action", async () => {
    const refusal = await refusalOfResponse(new Response("  transaction has expired\n", { status: 500, headers: { "Content-Type": "text/html" } }));
    assert.deepEqual([refusal.cause, refusal.text, refusal.trxId.length, refusalStep(refusal), "service" in refusal], ["service", "transaction has expired", 0, undefined, false]);
    assert.equal(refusalWords(refusal), "transaction has expired");
    assert.equal(new TextDecoder().decode(refusal.bytes), "transaction has expired");
    // The words as the node gives them, whatever stands before them.
    assert.equal(refusalWords(readPushRefusal("service 'transact' aborted with message: sender does not exist")), "service 'transact' aborted with message: sender does not exist");
    // At most 500 characters are shown; the bytes are whole.
    const long = readPushRefusal("x".repeat(700));
    assert.deepEqual([long.text.length, long.bytes.length], [500, 700]);
    // An empty body says nothing.
    await assert.rejects(refusalOfResponse(new Response("", { status: 500 })), /empty/);
});

test("the node's object for a failed serve run: `trxId` the empty string (absent and null alike) is no transaction", () => {
    const bytes = hex("transaction has expired");
    for (const id of [`"trxId":"",`, `"trxId":null,`, ""]) {
        const refusal = readPushRefusal(`{"cause":"service","error":{${id}"actionIndex":null,"service":null,"method":null,"bytes":"${bytes}"},"text":"transaction has expired"}`);
        assert.deepEqual([refusal.cause, refusal.trxId.length, refusalWords(refusal), refusalStep(refusal)], ["service", 0, "transaction has expired", undefined]);
        assert.ok(refusal.trxId instanceof Uint8Array);
    }
    // The short form proposed first, without the action's members.
    assert.equal(readPushRefusal(`{"cause":"service","error":{"bytes":"${bytes}"},"text":"transaction has expired"}`).trxId.length, 0);
    // An id that is there and is not hex is still an error.
    assert.throws(() => readPushRefusal(answer({}, { trxId: "xy" })));
});
