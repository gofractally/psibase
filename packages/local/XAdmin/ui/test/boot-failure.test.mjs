// What the boot page shows for a transaction that failed (src/lib/action-stack.ts).
import assert from "node:assert/strict";
import { test } from "node:test";

const { failureLines, refusedTrace } = await import("../src/lib/action-stack.ts");
const { readRefusal, refusalWords } = await import("../../../../user/CommonApi/common/packages/common-lib/src/refusal.ts");

const action = (sender, service, method) => ({ sender, service, method, rawData: "" });

test("a refused transaction shows the action the node named and the service's own words", () => {
    const refusal = readRefusal(
        JSON.stringify({ cause: "service", error: { trxId: "00".repeat(32), actionIndex: 2, service: "packages", method: "postinstall", bytes: "00" }, text: "package is not installed" }),
    );
    const trace = refusedTrace(refusal, refusalWords(refusal));
    assert.deepEqual(trace.actionTraces, []);
    assert.deepEqual(failureLines(trace), ["action 3: packages::postinstall", "package is not installed"]);
    // No service name stands before the words.
    assert.ok(!failureLines(trace).join("\n").includes("aborted with message"));
});

test("a refusal outside an action shows the words alone", () => {
    assert.deepEqual(failureLines(refusedTrace({}, "transaction has expired")), ["transaction has expired"]);
});

test("a refusal inside the push request itself (a 500 that is not JSON) shows the node's words alone", () => {
    const refusal = readRefusal("sender does not exist\n");
    assert.deepEqual(failureLines(refusedTrace(refusal, refusalWords(refusal))), ["sender does not exist"]);
});

test("a real refusal names the method as the node gives it", () => {
    const refusal = readRefusal(
        `{"cause":"service","error":{"trxId":"f85d91a855ce6dc30c085e5393be4b433bc79981188eb61c3e912fa9476bc439","actionIndex":1,"service":"accounts","method":"newaccount","bytes":"6163636f756e7420616c726561647920657869737473"},"text":"account already exists"}`,
    );
    assert.deepEqual(failureLines(refusedTrace(refusal, refusalWords(refusal))), ["action 2: accounts::newaccount", "account already exists"]);
});

test("the node's cause is the node's words; with none, the sentence of its code", () => {
    const said = (text) => readRefusal(JSON.stringify({ cause: "node", error: { trxId: "00".repeat(32), actionIndex: 0, service: "setcode", method: "setCode", bytes: "04000000" }, text }));
    const words = said("service exceeded its memory limit");
    assert.deepEqual(failureLines(refusedTrace(words, refusalWords(words))), ["action 1: setcode::setCode", "service exceeded its memory limit"]);
    const none = said("");
    assert.deepEqual(failureLines(refusedTrace(none, refusalWords(none))), ["action 1: setcode::setCode", "A service the transaction ran needed more memory than a service is given."]);
});

test("a transaction that failed in a block shows the actions on the way to the failure, from its trace", () => {
    const inner = { action: action("packages", "setcode", "setCode"), rawRetval: "", innerTraces: [], totalTime: 0, error: "no" };
    const ok = { action: action("root", "accounts", "newAccount"), rawRetval: "", innerTraces: [], totalTime: 0 };
    const outer = { action: action("root", "packages", "postinstall"), rawRetval: "", innerTraces: [{ inner: { ConsoleTrace: {} } }, { inner: { ActionTrace: inner } }], totalTime: 0, error: "no" };
    assert.deepEqual(failureLines({ actionTraces: [ok, outer], error: "the code is not wasm" }), ["root => packages::postinstall", "packages => setcode::setCode", "the code is not wasm"]);
});
