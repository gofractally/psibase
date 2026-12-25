import { describe, expect, it } from "vitest";

import { accountName, accountNumber } from "../../../../../shared-ui/lib/account-codec.ts";
import { partnerNameFor, sameAccount } from "./same-account";

/** What a service that holds the account as its number writes for it. */
const asAService = (name: string) => accountName(accountNumber(name));

// Two names with NO SHORT NUMBER (each is a hash of itself, and a service writes `#` and thirteen letters for it),
// and two that their numbers spell.
const LONG = "maqgdcuq1";
const LONG_TOO = "prnvdnwx1";
const SHORT = "alice";
const SHORT_TOO = "signupsvc";
// (The names are of the kinds they are taken for, or nothing below says what it is meant to: no test, a condition
// of all of them.)
if (asAService(LONG) !== "#ivuwagfzwz7ya" || !/^#[a-z2-7]{13}$/.test(asAService(LONG_TOO)) || asAService(LONG_TOO) === asAService(LONG) || asAService(SHORT) !== SHORT || asAService(SHORT_TOO) !== SHORT_TOO)
    throw new Error("the names of this file are no longer of the kinds its tests take them for");

describe("two texts that are to say one account (gofractally/psibase#2718)", () => {
    it("THE GRANT IS FOR THE NAME TYPED: the sign-up service says whose recovery it granted by the account's number, and for a name with no short number that text is not the name", () => {
        expect(sameAccount(asAService(LONG), LONG)).toBe(true);
        expect(sameAccount(LONG, asAService(LONG))).toBe(true);
        // (Either way of writing it, twice, and a name its number spells: one account each.)
        expect(sameAccount(asAService(LONG), asAService(LONG))).toBe(true);
        expect(sameAccount(LONG, LONG)).toBe(true);
        expect(sameAccount(asAService(SHORT), SHORT)).toBe(true);
    });

    it("ANOTHER ACCOUNT'S GRANT IS NOT THIS ONE'S, however either is written", () => {
        expect(sameAccount(asAService(LONG_TOO), LONG)).toBe(false);
        expect(sameAccount(asAService(LONG_TOO), asAService(LONG))).toBe(false);
        expect(sameAccount(LONG_TOO, LONG)).toBe(false);
        expect(sameAccount(SHORT, LONG)).toBe(false);
        expect(sameAccount(asAService(LONG), SHORT)).toBe(false);
        expect(sameAccount(SHORT, SHORT_TOO)).toBe(false);
        // (A further account of the same name is another account.)
        expect(sameAccount(`${SHORT}+1`, SHORT)).toBe(false);
        expect(sameAccount(`${asAService(LONG)}+1`, LONG)).toBe(false);
    });

    it("NOTHING GIVEN IS NO ACCOUNT: no grant, no partner, no sponsor, on either side or on both, is never the same as anything", () => {
        for (const none of [undefined, null, ""]) {
            expect(sameAccount(none, LONG)).toBe(false);
            expect(sameAccount(asAService(LONG), none)).toBe(false);
            expect(sameAccount(none, SHORT)).toBe(false);
            for (const other of [undefined, null, ""]) expect(sameAccount(none, other)).toBe(false);
        }
    });

    it("A TEXT THAT SAYS NO ACCOUNT is not the same as anything, itself included", () => {
        for (const text of ["Not A Name", "#", "#ivuwagfzwz7y", "a".repeat(40), " "]) {
            expect(sameAccount(text, text)).toBe(false);
            expect(sameAccount(text, LONG)).toBe(false);
            expect(sameAccount(SHORT, text)).toBe(false);
        }
    });
});

describe("what a recovery partner is called in a sentence", () => {
    it("an account with no partner has none", () => {
        expect(partnerNameFor(undefined, SHORT_TOO)).toBe("none");
        expect(partnerNameFor("", SHORT_TOO)).toBe("none");
        expect(partnerNameFor(null, undefined)).toBe("none");
    });

    it("the network's sign-up service is said to be that, written by the key service as the sign-up service writes itself or not", () => {
        expect(partnerNameFor(SHORT_TOO, SHORT_TOO)).toBe("signupsvc (this network's sign-up service)");
        expect(partnerNameFor(asAService(LONG), LONG)).toBe(`${asAService(LONG)} (this network's sign-up service)`);
    });

    it("any other partner is called what the key service calls it, and is not the sign-up service; nor is anybody where the network has none", () => {
        expect(partnerNameFor(SHORT, SHORT_TOO)).toBe("alice");
        expect(partnerNameFor(asAService(LONG_TOO), LONG)).toBe(asAService(LONG_TOO));
        expect(partnerNameFor(SHORT, undefined)).toBe("alice");
        expect(partnerNameFor(SHORT, null)).toBe("alice");
    });
});
