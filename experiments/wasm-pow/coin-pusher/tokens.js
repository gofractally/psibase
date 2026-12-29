import * as T from "three";

const TAU = Math.PI * 2;
const FACE = 0.444,
  RADIUS = 0.495,
  HALF = 0.0725;
const SEGMENTS = 64;

// One indexed solid. The flat dies use planar UVs, and the polished lip
// and milled edge share a second material. +Y is the face of a flat coin.
function tokenGeometry() {
  const positions = [],
    normals = [],
    uv = [],
    indices = [];
  function vertex(x, y, z, nx, ny, nz, u = 0, v = 0) {
    positions.push(x, y, z);
    normals.push(nx, ny, nz);
    uv.push(u, v);
    return positions.length / 3 - 1;
  }
  function ring(radius, y, tilt, sign = 1) {
    const start = positions.length / 3;
    for (let i = 0; i < SEGMENTS; i++) {
      const theta = (i * TAU) / SEGMENTS,
        x = Math.cos(theta),
        z = -Math.sin(theta);
      vertex(
        radius * x,
        sign * y,
        radius * z,
        x * Math.sin(tilt),
        sign * Math.cos(tilt),
        z * Math.sin(tilt),
        0.5 + 0.5 * x,
        0.5 - sign * 0.5 * z,
      );
    }
    return start;
  }
  function join(a, b, sign) {
    for (let i = 0; i < SEGMENTS; i++) {
      const k = (i + sign + SEGMENTS) % SEGMENTS;
      indices.push(a + i, b + i, b + k, a + i, b + k, a + k);
    }
  }
  for (const sign of [1, -1]) {
    const c = vertex(0, sign * 0.063, 0, 0, sign, 0, 0.5, 0.5);
    const side = ring(FACE, 0.063, 0, sign);
    for (let i = 0; i < SEGMENTS; i++) {
      indices.push(c, side + i, side + ((i + sign + SEGMENTS) % SEGMENTS));
    }
  }
  const faceCount = indices.length;
  for (const sign of [1, -1]) {
    let prev = ring(FACE, 0.063, -0.92, sign);
    for (const [radius, y, tilt] of [
      [0.455, HALF, -0.24],
      [0.475, HALF, 0.16],
      [0.489, 0.065, 0.82],
      [RADIUS, 0.049, 1.57],
    ]) {
      const next = ring(radius, y, tilt, sign);
      join(prev, next, sign);
      prev = next;
    }
  }

  // Each reed has two angled flanks, a polished high point and a valley.
  // Join the ends back to the circular shoulder so the silhouette is solid.
  function flank(i, inset, angle) {
    const theta = (i * TAU) / SEGMENTS,
      r = RADIUS - inset;
    const x = r * Math.cos(theta),
      z = -r * Math.sin(theta);
    const nx = Math.cos(theta + angle),
      nz = -Math.sin(theta + angle);
    const top = vertex(x, 0.049 - inset, z, nx, -inset * 18, nz);
    vertex(x, -0.049 + inset, z, nx, inset * 18, nz);
    return top;
  }
  for (let i = 0; i < SEGMENTS; i++) {
    const a = flank(i, 0, 0.33),
      b = flank(i + 0.5, 0.009, 0.45);
    const c = flank(i + 0.5, 0.009, -0.45),
      d = flank(i + 1, 0, -0.33);
    indices.push(a, a + 1, b, b, a + 1, b + 1, c, c + 1, d, d, c + 1, d + 1, a, b, d, a + 1, d + 1, b + 1);
  }
  const g = new T.BufferGeometry();
  g.setIndex(indices);
  g.setAttribute("position", new T.Float32BufferAttribute(positions, 3));
  g.setAttribute("normal", new T.Float32BufferAttribute(normals, 3));
  g.setAttribute("uv", new T.Float32BufferAttribute(uv, 2));
  g.addGroup(0, faceCount, 0);
  g.addGroup(faceCount, indices.length - faceCount, 1);
  return g;
}

