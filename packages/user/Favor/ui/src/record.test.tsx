// The two sheets that record, as a first draw gives them (no browser: the markup), and what they make of what was
// typed. Typing, the quote and the record itself are walked in a browser.
import assert from "node:assert/strict";
import { test } from "node:test";
import { renderToStaticMarkup } from "react-dom/server";

import { type Tie, type Unit, noTie } from "./picture";
import { RecordSheet, ReturnSheet, amountTyped, byOthers, direct, returnTyped } from "./record";

const USD: Unit = { code: 840, letters: "USD", name: "US Dollar", places: 2 };
const JPY: Unit = { code: 392, letters: "JPY", name: "Yen", places: 0 };
const tie = (peer: string, to: number, by: number, you: number, they: number): Tie => ({
    ...noTie(peer, 840),
    shownToYou: BigInt(to),
    shownByYou: BigInt(by),
    youExtend: BigInt(you),
    theyExtend: BigInt(they),
    // The room either way, as favor-core's `seen` figures it: the good will extended, moved by what stands.
    canFlowToYou: BigInt(Math.max(0, they + by - to)),
    canFlowToThem: BigInt(Math.max(0, you - by + to)),
});
const bob = tie("bob", 3500, 0, 10000, 10000);
const carol = tie("carol", 0, 12000, 40000, 5000);
const never = {
    onQuote: () => assert.fail("no way was asked for"),
    onRecord: () => assert.fail("nothing was recorded"),
    onReturn: () => assert.fail("nothing was returned"),
    onClose: () => undefined,
};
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

test("an amount to record: more than nothing, of the unit, within what can be recorded; or what is wrong, in words (fault caught: 0 recorded; 1,5 taken for 15)", () => {
    assert.deepEqual(amountTyped("10.01", USD), { amount: 1001n });
    assert.deepEqual(amountTyped("10", USD), { amount: 1000n });
    assert.deepEqual(amountTyped("3000", JPY), { amount: 3000n });
    assert.deepEqual(amountTyped("90000000000000", USD), { amount: 9_000_000_000_000_000n });
    const wrong = (given: string, unit = USD) => (amountTyped(given, unit) as { wrong: string }).wrong;
    assert.equal(wrong("0"), "Enter an amount greater than zero.");
    assert.equal(wrong("0.00"), "Enter an amount greater than zero.");
    assert.equal(wrong(""), "Enter an amount in USD with at most 2 decimal places, such as 150.00. Use no commas.");
    assert.equal(wrong("1,5"), "Enter an amount in USD with at most 2 decimal places, such as 150.00. Use no commas.");
    assert.equal(wrong("1.005"), "Enter an amount in USD with at most 2 decimal places, such as 150.00. Use no commas.");
    assert.equal(wrong("1.5", JPY), "Enter a whole amount in JPY, such as 150. Use no commas.");
    assert.equal(wrong("90000000000000.01"), "The most that can be recorded at once is 90000000000000.00 USD.");
});

test("a favor is recorded on the tie between the two exactly where that tie has room for it (fault caught: a lane drawn for a favor that goes another way)", () => {
    // bob extends you 100.00 and has shown you 35.00: room for 65.00 more.
    assert.equal(bob.canFlowToYou, 6500n);
    assert.equal(direct(bob, 6500n), true);
    assert.equal(direct(bob, 1n), true);
    assert.equal(direct(bob, 6501n), false);
    assert.equal(direct(bob, 0n), false);
    assert.equal(direct(null, 100n), false);
    // What you have shown carol goes back first: 120.00 of it, and then her 50.00 of good will.
    assert.equal(direct(carol, 17000n), true);
    assert.equal(direct(carol, 17001n), false);
});

test("a way by others names nobody: only what they keep and what is put on your side", () => {
    assert.equal(byOthers({ amount: 1001n, fee: 21n, total: 1022n }, USD), "It goes by way of others, who keep 0.21 USD: 10.22 USD is put on your side.");
    assert.equal(byOthers({ amount: 1001n, fee: 0n, total: 1001n }, USD), "It goes by way of others, who keep nothing.");
});

