import { afterEach, describe, expect, it, vi } from "vitest";

import { amountOf, bornOut, invitedBy } from "./invited";

describe("who invited an account", () => {
    // The record as the invite service gives it to who is not the inviter: it names no account
    // (gofractally/psibase#2532). Whether the invite made THIS account is the service's `made`.
    const record = { state: "used", inviter: "dan", fuel: "100.0000", gift: "100.0000", favor: "200.00000000", favorSymbol: "PSI", label: "PSI" };
    it("is the payer of a used invite that made this account", () => {
        expect(bornOut(record, true, "dan", "sat")).toBe(true);
    });
    it("is nobody when the invite is another's, is unused, or made another account", () => {
        expect(bornOut(record, true, "eve", "sat")).toBe(false);
        expect(bornOut(record, false, "dan", "eve")).toBe(false);
        expect(bornOut(record, null, "dan", "sat")).toBe(false);
        expect(bornOut(record, undefined, "dan", "sat")).toBe(false);
        expect(bornOut({ ...record, state: "open" }, false, "dan", "sat")).toBe(false);
        expect(bornOut({ ...record, state: "open" }, true, "dan", "sat")).toBe(false);
        expect(bornOut({ ...record, state: "open" }, true, "dan", "")).toBe(false);
        expect(bornOut(null, true, "dan", "sat")).toBe(false);
        expect(bornOut({ ...record, inviter: "sat" }, true, "sat", "sat")).toBe(false);
    });
    describe("as the account asks the invite service", () => {
        afterEach(() => vi.unstubAllGlobals());
        /** The service's answer to one query; what was asked is kept. */
        const answering = (data: unknown) => {
            const asked: string[] = [];
            vi.stubGlobal("fetch", async (_url: string, init: { body: string }) => {
                asked.push(init.body);
                return { ok: true, json: async () => ({ data }) };
            });
            return asked;
        };
        it("asks whether the invite made the account it names, and not which account the invite made", async () => {
            const asked = answering({ giftInvite: record, made: true });
            expect(await invitedBy("dan", "7", "sat")).toEqual({ inviter: "dan", fuel: "100 PSI", gift: "100 PSI", favor: "200 PSI" });
            expect(asked).toHaveLength(1);
            expect(asked[0]).toContain('made(id: 7, account: "sat")');
            expect(asked[0]).toMatch(/giftInvite\(id: 7\) \{[^}]*\}/);
            expect(/giftInvite\(id: 7\) \{([^}]*)\}/.exec(asked[0])?.[1].split(/\s+/)).not.toContain("account");
        });
        it("is nobody when the invite did not make the account, whatever the record says", async () => {
            answering({ giftInvite: record, made: false });
            expect(await invitedBy("dan", "7", "sat")).toBeUndefined();
            answering({ giftInvite: { ...record, account: "sat" } });
            expect(await invitedBy("dan", "7", "sat")).toBeUndefined();
        });
        it("asks nothing with a name that is no account's", async () => {
            const asked = answering({ giftInvite: record, made: true });
            expect(await invitedBy("dan", "7", 'sat") { x }')).toBeUndefined();
            expect(asked).toHaveLength(0);
        });
    });
    it("writes an amount without the zeros after it", () => {
        expect(amountOf("100.0000", "PSI")).toBe("100 PSI");
        expect(amountOf("200.00000000", "PSI")).toBe("200 PSI");
        expect(amountOf("1.0225", "PSI")).toBe("1.0225 PSI");
        expect(amountOf("100", "PSI")).toBe("100 PSI");
        expect(amountOf("", "PSI")).toBe("");
    });
});
