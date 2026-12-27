// WHICH APPS ARE ENTERED AS THE ACCOUNT IN FRONT WITHOUT THE PERSON CHOOSING (device.ts `accountFor`): the dock, by
// the list in device.ts, and no other. Any other app is entered as nobody until the person has chosen an account
// for it: an app must not learn of an account the visitor uses elsewhere without the visitor's word.
//
// Every assertion names the fault that turns it red (FAULT).
import { beforeEach, describe, expect, it } from "vitest";

import { accountFor } from "./device";

/** This browser's record: two accounts, alice in front, both keys held, and no account chosen for any app. */
const RECORD = { accounts: [{ name: "bob" }, { name: "alice" }], current: "alice" };

describe("the account an app is entered as while none was chosen for it", () => {
    beforeEach(() => {
        window.localStorage.clear();
        window.localStorage.setItem("psibase.accounts.v1", JSON.stringify(RECORD));
    });

    it("THE DOCK IS ENTERED AS THE ACCOUNT IN FRONT", () => {
        // FAULT (the list of such apps emptied): red here.
        expect(accountFor("home")).toBe("alice");
    });

    it("NO OTHER APP IS: `www` AND `tokens`, WHICH THE LIST ONCE HELD, ARE ENTERED AS NOBODY UNTIL THE PERSON CHOOSES, AS `shop` IS", () => {
        // FAULT (every app entered as the account in front): red here at `shop`. FAULT (`www` or `tokens` back in the list): red here at that name.
        for (const app of ["shop", "www", "tokens"]) expect(accountFor(app), app).toBeUndefined();
    });
});
