// What the vault's entering page asks of the passkey page (enter/passkey-visit.ts; gofractally/psibase#3310): for an
// account the sign-in page says signs in with its secret key, the key, and no passkey is named by the id the vault
// was made with (it stands in for one, and no device has a passkey of that id).
import { describe, expect, it } from "vitest";

import { passkeyVisit } from "./passkey-visit";

const BACK = "https://vault.net.test/grant.html?account=kay&tried=1";
/** The id the account's vault was made with. */
const ID = new TextEncoder().encode("the-vault's-id");
const ID_TEXT = Buffer.from(ID).toString("base64url");

describe("the entering page's visit to the passkey page", () => {
    it("the passkey the vault was made with is asked for by its id the first time, as before", () => {
        expect(passkeyVisit(BACK, { known: ID, tried: false, other: false })).toEqual({ do: "get", return: BACK, credential: ID_TEXT });
    });
    it("and any passkey of this site the next time, as before", () => {
        expect(passkeyVisit(BACK, { known: ID, tried: true, other: false })).toEqual({ do: "get", return: BACK });
    });
    it("AN ACCOUNT THE SIGN-IN PAGE SAYS SIGNS IN WITH ITS SECRET KEY: the key is asked for, and NO id is named", () => {
        expect(passkeyVisit(BACK, { known: ID, tried: false, other: true })).toEqual({ do: "get", return: BACK, other: "1" });
    });
    it("and the same on the next try", () => {
        expect(passkeyVisit(BACK, { known: ID, tried: true, other: true })).toEqual({ do: "get", return: BACK, other: "1" });
    });
});
