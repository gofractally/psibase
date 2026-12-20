// When the supervisor's frame under an app's page asks the vault's frame who the app was entered as (signed-mark.ts).
import { afterEach, describe, expect, it } from "vitest";

import { asksVault, takenUp, takenUpKey, takesUp } from "./signed-mark";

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

describe("the frame's note of what it took up last for an app (written by the legacy path alone: supervisor.ts `seedFromVault`)", () => {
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
