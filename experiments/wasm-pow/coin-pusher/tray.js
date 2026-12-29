// The front and side glass keep accumulated coins inside the tray.
// Only its floor moves. Coins stay in the main physics world throughout.
export function createTray(R, world, wall, tray) {
  wall(0, -1.63, 5.09, 11.38, 2.45, 0.48);
  wall(0, -1.35, 6.66, 11.8, 3, 0.21);
  for (const side of [-1, 1]) wall(side * 5.87, -1.35, 5.99, 0.51, 3, 1.52);
  const floor = world.createRigidBody(
    R.RigidBodyDesc.kinematicPositionBased().setTranslation(0, -2.09, 5.92),
  );
  world.createCollider(R.ColliderDesc.cuboid(5.66, 0.11, 0.68).setFriction(0.34), floor);

  tray.position.z = 0;
  const travel = 0.4;
  const duration = 1.42;
  let openAt = Infinity,
    queued = Infinity;
  return {
    open(time) {
      // Give the win chime a short lead. If the frame rate is very low,
      // queue a second win after the floor returns without snapping it shut.
      if (openAt === Infinity) openAt = time + 0.14;
      else queued = Math.max(openAt + duration, time + 0.14);
    },
    get active() {
      return openAt !== Infinity;
    },
    step(time) {
      if (time < openAt) return;
      const t = time - openAt;
      const f = Math.max(0, Math.min(1, t / travel, (duration - t) / travel));
      tray.position.z = f > 0 ? -1.6 * f * f * (3 - 2 * f) : 0;
      floor.setNextKinematicTranslation({ x: 0, y: -2.09, z: 5.92 + tray.position.z });
      if (t >= duration) {
        openAt = queued;
        queued = Infinity;
      }
    },
  };
}
