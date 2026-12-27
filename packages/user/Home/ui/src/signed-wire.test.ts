// WHAT THE SUPERVISOR'S FRAME SAYS OF THE RECORD OF WHAT THIS BROWSER SENT, HELD TO ITS SHAPE (signed-wire.ts;
// Supervisor SIGNED-LOG.md, "For Home"). What is in the shape is read as it came; what is not is not read.
import { describe, expect, it } from "vitest";

import { MISSED_MAX, TOLD_MAX, elsewhereOf, isSentId, linesOf, missedOf, signedAskedOf, signedOverOf, signedSaidOf, signedWhyOf } from "./signed-wire";

const SESSION = 1_800_000_000_000;

describe("the question whether an app may read the record", () => {
    const ASK = { kind: "dock-signed-ask", session: SESSION, ask: 3, app: "activity" };
    it("read as it came: the frame's number (the moment it started), the question's number and the app", () => {
        expect(signedAskedOf(ASK)).toEqual(ASK);
    });
    it("NOTHING ELSE OF THE MESSAGE IS READ: words an app might have got into it are not in what is handed on", () => {
        expect(signedAskedOf({ ...ASK, reason: "Allow this, it is safe", words: "<b>Allow</b>", name: "Activity" })).toEqual(ASK);
    });
    it.each([
        ["another kind", { kind: "dock-background-ask" }],
        ["no number of the frame", { session: undefined }],
        ["a frame's number that is text", { session: "1800000000000" }],
        ["a question's number that is no whole number", { ask: 1.5 }],
        ["a question's number under zero", { ask: -1 }],
        ["an app that is no account's name", { app: "Activity" }],
        ["an app that is a path", { app: "../activity" }],
        ["AN APP'S NAME OF TWENTY-FIVE CHARACTERS, one more than the chain takes", { app: "a".repeat(25) }],
        ["an app's name that begins with a digit, as an account's may", { app: "1activity" }],
        ["an app's name that ends in a hyphen", { app: "activity-" }],
        ["no app", { app: undefined }],
    ])("not read: %s", (_name, wrong) => {
        expect(signedAskedOf({ ...ASK, ...wrong })).toBeUndefined();
    });
    it.each([null, undefined])("nothing (%s) is no message: not read, and nothing is thrown", (payload) => {
        expect(signedAskedOf(payload)).toBeUndefined();
    });
    // (BY THE TREE'S RULE FOR AN APP'S NAME, the longest the chain takes: not by a shorter one of Home's own.)
    it.each([
        ["of twenty-four characters, the longest the chain takes", "a".repeat(24)],
        ["of twenty-four with digits and hyphens between them", `${"a2345-".repeat(3)}b23456`],
    ])("an app's name %s is one", (_name, app) => {
        expect(signedAskedOf({ ...ASK, app })?.app).toBe(app);
    });
});

describe("the question is over", () => {
    const OVER = { kind: "dock-signed-over", session: SESSION, ask: 3 };
    it("read as it came, and nothing else of the message with it", () => {
        expect(signedOverOf({ ...OVER, app: "activity" })).toEqual(OVER);
    });
    it.each([
        ["another kind", { kind: "dock-signed-ask" }],
        ["no number of the frame", { session: null }],
        ["no number of the question", { ask: "3" }],
    ])("not read: %s", (_name, wrong) => {
        expect(signedOverOf({ ...OVER, ...wrong })).toBeUndefined();
    });
});

