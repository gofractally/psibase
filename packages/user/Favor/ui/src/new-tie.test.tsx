// A new tie: what the sheet makes of what was typed, and the sheet as a first draw gives it (no browser: the
// markup). Typing, the picker and the hand-off are walked in a browser.
import assert from "node:assert/strict";
import { test } from "node:test";
import { renderToStaticMarkup } from "react-dom/server";

import { NewTieSheet, newTieTyped } from "./new-tie";
import { type Tie, type Unit, noTie } from "./picture";
import { NOT_AN_ACCOUNT, YOURSELF, named, whoTyped } from "./who";

const USD: Unit = { code: 840, letters: "USD", name: "US Dollar", places: 2 };
const PSI: Unit = { code: 1002, letters: "PSI", name: "PSI", places: 4 };
const JPY: Unit = { code: 392, letters: "JPY", name: "Yen", places: 0 };
const UNITS = new Map([USD, PSI, JPY].map((unit) => [unit.code, unit]));
const text = (html: string) =>
    html
        .replace(/<[^>]+>/g, " ")
        .replace(/&#x27;/g, "'")
        .replace(/\s+/g, " ")
        .trim();
const UNWANTED = /\b(debt|owe[sd]?|iou|collect\w*|repay\w*|line of credit|credit\w*|score|rank\w*)\b/i;
const tag = (html: string, testid: string) => {
    const found = [...html.matchAll(new RegExp(`<[a-z]+[^>]*data-testid="${testid}"[^>]*>`, "g"))].map((m) => m[0]);
    assert.equal(found.length, 1, `one ${testid}`);
    return found[0];
};
const never = { onExtend: () => assert.fail("nothing was asked for"), onClose: () => undefined };
const sheet = (more: Partial<Parameters<typeof newTieTyped>[0]> = {}) => ({ account: "bob", unit: USD, amount: "150", kept: "0", passing: true, ...more });
const wrong = (...given: Parameters<typeof newTieTyped>) => (newTieTyped(...given) as { wrong: string }).wrong;

test("somebody's account, typed: its name with no @ kept and in lower case, or what is wrong (fault caught: @bob handed on with its @)", () => {
    assert.deepEqual(whoTyped("bob"), { account: "bob" });
    assert.deepEqual(whoTyped(" @Bob "), { account: "bob" });
    assert.deepEqual(whoTyped("a-b-1"), { account: "a-b-1" });
    for (const not of ["", "@", "bob smith", "bob!", "-bob", "bob-", "b".repeat(25)]) assert.deepEqual(whoTyped(not), { wrong: NOT_AN_ACCOUNT }, not);
    assert.equal(NOT_AN_ACCOUNT, "Enter the person's account name, such as alice.");
    // The account that is signed in is refused where the page says who that is.
    assert.deepEqual(whoTyped("@Alice", "alice"), { wrong: YOURSELF });
    assert.deepEqual(whoTyped("alice"), { account: "alice" });
    assert.equal(named("@Bob"), "bob");
    assert.equal(named("bo b"), null);
});

test("a new tie as the plugin's extend takes it: the account, the unit's code, the amount in steps, the part kept in millionths, passing on or not", () => {
    assert.deepEqual(newTieTyped(sheet(), null), { peer: "bob", unit: 840, amount: 15000n, feePpm: 0, forwarding: true });
    assert.deepEqual(newTieTyped(sheet({ account: " @Bob", unit: PSI, amount: "1.2345", kept: "0.25" }), null), { peer: "bob", unit: 1002, amount: 12345n, feePpm: 2500, forwarding: true });
    assert.deepEqual(newTieTyped(sheet({ unit: JPY, amount: "7", passing: false, kept: "nonsense" }), null), { peer: "bob", unit: 392, amount: 7n, feePpm: 0, forwarding: false });
});

test("what is wrong is said before anything is asked, the first thing first (fault caught: 1,5 taken for 15; a new tie of nothing; yourself)", () => {
    assert.equal(wrong(sheet({ account: "" }), null), "Enter the person's account name, such as alice.");
    assert.equal(wrong(sheet({ account: "alice" }), null, "alice"), "Choose somebody other than yourself.");
    assert.equal(wrong(sheet({ unit: null }), null), "Choose a unit.");
    assert.equal(wrong(sheet({ amount: "1,5" }), null), "Enter an amount in USD with at most 2 decimal places, such as 150.00. Use no commas.");
    assert.equal(wrong(sheet({ amount: "" }), null), "Enter an amount in USD with at most 2 decimal places, such as 150.00. Use no commas.");
    assert.equal(wrong(sheet({ unit: JPY, amount: "1.5" }), null), "Enter a whole amount in JPY, such as 150. Use no commas.");
    assert.equal(wrong(sheet({ amount: "0" }), null), "Enter an amount greater than zero.");
    assert.equal(wrong(sheet({ kept: "101" }), null), "Enter the part you keep as a percentage from 0 to 100 with at most 4 decimal places, such as 1 or 0.25.");
    // The account comes before the unit, the unit before the amount.
    assert.equal(wrong(sheet({ account: "", unit: null, amount: "x" }), null), "Enter the person's account name, such as alice.");
    assert.equal(wrong(sheet({ unit: null, amount: "x" }), null), "Choose a unit.");
});

test("where you already extend that person something in that unit, 0 ends it, and what is not asked stays what the tie has", () => {
    const known: Tie = { ...noTie("bob", 840), youExtend: 10000n, yourFeePpm: 10000, yourForwarding: true };
    assert.deepEqual(newTieTyped(sheet({ amount: "0" }), known), { peer: "bob", unit: 840, amount: 0n, feePpm: 0, forwarding: true });
    assert.deepEqual(newTieTyped(sheet({ passing: false }), known), { peer: "bob", unit: 840, amount: 15000n, feePpm: 10000, forwarding: false });
    // A tie the other person made, on which you extend nothing yet, is a new tie of yours: 0 sets nothing.
    assert.equal(wrong(sheet({ amount: "0" }), { ...noTie("bob", 840), theyExtend: 5000n }), "Enter an amount greater than zero.");
});

test("the sheet: to whom, the unit picker open on PSI, the amount, and the two things a tie says of your side; a new tie passes favors on and keeps nothing", () => {
    const html = renderToStaticMarkup(<NewTieSheet units={UNITS} ties={[{ ...noTie("carol", 840), youExtend: 100n }]} {...never} />);
    assert.match(tag(html, "sheet-new-tie"), / aria-label="Extend good will"/);
    // The fields, in the order they are asked.
    assert.match(
        text(html),
        /To whom Unit PSI · PSI USD US Dollar PSI PSI 1 more: type to find one\. Good will you extend, in PSI What good will is i .* Let favors pass through .* What you keep of a favor you pass on \(%\) .* Extend good will$/,
    );
    assert.match(tag(html, "unit-picker"), / data-unit="1002"/);
    assert.match(tag(html, "field-amount"), / value=""/);
    assert.match(tag(html, "field-amount"), / placeholder="200\.00"/);
    assert.match(tag(html, "field-passing"), / aria-checked="true"/);
    assert.match(tag(html, "field-kept"), / value="0"/);
    assert.doesNotMatch(tag(html, "new-tie-submit"), / disabled=""/);
    // Nobody is typed yet: the words speak of "them".
    assert.match(text(html), /willing to show them before any comes back/);
    assert.doesNotMatch(html, UNWANTED);
});

test("the account's field says nothing a password manager takes for a sign-in, and the sheet opens on another unit where it is told to", () => {
    const html = renderToStaticMarkup(<NewTieSheet units={UNITS} opensOn={840} {...never} />);
    const field = tag(html, "field-account");
    assert.match(field, / placeholder="alice"/);
    assert.match(field, / autoComplete="off"/i);
    assert.doesNotMatch(field, / name=| id=| aria-label=/);
    assert.match(tag(html, "unit-picker"), / data-unit="840"/);
    assert.match(text(html), /Good will you extend, in USD/);
    // A table without the unit it would open on: none is chosen, and none is made up.
    const none = renderToStaticMarkup(<NewTieSheet units={new Map([[392, JPY]])} {...never} />);
    assert.match(tag(none, "unit-picker"), / data-unit=""/);
    assert.match(text(none), /Unit none chosen 1 more: type to find one\. Good will you extend What good will is/);
});
