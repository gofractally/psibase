import { test } from "node:test";
import assert from "node:assert/strict";
import { DEFAULT_OFFER, UNIT, extending, figures, read, steps, written } from "../src/goodwill.mjs";

// PSI as Favor's plugin has it (`units()`): its code, its letters, and four places.
const PSI = { code: 1002, letters: "PSI", name: "PSI", places: 4 };
const P = 10000n;

test("the invite's favor is recorded in PSI, which is a unit by its code", () => {
    assert.equal(UNIT, 1002);
});
test("an amount is a whole number of steps, given as a number or as decimal text", () => {
    assert.equal(steps(2000000), 2000000n);
    assert.equal(steps("2000000"), 2000000n);
    assert.equal(steps("18446744073709551615"), 18446744073709551615n);
    for (const none of [undefined, null, "", 0, "0"]) assert.equal(steps(none), 0n);
    // What is not one is refused, not read as something else: decimal text of before, a fraction, a sign.
    for (const not of ["200.00", "1e3", "-5", " 5", "05", 1.5, -1, 2 ** 60, true, {}]) assert.throws(() => steps(not), /not a whole number/);
});
test("an amount is written with the unit's places, and no more of the fraction than is not zero", () => {
    assert.equal(written(2000000n, 4), "200");
    assert.equal(written(15050n, 4), "1.505");
    assert.equal(written(12345678901n, 4), "1,234,567.8901");
    assert.equal(written(1n, 4), "0.0001");
    assert.equal(written(0n, 4), "0");
    assert.equal(written(1500n, 0), "1,500");
    assert.equal(written(150n, 2), "1.5");
});
test("with a favor on record the offer is the same, and both can flow back", () => {
    assert.deepEqual(figures(2000000, 0, 4), { shown: 200n * P, offer: 200n * P, back: 400n * P, already: null });
    assert.deepEqual(figures("1505000", "", 4), { shown: 1505000n, offer: 1505000n, back: 3010000n, already: null });
});
test("with none on record no figure is made up for it: the offer stands alone, in the unit's steps", () => {
    for (const none of [undefined, null, "", 0, "0"])
        assert.deepEqual(figures(none, undefined, 4), { shown: null, offer: DEFAULT_OFFER * P, back: DEFAULT_OFFER * P, already: null });
    assert.equal(figures(undefined, undefined, 2).offer, 20000n);
});
test("what is already extended is said, and is not offered again", () => {
    assert.equal(figures(2000000, 2000000, 4).already, 2000000n);
    assert.equal(figures(undefined, "500000", 4).already, 500000n);
});

/** A plugin that answers `units` and `tie`, and notes what it was asked. */
const plugin = (tie, units = [{ code: 840, letters: "USD", name: "US Dollar", places: 2 }, PSI]) => {
    const asked = [];
    const call = async (method, args) => {
        asked.push([method, args]);
        return method === "units" ? units : tie;
    };
    return { asked, call };
};

test("the tie is asked for by the inviter and PSI's code, as the plugin's `tie(peer, unit)` takes it", async () => {
    const tie = { shown_to_you: 2000000, you_extend: 0, your_fee_ppm: 0, your_forwarding: false };
    const { asked, call } = plugin(tie);
    const got = await read(call, "alice");
    assert.deepEqual(asked, [
        ["units", {}],
        ["tie", { peer: "alice", unit: 1002 }],
    ]);
    assert.deepEqual(got, { unit: PSI, tie, shown: 2000000n, offer: 2000000n, back: 4000000n, already: null });
});
test("where there is no tie the offer is the default, in PSI's own steps", async () => {
    const got = await read(plugin(null).call, "alice");
    assert.deepEqual([got.tie, got.shown, got.offer, got.already], [null, null, 2000000n, null]);
});
test("a plugin without PSI among its units is said so, and no tie is asked for", async () => {
    const { asked, call } = plugin(null, [{ code: 840, letters: "USD", name: "US Dollar", places: 2 }]);
    await assert.rejects(read(call, "alice"), /no unit for an invite's favor/);
    assert.deepEqual(asked, [["units", {}]]);
});
test("the press extends the offer in whole steps, as the plugin's `extend` takes it", () => {
    // A new tie passes favors on and keeps nothing, as the inviter's does.
    assert.deepEqual(extending("alice", 2000000n, null), { peer: "alice", unit: 1002, amount: "2000000", fee_ppm: 0, forwarding: true });
    // What the tie already says of passing favors on stays as it is.
    assert.deepEqual(extending("alice", 1505000n, { your_fee_ppm: 2500, your_forwarding: false }), {
        peer: "alice",
        unit: 1002,
        amount: "1505000",
        fee_ppm: 2500,
        forwarding: false,
    });
});
