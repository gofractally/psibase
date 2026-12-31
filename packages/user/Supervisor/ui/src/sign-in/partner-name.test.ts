// What an account's recovery partner is called in a sentence (partner-name.ts; gofractally/psibase#2718). The partner
// is the key service's text and the sign-up service names itself in its own. A name with no short number is written,
// by a service that holds the account as its number, as `#` and thirteen letters: two texts of one account.
import { describe, expect, it } from "vitest";

import { accountName, accountNumber } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import { partnerNameFor } from "./partner-name";

const LONG = "zzyzx-quartz-vortex-9917";
const LONG_TEXT = accountName(accountNumber(LONG));

describe("what an account's recovery partner is called in a sentence", () => {
    it("an account with no partner has none", () => {
        // FAULT: a partner that is not given is called by its text.
        for (const none of [undefined, null, ""]) expect(partnerNameFor(none, "signupsvc"), String(none)).toBe("none");
    });
    it("THE NETWORK'S SIGN-UP SERVICE IS SAID TO BE THAT, whichever way each of the two services writes it", () => {
        expect(LONG_TEXT).toMatch(/^#[a-z2-7]{13}$/);
        // FAULT: the sign-up service is not looked at.
        expect(partnerNameFor("signupsvc", "signupsvc")).toBe("signupsvc (this network's sign-up service)");
        // FAULT: the two are compared as text (a sign-up service whose name has no short number is never the partner).
        expect(partnerNameFor(LONG_TEXT, LONG)).toBe(`${LONG_TEXT} (this network's sign-up service)`);
        expect(partnerNameFor(LONG, LONG_TEXT)).toBe(`${LONG} (this network's sign-up service)`);
    });
    it("any other partner is called what the key service calls it, and nobody is the sign-up service where the network has none", () => {
        // FAULT: every partner is said to be the sign-up service.
        expect(partnerNameFor("alice", "signupsvc")).toBe("alice");
        expect(partnerNameFor(LONG_TEXT, "signupsvc")).toBe(LONG_TEXT);
        // FAULT: a network with no sign-up service is taken for one that is the partner.
        for (const none of [undefined, null, ""]) expect(partnerNameFor("alice", none), String(none)).toBe("alice");
    });
});
