// Optional maintainer test. Compare a native wasm-opt binary with the SDK
// optimizer at the same point in the pipeline, before Walrus and embedding.
import { createRequire } from "node:module";
import { execFileSync } from "node:child_process";
import { readFile, mkdtemp, rm } from "node:fs/promises";
import { join, resolve } from "node:path";
import { tmpdir } from "node:os";
import { createHash } from "node:crypto";
import assert from "node:assert/strict";
import {
  optimizeService,
  optimizationFlags,
  optimizerVersion,
} from "../cargo-opt.mjs";

const files = process.argv.slice(2);
if (!files.length)
  throw Error("Usage: node test/cargo-opt-browser.mjs SERVICE.wasm [...]");
const pw = createRequire(
  process.env.PLAYWRIGHT_CORE
    ? resolve(process.env.PLAYWRIGHT_CORE, "package.json")
    : import.meta.url,
)("playwright-core");
const resources = new Map();
for (const path of [
  "sdk/rust/fs.mjs",
  "sdk/rust/wasi.mjs",
  "sdk/input.mjs",
  "sdk/cargo/wasm-opt.wasm",
  "cargo-opt.mjs",
])
  resources.set(
    "/" + path,
    await readFile(new URL("../" + path, import.meta.url)),
  );
const expected = {};
assert.equal(
  execFileSync("wasm-opt", ["--version"], { encoding: "utf8" }).trim(),
  "wasm-opt version " + optimizerVersion,
);
const work = await mkdtemp(join(tmpdir(), "pside-opt-"));
try {
  const output = join(work, "native.wasm");
  for (const [i, path] of files.entries()) {
    const name = "/case-" + i + ".wasm";
    const input = await readFile(resolve(path));
    resources.set(name, input);
    execFileSync(
      "wasm-opt",
      [resolve(path), ...optimizationFlags, "-o", output],
      {
        env: { ...process.env, BINARYEN_CORES: "1", LANG: "C" },
      },
    );
    const native = await readFile(output);
    assert(
      native.equals(await optimizeService(input)),
      path + " differs in Node",
    );
    expected[name] = createHash("sha256").update(native).digest("hex");
  }
} finally {
  await rm(work, { recursive: true, force: true });
}
for (const engine of ["chromium", "webkit"]) {
  const browser = await pw[engine].launch({
    executablePath:
      engine === "chromium" ? process.env.CHROME : process.env.WEBKIT,
  });
  try {
    const page = await browser.newPage();
    await page.route("**/*", async (route) => {
      const { origin, pathname } = new URL(route.request().url());
      if (origin !== "https://pside.test") return route.abort();
      if (pathname === "/")
        return route.fulfill({
          contentType: "text/html",
          body: "<!doctype html><title>Binaryen checks</title>",
        });
      if (!resources.has(pathname)) return route.abort();
      return route.fulfill({
        contentType: pathname.endsWith(".wasm")
          ? "application/wasm"
          : "text/javascript",
        body: resources.get(pathname),
      });
    });
    await page.goto("https://pside.test");
    const result = await page.evaluate(async (paths) => {
      const { optimizeService } = await import("/cargo-opt.mjs");
      const output = {};
      for (const path of paths) {
        const input = new Uint8Array(await (await fetch(path)).arrayBuffer());
        const data = await optimizeService(input);
        output[path] = Array.from(
          new Uint8Array(await crypto.subtle.digest("SHA-256", data)),
          (x) => x.toString(16).padStart(2, "0"),
        ).join("");
      }
      return output;
    }, Object.keys(expected));
    assert.deepEqual(result, expected);
    console.log(
      engine,
      files.length,
      "optimizer outputs match native Binaryen and Node",
    );
  } finally {
    await browser.close();
  }
}
