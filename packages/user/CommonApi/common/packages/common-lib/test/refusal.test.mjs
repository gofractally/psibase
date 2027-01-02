// The refusal (src/refusal.ts; doc/consensus/host-api.md, section 16):
// { cause, error: { trxId, actionIndex, service, method, bytes }, text },
// the body of a status 500 (a refused push; any query whose run of `serve`
// failed) and the `refusal` of a failed trial's PushReply.
import assert from "node:assert/strict";
import { register } from "node:module";
import { test } from "node:test";

const { NODE_CAUSES, failedAnswer, failedResponse, nodeCauseOf, readRefusal, refusalOfReply, refusalOfResponse, refusalStep, refusalWords } = await import("../src/refusal.ts");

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
    const refusal = readRefusal(answer());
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
    assert.deepEqual(readRefusal(new TextEncoder().encode(answer())), refusal);
});

test("no service name stands before the words", () => {
    assert.ok(!refusalWords(readRefusal(answer())).includes("aborted with message"));
});

test("a failure outside an action names none", () => {
    for (const none of [{ actionIndex: null, service: null, method: null }, { actionIndex: undefined, service: undefined, method: undefined }]) {
        const refusal = readRefusal(answer({ text: "transaction has expired" }, none));
        assert.equal(refusal.actionIndex, undefined);
        assert.equal(refusal.service, undefined);
        assert.equal(refusalStep(refusal), undefined);
        assert.equal(refusalWords(refusal), "transaction has expired");
    }
});

test("the node's cause: the node's own words where it gave any; else the sentence of its code", () => {
    const timeout = readRefusal(answer({ cause: "node", text: "transaction timed out" }, { bytes: "01000000" }));
    assert.equal(nodeCauseOf(timeout), 1);
    assert.equal(refusalWords(timeout), "transaction timed out");
    // No words (empty, blank, or the cause's bare name): this page's sentence for the code.
    for (const text of ["", "  \n", "timeout"]) assert.equal(refusalWords(readRefusal(answer({ cause: "node", text }, { bytes: "01000000" }))), NODE_CAUSES[1].words);
    const unknown = readRefusal(answer({ cause: "node", text: "something new" }, { bytes: "e7000000" }));
    assert.equal(nodeCauseOf(unknown), 231);
    assert.equal(refusalWords(unknown), "something new");
    // No words and a code this page does not know.
    assert.equal(refusalWords(readRefusal(answer({ cause: "node", text: "" }, { bytes: "e7000000" }))), "The node could not run the transaction.");
    // Every code of the table (doc/consensus/host-api.json) has a sentence.
    for (let code = 1; code <= 12; code++) assert.ok(NODE_CAUSES[code].words.length > 0, String(code));
});

test("a typed error that is not text says who refused what", () => {
    assert.equal(refusalWords(readRefusal(answer({ text: "" }, { bytes: "0203" }))), "tokens refused credit.");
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
        assert.throws(() => readRefusal(body), body);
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
    const refusal = readRefusal(ONE);
    assert.deepEqual([refusal.cause, refusal.actionIndex, refusal.service, refusal.method], ["service", 1, "tokens", "transfer"]);
    assert.deepEqual(refusal.bytes, new Uint8Array(Buffer.from("insufficient balance")));
    assert.equal(refusalWords(refusal), "insufficient balance");
    assert.equal(refusalStep(refusal), "action 2 (tokens::transfer)");
});

test("(2) a node cause: the code as a u32, low byte first; outside an action it names none", () => {
    const refusal = readRefusal(TWO);
    assert.deepEqual([refusal.cause, nodeCauseOf(refusal), refusal.bytes.length], ["node", 1, 4]);
    // The cause's bare name is not words of the node's own.
    assert.equal(refusalWords(refusal), NODE_CAUSES[1].words);
    assert.equal(refusalStep(refusal), "action 1 (trade::take)");
    const outside = readRefusal(`{"cause":"node","error":{"trxId":"${ID}","bytes":"0c000000"},"text":"node"}`);
    assert.deepEqual([nodeCauseOf(outside), refusalStep(outside), "actionIndex" in outside], [12, undefined, false]);
});

test("(3) RTransact's own refusal: the id and the bytes, no action", () => {
    const refusal = readRefusal(THREE);
    assert.deepEqual(Object.keys(refusal).sort(), ["bytes", "cause", "text", "trxId"]);
    assert.equal(refusal.cause, "service");
    assert.equal(refusalWords(refusal), "duplicate transaction");
    assert.equal(new TextDecoder().decode(refusal.bytes), "duplicate transaction");
});

