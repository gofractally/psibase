import { RAMP, PUSHER, PUSHER_CENTER_Y } from "./layout.js";
import { pegLayout } from "./physics.js";
import * as T from "three";
import { RoundedBoxGeometry } from "three/examples/jsm/geometries/RoundedBoxGeometry.js";
import { mergeGeometries } from "three/examples/jsm/utils/BufferGeometryUtils.js";
export function mergeStatic(group) {
  const buckets = new Map();
  group.updateWorldMatrix(true, true);
  group.traverse((child) => {
    if (!child.isMesh || child.isInstancedMesh || Array.isArray(child.material) || child.material.transparent)
      return;
    let a = buckets.get(child.material);
    if (!a) buckets.set(child.material, (a = []));
    a.push(child);
  });
  for (const [material, a] of buckets) {
    if (a.length < 2) continue;
    const parts = a.map((child) => {
      const g = child.geometry.index ? child.geometry.toNonIndexed() : child.geometry.clone();
      return g.applyMatrix4(child.matrixWorld);
    });
    const geom = mergeGeometries(parts, false);
    if (!geom) continue;
    const o = new T.Mesh(geom, material);
    o.receiveShadow = true;
    o.castShadow = a[0].castShadow;
    group.add(o);
    a.forEach((obj) => obj.removeFromParent());
    parts.forEach((g) => g.dispose());
  }
}
export function cabinet(scene, glow) {
  const g = new T.Group();
  scene.add(g);
  const finish = (color, metalness = 0.88, roughness = 0.24) =>
    new T.MeshStandardMaterial({ color, metalness, roughness });
  const black = finish(0x100f13, 0.45, 0.31),
    enamel = finish(0x007568, 0.54, 0.22),
    dark = finish(0x042e29, 0.52, 0.25);
  const brass = finish(0xf1ad43),
    highlight = finish(0xffcf75, 0.8, 0.18),
    nickel = finish(0xb8d0d5),
    rubber = finish(0x100e0b, 0.21, 0.7);
  const wood = finish(0x57190e, 0.33, 0.34);
  const neon = new T.MeshBasicMaterial({ color: 0x72ffed, toneMapped: false });
  const light = new T.MeshBasicMaterial({ color: 0xffefb4, toneMapped: false });
  function put(geo, m, x, y, z, parent = g) {
    const o = new T.Mesh(geo, m);
    o.position.set(x, y, z);
    o.castShadow = true;
    o.receiveShadow = true;
    parent.add(o);
    return o;
  }
  const box = (m, x, y, z, w, h, d, r = 0.045, parent = g) =>
    put(new RoundedBoxGeometry(w, h, d, 2, Math.min(r, w / 2, d / 2, h / 2)), m, x, y, z, parent);
  function post(m, x, y, z, r, h, parent = g) {
    return put(new T.CylinderGeometry(r, r, h, 22), m, x, y, z, parent);
  }
  const pin = (m, x, y, z, r, h) => {
    const o = post(m, x, y, z, r, h);
    o.rotation.x = Math.PI / 2;
    return o;
  };
  function bolt(x, y, z) {
    pin(black, x, y, z, 0.102, 0.03);
    pin(nickel, x, y, z + 0.028, 0.079, 0.035);
    box(black, x, y, z + 0.054, 0.12, 0.015, 0.01).rotation.z = (x + y) * 2;
  }
  // Dark lacquer plinth, coin-return throat and a recessed, fluted tray.
  // Leave a real opening under the gate. The framing surrounds the shaft
  // so coins can drop below the front trim without passing through wood.
  function base(m, y, w, h, d, r) {
    const front = 0.32 + d / 2;
    const rail = (w - 11.32) / 2;
    box(m, 0, y, 0.32 - (front - 5.25) / 2, w, h, d - (front - 5.25), r);
    for (const side of [-1, 1]) {
      box(m, side * (5.66 + rail / 2), y, (front + 5.15) / 2, rail, h, front - 5.15, r);
    }
    box(m, 0, y, (6.56 + front) / 2, w - rail, h, front - 6.56, r);
  }
  base(black, -2.78, 12.74, 0.66, 12.92, 0.08);
  base(brass, -2.64, 12.81, 0.115, 12.94, 0.03);
  base(wood, -2.34, 12.52, 0.52, 12.67, 0.04);
  box(new T.MeshBasicMaterial({ color: 0x060607 }), 0, -3.08, 5.94, 11.48, 0.05, 1.5);
  box(dark, 0, -1.22, 5.1, 11.34, 1.62, 0.46);
  box(dark, 0, -1.26, -0.48, 12.32, 2.23, 10.79, 0.19);
  const tray = new T.Group();
  scene.add(tray);
  box(black, 0, -2.11, 5.92, 11.32, 0.15, 1.36, 0.025, tray);
  for (let i = -32; i <= 32; i++) box(rubber, i * 0.164, -2.017, 5.92, 0.088, 0.075, 1.24, 0.024, tray);
  box(dark, 0, -1.96, 6.66, 12.41, 0.45, 0.21, 0.08);
  box(highlight, 0, -1.71, 6.66, 12.41, 0.14, 0.21, 0.065);
  box(brass, 0, -0.19, 4.875, 11.6, 0.34, 0.25, 0.068);
  box(black, 0, -0.15, 4.998, 10.75, 0.118, 0.08);
  box(neon, 0, -0.15, 5.042, 10.25, 0.039, 0.016);
  // The count stays readable even when coins fill the entire return.
  box(brass, 0, -2.36, 6.812, 8.2, 1.31, 0.136, 0.095);
  box(black, 0, -2.36, 6.888, 7.96, 1.12, 0.15);
  box(light, 0, -1.89, 6.98, 7.62, 0.062, 0.06);
  glow(0, -0.69, 5.43, 0xffac45, 11, 0.38, 1.6);
  for (const x of [-4.86, 4.86]) {
    pin(brass, x, -1.13, 5.317, 0.425, 0.04);
    pin(black, x, -1.13, 5.334, 0.31, 0.024);
    pin(light, x, -1.13, 5.34, 0.22, 0.024);
    glow(x, -1.13, 5.36, 0xff9321, 1.2, 0.65);
  }
  // A textured enamel field, screen-printed radial arcs, rosettes and lane marks.
  const canvas = document.createElement("canvas");
  canvas.width = 1536;
  canvas.height = 1024;
  const ctx = canvas.getContext("2d"),
    t = ctx.createRadialGradient(768, 580, 0, 768, 490, 891);
  t.addColorStop(0, "#0d806a");
  t.addColorStop(0.59, "#044436");
  t.addColorStop(1, "#031617");
  ctx.fillStyle = t;
  ctx.fillRect(0, 0, 1536, 1024);
  ctx.save();
  ctx.translate(768, 1060);
  for (let i = 0; i < 76; i++) {
    ctx.rotate(Math.PI / 38);
    ctx.fillStyle = "#9ddfbb13";
    ctx.beginPath();
    ctx.moveTo(0, 0);
    ctx.lineTo(-33, -1700);
    ctx.lineTo(33, -1700);
    ctx.fill();
  }
  for (let r = 100; r < 1400; r += 96) {
    ctx.strokeStyle = "#f3ce7042";
    ctx.lineWidth = 2;
    ctx.beginPath();
    ctx.arc(0, 0, r, Math.PI, 2 * Math.PI);
    ctx.stroke();
  }
  ctx.restore();
  ctx.lineWidth = 4;
  for (const b of [10, 21, 38]) {
    ctx.strokeStyle = "#dcb763";
    ctx.strokeRect(b, b, 1536 - 2 * b, 1024 - 2 * b);
  }
  ctx.fillStyle = "#fce7a8";
  for (let j = 0; j < 38; j++) {
    const x = 52 + j * 38.6;
    ctx.fillRect(x, 58, 3, j % 3 ? 14 : 26);
  }
  for (let i = 0; i < 18000; i++) {
    ctx.fillStyle = "rgba(190,239,210,.10)";
    ctx.fillRect(Math.random() * 1536, Math.random() * 1024, 1.7, 1.3);
  }
  const panel = new T.CanvasTexture(canvas);
  panel.colorSpace = T.SRGBColorSpace;
  panel.anisotropy = 4;
  const face = new T.MeshStandardMaterial({ map: panel, metalness: 0.23, roughness: 0.38 });
  box(dark, 0, 5.18, -4.54, 11.69, 8.38, 1.19, 0.22);
  put(new T.PlaneGeometry(10.85, 7.26), face, 0, 5.45, -3.933);
  box(brass, 0, 1.86, -3.87, 11.55, 0.19, 0.24);
  box(dark, 0, 1.49, -4.35, 11.6, 1, 0.51);
  box(nickel, 0, RAMP.y, RAMP.z, RAMP.width, RAMP.height, RAMP.depth, 0.008).rotation.x = RAMP.angle;
  box(brass, 0, 9.05, -3.69, 11.74, 0.25, 0.64);
  const pinHeads = [];
  for (const { x, y } of pegLayout()) {
    pin(black, x, y, -3.89, 0.3, 0.09);
    pin(brass, x, y, -3.82, 0.255, 0.12);
    pin(nickel, x, y, -3.555, 0.144, 0.55);
    pin(brass, x, y, -3.29, 0.176, 0.055);
    pin(light, x, y, -3.252, 0.091, 0.023);
    const flare = glow(x, y, -3.2, 0xffbc4c, 0.98, 0.28);
    pinHeads.push({ x, y, flare });
  }
  const glass = new T.ShaderMaterial({
    transparent: true,
    depthWrite: false,
    side: T.DoubleSide,
    vertexShader:
      "varying vec3 n;varying vec3 v;varying vec2 coords;void main(){vec4 p=modelViewMatrix*vec4(position,1.);n=normalMatrix*normal;v=-p.xyz;coords=uv;gl_Position=projectionMatrix*p;}",
    fragmentShader: `varying vec3 n;varying vec3 v;varying vec2 coords;void main(){
      vec3 eye=normalize(v); float f=pow(1.-abs(dot(eye,normalize(n))),3.);
      float d=coords.x+.36*coords.y+.075*eye.x;
      float sweep=(1.-smoothstep(.0,.08,abs(d-.42)))*.065+(1.-smoothstep(.0,.016,abs(d-.54)))*.046;
      float edge=1.-smoothstep(.0,.009,min(min(coords.x,1.-coords.x),min(coords.y,1.-coords.y)));
      gl_FragColor=vec4(.45,.94,.87,.025+.16*f+sweep+.28*edge);
    }`,
  });
  // A clear retaining wall keeps a growing pile in view above the brass trim.
  const trayWindow = put(new T.PlaneGeometry(11.45, 1.8), glass, 0, -0.75, 6.555);
  trayWindow.castShadow = false;
  for (const s of [-1, 1]) {
    const sideWindow = put(new T.PlaneGeometry(1.24, 1.8), glass, s * 5.615, -0.75, 5.94);
    sideWindow.rotation.y = (s * Math.PI) / 2;
    sideWindow.castShadow = false;
    post(brass, s * 5.71, -0.77, 6.61, 0.066, 1.86);
    box(highlight, s * 5.71, 0.15, 6.61, 0.15, 0.06, 0.15, 0.028);
    box(enamel, s * 5.79, -0.48, 0.09, 0.88, 3.11, 10.64, 0.19);
    box(brass, s * 5.79, 1.09, 0.1, 0.9, 0.22, 10.7, 0.08);
    box(dark, s * 5.79, 1.26, 0.1, 0.84, 0.17, 10.66);
    box(highlight, s * 5.79, 1.395, 0.1, 0.86, 0.1, 10.66);
    box(neon, s * 5.39, 0.83, 0.16, 0.09, 0.1, 10.45);
    box(brass, s * 6.23, -1.77, -0.09, 0.062, 0.19, 10.37);
    box(highlight, s * 6.23, 0.69, -0.09, 0.053, 0.095, 10.35);
    for (let k = 0; k < 12; k++)
      box(brass, s * 6.23, -0.43, -3.89 + k * 0.73, 0.06, 1.41, 0.18).rotation.x = s * 0.38;
    box(brass, s * 5.77, 5.26, -4.08, 0.73, 8.18, 1.52, 0.16);
    box(black, s * 5.77, 5.28, -3.292, 0.54, 7.92, 0.15);
    for (let j = 0; j < 14; j++) {
      const y = 1.61 + j * 0.558;
      pin(brass, s * 5.77, y, -3.192, 0.175, 0.13);
      put(new T.SphereGeometry(0.127, 12, 8), light, s * 5.77, y, -3.111);
      glow(s * 5.77, y, -2.934, 0xffb944, 0.85, 0.46);
    }
    for (const z of [-3.13, 5]) {
      post(brass, s * 5.77, 2.4, z, 0.13, 2.16);
      for (const h of [1.55, 3.34]) post(highlight, s * 5.77, h, z, 0.2, 0.21);
    }
    const pane = put(new T.PlaneGeometry(8.07, 1.97), glass, s * 5.77, 2.42, 0.93);
    pane.rotation.y = (s * Math.PI) / 2;
    pane.castShadow = false;
    box(highlight, s * 5.77, 3.46, 0.93, 0.145, 0.13, 8.25);
    box(black, s * 5.77, -0.5, 5.45, 0.76, 3.17, 0.21);
    for (const h of [-1.82, 0.8]) bolt(s * 5.77, h, 5.593);
    for (let j = 0; j < 6; j++) box(brass, s * 5.77, 0.43 - j * 0.359, 5.59, 0.46, 0.11, 0.092);
    for (const z of [-5.43, 5.37]) {
      box(brass, s * 5.81, -1.29, z, 0.7, 2.45, 0.4, 0.12);
      box(dark, s * 5.81, -1.01, z + 0.17, 0.51, 1.93, 0.17);
    }
    box(black, s * 5.87, -2, 5.99, 0.51, 0.63, 1.52);
  }
  const window = put(new T.PlaneGeometry(10.97, 7.38), glass, 0, 5.43, -3.102);
  window.castShadow = false;
  box(brass, 0, -0.055, 4.96, 10.72, 0.095, 0.08, 0.018);
  box(dark, 0, -0.21, 0, 10.78, 0.42, 10);
  const carriage = new T.Group();
  scene.add(carriage);
  const { width, depth, bottom, top } = PUSHER;
  const front = depth / 2,
    h = top - bottom;
  // Keep the bevels, stripes and rail inside the same solid used by Rapier.
  box(nickel, 0, PUSHER_CENTER_Y - 0.001, -0.047, width, h - 0.002, depth - 0.094, 0.033, carriage);
  box(black, 0, PUSHER_CENTER_Y, front - 0.089, width - 0.04, h - 0.01, 0.135, 0.02, carriage);
  for (let i = -10; i <= 10; i++)
    box(brass, i * 0.474, PUSHER_CENTER_Y, front - 0.012, 0.215, 0.338, 0.024, 0.007, carriage).rotation.z =
      0.48;
  box(highlight, 0, top - 0.048, front - 0.072, width, 0.096, 0.144, 0.023, carriage);
  box(neon, 0, bottom + 0.053, front - 0.023, width - 0.18, 0.061, 0.046, 0.012, carriage);
  for (let j = 0; j < 15; j++)
    box(black, 0, top - 0.002, -1.55 + j * 0.217, width - 0.1, 0.004, 0.022, 0.001, carriage);
  const pointer = new T.Group();
  scene.add(pointer);
  box(brass, 0, 9.02, -3.008, 1.31, 0.47, 0.53, 0.08, pointer);
  box(black, 0, 9.011, -2.729, 1.11, 0.343, 0.076, 0.03, pointer);
  // A knurled grip and illuminated chevrons mark the sliding handle.
  for (const x of [-0.11, 0, 0.11]) box(nickel, x, 9.011, -2.675, 0.046, 0.234, 0.046, 0.014, pointer);
  for (const side of [-1, 1])
    for (const half of [-1, 1]) {
      const arm = box(neon, side * 0.38, 9.011 + half * 0.056, -2.671, 0.204, 0.063, 0.04, 0.018, pointer);
      arm.rotation.z = -side * half * 0.61;
    }
  put(new T.ConeGeometry(0.25, 0.366, 4), neon, 0, 8.59, -2.89, pointer).rotation.z = Math.PI;
  mergeStatic(tray);
  mergeStatic(g);
  mergeStatic(carriage);
  mergeStatic(pointer);
  return { pointer, tray, carriage, pinHeads, surfaces: [nickel, dark] };
}
