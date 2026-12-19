// WHAT THE SUPERVISOR'S FRAME SAYS OF BACKGROUND TRANSACTIONS, HELD TO ITS SHAPE (background-wire.ts; Supervisor
// BACKGROUND-SEND.md, "For Home"). What is in the shape is read as it came; what is not is not read, and an app's text
// that is not plain words is never cut to fit.
import { describe, expect, it } from "vitest";

import { REASON_MAX, ROWS_MAX, WORDS_MAX, actedOf, askedOf, overOf, plainWords, rowsOf, saidOf, whyOf } from "./background-wire";

describe("an app's text is plain words or it is nothing", () => {
    it("the limits are the contract's: a reason of 160 characters, words of 120", () => {
        expect([REASON_MAX, WORDS_MAX]).toEqual([160, 120]);
    });
    it("plain words are taken as they came: not trimmed, not cut, markup left as the text it is", () => {
        expect(plainWords(" Cancel <b>your</b> orders ", 160)).toBe(" Cancel <b>your</b> orders ");
    });
    it("as long as the most is taken; one more is not, and is not cut to fit; characters outside the first plane count as one each", () => {
        expect(plainWords("x".repeat(120), 120)).toHaveLength(120);
        expect(plainWords("x".repeat(121), 120)).toBeUndefined();
        expect(plainWords("\u{1F600}".repeat(120), 120)).toBe("\u{1F600}".repeat(120));
    });
    it.each([
        ["nothing", ""],
        ["only spaces", "   "],
        ["not text", 7],
        ["not text", null],
        ["not text", ["Cancel"]],
    ])("%s: nothing", (_name, text) => {
        expect(plainWords(text, 160)).toBeUndefined();
    });
    it.each([
        ["a line break", "\n"],
        ["a carriage return", "\r"],
        ["a tab", "\t"],
        ["the first control character", "\u0000"],
        ["the last of the first run", "\u001f"],
        ["delete", "\u007f"],
        ["the last of the second run", "\u009f"],
        ["the left-to-right mark", "‎"],
        ["the right-to-left mark", "‏"],
        ["the line separator", " "],
        ["the paragraph separator", " "],
        ["the override that turns text around", "‮"],
        ["the first isolate", "⁦"],
        ["the last isolate", "⁩"],
    ])("with %s in it: nothing", (_name, character) => {
        expect(plainWords(`Cancel${character}orders`, 160)).toBeUndefined();
    });
    it.each([
        ["a space", " "],
        ["the character before delete", "~"],
        ["the one after the second run", " "],
        ["the one before the marks", "‍"],
        ["the one after the marks", "‐"],
        ["the one before the separators", "‧"],
        ["the one after the overrides", " "],
        ["the one before the isolates", "⁥"],
        ["the one after the isolates", "⁪"],
        ["a letter of another script", "é"],
    ])("with %s in it: plain", (_name, character) => {
        expect(plainWords(`Cancel${character}orders`, 160)).toBe(`Cancel${character}orders`);
    });
});

