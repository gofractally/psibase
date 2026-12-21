// The figures of a drawn tie (draw.ts), alone: no page, no plugin.
import assert from "node:assert/strict";
import { test } from "node:test";

import {
    type Drawn,
    GAP,
    HEAD,
    along,
    arc,
    bar,
    beyond,
    frameOf,
    halfOf,
    keyed,
    point,
    pulledAlong,
    pulledRound,
    reach,
    ring,
    room,
    sideOf,
    stepOf,
    turn,
    turnOf,
    typed,
    written,
    moveOf,
    moved,
    standsAt,
} from "./draw";

const tie = (shownToYou: number, shownByYou: number, youExtend: number, theyExtend: number): Drawn => ({
    shownToYou: BigInt(shownToYou),
    shownByYou: BigInt(shownByYou),
    youExtend: BigInt(youExtend),
    theyExtend: BigInt(theyExtend),
});
const near = (got: number, want: number, what = "") => assert.ok(Math.abs(got - want) < 1e-9, `${what} ${got} is not ${want}`);

// Three ties in one unit of two places (the mock's bob, carol and frank).
const bob = tie(3500, 0, 10000, 10000); // bob has shown you 35.00 of the 100.00 he extends
const carol = tie(0, 12000, 40000, 5000); // you have shown carol 120.00 of the 400.00 you extend
const frank = tie(6000, 0, 5000, 20000);
const even = tie(0, 0, 10000, 10000);

test("whose favors stand", () => {
    assert.equal(sideOf(bob), "them");
    assert.equal(sideOf(carol), "you");
    assert.equal(sideOf(even), "even");
});

test("a tie reaches as far as the good will each way, and its room is what is not used", () => {
    assert.deepEqual(reach(bob), { theirs: 10000n, yours: 10000n });
    assert.deepEqual(room(bob), { theirs: 6500n, yours: 10000n });
    assert.deepEqual(beyond(bob), { theirs: 0n, yours: 0n });
    assert.deepEqual(room(carol), { theirs: 5000n, yours: 28000n });
});

test("what stands reaches past good will that was lowered under it, and leaves no room there", () => {
    // You lower what you extend carol to 50.00 while 120.00 stands: 70.00 stands beyond it.
    assert.deepEqual(reach(carol, 5000n), { theirs: 5000n, yours: 12000n });
    assert.deepEqual(beyond(carol, 5000n), { theirs: 0n, yours: 7000n });
    assert.deepEqual(room(carol, 5000n), { theirs: 5000n, yours: 0n });
    // The same on their side: they extend 10.00 and 30.00 stands.
    const lowered = tie(3000, 0, 2000, 1000);
    assert.deepEqual(reach(lowered), { theirs: 3000n, yours: 2000n });
    assert.deepEqual(beyond(lowered), { theirs: 2000n, yours: 0n });
    assert.deepEqual(room(lowered), { theirs: 0n, yours: 2000n });
});

test("the lane: their end at its left, the knob at your end, a head left free past it", () => {
    const f = frameOf([reach(bob)]);
    assert.deepEqual(f, { left: 10000n, span: 20000n });
    near(along(f, -10000n), 0);
    near(along(f, 0n), 0.5 * (1 - HEAD));
    near(along(f, 10000n), 1 - HEAD);
    const b = bar(bob, f);
    assert.equal(b.side, "them");
    near(b.track.left, 0);
    near(b.track.width, 1 - HEAD);
    near(b.zero, 0.42);
    near(b.theirEnd, 0);
    near(b.knob, 0.84);
    // What stands is drawn from zero toward their side: 35 of the track's 200.
    near(b.fill.left, 0.325);
    near(b.fill.width, 0.175);
    near(b.over.width, 0);
});

test("the bar of a tie that is even has nothing filled", () => {
    const b = bar(even, frameOf([reach(even)]));
    assert.equal(b.side, "even");
    near(b.fill.width, 0);
    near(b.over.width, 0);
    near(b.fill.left, 0.5);
});

test("what you have shown is filled from zero toward your end; what stands beyond your end is drawn apart", () => {
    const f = frameOf([reach(carol)]);
    const b = bar(carol, f);
    assert.equal(b.side, "you");
    near(b.fill.left, 5000 / 45000);
    near(b.fill.width, 12000 / 45000);
    near(b.over.width, 0);
    // The knob at 50.00, while 120.00 stands.
    const g = frameOf([reach(carol, 5000n)]);
    const c = bar(carol, g, 5000n);
    near(c.fill.left, 5000 / 17000);
    near(c.fill.width, 5000 / 17000);
    near(c.over.left, 10000 / 17000);
    near(c.over.width, 7000 / 17000);
    near(c.knob, along(g, 5000n));
    near(c.track.width, 1 - HEAD);
    // The track ends where what stands ends: the knob is inside it.
    assert.ok(c.knob < c.track.left + c.track.width);
});

