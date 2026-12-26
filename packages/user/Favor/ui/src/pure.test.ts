// The page's own words and arithmetic, alone: figures, the wording of
// history entries, ties as people, a request's link, and the plugin's
// records as the page holds them.
import assert from "node:assert/strict";
import { test } from "node:test";

import { readRequestLink, requestLink } from "./links";
import { accountsIn, historyWith, marksOf, peopleOf } from "./people";
import { counted, entryOf, requestOf, tieOf } from "./record";
import { BTC, HOUR, INVITE_SHOWN_BY_YOU, INVITE_SHOWN_TO_YOU, JPY, PASSED_ON, PSI, RETURNED, RETURN_RECORDED, SHOWN_BY_YOU, SHOWN_TO_YOU, UNITS, USD, entry, heldEntry, heldTie, tie } from "./test/fake-plugin";
import { DEFAULT_UNIT, KIND, accountTyped, amountOf, figuresOf, flowToThemLabel, isZero, kindName, partKept, passingOf, requestLine, requestState, standingOf, tell } from "./words";

const UNWANTED = /\b(debt|owe[sd]?|iou|collect\w*|repay\w*|line of credit|credit\w*|pay\w*)\b/i;
const BY_CODE = new Map(UNITS.map((unit) => [unit.code, unit]));

test("an amount is said exactly, in the unit's own places, with the unit's letters as a label", () => {
    assert.equal(amountOf(2000000n, { letters: "PSI", places: 4 }), "200 PSI");
    assert.equal(amountOf(123456700000001n, { letters: "BTC", places: 8 }), "1,234,567.00000001 BTC");
    assert.equal(amountOf(150n, { letters: "USD", places: 2 }), "1.5 USD");
    assert.equal(amountOf(1500n, { letters: "JPY", places: 0 }), "1,500 JPY");
    assert.equal(amountOf(0n, { letters: "PSI", places: 4 }), "0 PSI");
    assert.ok(isZero(0n) && !isZero(1n));
    assert.equal(partKept(10000), "1%");
    assert.equal(partKept(2500), "0.25%");
    // What a form opens on is PSI, by its code.
    assert.equal(DEFAULT_UNIT, PSI);
});

test("what the plugin gave is held with every amount exact, from a bare number and from digits beyond what a number holds", () => {
    // A bare number, and the same as digits text: the same amount.
    const small = tieOf(tie("bob", USD, { shown_to_you: 1950, you_extend: "1950" }), counted(BY_CODE, USD));
    assert.deepEqual([small.shown_to_you, small.you_extend, small.unit, small.letters, small.places], [1950n, 1950n, 840, "USD", 2]);
    // What can flow across a tie may be more than 2^53 - 1: then it comes as its digits, and no digit is lost.
    const wide = tieOf(tie("bob", PSI, { can_flow_to_them: "18000000000000001" }), counted(BY_CODE, PSI));
    assert.equal(wide.can_flow_to_them, 18000000000000001n);
    assert.equal(figuresOf(wide).find((figure) => figure.key === "can_flow_to_them")!.value, "1,800,000,000,000.0001 PSI");
    // The other members come as they are.
    assert.deepEqual([wide.peer, wide.your_fee_ppm, wide.your_forwarding, wide.their_forwarding], ["bob", 0, true, true]);
    // What is not a whole number is refused, not read as something else (the decimal text of before).
    assert.throws(() => tieOf(tie("bob", PSI, { shown_to_you: "200.00" as never }), counted(BY_CODE, PSI)), /not a whole number/);
    const held = entryOf(entry(7, PASSED_ON, "", { id: "9007199254740993", amount: 5, earned: "2", received: 5, sent: 7, unit: BTC }), counted(BY_CODE, BTC));
    assert.deepEqual([held.id, held.kind, held.amount, held.earned, held.received, held.sent, held.letters, held.places], [9007199254740993n, 3, 5n, 2n, 5n, 7n, "BTC", 8]);
});

