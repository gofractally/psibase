// HOW A QUESTION ENDED WITH NOTHING DECIDED (src/messaging/client-plugin.ts; packages/user/Supervisor/DOCK-APPS.md,
// section 5). In the dock another app's question to the person is that app's own page, put up over the page that
// asked. When it ends with nothing decided, the dock says HOW with its `undecided`, the supervisor hands the asking
// page that one word beside the failure, and the page reads it with `undecidedHow`. The word and nothing else: which
// request, whose page and what it asked are not the asking page's to be told.
import assert from "node:assert/strict";
import { test } from "node:test";

const { CLIENT_PLUGIN_REQUEST, UNDECIDED, isClientPluginRequest, undecidedHow, undecidedOf } = await import("../src/messaging/client-plugin.ts");

const said = (more) => isClientPluginRequest({ type: CLIENT_PLUGIN_REQUEST, channel: "c", action: "undecided", app: "tokens", request: "abc", ...more });
/** A failure as the page library throws it (a `ClientPluginError`: its name and what it carries). */
const failure = (more) => Object.assign(new Error("needs-user: tokens 0123456789abcdef0123456789abcdef: Wallet needs your OK: @ex wants to move 2 psi."), { name: "ClientPluginError", source: "plugin", ...more });
const reply = (more) => ({ kind: "reply", id: 4, ok: false, source: "plugin", message: "needs-user: tokens abc: Wallet needs your OK", ...more });

test("the four ways, by these words", () => {
    assert.deepEqual([...UNDECIDED], ["closed", "busy", "blocked", "cannot-show"]);
});

test("the dock's `undecided` says how, in one of the four words; any other word is not a request", () => {
    for (const how of ["closed", "busy", "blocked", "cannot-show"]) assert.equal(said({ how }), true, how);
    for (const how of ["declined", "", "Closed", 1, null, true, ["closed"], { how: "closed" }]) assert.equal(said({ how }), false, JSON.stringify(how));
});

test("an `undecided` that says nothing of how is still taken (a dock's page of before): it says which request, as ever", () => {
    assert.equal(said({}), true);
    assert.equal(said({ how: "closed", request: 7 }), false);
    assert.equal(said({ how: "closed", app: undefined }), false);
});

test("of a failed reply: the word it carries, where it is one of the four", () => {
    for (const how of ["closed", "busy", "blocked", "cannot-show"]) assert.equal(undecidedOf(reply({ undecided: how })), how);
    assert.equal(undecidedOf(reply({})), undefined);
});

test("of a failed reply: anything that is not one of the four words is not handed on", () => {
    // (More than the word: the request, the owning app, the question's words.)
    for (const undecided of ["declined", "", 0, true, null, ["closed"], { how: "closed", app: "tokens", request: "abc" }, "closed: tokens abc"])
        assert.equal(undecidedOf(reply({ undecided })), undefined, JSON.stringify(undecided));
});

test("only of a reply that failed: a result carries none, and nothing that is not a reply does", () => {
    assert.equal(undecidedOf({ kind: "reply", id: 4, ok: true, json: "null", undecided: "closed" }), undefined);
    // (Another answer of the frame's that failed: it is no call's reply.)
    assert.equal(undecidedOf({ kind: "seal", id: 4, ok: false, code: "locked", message: "locked", undecided: "closed" }), undefined);
    assert.equal(undecidedOf(null), undefined);
});

test("the page reads how from the failure it caught", () => {
    for (const how of ["closed", "busy", "blocked", "cannot-show"]) assert.equal(undecidedHow(failure({ undecided: how })), how);
});

test("null for every other failure: one that carries no word (whatever its text says), a word that is not one of the four, an error of another kind, and what is no error", () => {
    // (The text is the plugin's own, and is not read: "needs-user" in it says nothing of how.)
    assert.equal(undecidedHow(failure({})), null);
    assert.equal(undecidedHow(failure({ undecided: "declined" })), null);
    assert.equal(undecidedHow(failure({ undecided: { how: "closed" } })), null);
    assert.equal(undecidedHow(Object.assign(new Error("closed"), { undecided: "closed" })), null);
    assert.equal(undecidedHow({ name: "TypeError", undecided: "closed" }), null);
    assert.equal(undecidedHow(null), null);
    assert.equal(undecidedHow(undefined), null);
});
