// The drawn screens as a first draw gives them (no browser: the markup), and what the sheet makes of what was
// typed. What a pull, a press and Set do is the knob's state (knob.test.ts) and is walked in a browser.
import assert from "node:assert/strict";
import { test } from "node:test";
import { renderToStaticMarkup } from "react-dom/server";

import { type Entry, type Tie, type Unit, KIND, noTie } from "./picture";
import { GoodWillSheet, HistoryDrawn, MAX_AMOUNT, PeopleDrawn, PersonDrawn, goodWillTyped } from "./screens";

const USD: Unit = { code: 840, letters: "USD", name: "US Dollar", places: 2 };
const PSI: Unit = { code: 1002, letters: "PSI", name: "Psi", places: 4 };
const JPY: Unit = { code: 392, letters: "JPY", name: "Yen", places: 0 };
const UNITS = new Map([USD, PSI, JPY].map((unit) => [unit.code, unit]));
const tie = (peer: string, unit: Unit, to: number, by: number, you: number, they: number, more: Partial<Tie> = {}): Tie => ({
    ...noTie(peer, unit.code),
    shownToYou: BigInt(to),
    shownByYou: BigInt(by),
    youExtend: BigInt(you),
    theyExtend: BigInt(they),
    ...more,
});
const TIES = [
    tie("bob", USD, 3500, 0, 10000, 10000),
    tie("carol", USD, 0, 12000, 40000, 5000, { yourFeePpm: 10000 }),
    tie("erin", PSI, 0, 1200000, 3000000, 2000000),
    tie("bob", PSI, 2000000, 0, 0, 2000000),
];
const never = {
    onExtend: () => assert.fail("nothing was asked for"),
    onOpen: () => assert.fail("nobody was opened"),
    onRecord: () => assert.fail("nothing was recorded"),
    onReturn: () => assert.fail("nothing was returned"),
};
const text = (html: string) =>
    html
        .replace(/<[^>]+>/g, " ")
        .replace(/&#x27;/g, "'")
        .replace(/\s+/g, " ")
        .trim();
/** The words Favor does not use for what it keeps: a favor is not a claim on anybody. */
const UNWANTED = /\b(debt|owe[sd]?|iou|collect\w*|repay\w*|line of credit|credit\w*|score|rank\w*)\b/i;
/** The part of the markup inside the element with this test id (to its end tag's first match; enough for a square). */
const part = (html: string, testid: string) => {
    const at = html.indexOf(`data-testid="${testid}"`);
    assert.ok(at >= 0, `${testid} is drawn`);
    const next = html.indexOf('data-testid="square-', at + 1);
    return html.slice(at, next < 0 ? undefined : next);
};

/** The opening tags with this test id, each whole: its attributes in whatever order they were written. */
const tags = (html: string, testid: string) => [...html.matchAll(new RegExp(`<[a-z]+[^>]*data-testid="${testid}"[^>]*>`, "g"))].map((m) => m[0]);
const tag = (html: string, testid: string) => {
    const found = tags(html, testid);
    assert.equal(found.length, 1, `one ${testid}`);
    return found[0];
};

test("the people: a group for each unit under its letters and name, a square a person, each ring to its group's scale", () => {
    const html = renderToStaticMarkup(<PeopleDrawn units={UNITS} ties={TIES} names={new Map([["carol", "Carol Ng"]])} onOpen={never.onOpen} onExtend={never.onExtend} />);
    // The groups, by letters; each names its unit once.
    assert.deepEqual(
        [...html.matchAll(/data-testid="group-(\d+)"/g)].map((m) => m[1]),
        ["1002", "840"],
    );
    assert.match(text(html), /PSI Psi half a ring is 300\.00 .* USD US Dollar half a ring is 400\.00 /);
    // A square for each tie: bob has two, one in each group.
    assert.deepEqual(
        [...html.matchAll(/data-testid="square-([a-z]+-\d+)"/g)].map((m) => m[1]),
        ["bob-1002", "erin-1002", "bob-840", "carol-840"],
    );
    // Half a ring is the group's longest side: 400.00 USD (carol's good will), 300.00 PSI (erin's).
    assert.match(part(html, "square-bob-840"), /data-half="40000"/);
    assert.match(part(html, "square-carol-840"), /data-half="40000"/);
    assert.match(part(html, "square-erin-1002"), /data-half="3000000"/);
    assert.match(part(html, "square-bob-1002"), /data-half="3000000"/);
    // The name Profiles gave, the account's where it gave none; the letter in the middle is the account's.
    assert.match(part(html, "square-carol-840"), /<b>Carol Ng<\/b>/);
    assert.match(part(html, "square-bob-840"), /<b>@bob<\/b>/);
    assert.match(part(html, "square-carol-840"), />C<\/text>/);
    assert.doesNotMatch(html, UNWANTED);
});

test("a square says the amount that stands and no more; its name is the way to the person's own screen (fault caught: the long sentence in a square)", () => {
    const html = renderToStaticMarkup(
        <PeopleDrawn units={UNITS} ties={[...TIES, tie("gus", USD, 3000, 0, 2000, 1000), tie("ivy", USD, 0, 0, 0, 0)]} onOpen={never.onOpen} onExtend={never.onExtend} />,
    );
    const words = (testid: string) => text(/data-testid="tie-words">(.*?)<\/div>/.exec(part(html, testid))![1]);
    assert.equal(words("square-bob-840"), "shown you 35.00");
    assert.equal(words("square-carol-840"), "you showed 120.00");
    assert.equal(words("square-ivy-840"), "even");
    // What stands beyond a lowered end leaves no room: said in the square too.
    assert.equal(words("square-gus-840"), "shown you 30.00 · no room for more");
    // No unit beside the name (the heading names it), and the name is a button.
    assert.doesNotMatch(html, /class="fd-unit"/);
    assert.equal([...html.matchAll(/data-testid="tie-open"/g)].length, 6);
    // One "i" for the screen, closed: what the rings mean is said to whoever asks.
    assert.match(tag(html, "info"), / aria-expanded="false"/);
    assert.match(tag(html, "info-text"), / hidden=""/);
    assert.match(text(html), /A ring is a bar wrapped round\. Even is the mark at the top/);
    // Each group says its scale as a figure beside its name: half a ring, and what it stands for there.
    assert.deepEqual(
        tags(html, "scale").map((t) => / title="([^"]*)"/.exec(t)?.[1]),
        ["Half a ring is 300.00 PSI", "Half a ring is 400.00 USD"],
    );
});

