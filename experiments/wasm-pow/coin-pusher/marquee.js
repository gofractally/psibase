import * as T from "three";
import { mergeGeometries } from "three/examples/jsm/utils/BufferGeometryUtils.js";

// The signwriter's outlines are in cap-height units. Points are lines, pairs
// of points are quadratic curves. Counter shapes cut right through the letters.
const glyphs = {
  L: [
    75,
    [
      [0, 102],
      [50, 102],
      [50, 91],
      [40, 89],
      [40, 15],
      [50, 15],
      [60, 15, 64, 40],
      [75, 40],
      [75, 0],
      [0, 0],
      [0, 11],
      [9, 14],
      [9, 88],
      [0, 91],
    ],
  ],
  u: [
    78,
    [
      [0, 74],
      [34, 74],
      [34, 28],
      [34, 18, 40, 18],
      [50, 18, 50, 33],
      [50, 60],
      [43, 63],
      [43, 74],
      [78, 74],
      [78, 0],
      [53, 0],
      [52, 10],
      [43, -2, 29, -2],
      [6, -2, 6, 23],
      [6, 60],
      [0, 63],
    ],
  ],
  c: [
    68,
    [
      [66, 68],
      [66, 46],
      [54, 46],
      [50, 63, 42, 63],
      [29, 63, 29, 38],
      [29, 15, 45, 15],
      [55, 15, 61, 28],
      [69, 22],
      [61, -2, 37, -2],
      [0, -2, 0, 37],
      [0, 76, 41, 76],
      [55, 76, 66, 68],
    ],
  ],
  k: [
    82,
    [
      [0, 103],
      [35, 103],
      [35, 40],
      [53, 61],
      [45, 64],
      [45, 74],
      [80, 74],
      [80, 64],
      [72, 62],
      [57, 46],
      [76, 13],
      [82, 10],
      [82, 0],
      [51, 0],
      [38, 28],
      [35, 24],
      [35, 13],
      [41, 10],
      [41, 0],
      [0, 0],
      [0, 10],
      [7, 13],
      [7, 89],
      [0, 92],
    ],
  ],
  y: [
    79,
    [
      [0, 74],
      [41, 74],
      [41, 64],
      [35, 61],
      [46, 28],
      [57, 61],
      [49, 64],
      [49, 74],
      [79, 74],
      [79, 64],
      [73, 61],
      [47, -5],
      [40, -25, 17, -25],
      [5, -25, 0, -20],
      [4, -4],
      [13, -4],
      [16, -14, 22, -12],
      [29, -10, 29, -2],
      [5, 61],
      [0, 64],
    ],
  ],
  B: [
    84,
    [
      [0, 102],
      [46, 102],
      [80, 102, 80, 78],
      [80, 59, 61, 54],
      [84, 51, 84, 29],
      [84, 0, 46, 0],
      [0, 0],
      [0, 11],
      [9, 14],
      [9, 88],
      [0, 91],
    ],
    [
      [39, 89],
      [43, 89],
      [52, 89, 52, 77],
      [52, 61, 42, 61],
      [39, 61],
    ],
    [
      [39, 48],
      [43, 48],
      [54, 48, 54, 31],
      [54, 13, 42, 13],
      [39, 13],
    ],
  ],
  l: [
    42,
    [
      [0, 103],
      [35, 103],
      [35, 13],
      [42, 10],
      [42, 0],
      [0, 0],
      [0, 10],
      [7, 13],
      [7, 89],
      [0, 92],
    ],
  ],
  o: [
    76,
    [
      [38, 76],
      [76, 76, 76, 37],
      [76, -2, 38, -2],
      [0, -2, 0, 37],
      [0, 76, 38, 76],
    ],
    [
      [38, 63],
      [29, 63, 29, 37],
      [29, 11, 38, 11],
      [47, 11, 47, 37],
      [47, 63, 38, 63],
    ],
  ],
};

