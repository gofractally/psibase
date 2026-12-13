// What the admin pages show for a request that failed
// (src/lib/failed-answer.ts, and the two that word their own:
// src/lib/admin-requests.ts, src/lib/admin-login.ts). A run of `serve`
// that failed is answered by the node with status 500 and the refusal as
// JSON (doc/consensus/host-api.md, section 16); an older node sends the
// words as text; a service's own error keeps its own status and body.
//
// yarn test (from packages/local/XAdmin/ui)
import assert from "node:assert/strict";
import test from "node:test";

import { adminLogin, AdminLoginError } from "../src/lib/admin-login.ts";
import { adminRequests } from "../src/lib/admin-requests.ts";
import { failedStep, failedWords } from "../src/lib/failed-answer.ts";

const hex = (text) => Buffer.from(text).toString("hex");
// (a) a service's abort, (b) the node's cause with its words: as the node
// writes them (psinode-http `serve_refusal`; (b) is its tests' own body).
const ABORT = `{"cause":"service","error":{"trxId":"","actionIndex":null,"service":null,"method":null,"bytes":"${hex("no such package: Tokens")}"},"text":"no such package: Tokens"}`;
const TIMED_OUT = `{"cause":"node","error":{"trxId":"","actionIndex":null,"service":null,"method":null,"bytes":"01000000"},"text":"transaction timed out"}`;
const json = { "Content-Type": "application/json" };
const ANSWERS = {
    abort: () => new Response(ABORT, { status: 500, headers: json }),
    node: () => new Response(TIMED_OUT, { status: 500, headers: json }),
    // (c) an older node: the words as text
    words: () => new Response("no such package: Tokens\n", { status: 500 }),
    // (d) the service's own errors
    own: () => new Response(`{"error":"Wrong password."}`, { status: 403, headers: json }),
    unsigned: () => new Response("Not authorized", { status: 401 }),
    silent: () => new Response("", { status: 502 }),
};

test("the words of a failed answer: the refusal's, the body's, or the status", async () => {
    assert.equal(await failedWords(ANSWERS.abort()), "no such package: Tokens");
    assert.equal(await failedWords(ANSWERS.node()), "transaction timed out");
    assert.equal(await failedWords(ANSWERS.words()), "no such package: Tokens");
    assert.equal(await failedWords(ANSWERS.unsigned()), "Not authorized");
    assert.equal(await failedWords(ANSWERS.silent()), "The node answered 502.");
});

test("a step of an install that failed says the step and the plain words (install-files.ts, package-api.ts)", async () => {
    assert.equal(await failedStep("Failed to install package", ANSWERS.abort()), "Failed to install package: no such package: Tokens");
    assert.equal(await failedStep("Failed to install package", ANSWERS.node()), "Failed to install package: transaction timed out");
    assert.equal(await failedStep("Failed to install service tokens", ANSWERS.words()), "Failed to install service tokens: no such package: Tokens");
    assert.equal(await failedStep("Failed to register server for tokens", ANSWERS.unsigned()), "Failed to register server for tokens: Not authorized");
    assert.equal(await failedStep("Failed to upload data file /a to tokens", ANSWERS.silent()), "Failed to upload data file /a to tokens: the node answered 502");
});

test("a token the node would not give: the error holds the plain words (admin-requests.ts)", async () => {
    const said = async (answer) => {
        const requests = adminRequests({ ask: async () => answer(), adminOrigin: "https://x-admin.node.example", signedIn: () => true });
        return requests.fetch("https://x-peers.node.example/peers").then(
            () => assert.fail("the request was made without a token"),
            (e) => e.message,
        );
    };
    assert.equal(await said(ANSWERS.abort), "no such package: Tokens");
    assert.equal(await said(ANSWERS.node), "transaction timed out");
    assert.equal(await said(ANSWERS.words), "no such package: Tokens");
    assert.equal(await said(ANSWERS.unsigned), "Not authorized");
});

test("the sign-in's routes: the node's own error first, a refusal's words, text, then the status (admin-login.ts)", async () => {
    const said = (answer) =>
        adminLogin(async () => answer())
            .state()
            .then(
                () => assert.fail("a failed answer was taken"),
                (e) => (assert.ok(e instanceof AdminLoginError), [e.status, e.message]),
            );
    assert.deepEqual(await said(ANSWERS.abort), [500, "no such package: Tokens"]);
    assert.deepEqual(await said(ANSWERS.node), [500, "transaction timed out"]);
    assert.deepEqual(await said(ANSWERS.words), [500, "no such package: Tokens"]);
    assert.deepEqual(await said(ANSWERS.own), [403, "Wrong password."]);
    assert.deepEqual(await said(ANSWERS.unsigned), [401, "Not authorized"]);
    assert.deepEqual(await said(ANSWERS.silent), [502, "The node refused the request (502)."]);
    // A page of HTML is not words.
    assert.deepEqual(await said(() => new Response("<html>Bad gateway</html>", { status: 500 })), [500, "The node refused the request (500)."]);
});