test("a unit the plugin's own units do not have is written by its number, in whole steps", () => {
    assert.deepEqual(counted(BY_CODE, 9999), { unit: 9999, letters: "#9999", places: 0 });
    assert.equal(amountOf(1500n, counted(BY_CODE, 9999)), "1,500 #9999");
    assert.deepEqual(counted(BY_CODE, HOUR), { unit: 1003, letters: "HOUR", places: 2 });
});

test("a request is held with its name and secret as hex in lower case, as the page shows them; no secret stays none", () => {
    const made = requestOf({ hash: "9F".repeat(32), unit: PSI, amount: 50000, expires_at: 100, from: "bob", secret: "5B".repeat(32) }, counted(BY_CODE, PSI));
    assert.deepEqual(made, { unit: 1002, letters: "PSI", places: 4, hash: "9f".repeat(32), amount: 50000n, expires_at: 100, from: "bob", secret: "5b".repeat(32) });
    assert.equal(requestOf({ hash: "9F".repeat(32), unit: PSI, amount: 0, expires_at: 100, from: "", secret: null }, counted(BY_CODE, PSI)).secret, null);
});

test("a tie's six figures are the plugin's, under the owner's words", () => {
    const t = heldTie("inviter", PSI, { shown_to_you: 2000000, you_extend: 2000000, they_extend: 2000000, can_flow_to_you: 0, can_flow_to_them: 4000000 });
    assert.deepEqual(
        figuresOf(t).map(({ key, label, value }) => `${key}|${label}|${value}`),
        [
            "shown_to_you|Favors they have shown you|200 PSI",
            "shown_by_you|Favors you have shown them|0 PSI",
            "you_extend|Good will you extend|200 PSI",
            "they_extend|Good will they extend|200 PSI",
            "can_flow_to_you|Can flow to you|0 PSI",
            "can_flow_to_them|Can flow back to @inviter|400 PSI",
        ],
    );
    // With no favor of theirs on record there is nothing to flow BACK.
    assert.equal(flowToThemLabel(heldTie("bob", PSI)), "Can flow to @bob");
    assert.match(standingOf(t), /@inviter has shown you 200 PSI of favors: return the favor when you can\./);
    assert.equal(standingOf(heldTie("bob", USD, { shown_by_you: 1950 })), "You have shown @bob 19.5 USD of favors.");
    assert.equal(standingOf(heldTie("bob", HOUR)), "Favors between you and @bob are even in HOUR.");
});

test("how favors pass through a tie is said for each side that extends good will", () => {
    assert.deepEqual(passingOf(heldTie("bob", PSI)), []);
    const said = passingOf(heldTie("bob", PSI, { you_extend: 5, they_extend: 5, your_fee_ppm: 10000, their_forwarding: false }));
    assert.equal(said[0], "Favors between others may pass through you toward @bob; you keep 1% of each.");
    assert.equal(said[1], "Favors between others do not pass through @bob toward you.");
    assert.equal(passingOf(heldTie("bob", PSI, { they_extend: 5 }))[0], "Favors between others may pass through @bob toward you; they keep nothing.");
});

