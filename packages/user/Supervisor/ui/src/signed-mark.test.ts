// When the supervisor's frame under an app's page asks the vault's frame who the app was entered as (signed-mark.ts).
import { describe, expect, it } from "vitest";

import { asksVault, takesUp } from "./signed-mark";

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
