// @vitest-environment node
// WHAT A PLUGIN IS HANDED OF ITS OWN ACTIONS' ANSWERS (answers.ts): what the node's reply to a push says each action
// of the transaction answered, and which of those the submitting plugin is handed.
//
// THE REPLIES OF THE FIRST GROUP ARE MADE BY HAND, in the JSON form the push service writes a reply in
// (PUSH-LEVELS.md; RTransact.cpp `PushReplyRef`, `refs::TransactionTrace`). The root's return value is packed there
// by psio's `list(bytes)`, the type `SignedTransaction.proofs` is, which transaction-vectors.test.ts holds to the
// bytes Rust packed. No node answered any of those.
//
// THE LAST GROUP STANDS ON TWO ANSWERS A NODE SENT (answers.applied.fixture.json, answers.refused.fixture.json): the
// Rust node's answers to two pushes of the walk e2e/signed-log.mjs (its REPLIES), on a chain started in production
// mode, 25 December 2026. Each is whole, as the walk read it, WITH ONE CHANGE: the walk's account is named `alice`
// wherever its name stood as text (three places and one). What is packed, in hex, is as the node sent it.
import { describe, expect, it } from "vitest";

import * as psio from "../../../../../../external/psio/js/src/index";
import { answersOfPushReply, ownAnswers } from "./answers";
import nodeApplied from "./answers.applied.fixture.json";
import nodeRefused from "./answers.refused.fixture.json";

const hex = (bytes: Uint8Array) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
const NOTHING = new Uint8Array(0);
/** What the transaction service returns from its root call: the packed list of what each action returned. */
const returned = (...entries: Uint8Array[]) => hex(psio.list(psio.bytes).encodeChecked(entries));
type Trace = { action: { sender: string; service: string; method: string; rawData: string }; rawRetval: string; innerTraces: unknown[]; totalTime: number; error: null };
const trace = (sender: string, service: string, method: string, rawRetval = "", inner: Trace[] = []): Trace => ({
    action: { sender, service, method, rawData: "" },
    rawRetval,
    innerTraces: inner.map((t) => ({ inner: { ActionTrace: t } })),
    totalTime: 1500,
    error: null,
});
/**
 * The root of a transaction's trace as the node makes it: nobody's call of `transact`, with the transaction's
 * actions INSIDE it among the service's own calls. Each inner trace here has a return value of its own that is NOT
 * what the root says: an answer read from an inner trace shows.
 */
const root = (rawRetval: string) =>
    trace("", "transact", "", rawRetval, [
        trace("transact", "accounts", "billCpu", "aa"),
        trace("alice", "tokens", "credit", "bb"),
        trace("alice", "tokens", "debit", "cc"),
        trace("alice", "symbol", "buy", "dd"),
    ]);
const ID = "ab".repeat(32);
const applied = (actionTraces: unknown, more: object = {}) =>
    JSON.stringify({ level: "block", outcome: "ok", id: ID, head: null, block: { number: 61, id: ID }, trace: { actionTraces, error: null, cause: null }, error: null, ...more });
const SEVEN = Uint8Array.of(7, 0, 0, 0);

