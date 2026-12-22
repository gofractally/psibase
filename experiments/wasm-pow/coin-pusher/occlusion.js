import * as T from "three";

// A top-down map of the moving pile lets even the metal reflections
// soften in the gaps between stacked tokens. The key light also casts
// ordinary shadow maps, including for airborne and upright coins.
export function pileShadows(materials) {
  const size = 256,
    scale = size / 12;
  const heights = new Uint8Array(size * size);
  const surface = new T.DataTexture(heights, size, size, T.RedFormat);
  surface.minFilter = surface.magFilter = T.LinearFilter;
  const sample = `
    varying vec3 shelfP;
    uniform sampler2D pile;
    float blockLight(vec2 st, vec2 d){
      float height=texture2D(pile,st+d/12.0).x*2.55;
      return smoothstep(.035,.155,height-shelfP.y);
    }
  `;
  for (const m of materials) {
    m.onBeforeCompile = (shader) => {
      shader.uniforms.pile = { value: surface };
      shader.vertexShader =
        "varying vec3 shelfP;\n" +
        shader.vertexShader.replace(
          "#include <project_vertex>",
          `
        #include <project_vertex>
        vec4 vToken=vec4(transformed,1.);
        #ifdef USE_INSTANCING
          vToken=instanceMatrix*vToken;
        #endif
        shelfP=(modelMatrix*vToken).xyz;
      `,
        );
      shader.fragmentShader =
        sample +
        shader.fragmentShader.replace(
          "#include <opaque_fragment>",
          `
        if(shelfP.y > -.018 && shelfP.y < 2.45 && abs(shelfP.x)<5.4 && abs(shelfP.z)<5.1){
          vec2 st=shelfP.xz/12.+.5;
          float shade=0.;
          for(int i=0;i<8;i++){
            float a=float(i)*.785398;
            vec2 dir=vec2(cos(a),sin(a));
            shade+=.60*blockLight(st,dir*.105)+.40*blockLight(st,dir*.254);
          }
          outgoingLight*=max(.19,1.-.132*shade);
        }
        #include <opaque_fragment>
      `,
        );
    };
  }
  return (bodies) => {
    heights.fill(0);
    for (const b of bodies) {
      const p = b.translation();
      if (p.y < 0 || p.y > 2.4 || Math.abs(p.z) > 5.4) continue;
      const q = b.rotation();
      const ny = 1 - 2 * (q.x * q.x + q.z * q.z);
      if (Math.abs(ny) < 0.48) continue;
      // Project the tilted top face of the cylinder onto the x-z plane.
      const nx = (2 * (q.x * q.y - q.w * q.z)) / ny,
        nz = (2 * (q.z * q.y + q.w * q.x)) / ny;
      const cx = (p.x + 6) * scale - 0.5,
        cz = (p.z + 6) * scale - 0.5;
      const h = p.y + 0.069 / Math.abs(ny);
      for (let z = Math.ceil(cz - 11); z <= cz + 11; z++) {
        const dz = (z - cz) / scale;
        for (let x = Math.ceil(cx - 11); x <= cx + 11; x++) {
          const dx = (x - cx) / scale,
            dy = -dx * nx - dz * nz;
          if (dx * dx + dz * dz + dy * dy > 0.48 * 0.48) continue;
          const i = z * size + x;
          heights[i] = Math.max(heights[i], Math.min(255, (h + dy) * 100));
        }
      }
    }
    surface.needsUpdate = true;
  };
}