test("what they have shown beyond the good will they now extend is drawn apart too, at their end", () => {
    const t = tie(3000, 0, 2000, 1000);
    const f = frameOf([reach(t)]);
    const b = bar(t, f);
    near(b.over.left, 0);
    near(b.over.width, 0.4);
    near(b.fill.left, 0.4);
    near(b.fill.width, 0.2);
    near(b.theirEnd, along(f, -1000n));
    assert.ok(b.theirEnd > b.track.left, "their end is inside the track: what stands goes past it");
});

test("ties of one unit drawn to one scale share their zero", () => {
    const f = frameOf([reach(bob), reach(carol), reach(frank)]);
    assert.deepEqual(f, { left: 20000n, span: 60000n });
    for (const t of [bob, carol, frank]) near(bar(t, f).zero, (20000 / 60000) * (1 - HEAD));
    assert.ok(bar(carol, f).track.width > bar(bob, f).track.width);
});

test("a tie with no good will either way still has a lane to pull the knob into", () => {
    const none = tie(0, 0, 0, 0);
    const f = frameOf([reach(none)], 2000n);
    assert.deepEqual(f, { left: 0n, span: 2000n });
    near(bar(none, f).knob, 0);
    assert.equal(pulledAlong(1 - HEAD, f, 100n), 2000n);
    assert.deepEqual(frameOf([]), { left: 0n, span: 1n });
    // That is for an empty lane alone: a small tie fills its own lane, whatever an empty one would hold.
    const small = tie(0, 150, 800, 400);
    assert.deepEqual(frameOf([reach(small)], 1000000n), { left: 400n, span: 1200n });
    near(bar(small, frameOf([reach(small)], 1000000n)).track.width, 1 - HEAD);
});

test("a pulled knob stands at a whole number of steps, from zero to the lane's end", () => {
    const f = frameOf([reach(bob)]);
    assert.equal(pulledAlong(0.84, f, 1000n), 10000n);
    assert.equal(pulledAlong(0.9, f, 1000n), 11000n);
    assert.equal(pulledAlong(0.42, f, 1000n), 0n);
    assert.equal(pulledAlong(0, f, 1000n), 0n, "over their side: zero, never below");
    assert.equal(pulledAlong(-3, f, 1000n), 0n);
    // The lane holds 200 / 0.84 = 238.09...: 138.09 past zero, so 138 at the most with a step of 1.00.
    assert.equal(pulledAlong(1, f, 1000n), 13000n);
    assert.equal(pulledAlong(7, f, 1000n), 13000n);
    assert.equal(pulledAlong(1, f, 100n), 13800n);
});

test("the ring: the largest side of a unit's ties is half of it", () => {
    const half = halfOf([reach(bob), reach(carol), reach(frank)]);
    assert.equal(half, 40000n);
    near(turn(40000n, half), 180);
    near(turn(10000n, half), 45);
    assert.equal(halfOf([]), 1n);
    assert.equal(halfOf([reach(tie(0, 0, 0, 0))], 500n), 500n);
    assert.equal(halfOf([reach(tie(0, 150, 800, 400))], 1000000n), 800n, "what an empty ring holds is for an empty ring alone");
    const r = ring(bob, half);
    assert.equal(r.side, "them");
    near(r.theirs, -45);
    near(r.yours, 45);
    near(r.stands, -15.75);
    near(r.over, -45);
    near(r.farthest, 360 - 45 - GAP);
    const c = ring(carol, half);
    near(c.yours, 180);
    near(c.theirs, -22.5);
    near(c.stands, 54);
    near(c.over, 180);
});

test("the ring draws what stands beyond a lowered end from that end on", () => {
    const half = 40000n;
    const c = ring(carol, half, 5000n);
    near(c.yours, 22.5);
    near(c.stands, 22.5);
    near(c.over, 54);
    const t = ring(tie(3000, 0, 2000, 1000), half);
    near(t.theirs, -4.5);
    near(t.stands, -4.5);
    near(t.over, -13.5);
    // Their side reaches as far as what stands: that is what your side must keep clear of.
    near(t.farthest, 360 - 13.5 - GAP);
});