describe("the question an app's page asks, and its end", () => {
    const ASK = { kind: "dock-background-ask", session: 4, ask: 2, app: "exchange", reason: "Cancel your orders when they expire" };
    it("in its shape: read as it came, and nothing else of the message with it", () => {
        expect(askedOf({ ...ASK, title: "Sign in again", html: "<b>x</b>" })).toEqual(ASK);
    });
    it("the first host and the first question (both 0) are numbers as any", () => {
        expect(askedOf({ ...ASK, session: 0, ask: 0 })).toEqual({ ...ASK, session: 0, ask: 0 });
    });
    it.each([
        ["another kind", { kind: "dock-background-over" }],
        ["a host's number that is a fraction", { session: 1.5 }],
        ["a host's number below zero", { session: -1 }],
        ["a host's number as text", { session: "4" }],
        ["a question's number that is none", { ask: Number.NaN }],
        ["a question's number below zero", { ask: -2 }],
        ["an app with a capital", { app: "Exchange" }],
        ["an app that starts with a digit", { app: "1exchange" }],
        ["AN APP OF 25 CHARACTERS, one more than the chain takes", { app: "a".repeat(25) }],
        ["an app that ends in a hyphen", { app: "exchange-" }],
        ["an app with two hyphens together", { app: "ex--change" }],
        ["an app with a dot", { app: "ex.change" }],
        ["an app that is not text", { app: 7 }],
        ["a reason of 161 characters", { reason: "r".repeat(161) }],
        ["a reason with a line break", { reason: "Cancel\norders" }],
        ["an empty reason", { reason: "" }],
        ["no reason", { reason: undefined }],
    ])("not read: %s", (_name, wrong) => {
        expect(askedOf({ ...ASK, ...wrong })).toBeUndefined();
    });
    it.each([null, undefined])("not read: what is no message (%s)", (payload) => {
        expect(askedOf(payload)).toBeUndefined();
        expect(overOf(payload)).toBeUndefined();
        expect(actedOf(payload)).toBeUndefined();
    });
    // (BY THE TREE'S RULE FOR AN APP'S NAME, the longest the chain takes: not by a shorter one of Home's own.)
    it.each([
        ["of 24 characters, the longest the chain takes", "a".repeat(24)],
        ["of 24 with digits and hyphens between them", `${"a2345-".repeat(3)}b23456`],
    ])("an app %s is an app", (_name, app) => {
        expect(askedOf({ ...ASK, app })?.app).toBe(app);
    });
    it("its end: which question, and nothing else", () => {
        expect(overOf({ kind: "dock-background-over", session: 4, ask: 2, app: "exchange" })).toEqual({ kind: "dock-background-over", session: 4, ask: 2 });
    });
    it.each([
        ["another kind", { kind: "dock-background-ask" }],
        ["no host's number", { session: undefined }],
        ["a question's number that is a fraction", { ask: 0.5 }],
    ])("its end is not read: %s", (_name, wrong) => {
        expect(overOf({ kind: "dock-background-over", session: 4, ask: 2, ...wrong })).toBeUndefined();
    });
});

describe("the notice of a transaction an app submitted", () => {
    const ACTED = { kind: "dock-background-acted", session: 4, app: "exchange", at: 1_800_000_000_000, fuel: "40000", applied: true, words: "cancel order 7 at its time" };
    it("in its shape: read as it came, and nothing else of the message with it", () => {
        expect(actedOf({ ...ACTED, title: "x" })).toEqual(ACTED);
    });
    it("refused by the network is read as that", () => {
        expect(actedOf({ ...ACTED, applied: false })?.applied).toBe(false);
    });
    it.each([
        ["none stated (the supervisor's word today)", "", ""],
        ["digits", "0", "0"],
        ["40 digits", "9".repeat(40), "9".repeat(40)],
        ["41 digits", "9".repeat(41), ""],
        ["a number, not its digits", 40000, ""],
        ["an amount with a point", "4.5", ""],
        ["an amount below zero", "-4", ""],
        ["words", "a lot", ""],
        ["digits and a line after them", "40\n", ""],
        ["nothing at all", undefined, ""],
    ])("its fuel is digits or it is not known: %s", (_name, fuel, read) => {
        expect(actedOf({ ...ACTED, fuel })?.fuel).toBe(read);
    });
    it.each([
        ["of 120 characters", "w".repeat(120), "w".repeat(120)],
        ["of 121 characters", "w".repeat(121), ""],
        ["with a line break", "cancel\nAllow", ""],
        ["that turn the text around", "cancel ‮7 redro", ""],
        ["that are empty", "", ""],
        ["that are not text", 7, ""],
        ["with markup, which is text", "<img src=x onerror=alert(1)>", "<img src=x onerror=alert(1)>"],
    ])("the person is told of it whatever the app's words are, and words %s are shown whole or not at all", (_name, words, read) => {
        const acted = actedOf({ ...ACTED, words });
        expect([acted?.app, acted?.words]).toEqual(["exchange", read]);
    });
    it.each([
        ["another kind", { kind: "dock-background-ask" }],
        ["no host's number", { session: undefined }],
        ["a host's number below zero", { session: -1 }],
        ["an app that is no account's name", { app: "ex change" }],
        ["an app that is not text", { app: undefined }],
        ["a moment as text", { at: "1800000000000" }],
        ["a moment that is no number", { at: Number.POSITIVE_INFINITY }],
        ["applied as a word", { applied: "true" }],
        ["no word on whether it was applied", { applied: undefined }],
    ])("not read: %s", (_name, wrong) => {
        expect(actedOf({ ...ACTED, ...wrong })).toBeUndefined();
    });
});

