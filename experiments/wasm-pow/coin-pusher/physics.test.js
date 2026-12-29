import R from "@dimforge/rapier3d-compat";
import { mechanism, pegLayout } from "./physics.js";
import { PUSHER, PUSHER_CENTER_Z, PUSHER_CENTER_Y, DROP_MS } from "./layout.js";
import { test } from "node:test";
import assert from "node:assert/strict";
await R.init();
const workTicks = Math.round((DROP_MS / 1000) * 120);
const maxStep = (Math.PI * PUSHER.travel) / (PUSHER.cycleSeconds * 120) + 1e-6;
function setup(t) {
  let seed = 521;
  const random = () => (seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0) / 4294967296;
  let strikes = 0;
  const sound = {
    slide() {},
    pin() {
      strikes++;
    },
    fall() {},
  };
  let count = 0;
  const tray = { position: {} },
    carriage = { position: {} };
  const sim = mechanism(R, {
    carriage,
    tray,
    sound,
    pinHeads: pegLayout(),
    onFall: (n) => {
      assert.equal(n, count + 1);
      count = n;
    },
    random,
  });
  t.after(() => sim.dispose());
  return {
    sim,
    tray,
    carriage,
    ticks(n) {
      while (n-- > 0) sim.step();
    },
    get count() {
      return count;
    },
    get strikes() {
      return strikes;
    },
  };
}
test("The motor runs through a drop and its return does not tow the whole pile", (t) => {
  const rig = setup(t),
    { sim, carriage } = rig;
  assert.ok(sim.bodies.every((b) => b.isDynamic()));
  assert.ok(sim.bodies.some((b) => b.translation().y < 0.08));
  let advance = 0,
    retreat = 0;
  const half = Math.round(PUSHER.cycleSeconds / 2 / sim.timestep);
  for (let phase = 0; phase < 8; phase++) {
    if (phase % 2 === 0) {
      const n = sim.bodies.length;
      assert.ok(sim.drop(phase - 3));
      assert.equal(sim.drop(0), false);
      assert.equal(sim.bodies.length, n + 1);
    }
    const before = new Map(
      sim.bodies.filter((b) => b !== sim.player && b.translation().y > 0).map((b) => [b, b.translation().z]),
    );
    for (let i = 0; i < half; i++) {
      const old = carriage.position.z;
      sim.step();
      const z = carriage.position.z;
      assert.ok(Math.abs(old - z) < maxStep);
      const expected =
        PUSHER_CENTER_Z -
        (PUSHER.travel / 2) * (1 - Math.cos((2 * Math.PI * sim.time) / PUSHER.cycleSeconds));
      assert.ok(Math.abs(z - expected) < 1e-6);
    }
    for (const b of sim.bodies) {
      if (!before.has(b) || b.translation().y < 0) continue;
      const dz = b.translation().z - before.get(b);
      if (phase % 2 === 1) advance += Math.max(0, dz);
      else retreat += Math.max(0, -dz);
    }
  }
  assert.ok(rig.strikes > 4);
  assert.ok(advance > retreat, `forward ${advance}, reverse ${retreat}`);
});

test("Only actual lip crossings count and no extra coins spawn between drops", (t) => {
  const rig = setup(t),
    { sim, carriage, tray } = rig;
  const blade = new R.Cuboid(PUSHER.width / 2, (PUSHER.top - PUSHER.bottom) / 2, PUSHER.depth / 2);
  const disc = new R.RoundCylinder(0.0525, 0.475, 0.02);
  const identity = { x: 0, y: 0, z: 0, w: 1 };
  rig.ticks(448);
  assert.equal(rig.count, 0);
  const passed = new Set(),
    nearLip = new Set();
  for (const b of sim.bodies) if (b.translation().y < -0.68) passed.add(b);
  const initial = passed.size;
  let opened = false,
    closed = false,
    peakPenetration = 0;
  function step() {
    const n = sim.bodies.length;
    sim.step();
    assert.ok(sim.bodies.length <= n);
    if (tray.position.z < -1.4) opened = true;
    if (opened && tray.position.z === 0) closed = true;
    const center = { x: 0, y: PUSHER_CENTER_Y, z: carriage.position.z };
    for (const b of sim.bodies) {
      const p = b.translation();
      if (p.z > 4.85 && p.y > -0.3) nearLip.add(b);
      if (p.y < -0.68 && p.z > 4.9 && !passed.has(b)) {
        assert.ok(nearLip.has(b), "fall has to come from the visible pile");
        passed.add(b);
      }
      if (p.z > center.z + PUSHER.depth / 2 + 0.51 || p.y > PUSHER.top + 0.51) continue;
      const contact = blade.contactShape(center, identity, disc, p, b.rotation(), 0);
      if (contact) peakPenetration = Math.max(peakPenetration, -contact.distance);
    }
    assert.equal(rig.count, passed.size - initial);
  }
  for (let i = 2; i < 12; i++) {
    assert.ok(sim.drop(((i * 4.81) % 9.6) - 4.8));
    for (let k = 0; k < workTicks + 20; k++) step();
    assert.equal(sim.busy, false);
    const standing = sim.bodies.filter((b) => {
      const q = b.rotation();
      return b.translation().y > 0 && Math.abs(1 - 2 * (q.x * q.x + q.z * q.z)) < 0.2;
    });
    assert.ok(standing.length <= 4, "too many discs balanced on edge");
  }
  for (let i = 0; i < 510; i++) step();
  assert.ok(rig.count > 0);
  // A long run without a hashing win must leave every fallen coin in the tray.
  assert.equal(opened, false);
  assert.equal(sim.trayCount, passed.size);
  assert.equal(sim.trayOpen, false);
  assert.equal(tray.position.z, 0);
  const banked = sim.trayCount;
  const before = rig.count;
  sim.openTray();
  for (let i = 0; i < 235; i++) step();
  assert.ok(opened && closed);
  assert.equal(sim.trayOpen, false);
  assert.ok(sim.trayCount < banked);
  assert.ok(rig.count >= before);
  const held = sim.trayCount;
  rig.ticks(400);
  assert.ok(sim.trayCount >= held);
  assert.equal(tray.position.z, 0);
  assert.ok(peakPenetration < 0.01, `maximum compression was ${peakPenetration} coin diameters`);
});
