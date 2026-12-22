import * as T from "three";
import { createPegboard } from "./pegboard.js";
import { createTray } from "./tray.js";
import { RAMP, PUSHER, PUSHER_CENTER_Y, PUSHER_CENTER_Z } from "./layout.js";
export { pegLayout } from "./pegboard.js";

const dt = 1 / 120;
const substeps = 2;
const up = new T.Vector3(0, 1, 0);
const period = PUSHER.cycleSeconds;
function motor(t) {
  return PUSHER_CENTER_Z - PUSHER.travel * 0.5 * (1 - Math.cos((2 * Math.PI * t) / period));
}

export function mechanism(R, { pinHeads, carriage, tray, sound, onFall, random = Math.random }) {
  const board = createPegboard(R, { pinHeads, sound, random });
  const world = new R.World({ x: 0, y: -54, z: 0 });
  world.timestep = dt / substeps;
  world.numSolverIterations = 6;

  world.integrationParameters.normalizedPredictionDistance = 0.047;
  world.integrationParameters.normalizedAllowedLinearError = 0.00025;
  world.integrationParameters.contact_natural_frequency = 240;
  function wall(x, y, z, w, h, d) {
    world.createCollider(
      R.ColliderDesc.cuboid(w / 2, h / 2, d / 2)
        .setTranslation(x, y, z)
        .setFriction(0.34),
    );
  }
  // Nothing closes the front of the playfield. Loose coins can tumble
  // directly into the tray at any point during a stroke.
  world.createCollider(
    R.ColliderDesc.cuboid(5.39, 0.21, 5)
      .setTranslation(0, -0.21, 0)
      .setFriction(0.085)
      .setFrictionCombineRule(R.CoefficientCombineRule.Min),
  );
  wall(0, 1.99, -4.13, 11, 2, 0.38);
  // Bottom edge of the glass above the ramp.
  wall(0, 5.43, -3.102, 10.97, 7.38, 0.045);
  for (const side of [-1, 1]) wall(side * 5.61, 1, 0, 0.54, 4, 10.8);
  world.createCollider(
    R.ColliderDesc.cuboid(RAMP.width / 2, RAMP.height / 2, RAMP.depth / 2)
      .setTranslation(0, RAMP.y, RAMP.z)
      .setRotation(new T.Quaternion().setFromAxisAngle(new T.Vector3(1, 0, 0), RAMP.angle))
      .setFriction(0.12)
      .setRestitution(0.08),
  );
  const bin = createTray(R, world, wall, tray);
  const ram = world.createRigidBody(
    R.RigidBodyDesc.kinematicPositionBased().setTranslation(0, PUSHER_CENTER_Y, motor(0)),
  );
  world.createCollider(
    R.ColliderDesc.cuboid(PUSHER.width / 2, (PUSHER.top - PUSHER.bottom) / 2, PUSHER.depth / 2)
      .setFriction(0.115)
      .setFrictionCombineRule(R.CoefficientCombineRule.Min)
      .setContactSkin(0.015),
    ram,
  );
  const loose = [],
    bodies = [];
  const fallen = new Set();
  let time = 0,
    player = null,
    count = 0,
    started = false;
  function coin(x, y, z, rotation) {
    const b = world.createRigidBody(
      R.RigidBodyDesc.dynamic()
        .setTranslation(x, y, z)
        .setRotation(rotation ?? new T.Quaternion().setFromAxisAngle(up, random() * Math.PI * 2))
        .setLinearDamping(0.38)
        .setAngularDamping(0.82),
    );
    world.createCollider(
      R.ColliderDesc.roundCylinder(0.0275, 0.45, 0.045).setFriction(0.31).setRestitution(0.05),
      b,
    );
    loose.push(b);
    return b;
  }
  // Settle the initial cabinet from staggered pours with the motor running.
  function scatter(count, z0, z1, y) {
    const points = [];
    for (let n = 0; n < 400 && points.length < count; n++) {
      const x = (random() - 0.5) * 9.58,
        z = z0 + random() * (z1 - z0);
      if (points.some((p) => (p.x - x) ** 2 + (p.z - z) ** 2 < 1.04)) continue;
      const q = new T.Quaternion().setFromEuler(
        new T.Euler((random() - 0.5) * 0.16, random() * Math.PI * 2, (random() - 0.5) * 0.16, "YXZ"),
      );
      coin(x, y + random() * 0.03, z, q);
      points.push({ x, z });
    }
  }
  for (let layer = 0; layer < 6; layer++) scatter(24, -0.31, 4.78, 0.16 + 0.36 * layer);
  scatter(14, -3.03, -1.43, PUSHER.top + 0.16);
  scatter(10, -3.03, -1.43, PUSHER.top + 0.52);

  function drive(t) {
    // Wake the rim before impact so the blade never steps into a sleeping pile.
    const front = motor(t) + PUSHER.depth / 2;
    if (motor(t) > carriage.position.z) {
      for (const b of loose) {
        if (!b.isSleeping()) continue;
        const p = b.translation();
        if (p.z < front + 0.59 && p.y < PUSHER.top + 0.51) b.wakeUp();
      }
    }
    for (let sub = 1; sub <= substeps; sub++) {
      const now = t - dt + sub * world.timestep;
      ram.setNextKinematicTranslation({ x: 0, y: PUSHER_CENTER_Y, z: motor(now) });
      bin.step(now);
      world.step();
    }
    carriage.position.z = ram.translation().z;
  }
  function track(loading) {
    for (let i = loose.length - 1; i >= 0; i--) {
      const b = loose[i],
        p = b.translation();
      if (p.y < -0.68 && p.z > 4.9 && !fallen.has(b)) {
        fallen.add(b);
        if (!loading && started) {
          onFall(++count);
          sound.fall();
        }
      }
      if (p.y < -3.1 || (loading && fallen.has(b))) {
        fallen.delete(b);
        if (b === player) player = null;
        world.removeRigidBody(b);
        loose.splice(i, 1);
      }
    }
  }
  function sync() {
    bodies.length = 0;
    bodies.push(...loose);
    if (board.player) bodies.push(board.player);
  }
  for (let i = -Math.round((2 * period) / dt) + 1; i <= 0; i++) {
    drive(i * dt);
    track(true);
  }
  sync();

  function step() {
    time += dt;
    const phase = time % period;
    if (board.player && phase >= period / 2 && phase - dt < period / 2) sound.slide();
    drive(time);
    track(false);
    const exit = board.step(time);
    if (exit) {
      // Preserve the pose and momentum at the mouth of the glass guide.
      // Contact with the angled plate tips the coin.
      player = coin(exit.x, exit.y, exit.z, exit.rotation);
      player.enableCcd(true);
      player.setLinvel({ x: exit.vx, y: exit.vy, z: 0 }, true);
      player.setAngvel({ x: 0, y: 0, z: exit.spin }, true);
    }
    sync();
  }
  return {
    bodies,
    step,
    timestep: dt,
    get time() {
      return time;
    },
    get trayCount() {
      return fallen.size;
    },
    get trayOpen() {
      return bin.active;
    },
    openTray() {
      bin.open(time);
    },
    get busy() {
      return !!board.player;
    },
    get player() {
      return board.player ?? player;
    },
    drop(x) {
      if (!board.drop(x)) return false;
      started = true;
      player = null;
      sync();
      return true;
    },
    dispose() {
      board.dispose();
      world.free();
    },
  };
}
