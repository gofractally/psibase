import { describe, expect, it } from "vitest";

import { type Opened, backOf, openedAfter, openedStill, openedWords } from "./opened";

const up: Opened = { asker: "forum", at: "/c/general/t/4", app: "tokens" };

describe("'<A> opened <B>': when the dock says that an app's page brought another app forward (openedAfter)", () => {
    it("THE APP IN FRONT ASKED FOR ANOTHER APP: the notice, with who asked and the place it asked from", () => {
        expect(openedAfter(undefined, "forum", "tokens", { app: "forum", at: "/c/general/t/4" })).toEqual(up);
    });
    it("A MOVE INSIDE THE SAME APP says nothing", () => {
        expect(openedAfter(undefined, "forum", "forum", { app: "forum", at: "/c/general" })).toBeUndefined();
    });
    it("…and does not take down the notice about that app: an app cannot dismiss it by moving", () => {
        expect(openedAfter(up, "tokens", "tokens", { app: "tokens", at: "/" })).toEqual(up);
        // (A notice about ANOTHER app is not carried over to this one.)
        expect(openedAfter(up, "chat", "chat", { app: "chat", at: "/" })).toBeUndefined();
    });
    it("WHAT THE PERSON OPENS from the dock's own says nothing, and takes down what was up", () => {
        expect(openedAfter(undefined, "forum", "tokens")).toBeUndefined();
        expect(openedAfter(up, "tokens", "chat")).toBeUndefined();
        expect(openedAfter(up, "chat", "tokens")).toBeUndefined();
    });
    it("the app in front shown again where it is (the dock's own doing: nobody went anywhere): what was up stays", () => {
        expect(openedAfter(up, "tokens", "tokens")).toEqual(up);
        expect(openedAfter(undefined, "tokens", "tokens")).toBeUndefined();
    });
    it("an asker that is NOT the app in front is not 'A opened B'", () => {
        expect(openedAfter(undefined, "chat", "tokens", { app: "forum", at: "/" })).toBeUndefined();
        expect(openedAfter(undefined, undefined, "tokens", { app: "forum", at: "/" })).toBeUndefined();
    });
    it("the app that was opened opens a third: the notice is about that one now", () => {
        expect(openedAfter(up, "tokens", "chat", { app: "tokens", at: "/send" })).toEqual({ asker: "tokens", at: "/send", app: "chat" });
    });
});

describe("the notice is up only while the app it is about is in front (openedStill)", () => {
    it("in front: it stays, whatever happens inside that app", () => {
        expect(openedStill(up, "tokens")).toEqual(up);
    });
    it("another app, or the dock's own page: over", () => {
        expect(openedStill(up, "forum")).toBeUndefined();
        expect(openedStill(up, undefined)).toBeUndefined();
        expect(openedStill(undefined, "tokens")).toBeUndefined();
    });
});

describe("'Back' is the app that asked, at the place it asked from (backOf)", () => {
    it("still there: it is brought forward as it is, and told nothing", () => {
        expect(backOf(up, "/c/general/t/4")).toEqual({ app: "forum", path: undefined });
    });
    it("it has moved since: it is told the place it was at", () => {
        expect(backOf(up, "/c/other")).toEqual({ app: "forum", path: "/c/general/t/4" });
        expect(backOf(up, undefined)).toEqual({ app: "forum", path: "/c/general/t/4" });
    });
});

describe("the words (openedWords): the dock's names for the two apps", () => {
    const names: Record<string, string> = { forum: "Forum", tokens: "Wallet" };
    it("who opened what, 'Back', and a close", () => {
        expect(openedWords(up, (app) => names[app] ?? "")).toEqual({ said: "Forum opened Wallet.", back: "Back", close: "×", closeLabel: "Close this notice" });
    });
    it("an app the dock has no name for is named by its account", () => {
        expect(openedWords(up, () => "").said).toBe("forum opened tokens.");
    });
    it("a name cannot turn the dock's sentence round, or write an account into it", () => {
        expect(openedWords(up, (app) => (app === "forum" ? "‮Forum⁦" : "Tokens (@tokens)")).said).toBe("Forum opened tokens.");
    });
});
