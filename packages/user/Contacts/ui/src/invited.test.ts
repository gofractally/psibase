import { afterEach, describe, expect, it, vi } from "vitest";

import { invitedBy } from "./invited";

describe("who invited an account", () => {
    afterEach(() => vi.unstubAllGlobals());
    // The record as the invite service gives it to who is not the inviter: it names no account
    // (gofractally/psibase#2532). Whether the invite made THIS account is the plugin's word (`made_by_invite`).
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
    it("is the payer of a used invite the plugin says made this account (fault caught: the plugin is not asked, or about another invite)", async () => {
        const asked = answering({ giftInvite: record });
        const { ids, made } = plugin(true);
        expect(await invitedBy("dan", "7", "sat", made)).toEqual({ inviter: "dan", fuel: "100 psi", gift: "100 psi", favor: "200 PSI" });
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
});
