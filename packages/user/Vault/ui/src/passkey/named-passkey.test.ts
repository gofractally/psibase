import { describe, expect, it } from "vitest";

import { namedPasskey } from "./named-passkey";

const ID = new Uint8Array([1, 2, 3]);
const made = (...ids: Uint8Array[]) => ({ wrappers: ids.map((credentialId) => ({ credentialId })) });

describe("which passkey the device is asked for by its id, on the vault's pages that open an account's vault (`namedPasskey`)", () => {
    it("the one the vault was made with, as before", () => {
        expect(namedPasskey(made(ID), false)).toBe(ID);
    });
    it("NONE where whoever sent the visitor says the account's secret key is the way (`other=1`): that id stands in for a passkey's", () => {
        expect(namedPasskey(made(ID), true)).toBeUndefined();
    });
    it("none where the vault is wrapped for more than one, as before", () => {
        expect(namedPasskey(made(ID, new Uint8Array([4])), false)).toBeUndefined();
    });
    it("none where there is no vault here, as before", () => {
        expect(namedPasskey(undefined, false)).toBeUndefined();
    });
});
