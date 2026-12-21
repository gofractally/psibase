// The picture as the drawn screens take it: groups, a person's ties, the part kept, the history's words.
import assert from "node:assert/strict";
import { test } from "node:test";

import {
    type Entry,
    type Tie,
    type Unit,
    KIND,
    amountOf,
    groupsOf,
    hexOf,
    historyWith,
    hundredOf,
    marksOf,
    noTie,
    passingOf,
    percentOf,
    ppmTyped,
    ranOut,
    secretTyped,
    tiesWith,
    told,
    unitOf,
} from "./picture";

const USD: Unit = { code: 840, letters: "USD", name: "US Dollar", places: 2 };
const PSI: Unit = { code: 1002, letters: "PSI", name: "Psi", places: 4 };
const HOUR: Unit = { code: 1005, letters: "HOUR", name: "hour", places: 2 };
const JPY: Unit = { code: 392, letters: "JPY", name: "Yen", places: 0 };
const UNITS = new Map([USD, PSI, HOUR, JPY].map((unit) => [unit.code, unit]));

const tie = (peer: string, unit: Unit, to: number, by: number, you: number, they: number, more: Partial<Tie> = {}): Tie => ({
    ...noTie(peer, unit.code),
    shownToYou: BigInt(to),
    shownByYou: BigInt(by),
    youExtend: BigInt(you),
    theyExtend: BigInt(they),
    ...more,
});
const entry = (kind: number, more: Partial<Entry> = {}): Entry => ({
    id: 1n,
    kind,
    unit: 840,
    peer: "carol",
    amount: 1001n,
    from: "",
    to: "",
    received: 0n,
    sent: 0n,
    earned: 0n,
    memo: "",
    time: 1_800_000_000,
    pending: false,
    ...more,
});

test("a group for each unit, by the unit's letters; in it the people by account (fault caught: a place that moves with an amount)", () => {
    const ties = [
        tie("gus", USD, 3000, 0, 2000, 1000),
        tie("erin", PSI, 0, 1200000, 3000000, 2000000),
        tie("bob", USD, 3500, 0, 10000, 10000),
        tie("carol", USD, 0, 12000, 40000, 5000),
        tie("hana", HOUR, 0, 150, 800, 400),
    ];
    const groups = groupsOf(ties, UNITS);
    assert.deepEqual(
        groups.map((g) => [g.unit.letters, g.ties.map((t) => t.peer)]),
        [
            ["HOUR", ["hana"]],
            ["PSI", ["erin"]],
            ["USD", ["bob", "carol", "gus"]],
        ],
    );
    // The same people in another order of arrival, and with the largest amounts elsewhere: the same places.
    const moved = groupsOf([tie("carol", USD, 0, 1, 1, 1), tie("gus", USD, 0, 0, 999999, 0), tie("bob", USD, 0, 0, 0, 0)], UNITS);
    assert.deepEqual(
        moved[0].ties.map((t) => t.peer),
        ["bob", "carol", "gus"],
    );
});

test("half a ring is the longest side among ONE unit's ties, what stands beyond a lowered end counted (fault caught: one scale across units; good will alone)", () => {
    const groups = groupsOf([tie("bob", USD, 3500, 0, 10000, 10000), tie("carol", USD, 0, 12000, 40000, 5000), tie("erin", PSI, 0, 1200000, 3000000, 2000000)], UNITS);
    const half = (letters: string) => groups.find((g) => g.unit.letters === letters)!.half;
    assert.equal(half("USD"), 40000n);
    assert.equal(half("PSI"), 3000000n);
    // gus was shown 30.00 and their good will is now 10.00: the side still reaches 30.00.
    assert.equal(groupsOf([tie("gus", USD, 3000, 0, 2000, 1000)], UNITS)[0].half, 3000n);
});

test("where no tie of a unit reaches either way, half a ring is a hundred of the unit (fault caught: a ring of nothing, a division by zero)", () => {
    assert.equal(groupsOf([tie("ivy", HOUR, 0, 0, 0, 0)], UNITS)[0].half, 10000n);
    assert.equal(groupsOf([tie("ken", JPY, 0, 0, 0, 0)], UNITS)[0].half, 100n);
    assert.equal(hundredOf(PSI), 1000000n);
});

test("a unit this page's table does not have is still drawn, by its number and with no places (fault caught: a tie hidden, a figure made up)", () => {
    const unit = unitOf(UNITS, 4242);
    assert.deepEqual(unit, { code: 4242, letters: "#4242", name: "unit 4242", places: 0 });
    const groups = groupsOf([tie("zed", { ...USD, code: 4242 }, 7, 0, 0, 10)], UNITS);
    assert.equal(groups.length, 1);
    assert.equal(amountOf(groups[0].ties[0].shownToYou, groups[0].unit), "7 #4242");
});