// Build the die once in relief. Heights drive real tangent-space normals,
// polish and recess darkening, leaving illumination to the scene lights.
const SIZE = 768;
function canvas() {
  const el = document.createElement("canvas");
  el.width = el.height = SIZE;
  return el;
}
function relief() {
  const stamp = canvas(),
    ctx = stamp.getContext("2d");
  const gray = (n) => "rgb(" + [n, n, n].join(",") + ")";
  ctx.translate(SIZE / 2, SIZE / 2);
  ctx.scale(SIZE / 2, SIZE / 2);
  ctx.fillStyle = gray(84);
  ctx.fillRect(-1, -1, 2, 2);
  function band(r, width, height) {
    ctx.beginPath();
    ctx.arc(0, 0, r, 0, TAU);
    ctx.lineWidth = width;
    ctx.strokeStyle = gray(height);
    ctx.stroke();
  }
  function polygon(vertices) {
    ctx.beginPath();
    for (const [x, y] of vertices) ctx.lineTo(x, y);
    ctx.closePath();
  }
  function star(outer, inner) {
    return Array.from({ length: 10 }, (_, i) => {
      const r = i % 2 ? inner : outer;
      return [Math.sin((TAU * i) / 10) * r, -Math.cos((TAU * i) / 10) * r];
    });
  }
  // A sunburst in the recessed field, inside the inscription.
  for (let i = 0; i < 64; i++) {
    ctx.rotate(TAU / 64);
    polygon([
      [0, 0],
      [-0.009, -0.617],
      [0.009, -0.617],
    ]);
    ctx.fillStyle = gray(48);
    ctx.fill();
  }
  band(0.976, 0.055, 32);
  band(0.963, 0.022, 165);
  band(0.883, 0.03, 31);
  band(0.891, 0.011, 145);
  band(0.644, 0.056, 24);
  band(0.648, 0.02, 186);
  for (let i = 0; i < 100; i++) {
    ctx.rotate(TAU / 100);
    ctx.fillStyle = gray(184);
    ctx.fillRect(-0.012, -0.944, 0.024, 0.041);
  }
  ctx.textBaseline = "middle";
  ctx.textAlign = "center";
  ctx.lineJoin = "round";
  function inscription(text, start, step, dir) {
    ctx.save();
    ctx.rotate(start);
    ctx.scale(0.001, 0.001);
    ctx.font = "bold 166px Georgia, serif";
    ctx.lineWidth = 20;
    for (const letter of text) {
      ctx.strokeStyle = gray(39);
      ctx.strokeText(letter, 0, -dir * 756);
      ctx.fillStyle = gray(189);
      ctx.fillText(letter, 0, -dir * 756);
      ctx.rotate(step);
    }
    ctx.restore();
  }
  inscription("LUCKYBLOCK", -1.035, 0.23, 1);
  inscription("ARCADE", 0.8, -0.32, -1);
  for (const side of [1, -1]) {
    for (const a of [1.315, 1.57, 1.825]) {
      ctx.save();
      ctx.translate(side * 0.763 * Math.sin(a), -0.763 * Math.cos(a));
      polygon(star(0.088, 0.042));
      ctx.fillStyle = gray(207);
      ctx.fill();
      ctx.restore();
    }
    // Curved laurel branches, individually struck leaves.
    ctx.save();
    ctx.scale(side, 1);
    ctx.beginPath();
    ctx.arc(0, 0, 0.555, 0.025, Math.PI / 2 + 0.09);
    ctx.lineWidth = 0.016;
    ctx.strokeStyle = gray(185);
    ctx.stroke();
    for (let i = 0; i < 10; i++) {
      ctx.rotate(-0.148);
      for (const dir of [1, -1]) {
        ctx.beginPath();
        ctx.moveTo(-0.062, 0.555);
        ctx.quadraticCurveTo(0.012, 0.547 + dir * 0.075, 0.079, 0.555 + dir * 0.062);
        ctx.quadraticCurveTo(0.01, 0.555 + dir * 0.005, -0.062, 0.555);
        ctx.fillStyle = gray(dir > 0 ? 178 : 159);
        ctx.fill();
      }
    }
    ctx.restore();
  }
  // Faceted relief on the central five-pointed star. Each facet rises
  // from its outer edge to one shared apex.
  const points = star(0.547, 0.257);
  polygon(points);
  ctx.lineWidth = 0.072;
  ctx.strokeStyle = gray(12);
  ctx.stroke();
  ctx.lineWidth = 0.024;
  ctx.strokeStyle = gray(203);
  ctx.stroke();
  ctx.fillStyle = gray(185);
  ctx.fill();
  for (let i = 0; i < 10; i++) {
    const a = points[i],
      b = points[(i + 1) % 10];
    const nx = b[1] - a[1],
      ny = a[0] - b[0];
    const h = (nx * a[0] + ny * a[1]) / (nx * nx + ny * ny);
    const slope = ctx.createLinearGradient(0, 0, nx * h, ny * h);
    slope.addColorStop(0, gray(255));
    slope.addColorStop(1, gray(i % 2 ? 185 : 140));
    polygon([[0, 0], a, b]);
    ctx.fillStyle = slope;
    ctx.fill();
  }

  const smooth = canvas().getContext("2d");
  smooth.filter = "blur(2.6px)";
  smooth.drawImage(stamp, 0, 0);
  return smooth.getImageData(0, 0, SIZE, SIZE).data;
}