test("every kind of history entry is told in favor words by its number, and an invite's is marked", () => {
    const told = (kind: number, over = {}) => tell(heldEntry(1, kind, "carol", over));
    // The seven kinds are the plugin's numbers, 1 to 7.
    assert.deepEqual(KIND, { SHOWN_TO_YOU: 1, SHOWN_BY_YOU: 2, PASSED_ON: 3, RETURN_RECORDED: 4, RETURNED: 5, INVITE_SHOWN_TO_YOU: 6, INVITE_SHOWN_BY_YOU: 7 });
    assert.equal(told(SHOWN_TO_YOU).title, "Favor @carol showed you");
    assert.equal(told(SHOWN_TO_YOU, { to: "bob" }).detail, "Recorded by you, by way of @bob");
    assert.equal(told(SHOWN_BY_YOU).title, "Favor you showed @carol");
    assert.equal(told(SHOWN_BY_YOU, { from: "bob" }).detail, "Recorded by @carol, by way of @bob");
    assert.equal(told(PASSED_ON, { peer: "", from: "alice", to: "bob", earned: 2000 }).title, "Favor passed on from @alice to @bob");
    assert.equal(told(PASSED_ON, { peer: "", from: "alice", to: "bob", earned: 2000 }).detail, "It went by way of you; you kept 0.2 PSI");
    assert.equal(told(PASSED_ON, { peer: "", from: "alice", to: "bob" }).detail, "It went by way of you; you kept nothing");
    assert.equal(told(RETURN_RECORDED).title, "@carol returned a favor");
    assert.equal(told(RETURNED).title, "You returned a favor to @carol");
    assert.deepEqual([told(INVITE_SHOWN_TO_YOU).title, told(INVITE_SHOWN_TO_YOU).mark], ["Favor @carol showed you", "Invite"]);
    assert.deepEqual([told(INVITE_SHOWN_BY_YOU).title, told(INVITE_SHOWN_BY_YOU).mark], ["Favor you showed @carol", "Invite"]);
    assert.equal(told(99).title, "Recorded with @carol");
    assert.equal(told(SHOWN_TO_YOU).amount, "200 PSI");
    assert.equal(told(SHOWN_TO_YOU, { unit: JPY, amount: 1500 }).amount, "1,500 JPY");
    for (const kind of [SHOWN_TO_YOU, SHOWN_BY_YOU, PASSED_ON, RETURN_RECORDED, RETURNED, INVITE_SHOWN_TO_YOU, INVITE_SHOWN_BY_YOU, 99]) {
        const said = told(kind, { from: "alice", to: "bob" });
        assert.doesNotMatch(`${said.title} ${said.detail}`, UNWANTED, String(kind));
    }
    // An entry is marked on the page by its kind's name; a number that is none of the seven by "OTHER".
    assert.deepEqual([1, 2, 3, 4, 5, 6, 7, 0, 99].map(kindName), ["SHOWN_TO_YOU", "SHOWN_BY_YOU", "PASSED_ON", "RETURN_RECORDED", "RETURNED", "INVITE_SHOWN_TO_YOU", "INVITE_SHOWN_BY_YOU", "OTHER", "OTHER"]);
});

test("ties become people: one row for an account, with every unit it has, by the units' letters", () => {
    const ties = [heldTie("zed", PSI, { you_extend: 3 }), heldTie("bob", PSI), heldTie("inviter", PSI, { shown_to_you: 2000000 }), heldTie("zed", HOUR, { they_extend: 1 }), heldTie("amy", USD, { shown_by_you: 2 })];
    const rows = peopleOf(ties, [heldEntry(1, INVITE_SHOWN_TO_YOU, "inviter"), heldEntry(2, INVITE_SHOWN_BY_YOU, "amy")]);
    // Who invited you first; then people with something between you, by account; then the rest.
    assert.deepEqual(rows.map((row) => row.account), ["inviter", "amy", "zed", "bob"]);
    assert.deepEqual(rows.find((row) => row.account === "zed")!.ties.map((t) => t.letters), ["HOUR", "PSI"]);
    assert.deepEqual(rows.map((row) => row.mark), ["invited-you", "you-invited", "", ""]);
    // Nobody is left out, whatever the unit: every tie is in some row.
    assert.equal(rows.reduce((n, row) => n + row.ties.length, 0), ties.length);
    assert.deepEqual(peopleOf([]), []);
});

test("the invite marks come from the history's kinds", () => {
    const marks = marksOf([heldEntry(3, SHOWN_TO_YOU, "bob"), heldEntry(2, INVITE_SHOWN_BY_YOU, "newbie"), heldEntry(1, INVITE_SHOWN_TO_YOU, "inviter")]);
    assert.deepEqual([...marks], [["newbie", "you-invited"], ["inviter", "invited-you"]]);
});

test("a person's history is the entries about them, among those read", () => {
    const all = [heldEntry(4, SHOWN_TO_YOU, "bob"), heldEntry(3, PASSED_ON, "", { from: "bob", to: "carol" }), heldEntry(2, RETURNED, "carol"), heldEntry(1, SHOWN_BY_YOU, "dave", { from: "bob" })];
    assert.deepEqual(historyWith(all, "bob").map((e) => e.id), [4n, 3n, 1n]);
    assert.deepEqual(historyWith(all, "carol").map((e) => e.id), [3n, 2n]);
    assert.deepEqual(accountsIn([heldTie("zed", PSI), heldTie("zed", HOUR)], all), ["zed", "bob", "carol", "dave"]);
});

