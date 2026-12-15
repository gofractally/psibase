import { describe, expect, it } from "vitest";

import { makePasskeyLabel, takeoverStep } from "./takeover-passkey";

const at = { intent: "recover" as const, make: false, unlocked: false, noneChosen: false };

describe("which passkey brings an account to this browser", () => {
    // The fault: "Recover it" making a passkey each time it is pressed, so that a second attempt leaves two passkeys,
    // with different keys, for one account.
    it("Recover asks the device for the passkey it has: a press of Recover makes none, the first time or again", () => {
        expect(takeoverStep(at)).toBe("get");
        expect(takeoverStep({ ...at, intent: "recover" })).not.toBe("make");
    });
    // The fault: a passkey made because a dialog was closed, with nothing pressed that said one would be.
    it("with no passkey chosen nothing is made: the page offers to make one", () => {
        expect(takeoverStep({ ...at, noneChosen: true })).toBe("offer-make");
    });
    it("a passkey is made on the press of the button that says so, and that button names the account", () => {
        expect(takeoverStep({ ...at, make: true })).toBe("make");
        expect(makePasskeyLabel("prod")).toBe("Make a passkey for prod");
    });
    // The fault: back from the vault's page with a passkey unlocked, the device asked again (or another made).
    it("what a passkey unlocked at the vault's page is used, whatever was pressed before", () => {
        expect(takeoverStep({ ...at, unlocked: true })).toBe("use");
        expect(takeoverStep({ ...at, unlocked: true, make: true })).toBe("use");
    });
    it("a key file keeps its own order", () => {
        expect(takeoverStep({ ...at, intent: "import" })).toBe("auto");
    });
});
