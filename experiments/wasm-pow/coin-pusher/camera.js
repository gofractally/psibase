import * as T from "three";
export function rig(stage, renderer, camera, pointer, aim) {
  const views = [
    { yaw: -0.34, pitch: 0.46, focus: [0, 3.56, 0], distance: 26, span: 20.5 },
    { yaw: 0.12, pitch: 0.125, focus: [0, 5.45, -3.66], distance: 15, span: 9.8 },
    { yaw: -0.21, pitch: 0.64, focus: [0, -0.61, 2.47], distance: 15, span: 11.8 },
    { yaw: 0.94, pitch: 0.375, focus: [0, 3.37, 0], distance: 28, span: 20.4 },
  ];
  const target = new T.Vector3(),
    focus = new T.Vector3();
  const plane = new T.Plane(new T.Vector3(0, 0, 1), 3.64),
    rail = new T.Plane(new T.Vector3(0, 0, 1), 2.9),
    ray = new T.Raycaster(),
    hit = new T.Vector3();
  const buttons = Array.from(document.querySelectorAll("[data-view]"));
  let yaw,
    pitch,
    span,
    distance,
    a,
    b,
    d,
    h,
    zoom = 1,
    grab = null,
    w = 0,
    r = 0,
    mode = 0;
  function view(i) {
    mode = i;
    buttons.forEach((el, k) => el.setAttribute("aria-pressed", String(i === k)));
    const v = views[i];
    target.fromArray(v.focus);
    a = v.yaw;
    b = v.pitch;
    d = v.distance;
    h = v.span;
    zoom = 1;
  }
  view(0);
  yaw = a;
  pitch = b;
  span = h;
  distance = d;
  focus.copy(target);
  buttons.forEach((el, i) => (el.onclick = () => view(i)));
  function render(dt) {
    const t = 1 - Math.exp(-Math.min(0.1, dt) * (grab ? 24 : 7.4));
    yaw += (a - yaw) * t;
    pitch += (b - pitch) * t;
    span += (h * zoom - span) * t;
    distance += (d - distance) * t;
    focus.lerp(target, t);
    if (w !== stage.clientWidth || r !== stage.clientHeight) {
      w = stage.clientWidth;
      r = stage.clientHeight;
      renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 1.65, 1670 / Math.max(w, r)));
      renderer.setSize(w, r, false);
    }
    const mobile = w <= r;
    camera.position
      .set(Math.sin(yaw) * Math.cos(pitch), Math.sin(pitch), Math.cos(yaw) * Math.cos(pitch))
      .multiplyScalar(distance)
      .add(focus);
    camera.lookAt(focus);
    camera.aspect = w / r;
    const needWidth = (mode === 1 ? 12 : mode === 2 ? 15.8 : 17.8) * zoom;
    // Keep the bottom readout above the camera controls on short phones.
    const visibleHeight = mobile ? T.MathUtils.clamp(1 - 252 / r, 0.42, 0.63) : 0.925;
    const vf = Math.max(span / visibleHeight, (needWidth * r) / (w * (mobile ? 0.955 : 0.71)));
    camera.fov = T.MathUtils.radToDeg(2 * Math.atan2(vf * 0.5, distance));
    // Keep the near arcade wall behind the near clip plane while orbiting.
    camera.near = Math.max(0.1, distance - 13.5);
    camera.updateProjectionMatrix();
    camera.projectionMatrix.elements[8] = mobile ? 0 : -0.258;
    camera.projectionMatrix.elements[9] = mobile
      ? -Math.min(0.32, Math.max(0.165, 355 / r - 0.26))
      : mode === 0 || mode === 3
        ? -0.09
        : 0.015;
    camera.projectionMatrixInverse.copy(camera.projectionMatrix).invert();
    camera.updateMatrixWorld();
  }
  // Hit testing is read-only. Only a captured drag can move the rail.
  function project(e, surface) {
    const rect = stage.getBoundingClientRect();
    ray.setFromCamera(
      {
        x: (2 * (e.clientX - rect.left)) / rect.width - 1,
        y: 1 - (2 * (e.clientY - rect.top)) / rect.height,
      },
      camera,
    );
    return ray.ray.intersectPlane(surface, hit);
  }
  function targetAt(e) {
    if (project(e, rail) && Math.abs(hit.x - pointer.position.x) <= 0.88 && hit.y >= 8.18 && hit.y <= 9.42)
      return "rail";
    if (project(e, plane) && Math.abs(hit.x) <= 5.58 && hit.y >= 1.81 && hit.y <= 9.4) return "board";
    return "orbit";
  }
  function cursor(target) {
    return target === "orbit" ? "grab" : "ew-resize";
  }
  stage.onpointerdown = (e) => {
    if (e.button || !e.isPrimary || grab) return;
    const target = targetAt(e);
    const offset = target === "rail" ? pointer.position.x - hit.x : 0;
    grab = { id: e.pointerId, target, offset, x: e.clientX, y: e.clientY, a, b, drag: false };
    stage.setPointerCapture(e.pointerId);
    stage.style.cursor = cursor(target);
  };
  stage.onpointermove = (e) => {
    if (!grab) {
      if (e.pointerType === "mouse") stage.style.cursor = cursor(targetAt(e));
      return;
    }
    if (e.pointerId !== grab.id) return;
    const dx = e.clientX - grab.x,
      dy = e.clientY - grab.y;
    if (!grab.drag && Math.hypot(dx, dy) <= 4) return;
    grab.drag = true;
    if (grab.target !== "orbit") {
      if (project(e, grab.target === "rail" ? rail : plane))
        aim(T.MathUtils.clamp(hit.x + grab.offset, -4.8, 4.8));
      return;
    }
    a = T.MathUtils.clamp(grab.a - dx * 0.006, -1.29, 1.29);
    b = T.MathUtils.clamp(grab.b + dy * 0.004, 0.05, 1.32);
    stage.style.cursor = "grabbing";
  };
  function endDrag(e) {
    if (grab?.id !== e.pointerId) return;
    grab = null;
    stage.style.cursor = "grab";
  }
  stage.onpointerup = endDrag;
  stage.onpointercancel = endDrag;
  stage.onlostpointercapture = endDrag;
  stage.onwheel = (e) => {
    e.preventDefault();
    zoom = T.MathUtils.clamp(zoom * Math.exp(e.deltaY * 0.001), 0.44, 1.25);
  };
  return render;
}

// A tap makes one precise adjustment. Held arrows glide on the cabinet
// clock so keyboard repeat settings don't change the speed of the chute.
export function keyboardAim(move) {
  const held = new Set();
  let delay = 0;
  return {
    down(e) {
      if (e.defaultPrevented || e.metaKey || e.altKey || e.ctrlKey || e.shiftKey) return;
      if (e.key !== "ArrowLeft" && e.key !== "ArrowRight") return;
      e.preventDefault();
      if (e.repeat || held.has(e.key)) return;
      held.add(e.key);
      if (held.size === 1) {
        move(e.key === "ArrowLeft" ? -0.12 : 0.12);
        delay = 0.12;
      }
    },
    up(e) {
      held.delete(e.key);
    },
    reset() {
      held.clear();
    },
    step(dt) {
      if (held.size !== 1) return;
      const wait = Math.min(dt, delay);
      delay -= wait;
      if (dt > wait) move((held.has("ArrowLeft") ? -4.2 : 4.2) * (dt - wait));
    },
  };
}
