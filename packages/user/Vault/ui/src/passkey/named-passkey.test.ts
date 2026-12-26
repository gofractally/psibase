import { describe, expect, it } from "vitest";

import { namedPasskey } from "./named-passkey";

const ID = new Uint8Array([1, 2, 3]);
const made = (...ids: Uint8Array[]) => ({ wrappers: ids.map((credentialId) => ({ credentialId })) });

describe("which passkey the device is asked for by its id, on the vault's pages that open an account's vault (`namedPasskey`)", () => {
    it("the one the vault was made with, where a passkey is asked for: as before", () => {
        expect(namedPasskey(made(ID), "passkey")).toBe(ID);
    });
    it("NONE where the key is asked for: that id may only stand in for a passkey's", () => {
        expect(namedPasskey(made(ID), "key")).toBeUndefined();
    });
    it("NONE WHERE THE VAULT'S RECORD SAYS KEY, even where the person pressed for a passkey: no device has one of that id", () => {
        expect(namedPasskey({ ...made(ID), byKey: true }, "passkey")).toBeUndefined();
    });
    it("none where the vault is wrapped for more than one, as before", () => {
        expect(namedPasskey(made(ID, new Uint8Array([4])), "passkey")).toBeUndefined();
    });
    it("none where there is no vault here, as before", () => {
        expect(namedPasskey(undefined, "passkey")).toBeUndefined();
    });
});
