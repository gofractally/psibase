// Run from the PsiDE root with PLAYWRIGHT_CORE or a local playwright-core installation.
// All HTTP requests are fulfilled in-memory, including the sandboxed scanner.
import { virtualCamera } from "../pass-broker.mjs";
import { createRequire } from "node:module";
import { resolve } from "node:path";
import assert from "node:assert/strict";
const require = createRequire(
  process.env.PLAYWRIGHT_CORE
    ? resolve(process.env.PLAYWRIGHT_CORE, "package.json")
    : import.meta.url,
);
const pw = require("playwright-core");
for (const engine of ["chromium", "webkit"]) {
  const browser = await pw[engine].launch();
  try {
    const page = await browser.newPage({
      viewport: { width: 390, height: 700 },
    });
    page.setDefaultTimeout(5000);
    page.on("pageerror", (e) => console.error(e.message));
    await page.route("**/*", (route) => {
      const name = new URL(route.request().url()).pathname;
      if (name === "/")
        return route.fulfill({
          contentType: "text/html",
          body: '<meta charset="utf-8"><link rel="stylesheet" href="./desk.css"><link rel="stylesheet" href="./pass.css"><iframe sandbox="allow-scripts" srcdoc="<video muted playsinline></video>"></iframe>',
        });
      return route.fulfill({
        path: resolve("." + name),
        contentType: name.endsWith(".css") ? "text/css" : "text/javascript",
        headers: { "access-control-allow-origin": "*" },
      });
    });
    await page.goto("https://preview.localhost/");
    const issued = await page.evaluate(async () => {
      const { createPassBroker } = await import("./pass-broker.mjs");
      const passes = (window.passes = createPassBroker());
      passes.switchAccount("alice");
      const call = (window.call = (op, fields) =>
        passes.request("alice", { op, nftId: 123, ...fields }));
      const key = await call("key");
      await call("reconcile", { ids: [], block: 1 });
      const row = (window.row = {
        publicKey: key.publicKey,
        title: "Night train",
        when: "Today, 10 PM",
        venue: "Station Hall",
        block: 3,
        context: "01".repeat(32),
      });
      const sync = await call("sync", row);
      await call("remove", { block: 2 });
      await call("show");
      return [Object.keys(key), sync.ready, key.publicKey];
    });
    assert.deepEqual(issued.slice(0, 2), [
      ["publicKey", "ready", "offline"],
      true,
    ]);
    assert.match(issued[2], /^0[23][0-9a-f]{64}$/);
    await page
      .getByRole("img", { name: "Entry code for Night train" })
      .waitFor();
    if (process.env.PASS_SHOTS)
      await page.screenshot({
        path: resolve(process.env.PASS_SHOTS, engine + "-pass.png"),
      });
    await page.evaluate(() => {
      window.clock = Date.now;
      Date.now = () => clock() + 61000;
    });
    await page.getByText("Code expired", { exact: true }).waitFor();
    assert.equal(await page.locator(".psi-pass svg").isVisible(), false);
    await page.evaluate(() => {
      Date.now = clock;
    });
    await page.getByText("Refresh code").click();
    await page.locator(".psi-pass-controls button:enabled").waitFor();
    await page.getByText("Close", { exact: true }).click();
    const held = await page.evaluate(async () => {
      passes.switchAccount("door");
      const key = await passes.request("door", { op: "status", nftId: 123 });
      window.shot = passes.request("door", { op: "camera" });
      return key.ready;
    });
    assert.equal(held, false);
    await page.locator(".psi-pass-scan").click();
    const child = page.frames()[1];
    await child.evaluate(virtualCamera, await page.evaluate(() => shot));
    const bytes = await child.evaluate(async () => {
      const { default: decode } =
        await import("https://preview.localhost/sdk/deps/jsqr.js");
      const player = document.querySelector("video");
      const stream = await navigator.mediaDevices.getUserMedia({
        video: true,
      });
      player.srcObject = stream;
      await Promise.race([
        player.play(),
        new Promise((_, no) =>
          setTimeout(() => no(Error("Camera failed to start")), 4000),
        ),
      ]);
      const canvas = document.createElement("canvas");
      const ctx = canvas.getContext("2d", { willReadFrequently: true });
      try {
        for (let i = 0; i < 15; i++) {
          if (player.readyState >= 2 && player.videoWidth) {
            canvas.width = player.videoWidth;
            canvas.height = player.videoHeight;
            ctx.drawImage(player, 0, 0);
            const image = ctx.getImageData(0, 0, canvas.width, canvas.height);
            const code = decode(image.data, image.width, image.height, {
              inversionAttempts: "dontInvert",
            });
            if (code) return code.binaryData;
          }
          await new Promise((r) => setTimeout(r, 125));
        }
      } finally {
        stream.getTracks().forEach((t) => t.stop());
      }
      throw Error("QR code failed to decode.");
    });
    assert.equal(bytes.length, 72);
    const qr = Buffer.from(bytes);
    assert.equal(qr.readUInt32LE(0), 123);
    assert.ok(Math.abs(qr.readUInt32LE(4) * 1000 - Date.now()) < 15000);
    const publicKey = await crypto.subtle.importKey(
      "raw",
      Buffer.from(issued[2], "hex"),
      { name: "ECDSA", namedCurve: "P-256" },
      false,
      ["verify"],
    );
    const message = Buffer.concat([
      Buffer.from("tickets/admit/v1"),
      Buffer.alloc(32, 1),
      qr.subarray(4, 8),
    ]);
    assert.equal(
      await crypto.subtle.verify(
        { name: "ECDSA", hash: "SHA-256" },
        publicKey,
        qr.subarray(8),
        message,
      ),
      true,
    );
    await page.evaluate(() => {
      window.cancelled = passes.request("door", { op: "camera" }).then(
        () => false,
        () => true,
      );
    });
    await page.locator(".psi-pass-scan").waitFor();
    assert.equal(
      await page.evaluate(async () => {
        passes.switchAccount("alice");
        return Promise.race([
          cancelled,
          new Promise((r) => setTimeout(() => r(false), 2000)),
        ]);
      }),
      true,
    );
    await page.evaluate(() => passes.browse());
    await page.getByText("Show entry code").click();
    await page
      .getByRole("img", { name: "Entry code for Night train" })
      .waitFor();
    await page.getByText("Close", { exact: true }).click();
    assert.deepEqual(
      await page.evaluate(async () => {
        const status = () => call("status").then((x) => x.ready);
        const restored = await status();
        await call("suspend", { block: 4 });
        const stale = await call("sync", row);
        const after = await call("sync", { ...row, block: 5 });
        await call("reconcile", { ids: [], block: 5 });
        const removed = (await call("status")).publicKey === undefined;
        passes.dispose();
        return [
          restored,
          stale.ready,
          after.ready,
          removed,
          await status().catch(() => "disposed"),
        ];
      }),
      [true, false, true, true, "disposed"],
    );
    console.log(
      engine +
        ": Home pass lifecycle, 72-byte QR, jsQR virtual camera and ECDSA verified",
    );
  } finally {
    await browser.close();
  }
}
