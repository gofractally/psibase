// The knob's state (knob.ts), alone: no page.
import assert from "node:assert/strict";
import { test } from "node:test";

import { type Did, type Knob, atRest, did, drawnAt, wanted } from "./knob";

type Scale = { name: string };
const A: Scale = { name: "as it was when the pull began" };
const B: Scale = { name: "another" };
const RECORDED = 10000n;

/** One thing after another; what the page was told to do along the way. */
const run = (events: Did<Scale>[], from: Knob<Scale> = atRest()) => {
    let knob = from;
    const told = [];
    for (const e of events) {
        const next = did(knob, e);
        knob = next.knob;
        if (next.then) told.push(next.then);
    }
    return { knob, told };
};
const down: Did<Scale> = { on: "down", yours: RECORDED, scale: A };
const up: Did<Scale> = { on: "up", recorded: RECORDED };

test("at rest the knob is drawn where the good will is recorded, and nothing is asked for", () => {
    assert.equal(drawnAt(atRest(), RECORDED), RECORDED);
    assert.equal(wanted(atRest(), RECORDED), null);
});

test("a press without a pull asks for the exact amount, and leaves nothing asked for", () => {
    const { knob, told } = run([down, up]);
    assert.deepEqual(told, [{ exact: true }]);
    assert.deepEqual(knob, atRest());
});

test("a pull moves what is drawn; letting go sets nothing: the amount is asked for, and waits", () => {
    const pulled = run([down, { on: "moved", value: 12000n }, { on: "moved", value: 15000n }]);
    assert.equal(drawnAt(pulled.knob, RECORDED), 15000n);
    assert.equal(wanted(pulled.knob, RECORDED), null, "not asked for while it is still held");
    assert.deepEqual(pulled.knob.held, A, "the scale is held as it was");
    const let_go = run([up], pulled.knob);
    assert.deepEqual(let_go.told, [], "NOTHING IS SET BY LETTING GO");
    assert.equal(wanted(let_go.knob, RECORDED), 15000n);
    assert.equal(drawnAt(let_go.knob, RECORDED), 15000n);
    assert.equal(let_go.knob.held, null, "the scale fits again");
});

test("Set hands over what was asked for, once; Cancel forgets it", () => {
    const asked = run([down, { on: "moved", value: 15000n }, up]).knob;
    const set = run([{ on: "set" }, { on: "set" }], asked);
    assert.deepEqual(set.told, [{ set: 15000n }]);
    assert.deepEqual(set.knob, atRest());
    const cancelled = run([{ on: "cancel" }, { on: "set" }], asked);
    assert.deepEqual(cancelled.told, []);
    assert.equal(drawnAt(cancelled.knob, RECORDED), RECORDED);
});

test("Set with nothing asked for, or while the knob is held, does nothing", () => {
    assert.deepEqual(run([{ on: "set" }]).told, []);
    const asked = run([down, { on: "moved", value: 15000n }, up]).knob;
    assert.deepEqual(run([down, { on: "set" }], asked).told, []);
});

test("pulled back to where it is recorded, nothing is asked for", () => {
    const { knob, told } = run([down, { on: "moved", value: 15000n }, { on: "moved", value: RECORDED }, up]);
    assert.deepEqual(told, []);
    assert.equal(knob.asked, null);
});

test("what was asked for is over once it is what is recorded", () => {
    const asked = run([down, { on: "moved", value: 15000n }, up]).knob;
    assert.equal(wanted(asked, 15000n), null);
    assert.equal(drawnAt(asked, 15000n), 15000n);
    // Something else was recorded meanwhile: what was asked for still is.
    assert.equal(wanted(asked, 12000n), 15000n);
});

test("a press while an amount waits asks for the exact amount and keeps what waits", () => {
    const asked = run([down, { on: "moved", value: 15000n }, up]).knob;
    const pressed = run([{ on: "down", yours: 15000n, scale: B }, { on: "up", recorded: RECORDED }], asked);
    assert.deepEqual(pressed.told, [{ exact: true }]);
    assert.equal(wanted(pressed.knob, RECORDED), 15000n);
});

test("a pointer the system took away leaves everything as it was", () => {
    const { knob, told } = run([down, { on: "moved", value: 15000n }, { on: "lost" }]);
    assert.deepEqual(told, []);
    assert.deepEqual(knob, atRest());
    const asked = run([down, { on: "moved", value: 15000n }, up]).knob;
    assert.equal(wanted(run([{ on: "down", yours: 15000n, scale: B }, { on: "moved", value: 3000n }, { on: "lost" }], asked).knob, RECORDED), 15000n);
});

test("a second finger does not take the knob from the first", () => {
    const { knob } = run([down, { on: "moved", value: 15000n }, { on: "down", yours: 1n, scale: B }]);
    assert.deepEqual(knob.pull, { value: 15000n, moved: true });
    assert.deepEqual(knob.held, A);
});

test("a move or a let-go with no pull is nothing", () => {
    assert.deepEqual(run([{ on: "moved", value: 5n }, up]), { knob: atRest(), told: [] });
});

test("keys ask for an amount as a pull does, holding the scale while the knob fits in it", () => {
    const one = run([{ on: "key", to: 10500n, recorded: RECORDED, scale: A, fits: true }]);
    assert.equal(wanted(one.knob, RECORDED), 10500n);
    assert.equal(one.knob.stepping, true);
    assert.deepEqual(one.knob.held, A);
    // The next key is given the scale as it is drawn (the held one): it stays the first.
    const two = run([{ on: "key", to: 11000n, recorded: RECORDED, scale: B, fits: true }], one.knob);
    assert.deepEqual(two.knob.held, A);
    // Past the end of the lane: fit again.
    const three = run([{ on: "key", to: 99000n, recorded: RECORDED, scale: A, fits: false }], two.knob);
    assert.equal(three.knob.held, null);
    assert.equal(wanted(three.knob, RECORDED), 99000n);
    // Stepped back to where it is recorded: nothing is asked for.
    assert.equal(run([{ on: "key", to: RECORDED, recorded: RECORDED, scale: A, fits: true }], three.knob).knob.asked, null);
    assert.deepEqual(one.told.concat(two.told, three.told), []);
});

test("leaving the knob ends the run of keys: the scale fits again, what was asked for still waits", () => {
    const stepped = run([{ on: "key", to: 10500n, recorded: RECORDED, scale: A, fits: true }]).knob;
    const left = run([{ on: "blur" }], stepped).knob;
    assert.deepEqual(left, { asked: 10500n, pull: null, held: null, stepping: false });
    // While it is held down, a blur changes nothing.
    const held = run([down, { on: "moved", value: 15000n }]).knob;
    assert.deepEqual(run([{ on: "blur" }], held).knob, held);
});

test("a key while the knob is held down is nothing", () => {
    const held = run([down, { on: "moved", value: 15000n }]).knob;
    assert.deepEqual(run([{ on: "key", to: 1n, recorded: RECORDED, scale: B, fits: true }], held).knob, held);
});