test("a request's link says the unit by its code and the amount in whole steps, keeps its secret in the fragment in its written form, and reads back; a malformed one is nothing", () => {
    // The 32 bytes 5b...5b as a person has a request's secret (secret.ts; worked out apart from it).
    const secret = "3MmLwMwuXQDUHckDB5xd6jce19XADVqMRSUtW6YrrfnUwgaQHsA";
    const link = requestLink("http://favor.psibase.localhost:8186", { from: "alice", unit: PSI, amount: 50000n, secret });
    const url = new URL(link);
    assert.equal(url.pathname, "/");
    assert.equal(url.search, "");
    assert.equal(url.hash, `#record?from=alice&unit=1002&amount=50000&request=${secret}`);
    assert.deepEqual(readRequestLink(url.hash), { from: "alice", unit: 1002, amount: 50000n, secret });
    // Any amount: none is written, and none read is 0.
    const any = new URL(requestLink("http://x.y", { from: "alice", unit: HOUR, amount: 0n, secret }));
    assert.equal(any.hash, `#record?from=alice&unit=1003&request=${secret}`);
    assert.deepEqual(readRequestLink(any.hash), { from: "alice", unit: 1003, amount: 0n, secret });
    // No secret at all is a link too (a request for one person opens with their account alone).
    assert.equal(readRequestLink("#record?from=alice&unit=1002")!.secret, "");
    for (const bad of [
        "",
        "#other",
        "#record?from=Alice&unit=1002",
        "#record?from=alice",
        "#record?from=alice&symbol=PSI",
        "#record?from=alice&unit=PSI",
        "#record?from=alice&unit=70000",
        "#record?from=alice&unit=01002",
        "#record?from=alice&unit=1002&amount=1e3",
        "#record?from=alice&unit=1002&amount=1.5",
        "#record?from=alice&unit=1002&amount=12345678901234567",
        "#record?from=alice&unit=1002&request=short",
        // A secret is in its written form and no other: its bytes as hex digits, as a link had them before, open nothing.
        `#record?from=alice&unit=1002&request=${"5b".repeat(32)}`,
        // Nor does a private key, a text with one character wrong, or a whole code of another kind.
        "#record?from=alice&unit=1002&request=5JWXAoykx5Sc7CT7khxaRLPZ7mEovLi94Wb8enSrWgAyZnMfZEG",
        `#record?from=alice&unit=1002&request=${secret.slice(0, -1)}B`,
        "#record?from=alice&unit=1002&request=3PjbeSrobSCvoKZQA2enSPv1EttRCYCa1m3XPp7Q92QUX5YoWSH",
        // A link is made by a page: its secret is the text exactly, with nothing at its ends (a person's paste may have).
        `#record?from=alice&unit=1002&request=%20${secret}`,
        `#record?from=alice&unit=1002&request=${secret}%0A`,
    ])
        assert.equal(readRequestLink(bad), null, bad);
    assert.equal(readRequestLink("#record?from=alice&unit=65535&amount=9000000000000000")!.amount, 9000000000000000n);
});

test("a request says what it is for and whether it can still be used", () => {
    assert.equal(requestLine({ amount: 0n, letters: "PSI", places: 4, from: "" }), "Any amount in PSI · for whoever holds its secret");
    assert.equal(requestLine({ amount: 500n, letters: "HOUR", places: 2, from: "bob" }), "5 HOUR · for @bob");
    assert.equal(requestState({ expires_at: 100 }, 50), "open");
    assert.equal(requestState({ expires_at: 100 }, 100), "ended");
});

test("an account's name is taken as a person types it", () => {
    assert.equal(accountTyped(" @Alice "), "alice");
    assert.equal(accountTyped("bob"), "bob");
});
