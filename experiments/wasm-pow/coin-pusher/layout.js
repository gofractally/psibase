// Dimensions in coin diameters. +Z is toward the payout tray.
export const PUSHER = Object.freeze({
  width: 10.65,
  depth: 3.4,
  bottom: 0.014,
  top: 0.98,
  forwardZ: -0.88,
  travel: 1.48,
  cycleSeconds: 2.1,
});
export const PUSHER_CENTER_Y = (PUSHER.top + PUSHER.bottom) / 2;
export const PUSHER_CENTER_Z = PUSHER.forwardZ - PUSHER.depth / 2;
export const DROP_MS = 1700;
// The sloping nickel lip under the peg channel. A single transform
// defines its visible plate and the contact surface in the cabinet.
export const RAMP = Object.freeze({
  z: -3.752,
  y: 1.154,
  depth: 0.62,
  height: 0.048,
  angle: 0.52,
  width: 10.76,
});