function wordmark() {
  const letters = [..."LuckyBlock"].map((ch) => glyphs[ch]);
  let pen = -letters.reduce((w, [advance]) => w + advance + 8, -8) / 2;
  return letters.map(([width, outline, ...holes]) => {
    const rise = 0.077 * (1 - ((pen + width / 2) / 380) ** 2);
    function trace(path, points) {
      const x = (a, b) => (a + pen + 0.155 * (b - 49)) * 0.01005;
      const y = (b) => b * 0.01149 - 0.541 + rise;
      points.forEach(([a, b, c, d], i) => {
        if (!i) path.moveTo(x(a, b), y(b));
        else if (d === undefined) path.lineTo(x(a, b), y(b));
        else path.quadraticCurveTo(x(a, b), y(b), x(c, d), y(d));
      });
      path.closePath();
      return path;
    }
    const shape = trace(new T.Shape(), outline);
    shape.holes = holes.map((hole) => trace(new T.Path(), hole));
    pen += width + 8;
    return shape;
  });
}

// Use an enamel gradient under a narrow travelling reflection on the face.
// The metal bevel, edges and bronze riser catch the actual room lights.
function gilding(clock) {
  return new T.ShaderMaterial({
    uniforms: { clock },
    vertexShader: `
      varying vec2 signPosition;
      void main() {
        signPosition = position.xy;
        gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.);
      }`,
    fragmentShader: `
      varying vec2 signPosition;
      uniform float clock;
      void main() {
        vec2 p = signPosition;
        float h = p.y + .005*p.x*p.x;
        vec3 face = mix(vec3(.92,.22,.013),vec3(1.,.66,.102),smoothstep(-.54,-.15,h));
        face = mix(face, vec3(.91,.31,.016), smoothstep(-.15,.008,h));
        face = mix(face, vec3(1.,.91,.52), smoothstep(.008,.043,h));
        face = mix(face, vec3(1.,.63,.107), smoothstep(.043,.37,h));
        face = mix(face, vec3(1.,.97,.69), smoothstep(.37,.72,h));
        float d = abs(p.x - .55*p.y - (mod(clock * 6., 35.) - 6.));
        face = mix(face, vec3(1.,1.,.94), .64*(1.-smoothstep(.01,.49,d)));
        gl_FragColor = vec4(face,1.);
        #include <colorspace_fragment>
      }`,
  });
}

const polygon = (points) => new T.Shape(points.map(([x, y]) => new T.Vector2(x, y)));
const mirrored = (half) =>
  polygon([
    ...half,
    ...half
      .slice()
      .reverse()
      .map(([x, y]) => [-x, y]),
  ]);