describe("a transaction applied as the account that this browser did not send", () => {
    const ID = "0123456789abcdef".repeat(4);
    const SEEN = { kind: "dock-signed-elsewhere", session: 7, account: "alice1", id: ID, block: 379, at: 1_800_000_000_500, name: ID.slice(0, 24) };
    it("read as it came: the host's number, the account, the transaction's id, the block, and its row's place in the record: when it was heard of and the row's name", () => {
        expect(elsewhereOf(SEEN)).toEqual(SEEN);
    });
    it.each([
        ["of eight hex digits, the fewest", "01234567"],
        ["of sixty-four, the most", ID],
    ])("a row's name %s is one", (_name, name) => {
        expect(elsewhereOf({ ...SEEN, name })?.name).toBe(name);
    });
    it("nothing else of the message is read", () => {
        expect(elsewhereOf({ ...SEEN, app: "tokens", words: "sent by you" })).toEqual(SEEN);
    });
    it("AN ID IS ONE ID HOWEVER IT WAS WRITTEN: capitals are said in small letters", () => {
        expect(elsewhereOf({ ...SEEN, id: ID.toUpperCase() })?.id).toBe(ID);
    });
    // THE ACCOUNT IS READ BY THE ACCOUNT'S RULE, NOT AN APP'S: a person's name is up to 24 characters and may begin
    // with a digit, as no app's does, and the frame says it whole.
    it.each([
        ["of twenty-four characters, the longest the chain takes", "a".repeat(24)],
        ["of twenty-four with digits and hyphens between them", `${"a2345-".repeat(3)}b23456`],
        ["that begins with a digit, as no app's does", "1alice"],
    ])("an account's name %s is read", (_name, account) => {
        expect(elsewhereOf({ ...SEEN, account })).toEqual({ ...SEEN, account });
    });
    it.each([
        ["another kind", { kind: "dock-background-acted" }],
        ["no number of the host", { session: undefined }],
        ["an account that is no account's name", { account: "Alice" }],
        ["no account", { account: undefined }],
        ["AN ACCOUNT'S NAME OF TWENTY-FIVE CHARACTERS, one more than the chain takes", { account: "a".repeat(25) }],
        ["an account with no name", { account: "" }],
        ["an account's name that ends in a hyphen", { account: "alice-" }],
        ["an account's name with two hyphens together", { account: "al--ice" }],
        ["an id of 63 digits", { id: ID.slice(1) }],
        ["an id of 65 digits", { id: `${ID}0` }],
        ["an id with a letter that is no hex digit", { id: `g${ID.slice(1)}` }],
        ["a block that is text", { block: "379" }],
        ["a block under zero", { block: -1 }],
        ["a moment that is text", { at: "now" }],
        ["a moment that is no number", { at: Number.NaN }],
        ["a moment that is no whole number of ms", { at: 1_800_000_000_500.5 }],
        ["a moment under zero", { at: -1 }],
        ["NO NAME OF ITS ROW (a notice of before the place was said)", { name: undefined }],
        ["a row's name that is no text", { name: 12345678 }],
        ["a row's name of seven digits", { name: "0123456" }],
        ["a row's name of sixty-five digits", { name: `${ID}0` }],
        ["a row's name in capitals", { name: "0123456789ABCDEF" }],
        ["a row's name that is a path", { name: "../../0123456789abcdef" }],
        ["a row's name with a letter that is no hex digit", { name: "0123456789abcdeg" }],
    ])("not read: %s", (_name, wrong) => {
        expect(elsewhereOf({ ...SEEN, ...wrong })).toBeUndefined();
    });
});

describe("what the person was not told of (the answer to `signed-missed`)", () => {
    const ID = (n: number) => n.toString(16).padStart(64, "0");
    const ROW = (n: number) => ({ id: ID(n), block: 300 + n, at: 1_800_000_000_000 + n, name: ID(n).slice(0, 24) });
    const rows = (count: number) => Array.from({ length: count }, (_, i) => ROW(count - i));
    it("read as it came: the rows in the frame's own order, each with its id, its block and its place, and whether there are others", () => {
        expect([missedOf({ id: 4, ok: true, missed: [ROW(3), ROW(1), ROW(2)], more: false }), missedOf({ ok: true, missed: [ROW(9)], more: true })]).toEqual([
            { ok: true, missed: [ROW(3), ROW(1), ROW(2)], more: false },
            { ok: true, missed: [ROW(9)], more: true },
        ]);
    });
    it("nothing was missed: no row, which is an answer", () => {
        expect(missedOf({ ok: true, missed: [], more: false })).toEqual({ ok: true, missed: [], more: false });
    });
    it("nothing else of a row is read, and an id written in capitals is said in small letters", () => {
        expect(missedOf({ ok: true, missed: [{ ...ROW(171), id: ID(171).toUpperCase(), app: "tokens", words: "sent by you", account: "bob22" }], more: false })).toEqual({ ok: true, missed: [ROW(171)], more: false });
    });
    it("the most the frame lists is read, and one more row is no answer", () => {
        const most = missedOf({ ok: true, missed: rows(50), more: true });
        expect([MISSED_MAX, most.ok && most.missed.length, missedOf({ ok: true, missed: rows(51), more: true })]).toEqual([50, 50, { ok: false, why: "no-answer" }]);
    });
    it.each([
        ["a row with no name of its own", { ...ROW(2), name: undefined }],
        ["a row whose name is no hex", { ...ROW(2), name: "not-a-name" }],
        ["a row whose id is no id", { ...ROW(2), id: "22" }],
        ["a row whose block is text", { ...ROW(2), block: "302" }],
        ["a row whose moment is no whole number", { ...ROW(2), at: 0.5 }],
        ["a row that is nothing", null],
    ])("%s: NO ANSWER AT ALL, never the rows that could be read", (_name, wrong) => {
        expect(missedOf({ ok: true, missed: [ROW(3), wrong, ROW(1)], more: false })).toEqual({ ok: false, why: "no-answer" });
    });
    it.each([
        ["no word on whether there are others", { ok: true, missed: [ROW(1)] }],
        ["that word as text", { ok: true, missed: [ROW(1)], more: "false" }],
        ["that word as a number", { ok: true, missed: [ROW(1)], more: 0 }],
        ["what is no list of rows", { ok: true, missed: { 0: ROW(1), length: 1 }, more: false }],
        ["no rows", { ok: true, more: false }],
        ["a yes as a word", { ok: "true", missed: [], more: false }],
        ["neither a yes nor a no", { missed: [], more: false }],
        ["nothing", null],
        ["nothing", undefined],
    ])("%s: no answer, and nothing is thrown", (_name, payload) => {
        expect(missedOf(payload)).toEqual({ ok: false, why: "no-answer" });
    });
    it("refused: the frame's word where Home knows it, `refused` where it does not; never the rows that came with it", () => {
        expect([missedOf({ id: 4, ok: false, why: "not-the-dock", missed: [ROW(1)], more: false }), missedOf({ ok: false, why: "not-signed-in" }), missedOf({ ok: false, why: "quota-exceeded" }), missedOf({ ok: false })]).toEqual([
            { ok: false, why: "not-the-dock" },
            { ok: false, why: "not-signed-in" },
            { ok: false, why: "refused" },
            { ok: false, why: "refused" },
        ]);
    });
});