test("one person's ties: a unit each, by letters; an empty lane is as long as the longest side among ALL your ties of that unit", () => {
    const ties = [tie("bob", USD, 0, 0, 0, 0), tie("carol", USD, 0, 12000, 40000, 5000), tie("bob", PSI, 2000000, 0, 0, 2000000), tie("bob", HOUR, 0, 0, 0, 0)];
    const with_ = tiesWith(ties, "bob", UNITS);
    assert.deepEqual(
        with_.map((w) => [w.unit.letters, w.empty]),
        [
            ["HOUR", 10000n],
            ["PSI", 2000000n],
            ["USD", 40000n],
        ],
    );
    assert.deepEqual(tiesWith(ties, "nobody", UNITS), []);
});

test("an amount is written with its unit's letters by the one rule", () => {
    assert.equal(amountOf(3000n, USD), "30.00 USD");
    assert.equal(amountOf(1950n, USD), "19.50 USD");
    assert.equal(amountOf(2000000n, PSI), "200.00 PSI");
    assert.equal(amountOf(12345n, PSI), "1.2345 PSI");
    assert.equal(amountOf(7n, JPY), "7 JPY");
});

test("the part kept, as a percentage: exact both ways (fault caught: a float's 0.30000000000000004, a part over 100%)", () => {
    for (const [ppm, text] of [
        [0, "0"],
        [10000, "1"],
        [2500, "0.25"],
        [1, "0.0001"],
        [20000, "2"],
        [333333, "33.3333"],
        [1000000, "100"],
    ] as const) {
        assert.equal(percentOf(ppm), text);
        assert.equal(ppmTyped(text), ppm);
    }
    assert.equal(ppmTyped(" 0.3 "), 3000);
    assert.equal(ppmTyped("1.50"), 15000);
    for (const no of ["", "1.", ".5", "1,5", "-1", "100.0001", "101", "1.00001", "1e2", "one"]) assert.equal(ppmTyped(no), null, no);
});

test("how favors between others pass, for each side that extends good will; nothing for a side that extends none", () => {
    assert.deepEqual(passingOf(tie("bob", USD, 0, 0, 10000, 5000, { yourFeePpm: 10000, theirForwarding: false })), [
        "Favors between others may pass through you toward @bob; you keep 1% of each.",
        "Favors between others do not pass through @bob toward you.",
    ]);
    assert.deepEqual(passingOf(tie("bob", USD, 0, 0, 10000, 0)), ["Favors between others may pass through you toward @bob; you keep nothing."]);
    assert.deepEqual(passingOf(tie("bob", USD, 3000, 0, 0, 0)), []);
});

test("a favor shown to you: its size is the amount, and what those on the way kept is said beside it (fault caught: the total called the favor)", () => {
    // bob recorded a favor of 10.01 that carol showed him, by way of alice, who kept 0.21.
    const said = told(entry(KIND.shownToYou, { peer: "carol", to: "alice", amount: 1001n, received: 1001n, sent: 1022n, memo: "the long ladder" }), USD);
    assert.deepEqual(said, { title: "Favor @carol showed you", detail: "Recorded by you, by way of @alice; 0.21 USD was kept on the way: 10.22 USD is on your side", amount: "10.01 USD", mark: "" });
    // Directly, nobody kept anything: nothing is said of it.
    assert.equal(told(entry(KIND.shownToYou, { peer: "carol", to: "carol", amount: 3000n, received: 3000n, sent: 3000n }), USD).detail, "Recorded by you");
});