test("(4) a failed trial: status 200, a PushReply, and the same object as its `refusal`", () => {
    for (const object of [ONE, TWO, THREE]) {
        const reply = JSON.parse(`{"level":"none","outcome":"trial_failed","id":"${ID}","error":"words","refusal":${object}}`);
        // One reader: what it reads of the member is what it reads of the 500's body.
        assert.deepEqual(refusalOfReply(reply), readRefusal(object));
    }
    // The trial passed: the member is absent (null is read the same).
    assert.equal(refusalOfReply({ level: "block", outcome: "ok" }), undefined);
    assert.equal(refusalOfReply({ level: "block", outcome: "ok", refusal: null }), undefined);
    // A member that is not the object is an error, not a silence.
    assert.throws(() => refusalOfReply({ outcome: "trial_failed", refusal: "insufficient balance" }));
});

test("hex is read in either case", () => {
    assert.deepEqual(readRefusal(ONE.replace(ID, ID.toUpperCase())).trxId, readRefusal(ONE).trxId);
});

// THE BODIES RTRANSACT REALLY GAVE on the Rust tester (the C++ RTransact of
// facceabd4c; its builder's report 0135, section 2), verbatim. The same
// fixtures are in the Rust library's reader (rust/psibase/src/refusal.rs).
const REAL_ABORT = `{"cause":"service","error":{"trxId":"f85d91a855ce6dc30c085e5393be4b433bc79981188eb61c3e912fa9476bc439","actionIndex":1,"service":"accounts","method":"newaccount","bytes":"6163636f756e7420616c726561647920657869737473"},"text":"account already exists"}`;
const REAL_NODE = `{"cause":"node","error":{"trxId":"a53465ce787260e30eb5dddb7d6fd3a885abcb3167dc11a95d9c4e8879f54c1c","actionIndex":1,"service":"alice","method":"nop","bytes":"0a000000"},"text":"unknown service account: alice"}`;
const REAL_SEQUENCE = `{"cause":"service","error":{"trxId":"cff91f2a6cddd6aeb1026305e5bf00cc44ca150edf593b1e83f504f96e59a22a","actionIndex":null,"service":null,"method":null,"bytes":"7472616e73616374696f6e2073657175656e6365203439206973206e6f742061626f766520746865206c617374206f6620616c6963652c2035393a2074686973206f722061206c61746572207472616e73616374696f6e206f6620746865206163636f756e7420776173206170706c696564"},"text":"transaction sequence 49 is not above the last of alice, 59: this or a later transaction of the account was applied"}`;
const REAL_PROOFS = `{"cause":"service","error":{"trxId":"def61367323d408456c7e7cb34b9e3f3ee83fd8c344317d86f837e5ed6763391","actionIndex":null,"service":null,"method":null,"bytes":"70726f6f667320616e6420636c61696d73206d75737420686176652073616d652073697a65"},"text":"proofs and claims must have same size"}`;
// A failed trial (status 200); of its trace, which the report cut, only the end is here.
const REAL_TRIAL = `{"level":"speculative","outcome":"trial_failed","id":"f85d91a855ce6dc30c085e5393be4b433bc79981188eb61c3e912fa9476bc439","head":{"number":38,"id":"00000026d571afdcd6216b2cc17dc35a1eb0ee6eb53b5e62237f26717553f863"},"block":null,"trace":{"actionTraces":[],"error":"account already exists","cause":0},"error":"account already exists","refusal":${REAL_ABORT}}`;
const REAL_PASSED_END = `{"level":"speculative","outcome":"ok","id":"f85d91a855ce6dc30c085e5393be4b433bc79981188eb61c3e912fa9476bc439","error":null,"refusal":null}`;
const REAL_DUPLICATE = `{"level":"speculative","outcome":"trial_failed","id":"a0a1a2a3a4a5a6a7a8a9aaabacadaeafb0b1b2b3b4b5b6b7b8b9babbbcbdbebf","head":null,"block":null,"trace":null,"error":"duplicate transaction","refusal":{"cause":"service","error":{"trxId":"a0a1a2a3a4a5a6a7a8a9aaabacadaeafb0b1b2b3b4b5b6b7b8b9babbbcbdbebf","actionIndex":null,"service":null,"method":null,"bytes":"6475706c6963617465207472616e73616374696f6e"},"text":"duplicate transaction"}}`;

test("real (1): a service's abort in the second action; the method is shown as the node gives it", () => {
    const refusal = readRefusal(REAL_ABORT);
    assert.equal(refusalWords(refusal), "account already exists");
    assert.equal(refusalStep(refusal), "action 2 (accounts::newaccount)");
    assert.equal(new TextDecoder().decode(refusal.bytes), "account already exists");
    assert.equal(refusal.trxId.length, 32);
});

