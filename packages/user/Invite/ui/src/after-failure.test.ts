// AFTER A FAILURE on the invitation's page: what a press can still do is DATA beside the failure's sentence
// (create.ts `AFTER`), the sentence and the kind are held together here, and the button and the name field follow
// the kind (`formOf`). A change of words alone never changes what the button does; words that no longer fit their
// kind are red.
import { describe, expect, it } from "vitest";

import { wayWords } from "./arrival";
import { AFTER, type After, FAILED, LIMIT_TOO_SMALL, OUT_OF_FUEL, failedReply, failureOf, formOf } from "./create";
import { outOfFuel } from "./rows";

const SAID = { otherWay: false, fromHost: false, inviter: "alice" };

describe("what a press can still do after each failure (`AFTER`)", () => {
    it("is one of three for every failure the page has a sentence for: `again`, `rename`, `stop`", () => {
        const of = (after: After) =>
            Object.keys(AFTER)
                .filter((code) => AFTER[code] === after)
                .sort();
        expect([of("again"), of("rename"), of("stop")]).toEqual([
            ["cancelled", "failed", "no-answer", "noWindow", "not-confirmed", "refused"],
            ["held-here", "name-invalid", "name-taken"],
            ["closed", "invite-fuel", "network-cannot", "ticket-expired", "ticket-unknown", "unsupported"],
        ]);
    });
    it("is said of every code that has a sentence in FAILED: none is left to another code's kind", () => {
        expect(Object.keys(FAILED).filter((code) => !Object.hasOwn(AFTER, code))).toEqual([]);
    });
    it("THE SENTENCE AND THE KIND AGREE, whichever way the person chose and whoever paid the fuel: `again` says press again or try again, `rename` says Choose another, `stop` says neither", () => {
        const WORDS: Record<After, string> = { again: "again", rename: "another", stop: "" };
        const wordsOf = (text: string) => [/press again|try again/i.test(text) ? "again" : "", /choose another/i.test(text) ? "another" : ""].filter(Boolean).join("+");
        const wrong: string[] = [];
        for (const code of Object.keys(AFTER))
            for (const otherWay of [false, true])
                for (const fromHost of [false, true]) {
                    const { text, after } = failureOf(code, { otherWay, fromHost, inviter: "alice" });
                    if (typeof text !== "string" || !/\.$/.test(text) || wordsOf(text) !== WORDS[after]) wrong.push(`${code} (${after}): ${text}`);
                }
        expect(wrong).toEqual([]);
    });
    it("the sentence is the code's own: FAILED's, the chosen way's (arrival.ts), the fuel's (rows.ts)", () => {
        expect(failureOf("closed", SAID)).toEqual({ text: FAILED.closed, after: "stop" });
        expect(failureOf("name-taken", SAID)).toEqual({ text: FAILED["name-taken"], after: "rename" });
        for (const otherWay of [false, true])
            for (const code of ["noWindow", "cancelled", "unsupported"] as const)
                expect(failureOf(code, { ...SAID, otherWay }), `${code}, ${otherWay}`).toEqual({ text: wayWords(otherWay)[code], after: code === "unsupported" ? "stop" : "again" });
        for (const fromHost of [false, true]) expect(failureOf(OUT_OF_FUEL, { ...SAID, fromHost }), String(fromHost)).toEqual({ text: outOfFuel(fromHost, "alice"), after: "stop" });
    });
    it("a word that is no code of the page's is `failed`'s sentence and kind, whatever the word (a member every object has, too)", () => {
        for (const word of ["no-such-code", "constructor", "toString", "__proto__", ""]) expect(failureOf(word, SAID), word).toEqual({ text: "The account was not created. Press again.", after: "again" });
    });
    it("THE CHAIN'S LIMIT THAT DOES NOT COVER ONE SIGNATURE is `network-cannot` to the person: a press cannot change it, and its own words stay for Details", () => {
        const told = failedReply({ why: LIMIT_TOO_SMALL, detail: LIMIT_TOO_SMALL });
        expect([failureOf(told.code, SAID), told.detail]).toEqual([{ text: FAILED["network-cannot"], after: "stop" }, "the chain's limit for proofs does not cover one signature"]);
    });
});

describe("the button and the name field after a failure (`formOf`)", () => {
    /** The field holds `alice`, checked and free, and no window is open. */
    const typed = { busy: false, checked: "alice", free: true };
    it("nothing failed: the button is for the name that was checked and is free, and for no other", () => {
        expect(formOf("alice", typed)).toEqual({ press: true, field: true, reason: false });
        expect(formOf("alice", { ...typed, free: false })).toEqual({ press: false, field: true, reason: false });
        expect(formOf("alic", typed)).toEqual({ press: false, field: true, reason: false });
    });
    it("while the vault's window is open: neither the button nor the field", () => {
        expect(formOf("alice", { ...typed, busy: true })).toEqual({ press: false, field: false, reason: false });
    });
    it("`again`: as before the failure, for the very name that failed", () => {
        expect(formOf("alice", { ...typed, after: "again", failedName: "alice" })).toEqual({ press: true, field: true, reason: false });
    });
    it("`rename`: the field is open; the name that failed is not pressed again though its earlier check said free, and its sentence is its reason", () => {
        expect(formOf("alice", { ...typed, after: "rename", failedName: "alice" })).toEqual({ press: false, field: true, reason: true });
    });
    it("`rename`: another name is pressed once it is checked anew and free, not before", () => {
        const renamed = { ...typed, after: "rename" as const, failedName: "alice" };
        expect(formOf("alicia", renamed)).toEqual({ press: false, field: true, reason: false });
        expect(formOf("alicia", { ...renamed, checked: "alicia" })).toEqual({ press: true, field: true, reason: false });
    });
    it("`stop`: neither the button nor the field, whatever name is there and whatever a check says, with the sentence as the reason", () => {
        const stopped = { ...typed, after: "stop" as const, failedName: "alice" };
        expect(formOf("alice", stopped)).toEqual({ press: false, field: false, reason: true });
        expect(formOf("alicia", { ...stopped, checked: "alicia" })).toEqual({ press: false, field: false, reason: true });
    });
});