test("a change of yours the chain has not yet said: the knob of that square rests, and it says it waits", () => {
    const html = renderToStaticMarkup(
        <PeopleDrawn units={UNITS} ties={[tie("bob", USD, 3500, 0, 15000, 10000, { pending: true }), tie("carol", USD, 0, 0, 100, 0)]} onOpen={never.onOpen} onExtend={never.onExtend} />,
    );
    assert.match(tag(part(html, "square-bob-840"), "knob"), / aria-disabled="true"/);
    assert.match(text(part(html, "square-bob-840")), /waiting for the chain/);
    assert.doesNotMatch(part(html, "square-carol-840"), /aria-disabled|waiting for the chain/);
});

test("nobody yet: nothing is drawn, and the page says what it says for that", () => {
    const html = renderToStaticMarkup(<PeopleDrawn units={UNITS} ties={[]} onOpen={never.onOpen} onExtend={never.onExtend} />);
    assert.doesNotMatch(html, /group-|tie-ring|sheet|info/);
});

test("one person: a card for each unit they share with you, the bar in it with the whole sentence, and what can be recorded", () => {
    const html = renderToStaticMarkup(<PersonDrawn account="bob" units={UNITS} ties={TIES} {...never} />);
    assert.deepEqual(
        [...html.matchAll(/data-testid="tie-card-(\d+)"/g)].map((m) => m[1]),
        ["1002", "840"],
    );
    assert.equal([...html.matchAll(/data-testid="tie-bar"/g)].length, 2);
    assert.match(text(html), /@bob has shown you 35\.00 USD · room for 65\.00 more/);
    assert.match(text(html), /@bob has shown you 200\.00 PSI · room for 0\.00 more/);
    // Nobody else's tie is on this screen.
    assert.doesNotMatch(html, /carol|erin/);
    // You can record a favor they showed you in either; a favor returned only where you have shown them one.
    assert.equal([...html.matchAll(/data-testid="tie-record"/g)].length, 2);
    assert.doesNotMatch(html, /data-testid="tie-return"/);
    // You extend bob nothing in PSI and 100.00 in USD: the button says which it would be.
    assert.match(text(html), /Extend good will .* Change good will/);
    assert.doesNotMatch(html, UNWANTED);
});