describe("the list of the apps that asked", () => {
    const ROW = { app: "exchange", on: true, reason: "Cancel your orders when they expire", at: 9 };
    it("each row as it came, in the list's own order, and nothing else of a row with it", () => {
        expect(rowsOf([{ ...ROW, app: "mail", on: false, key: "x" }, ROW, { ...ROW, app: "chat" }])).toEqual([{ ...ROW, app: "mail", on: false }, ROW, { ...ROW, app: "chat" }]);
    });
    it("nobody asked: the empty list, which is a list", () => {
        expect(rowsOf([])).toEqual([]);
    });
    it.each([
        ["not plain words", "Cancel\u0007 orders"],
        ["longer than 160 characters", "r".repeat(161)],
        ["missing", undefined],
    ])("a reason that is %s: the row is listed, with no words of the app's", (_name, reason) => {
        expect(rowsOf([{ ...ROW, reason }])).toEqual([{ ...ROW, reason: "" }]);
    });
    it.each([
        ["text", "9"],
        ["no number", Number.NaN],
        ["missing", undefined],
    ])("a moment that is %s: the row is listed with none (0)", (_name, at) => {
        expect(rowsOf([{ ...ROW, at }])).toEqual([{ ...ROW, at: 0 }]);
    });
    it.each([
        ["what is no list", { 0: ROW, length: 1 }],
        ["nothing", undefined],
        ["a row that is nothing", [ROW, null]],
        ["a row whose app is no account's name", [{ ...ROW, app: "Ex" }]],
        ["a row whose switch is a word", [{ ...ROW, on: "on" }]],
        ["a row with no switch", [{ app: "exchange", reason: "x", at: 1 }]],
        ["an app listed twice, even with the same switch", [ROW, { ...ROW }]],
    ])("%s: no list at all, never the rows that could be read", (_name, apps) => {
        expect(rowsOf(apps)).toBeUndefined();
    });
    it("as many apps as any account has are read; more than that is no list", () => {
        const many = (n: number) => Array.from({ length: n }, (_, i) => ({ ...ROW, app: `a${i}` }));
        expect(rowsOf(many(ROWS_MAX))).toHaveLength(ROWS_MAX);
        expect(rowsOf(many(ROWS_MAX + 1))).toBeUndefined();
    });
});

describe("the frame's word on an answer or a switch", () => {
    it.each(["not-the-dock", "not-signed-in", "not-an-answer", "too-soon", "not-a-page", "not-an-app", "not-asked", "unavailable"] as const)("the supervisor's word %s is known as itself", (why) => {
        expect(whyOf(why)).toBe(why);
        expect(saidOf({ id: 3, ok: false, why })).toEqual({ ok: false, why });
    });
    it.each([
        ["a word Home does not know", "quota-exceeded"],
        ["Home's own word for no answer, which the frame never says", "no-answer"],
        ["a member of every object", "toString"],
        ["no word", undefined],
        ["not a word", 7],
    ])("%s: refused, and nothing of it is shown", (_name, why) => {
        expect(whyOf(why)).toBe("refused");
        expect(saidOf({ ok: false, why })).toEqual({ ok: false, why: "refused" });
    });
    it("done is done, and nothing else of the word with it", () => {
        expect(saidOf({ id: 3, ok: true, why: "too-soon", apps: [] })).toEqual({ ok: true });
    });
    it.each([
        ["neither a yes nor a no", {}],
        ["a yes as a word", { ok: "true" }],
        ["a yes as a number", { ok: 1 }],
        ["nothing", null],
        ["nothing", undefined],
    ])("%s: no answer, never a yes", (_name, payload) => {
        expect(saidOf(payload)).toEqual({ ok: false, why: "no-answer" });
    });
});
