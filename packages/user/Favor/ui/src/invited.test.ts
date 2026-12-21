// Who invited the account, as the welcome page finds out: the invite's terms from the node, and whether it
// made this account from the plugin.
import assert from "node:assert/strict";
import { afterEach, test } from "node:test";

import { favorOf, invitedBy } from "./invited";

const realFetch = globalThis.fetch;
afterEach(() => {
    globalThis.fetch = realFetch;
});
// The record as the invite service gives it to who is not the inviter: it names no account
// (gofractally/psibase#2532). Whether the invite made THIS account is the plugin's word (`made_by_invite`).
const record = { state: "used", inviter: "dan", fuel: "100.0000", gift: "100.0000", favor: "200.0000", favorSymbol: "PSI", label: "PSI" };
/** The invite service's answer to the page's own request; what was asked is kept. */
const answering = (data: unknown) => {
    const asked: string[] = [];
    globalThis.fetch = (async (_url: string, init: { body: string }) => {
        asked.push(init.body);
        return { ok: true, json: async () => ({ data }) };
    }) as unknown as typeof fetch;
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

test(`is the payer of a used invite the plugin says made this account (fault caught: the plugin is not asked, or about another invite)`, async () => {
    const asked = answering({ giftInvite: record });
    const { ids, made } = plugin(true);
    assert.deepEqual(await invitedBy("dan", "7", "sat", made), { inviter: "dan", fuel: "100 PSI", gift: "100 PSI", favor: "200.00 PSI" });
    assert.deepEqual(ids, [7]);
    assert.deepEqual(asked.length, 1);
});

test(`asks the node for the invite's terms only: not which account it made, and not 'made' (fault caught: the question still goes through this page's host, where it is answered false)`, async () => {
    const asked = answering({ giftInvite: record, made: true });
    await invitedBy("dan", "7", "sat", plugin(true).made);
    assert.ok(/giftInvite\(id: 7\) \{[^}]*\}/.test(asked[0]));
    assert.ok(!/giftInvite\(id: 7\) \{([^}]*)\}/.exec(asked[0])![1].split(/\s+/).includes("account"));
    assert.ok(!asked[0].includes("made"));
});

test(`is nobody when the plugin says the invite did not make this account, or cannot say, whatever the node says (fault caught: the node's answer is believed in the plugin's place)`, async () => {
    answering({ giftInvite: { ...record, account: "sat" }, made: true });
    assert.deepEqual(await invitedBy("dan", "7", "sat", plugin(false).made), undefined);
    assert.deepEqual(await invitedBy("dan", "7", "sat", plugin(new Error("no invite app")).made), undefined);
});

test(`is nobody when the invite is another's or unused, though it made this account`, async () => {
    answering({ giftInvite: record });
    assert.deepEqual(await invitedBy("eve", "7", "sat", plugin(true).made), undefined);
    answering({ giftInvite: { ...record, state: "open" } });
    assert.deepEqual(await invitedBy("dan", "7", "sat", plugin(true).made), undefined);
    answering({ giftInvite: null });
    assert.deepEqual(await invitedBy("dan", "7", "sat", plugin(true).made), undefined);
});

test(`asks nothing with a name or an id that is none`, async () => {
    const asked = answering({ giftInvite: record });
    const { ids, made } = plugin(true);
    assert.deepEqual(await invitedBy("dan", "7", 'sat") { x }', made), undefined);
    assert.deepEqual(await invitedBy("dan", "7 } x {", "sat", made), undefined);
    assert.deepEqual(asked.length, 0);
    assert.deepEqual(ids, []);
});

test(`an invite's favor is written by Favor's one rule, as the invite's own page writes it (fault caught: "200 PSI", the zeros cut)`, () => {
    // As the invite service gives it: every place of PSI (4).
    assert.equal(favorOf("200.0000", "PSI"), "200.00 PSI");
    assert.equal(favorOf("0.0000", "PSI"), "0.00 PSI");
    assert.equal(favorOf("1.2345", "PSI"), "1.2345 PSI");
    assert.equal(favorOf("1.2300", "PSI"), "1.23 PSI");
    assert.equal(favorOf("1200.5000", "PSI"), "1200.50 PSI");
    // A unit of no places is written whole; of one place, with it.
    assert.equal(favorOf("3000", "JPY"), "3000 JPY");
    assert.equal(favorOf("2.5", "X"), "2.5 X");
    // Nothing, or what is not an amount: nothing is said.
    assert.equal(favorOf("", "PSI"), "");
    assert.equal(favorOf("1,200.00", "PSI"), "");
});
