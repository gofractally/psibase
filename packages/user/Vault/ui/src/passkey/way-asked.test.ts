import { describe, expect, it } from "vitest";

import { wayAsked } from "./way-asked";

describe("which of the two a visit asks for first (`wayAsked`): the sender's word, and this vault's own record where nothing was said", () => {
    it("`other=1`: the key, whatever the vault's record says", () => {
        expect([wayAsked("1", undefined), wayAsked("1", {})]).toEqual(["key", "key"]);
    });
    it("`other=0`: a passkey, pressed for, EVEN WHERE THE VAULT'S RECORD SAYS KEY", () => {
        expect(wayAsked("0", { byKey: true })).toBe("passkey");
    });
    it("NOTHING SAID, and the vault was last opened with the account's secret key: the key", () => {
        expect(wayAsked(null, { byKey: true })).toBe("key");
    });
    it("nothing said, and a vault with no mark, or no vault here: a passkey, as ever", () => {
        expect([wayAsked(null, {}), wayAsked(null, undefined)]).toEqual(["passkey", "passkey"]);
    });
    it("ANY OTHER WORD is refused: it is not read as one of the three", () => {
        expect(["", "2", "true", "01", "1 "].map((other) => wayAsked(other, { byKey: true }))).toEqual([undefined, undefined, undefined, undefined, undefined]);
    });
});
