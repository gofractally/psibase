// Shared coordinates for the rendered pegs and their collision shapes.
export function pegLayout() {
  const pegs = [];
  for (let row = 0; row < 5; row++)
    for (let j = 0; j < 6 + (row % 2); j++) {
      // Keep the outer pin close enough to the wall to deflect a rim shot inward.
      const lane = (j - (5 + (row % 2)) / 2) * 1.58;
      const x = Math.abs(lane) > 4.6 ? 5.11 * Math.sign(lane) : lane,
        y = 2.64 + row * 1.18;
      pegs.push({ x, y });
    }
  return pegs;
}
const UPRIGHT = { x: Math.SQRT1_2, y: 0, z: 0, w: Math.SQRT1_2 };
const Z = -3.64;

// The narrow glass channel keeps the coin upright. Use its own gravity
// and drag here so changes to the pile solver never speed up the descent.
export function createPegboard(R, { pinHeads, sound, random = Math.random }) {
  const world = new R.World({ x: 0, y: -34, z: 0 });
  const events = new R.EventQueue(true);
  const pins = new Map();
  const peg = R.ColliderDesc.cylinder(0.35, 0.15).setRotation(UPRIGHT).setFriction(0.16).setRestitution(0.36);
  for (const pin of pinHeads) {
    const c = world.createCollider(peg.setTranslation(pin.x, pin.y, Z));
    pins.set(c.handle, pin);
  }
  for (const side of [-1, 1]) {
    world.createCollider(
      R.ColliderDesc.cuboid(0.14, 4.4, 0.45)
        .setTranslation(side * 5.51, 5, Z)
        .setFriction(0.12)
        .setRestitution(0.22),
    );
  }
  const coin = R.ColliderDesc.roundCylinder(0.052, 0.475, 0.02)
    .setFriction(0.16)
    .setRestitution(0.36)
    .setActiveEvents(R.ActiveEvents.COLLISION_EVENTS);
  let player = null;
  let lastPin, lastStrike, age;

  function drop(x) {
    if (player) return false;
    age = 0;
    lastPin = null;
    lastStrike = -Infinity;
    // The slot fixes the entry point. Each release has its own velocity
    // and spin, so a centered coin can roll to either side of the first peg.
    const vx = (random() - 0.5) * 7;
    player = world.createRigidBody(
      R.RigidBodyDesc.dynamic()
        .setTranslation(x, 8.25, Z)
        .setRotation(UPRIGHT)
        .enabledTranslations(true, true, false)
        .enabledRotations(false, false, true)
        .setLinvel(vx, -0.1 - 0.85 * random(), 0)
        .setAngvel({ x: 0, y: 0, z: -vx + (random() - 0.5) * 18 })
        .setAngularDamping(0.05)
        .setCanSleep(false),
    );
    world.createCollider(coin, player);
    return true;
  }

  function step(time) {
    if (!player) return null;
    // Run the board 55% faster and ease back to the deck clock over
    // the final coin diameter. The shelf inherits the actual velocities.
    const height = player.translation().y;
    const remaining = Math.max(0, Math.min(1, height - 1.8));
    world.timestep = (1 + 0.55 * remaining) / 120;
    const v = player.linvel();
    age += world.timestep;
    // Vary channel drag gently with progress. Edge paths have fewer
    // impacts, while a coin that hits every row needs less drag.
    const lead = 8.25 - height - 3.25 * age;
    player.setLinearDamping(1.8 + Math.max(-0.65, Math.min(1.6, lead * 0.95)));
    // A perfectly round coin can balance on a peg crown. Nudge it only
    // when almost stationary directly on that crown, along its current roll.
    if (Math.abs(v.x) < 0.6 && Math.abs(v.y) < 0.6) {
      const p = player.translation();
      const crown = pinHeads.find(
        (pin) => Math.abs(pin.x - p.x) < 0.19 && p.y > pin.y + 0.6 && p.y < pin.y + 0.68,
      );
      if (crown) {
        const side = Math.sign(p.x - crown.x + v.x * 0.1) || 1;
        player.setLinvel({ x: 1.1 * side, y: v.y, z: 0 }, true);
      }
    }
    world.step(events);
    events.drainCollisionEvents((a, b, started) => {
      if (!started) return;
      const pin = pins.get(a) ?? pins.get(b);
      if (!pin || pin === lastPin || time - lastStrike < 0.075) return;
      lastPin = pin;
      lastStrike = time;
      pin.last = time;
      sound.pin(Math.hypot(v.x, v.y));
    });

    const p = player.translation();
    if (p.y > 1.8) return null;
    const { x: vx, y: vy } = player.linvel();
    const exit = { x: p.x, y: p.y, z: p.z, vx, vy, rotation: player.rotation(), spin: player.angvel().z };
    world.removeRigidBody(player);
    player = null;
    return exit;
  }

  return {
    drop,
    step,
    get player() {
      return player;
    },
    dispose() {
      events.free();
      world.free();
    },
  };
}
