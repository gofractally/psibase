import test from "node:test";
import assert from "node:assert/strict";
import { mkdtemp, mkdir, readFile, writeFile, rm, readdir } from "node:fs/promises";
import { createHash } from "node:crypto";
import { join } from "node:path";
import { tmpdir } from "node:os";
import { brotliDecompressSync } from "node:zlib";
import { packHostedSDK } from "../hosted-release.mjs";

const file = (bytes) => ({
  bytes: bytes.length,
  sha256: createHash("sha256").update(bytes).digest("hex"),
});
test("Hosted SDK packing checks the input set and preserves decoded bytes", async (t) => {
  const site = await mkdtemp(join(tmpdir(), "psi-hosted-"));
  t.after(() => rm(site, { recursive: true, force: true }));
  await mkdir(join(site, "sdk/rust"), { recursive: true });
  if (process.versions.brotli !== "1.2.0") {
    await assert.rejects(packHostedSDK(site, {}), /Brotli 1.2.0/);
    return;
  }
  const large = Buffer.alloc(131073, 42);
  const small = Buffer.alloc(131072, 0);
  const expected = {
    "sdk/rust/compiler.wasm": file(large),
    "sdk/small": file(small),
  };
  await writeFile(join(site, "sdk/small"), small);
  await assert.rejects(packHostedSDK(site, expected), /Incomplete/);
  await writeFile(join(site, "sdk/extra"), small);
  await assert.rejects(packHostedSDK(site, expected), /Unexpected/);
  await rm(join(site, "sdk/extra"));
  const target = join(site, "sdk/rust/compiler.wasm");
  await writeFile(target, Buffer.alloc(large.length));
  await assert.rejects(packHostedSDK(site, expected), /input mismatch/);
  await writeFile(target, large);
  await packHostedSDK(site, expected);
  assert.deepEqual(await readdir(join(site, "sdk/rust")), ["compiler.wasm.br"]);
  assert.deepEqual(brotliDecompressSync(await readFile(target + ".br")), large);
  assert.deepEqual(await readFile(join(site, "sdk/small")), small);
});
