// What the vault's entering page asks of the passkey page (enter/passkey-visit.ts; gofractally/psibase#3310, #3314):
// for an account that signs in with its secret key, by the sign-in page's word or by this vault's own record, the
// key, and no passkey is named by the id the vault is kept under (it stands in for one, and no device has a passkey
// of that id).
import { describe, expect, it } from "vitest";

import { passkeyVisit } from "./passkey-visit";

const BACK = "https://vault.net.test/grant.html?account=kay&tried=1";
/** The id the account's vault was made with. */
const ID = new TextEncoder().encode("the-vault's-id");
const ID_TEXT = Buffer.from(ID).toString("base64url");
/** A vault made with a passkey, and one last opened with the account's secret key. */
const BY_PASSKEY = { wrappers: [{ credentialId: ID }] };
const BY_KEY = { wrappers: [{ credentialId: ID }], byKey: true as const };

describe("the entering page's visit to the passkey page", () => {
    it("the passkey the vault was made with is asked for by its id the first time, as before", () => {
        expect(passkeyVisit(BACK, { record: BY_PASSKEY, tried: false, other: null })).toEqual({ do: "get", return: BACK, credential: ID_TEXT });
    });
    it("and any passkey of this site the next time, as before", () => {
        expect(passkeyVisit(BACK, { record: BY_PASSKEY, tried: true, other: null })).toEqual({ do: "get", return: BACK });
    });
    it("AN ACCOUNT THE SIGN-IN PAGE SAYS SIGNS IN WITH ITS SECRET KEY: the key is asked for, and NO id is named", () => {
        expect(passkeyVisit(BACK, { record: BY_PASSKEY, tried: false, other: "1" })).toEqual({ do: "get", return: BACK, other: "1" });
    });
    it("and the same on the next try", () => {
        expect(passkeyVisit(BACK, { record: BY_PASSKEY, tried: true, other: "1" })).toEqual({ do: "get", return: BACK, other: "1" });
    });
    it("NOTHING SAID, AND THE VAULT'S OWN RECORD SAYS KEY: the key is asked for, and no id is named", () => {
        expect(passkeyVisit(BACK, { record: BY_KEY, tried: false, other: null })).toEqual({ do: "get", return: BACK, other: "1" });
    });
    it("A PASSKEY PRESSED FOR AGAINST THE RECORD (`other=0`): the word goes on, and the id that only stands in for a passkey's is still not named", () => {
        expect(passkeyVisit(BACK, { record: BY_KEY, tried: false, other: "0" })).toEqual({ do: "get", return: BACK, other: "0" });
    });
    it("`other=0` for a vault made with a passkey: the word goes on, and its passkey is named as before", () => {
        expect(passkeyVisit(BACK, { record: BY_PASSKEY, tried: false, other: "0" })).toEqual({ do: "get", return: BACK, other: "0", credential: ID_TEXT });
    });
    it("A WORD THAT IS NONE OF THE THREE goes on as it came, for the passkey page to refuse, and names nothing", () => {
        expect(passkeyVisit(BACK, { record: BY_PASSKEY, tried: false, other: "2" })).toEqual({ do: "get", return: BACK, other: "2" });
    });
});