function die() {
  const heights = relief();
  const color = new Uint8ClampedArray(heights.length);
  const normal = new Uint8ClampedArray(heights.length);
  const polish = new Uint8ClampedArray(heights.length);
  let seed = 91;
  for (let i = 0; i < heights.length; i += 4) {
    const z = heights[i];
    const dx = ((heights[i - 4] ?? z) - (heights[i + 4] ?? z)) / 33;
    const dy = ((heights[i + 4 * SIZE] ?? z) - (heights[i - 4 * SIZE] ?? z)) / 33;
    const k = 127.5 / Math.hypot(dx, dy, 1);
    normal[i] = 127.5 + dx * k;
    normal[i + 1] = 127.5 + dy * k;
    normal[i + 2] = 127.5 + k;
    normal[i + 3] = 255;
    seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
    const grain = seed / 4294967296 - 0.5;
    color[i] = 135 + z * 0.84 + grain * 14;
    color[i + 1] = 68 + z * 0.73 + grain * 12;
    color[i + 2] = 6 + z * 0.35 + grain * 12;
    color[i + 3] = 255;
    polish[i + 1] = 112 - z * 0.32 + grain * 21;
    polish[i + 3] = 255;
  }
  function texture(bytes, srgb = false) {
    const t = new T.DataTexture(new Uint8Array(bytes.buffer), SIZE, SIZE);
    t.flipY = true;
    t.magFilter = T.LinearFilter;
    t.minFilter = T.LinearMipmapLinearFilter;
    t.anisotropy = 4;
    t.generateMipmaps = true;
    if (srgb) t.colorSpace = T.SRGBColorSpace;
    t.needsUpdate = true;
    return t;
  }
  return new T.MeshStandardMaterial({
    map: texture(color, true),
    normalMap: texture(normal),
    roughnessMap: texture(polish),
    roughness: 1,
    metalness: 0.81,
  });
}

let mint;
function assets() {
  if (!mint) {
    const rim = new T.MeshStandardMaterial({ color: 0xffc45b, metalness: 0.87, roughness: 0.21 });
    mint = { geometry: tokenGeometry(), materials: [die(), rim] };
  }
  return mint;
}

export function createTokens(scene, capacity = 360) {
  const { geometry, materials } = assets();
  const coins = new T.InstancedMesh(geometry, materials, capacity);
  coins.castShadow = coins.receiveShadow = true;
  coins.frustumCulled = false;
  coins.count = 0;
  coins.instanceMatrix.setUsage(T.DynamicDrawUsage);
  scene.add(coins);
  const matrix = new T.Matrix4(),
    rotation = new T.Quaternion(),
    scale = new T.Vector3(1, 1, 1);
  const palette = [0xffffff, 0xfff9ed, 0xffecd8, 0xfffee6, 0xffe1c9, 0xfff8e5, 0xfff0e5].map(
    (c) => new T.Color(c),
  );
  const rose = new T.Color(0xff988b);
  const tints = new WeakMap();
  let serial = 0;
  return {
    materials,
    update(bodies, highlightBody) {
      coins.count = Math.min(capacity, bodies.length);
      for (let i = 0; i < coins.count; i++) {
        const body = bodies[i];
        if (!tints.has(body)) tints.set(body, palette[serial++ % palette.length]);
        matrix.compose(body.translation(), rotation.copy(body.rotation()), scale);
        coins.setMatrixAt(i, matrix);
        coins.setColorAt(i, body === highlightBody ? rose : tints.get(body));
      }
      coins.instanceMatrix.needsUpdate = true;
      if (coins.instanceColor) coins.instanceColor.needsUpdate = true;
    },
  };
}
