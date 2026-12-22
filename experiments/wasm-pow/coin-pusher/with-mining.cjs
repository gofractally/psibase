const { chromium } = require("playwright-core");
const path = require("node:path");
(async () => {
  const browser = await chromium.launch({
    executablePath: "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  });
  try {
    const page = await browser.newPage();
    await page.route("http://127.0.0.1:8765/rapier.mjs", (r) =>
      r.request().url().endsWith(".mjs")
        ? r.fulfill({
            path: path.resolve("node_modules/@dimforge/rapier3d-compat/dist/rapier.mjs"),
            contentType: "text/javascript",
          })
        : r.fulfill({
            body: "<!doctype html><title>Pusher physics timing</title>",
            contentType: "text/html",
          }),
    );
    await page.route("http://127.0.0.1:8765/", (r) =>
      r.fulfill({ body: "<!doctype html><title>Physics timing</title>", contentType: "text/html" }),
    );
    await page.goto("http://127.0.0.1:8765/");
    page.on("console", (m) => console.log(m.text()));
    await page.evaluate(async () => {
      const R = (await import("/rapier.mjs")).default;
      await R.init();
      console.log(R.version(), navigator.userAgent);
      const miner = new Worker("/miner.js", { type: "module" });
      let id = 0;
      async function startMine() {
        return new Promise((resolve, reject) => {
          const ticket = "01".repeat(32) + "0e" + "00".repeat(16);
          miner.onmessage = ({ data }) => {
            if (data.kind === "complete") resolve(data);
            if (data.kind === "error") reject(data.message);
          };
          miner.onerror = (e) => reject(e.message);
          miner.postMessage({
            id: ++id,
            ticket,
            practice: true,
            deadline: performance.timeOrigin + performance.now() + 3000,
          });
        });
      }
      for (const active of [false, true, true, false]) {
        const width = 12,
          depth = 10,
          layers = 2;
        const world = new R.World({ x: 0, y: -90, z: 0 });
        world.timestep = 1 / 120;
        function part(desc, pos, shape) {
          const b = world.createRigidBody(desc.setTranslation(...pos));
          world.createCollider(shape.setFriction(0.33).setRestitution(0.045), b);
          return b;
        }
        function wall(x, y, z, w, h, d) {
          part(R.RigidBodyDesc.fixed(), [x, y, z], R.ColliderDesc.cuboid(w, h, d));
        }
        const half = width * 0.51;
        wall(0, -0.15, depth / 2, half, 0.15, depth / 2 + 0.15);
        for (const sign of [-1, 1]) wall((half + 0.1) * sign, 1, depth / 2, 0.1, 1, depth / 2 + 0.4);
        const blade = part(
          R.RigidBodyDesc.kinematicPositionBased(),
          [0, 0.32, depth + 0.4],
          R.ColliderDesc.cuboid(half - 0.02, 0.3, 0.3),
        );
        const coins = [];
        function coin(x, y, z) {
          const c = part(
            R.RigidBodyDesc.dynamic(),
            [x, y, z],
            R.ColliderDesc.roundCylinder(0.051, 0.475, 0.02),
          );
          coins.push(c);
          return c;
        }
        for (let h = 0; h < layers; h++)
          for (let i = 0; i < depth; i++)
            for (let j = 0; j < width; j++)
              coin(
                (j + 0.5 - width / 2) * 1.01 + 0.025 * Math.cos(j + i + h),
                0.085 + h * 0.16,
                i + 0.5 + 0.025 * Math.sin(j + i + h),
              );
        const n = coins.length;
        const samples = [];
        let falls = 0;
        let seed = 42;
        let mining;
        let t0;
        for (let i = 0; i < 480; i++) {
          if (i === 120) {
            t0 = performance.now();
            mining = startMine();
            if (!active) break;
          }
          if (i >= 120 && i % 2 === 0) {
            const delay = t0 + ((i - 120) * 1000) / 120 - performance.now();
            if (delay > 0) await new Promise((res) => setTimeout(res, delay));
          }
          const start = performance.now();
          const stroke = 1 - Math.cos((i * 2 * Math.PI) / 240);
          blade.setNextKinematicTranslation({ x: 0, y: 0.32, z: depth + 0.4 - 0.8 * stroke });
          if (i % 120 === 0) {
            let c = coin(0.28 * width * Math.sin(i), 2.6, depth - 2.3);
            c.setAngvel({ x: 0.8, y: 1, z: 2 }, true);
            c.enableCcd(true);
          }
          world.step();
          for (const c of coins)
            if (c.translation().y < -2) {
              seed = (seed * 16807) % 2147483647;
              c.setTranslation(
                {
                  x: (seed / 2147483647 - 0.5) * (width - 1),
                  y: 2 + (seed % 7) / 4,
                  z: depth - 0.6 - (seed % 41) / 39,
                },
                true,
              );
              c.setLinvel({ x: 0, y: 0, z: 0 }, true);
              falls++;
            }
          if (i >= 120) samples.push(performance.now() - start);
        }
        const result = await mining;
        console.log(
          JSON.stringify({
            active,
            attempts: result.attempts,
            ms: result.elapsedMs,
            physicsSteps: samples.length,
          }),
        );
        if (!active) {
          world.free();
          continue;
        }
        samples.sort((a, b) => a - b);
        const mean = samples.reduce((a, b) => a + b, 0) / samples.length;
        console.log(
          JSON.stringify({
            initialCoins: n,
            falls,
            meanMsPerStep: mean,
            p50: samples[180],
            p95: samples[342],
            meanMsPer60HzFrame: mean * 2,
          }),
        );
        world.free();
      }
    });
  } finally {
    await browser.close();
  }
})().catch((e) => {
  console.error(e);
  process.exitCode = 1;
});
