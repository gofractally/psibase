import { describe, expect, it } from "vitest";

import { KINDS, suggestionOf, wordsFor } from "./suggestion";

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
            more: "",
            answer: "add",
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
    it("offers nothing to nobody, to another account, and for no request", () => {
        for (const words of [wordsFor(asking("carol\nMom\n/"), "", "alice", false), wordsFor(asking("carol\nMom\n/"), "bob", "alice", false), wordsFor(null, "alice", "alice", false)])
            expect([words.answer, words.naming, words.add, words.skip]).toEqual(["none", false, "", ""]);
        expect(wordsFor(asking("carol\n\n"), "bob", "alice", false).about).toBe("This question is for @alice. You are signed in as @bob.");
    });
    it("asks whether an app may look up names, says what it learns and for how long, with Allow and Not now", () => {
        const words = wordsFor({ what: "resolve", text: " buddy ", app: "chat" }, "alice", "alice", false);
        expect(words.title).toBe("Let the chat app look up names in your contacts?");
        expect(words.about).toBe("It asks who “buddy” is. Allowed, it is told which account a name stands for: a nickname you gave a contact, or an account's own name. It never gets your list.");
        expect(words.more).toContain("It may ask about any name");
        expect(words.more).toContain("until you take it back in Contacts");
        expect(words.more).toContain("Not now keeps nothing");
        expect([words.answer, words.naming, words.add, words.skip]).toEqual(["resolve", false, "Allow", "Not now"]);
        expect(wordsFor({ what: "resolve", text: "", app: "chat" }, "alice", null, false).about.startsWith("Allowed, it is told")).toBe(true);
    });
    it("has the user choose one contact for an app, or nobody", () => {
        const words = wordsFor({ what: "pick", text: "", app: "shop" }, "alice", "alice", false);
        expect(words.title).toBe("Choose a contact for the shop app");
        expect(words.about).toContain("the account of the one you press");
        expect([words.answer, words.add, words.skip]).toEqual(["pick", "", "Nobody"]);
    });
    // NO REQUEST EVER REACHES A PAGE WITH NOTHING TO PRESS (2026-12-12: Chat's first `resolve` showed "answered in
    // Contacts itself. Open Contacts to answer." and no button; nothing in Contacts answered it either).
    it("gives every kind of waiting request, shown to the account it is for, at least one button and an answer", () => {
        const texts: Record<(typeof KINDS)[number], string[]> = { add: ["carol\nMom\n/", "carol", "Not A Name\nx", ""], resolve: ["buddy", ""], pick: [""] };
        for (const what of KINDS)
            for (const text of texts[what])
                for (const forUser of ["alice", null])
                    for (const known of [false, true]) {
                        const words = wordsFor({ what, text, app: "chat" }, "alice", forUser, known);
                        expect([words.add, words.skip].filter(Boolean).length, `${what} "${text}"`).toBeGreaterThan(0);
                        expect(words.answer, `${what} "${text}"`).toBe(what);
                        expect(words.title && words.about, `${what} "${text}"`).toBeTruthy();
                    }
    });
});
