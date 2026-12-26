// The terminal sign-in page's two ways (ways.ts; gofractally/psibase#3314): an account whose vault is opened with its
// secret key is asked for the key at once, by the page's one button; every other account is asked for its passkey as
// before, with the sign-in page's small "Other options" under the button.
import { describe, expect, it } from "vitest";

import { WORDS as KEY_WORDS } from "../passkey/secret-key";
import { offered, wayPressed } from "./ways";

describe("AN ACCOUNT WHOSE VAULT IS OPENED WITH ITS SECRET KEY", () => {
    it("the button asks for the key", () => {
        expect(wayPressed(true, "button")).toBe("key");
    });
    it("and says so, with nothing of a passkey", () => {
        expect(offered(true).button).toBe("Approve with secret key");
    });
    it("the small link under it is the way round: a passkey", () => {
        expect(wayPressed(true, "link")).toBe("passkey");
    });
    it("and says so", () => {
        expect(offered(true).link).toBe("Use a passkey");
    });
});

describe("EVERY OTHER ACCOUNT (a passkey opens its vault, or its record says nothing)", () => {
    it("the button asks for the passkey, as before", () => {
        expect(wayPressed(false, "button")).toBe("passkey");
    });
    it("and reads as before", () => {
        expect(offered(false).button).toBe("Approve with passkey");
    });
    it("the small link under it asks for the key", () => {
        expect(wayPressed(false, "link")).toBe("key");
    });
    it("in the sign-in page's own words: \"Other options\"", () => {
        expect(offered(false).link).toBe(KEY_WORDS.link);
    });
});
