// What the page keeps across a visit to the wallet, and what an address may start: nothing.
import { describe, expect, it } from "vitest";

import { type Draft, KEPT_FOR_MS, MAX_TOKEN_LABEL_LENGTH, backToTake, handedOver, keepDraft, keepTake, linkDoes, takeDraft, takeKeptTake } from "./ask";

const store = () => {
    const held = new Map<string, string>();
    return { held, getItem: (key: string) => held.get(key) ?? null, setItem: (key: string, value: string) => void held.set(key, value), removeItem: (key: string) => void held.delete(key) };
};
const T0 = 1_800_000_000_000;
const DRAFT: Draft = { token: "cfe", id: 7, amount: "10", chain: "bb", provider: "chain-b.example", receiver: "bob", days: "3", from: { trustee: "", kind: 0, tag: 0 }, label: "cfe" };

describe("a take the wallet asked about", () => {
    // THE FAULT: the token of a take was read from the address (`/?back=take-<token>`), so an address alone named a take.
    it("the return address says only that it is one: it names no token", () => {
        expect(backToTake({ pathname: "/", search: "?back=take-7" })).toBe(true);
        expect(backToTake({ pathname: "/send", search: "?back=take-7&status=approved" })).toBe(true);
        expect(backToTake({ pathname: "/", search: "?back=send" })).toBe(false);
        expect(backToTake({ pathname: "/", search: "?back=take-x" })).toBe(false);
        expect(backToTake({ pathname: "/receive", search: "?back=take-7" })).toBe(false);
    });
    it("is kept for the account when the person pressed, and read ONCE", () => {
        const kept = store();
        keepTake("alice", 12, T0, kept);
        expect(takeKeptTake("bob", T0 + 1000, kept)).toBeNull();
        expect(takeKeptTake("alice", T0 + 1000, kept)).toBe(12);
        // THE FAULT: a kept take that could be started a second time (a second visit of the return address).
        expect(takeKeptTake("alice", T0 + 2000, kept)).toBeNull();
        expect(kept.held.size).toBe(0);
    });
    it("is refused, and removed, when it is older than ten minutes", () => {
        const kept = store();
        keepTake("alice", 12, T0, kept);
        // THE FAULT: a take kept long ago started by an address opened much later.
        expect(takeKeptTake("alice", T0 + KEPT_FOR_MS + 1, kept)).toBeNull();
        expect(kept.held.size).toBe(0);
        keepTake("alice", 12, T0, kept);
        expect(takeKeptTake("alice", T0 + KEPT_FOR_MS, kept)).toBe(12);
    });
    it("is nothing where what is kept is not a take's record", () => {
        const kept = store();
        for (const text of ["12", "{}", '{"token":"12","at":1}', `{"token":-1,"at":${T0}}`, `{"token":1.5,"at":${T0}}`, "not json"]) {
            kept.setItem("bridge:take:alice", text);
            expect(takeKeptTake("alice", T0, kept), text).toBeNull();
        }
    });
});

describe("the send's draft", () => {
    it("is read once, and says it is fresh within ten minutes", () => {
        const kept = store();
        keepDraft("alice", DRAFT, T0, kept);
        expect(takeDraft("alice", T0 + KEPT_FOR_MS, kept)).toEqual({ draft: { ...DRAFT, again: false }, fresh: true });
        expect(takeDraft("alice", T0 + KEPT_FOR_MS, kept)).toBeNull();
    });
    // THE FAULT: a draft kept long ago sent by itself when the return address is opened much later.
    it("older than ten minutes it is still given (the form is filled), and is NOT fresh", () => {
        const kept = store();
        keepDraft("alice", DRAFT, T0, kept);
        expect(takeDraft("alice", T0 + KEPT_FOR_MS + 1, kept)).toEqual({ draft: { ...DRAFT, again: false }, fresh: false });
        expect(kept.held.size).toBe(0);
    });
    // What is sent by itself on the return is THE TOKEN THAT WAS CONFIRMED, by its number: a draft that names none
    // (or what is no token's number) only fills the form, and its typed text is not read again as what was confirmed.
    it("one that does not name the confirmed token by its number is not fresh", () => {
        const kept = store();
        for (const id of [undefined, 0, -1, 1.5, "7", 2 ** 32]) {
            kept.setItem("bridge:send-draft:alice", JSON.stringify({ ...DRAFT, id, at: T0 }));
            expect(takeDraft("alice", T0 + 1000, kept), String(id)).toEqual({ draft: { ...DRAFT, id: 0, again: false }, fresh: false });
        }
        kept.setItem("bridge:send-draft:alice", JSON.stringify({ ...DRAFT, id: 2 ** 32 - 1, at: T0 }));
        expect(takeDraft("alice", T0 + 1000, kept)?.fresh).toBe(true);
    });
    it("one that does not say when it was kept is not fresh", () => {
        const kept = store();
        kept.setItem("bridge:send-draft:alice", JSON.stringify(DRAFT));
        expect(takeDraft("alice", T0, kept)?.fresh).toBe(false);
    });
});

describe("another app's link", () => {
    const link = (token: string) => handedOver({ pathname: "/", search: `?${new URLSearchParams({ to: "bob@chain-b.example", token, amount: "2" })}` });
    // The longest label: an account of 24 characters, "+255", the dot, a name of 18.
    const LONGEST = "abcdefghijklmnopqrstuvwx+255.abcdefghijklmnopqr";
    it("hands the form a token's text whole, up to the longest label a token can have", () => {
        expect(MAX_TOKEN_LABEL_LENGTH).toBe(47);
        expect(LONGEST).toHaveLength(MAX_TOKEN_LABEL_LENGTH);
        expect(link(LONGEST)?.token).toBe(LONGEST);
        expect(link(` ${LONGEST} `)?.token).toBe(LONGEST);
        expect(link("bridge.open-gold")?.token).toBe("bridge.open-gold");
    });
    // THE FAULT: a text cut at 32 characters, which is the label of ANOTHER token of the same issuer.
    it("a token's text longer than any label is NOT CUT to one: the link names no token, and the rest of it still fills the form", () => {
        // One character past the longest; far past it; and an account one character too long before a full name.
        for (const long of [`${LONGEST}s`, "x".repeat(60), "abcdefghijklmnopqrstuvwxy+255.abcdefghijklmnopqr"]) {
            expect(long.length, long).toBeGreaterThan(MAX_TOKEN_LABEL_LENGTH);
            expect(link(long), long).toEqual({ to: "bob@chain-b.example", token: "", amount: "2" });
        }
    });
});

describe("a transfer's link", () => {
    // THE FAULT: a link that opened the page was kept in the person's list with no press.
    it("that opened the page is only shown, signed in or not; one the person pasted and opened is kept for whoever is signed in", () => {
        expect(linkDoes(true, "address")).toBe("show");
        expect(linkDoes(false, "address")).toBe("show");
        expect(linkDoes(true, "press")).toBe("keep");
        expect(linkDoes(false, "press")).toBe("show");
    });
});