test("real (2): a node cause, its code four bytes low byte first", () => {
    const refusal = readRefusal(REAL_NODE);
    assert.deepEqual([...refusal.bytes], [10, 0, 0, 0]);
    assert.equal(nodeCauseOf(refusal), 10);
    assert.equal(refusalWords(refusal), "unknown service account: alice");
    assert.equal(refusal.text, "unknown service account: alice");
    assert.equal(refusalStep(refusal), "action 2 (alice::nop)");
});

test("real (3): RTransact's own refusals (status 500): null members are no action", async () => {
    const sequence = await refusalOfResponse(new Response(REAL_SEQUENCE, { status: 500, headers: { "Content-Type": "application/json" } }));
    assert.deepEqual([sequence.cause, sequence.actionIndex, sequence.service, sequence.method, refusalStep(sequence)], ["service", undefined, undefined, undefined, undefined]);
    assert.equal(refusalWords(sequence), "transaction sequence 49 is not above the last of alice, 59: this or a later transaction of the account was applied");
    assert.equal(new TextDecoder().decode(sequence.bytes), sequence.text);
    const proofs = readRefusal(REAL_PROOFS);
    assert.deepEqual([refusalWords(proofs), refusalStep(proofs)], ["proofs and claims must have same size", undefined]);
});

test("real (4): a failed trial, a passed one, and a duplicate (status 200)", () => {
    assert.deepEqual(refusalOfReply(JSON.parse(REAL_TRIAL)), readRefusal(REAL_ABORT));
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
    assert.equal(refusalWords(readRefusal("service 'transact' aborted with message: sender does not exist")), "service 'transact' aborted with message: sender does not exist");
    // At most 500 characters are shown; the bytes are whole.
    const long = readRefusal("x".repeat(700));
    assert.deepEqual([long.text.length, long.bytes.length], [500, 700]);
    // An empty body says nothing.
    await assert.rejects(refusalOfResponse(new Response("", { status: 500 })), /empty/);
});

test("the node's object for a failed serve run: `trxId` the empty string (absent and null alike) is no transaction", () => {
    const bytes = hex("transaction has expired");
    for (const id of [`"trxId":"",`, `"trxId":null,`, ""]) {
        const refusal = readRefusal(`{"cause":"service","error":{${id}"actionIndex":null,"service":null,"method":null,"bytes":"${bytes}"},"text":"transaction has expired"}`);
        assert.deepEqual([refusal.cause, refusal.trxId.length, refusalWords(refusal), refusalStep(refusal)], ["service", 0, "transaction has expired", undefined]);
        assert.ok(refusal.trxId instanceof Uint8Array);
    }
    // The short form proposed first, without the action's members.
    assert.equal(readRefusal(`{"cause":"service","error":{"bytes":"${bytes}"},"text":"transaction has expired"}`).trxId.length, 0);
    // An id that is there and is not hex is still an error.
    assert.throws(() => readRefusal(answer({}, { trxId: "xy" })));
});

// A RUN OF `serve` THAT FAILED, FOR ANY QUERY (the node, psinode-http
// `serve_refusal`): status 500, application/json, the object with no
// transaction and no action. The two node bodies are those of the node's
// own tests (rust/node/psinode-http/tests/threads.rs, parking.rs), verbatim.
const QUERY_ABORT = `{"cause":"service","error":{"trxId":"","actionIndex":null,"service":null,"method":null,"bytes":"${hex("the invite is not known here")}"},"text":"the invite is not known here"}`;
const QUERY_TIMED_OUT = `{"cause":"node","error":{"trxId":"","actionIndex":null,"service":null,"method":null,"bytes":"01000000"},"text":"transaction timed out"}`;
const QUERY_NO_CODE = `{"cause":"node","error":{"trxId":"","actionIndex":null,"service":null,"method":null,"bytes":"0a000000"},"text":"unknown service account: transact+1"}`;

test("a failed query, a service's abort: the plain words, and the refusal with no transaction and no action", () => {
    const said = failedAnswer(500, QUERY_ABORT);
    assert.equal(said.words, "the invite is not known here");
    assert.deepEqual([said.refusal.cause, said.refusal.trxId.length, refusalStep(said.refusal), "service" in said.refusal], ["service", 0, undefined, false]);
    assert.equal(new TextDecoder().decode(said.refusal.bytes), "the invite is not known here");
    // The same body as bytes.
    assert.equal(failedAnswer(500, new TextEncoder().encode(QUERY_ABORT)).words, "the invite is not known here");
});

