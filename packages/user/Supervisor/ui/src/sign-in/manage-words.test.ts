// What the accounts screen says of every account (manage-words.ts): right for an account signed in with a passkey and
// for one signed in with a key in its place, so no passkey is named.
import { describe, expect, it } from "vitest";

import { accountsLede, signedOutOthers } from "./manage-words";

describe("what the accounts screen says of every account: no passkey is named", () => {
    it('the line under "Your accounts": each account has its own keys, and nothing about what made them', () => {
        // FAULT: the old words back ("Each account has its own keys, all made by your passkey.").
        expect(accountsLede(2)).not.toMatch(/passkey/i);
        // FAULT: the sentence says something else of the keys.
        expect(accountsLede(1)).toBe("Each account has its own keys.");
    });
    it("a browser with no account is told so, and not about keys", () => {
        // FAULT: the number of accounts is not looked at.
        expect(accountsLede(0)).toBe("This browser has no accounts yet.");
    });
    it("after the signing key was replaced: the other devices get the new key the next time they sign in, whatever they sign in with", () => {
        // FAULT: the old words back ("... the next time they sign in with your passkey.").
        expect(signedOutOthers("alice")).not.toMatch(/passkey/i);
        // FAULT: the account is not named.
        expect(signedOutOthers("alice")).toBe("Other devices can no longer sign as alice. They get the new key the next time they sign in.");
    });
});