test("points and arcs of the ring: clockwise from the top, their side the other way", () => {
    assert.deepEqual(point(0), [60, 14]);
    assert.deepEqual(point(90), [106, 60]);
    assert.deepEqual(point(-90), [14, 60]);
    assert.deepEqual(point(180), [60, 106]);
    assert.equal(arc(0, 90), "M60 14 A46 46 0 0 1 106 60");
    assert.equal(arc(0, -90), "M60 14 A46 46 0 0 0 14 60");
    assert.equal(arc(0, 270), "M60 14 A46 46 0 1 1 14 60");
    assert.equal(arc(30, 30), "M83 20.16");
    assert.equal(arc(0, 90, 50), "M60 10 A50 50 0 0 1 110 60");
});

test("a pointer's turn about the middle of the ring", () => {
    near(turnOf(0, -10), 0);
    near(turnOf(10, 0), 90);
    near(turnOf(0, 10), 180);
    near(turnOf(-10, 0), 270);
    near(turnOf(-10, -10), 315);
});

test("a knob pulled round the ring stops at the ends and does not jump across their side", () => {
    const half = 40000n;
    const far = ring(bob, half).farthest; // 303
    assert.deepEqual(pulledRound(90, 45, far, half, 1000n), { value: 20000n, turn: 90 });
    assert.deepEqual(pulledRound(46, 45, far, half, 1000n), { value: 10000n, turn: 46 });
    // Over their side, coming from near zero: it stays at zero. Coming from the far end: it stays there.
    assert.deepEqual(pulledRound(350, 10, far, half, 1000n), { value: 0n, turn: 0 });
    assert.deepEqual(pulledRound(320, 300, far, half, 1000n), { value: 67000n, turn: far });
    assert.deepEqual(pulledRound(303, 300, far, half, 1000n), { value: 67000n, turn: 303 });
    assert.deepEqual(pulledRound(0, 5, far, half, 1000n), { value: 0n, turn: 0 });
});

test("the knob's step: 1, 2 or 5 times a power of ten, at least 20 stops along the side", () => {
    assert.equal(stepOf(10000n), 500n);
    assert.equal(stepOf(40000n), 2000n);
    assert.equal(stepOf(2000n), 100n);
    assert.equal(stepOf(800n), 20n);
    assert.equal(stepOf(3000000n), 100000n);
    assert.equal(stepOf(19n), 1n);
    assert.equal(stepOf(0n), 1n);
    for (const span of [1n, 20n, 999n, 12345n, 9000000000000000n, 0xffff_ffff_ffff_ffffn]) {
        const step = stepOf(span);
        assert.ok(step >= 1n && (span < 20n || span / step >= 20n), `${span} by ${step}`);
        assert.match(step.toString(), /^[125]0*$/);
    }
});

test("the knob's keys", () => {
    assert.equal(keyed("ArrowRight", 10000n, 500n), 10500n);
    assert.equal(keyed("ArrowUp", 10000n, 500n), 10500n);
    assert.equal(keyed("ArrowLeft", 10000n, 500n), 9500n);
    assert.equal(keyed("ArrowDown", 200n, 500n), 0n, "never below zero");
    assert.equal(keyed("PageUp", 10000n, 500n), 12500n);
    assert.equal(keyed("PageDown", 10000n, 500n), 7500n);
    assert.equal(keyed("Home", 10000n, 500n), 0n);
    assert.equal(keyed("a", 10000n, 500n), null);
    assert.equal(keyed("Enter", 10000n, 500n), null);
});

// The vectors favor-core's tests hold for `written` and `shown` (core/src/lib.rs): the same strings on both sides.
test("an amount as it is written: two places at the least, further ones only where they say something, exactly", () => {
    const [USD, HOUR, PSI, XAU, BTC, ETH, KWD, JPY] = [2, 2, 4, 4, 8, 9, 3, 0];
    const vectors: [number, bigint, string][] = [
        [USD, 3000n, "30.00"],
        [USD, 1950n, "19.50"],
        [USD, 1n, "0.01"],
        [USD, 0n, "0.00"],
        [USD, 10000n, "100.00"],
        [USD, 0xffff_ffff_ffff_ffffn, "184467440737095516.15"],
        [HOUR, 150n, "1.50"],
        [PSI, 2000000n, "200.00"],
        [PSI, 12345n, "1.2345"],
        [PSI, 15000n, "1.50"],
        [PSI, 1n, "0.0001"],
        [XAU, 10010n, "1.001"],
        [BTC, 100000n, "0.001"],
        [BTC, 100000000n, "1.00"],
        [BTC, 1n, "0.00000001"],
        [BTC, 20000000000n, "200.00"],
        [ETH, 1500000000n, "1.50"],
        [ETH, 1n, "0.000000001"],
        [ETH, 0xffff_ffff_ffff_ffffn, "18446744073.709551615"],
        [KWD, 1500n, "1.50"],
        [KWD, 1n, "0.001"],
        [JPY, 7n, "7"],
        [JPY, 12345n, "12345"],
        [JPY, 0xffff_ffff_ffff_ffffn, "18446744073709551615"],
        // A unit of one place has its one.
        [1, 15n, "1.5"],
        [1, 10n, "1.0"],
    ];
    for (const [places, steps, text] of vectors) assert.equal(written(steps, places), text, `${steps} of ${places} places`);
});

