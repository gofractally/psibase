// When the supervisor's frame under an app's page asks the vault's frame who the app was entered as (signed-mark.ts).
import { describe, expect, it } from "vitest";

import { asksVault } from "./signed-mark";

describe("whether a frame asks the vault's frame who the app was entered as (a signed-in browser)", () => {
    it("always where the frame does not see the sign-in pages' record", () => {
        expect(asksVault(true, undefined, undefined)).toBe(true);
        expect(asksVault(true, undefined, "alice")).toBe(true);
    });

    it("WHERE THE RECORD IS SEEN: when it names an account for the app and the plugins here say nobody (localStorage shared, databases apart: a new account whose keys a sign-in round placed)", () => {
        expect(asksVault(false, "bob", undefined)).toBe(true);
        expect(asksVault(false, "bob", "")).toBe(true);
    });

    it("not where the plugins know somebody, nor where the record names nobody for the app: storage is shared, or the app was logged out of", () => {
        expect(asksVault(false, "bob", "bob")).toBe(false);
        expect(asksVault(false, "bob", "alice")).toBe(false);
        expect(asksVault(false, undefined, undefined)).toBe(false);
        expect(asksVault(false, "", undefined)).toBe(false);
    });
});
