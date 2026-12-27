import { describe, expect, it } from "vitest";

import { fromHex } from "../../../../../../external/psio/js/src/hex";
import { record, u64, utf8 } from "../../../../../../external/psio/js/src/types";
import { sharedTables, validateSharedRow } from "./device-policy";

const key = fromHex("626F620000");
const value = fromHex("14000000140000001700000024000000B39B306B00000000626F62426F622066726F6D20776F726B416C69636527732070726976617465206E6F7465");
const valid = (key: Uint8Array, value: Uint8Array | null) => validateSharedRow("contacts", "Contact", key, value);

describe("trusted shared table policy", () => {
    it("accepts a real Contacts plugin write and an erasure only at the corresponding key", () => {
        expect(sharedTables).toEqual({ contacts: ["Contact"] });
        expect(valid(key, value)).toBe(true);
        expect(valid(key, null)).toBe(true);
        expect(valid(utf8.encodeKey("alice"), value)).toBe(false);
        expect(valid(utf8.encodeKey("Not an account"), null)).toBe(false);
        expect(valid(key.subarray(0, 3), null)).toBe(false);
        expect(valid(key, value.subarray(0, 10))).toBe(false);
        expect(validateSharedRow("contacts", "Permission", key, value)).toBe(false);
        expect(validateSharedRow("mail", "Contact", key, value)).toBe(false);
    });
    it("counts characters and rejects invalid nicknames and notes", () => {
        const row = record("Kept", { account: utf8, nickname: utf8, note: utf8, added_at: u64 });
        const contact = (nickname: string, note = "") =>
            row.encodeChecked({ account: "bob", nickname, note, added_at: 0n });
        expect(valid(key, contact("🌱".repeat(40), "🌱".repeat(280)))).toBe(true);
        for (const nickname of ["🌱".repeat(41), "Bob", " Bob", "User\nName", "User\u0085Name"])
            expect(valid(key, contact(nickname))).toBe(false);
        expect(valid(key, contact("", "a".repeat(281)))).toBe(false);
    });
});
