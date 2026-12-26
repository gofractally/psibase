// When the supervisor's frame under an app's page asks the vault's frame who the app was entered as (signed-mark.ts).
import { afterEach, describe, expect, it } from "vitest";

import { asksVault, markOwnPage, markSigned, placedLast, seesOwnPage, signed, signedButApart, takenUp, takenUpKey, takesUp, vaultSaid } from "./signed-mark";

// WHOSE STORAGE A DOCUMENT OF THIS ORIGIN SEES (gofractally/psibase#3190). Each test is one browser: what its pages
// and frames keep is this window's storage and cookies, and "a frame" is this window with another window at the top.
describe("whose storage a frame sees: the mark this origin's own pages leave, and nothing else", () => {
    const top = Object.getOwnPropertyDescriptor(window, "top");
    const storage = Object.getOwnPropertyDescriptor(globalThis, "localStorage");
    /** This document is a page of its own: the top of its tab. */
    const asPage = () => void Object.defineProperty(window, "top", { configurable: true, value: window });
    /** This document is framed: another window is at the top. */
    const asFrame = () => void Object.defineProperty(window, "top", { configurable: true, value: { name: "the page above" } });
    /** The sign-in pages' record, as a frame under the dock's page writes one of its own: the account listed, the dock left. */
    const RECORD = JSON.stringify({ accounts: [{ name: "alice", signedOut: true }], current: "alice", apps: { home: "" } });
    const MARK = "psibase.own-page.v1";
    afterEach(() => {
        if (storage) Object.defineProperty(globalThis, "localStorage", storage);
        // (The cookie and the storage are emptied; then the window is as it was found. The cookie by a date long past:
        // this test document keeps one whose life ended within the same millisecond until its clock moves.)
        document.cookie = "SIGNED=1; Path=/; Expires=Thu, 01 Jan 1970 00:00:00 GMT";
        window.localStorage.clear();
        if (top) Object.defineProperty(window, "top", top);
        else delete (window as unknown as { top?: unknown }).top;
    });

    it("A FRAME THAT KEEPS A RECORD OF ITS OWN UNDER THE SIGN-IN PAGES' NAME IS KEPT APART ALL THE SAME: it sees the signed-in cookie, and no mark of a page", () => {
        // (A page of this origin signed the browser in; the frame's storage is another: nothing of the page's is in it.)
        asPage();
        markSigned(true);
        window.localStorage.clear();
        asFrame();
        window.localStorage.setItem("psibase.accounts.v1", RECORD);
        expect(signed()).toBe(true);
        expect(seesOwnPage()).toBe(false);
        expect(signedButApart()).toBe(true);
        // (And with no record of its own, as under any app's page.)
        window.localStorage.removeItem("psibase.accounts.v1");
        expect(signedButApart()).toBe(true);
    });

    it("a frame that finds the page's mark sees the page's storage: not kept apart, whether a record is there or not", () => {
        asPage();
        markSigned(true);
        asFrame();
        expect(seesOwnPage()).toBe(true);
        expect(signedButApart()).toBe(false);
        window.localStorage.setItem("psibase.accounts.v1", RECORD);
        expect(signedButApart()).toBe(false);
    });

    it("a page of its own sees its own storage with no mark in it, and is never kept apart", () => {
        asPage();
        markSigned(true);
        window.localStorage.clear();
        expect(signed()).toBe(true);
        expect(seesOwnPage()).toBe(true);
        expect(signedButApart()).toBe(false);
    });

    it("THE MARK IS LEFT BY A PAGE AND NEVER BY A FRAME OF ITSELF: not when it is asked to, and not when it says the browser is signed in", () => {
        asFrame();
        markOwnPage();
        markSigned(true);
        expect(window.localStorage.length).toBe(0);
        expect(signed()).toBe(true);
        expect(signedButApart()).toBe(true);
        asPage();
        markOwnPage();
        expect(window.localStorage.getItem(MARK)).not.toBeNull();
        expect(window.localStorage.length).toBe(1);
    });

    it("a page that says the browser is signed in has left its mark: a frame that shares its storage sees both; saying it is signed out leaves none", () => {
        asPage();
        markSigned(false);
        expect(window.localStorage.length).toBe(0);
        markSigned(true);
        expect(window.localStorage.getItem(MARK)).not.toBeNull();
        asFrame();
        expect(signed()).toBe(true);
        expect(signedButApart()).toBe(false);
    });

    it("THE VAULT'S FRAME'S WORD: only `partition: false` (it is not kept apart) lets a frame leave the mark; kept apart, no answer, or anything else leaves none", () => {
        asPage();
        markSigned(true);
        window.localStorage.clear();
        asFrame();
        for (const answer of [{ partition: true, accounts: ["alice"], at: 5 }, undefined, null, {}, { partition: "false" }, { partition: 0 }, { accounts: [] }, "false", false]) {
            vaultSaid(answer);
            expect(window.localStorage.length, JSON.stringify(answer)).toBe(0);
            expect(signedButApart(), JSON.stringify(answer)).toBe(true);
        }
        vaultSaid({ partition: false });
        expect(window.localStorage.getItem(MARK)).not.toBeNull();
        expect(signedButApart()).toBe(false);
    });

    it("a page needs no word of the vault's frame: nothing is written for one", () => {
        asPage();
        vaultSaid({ partition: false });
        expect(window.localStorage.length).toBe(0);
    });

    it("nobody is signed in on this browser: no frame is kept apart from anything, mark or no mark", () => {
        asFrame();
        expect(signed()).toBe(false);
        expect(signedButApart()).toBe(false);
        vaultSaid({ partition: false });
        expect(signedButApart()).toBe(false);
    });

    it("asking writes nothing", () => {
        asPage();
        markSigned(true);
        window.localStorage.clear();
        asFrame();
        seesOwnPage();
        signedButApart();
        expect(window.localStorage.length).toBe(0);
    });

    it("the browser refuses the storage: a frame finds no mark (kept apart, if the browser is signed in), a page is still its own, and nothing is thrown", () => {
        asPage();
        markSigned(true);
        Object.defineProperty(globalThis, "localStorage", {
            configurable: true,
            get: () => {
                throw new Error("storage is refused");
            },
        });
        expect(seesOwnPage()).toBe(true);
        expect(() => markOwnPage()).not.toThrow();
        asFrame();
        expect(seesOwnPage()).toBe(false);
        expect(signedButApart()).toBe(true);
        expect(() => vaultSaid({ partition: false })).not.toThrow();
    });
});

