const { chromium } = require("playwright-core");
(async () => {
  const b = await chromium.launch({
    executablePath: "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    args: ["--use-angle=metal", "--enable-gpu", "--ignore-gpu-blocklist"],
  });
  try {
    const p = await b.newPage({ viewport: { width: 1440, height: 900 } });
    p.on("pageerror", (e) => console.error(e));
    p.on("console", (m) => {
      if (m.type() === "error") console.log(m.text().slice(0, 450));
    });
    await p.goto("http://127.0.0.1:8765/", { waitUntil: "networkidle" });
    await p.locator("#go:enabled").waitFor({ timeout: 20000 });
    await p.waitForTimeout(1900);
    console.log(
      await p.evaluate(() => {
        const gl = document.querySelector("canvas").getContext("webgl2");
        return gl.getParameter(gl.getExtension("WEBGL_debug_renderer_info").UNMASKED_RENDERER_WEBGL);
      }),
    );
    await p.locator("#go").click();
    console.log(
      await p.evaluate(
        () =>
          new Promise((done) => {
            let times = [],
              start = performance.now();
            requestAnimationFrame(function animate(now) {
              times.push(now);
              if (now - start < 1800) requestAnimationFrame(animate);
              else
                done({
                  frames: times.length,
                  ms: now - start,
                  fps: (1000 * (times.length - 1)) / (now - times[0]),
                });
            });
          }),
      ),
    );
    console.log(await p.locator("output").innerText());
  } finally {
    await b.close();
  }
})().catch((e) => {
  console.error(e);
  process.exitCode = 1;
});
