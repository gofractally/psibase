import { afterEach, describe, expect, it, vi } from "vitest";

import { amountOf, bornOut, invitedBy } from "./invited";

describe("who invited an account", () => {
    afterEach(() => vi.unstubAllGlobals());
    // The record as the invite service gives it to who is not the inviter: it names no account
    // (gofractally/psibase#2532). Whether the invite made THIS account is the invite plugin's word (`made_me`), asked by the dock.
    const record = { state: "used", inviter: "dan", fuel: "100.0000", gift: "100.0000", favor: "200.00000000", favorSymbol: "PSI", label: "psi" };
    /** The invite service's answer to the page's own request; what was asked is kept. */
    const answering = (data: unknown) => {
        const asked: string[] = [];
        vi.stubGlobal("fetch", async (_url: string, init: { body: string }) => {
            asked.push(init.body);
            return { ok: true, json: async () => ({ data }) };
        });
        return asked;
    };
    /** The plugin, which says `word` of every invite; the ids it was asked about are kept. */
    const plugin = (word: boolean | Error) => {
        const ids: number[] = [];
        const made = async (id: number) => {
            ids.push(id);
            if (word instanceof Error) throw word;
            return word;
        };
        return { ids, made };
    };
    it("says when a HOST's sign-up made the invite, by the record's own word and nothing else (fault caught: the record's fromHost is not asked for, or not passed on)", async () => {
        const asked = answering({ giftInvite: { ...record, inviter: "signupsvc", favor: "0.00000000", fromHost: true } });
        expect((await invitedBy("signupsvc", "7", "sat", plugin(true).made))?.fromHost).toBe(true);
        expect(/giftInvite\(id: 7\) \{([^}]*)\}/.exec(asked[0])![1].split(/\s+/)).toContain("fromHost");
        for (const word of [undefined, null, "true", 1, false]) {
            answering({ giftInvite: { ...record, fromHost: word } });
            expect((await invitedBy("dan", "7", "sat", plugin(true).made))?.fromHost).toBe(false);
        }
    });
    it("is the payer of a used invite the plugin says made this account (fault caught: the plugin is not asked, or about another invite)", async () => {
        const asked = answering({ giftInvite: record });
        const { ids, made } = plugin(true);
        expect(await invitedBy("dan", "7", "sat", made)).toEqual({ inviter: "dan", fuel: "100 psi", gift: "100 psi", favor: "200 PSI", fromHost: false });
        expect(ids).toEqual([7]);
        expect(asked.length).toEqual(1);
    });
    it("asks the node for the invite's terms only: not which account it made, and not `made` (fault caught: the question still goes through this page's host, where it is answered false)", async () => {
        const asked = answering({ giftInvite: record, made: true });
        await invitedBy("dan", "7", "sat", plugin(true).made);
        expect(/giftInvite\(id: 7\) \{[^}]*\}/.test(asked[0])).toBe(true);
        expect(!/giftInvite\(id: 7\) \{([^}]*)\}/.exec(asked[0])![1].split(/\s+/).includes("account")).toBe(true);
        expect(!asked[0].includes("made")).toBe(true);
    });
    it("is nobody when the plugin says the invite did not make this account, or cannot say, whatever the node says (fault caught: the node's answer is believed in the plugin's place)", async () => {
        answering({ giftInvite: { ...record, account: "sat" }, made: true });
        expect(await invitedBy("dan", "7", "sat", plugin(false).made)).toEqual(undefined);
        expect(await invitedBy("dan", "7", "sat", plugin(new Error("no invite app")).made)).toEqual(undefined);
    });
    it("takes nothing but the plugin's `true` for a yes (fault caught: an answer that is not false is taken as true, as nobody signed in or an app that answers something else would give)", async () => {
        answering({ giftInvite: record });
        for (const word of [undefined, null, "true", 1, {}, []]) expect(await invitedBy("dan", "7", "sat", plugin(word as unknown as boolean).made)).toEqual(undefined);
    });
    it("is nobody when the invite is another's or unused, though it made this account", async () => {
        answering({ giftInvite: record });
        expect(await invitedBy("eve", "7", "sat", plugin(true).made)).toEqual(undefined);
        answering({ giftInvite: { ...record, state: "open" } });
        expect(await invitedBy("dan", "7", "sat", plugin(true).made)).toEqual(undefined);
        answering({ giftInvite: null });
        expect(await invitedBy("dan", "7", "sat", plugin(true).made)).toEqual(undefined);
    });
    it("asks nothing with a name or an id that is none", async () => {
        const asked = answering({ giftInvite: record });
        const { ids, made } = plugin(true);
        expect(await invitedBy("dan", "7", 'sat") { x }', made)).toEqual(undefined);
        expect(await invitedBy("dan", "7 } x {", "sat", made)).toEqual(undefined);
        expect(asked.length).toEqual(0);
        expect(ids).toEqual([]);
    });
    it("holds the record to the claim: used, made this account, paid for by the one named", () => {
        expect(bornOut(record, true, "dan", "sat")).toBe(true);
        expect(bornOut(record, true, "eve", "sat")).toBe(false);
        expect(bornOut(record, false, "dan", "sat")).toBe(false);
        expect(bornOut(record, null, "dan", "sat")).toBe(false);
        expect(bornOut(record, undefined, "dan", "sat")).toBe(false);
        // (Anything but the word true: a plugin's answer is not taken for yes because it is something.)
        expect(bornOut(record, "yes" as unknown as boolean, "dan", "sat")).toBe(false);
        expect(bornOut({ ...record, state: "open" }, true, "dan", "sat")).toBe(false);
        expect(bornOut({ ...record, state: "used" }, true, "dan", "")).toBe(false);
        expect(bornOut(null, true, "dan", "sat")).toBe(false);
        expect(bornOut({ ...record, inviter: "sat" }, true, "sat", "sat")).toBe(false);
    });
    it("writes an amount without the zeros after it", () => {
        expect(amountOf("100.0000", "psi")).toBe("100 psi");
        expect(amountOf("200.00000000", "psi")).toBe("200 psi");
        expect(amountOf("1.0225", "psi")).toBe("1.0225 psi");
        expect(amountOf("100", "psi")).toBe("100 psi");
        expect(amountOf("", "psi")).toBe("");
    });
});