describe("what each action of a pushed transaction answered, as the node's reply to the push says it (`answersOfPushReply`)", () => {
    it("is the ROOT's own return value, one entry for each action in the transaction's order: only the second of three returned something", () => {
        expect(answersOfPushReply(applied([root(returned(NOTHING, SEVEN, NOTHING))]), 3)).toEqual([NOTHING, SEVEN, NOTHING]);
    });

    it("NO ACTION RETURNED ANYTHING: the root has no return value at all, and that is every entry empty, not nothing said", () => {
        expect(answersOfPushReply(applied([root("")]), 3)).toEqual([NOTHING, NOTHING, NOTHING]);
    });

    it("is read at the level final as at block", () => {
        expect(answersOfPushReply(applied([root(returned(SEVEN))], { level: "final" }), 1)).toEqual([SEVEN]);
    });

    it("is read from the reply's bytes as from its text, and from hex in upper case as in lower", () => {
        expect(answersOfPushReply(new TextEncoder().encode(applied([root(returned(Uint8Array.of(0xab, 0xcd)).toUpperCase())])), 1)).toEqual([Uint8Array.of(0xab, 0xcd)]);
    });

    it("THE ROOT IS FOUND BY ITS ACTION, not by its place: nobody's call of `transact`, whatever stands before it", () => {
        const before = trace("alice", "transact", "", returned(Uint8Array.of(9), Uint8Array.of(9)));
        expect(answersOfPushReply(applied([before, root(returned(SEVEN, NOTHING))]), 2)).toEqual([SEVEN, NOTHING]);
    });

    it("A REPLY AT THE LEVEL speculative SAYS NOTHING, whatever its trace holds: that is the trial's run, not the block's", () => {
        expect(answersOfPushReply(applied([root(returned(SEVEN))], { level: "speculative" }), 1)).toBeUndefined();
    });

    it.each(["trial_failed", "failed", "expired"])("an outcome that is not ok says nothing: %s", (outcome) => {
        expect(answersOfPushReply(applied([root(returned(SEVEN))], { outcome }), 1)).toBeUndefined();
    });

    it.each([
        ["no trace at all", JSON.stringify({ level: "block", outcome: "ok", id: ID, block: { number: 61, id: ID }, trace: null })],
        ["a trace whose action traces are not a list", applied(null)],
        ["a trace with no action traces", applied([])],
    ])("A REPLY WITH NO ACTION TRACES says nothing, and is not taken for one whose actions returned nothing: %s", (_what, reply) => {
        expect(answersOfPushReply(reply, 1)).toBeUndefined();
    });

    it("A TRACE REDUCED TO THE PUSH SERVICE'S NOTE (too large, or nested too deep: one root in that service's own name) says nothing, though the note returns nothing", () => {
        expect(answersOfPushReply(applied([trace("transact+1", "transact+1", "")]), 1)).toBeUndefined();
    });

    it("THE LIBRARY'S CUT TRACE (a trace that could not be packed: one root in nobody's name, of no service) says nothing", () => {
        expect(answersOfPushReply(applied([trace("", "", "")]), 1)).toBeUndefined();
    });

    it("MORE THAN ONE ROOT says nothing: which of them is the transaction's is not guessed", () => {
        expect(answersOfPushReply(applied([root(returned(SEVEN)), root(returned(SEVEN))]), 1)).toBeUndefined();
    });

    it.each([3, 1])("A LIST OF TWO IS NOT THE ANSWERS OF A TRANSACTION OF %i: longer or shorter than what was pushed, it says nothing", (pushed) => {
        expect(answersOfPushReply(applied([root(returned(SEVEN, NOTHING))]), pushed)).toBeUndefined();
    });

    it.each([
        ["a digit that is none", returned(SEVEN).replace("07", "zz")],
        ["half a byte more", returned(SEVEN) + "0"],
    ])("a return value that is not hex says nothing, though the rest of it reads: %s", (_what, value) => {
        expect(answersOfPushReply(applied([root(value)]), 1)).toBeUndefined();
    });

    it("a return value that is hex and is no packed list says nothing (a list's bytes with their first one spoilt)", () => {
        expect(answersOfPushReply(applied([root("ff" + returned(SEVEN, NOTHING).slice(2))]), 2)).toBeUndefined();
    });

    it("a root that does not say what it returned says nothing: that is not a root that returned nothing", () => {
        expect(answersOfPushReply(applied([{ ...root(""), rawRetval: undefined }]), 1)).toBeUndefined();
    });

    it.each(["not a reply", undefined, ""])("what is not a reply says nothing, and is no failure: %s", (body) => {
        expect(answersOfPushReply(body, 1)).toBeUndefined();
    });
});

