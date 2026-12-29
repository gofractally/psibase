// WHAT THE FIRST SCREEN SAYS OF A PASSKEY THAT DID NOT OPEN THE ACCOUNT NAMED (not-opened.ts): each sentence in its
// case and in none of its neighbours'. The labels are made as the Vault makes them (passkey/labels.ts `userIdFor`)
// and read as the page reads them (`accountOfUserId`).
import { describe, expect, it } from "vitest";

import { accountOfUserId, userIdFor } from "../../../../Vault/ui/src/passkey/labels";
import { notOpenedNotice, ownPasskeyOfName } from "./not-opened";

/** The chain at this address now, and the one that was here before (64 hex letters each). */
const HERE = "c0".repeat(32);
const BEFORE = "5e".repeat(32);

/** What the page reads of a passkey made for `account` on `chain` (`fresh`: one made later, to take the account over). */
const label = (account: string, chain: string, fresh = false) => accountOfUserId(userIdFor(account, chain, fresh), HERE);

const BEFORE_WORDS = "That passkey was made for alice on the network that was at this address before; it does not open alice on this one. If you have a newer passkey for alice, choose that one.";
const PLAIN_WORDS = "alice is taken, and this passkey does not control it.";

describe("a passkey that did not open the account named", () => {
    it("MADE FOR THIS NAME ON THE NETWORK THAT WAS AT THIS ADDRESS BEFORE: said as that, whether it was the name's own or one made to take it over", () => {
        // FAULT (the case left out, as it was): red here, the plain sentence.
        expect(notOpenedNotice("alice", label("alice", BEFORE))).toBe(BEFORE_WORDS);
        expect(notOpenedNotice("alice", label("alice", BEFORE, true))).toBe(BEFORE_WORDS);
    });
    it("IT IS NEVER THE PASSKEY THAT IS REMOVED: one whose label names another chain may open another account here", () => {
        // FAULT (the removal decided by the name alone, whatever the chain): red here.
        expect(ownPasskeyOfName("alice", label("alice", BEFORE))).toBe(false);
        // (The one that is: made for this name at sign-up, on this chain. Not one made later to take the account over, nor another name's.)
        expect(ownPasskeyOfName("alice", label("alice", HERE))).toBe(true);
        expect(ownPasskeyOfName("alice", label("alice", HERE, true))).toBe(false);
        expect(ownPasskeyOfName("alice", label("bob", HERE))).toBe(false);
        expect(ownPasskeyOfName("alice", undefined)).toBe(false);
    });
    it("made for ANOTHER name on this chain: whose it is, and which one to choose", () => {
        // FAULT (the old network's sentence said of every passkey with a label): red here.
        expect(notOpenedNotice("alice", label("bob", HERE))).toBe("That is the passkey for bob. Choose the one named alice.");
    });
    it("NO LABEL, or one that does not parse: the plain sentence", () => {
        expect(label("alice", "not a chain id")).toBeUndefined();
        // FAULT (a passkey with no label taken as one of the network before): red at each.
        expect(notOpenedNotice("alice", undefined)).toBe(PLAIN_WORDS);
        expect(notOpenedNotice("alice", accountOfUserId(new TextEncoder().encode("alice"), HERE))).toBe(PLAIN_WORDS);
        expect(notOpenedNotice("alice", accountOfUserId(undefined, HERE))).toBe(PLAIN_WORDS);
    });
    it("another name on another chain, and this name on this chain (the account's record not in hand): the plain sentence", () => {
        // FAULT (another chain alone, whatever the name, is the old network's case): red here.
        expect(notOpenedNotice("alice", label("bob", BEFORE))).toBe(PLAIN_WORDS);
        // FAULT (the name alone, whatever the chain, is the old network's case): red here.
        expect(notOpenedNotice("alice", label("alice", HERE))).toBe(PLAIN_WORDS);
    });
});