export function buildMarquee(scene) {
  const root = new T.Group();
  root.name = "LuckyBlock • illuminated marquee";
  root.position.set(0, 10.48, -3.89);
  root.rotation.x = -0.18;
  scene.add(root);
  const clock = { value: 0 };
  const metal = (color, roughness, metalness = 0.87) =>
    new T.MeshStandardMaterial({ color, roughness, metalness });
  const gold = metal(0xffba48, 0.22),
    chrome = metal(0xd1ede8, 0.17);
  const brass = metal(0xc06c25, 0.29),
    copper = metal(0x853011, 0.28);
  const black = metal(0x051518, 0.34, 0.48);
  const body = metal(0x025142, 0.19, 0.48);
  const cyan = new T.MeshBasicMaterial({ color: 0x76ffdd, toneMapped: false });
  const paint = new T.MeshStandardMaterial({
    color: 0x00342f,
    emissive: 0x001610,
    roughness: 0.32,
    metalness: 0.35,
  });
  // Batch static mouldings by finish. Each object is expressed in panel space.
  const groups = new Map();
  function relief(shape, finish, z, depth, bevel = 0.012) {
    const g = new T.ExtrudeGeometry(shape, {
      depth,
      bevelThickness: bevel,
      bevelSize: bevel,
      bevelSegments: 2,
      curveSegments: 7,
    });
    g.translate(0, 0, z);
    if (Array.isArray(finish)) {
      // ExtrudeGeometry emits two groups per letter. Bucket the triangles
      // into two groups for the entire sign, one draw per finish.
      const ranges = g.groups.slice();
      const indices = [];
      g.clearGroups();
      finish.forEach((_, material) => {
        const offset = indices.length;
        for (const { start, count, materialIndex } of ranges) {
          if (materialIndex !== material) continue;
          for (let i = start; i < start + count; i++) indices.push(i);
        }
        g.addGroup(offset, indices.length - offset, material);
      });
      g.setIndex(indices);
      root.add(new T.Mesh(g, finish));
    } else {
      if (!groups.has(finish)) groups.set(finish, []);
      groups.get(finish).push(g);
    }
  }
  // Stepped shoulders, a polished rolled lip and an inset emerald panel.
  const silhouette = (dx, dy) =>
    mirrored([
      [3.91 - dx, 1.063 - dy],
      [4.12 - dx, 0.928 - dy],
      [4.59 - dx, 0.928 - dy],
      [4.76 - dx, 0.793 - dy],
      [5.57 - dx, 0.793 - dy],
      [5.89 - dx, 0.52 - dy],
      [5.89 - dx, -0.69 + dy],
      [5.6 - dx, -0.974 + dy],
      [4.12 - dx, -0.974 + dy],
      [3.94 - dx, -1.051 + dy],
    ]);
  relief(silhouette(0, 0), body, -0.6, 0.55, 0.094);
  relief(silhouette(-0.075, -0.016), chrome, -0.13, 0.072, 0.044);
  relief(silhouette(0.016, 0.024), black, -0.04, 0.13, 0.061);
  relief(silhouette(-0.02, -0.016), gold, 0.064, 0.08, 0.068);
  relief(silhouette(0.041, 0.045), brass, 0.15, 0.036, 0.05);
  relief(silhouette(0.071, 0.066), black, 0.19, 0.034, 0.028);
  relief(silhouette(0.114, 0.115), body, 0.22, 0.025, 0.023);
  relief(
    mirrored([
      [3.79, 0.827],
      [4.22, 0.53],
      [4.22, -0.51],
      [3.91, -0.8],
    ]),
    gold,
    0.24,
    0.036,
    0.028,
  );
  relief(
    mirrored([
      [3.78, 0.795],
      [4.17, 0.51],
      [4.17, -0.49],
      [3.89, -0.75],
    ]),
    paint,
    0.27,
    0.047,
    0.025,
  );
  // A two-colour signature flourish curls upward beneath the word.
  for (const s of [-1, 1]) {
    const side = (points) => polygon(points.map(([x, y]) => [s * x, y]));
    const inset = s === -1 ? 0.5 : 0;
    relief(
      side([
        [0.42 + inset, -0.72],
        [2.24, -0.641],
        [3.78, -0.65],
        [2.28, -0.721],
        [0.34 + inset, -0.757],
      ]),
      gold,
      0.33,
      0.048,
      0.009,
    );
    relief(
      side([
        [0.14, -0.89],
        [3.82, -0.89],
        [4.19, -0.735],
        [5.26, -0.735],
        [5.2, -0.799],
        [4.22, -0.799],
        [3.82, -0.95],
        [0.14, -0.95],
      ]),
      cyan,
      0.253,
      0.034,
      0.009,
    );
    // Splayed Deco fans inset into the two end caps.
    relief(
      side([
        [4.29, 0.451],
        [4.57, 0.606],
        [5.31, 0.5],
        [5.483, 0.31],
        [5.483, -0.434],
        [5.31, -0.614],
        [4.455, -0.614],
        [4.29, -0.454],
      ]),
      paint,
      0.25,
      0.043,
      0.018,
    );
    for (let i = -3; i <= 3; i++) {
      const angle = i * 0.197;
      const x = 4.85 + Math.sin(angle) * 0.903;
      const y = 0.528 - Math.abs(i) * 0.087;
      relief(
        side([
          [4.85 + i * 0.035 - 0.015, -0.33],
          [x - 0.045, y - 0.07],
          [x, y],
          [x + 0.045, y - 0.07],
          [4.85 + i * 0.035 + 0.015, -0.33],
        ]),
        i % 2 ? gold : chrome,
        0.302,
        0.045,
        0.009,
      );
    }
    const gem = (w, h) =>
      side([
        [4.85, -0.197 + h],
        [4.85 + w, -0.197],
        [4.85, -0.197 - h],
        [4.85 - w, -0.197],
      ]);
    relief(gem(0.35, 0.433), gold, 0.357, 0.045, 0.023);
    relief(gem(0.28, 0.364), black, 0.41, 0.035, 0.012);
    relief(gem(0.175, 0.264), cyan, 0.455, 0.026, 0.014);
    relief(gem(0.113, 0.19), body, 0.495, 0.02, 0.012);
    relief(gem(0.062, 0.115), gold, 0.526, 0.018, 0.01);
  }
  relief(
    polygon([
      [0, -0.795],
      [0.121, -0.917],
      [0, -1.017],
      [-0.121, -0.917],
    ]),
    gold,
    0.25,
    0.041,
    0.02,
  );

  const word = wordmark();
  relief(word, copper, 0.332, 0.068, 0.022);
  relief(word, [gilding(clock), gold], 0.405, 0.081, 0.014);
  for (const [finish, parts] of groups) {
    root.add(new T.Mesh(mergeGeometries(parts), finish));
    parts.forEach((g) => g.dispose());
  }
  const lamps = [];
  for (let i = -11; i <= 11; ++i) lamps.push([i * 0.345, 0.937]);
  for (const s of [-1, 1]) {
    for (const [x, y] of [
      [4.173, 0.791],
      [4.49, 0.791],
      [4.86, 0.673],
      [5.204, 0.656],
      [5.53, 0.632],
      [5.713, 0.383],
      [5.713, 0.065],
      [5.713, -0.253],
      [5.713, -0.571],
      [5.5, -0.782],
    ])
      lamps.push([s * x, y]);
  }
  function repeat(shape, finish, z) {
    const mesh = new T.InstancedMesh(shape, finish, lamps.length);
    const m = new T.Matrix4();
    lamps.forEach(([x, y], i) => mesh.setMatrixAt(i, m.makeTranslation(x, y, z)));
    root.add(mesh);
    return mesh;
  }
  repeat(new T.CylinderGeometry(0.101, 0.116, 0.065, 16).rotateX(Math.PI / 2), brass, 0.296);
  repeat(new T.TorusGeometry(0.092, 0.012, 6, 20), gold, 0.334);
  const bulbs = repeat(
    new T.SphereGeometry(0.076, 14, 9),
    new T.MeshBasicMaterial({ toneMapped: false }),
    0.354,
  );
  // Synthetic bloom applied only to the bulbs. This avoids a full-screen
  // post pass and keeps the coin and peg edges sharp.
  const glow = new T.ShaderMaterial({
    transparent: true,
    depthWrite: false,
    blending: T.AdditiveBlending,
    uniforms: { clock },
    vertexShader: `
      varying vec2 vUv;
      varying float distanceFromCenter;
      void main(){
        distanceFromCenter = abs(instanceMatrix[3].x);
        vUv = uv;
        gl_Position = projectionMatrix*modelViewMatrix*instanceMatrix*vec4(position,1.);
      }`,
    fragmentShader: `
      uniform float clock;
      varying vec2 vUv;
      varying float distanceFromCenter;
      void main(){
        float r = 2.*length(vUv-.5);
        float p = .5 + .5*cos(distanceFromCenter*3.6 - clock*4.8);
        gl_FragColor = vec4(1.,.51,.125,(.36 + .65*p*p)*(1.-smoothstep(.0,1.,r))*(1.-r));
      }`,
  });
  repeat(new T.PlaneGeometry(0.539, 0.539), glow, 0.442);
  const light = new T.Color();
  function update(seconds) {
    clock.value = seconds;
    lamps.forEach(([x], i) => {
      const p = 0.5 + 0.5 * Math.cos(Math.abs(x) * 3.6 - seconds * 4.8);
      bulbs.setColorAt(i, light.setRGB(1, 0.54 + 0.43 * p, 0.153 + 0.525 * p));
    });
    bulbs.instanceColor.needsUpdate = true;
  }
  update(0);
  return update;
}
