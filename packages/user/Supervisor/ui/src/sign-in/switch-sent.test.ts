// What the switching page leaves for the sign-in page when it sends a
// visit on (sign-in/switch-sent.ts; gofractally/psibase#2390): good once,
// for the app and account it names, for a short while.
import { beforeEach, describe, expect, it, vi } from "vitest";

import { noteSent, takeSent } from "./switch-sent";

describe("a visit the switching page sent on to the sign-in page", () => {
    beforeEach(() => window.sessionStorage.clear());

    it("is nothing where the switching page left nothing", () => {
        expect(takeSent("tokens2", "bob")).toBeUndefined();
    });

    it("says whether the visitor said yes, once", () => {
        noteSent("tokens2", "bob", true);
        expect(takeSent("tokens2", "bob")).toEqual({ confirmed: true });
        expect(takeSent("tokens2", "bob")).toBeUndefined();
        noteSent("tokens2", "bob", false);
        expect(takeSent("tokens2", "bob")).toEqual({ confirmed: false });
    });

    it("is for the app and the account it names, and is gone once looked at for another", () => {
        noteSent("tokens2", "bob", true);
        expect(takeSent("btcwallet", "bob")).toBeUndefined();
        expect(takeSent("tokens2", "bob")).toBeUndefined();
        noteSent("tokens2", "bob", true);
        expect(takeSent("tokens2", "carol")).toBeUndefined();
    });

    it("does not stand for long, and something else under its name is not it", () => {
        vi.useFakeTimers();
        try {
            noteSent("tokens2", "bob", true);
            vi.advanceTimersByTime(31_000);
            expect(takeSent("tokens2", "bob")).toBeUndefined();
        } finally {
            vi.useRealTimers();
        }
        window.sessionStorage.setItem("psibase.switch.sent.v1", "not json");
        expect(takeSent("tokens2", "bob")).toBeUndefined();
        window.sessionStorage.setItem("psibase.switch.sent.v1", JSON.stringify({ app: "tokens2", account: "bob", confirmed: "yes", at: Date.now() }));
        expect(takeSent("tokens2", "bob")).toEqual({ confirmed: false });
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