test("what a person typed becomes a whole number of the unit's smallest steps, or nothing", () => {
    assert.equal(typed("20", 2), 2000n);
    assert.equal(typed(" 20.5 ", 2), 2050n);
    assert.equal(typed("0", 2), 0n);
    assert.equal(typed("7", 0), 7n);
    assert.equal(typed("0.001", 8), 100000n);
    assert.equal(typed("20.505", 2), null, "more places than the unit has");
    assert.equal(typed("7.0", 0), null, "a unit of no places takes no point");
    assert.equal(typed("5.", 2), null, "a point with nothing after it");
    // NO COMMA AND NO SPACE INSIDE: "1,5" is one and a half to half the world and must never become 15.
    for (const not of ["1,5", "1,000", "1,000.00", "1 000", "1.000,00"]) assert.equal(typed(not, 2), null, not);
    for (const not of ["", " ", "-1", "+1", "abc", ".5", "1e3", "1.2.3", "0x10", "٣"]) assert.equal(typed(not, 2), null, not);
    assert.equal(typed("18446744073709551615", 0), 0xffff_ffff_ffff_ffffn);
    assert.equal(typed("18446744073709551616", 0), null, "more than a UInt64 holds");
    assert.equal(typed("184467440737095516.16", 2), null);
    assert.equal(typed("0000000000000000000000001", 0), 1n);
    // What is written reads back as it was.
    for (const n of [0n, 1n, 99n, 100n, 1500n, 123456789n, 0xffff_ffff_ffff_ffffn]) for (const p of [0, 1, 2, 4, 8, 9]) assert.equal(typed(written(n, p), p), n);
});

test("a favor moves what stands along the lane, and never the good will (fault caught: a favor that changes what is extended)", () => {
    const bob: Drawn = { shownToYou: 3500n, shownByYou: 0n, youExtend: 10000n, theyExtend: 10000n };
    assert.equal(standsAt(bob), -3500n);
    // bob showed you 10.00 more: further on their side.
    assert.deepEqual(moved(bob, -1000n), { shownToYou: 4500n, shownByYou: 0n, youExtend: 10000n, theyExtend: 10000n });
    // bob recorded a favor of 50.00 you showed him: across zero, onto your side. Of the two, at most one is not zero.
    assert.deepEqual(moved(bob, 5000n), { shownToYou: 0n, shownByYou: 1500n, youExtend: 10000n, theyExtend: 10000n });
    assert.deepEqual(moved(bob, 3500n), { shownToYou: 0n, shownByYou: 0n, youExtend: 10000n, theyExtend: 10000n });
    assert.deepEqual(moved(bob, 0n), bob);
});

test("a move as it is drawn: what stays, what is taken away, what is added (fault caught: a return drawn as growth; a crossing of zero drawn on one side)", () => {
    // On their side, growing: what stood stays, the rest comes.
    assert.deepEqual(moveOf(-3500n, -4500n), { stays: { from: -3500n, to: 0n }, goes: null, comes: { from: -4500n, to: -3500n } });
    // On your side, shrinking (a favor returned): the part nearer zero stays, the rest goes.
    assert.deepEqual(moveOf(12000n, 10000n), { stays: { from: 0n, to: 10000n }, goes: { from: 10000n, to: 12000n }, comes: null });
    // All of it returned: nothing stays.
    assert.deepEqual(moveOf(12000n, 0n), { stays: null, goes: { from: 0n, to: 12000n }, comes: null });
    // From even: all of it comes.
    assert.deepEqual(moveOf(0n, -1000n), { stays: null, goes: null, comes: { from: -1000n, to: 0n } });
    // Across zero: what stood on your side goes, what stands after comes on theirs.
    assert.deepEqual(moveOf(1000n, -500n), { stays: null, goes: { from: 0n, to: 1000n }, comes: { from: -500n, to: 0n } });
    // Nothing moves.
    assert.deepEqual(moveOf(-3500n, -3500n), { stays: { from: -3500n, to: 0n }, goes: null, comes: null });
    assert.deepEqual(moveOf(0n, 0n), { stays: null, goes: null, comes: null });
});
