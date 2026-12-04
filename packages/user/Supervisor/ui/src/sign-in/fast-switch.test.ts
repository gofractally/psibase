// "Don't ask again for <app>" (sign-in/fast-switch.ts; gofractally/psibase#2390):
// kept per app, and nothing but what the visitor set is read back.
import { beforeEach, describe, expect, it } from "vitest";

import { clearFast, fastApps, isFast, setFast } from "./fast-switch";

const KEY = "psibase.switch.fast.v1";

describe("the apps that switch account without asking", () => {
    beforeEach(() => window.localStorage.clear());

    it("is nobody to begin with, and each app is set by itself", () => {
        expect(fastApps()).toEqual([]);
        expect(isFast("tokens2")).toBe(false);
        setFast("tokens2", true);
        expect(isFast("tokens2")).toBe(true);
        expect(isFast("btcwallet")).toBe(false);
        setFast("btcwallet", true);
        expect(fastApps()).toEqual(["btcwallet", "tokens2"]);
    });

    it("is taken back for one app, or for all; nothing is left when none is set", () => {
        setFast("tokens2", true);
        setFast("btcwallet", true);
        setFast("tokens2", false);
        expect(fastApps()).toEqual(["btcwallet"]);
        setFast("btcwallet", false);
        expect(window.localStorage.getItem(KEY)).toBeNull();
        setFast("tokens2", true);
        setFast("www", true);
        clearFast();
        expect(fastApps()).toEqual([]);
        expect(window.localStorage.getItem(KEY)).toBeNull();
    });

    it("has no word for every app: what is not an app's name, or not a plain yes, is not read", () => {
        setFast("*", true);
        setFast("Tokens2", true);
        setFast("", true);
        expect(fastApps()).toEqual([]);
        window.localStorage.setItem(KEY, JSON.stringify({ "*": true, all: "yes", tokens2: 1, "not an app": true, www: true }));
        expect(fastApps()).toEqual(["www"]);
        expect(isFast("tokens2")).toBe(false);
        for (const kept of ["true", "[]", "null", "not json"]) {
            window.localStorage.setItem(KEY, kept);
            expect(fastApps()).toEqual([]);
            expect(isFast("tokens2")).toBe(false);
        }
    });
});
