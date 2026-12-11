// The page's own words and arithmetic, alone: figures, the wording of
// history entries, ties as people, a request's link.
import assert from "node:assert/strict";
import { test } from "node:test";

import { readRequestLink, requestLink } from "./links";
import { accountsIn, historyWith, marksOf, peopleOf } from "./people";
import { entry, tie } from "./test/fake-plugin";
import { accountTyped, amountOf, figuresOf, flowToThemLabel, isZero, partKept, passingOf, requestLine, requestState, standingOf, tell } from "./words";

const UNWANTED = /\b(debt|owe[sd]?|iou|collect\w*|repay\w*|line of credit|credit\w*|pay\w*)\b/i;

test("an amount is said exactly, with its denomination as a label", () => {
    assert.equal(amountOf("200", "PSI"), "200 PSI");
    assert.equal(amountOf("1234567.00000001", "HOURS"), "1,234,567.00000001 HOURS");
    assert.equal(amountOf("", "PSI"), "0 PSI");
    assert.ok(isZero("0") && isZero("0.00") && isZero("") && isZero(undefined) && !isZero("0.00000001"));
    assert.equal(partKept(10000), "1%");
    assert.equal(partKept(2500), "0.25%");
});

test("a tie's six figures are the plugin's, under the owner's words", () => {
    const t = tie("inviter", "PSI", { shown_to_you: "200", you_extend: "200", they_extend: "200", can_flow_to_you: "0", can_flow_to_them: "400" });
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
    assert.equal(flowToThemLabel(tie("bob", "PSI")), "Can flow to @bob");
    assert.match(standingOf(t), /@inviter has shown you 200 PSI of favors: return the favor when you can\./);
    assert.equal(standingOf(tie("bob", "HOURS")), "Favors between you and @bob are even in HOURS.");
});

test("how favors pass through a tie is said for each side that extends good will", () => {
    assert.deepEqual(passingOf(tie("bob", "PSI")), []);
    const said = passingOf(tie("bob", "PSI", { you_extend: "5", they_extend: "5", your_fee_ppm: 10000, their_forwarding: false }));
    assert.equal(said[0], "Favors between others may pass through you toward @bob; you keep 1% of each.");
    assert.equal(said[1], "Favors between others do not pass through @bob toward you.");
    assert.equal(passingOf(tie("bob", "PSI", { they_extend: "5" }))[0], "Favors between others may pass through @bob toward you; they keep nothing.");
});

test("every kind of history entry is told in favor words, and an invite's is marked", () => {
    const told = (kind: string, over = {}) => tell(entry(1, kind, "carol", over));
    assert.equal(told("SHOWN_TO_YOU").title, "Favor @carol showed you");
    assert.equal(told("SHOWN_TO_YOU", { to: "bob" }).detail, "Recorded by you, by way of @bob");
    assert.equal(told("SHOWN_BY_YOU").title, "Favor you showed @carol");
    assert.equal(told("SHOWN_BY_YOU", { from: "bob" }).detail, "Recorded by @carol, by way of @bob");
    assert.equal(told("PASSED_ON", { peer: "", from: "alice", to: "bob", earned: "0.2" }).title, "Favor passed on from @alice to @bob");
    assert.equal(told("PASSED_ON", { peer: "", from: "alice", to: "bob", earned: "0.2" }).detail, "It went by way of you; you kept 0.2 PSI");
    assert.equal(told("RETURN_RECORDED").title, "@carol returned a favor");
    assert.equal(told("RETURNED").title, "You returned a favor to @carol");
    assert.deepEqual([told("INVITE_SHOWN_TO_YOU").title, told("INVITE_SHOWN_TO_YOU").mark], ["Favor @carol showed you", "Invite"]);
    assert.deepEqual([told("INVITE_SHOWN_BY_YOU").title, told("INVITE_SHOWN_BY_YOU").mark], ["Favor you showed @carol", "Invite"]);
    assert.equal(told("SOMETHING_NEW").title, "Recorded with @carol");
    assert.equal(told("SHOWN_TO_YOU").amount, "200 PSI");
    for (const kind of ["SHOWN_TO_YOU", "SHOWN_BY_YOU", "PASSED_ON", "RETURN_RECORDED", "RETURNED", "INVITE_SHOWN_TO_YOU", "INVITE_SHOWN_BY_YOU", "OTHER"]) {
        const said = told(kind, { from: "alice", to: "bob" });
        assert.doesNotMatch(`${said.title} ${said.detail}`, UNWANTED, kind);
    }
});