describe("whether a frame asks the vault's frame who the app was entered as (a signed-in browser)", () => {
    it("always where the frame does not see the sign-in pages' record", () => {
        expect(asksVault(true, undefined, undefined)).toBe(true);
        expect(asksVault(true, undefined, "alice")).toBe(true);
    });

    it("WHERE THE RECORD IS SEEN: when it names an account for the app and the plugins here say nobody (localStorage shared, databases apart: a new account whose keys a sign-in round placed)", () => {
        expect(asksVault(false, "bob", undefined)).toBe(true);
        expect(asksVault(false, "bob", "")).toBe(true);
    });

    it("WHERE THE RECORD IS SEEN AND THE PLUGINS HERE STILL SAY AN EARLIER ACCOUNT (a second account made in the same browser): asked too", () => {
        expect(asksVault(false, "bob", "alice")).toBe(true);
    });

    it("not where the plugins say the record's account, nor where the record names nobody for the app: storage is shared, or the app was logged out of", () => {
        expect(asksVault(false, "bob", "bob")).toBe(false);
        expect(asksVault(false, undefined, undefined)).toBe(false);
        expect(asksVault(false, "", undefined)).toBe(false);
        expect(asksVault(false, undefined, "alice")).toBe(false);
        expect(asksVault(false, "", "alice")).toBe(false);
    });
});

describe("whether the host-only frame has a sign-in taken up before it answers who an app is entered as", () => {
    it("where it is kept apart, and WHERE THE KEY STORE'S RECORD IS BEHIND THE SIGN-IN PAGES'", () => {
        expect(takesUp(true, false)).toBe(true);
        expect(takesUp(true, undefined)).toBe(true);
        expect(takesUp(false, true)).toBe(true);
    });
    it("nowhere else: the legacy path is not loaded for it", () => {
        expect(takesUp(false, false)).toBe(false);
        expect(takesUp(false, undefined)).toBe(false);
    });
});

