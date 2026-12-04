// A passkey is made only for what Supervisor's sign-in page said it was
// sending the visitor for (intent.ts; gofractally/psibase#2390).
import { describe, expect, it } from "vitest";

import { toB64Url } from "../enter/transport";
import { intended, readIntent } from "./intent";

const note = (o: object) => toB64Url(new TextEncoder().encode(JSON.stringify(o)));

describe("the note that a passkey is to be made", () => {
    it("stands for the same thing and the same account, for two minutes, and for nothing else", () => {
        const at = 1_000_000;
        const good = readIntent(note({ v: 1, do: "create", account: "alice-name", at }));
        expect(intended(good, "create", "alice-name", at + 1000)).toBe(true);
        expect(intended(good, "create", "mallory1", at + 1000)).toBe(false);
        expect(intended(good, "signup", "alice-name", at + 1000)).toBe(false);
        expect(intended(good, "create", "alice-name", at + 120_001)).toBe(false);
        expect(intended(good, "create", "alice-name", at - 1)).toBe(false);
        expect(intended(undefined, "create", "alice-name", at)).toBe(false);
    });
    it("is nothing where it is not a note", () => {
        for (const bad of [undefined, "", "not-base64url!", note({ v: 2, do: "create", account: "a", at: 1 }), note({ v: 1, do: "create", at: 1 }), note([1])]) expect(readIntent(bad)).toBeUndefined();
    });
});
