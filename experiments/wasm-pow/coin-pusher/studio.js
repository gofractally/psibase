import { mergeStatic } from "./cabinet.js";
import * as T from "three";
import { RoomEnvironment } from "three/examples/jsm/environments/RoomEnvironment.js";

export function studio(renderer, scene) {
  const rig = new RoomEnvironment();
  rig.background = new T.Color(0x090806);
  // Soft boxes leave directional reflections on the coins and frame.
  for (const [x, y, z, w, h, c] of [
    [-5, 1, 1, 8, 0.74, 0x4dfdd4],
    [5, 2, -1, 7, 2, 0xffb459],
    [2, 4, 3, 1.4, 7, 0xffefa2],
    [0, 1, -5, 8, 2, 0xcaf7ff],
  ]) {
    const color = new T.Color(c).multiplyScalar(3.5);
    const plane = new T.Mesh(
      new T.PlaneGeometry(w, h),
      new T.MeshBasicMaterial({ color, side: T.DoubleSide }),
    );
    plane.position.set(x, y, z);
    plane.lookAt(0, 0, 0);
    rig.add(plane);
  }
  const map = new T.PMREMGenerator(renderer);
  scene.environment = map.fromScene(rig, 0.02).texture;
  scene.environmentIntensity = 0.39;
  scene.background = new T.Color(0x020a0c);
  scene.fog = new T.FogExp2(0x040a12, 0.01);
  const light = new T.DirectionalLight(0xffefd4, 2.9);
  light.position.set(-8, 16, 8);
  light.target.position.y = 2;
  light.castShadow = true;
  Object.assign(light.shadow.camera, { left: -10, right: 10, top: 11, bottom: -11, near: 0.1, far: 34 });
  light.shadow.camera.updateProjectionMatrix();
  light.shadow.mapSize.set(2048, 2048);
  light.shadow.bias = -0.00014;
  light.shadow.normalBias = 0.014;
  light.shadow.radius = 2.4;
  scene.add(light, light.target, new T.HemisphereLight(0xcedcef, 0xb5783e, 0.32));
  const back = new T.DirectionalLight(0x68fff8, 0.81);
  back.position.set(6, 6, -8);
  scene.add(back);
  for (const [x, y, z, c, p, d] of [
    [-3, 8, -1, 0xffba5c, 30, 9],
    [3, 7, -1, 0xffb650, 38, 9],
    [-5, 2, 3, 0x2cfde5, 15, 7],
    [4.5, 3, 3, 0xffaf3c, 23, 8],
    [0, 4, -2, 0xffce77, 32, 8],
    [0, -1, 6.5, 0xffad33, 10, 4],
    [-6, -1.9, 4.5, 0xff8b24, 29, 8],
    [5, -1.75, 2, 0x11d7b5, 23, 8],
  ]) {
    const l = new T.PointLight(c, p, d);
    l.position.set(x, y, z);
    scene.add(l);
  }
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = 128;
  const ctx = canvas.getContext("2d");
  const paint = ctx.createRadialGradient(64, 64, 0, 64, 64, 64);
  for (const [f, a] of [
    [0, 1],
    [0.08, 0.72],
    [0.23, 0.28],
    [0.51, 0.075],
    [1, 0],
  ])
    paint.addColorStop(f, "rgba(255,255,255," + a + ")");
  ctx.fillStyle = paint;
  ctx.fillRect(0, 0, 128, 128);
  const halo = new T.CanvasTexture(canvas);
  function glow(x, y, z, color, size, opacity = 0.35, sy = size) {
    const m = new T.SpriteMaterial({
      map: halo,
      transparent: true,
      depthWrite: false,
      blending: T.AdditiveBlending,
      toneMapped: false,
      color,
      opacity,
    });
    const s = new T.Sprite(m);
    s.position.set(x, y, z);
    s.scale.set(size, sy, 1);
    scene.add(s);
    return s;
  }
  // Real geometry for the dark arcade and its ring of wall lights.
  const weave = document.createElement("canvas");
  weave.width = weave.height = 256;
  const carpet = weave.getContext("2d");
  carpet.fillStyle = "#101b1e";
  carpet.fillRect(0, 0, 256, 256);
  for (let x = 0; x <= 256; x += 128)
    for (let y = 0; y <= 256; y += 128) {
      carpet.strokeStyle = "#1e3030";
      carpet.lineWidth = 2;
      for (const size of [20, 56, 64]) {
        carpet.beginPath();
        carpet.moveTo(x - size, y);
        carpet.lineTo(x, y - size);
        carpet.lineTo(x + size, y);
        carpet.lineTo(x, y + size);
        carpet.closePath();
        carpet.stroke();
      }
      carpet.fillStyle = "#503c24";
      carpet.beginPath();
      carpet.arc(x, y, 4.6, 0, Math.PI * 2);
      carpet.fill();
    }
  const fabric = new T.CanvasTexture(weave);
  fabric.wrapS = fabric.wrapT = T.RepeatWrapping;
  fabric.repeat.set(26, 26);
  fabric.colorSpace = T.SRGBColorSpace;
  fabric.anisotropy = 4;
  const floorFinish = new T.MeshStandardMaterial({
    map: fabric,
    color: 0x9db5b5,
    roughness: 0.93,
    metalness: 0,
  });
  floorFinish.onBeforeCompile = (shader) => {
    shader.vertexShader =
      "varying vec2 floorPosition;\n" +
      shader.vertexShader.replace(
        "#include <begin_vertex>",
        `
      #include <begin_vertex>
      floorPosition=vec2(position.x, -position.y-.32);
    `,
      );
    shader.fragmentShader =
      "varying vec2 floorPosition;\n" +
      shader.fragmentShader.replace(
        "#include <opaque_fragment>",
        `
      vec2 d=max(abs(floorPosition)-vec2(6.32,6.43),0.);
      outgoingLight*=.08+.92*smoothstep(0.,1.38,length(d));
      outgoingLight*=1.-.85*smoothstep(10.,24.,length(floorPosition));
      #include <opaque_fragment>
    `,
      );
  };
  const ground = new T.Mesh(new T.PlaneGeometry(120, 120), floorFinish);
  ground.rotation.x = -Math.PI / 2;
  ground.position.y = -3.12;
  ground.receiveShadow = true;
  scene.add(ground);
  const room = new T.Group();
  scene.add(room);
  const materials = [0x081513, 0x2e2015, 0x030808, 0x0f1720].map(
    (c) => new T.MeshStandardMaterial({ color: c, roughness: 0.78, metalness: 0.18 }),
  );
  const bar = new T.BoxGeometry();
  for (let i = 0; i < 30; i++) {
    const sector = new T.Group();
    const theta = (i * Math.PI) / 15;
    sector.position.set(24 * Math.sin(theta), 0, 24 * Math.cos(theta));
    sector.rotation.y = theta + Math.PI;
    room.add(sector);
    function trim(x, y, z, w, h, d, m) {
      const o = new T.Mesh(bar, m);
      o.scale.set(w, h, d);
      o.position.set(x, y, z);
      sector.add(o);
    }
    trim(0, 5, 0, 5.25, 24, 0.25, materials[2]);
    trim(0, 5, 0.17, 4.65, 20, 0.3, materials[i % 2 ? 0 : 3]);
    for (const x of [-2.25, 2.25]) trim(x, 4, 0.45, 0.2, 20, 0.5, materials[1]);
    const color = i % 3 === 1 ? 0x21bfad : 0xff9135;
    const strip = new T.MeshBasicMaterial({ color, transparent: true, opacity: 0.52 });
    trim(0, 5.8, 0.5, 4.9, 0.09, 0.1, strip);
    trim(0, 6.24, 0.5, 4.9, 0.08, 0.1, strip);
    trim(0, 3.3, 0.52, 3.08, 3.9, 0.27, materials[2]);
    trim(0, 3.3, 0.69, 2.53, 3.3, 0.18, materials[3]);
    for (const x of [-1.4, 1.4]) trim(x, 3.32, 0.85, 0.065, 3.85, 0.2, strip);
    const v = new T.Vector3(0, 5.95, 1.1);
    sector.localToWorld(v);
    glow(...v.toArray(), color, 8, 0.37, 4);
    for (const h of [8.3, 9.5]) {
      trim(0, h, 0.67, 0.28, 0.28, 0.17, strip);
      const pos = sector.localToWorld(new T.Vector3(0, h, 1));
      glow(...pos.toArray(), 0xffb05c, 4, 0.68);
    }
    for (let j = 0; j < 6; j++) {
      const pos = sector.localToWorld(new T.Vector3(-1.9 + 0.76 * j, 1.35, 1.05));
      glow(...pos.toArray(), color, 0.9, 0.56);
    }
  }
  // Merge the static scenery by material to limit draw calls.
  mergeStatic(room);
  return glow;
}
