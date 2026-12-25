import test from "node:test";
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import { join } from "node:path";
import { tmpdir } from "node:os";
import {
  embedSchemas,
  extractSchemas,
  verifySchemas,
  schemaNames,
  schemaSection,
} from "../schema.mjs";

const moduleHeader = Buffer.from("0061736d01000000", "hex");
const vector =
  "0061736d0100000000160f707369626173652e736368656d6173010105020102";
const rpc = new Map([["rpc.bin", Uint8Array.of(1, 2)]]);
const tickets = new URL("./native-ticket-reference/", import.meta.url);

test("v1 golden bytes and public section name", () => {
  const wasm = embedSchemas(moduleHeader, rpc);
  assert.equal(Buffer.from(wasm).toString("hex"), vector);
  assert.deepEqual(extractSchemas(wasm), rpc);
  const sections = WebAssembly.Module.customSections(
    new WebAssembly.Module(wasm),
    schemaSection,
  );
  assert.equal(sections.length, 1);
  assert.deepEqual(
    new Uint8Array(sections[0]),
    Uint8Array.of(1, 1, 5, 2, 1, 2),
  );
});

test("all names, stable ordering, exact bytes and idempotence", () => {
  const files = new Map(
    schemaNames.map((name, index) => [
      name,
      new TextEncoder().encode(
        name.endsWith(".json")
          ? '{ "a" : 1 }\n'
          : "schema " + index + "x".repeat(180),
      ),
    ]),
  );
  const extra = Buffer.from("00030178ab", "hex");
  const original = Buffer.concat([moduleHeader, extra]);
  const wasm = embedSchemas(original, files);
  assert.deepEqual(wasm.subarray(0, original.length), new Uint8Array(original));
  assert.deepEqual(wasm, embedSchemas(original, new Map([...files].reverse())));
  assert.deepEqual(wasm, embedSchemas(wasm, files));
  assert.deepEqual(extractSchemas(wasm), files);
  assert.equal(verifySchemas(wasm, files), true);
  assert.throws(() => verifySchemas(wasm, rpc), /differ/);
  assert.throws(() => embedSchemas(wasm, rpc), /Conflicting/);
  files.get("schema.bin")[0]++;
  assert.throws(() => verifySchemas(wasm, files), /differ/);
});

test("Tickets plugin and both existing LiveQuery artifacts round trip", async () => {
  const original = await readFile(
    new URL("release/client/client-plugin.wasm", tickets),
  );
  const files = new Map();
  for (const f of ["schema.bin", "schema.graphql"])
    files.set(
      f,
      new Uint8Array(await readFile(new URL("schema/" + f, tickets))),
    );
  const wasm = embedSchemas(original, files);
  assert.deepEqual(
    [...WebAssembly.Module.exports(new WebAssembly.Module(wasm))],
    [...WebAssembly.Module.exports(new WebAssembly.Module(original))],
  );
  assert.deepEqual(extractSchemas(wasm), files);
  assert.equal(verifySchemas(wasm, files), true);
});

test("a trapping start function does not run during extraction", () => {
  const trap = Buffer.from(
    "0061736d01000000010401600000030201000801000a05010300000b",
    "hex",
  );
  const wasm = embedSchemas(trap, rpc);
  assert.deepEqual(extractSchemas(wasm), rpc);
  assert.throws(
    () => new WebAssembly.Instance(new WebAssembly.Module(wasm)),
    WebAssembly.RuntimeError,
  );
});

test("reject invalid modules, duplicated sections and noncanonical records", () => {
  const good = Buffer.from(vector, "hex");
  const malformed = (hex) =>
    Buffer.concat([good.subarray(0, 8), Buffer.from(hex, "hex")]);
  assert.throws(() => extractSchemas(Buffer.alloc(0)), /core Wasm/);
  assert.throws(() => extractSchemas(moduleHeader), /No embedded/);
  assert.throws(() => extractSchemas(good.subarray(0, -1)), /Truncated/);
  assert.throws(() => extractSchemas(malformed("008080808010")), /varuint32/);
  assert.throws(() => extractSchemas(malformed("01000100")), /core section/);
  assert.throws(
    () => extractSchemas(Buffer.concat([good, good.subarray(8)])),
    /Duplicate/,
  );
  assert.throws(
    () =>
      extractSchemas(
        Buffer.concat([
          good.subarray(0, 9),
          Buffer.from([150, 0]),
          good.subarray(10),
        ]),
      ),
    /Noncanonical/,
  );
  const bad = (hex) => {
    const b = Buffer.concat([good.subarray(0, -6), Buffer.from(hex, "hex")]);
    b[9] = b.length - 10;
    return () => extractSchemas(b);
  };
  assert.throws(bad("020105020102"), /version/);
  assert.throws(bad("0100"), /count/);
  assert.throws(bad("0101ff0101"), /kind/);
  assert.throws(bad("0102050101050102"), /kind/);
  assert.throws(bad("0102050101030102"), /kind/);
  assert.throws(bad("01010582000102"), /Noncanonical/);
  assert.throws(bad("01010503ff"), /Truncated/);
  assert.throws(bad("010105010102"), /Trailing/);
});

test("reject unknown names, oversized records and broken text", () => {
  const wrap = (name, bytes) => () =>
    embedSchemas(moduleHeader, new Map([[name, bytes]]));
  assert.throws(wrap("../rpc.bin", Buffer.from([1])), /Unknown/);
  assert.throws(wrap("rpc.bin", Buffer.alloc(0)), /Empty/);
  assert.throws(wrap("rpc.bin", Buffer.alloc(16 * 1024 * 1024)), /too large/);
  assert.throws(wrap("schema.graphql", Buffer.from([255])), TypeError);
  assert.throws(wrap("service.schema.json", Buffer.from("[]")), /JSON object/);
  assert.throws(wrap("service.schema.json", Buffer.from("{")), SyntaxError);
});

test("CLI creates new outputs, verifies exact contents and refuses overwrites", async (t) => {
  const temp = await mkdtemp(join(tmpdir(), "schema-test-"));
  t.after(() => rm(temp, { recursive: true, force: true }));
  const cli = (...args) =>
    execFileSync(
      process.execPath,
      [fileURLToPath(new URL("../schema.mjs", import.meta.url)), ...args],
      { stdio: "pipe" },
    );
  // Only the canonical PQL section inputs belong here. The project now
  // also includes independent service and action schemas in this folder.
  const src = join(temp, "section");
  await mkdir(src);
  for (const name of ["schema.bin", "schema.graphql", "node.graphql"]) {
    await writeFile(
      join(src, name),
      await readFile(new URL("schema/" + name, tickets)),
    );
  }
  const input = join(temp, "input.wasm"),
    out = join(temp, "out.wasm"),
    dir = join(temp, "extracted");
  await writeFile(input, moduleHeader);
  cli("embed", input, src, out);
  cli("extract", out, dir);
  cli("verify", out, src);
  cli("verify", out, dir);
  assert.throws(() => cli("extract", out, dir));
  assert.throws(() => cli("embed", input, src, out));
  await writeFile(join(dir, "schema.bin"), Uint8Array.of(255));
  assert.throws(() => cli("verify", out, dir));
  assert.deepEqual(await readFile(input), moduleHeader);
});
