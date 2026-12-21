// The two sheets that record, as a first draw gives them (no browser: the markup), and what they make of what was
// typed. Typing, the quote and the record itself are walked in a browser.
import assert from "node:assert/strict";
import { test } from "node:test";
import { renderToStaticMarkup } from "react-dom/server";

import { type Tie, type Unit, noTie } from "./picture";
import { NOT_A_SECRET, RecordSheet, ReturnSheet, amountTyped, askedTyped, byOthers, direct, returnTyped } from "./record";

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

// ---- against a request's secret, and with somebody who is not on the screen ---------------------------------------------

const PSI: Unit = { code: 1002, letters: "PSI", name: "PSI", places: 4 };
const UNITS = new Map([USD, JPY, PSI].map((unit) => [unit.code, unit]));
const SECRET = "030b131b232b333b434b535b636b737b838b939ba3abb3bbc3cbd3dbe3ebf3fb";
const BYTES = Uint8Array.from({ length: 32 }, (_, at) => at * 8 + 3);
const typedIn = (more: Partial<Parameters<typeof askedTyped>[0]> = {}) => ({ payee: { account: "bob" }, unit: USD, amount: "10", memo: "", secret: "", ...more });
const refused = (...given: Parameters<typeof askedTyped>) => (askedTyped(...given) as { wrong: string }).wrong;

test("a way is asked for with the account, the unit's code, the amount in steps, and a typed secret as its 32 bytes (fault caught: the secret handed on as text)", () => {
    assert.deepEqual(askedTyped(typedIn()), { payee: "bob", unit: 840, amount: 1000n, secret: null });
    const against = askedTyped(typedIn({ secret: `  ${SECRET.toUpperCase()} ` }));
    assert.deepEqual(against, { payee: "bob", unit: 840, amount: 1000n, secret: BYTES });
    assert.ok("secret" in against && against.secret instanceof Uint8Array && against.secret.length === 32);
    // Somebody typed: no @ kept, lower case.
    assert.deepEqual(askedTyped(typedIn({ payee: { typed: " @Zed " }, unit: PSI, amount: "1.5" })), { payee: "zed", unit: 1002, amount: 15000n, secret: null });
});

test("what is not a request's secret is said before anything is asked, and so is everything else that is wrong (fault caught: 63 digits sent to the plugin)", () => {
    assert.equal(NOT_A_SECRET, "That is not a request's secret (64 hex digits).");
    assert.equal(refused(typedIn({ secret: SECRET.slice(1) })), NOT_A_SECRET);
    assert.equal(refused(typedIn({ secret: `${SECRET}0` })), NOT_A_SECRET);
    assert.equal(refused(typedIn({ secret: SECRET.replace("0", "g") })), NOT_A_SECRET);
    assert.equal(refused(typedIn({ secret: `${SECRET.slice(0, 32)} ${SECRET.slice(32)}` })), NOT_A_SECRET);
    assert.equal(refused(typedIn({ payee: { typed: "" } })), "Enter the person's account name, such as alice.");
    assert.equal(refused(typedIn({ payee: { typed: "alice" } }), "alice"), "Choose somebody other than yourself.");
    assert.equal(refused(typedIn({ unit: null })), "Choose a unit.");
    assert.equal(refused(typedIn({ amount: "1,5" })), "Enter an amount in USD with at most 2 decimal places, such as 150.00. Use no commas.");
    assert.equal(refused(typedIn({ memo: "é".repeat(129) })), "A note is at most 256 bytes.");
    // The first thing wrong is the one said: who, then the unit, the amount, the note, the secret.
    assert.equal(refused(typedIn({ payee: { typed: "" }, unit: null, amount: "", secret: "x" })), "Enter the person's account name, such as alice.");
    assert.equal(refused(typedIn({ amount: "", secret: "x" })), "Enter an amount in USD with at most 2 decimal places, such as 150.00. Use no commas.");
});

test("the sheet has a field for a request's secret, closed until it is asked for, in both ways the sheet opens", () => {
    for (const html of [renderToStaticMarkup(<RecordSheet who="@bob" peer="bob" unit={USD} tie={bob} {...never} />), renderToStaticMarkup(<RecordSheet units={UNITS} ties={[bob]} {...never} />)]) {
        assert.match(html, /<details data-testid="against-request"><summary>Record it against a request<\/summary>/);
        assert.doesNotMatch(tag(html, "against-request"), / open/);
        const field = tag(html, "field-secret");
        assert.match(field, / value=""/);
        assert.match(field, / type="text"/);
        assert.match(field, / autoComplete="off"/i);
        assert.doesNotMatch(field, / name=| id=/);
        assert.match(text(html), /Request secret 64 digits and letters a to f, as they gave it to you\./);
        assert.doesNotMatch(html, UNWANTED);
    }
});

test("for somebody who is not on the screen: who is typed and the unit picked; with nobody typed there is no lane and nothing said of a way", () => {
    const html = renderToStaticMarkup(<RecordSheet units={UNITS} ties={[bob, carol]} {...never} />);
    assert.match(tag(html, "sheet-record"), / aria-label="Record a favor somebody showed you"/);
    // The fields, in the order they are asked: who, the unit, how much, a note.
    assert.match(text(html), /Who showed you the favor Unit PSI · PSI USD US Dollar PSI PSI 1 more: type to find one\. How much, in PSI Note /);
    const field = tag(html, "field-account");
    assert.match(field, / placeholder="alice"/);
    assert.doesNotMatch(field, / name=| id=| aria-label=/);
    // The units the account has ties in are offered first; the sheet opens on PSI.
    assert.match(tag(html, "unit-picker"), / data-unit="1002"/);
    assert.match(tag(html, "field-amount"), / placeholder="0\.00"/);
    assert.doesNotMatch(html, /data-testid="tie-move"|data-testid="way"/);
    assert.doesNotMatch(tag(html, "record-quote"), / disabled=""/);
    // Told to open on another unit, it does; the amount a link asked for is written in that unit.
    const usd = renderToStaticMarkup(<RecordSheet units={UNITS} opensOn={840} asked={1050n} {...never} />);
    assert.match(tag(usd, "unit-picker"), / data-unit="840"/);
    assert.match(tag(usd, "field-amount"), / value="10\.50"/);
    // No way is drawn or said for an amount while nobody is typed.
    assert.doesNotMatch(usd, /data-testid="tie-move"|data-testid="way"/);
});
