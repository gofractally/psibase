// WHAT THE SUPERVISOR'S FRAME SAYS OF THE RECORD OF WHAT THIS BROWSER SENT, HELD TO ITS SHAPE (signed-wire.ts;
// Supervisor SIGNED-LOG.md, "For Home"). What is in the shape is read as it came; what is not is not read.
import { describe, expect, it } from "vitest";

import { elsewhereOf, linesOf, signedAskedOf, signedOverOf, signedSaidOf, signedWhyOf } from "./signed-wire";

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
        ["an app's name of nineteen characters", { app: "a".repeat(19) }],
        ["no app", { app: undefined }],
    ])("not read: %s", (_name, wrong) => {
        expect(signedAskedOf({ ...ASK, ...wrong })).toBeUndefined();
    });
    it.each([null, undefined])("nothing (%s) is no message: not read, and nothing is thrown", (payload) => {
        expect(signedAskedOf(payload)).toBeUndefined();
    });
    it("an account's name of eighteen characters, with a digit and a hyphen, is one", () => {
        expect(signedAskedOf({ ...ASK, app: "tool-library-12345" })?.app).toBe("tool-library-12345");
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
    const SEEN = { kind: "dock-signed-elsewhere", session: 7, account: "alice1", id: ID, block: 379, at: 1_800_000_000_500 };
    it("read as it came: the host's number, the account, the transaction's id, the block and when it was heard of", () => {
        expect(elsewhereOf(SEEN)).toEqual(SEEN);
    });
    it("nothing else of the message is read", () => {
        expect(elsewhereOf({ ...SEEN, app: "tokens", words: "sent by you" })).toEqual(SEEN);
    });
    it("AN ID IS ONE ID HOWEVER IT WAS WRITTEN: capitals are said in small letters", () => {
        expect(elsewhereOf({ ...SEEN, id: ID.toUpperCase() })?.id).toBe(ID);
    });
    it.each([
        ["another kind", { kind: "dock-background-acted" }],
        ["no number of the host", { session: undefined }],
        ["an account that is no account's name", { account: "Alice" }],
        ["no account", { account: undefined }],
        ["an id of 63 digits", { id: ID.slice(1) }],
        ["an id of 65 digits", { id: `${ID}0` }],
        ["an id with a letter that is no hex digit", { id: `g${ID.slice(1)}` }],
        ["a block that is text", { block: "379" }],
        ["a block under zero", { block: -1 }],
        ["a moment that is text", { at: "now" }],
        ["a moment that is no number", { at: Number.NaN }],
    ])("not read: %s", (_name, wrong) => {
        expect(elsewhereOf({ ...SEEN, ...wrong })).toBeUndefined();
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
