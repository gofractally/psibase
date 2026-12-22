import { test } from "node:test";
import assert from "node:assert/strict";
import * as T from "three";
import { keyboardAim, rig } from "./camera.js";

test("Hover, clicking and orbiting leave aim alone. A captured drag sets and holds the next drop.", (t) => {
  globalThis.document = { querySelectorAll: () => [] };
  globalThis.window = { devicePixelRatio: 1 };
  t.after(() => {
    delete globalThis.document;
    delete globalThis.window;
  });
  const stage = {
    style: {},
    clientWidth: 1320,
    clientHeight: 830,
    setPointerCapture() {},
    getBoundingClientRect() {
      return { width: 1320, height: 830, left: 0, top: 0 };
    },
  };
  const camera = new T.PerspectiveCamera(40, 1, 0.1, 165);
  const pointer = new T.Group();
  const render = rig(
    stage,
    { setPixelRatio() {}, setSize() {} },
    camera,
    pointer,
    (x) => (pointer.position.x = x),
  );
  render(1 / 60);
  function point(x, y, z) {
    const p = new T.Vector3(x, y, z).project(camera);
    return {
      clientX: 660 * (1 + p.x),
      clientY: 415 * (1 - p.y),
      pointerId: 9,
      pointerType: "mouse",
      button: 0,
      isPrimary: true,
    };
  }
  const middle = point(0, 9, -2.9),
    right = point(3.5, 9, -2.9),
    left = point(-4, 6, -3.64);
  stage.onpointermove(left);
  stage.onpointermove(right);
  stage.onpointerdown(left);
  stage.onpointerup(left);
  assert.equal(pointer.position.x, 0);
  stage.onpointerdown(middle);
  stage.onpointermove(right);
  stage.onpointerup(right);
  stage.onpointermove(left);
  assert.ok(Math.abs(pointer.position.x - 3.5) < 0.001);
  stage.onpointerdown(right);
  stage.onpointercancel(right);
  stage.onpointermove(middle);
  assert.ok(Math.abs(pointer.position.x - 3.5) < 0.001);
  stage.onpointerdown(point(0, 4, -3.64));
  stage.onpointermove(left);
  stage.onpointerup(left);
  assert.ok(Math.abs(pointer.position.x + 4) < 0.001);
  const base = point(0, 0, 5);
  stage.onpointerdown(base);
  stage.onpointermove(right);
  stage.onpointerup(right);
  render(1 / 60);
  assert.ok(Math.abs(pointer.position.x + 4) < 0.001);
});

test("Arrow taps nudge aim, holds glide continuously and focus loss clears movement", () => {
  let x = 0;
  const aimKeys = keyboardAim((delta) => (x += delta));
  const left = { key: "ArrowLeft", preventDefault() {} };
  const right = { key: "ArrowRight", preventDefault() {} };
  aimKeys.down(right);
  aimKeys.up(right);
  aimKeys.step(1);
  assert.equal(x, 0.12);
  aimKeys.down(left);
  aimKeys.down({ ...left, repeat: true });
  aimKeys.step(0.12);
  assert.equal(x, 0);
  for (let i = 0; i < 60; i++) aimKeys.step(1 / 60);
  assert.ok(Math.abs(x + 4.2) < 1e-8);
  aimKeys.down(right);
  const held = x;
  aimKeys.step(0.25);
  assert.equal(x, held);
  aimKeys.up(left);
  aimKeys.step(0.25);
  assert.ok(x > held);
  const released = x;
  aimKeys.reset();
  aimKeys.down({ ...right, repeat: true });
  aimKeys.down({
    ...left,
    metaKey: true,
    preventDefault() {
      assert.fail("browser shortcut intercepted");
    },
  });
  aimKeys.step(0.25);
  assert.equal(x, released);
});