test("a favor returned can be recorded where you have shown them one; how favors pass is said for each side (fault caught: a return offered with nothing to return)", () => {
    const html = renderToStaticMarkup(<PersonDrawn account="carol" units={UNITS} ties={TIES} names={new Map([["carol", "Carol Ng"]])} {...never} />);
    assert.equal([...html.matchAll(/data-testid="tie-return"/g)].length, 1);
    assert.match(text(html), /Record a favor Carol Ng showed you Record a favor Carol Ng returned/);
    assert.match(text(html), /you have shown Carol Ng 120\.00 USD · room for 280\.00 more/);
    assert.deepEqual(
        [...html.matchAll(/data-testid="passing">([^<]*)</g)].map((m) => m[1]),
        ["Favors between others may pass through you toward @carol; you keep 1% of each.", "Favors between others may pass through @carol toward you; they keep nothing."],
    );
});

test("while the network cannot record favors, no favor is offered to record; good will can still be changed", () => {
    const html = renderToStaticMarkup(<PersonDrawn account="bob" units={UNITS} ties={[tie("bob", USD, 0, 0, 100, 0)]} ready={false} {...never} />);
    assert.match(tag(html, "tie-record"), / disabled=""/);
    assert.doesNotMatch(tag(html, "tie-exact"), / disabled=""/);
});

test("an empty lane with this person is as long as your longest side with anybody in that unit (fault caught: a hundred of the unit beside a tie of 400)", () => {
    // ivy and you have nothing yet in USD; carol's 400.00 is your longest side there: the lane holds 400.00.
    const html = renderToStaticMarkup(<PersonDrawn account="ivy" units={UNITS} ties={[...TIES, tie("ivy", USD, 0, 0, 0, 0)]} {...never} />);
    assert.match(tag(html, "tie-bar"), / data-yours="0"/);
    assert.match(tag(html, "tie-bar"), / data-span="40000"/);
    // A tie that reaches somewhere fills its own lane, whatever the others are: bob's 100.00 each way.
    const bob = renderToStaticMarkup(<PersonDrawn account="bob" units={UNITS} ties={[tie("bob", USD, 3500, 0, 10000, 10000), tie("carol", USD, 0, 12000, 40000, 5000)]} {...never} />);
    assert.match(tag(bob, "tie-bar"), / data-span="20000"/);
    assert.match(text(html), /evened out · room for 0\.00 USD from @ivy and 0\.00 from you/);
});

test("what was recorded: each entry in favor words with its amount; one the chain has not said waits and says so", () => {
    const entry = (more: Partial<Entry>): Entry => ({
        id: 1n,
        kind: KIND.shownToYou,
        unit: 840,
        peer: "carol",
        amount: 1001n,
        from: "",
        to: "carol",
        received: 1001n,
        sent: 1001n,
        earned: 0n,
        memo: "",
        time: 1_800_000_000,
        pending: false,
        ...more,
    });
    const html = renderToStaticMarkup(
        <HistoryDrawn
            units={UNITS}
            entries={[
                entry({ id: 0n, kind: KIND.returnRecorded, peer: "bob", amount: 125n, time: 0, pending: true }),
                entry({ id: 7n, to: "alice", sent: 1022n, memo: "the long ladder" }),
                entry({ id: 3n, kind: KIND.inviteShownToYou, unit: 1002, peer: "dan", amount: 2000000n, received: 2000000n, sent: 2000000n }),
            ]}
        />,
    );
    assert.deepEqual(
        [...html.matchAll(/data-id="(\d+)" data-wait="(\d)"/g)].map((m) => [m[1], m[2]]),
        [
            ["0", "1"],
            ["7", "0"],
            ["3", "0"],
        ],
    );
    const said = text(html);
    assert.match(said, /@bob returned a favor Recorded by you Waiting for the chain 1\.25 USD/);
    assert.match(said, /Favor @carol showed you Recorded by you, by way of @alice; 0\.21 USD was kept on the way: 10\.22 USD is on your side “the long ladder” .* 10\.01 USD/);
    assert.match(said, /Favor @dan showed you Invite Your invitation: the fuel and the welcome gift your account began with .* 200\.00 PSI/);
    assert.doesNotMatch(html, UNWANTED);
});