describe("the entries the submitting plugin is handed (`ownAnswers`): those at the places the broker says that plugin added, and nothing else", () => {
    const [A, B, C, D] = [Uint8Array.of(1), Uint8Array.of(2, 2), Uint8Array.of(3, 3, 3), Uint8Array.of(4)];

    it("the opener's own adds only, with another app's action standing between them", () => {
        expect(ownAnswers([A, B, C], [0, 2], 3, 3)).toEqual([A, C]);
    });

    it("borrows the packed transaction internally and exposes only the selected action's bytes", () => {
        const all = answersOfPushReply(applied([root(returned(A, B, C))]), 3)!;
        expect(all[0].buffer).toBe(all[2].buffer);
        const [mine] = ownAnswers(all, [1], 3, 3)!;
        expect(new Uint8Array(mine.buffer)).toEqual(B);
        mine.fill(0);
        expect(all[1]).toEqual(B);
    });

    it("never turns a missing answer into an empty one", () => {
        const sparse = [A, B, C];
        delete sparse[1];
        expect(ownAnswers(sparse, [1], 3, 3)).toBeUndefined();
        expect(ownAnswers([A], [1], 2, 1)).toBeUndefined();
    });

    it("in the order the plugin added them, as the broker says it: that need not be the transaction's", () => {
        expect(ownAnswers([A, B, C], [2, 0], 3, 3)).toEqual([C, A]);
    });

    it("WHAT WAS ADDED BEFORE AND AFTER THE PLUGIN'S ACTIONS SHIFTS NOTHING: two the broker put first for fuel, one the host put last", () => {
        expect(ownAnswers([A, B, C, D, A], [2, 3], 4, 5)).toEqual([C, D]);
    });

    it("an action that answered nothing is an EMPTY entry, not a missing one", () => {
        expect(ownAnswers([A, NOTHING, C], [0, 1, 2], 3, 3)).toEqual([A, NOTHING, C]);
    });

    it("a plugin that added no action is handed an EMPTY LIST, which is not 'none'", () => {
        expect(ownAnswers([A, B], [], 2, 2)).toEqual([]);
    });

    it.each([undefined, null])("A BROKER THAT DOES NOT SAY which actions the plugin added (%s): none, though the node said every answer", (own) => {
        expect(ownAnswers([A, B], own, 2, 2)).toBeUndefined();
    });

    it.each([
        ["one fewer than was pushed", [A, B], 3],
        ["one more than was pushed", [A, B, C], 2],
    ])("A LIST THAT IS NOT AS LONG AS THE PUSHED TRANSACTION: none, never the entries that would fit (%s)", (_what, answers, pushed) => {
        expect(ownAnswers(answers, [0], 2, pushed)).toBeUndefined();
    });

    it("answers that were not said: none, and no failure", () => {
        expect(ownAnswers(undefined, [0], 2, 2)).toBeUndefined();
    });

    it("answers that are not bytes: none", () => {
        expect(ownAnswers([A, "02"], [0], 2, 2)).toBeUndefined();
    });

    it("A PLACE PAST WHAT THE BROKER HANDED OVER, where the host's own action stands: none for the whole, never the rest", () => {
        expect(ownAnswers([A, B, C], [0, 2], 2, 3)).toBeUndefined();
    });

    it.each([
        ["past the end", [0, 3]],
        ["negative", [-1]],
        ["no whole number", [0.5]],
        ["a text", ["1"]],
        ["named twice", [1, 1]],
    ])("A PLACE THAT NAMES NO ACTION, or one named twice: none for the whole (%s)", (_what, own) => {
        expect(ownAnswers([A, B, C], own, 3, 3)).toBeUndefined();
    });
});

describe("ON ANSWERS A NODE SENT (the two fixture files; the file's head says where they are from)", () => {
    it("THE WALLET'S SEND, APPLIED IN A BLOCK (level block): its three actions (tokens/transfer, key-roots/set, key-roots/publishaccount) answered 8 bytes, nothing and nothing, which is what each action's own trace says it returned", () => {
        expect(answersOfPushReply(JSON.stringify(nodeApplied), 3)?.map(hex)).toEqual(["000000002dd52e6b", "", ""]);
    });

    it("A SEND THE NODE REFUSED (trial_failed, level speculative): nothing; the one trace at its top is the trial's, the push service's call of transact (`transact+1`, exectrx), and not the root of a transaction in a block", () => {
        expect(answersOfPushReply(JSON.stringify(nodeRefused), 1)).toBeUndefined();
    });
});