test("a failed query, the node's cause: the node's words; with none, the sentence of the code", () => {
    const timed = failedAnswer(500, QUERY_TIMED_OUT);
    assert.deepEqual([timed.words, timed.refusal.cause, nodeCauseOf(timed.refusal)], ["transaction timed out", "node", 1]);
    const code = failedAnswer(500, QUERY_NO_CODE);
    assert.deepEqual([code.words, nodeCauseOf(code.refusal)], ["unknown service account: transact+1", 10]);
    assert.equal(failedAnswer(500, QUERY_TIMED_OUT.replace("transaction timed out", "")).words, NODE_CAUSES[1].words);
});

test("a failed query of a node that sends words (a 500 that is not JSON): the words, as a service's refusal", () => {
    const said = failedAnswer(500, "service 'invite' aborted with message: the invite is not known here\n");
    assert.equal(said.words, "service 'invite' aborted with message: the invite is not known here");
    assert.deepEqual([said.refusal.cause, said.refusal.trxId.length], ["service", 0]);
});

test("a service's own error is not a refusal: its body as it is, whatever its status", () => {
    // Its own status and JSON (the sign-up's), a 401 in words, a 404 with nothing.
    const own = `{"error":"This sign-up ran out of time.","code":"expired"}`;
    assert.deepEqual(failedAnswer(410, own), { words: own });
    assert.deepEqual(failedAnswer(401, "sign-in required\n"), { words: "sign-in required" });
    assert.deepEqual(failedAnswer(404, ""), { words: "" });
    // The object under another status is not read as one.
    assert.deepEqual(failedAnswer(400, QUERY_ABORT), { words: QUERY_ABORT });
    // A 500 a service answered itself, in JSON of its own form; and an empty one.
    assert.deepEqual(failedAnswer(500, own), { words: own });
    assert.deepEqual(failedAnswer(500, ""), { words: "" });
});

test("a failed response is read once, as its status and body say", async () => {
    const json = { status: 500, headers: { "Content-Type": "application/json" } };
    assert.equal((await failedResponse(new Response(QUERY_ABORT, json))).words, "the invite is not known here");
    assert.equal((await failedResponse(new Response("sign-in required", { status: 401 }))).refusal, undefined);
});

// THE LIBRARY'S FETCH HELPERS (src/rpc.ts, `throwIfError`): what every
// page that asks through them shows for a failed query.
// (rpc.ts names its neighbours as the bundler finds them, without `.ts`.)
register(
    `data:text/javascript,${encodeURIComponent(`
        export async function resolve(specifier, context, next) {
            if (/^\\.\\/[a-z-]+$/.test(specifier) && context.parentURL?.includes("/common-lib/src/")) return next(specifier + ".ts", context);
            return next(specifier, context);
        }
    `)}`,
);
globalThis.window ??= { location: new URL("https://tokens.psibase.test/") };
const rpc = await import("../src/rpc.ts");
const answering = async (status, body, ask) => {
    const real = globalThis.fetch;
    globalThis.fetch = async () => new Response(body, { status, headers: { "Content-Type": status === 500 ? "application/json" : "text/plain" } });
    try {
        await ask();
    } catch (e) {
        return e;
    } finally {
        globalThis.fetch = real;
    }
    assert.fail("the helper did not throw");
};
const HELPERS = {
    getJson: () => rpc.getJson("/api/thing"),
    getText: () => rpc.getText("/api/thing"),
    getArrayBuffer: () => rpc.getArrayBuffer("/api/thing"),
    postGraphQLGetJson: () => rpc.postGraphQLGetJson("/graphql", "{ thing }"),
    postJsonGetJson: () => rpc.postJsonGetJson("/api/thing", {}),
    postTextGetJson: () => rpc.postTextGetJson("/api/thing", "x"),
    postArrayBufferGetJson: () => rpc.postArrayBufferGetJson("/api/thing", new Uint8Array(1)),
};

