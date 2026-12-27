// What the accounts screen says of every account (manage-words.ts): right for an account signed in with a passkey and
// for one signed in with a key in its place, so no passkey is named.
import { describe, expect, it } from "vitest";

import { CONFIRM_TITLE, accountsLede, logInAgainLink, notTheOwner, removedHere, signedOutOthers } from "./manage-words";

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

describe("before an owner's action: the person confirms on the vault's page, and this page names neither a passkey nor a key", () => {
    it("the title while they are asked", () => {
        // FAULT: the old words back ("Confirm with your passkey").
        expect(CONFIRM_TITLE).not.toMatch(/passkey|key/i);
        // FAULT: the title says something else.
        expect(CONFIRM_TITLE).toBe("Confirm it is you");
    });
    it("what they confirmed with is not the account's owner: said of that, with the account's name", () => {
        // FAULT: the old words back ("This passkey does not hold the owner key of ...").
        expect(notTheOwner("alice")).not.toMatch(/passkey/i);
        // FAULT: the account is not named.
        expect(notTheOwner("alice")).toBe("What you confirmed with does not hold the owner key of alice. Whoever holds it makes this change.");
    });
});

describe("an account was removed from this browser: what brings it back, by how it was held here", () => {
    it("on a key brought in from a key file: its key file, and not the passkey", () => {
        // FAULT: how the account was held is not looked at (it is told what every other account is).
        expect(removedHere("alice", true)).toBe("alice is no longer on this browser. Its key file brings it back; your passkey cannot.");
    });
    it("any other account: signing in again, whatever it is signed in with", () => {
        // FAULT: the old words back ("Your passkey can bring it back."); or it is told what the account on a key file is.
        expect(removedHere("alice", false)).not.toMatch(/passkey/i);
        // FAULT: the sentence says something else of the way back.
        expect(removedHere("alice", false)).toBe("alice is no longer on this browser. Signing in again brings it back.");
    });
});

// (gofractally/psibase#3409: the log-in that link leads to opens the form for a key file, for an account whose key was
// brought in from one (main.ts `toKeyFile`), and asks for the secret key of an account that signs in here with it. The
// link says "passkey" of neither.)
describe('the link under "the keys were replaced on another device": it names the log-in it leads to, by the account\'s way back in here', () => {
    it("ON A KEY BROUGHT IN FROM A KEY FILE: its key file", () => {
        // FAULT: the key-file kind is not looked at (the link says "passkey" of an account that has none).
        expect(logInAgainLink("alice", "key-file")).toBe("Log in to alice with its key file");
    });
    it("AN ACCOUNT THAT SIGNS IN HERE WITH ITS SECRET KEY: its secret key", () => {
        // FAULT: the secret-key kind is not looked at (the link says "passkey" of an account that is asked for its key).
        expect(logInAgainLink("alice", "key")).toBe("Log in to alice with its secret key");
    });
    it("a passkey account: its passkey, word for word what the link said", () => {
        // FAULT: every account is told what the account on a secret key, or on a key file, is.
        expect(logInAgainLink("alice", "passkey")).toBe("Log in to alice with its passkey");
    });
    it("an account of which nothing is noted here: its passkey, as the log-in then asks", () => {
        // FAULT: what is not known is told a key (its secret key, or a key file).
        expect(logInAgainLink("alice", "unknown")).toBe("Log in to alice with its passkey");
    });
});
