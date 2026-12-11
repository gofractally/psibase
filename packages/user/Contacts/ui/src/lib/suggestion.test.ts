import { describe, expect, it } from "vitest";

import { suggestionOf, wordsFor } from "./suggestion";

const asking = (text: string, what = "add") => ({ what, text, app: "invite" });

describe("a suggestion", () => {
    it("is the account and the nickname the app offered", () => {
        expect(suggestionOf(asking("carol\nMom\n/"))).toEqual({ account: "carol", nickname: "Mom" });
        expect(suggestionOf(asking("carol\n\n"))).toEqual({ account: "carol", nickname: "" });
        expect(suggestionOf(asking("carol"))).toEqual({ account: "carol", nickname: "" });
    });
    it("is nothing for another kind of request, or for what is not an account's name", () => {
        expect(suggestionOf(asking("buddy", "resolve"))).toBeUndefined();
        expect(suggestionOf(asking("", "pick"))).toBeUndefined();
        expect(suggestionOf(asking("Not A Name\nx"))).toBeUndefined();
        expect(suggestionOf(null)).toBeUndefined();
    });
});

describe("what the approval page says", () => {
    it("asks whether to add, with the nickname to change, and says what the app learns", () => {
        const words = wordsFor(asking("carol\nMom\n/"), "alice", "alice", false);
        expect(words).toEqual({
            title: "Add @carol as a contact?",
            about: "The invite app suggests them. Your contacts stay on this device; it is told only whether you added them.",
            naming: true,
            add: "Add contact",
            skip: "Not now",
        });
    });
    it("says so where the account is a contact already, and changes nothing", () => {
        const words = wordsFor(asking("carol\nMom\n/"), "alice", "alice", true);
        expect(words.title).toBe("@carol is one of your contacts");
        expect(words.naming).toBe(false);
        expect([words.add, words.skip]).toEqual(["OK", "Not now"]);
    });
    it("offers nothing to nobody, to another account, for no request, and for a request it does not answer", () => {
        for (const words of [
            wordsFor(asking("carol\nMom\n/"), "", "alice", false),
            wordsFor(asking("carol\nMom\n/"), "bob", "alice", false),
            wordsFor(null, "alice", "alice", false),
            wordsFor(asking("buddy", "resolve"), "alice", "alice", false),
        ])
            expect([words.naming, words.add, words.skip]).toEqual([false, "", ""]);
        expect(wordsFor(asking("carol\n\n"), "bob", "alice", false).about).toBe("This question is for @alice. You are signed in as @bob.");
        expect(wordsFor(asking("buddy", "resolve"), "alice", null, false).about).toContain("answered in Contacts itself");
    });
});