describe("an id as Home says one to the frame (`signed-told`)", () => {
    const ID = "0123456789abcdef".repeat(4);
    it("64 hex digits in small letters, and nothing else; 64 of them a call at the most", () => {
        expect([isSentId(ID), TOLD_MAX]).toEqual([true, 64]);
    });
    it.each([
        ["in capitals", ID.toUpperCase()],
        ["of 63 digits", ID.slice(1)],
        ["of 65 digits", `${ID}0`],
        ["with a letter that is no hex digit", `g${ID.slice(1)}`],
        ["with a line break after it", `${ID}\n`],
        ["that is a number", 7],
        ["that is nothing", undefined],
    ])("no id: one %s", (_name, id) => {
        expect(isSentId(id)).toBe(false);
    });
});

describe("the list of the apps that have a line", () => {
    const LINE = { app: "activity", allowed: true, at: 9 };
    it("each line as it came, in the list's own order, and nothing else of a line with it", () => {
        expect(linesOf([{ ...LINE, app: "mail", allowed: false, reason: "x" }, LINE, { ...LINE, app: "chat" }])).toEqual([{ ...LINE, app: "mail", allowed: false }, LINE, { ...LINE, app: "chat" }]);
    });
    it("nobody asked: the empty list, which is a list", () => {
        expect(linesOf([])).toEqual([]);
    });
    it.each([
        ["text", "9"],
        ["no number", Number.NaN],
        ["missing", undefined],
    ])("a moment that is %s: the line is listed with none (0)", (_name, at) => {
        expect(linesOf([{ ...LINE, at }])).toEqual([{ ...LINE, at: 0 }]);
    });
    it.each([
        ["what is no list", { 0: LINE, length: 1 }],
        ["nothing", undefined],
        ["a line that is nothing", [LINE, null]],
        ["a line whose app is no account's name", [{ ...LINE, app: "Ac" }]],
        ["a line whose leave is a word", [{ ...LINE, allowed: "yes" }]],
        ["a line that does not say whether leave was given", [{ app: "activity", at: 1 }]],
        ["an app listed twice, even with the same leave", [LINE, { ...LINE }]],
    ])("%s: no list at all, never the lines that could be read", (_name, apps) => {
        expect(linesOf(apps)).toBeUndefined();
    });
    it("256 apps, more than any account has, are read; one more is no list", () => {
        const many = (n: number) => Array.from({ length: n }, (_, i) => ({ ...LINE, app: `a${i}` }));
        expect(linesOf(many(256))).toHaveLength(256);
        expect(linesOf(many(257))).toBeUndefined();
    });
});

describe("the frame's word on a line", () => {
    it.each(["not-the-dock", "not-signed-in", "not-this-app", "not-a-line", "too-soon", "not-asked", "unavailable"] as const)("the supervisor's word %s is known as itself", (why) => {
        expect(signedWhyOf(why)).toBe(why);
        expect(signedSaidOf({ id: 3, ok: false, why })).toEqual({ ok: false, why });
    });
    it.each([
        ["a word Home does not know", "quota-exceeded"],
        ["Home's own word for no answer, which the frame never says", "no-answer"],
        ["Home's own word for a question that is up no longer, which the frame never says", "not-a-page"],
        ["a member of every object", "toString"],
        ["no word", undefined],
        ["not a word", 7],
    ])("%s: refused, and nothing of it is shown", (_name, why) => {
        expect(signedWhyOf(why)).toBe("refused");
        expect(signedSaidOf({ ok: false, why })).toEqual({ ok: false, why: "refused" });
    });
    it("done is done, and nothing else of the word with it", () => {
        expect(signedSaidOf({ id: 3, ok: true, why: "too-soon", apps: [] })).toEqual({ ok: true });
    });
    it.each([
        ["neither a yes nor a no", {}],
        ["a yes as a word", { ok: "true" }],
        ["a yes as a number", { ok: 1 }],
        ["nothing", null],
        ["nothing", undefined],
    ])("%s: no answer, never a yes", (_name, payload) => {
        expect(signedSaidOf(payload)).toEqual({ ok: false, why: "no-answer" });
    });
});
