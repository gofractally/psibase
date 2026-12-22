import R from "@dimforge/rapier3d-compat";
import { createPegboard, pegLayout } from "./pegboard.js";
import { test } from "node:test";
import assert from "node:assert/strict";

await R.init();

test("One coin at a time rolls through the glass channel to the shelf", (t) => {
  let seed = 137,
    tick = 0,
    lastStrike,
    strikes;
  const pinHeads = pegLayout();
  const board = createPegboard(R, {
    pinHeads,
    random: () => (seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0) / 4294967296,
    sound: {
      pin() {
        assert.ok(tick - lastStrike >= 9);
        assert.ok(pinHeads.some((pin) => pin.last === tick / 120));
        lastStrike = tick;
        strikes++;
      },
    },
  });
  t.after(() => board.dispose());
  const xs = [-4.8, -4.79, -3.95, -3.16, -1.58, -0.79, 0, 0.79, 1.58, 3.16, 3.95, 4.79, 4.8];
  // Include evenly spaced lanes when timing the run. Edge lanes skip pegs.
  for (let i = -24; i <= 24; i++) xs.push(i / 5);
  const durations = [];
  for (const x of xs) {
    lastStrike = -Infinity;
    strikes = 0;
    assert.equal(board.drop(x), true);
    const coin = board.player;
    assert.equal(board.drop(-x), false);
    assert.ok(Math.abs(coin.translation().x - x) < 1e-5);
    let exit;
    const start = tick;
    while (!exit && tick - start < 360) {
      assert.equal(board.player, coin);
      assert.ok(Math.abs(coin.translation().z + 3.64) < 1e-5);
      exit = board.step(++tick / 120);
    }
    assert.ok(exit, "coin stalled at lane " + x);
    assert.ok(strikes >= 2);
    assert.ok(Math.abs(exit.x) <= 4.9 && exit.vy < 0);
    assert.ok(Math.abs(exit.vx) < 4 && exit.vy > -12);
    assert.ok(Number.isFinite(exit.vx) && Number.isFinite(exit.spin));
    const q = exit.rotation;
    assert.ok(Math.abs(1 - Math.hypot(q.x, q.y, q.z, q.w)) < 1e-5);
    durations.push((tick - start) / 120);
    assert.equal(board.player, null);
    assert.equal(board.step(++tick / 120), null);
  }
  const median = durations.sort((a, b) => a - b)[Math.floor(xs.length / 2)];
  assert.ok(median >= 1.2 && median <= 1.4);
  assert.ok(Math.max(...durations) < 1.7);
});

function replay(seed, aim) {
  let tick = 0,
    route;
  const pins = pegLayout();
  const board = createPegboard(R, {
    pinHeads: pins,
    random: () => (seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0) / 4294967296,
    sound: {
      pin() {
        route.push(pins.findIndex((pin) => pin.last === tick / 120));
      },
    },
  });
  try {
    return Array.from({ length: 48 }, () => {
      route = [];
      board.drop(aim);
      const start = tick;
      let exit;
      while (!exit && tick - start < 360) exit = board.step(++tick / 120);
      assert.ok(exit);
      return { path: route.join(","), lane: Math.round(exit.x / 1.58), x: exit.x };
    });
  } finally {
    board.dispose();
  }
}

test("Repeated drops vary their routes and remain reproducible with a fixed seed", () => {
  const center = replay(137, 0);
  assert.deepEqual(center, replay(137, 0));
  assert.ok(new Set(center.map((drop) => drop.path)).size >= 22);
  assert.ok(new Set(center.map((drop) => drop.lane)).size >= 5);
  const right = replay(137, 3.2);
  assert.ok(right.reduce((sum, drop) => sum + drop.x, 0) / right.length > 1.5);
  assert.ok(new Set(right.map((drop) => drop.path)).size >= 14);
});
