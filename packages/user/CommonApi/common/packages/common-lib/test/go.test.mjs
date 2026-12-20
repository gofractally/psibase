// WHEN A PAGE FOLLOWS A `go` (src/messaging/client-plugin.ts `goExpected`; src/client-plugin.ts applies it).
//
// The supervisor says where a page goes next: to another app's approval page after the person pressed, or back
// to the app that asked after they decided. A page that navigates on a hint has let another app steer the
// user's wallet, so a `go` is followed only when it answers something THIS page asked.
import assert from "node:assert/strict";
import { test } from "node:test";

const { GO_AFTER_ANSWER_MS, goExpected } = await import("../src/messaging/client-plugin.ts");

const NOW = 1_800_000_000_000;
const page = (more = {}) => ({ proceeding: false, openCalls: 0, answeredAt: 0, now: NOW, ...more });

// THE FAULT THIS CATCHES: the wallet's approval page reads by live queries, so no call of its was answered before
// the person presses; the plugin says `go` INSIDE `decide`, and the supervisor sends it on about a millisecond
// BEFORE `decide`'s own reply. A rule that knows only "a call was answered lately" drops that `go`, and the
// person stays on "You approved this" (as does anyone who took more than ten seconds to press).
test("a `go` that arrives while a call of the page's own is still open is followed", () => {
    assert.equal(goExpected(page({ openCalls: 1 })), true);
    // (Long after the last answer: the person read the request for a minute before pressing.)
    assert.equal(goExpected(page({ openCalls: 1, answeredAt: NOW - 60_000 })), true);
});

test("a `go` with no call of the page's open, none answered lately and nothing asked of the supervisor is dropped", () => {
    assert.equal(goExpected(page()), false);
    assert.equal(goExpected(page({ answeredAt: NOW - GO_AFTER_ANSWER_MS })), false);
    assert.equal(goExpected(page({ answeredAt: NOW - 60_000 })), false);
});

test("the window after an answer is ten seconds, and is not made longer by the rule for an open call", () => {
    assert.equal(GO_AFTER_ANSWER_MS, 10_000);
    assert.equal(goExpected(page({ answeredAt: NOW - (GO_AFTER_ANSWER_MS - 1) })), true);
    assert.equal(goExpected(page({ answeredAt: NOW - (GO_AFTER_ANSWER_MS + 1) })), false);
});

test("a page that asked the supervisor to proceed follows the `go` that answers it", () => {
    assert.equal(goExpected(page({ proceeding: true })), true);
});

// "THE PAGE'S OWN" IS KNOWN BY WHERE THE COUNT COMES FROM: `openCalls` is the size of the table of calls THIS
// document sent and has not been answered (src/client-plugin.ts `waiting`, one per `connect()`, keyed by the
// numbers this document gave). Another page's call is in that page's table, in another document: it is not in
// this count, whatever is open there.
test("another page's open call is not this page's: with none of its own open, the `go` is dropped", () => {
    const other = page({ openCalls: 3 });
    const mine = page({ openCalls: 0 });
    assert.equal(goExpected(other), true);
    assert.equal(goExpected(mine), false);
});
