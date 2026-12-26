// Live macOS WebKit test using an isolated HTTPS loopback fixture. No browser
// profile is opened and no system trust settings are changed.
import { test } from "node:test";
import assert from "node:assert/strict";
import { execFile, execFileSync } from "node:child_process";
import { readFileSync, mkdtempSync, rmSync } from "node:fs";
import { createServer } from "node:https";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";

const {
  PSIBASE_TEST_CERT: cert,
  PSIBASE_TEST_KEY: key,
  PSIBASE_TEST_ROOT: root = "tix31.localhost",
  PSIBASE_TEST_APPEX: existing,
  REQUIRE_APPLE_MODEL: required,
} = process.env;
const cwd = fileURLToPath(new URL("../", import.meta.url));
const env = {
  DEVELOPER_DIR: "/Applications/Xcode.app/Contents/Developer",
  ...process.env,
};
const child = `<!doctype html><meta charset="utf-8"><script>
const report = (event, extra = {}) =>
  window.webkit.messageHandlers.observer.postMessage({ event, ...extra });
const request = (request) => new Promise(resolve => {
  const {port1, port2} = new MessageChannel();
  port1.onmessage = e => resolve(e.data);
  window.postMessage({psibaseOnDevice: 1, request}, location.origin, [port2]);
});
window.addEventListener("load", async () => {
  report("sent", {
    parent: location.ancestorOrigins[0] + "/",
    secure: String(isSecureContext),
  });
  const state = await request({action:"status"});
  if (state?.available === false) return report("unavailable");
  if (state?.available !== true) return report("bad status");
  const model = "apple-on-device";
  const reply = await request({action: "infer", input:{
    model,
    messages: [{role:"user", content:"Answer with only the single word MAPLE."}],
    max_tokens: 64,
  }});
  if (reply?.reply?.model !== model) return report("bad response");
  report("done", {text: reply.reply.choices[0].message.content});
});
</script>`;

const skip = !cert || !key || process.platform !== "darwin";
test("Safari Web Extension in macOS WebKit", {
  skip: skip && required !== "1" ? "Supply a trusted loopback certificate on macOS." : false,
}, async (t) => {
  assert.ok(cert && key, "Set PSIBASE_TEST_CERT and PSIBASE_TEST_KEY.");
  assert.match(root, /^(?:[a-z0-9-]+\.)*localhost$/);
  const stage = mkdtempSync(join(tmpdir(), "psibase-webkit-"));
  t.after(() => rmSync(stage, { recursive: true, force: true }));
  const app = join(stage, "build");
  if (!existing) execFileSync("./build.sh", [app], { cwd, env });
  const bundle = existing
    ? resolve(existing)
    : join(app, "Psibase AI.app/Contents/PlugIns/PsibaseAIExtension.appex");
  const runner = join(stage, "fixture");
  execFileSync("xcrun", [
    "swiftc", "-swift-version", "5", "-parse-as-library", "-D", "PSIBASE_WEBKIT",
    "Engine.swift", "Extension/SafariWebExtensionHandler.swift",
    "test/NativeMessage.swift", "test/WebKit.swift", "-o", runner,
  ], { cwd, env });

  const server = createServer({ cert: readFileSync(cert), key: readFileSync(key) }, (req, res) => {
    const authority = (subdomain) => subdomain + "." + root + ":" + server.address().port;
    if (req.headers.host === authority("supervisor") && req.url === "/host.html") {
      res.writeHead(200, { "content-type": "text/html" });
      return res.end(child);
    }
    if ([authority("home"), authority("other")].includes(req.headers.host) && req.url === "/") {
      res.writeHead(200, { "content-type": "text/html" });
      return res.end(`<!doctype html><iframe src="https://${authority("supervisor")}/host.html"></iframe>`);
    }
    res.writeHead(404).end();
  });
  await new Promise(resolve => server.listen(0, "127.0.0.1", resolve));
  t.after(() => server.close());
  const site = root + ":" + server.address().port;
  for (const scenario of ["allowed", "mismatch", "denied"]) {
    await t.test(scenario, async (t) => {
      const parent = scenario === "mismatch" ? "other" : "home";
      const { stdout } = await promisify(execFile)(runner, [
        bundle, `https://${parent}.${site}/`, `https://supervisor.${site}/host.html`, scenario,
      ], { timeout: 50000 });
      if (scenario !== "allowed") return assert.equal(stdout.trim(), "blocked");
      if (stdout.trim() === "unavailable" && required !== "1")
        return t.skip("Apple Intelligence unavailable on this Mac");
      assert.match(stdout, /^reply .+/);
      t.diagnostic(stdout.trim());
    });
  }
});