test("a favor returned is at most what you have shown them (fault caught: a return that takes what stands across zero)", () => {
    assert.deepEqual(returnTyped("120", "Carol Ng", carol, USD), { amount: 12000n });
    assert.deepEqual(returnTyped("0.01", "Carol Ng", carol, USD), { amount: 1n });
    const wrong = (given: string) => (returnTyped(given, "Carol Ng", carol, USD) as { wrong: string }).wrong;
    assert.equal(wrong("120.01"), "That is more than the favors you have shown Carol Ng (120.00 USD).");
    assert.equal(wrong("0"), "Enter an amount greater than zero.");
    assert.equal(wrong("1,5"), "Enter an amount in USD with at most 2 decimal places, such as 150.00. Use no commas.");
});

test("recording a favor opens on the lane as it stands, and asks how much and for a note", () => {
    const html = renderToStaticMarkup(<RecordSheet who="@bob" peer="bob" unit={USD} tie={bob} {...never} />);
    assert.match(tag(html, "sheet-record"), / aria-label="Record a favor @bob showed you"/);
    assert.match(tag(html, "field-amount"), / value=""/);
    assert.match(tag(html, "tie-move"), / data-now="-3500" data-then="-3500"/);
    assert.match(text(html), /as it stands: @bob has shown you 35\.00 USD · room for 65\.00 more/);
    assert.doesNotMatch(tag(html, "record-quote"), / disabled=""/);
    assert.match(text(html), /Continue$/);
    assert.doesNotMatch(html, UNWANTED);
});

test("opened by a request's link for an amount: the lane shows at once where things would stand (fault caught: the amount in the field and not on the lane)", () => {
    const html = renderToStaticMarkup(<RecordSheet who="@bob" peer="bob" unit={USD} tie={bob} asked={1000n} {...never} />);
    assert.match(tag(html, "field-amount"), / value="10\.00"/);
    assert.match(tag(html, "tie-move"), / data-now="-3500" data-then="-4500"/);
    assert.match(text(html), /10\.00 USD after it: @bob has shown you 45\.00 USD · room for 55\.00 more/);
});

test("more than the tie has room for, or no tie: no lane is drawn for it, and the words say a way by others will be looked for", () => {
    const over = renderToStaticMarkup(<RecordSheet who="@bob" peer="bob" unit={USD} tie={bob} asked={6501n} {...never} />);
    assert.doesNotMatch(over, /data-testid="tie-move"/);
    assert.equal(
        text(/data-testid="way">(.*?)<\/p>/.exec(over)![1]),
        "More than there is room for with @bob directly (65.00 USD). A way by people who pass favors on will be looked for; they may keep a part.",
    );
    const none = renderToStaticMarkup(<RecordSheet who="@zed" peer="zed" unit={USD} tie={null} asked={500n} {...never} />);
    assert.doesNotMatch(none, /data-testid="tie-move"/);
    assert.equal(text(/data-testid="way">(.*?)<\/p>/.exec(none)![1]), "There is no room for it with @zed directly. A way by people who pass favors on will be looked for; they may keep a part.");
    // Nothing typed and no tie: nothing to draw, nothing said of a way.
    const empty = renderToStaticMarkup(<RecordSheet who="@zed" peer="zed" unit={USD} tie={null} {...never} />);
    assert.doesNotMatch(empty, /data-testid="tie-move"|data-testid="way"/);
});

test("while the network cannot record favors, the sheet says so and does not go on", () => {
    const html = renderToStaticMarkup(<RecordSheet who="@bob" peer="bob" unit={USD} tie={bob} ready={false} {...never} />);
    assert.match(tag(html, "record-quote"), / disabled=""/);
    assert.match(text(html), /Favors cannot be recorded on this network yet/);
});

test("recording a favor returned: at most what you have shown them, all of it in one press, the lane as it stands", () => {
    const html = renderToStaticMarkup(<ReturnSheet who="Carol Ng" unit={USD} tie={carol} onReturn={never.onReturn} onClose={never.onClose} />);
    assert.match(tag(html, "sheet-return"), / aria-label="Record a favor Carol Ng returned"/);
    assert.match(text(html), /Carol Ng returned it outside Favor\. It is taken away from the favors you have shown them\./);
    assert.match(text(html), /All of it: 120\.00 USD/);
    assert.match(tag(html, "tie-move"), / data-now="12000" data-then="12000"/);
    assert.match(text(html), /Record favor returned$/);
    assert.doesNotMatch(html, UNWANTED);
});