test("every kind of entry in favor words (fault caught: a kind told as another; an invite's entry without its mark)", () => {
    const words = (kind: number, more: Partial<Entry> = {}) => {
        const { title, detail, mark } = told(entry(kind, more), USD);
        return [title, detail, mark];
    };
    assert.deepEqual(words(KIND.shownByYou, { peer: "bob", from: "alice" }), ["Favor you showed @bob", "Recorded by @bob, by way of @alice", ""]);
    assert.deepEqual(words(KIND.shownByYou, { peer: "bob", from: "bob" }), ["Favor you showed @bob", "Recorded by @bob", ""]);
    assert.deepEqual(words(KIND.passedOn, { peer: "", from: "bob", to: "carol", earned: 21n }), ["Favor passed on from @bob to @carol", "It went by way of you; you kept 0.21 USD", ""]);
    assert.deepEqual(words(KIND.passedOn, { peer: "", from: "bob", to: "carol" }), ["Favor passed on from @bob to @carol", "It went by way of you; you kept nothing", ""]);
    assert.deepEqual(words(KIND.returnRecorded, { peer: "bob" }), ["@bob returned a favor", "Recorded by you", ""]);
    assert.deepEqual(words(KIND.returned, { peer: "bob" }), ["You returned a favor to @bob", "Recorded by @bob", ""]);
    assert.deepEqual(words(KIND.inviteShownToYou, { peer: "dan" }), ["Favor @dan showed you", "Your invitation: the fuel and the welcome gift your account began with", "Invite"]);
    assert.deepEqual(words(KIND.inviteShownByYou, { peer: "newcomer" }), ["Favor you showed @newcomer", "Your invitation to them: the fuel and the welcome gift their account began with", "Invite"]);
    // A number that is no kind's is not told as anything (fault caught: an unknown kind told as a plain record).
    for (const number of [0, 8, 99, 200]) assert.throws(() => words(number, { peer: number === 99 ? "" : "bob" }), /no kind Favor has/);
    assert.deepEqual(Object.values(KIND), [1, 2, 3, 4, 5, 6, 7]);
    // An invite's favor for the newcomer has its size as what reached it and as what was put on its side: nothing was kept.
    assert.equal(told(entry(KIND.inviteShownToYou, { peer: "dan", unit: 1002, amount: 2000000n, received: 2000000n, sent: 2000000n }), PSI).amount, "200.00 PSI");
});

test("the entries about one person, and the invite marks the history bears out", () => {
    const history = [
        entry(KIND.passedOn, { id: 4n, peer: "", from: "bob", to: "carol" }),
        entry(KIND.shownByYou, { id: 3n, peer: "erin" }),
        entry(KIND.inviteShownByYou, { id: 2n, peer: "newcomer" }),
        entry(KIND.inviteShownToYou, { id: 1n, peer: "dan" }),
    ];
    assert.deepEqual(
        historyWith(history, "bob").map((e) => e.id),
        [4n],
    );
    assert.deepEqual(
        historyWith(history, "carol").map((e) => e.id),
        [4n],
    );
    assert.deepEqual(
        historyWith(history, "erin").map((e) => e.id),
        [3n],
    );
    assert.deepEqual(
        [...marksOf(history)],
        [
            ["newcomer", "you-invited"],
            ["dan", "invited-you"],
        ],
    );
    // Who invited you stays so, whatever else is recorded with them.
    assert.equal(marksOf([entry(KIND.inviteShownByYou, { peer: "dan" }), entry(KIND.inviteShownToYou, { peer: "dan" })]).get("dan"), "invited-you");
    assert.equal(marksOf([entry(KIND.inviteShownToYou, { peer: "dan" }), entry(KIND.inviteShownByYou, { peer: "dan" })]).get("dan"), "invited-you");
});

// ---- the rest of the picture: requests ---------------------------------------------------------------------------

test("a request ran out only where the chain's own time is past it (fault caught: one that runs out this very second said to have run out)", () => {
    assert.equal(ranOut({ expiresAt: 1_800_000_000 }, 1_800_000_001), true);
    // At its last moment it has not run out; before it, it has not.
    assert.equal(ranOut({ expiresAt: 1_800_000_000 }, 1_800_000_000), false);
    assert.equal(ranOut({ expiresAt: 1_800_000_000 }, 1_799_999_999), false);
    // The chain's time is not known yet: nothing is said to have run out, however long ago it was.
    assert.equal(ranOut({ expiresAt: 1 }, 0), false);
});

test("bytes are hex digits for a person, and a typed or pasted secret is its 32 bytes (fault caught: 63 digits taken; spaces inside taken)", () => {
    const secret = Uint8Array.from({ length: 32 }, (_, at) => at * 8 + 3);
    assert.equal(hexOf(secret), "030b131b232b333b434b535b636b737b838b939ba3abb3bbc3cbd3dbe3ebf3fb");
    assert.equal(hexOf([0, 15, 16, 255]), "000f10ff");
    assert.equal(hexOf([]), "");
    assert.deepEqual(secretTyped(hexOf(secret)), secret);
    // Either case, and spaces around it are dropped.
    assert.deepEqual(secretTyped(`  ${hexOf(secret).toUpperCase()}\n`), secret);
    assert.deepEqual(secretTyped("5E".repeat(32)), new Uint8Array(32).fill(0x5e));
    // Nothing typed is no secret, and is not wrong.
    assert.equal(secretTyped(""), null);
    assert.equal(secretTyped("   "), null);
    for (const not of ["5".repeat(63), "5".repeat(65), `${"5".repeat(31)} ${"5".repeat(32)}`, `0x${"5".repeat(62)}`, `+${"5".repeat(63)}`, "g".repeat(64), "é".repeat(32), "secret"])
        assert.equal(secretTyped(not), "wrong", not);
});
