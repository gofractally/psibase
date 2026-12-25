// Digests of a reference run with native Binaryen 133, BINARYEN_CORES=1
// and the service options in cargo-opt.mjs. This tests the optimizer stage,
// independent of any downstream service wrapping or custom schema sections.
import test from "node:test";
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { createHash } from "node:crypto";
import { optimizeService, optimizerVersion } from "../cargo-opt.mjs";
import { generateTicketSchemas, schemaPaths } from "../cargo-schema.mjs";

const read = (path) => readFile(new URL(path, import.meta.url));
const hash = (bytes) => createHash("sha256").update(bytes).digest("hex");

test("the SDK's Wasm optimizer reproduces native Binaryen 133", async () => {
  assert.equal(optimizerVersion, "133");
  const cases = [
    [
      "../sdk/cargo/polyfill.wasm",
      "604c76295d5fec7e4d858b41bfc2696d45df9d49460a918600968c4566c43834",
    ],
    [
      "./native-ticket-reference/release/cli/cli.wasm",
      "50935106b6b37cb987cad8e66a8be01d6e3b35790bb5e2ec6f6a7c3ce554ada7",
    ],
  ];
  for (const [file, digest] of cases) {
    const input = await read(file);
    const original = hash(input);
    const optimized = await optimizeService(input);
    assert(WebAssembly.validate(optimized));
    assert.equal(hash(optimized), digest);
    assert.equal(hash(input), original);
  }
  // Every call owns an isolated memory and filesystem.
  assert.equal(
    hash(await optimizeService(await read(cases[0][0]))),
    cases[0][1],
  );
});

test("schema helper refuses unknown imports, missing exports and malformed modules", async () => {
  const header = [0, 97, 115, 109, 1, 0, 0, 0];
  // (module (import "env" "io" (func)))
  const foreign = Uint8Array.of(
    ...header,
    1,
    4,
    1,
    96,
    0,
    0,
    2,
    10,
    1,
    3,
    101,
    110,
    118,
    2,
    105,
    111,
    0,
    0,
  );
  assert(WebAssembly.validate(foreign));
  await assert.rejects(
    generateTicketSchemas(foreign),
    /Unsupported schema generator import env.io/,
  );
  await assert.rejects(
    generateTicketSchemas(Uint8Array.from(header)),
    /Missing schema generator ABI/,
  );
  await assert.rejects(
    generateTicketSchemas(new Uint8Array()),
    WebAssembly.CompileError,
  );
  await assert.rejects(
    optimizeService(new Uint8Array()),
    /Expected a linked service/,
  );
  assert.equal(new Set(schemaPaths).size, 10);
});