// WHAT IS NOTED AS TAKEN UP IS READ FROM THE VAULT'S FRAME'S ANSWER IN ONE PLACE, for the frame that takes a sign-in
// up under an app's page and for the frame an account arrives in (supervisor.ts `seedFromVault`, `arrivedAs`).
describe("whose keys the vault's frame says were placed last for an app, and when (`placedLast`)", () => {
    it("THE FIRST ACCOUNT IT NAMES, AND THE MOMENT IT GIVES: the one placed last is first, whoever else the app was entered as here before", () => {
        expect(placedLast({ partition: true, accounts: ["alice"], at: 1797774710212 })).toEqual({ account: "alice", at: 1797774710212 });
        expect(placedLast({ partition: true, accounts: ["bob", "alice"], at: 2000 })).toEqual({ account: "bob", at: 2000 });
        // (What is no name is passed over: the first NAME.)
        expect(placedLast({ partition: true, accounts: [7, null, "carol", "alice"], at: 5 })).toEqual({ account: "carol", at: 5 });
    });
    it("a grant with no moment given is placed at 0, as the vault's frame and the note both have it; a moment is a number", () => {
        expect(placedLast({ partition: true, accounts: ["alice"] })).toEqual({ account: "alice", at: 0 });
        expect(placedLast({ partition: true, accounts: ["alice"], at: "2000" })).toEqual({ account: "alice", at: 0 });
    });
    it("ONLY A FRAME THAT SAYS IT IS KEPT APART KEEPS GRANTS: one that is not, an answer that does not say, names nobody, though it lists accounts", () => {
        for (const held of [{ partition: false, accounts: ["alice"], at: 2000 }, { accounts: ["alice"], at: 2000 }, { partition: "true", accounts: ["alice"], at: 2000 }, { partition: 1, accounts: ["alice"], at: 2000 }])
            expect(placedLast(held), JSON.stringify(held)).toBeUndefined();
    });
    it("no account named, or no answer at all: nobody", () => {
        for (const held of [{ partition: true, accounts: [] }, { partition: true, accounts: [""] }, { partition: true, accounts: "alice" }, { partition: true }, undefined, null, 7, "held", []])
            expect(placedLast(held), JSON.stringify(held)).toBeUndefined();
    });
});

describe("the frame's note of what it took up last for an app (written by the legacy path alone: supervisor.ts `seedFromVault`, `arrivedAs`)", () => {
    const before = Object.getOwnPropertyDescriptor(globalThis, "localStorage");
    afterEach(() => {
        if (before) Object.defineProperty(globalThis, "localStorage", before);
        window.localStorage.clear();
    });
    it("is kept under the app's own name, and under the name it has had since it was first written: a frame that already has one finds it", () => {
        expect(takenUpKey("tokens")).toBe("psibase.taken-up.v1.tokens");
        expect(takenUpKey("chat")).not.toBe(takenUpKey("tokens"));
    });
    it("is read as it is stored, for that app and no other, and nothing is written by reading it", () => {
        const note = JSON.stringify({ account: "alice", at: 1797774710212 });
        window.localStorage.setItem("psibase.taken-up.v1.tokens", note);
        expect(takenUp("tokens")).toBe(note);
        expect(takenUp("chat")).toBeNull();
        expect(takenUp("")).toBeNull();
        expect(window.localStorage.length).toBe(1);
        expect(window.localStorage.getItem("psibase.taken-up.v1.tokens")).toBe(note);
    });
    it("no storage (the browser refuses it): no note, and nothing is thrown", () => {
        window.localStorage.setItem("psibase.taken-up.v1.tokens", "{}");
        Object.defineProperty(globalThis, "localStorage", {
            configurable: true,
            get: () => {
                throw new Error("storage is refused");
            },
        });
        expect(takenUp("tokens")).toBeNull();
    });
});