test("the exact amount: what was typed becomes the unit's steps and millionths, or is refused in words (fault caught: 1,5 taken for 15; a part over 100%)", () => {
    assert.deepEqual(goodWillTyped("150", "1", true, USD), { amount: 15000n, feePpm: 10000 });
    assert.deepEqual(goodWillTyped("150.5", "0.25", true, USD), { amount: 15050n, feePpm: 2500 });
    assert.deepEqual(goodWillTyped("0", "0", true, USD), { amount: 0n, feePpm: 0 });
    assert.deepEqual(goodWillTyped("1.2345", "0", true, PSI), { amount: 12345n, feePpm: 0 });
    assert.deepEqual(goodWillTyped("7", "0", true, JPY), { amount: 7n, feePpm: 0 });
    const wrong = (...given: Parameters<typeof goodWillTyped>) => (goodWillTyped(...given) as { wrong: string }).wrong;
    assert.equal(wrong("1,5", "0", true, USD), "Enter an amount in USD with at most 2 decimal places, such as 150.00. Use no commas.");
    assert.equal(wrong("1.234", "0", true, USD), "Enter an amount in USD with at most 2 decimal places, such as 150.00. Use no commas.");
    assert.equal(wrong("", "0", true, USD), "Enter an amount in USD with at most 2 decimal places, such as 150.00. Use no commas.");
    assert.equal(wrong("7.5", "0", true, JPY), "Enter a whole amount in JPY, such as 150. Use no commas.");
    assert.equal(wrong("-5", "0", true, USD), "Enter an amount in USD with at most 2 decimal places, such as 150.00. Use no commas.");
    // The most an amount may be, and one step more.
    assert.deepEqual(goodWillTyped("90000000000000", "0", true, USD), { amount: MAX_AMOUNT, feePpm: 0 });
    assert.equal(wrong("90000000000000.01", "0", true, USD), "The most that can be extended is 90000000000000.00 USD.");
    assert.equal(wrong("10", "101", true, USD), "Enter the part you keep as a percentage from 0 to 100 with at most 4 decimal places, such as 1 or 0.25.");
    assert.equal(wrong("10", "1,5", true, USD), "Enter the part you keep as a percentage from 0 to 100 with at most 4 decimal places, such as 1 or 0.25.");
    // Where favors do not pass through, the part is not asked for: what stands in its field is not refused.
    assert.deepEqual(goodWillTyped("10", "nonsense", false, USD), { amount: 1000n, feePpm: 0 });
});

test("the sheet opens on the tie as it is: the amount by the one rule, the part kept, whether favors pass; a new tie passes favors on and keeps nothing", () => {
    const carol = renderToStaticMarkup(<GoodWillSheet who="Carol Ng" unit={USD} tie={TIES[1]} onClose={() => undefined} onExtend={never.onExtend} />);
    assert.match(carol, /aria-label="Good will to Carol Ng"/);
    assert.match(tag(carol, "field-amount"), / value="400\.00"/);
    assert.match(tag(carol, "field-kept"), / value="1"/);
    assert.match(tag(carol, "field-passing"), / aria-checked="true"/);
    assert.match(text(carol), /Now 400\.00 USD\. Enter 0 to end it; what is on record between you stays\./);
    assert.match(text(carol), /Change good will$/);
    const fresh = renderToStaticMarkup(<GoodWillSheet who="@ivy" unit={JPY} tie={noTie("ivy", 392)} onClose={() => undefined} onExtend={never.onExtend} />);
    assert.match(tag(fresh, "field-amount"), / value=""/);
    assert.match(tag(fresh, "field-amount"), / placeholder="200"/);
    assert.match(tag(fresh, "field-amount"), / inputMode="numeric"/i);
    assert.match(tag(fresh, "field-kept"), / value="0"/);
    assert.match(text(fresh), /Extend good will$/);
    assert.doesNotMatch(text(fresh), /Now /);
    // Where favors do not pass through you, the part kept is not asked for.
    const closed = renderToStaticMarkup(<GoodWillSheet who="@bob" unit={USD} tie={tie("bob", USD, 0, 0, 100, 0, { yourForwarding: false })} onClose={() => undefined} onExtend={never.onExtend} />);
    assert.match(tag(closed, "field-passing"), / aria-checked="false"/);
    assert.doesNotMatch(closed, /field-kept/);
    assert.doesNotMatch(carol + fresh + closed, UNWANTED);
});
