// What the switching page leaves for the sign-in page when it sends a
// visit on (sign-in/switch-sent.ts; gofractally/psibase#2390): good once,
// for the app and account it names, for a short while.
import { beforeEach, describe, expect, it, vi } from "vitest";

import { noteSent, noteTakeover, takeSent, takeTakeover } from "./switch-sent";

describe("a visit the switching page sent on to the sign-in page", () => {
    beforeEach(() => window.sessionStorage.clear());

    it("is nothing where the switching page left nothing", () => {
        expect(takeSent("tokens", "bob")).toBeUndefined();
    });

    it("says whether the visitor said yes, once", () => {
        noteSent("tokens", "bob", true);
        expect(takeSent("tokens", "bob")).toEqual({ confirmed: true });
        expect(takeSent("tokens", "bob")).toBeUndefined();
        noteSent("tokens", "bob", false);
        expect(takeSent("tokens", "bob")).toEqual({ confirmed: false });
    });

    it("is for the app and the account it names, and is gone once looked at for another", () => {
        noteSent("tokens", "bob", true);
        expect(takeSent("btcwallet", "bob")).toBeUndefined();
        expect(takeSent("tokens", "bob")).toBeUndefined();
        noteSent("tokens", "bob", true);
        expect(takeSent("tokens", "carol")).toBeUndefined();
    });

    it("does not stand for long, and something else under its name is not it", () => {
        vi.useFakeTimers();
        try {
            noteSent("tokens", "bob", true);
            vi.advanceTimersByTime(31_000);
            expect(takeSent("tokens", "bob")).toBeUndefined();
        } finally {
            vi.useRealTimers();
        }
        window.sessionStorage.setItem("psibase.switch.sent.v1", "not json");
        expect(takeSent("tokens", "bob")).toBeUndefined();
        window.sessionStorage.setItem("psibase.switch.sent.v1", JSON.stringify({ app: "tokens", account: "bob", confirmed: "yes", at: Date.now() }));
        expect(takeSent("tokens", "bob")).toEqual({ confirmed: false });
    });
});

describe("the note that this page sends itself to log an account in again", () => {
    it("stands once, for the app and the account it names", async () => {
        const { noteRelogin, takeRelogin } = await import("./switch-sent");
        noteRelogin("tokens", "alice-name");
        expect(takeRelogin("tokens", "alice-name")).toBe(true);
        expect(takeRelogin("tokens", "alice-name")).toBe(false);
        noteRelogin("tokens", "alice-name");
        expect(takeRelogin("tokens", "mallory1")).toBe(false);
        noteRelogin("tokens", "alice-name");
        expect(takeRelogin("exchange", "alice-name")).toBe(false);
        expect(takeRelogin("tokens", "alice-name")).toBe(false);
    });
});

describe("the sign-in page sending itself to get a named account back", () => {
    beforeEach(() => window.sessionStorage.clear());

    it("is nothing where the page left nothing: an address alone names nobody", () => {
        expect(takeTakeover("tokens", "recover", "bob")).toBe(false);
    });

    it("stands once, for the app, the intent and the account it names", () => {
        noteTakeover("tokens", "recover", "bob");
        expect(takeTakeover("tokens", "recover", "bob")).toBe(true);
        expect(takeTakeover("tokens", "recover", "bob")).toBe(false);
        for (const [app, intent, account] of [["btcwallet", "recover", "bob"], ["tokens", "import", "bob"], ["tokens", "recover", "carol"]]) {
            noteTakeover("tokens", "recover", "bob");
            expect(takeTakeover(app, intent, account)).toBe(false);
            // (Gone once looked at, whatever it was looked at for.)
            expect(takeTakeover("tokens", "recover", "bob")).toBe(false);
        }
    });

    it("lasts half a minute, or half an hour where the provider's page comes between", () => {
        vi.useFakeTimers();
        try {
            noteTakeover("tokens", "recover", "bob");
            vi.advanceTimersByTime(31_000);
            expect(takeTakeover("tokens", "recover", "bob")).toBe(false);
            noteTakeover("tokens", "recover", "bob", true);
            vi.advanceTimersByTime(29 * 60 * 1000);
            expect(takeTakeover("tokens", "recover", "bob")).toBe(true);
            noteTakeover("tokens", "recover", "bob", true);
            vi.advanceTimersByTime(31 * 60 * 1000);
            expect(takeTakeover("tokens", "recover", "bob")).toBe(false);
        } finally {
            vi.useRealTimers();
        }
    });
});
