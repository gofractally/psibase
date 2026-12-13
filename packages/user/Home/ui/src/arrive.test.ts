import { describe, expect, it } from "vitest";

import { MAX_SHOWN_PATH, atListing, carriedWords, isOwn, mayFrame, mayGoOn, mayPutOnTop, shownPath, signInFirst } from "./arrive";

describe("only an app the person has installed is framed", () => {
    it("frames an app that is in the account's list", () => {
        expect(mayFrame({ app: "forum", inDock: true })).toBe(true);
    });
    it("frames no app that is not, listed in the store or not", () => {
        expect(mayFrame({ app: "evil", inDock: false })).toBe(false);
    });
    it("frames the dock's own two, which are in nobody's list", () => {
        expect(isOwn("appstore")).toBe(true);
        expect(isOwn("supervisor")).toBe(true);
        expect(isOwn("forum")).toBe(false);
        expect(mayFrame({ app: "appstore", inDock: false })).toBe(true);
        expect(mayFrame({ app: "supervisor", inDock: false })).toBe(true);
    });
});

describe("another app's approval page on top of the app in front", () => {
    // (Mallory lists `shop` and `evil`; the person added `shop` only. The store has named both to the dock.)
    const installed = new Set(["shop", "tokens"]);
    const now = { asking: false, active: "shop" as string | undefined, loaded: (app: string) => app === "shop", mayShow: (app: string) => mayFrame({ app, inDock: installed.has(app) }) };
    it("is put up for an app the account has installed", () => {
        expect(mayPutOnTop({ app: "tokens", askerApp: "shop" }, now)).toBe(true);
    });
    it("is NOT put up for an app the store lists that the account has not installed, whichever installed app asks", () => {
        expect(mayPutOnTop({ app: "evil", askerApp: "shop" }, now)).toBe(false);
    });
    it("is not put up over a second one, for an app that is not in front, or for one whose page is not loaded", () => {
        expect(mayPutOnTop({ app: "tokens", askerApp: "shop" }, { ...now, asking: true })).toBe(false);
        expect(mayPutOnTop({ app: "tokens", askerApp: "shop" }, { ...now, active: "forum" })).toBe(false);
        expect(mayPutOnTop({ app: "tokens", askerApp: "shop" }, { ...now, active: undefined })).toBe(false);
        expect(mayPutOnTop({ app: "tokens", askerApp: "shop" }, { ...now, loaded: () => false })).toBe(false);
    });
});

describe("the place the dock keeps while the store's page of the app is shown", () => {
    it("is kept while the store is at that app's listing", () => {
        expect(atListing("/app/evil", "evil")).toBe(true);
        expect(atListing("/app/evil?tab=reviews", "evil")).toBe(true);
        expect(atListing("/app/evil#about", "evil")).toBe(true);
        expect(atListing("/app/evil/reviews", "evil")).toBe(true);
    });
    it("is let go when the store's page is anywhere else", () => {
        expect(atListing("/", "evil")).toBe(false);
        expect(atListing("/app/evil2", "evil")).toBe(false);
        expect(atListing("/app/forum", "evil")).toBe(false);
        expect(atListing("/category/games", "evil")).toBe(false);
    });
});

describe("going on to what was kept", () => {
    const carried = { app: "evil", path: "/x?y", who: "alice" };
    const now = { who: "alice", active: "appstore", inDock: (app: string) => app === "evil" };
    it("happens when the account's list has the app the dock kept the place for", () => {
        expect(mayGoOn(carried, now)).toBe(true);
    });
    it("does not while the app is not in the account's list", () => {
        expect(mayGoOn(carried, { ...now, inDock: () => false })).toBe(false);
    });
    it("does not for another app that was added meanwhile", () => {
        expect(mayGoOn(carried, { ...now, inDock: (app) => app === "forum" })).toBe(false);
    });
    it("does not once the person has left the store, or the account is another, or nothing was kept", () => {
        expect(mayGoOn(carried, { ...now, active: "forum" })).toBe(false);
        expect(mayGoOn(carried, { ...now, active: undefined })).toBe(false);
        expect(mayGoOn(carried, { ...now, who: "bob" })).toBe(false);
        expect(mayGoOn(carried, { ...now, who: null })).toBe(false);
        expect(mayGoOn(undefined, now)).toBe(false);
    });
});

describe("the address asked for, as text", () => {
    it("is shown as it would be sent, never decoded", () => {
        expect(shownPath("/x?y=1#z")).toBe("/x?y=1#z");
        expect(shownPath("/a/%2e%2e/pay?to=%40mallory")).toBe("/a/%2e%2e/pay?to=%40mallory");
    });
    it("writes anything that is not plain printable ASCII in its percent form", () => {
        expect(shownPath("/a b")).toBe("/a%20b");
        // (A Cyrillic "а", and the character that turns a line round.)
        expect(shownPath("/pаy")).toBe("/p%D0%B0y");
        expect(shownPath("/x‮gnp.exe")).toBe("/x%E2%80%AEgnp.exe");
        expect(shownPath("/x\u007f")).toBe("/x%7F");
    });
    it("survives half of a pair", () => {
        expect(shownPath("/x\ud800")).toBe("/x%EF%BF%BD");
    });
    it("is cut to a length, and says so", () => {
        const shown = shownPath(`/${"a".repeat(500)}`);
        expect(shown.startsWith(`/${"a".repeat(MAX_SHOWN_PATH - 1)}…`)).toBe(true);
        expect(shown).toContain("(501 characters)");
        expect(shownPath(`/${"a".repeat(MAX_SHOWN_PATH - 1)}`)).toBe(`/${"a".repeat(MAX_SHOWN_PATH - 1)}`);
    });
});

describe("the dock's line over the store's page", () => {
    const at = { app: "evil", path: "/pay?to=mallory#now", name: "Wallet" };
    it("says the account whatever the listing calls itself, and the place as text", () => {
        const words = carriedWords(at);
        expect(words.said).toBe("You were sent to Wallet (@evil), which is not one of your apps.");
        expect(words.then).toContain("Nothing of it has been loaded.");
        expect(words.where).toBe("/pay?to=mallory#now");
        expect(words.no).toBe("Not now");
    });
    it("names the app that asked, where one did", () => {
        expect(carriedWords({ ...at, asker: "Forum" }).said).toBe("Forum wants to open Wallet (@evil), which is not one of your apps.");
    });
    it("goes by the account alone where the listing has no name of its own", () => {
        expect(carriedWords({ ...at, name: "" }).said).toBe("You were sent to @evil, which is not one of your apps.");
        expect(carriedWords({ ...at, name: "evil" }).said).toBe("You were sent to @evil, which is not one of your apps.");
    });
});

describe("signed out, at an app's address", () => {
    it("says where the person was going, as text", () => {
        expect(signInFirst({ app: "forum", path: "/c/x?y" })).toBe("You were going to @forum, at /c/x?y. Sign in first.");
    });
});