test("ties become people: one row for an account, with every denomination it has", () => {
    const ties = [tie("zed", "HOURS", { you_extend: "3" }), tie("bob", "PSI"), tie("inviter", "PSI", { shown_to_you: "200" }), tie("zed", "PSI", { they_extend: "1" }), tie("amy", "USD", { shown_by_you: "2" })];
    const rows = peopleOf(ties, [entry(1, "INVITE_SHOWN_TO_YOU", "inviter"), entry(2, "INVITE_SHOWN_BY_YOU", "amy")]);
    // Who invited you first; then people with something between you, by account; then the rest.
    assert.deepEqual(rows.map((row) => row.account), ["inviter", "amy", "zed", "bob"]);
    assert.deepEqual(rows.find((row) => row.account === "zed")!.ties.map((t) => t.symbol), ["HOURS", "PSI"]);
    assert.deepEqual(rows.map((row) => row.mark), ["invited-you", "you-invited", "", ""]);
    // Nobody is left out, whatever the denomination: every tie is in some row.
    assert.equal(rows.reduce((n, row) => n + row.ties.length, 0), ties.length);
    assert.deepEqual(peopleOf([]), []);
});

test("the invite marks come from the history's kinds", () => {
    const marks = marksOf([entry(3, "SHOWN_TO_YOU", "bob"), entry(2, "INVITE_SHOWN_BY_YOU", "newbie"), entry(1, "INVITE_SHOWN_TO_YOU", "inviter")]);
    assert.deepEqual([...marks], [["newbie", "you-invited"], ["inviter", "invited-you"]]);
});

test("a person's history is the entries about them, among those read", () => {
    const all = [entry(4, "SHOWN_TO_YOU", "bob"), entry(3, "PASSED_ON", "", { from: "bob", to: "carol" }), entry(2, "RETURNED", "carol"), entry(1, "SHOWN_BY_YOU", "dave", { from: "bob" })];
    assert.deepEqual(historyWith(all, "bob").map((e) => e.id), ["4", "3", "1"]);
    assert.deepEqual(historyWith(all, "carol").map((e) => e.id), ["3", "2"]);
    assert.deepEqual(accountsIn([tie("zed", "PSI"), tie("zed", "HOURS")], all), ["zed", "bob", "carol", "dave"]);
});

test("a request's link keeps its secret in the fragment and reads back; a malformed one is nothing", () => {
    const secret = "5b".repeat(32);
    const link = requestLink("http://favor.psibase.localhost:8186", { from: "alice", symbol: "PSI", amount: "5", secret });
    const url = new URL(link);
    assert.equal(url.pathname, "/");
    assert.equal(url.search, "");
    assert.ok(url.hash.includes(secret));
    assert.deepEqual(readRequestLink(url.hash), { from: "alice", symbol: "PSI", amount: "5", secret });
    assert.deepEqual(readRequestLink(new URL(requestLink("http://x.y", { from: "alice", symbol: "HOURS", amount: "0", secret })).hash), { from: "alice", symbol: "HOURS", amount: "", secret });
    for (const bad of ["", "#other", "#record?from=Alice&symbol=PSI", "#record?from=alice&symbol=psi", "#record?from=alice&symbol=PSI&amount=1e3", "#record?from=alice&symbol=PSI&request=short"]) assert.equal(readRequestLink(bad), null, bad);
});

test("a request says what it is for and what became of it", () => {
    assert.equal(requestLine({ amount: "0", symbol: "PSI", from: "" }), "Any amount in PSI · for whoever holds its secret");
    assert.equal(requestLine({ amount: "5", symbol: "HOURS", from: "bob" }), "5 HOURS · for @bob");
    assert.equal(requestState({ used: false, revoked: false, expires_at: 100 }, 50), "open");
    assert.equal(requestState({ used: true, revoked: false, expires_at: 100 }, 50), "used");
    assert.equal(requestState({ used: false, revoked: true, expires_at: 100 }, 50), "revoked");
    assert.equal(requestState({ used: false, revoked: false, expires_at: 100 }, 100), "ended");
});

test("an account's name is taken as a person types it", () => {
    assert.equal(accountTyped(" @Alice "), "alice");
    assert.equal(accountTyped("bob"), "bob");
});