for (const [name, ask] of Object.entries(HELPERS)) {
    test(`${name}: a failed query's error says the plain words and holds the refusal`, async () => {
        // (a) a service's abort
        const abort = await answering(500, QUERY_ABORT, ask);
        assert.ok(abort instanceof rpc.RPCError);
        assert.deepEqual([abort.message, abort.status, abort.refusal.cause, abort.refusal.text], ["the invite is not known here", 500, "service", "the invite is not known here"]);
        // (b) the node's cause, with its words
        const timed = await answering(500, QUERY_TIMED_OUT, ask);
        assert.deepEqual([timed.message, timed.refusal.cause, nodeCauseOf(timed.refusal)], ["transaction timed out", "node", 1]);
        // (c) an older node: the words as text
        const words = await answering(500, "the invite is not known here", ask);
        assert.deepEqual([words.message, words.refusal.cause], ["the invite is not known here", "service"]);
        // (d) the service's own error: its body, and no refusal
        const own = await answering(404, `{"error":"no such thing"}`, ask);
        assert.deepEqual([own.message, own.status, own.refusal], [`{"error":"no such thing"}`, 404, undefined]);
        const unsigned = await answering(401, "sign-in required", ask);
        assert.deepEqual([unsigned.message, unsigned.status, unsigned.refusal], ["sign-in required", 401, undefined]);
    });
}

test("a browser page must ask Home instead of posting signed bytes directly", async (t) => {
    const fetch = t.mock.method(globalThis, "fetch", async () => { throw Error("unexpected post"); });
    await assert.rejects(rpc.pushPackedSignedTransactionToBlock("https://tokens.psibase.test/", new Uint8Array(1)), /dock.submitSigned/);
    assert.equal(fetch.mock.callCount(), 0);
});

test("a refused native push says the node's words too, where the node gave any", async (t) => {
    const browser = globalThis.window;
    delete globalThis.window;
    t.after(() => { globalThis.window = browser; });
    const pushed = (status, body) => answering(status, body, () => rpc.pushPackedSignedTransactionToBlock("https://tokens.psibase.test/", new Uint8Array(1)));
    // Status 500: the node's cause with its text, which the page used to drop for its own sentence.
    const node = await pushed(500, REAL_NODE);
    assert.deepEqual([node.message, nodeCauseOf(node.refusal), refusalStep(node.refusal)], ["unknown service account: alice", 10, "action 2 (alice::nop)"]);
    // The node's cause with no words: the page's sentence.
    const silent = await pushed(500, REAL_NODE.replace("unknown service account: alice", ""));
    assert.equal(silent.message, NODE_CAUSES[10].words);
    // A service's abort, Transact's own refusal as the node now answers it, and an older node's words.
    assert.equal((await pushed(500, REAL_ABORT)).message, "account already exists");
    const expired = await pushed(500, `{"cause":"service","error":{"trxId":"","actionIndex":null,"service":null,"method":null,"bytes":"${hex("transaction has expired")}"},"text":"transaction has expired"}`);
    assert.deepEqual([expired.message, expired.refusal.trxId.length], ["transaction has expired", 0]);
    assert.equal((await pushed(500, "transaction has expired")).message, "transaction has expired");
    // A failed trial (status 200): the same words, from the reply's member.
    const trial = await pushed(200, REAL_TRIAL.replace(REAL_ABORT, REAL_NODE));
    assert.deepEqual([trial.message, trial.reply.outcome], ["unknown service account: alice", "trial_failed"]);
});

// ---- the refusals a signer meets for the block it names and its budget (doc/consensus/claims.md), told apart by their words ----

const { signersRefusal } = await import("../src/refusal.ts");

test("a header whose index names no block of this chain: the one wording of the nodes and of Transact", () => {
    assert.equal(signersRefusal("the transaction names a block this chain does not hold"), "names-no-block");
});

test("the wording Transact had before the one wording is an ordinary refusal: it is none of a signer's cases", () => {
    assert.equal(signersRefusal("transaction references non-existing block"), undefined);
});

test("a limit for proofs that does not cover the signatures, for one and for several", () => {
    assert.deepEqual(
        ["the chain's limit for proofs does not cover one signature", "the chain's limit for proofs does not cover 3 signatures"].map(signersRefusal),
        ["limit-covers-no-signature", "limit-covers-no-signature"],
    );
});

test("a sign-in that names a block (the 400 of /login)", () => {
    assert.equal(signersRefusal("Login transaction must name no block"), "sign-in-names-a-block");
});

test("the words are found inside what stands around them, as a plugin or a page hands them on", () => {
    assert.equal(signersRefusal("chain: the transaction names a block this chain does not hold"), "names-no-block");
});

test("other refusals that speak of a block, a limit or a sign-in are none of these", () => {
    const others = [
        "transaction's reference block is more than 120 blocks old",
        "transaction has expired",
        "The transaction went over a limit of the network.",
        "transaction sequence 1800000000 is not above the last of alice, 1800000000: this or a later transaction of the account was applied",
        "sign-in required",
        "",
    ];
    assert.deepEqual(others.map(signersRefusal), others.map(() => undefined));
});
