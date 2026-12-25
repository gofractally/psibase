// Fast validation tests for the process request codec. For real Wasm macro
// compilation, run node test/macro-browser.mjs in the full SDK.
import test from "node:test";
import assert from "node:assert/strict";
import { WASI } from "../sdk/rust/wasi.mjs";
import { attachMacroHost } from "../macro-host.mjs";
const p = 128;
const query = [
  "cargo",
  "locate-project",
  "--workspace",
  "--message-format=plain",
  "--manifest-path=/work/pkg/Cargo.toml",
];

function processHost() {
  const wasi = new WASI({
    env: ["PWD=/work", "CARGO=/sdk/cargo", "RUSTC=/sdk/rustc"],
  });
  wasi.memory = new WebAssembly.Memory({ initial: 1 });
  wasi.fs.writeFile("/work/Cargo.toml", "[workspace]\n");
  wasi.fs.writeFile("/work/pkg/Cargo.toml", "[package]\n");
  const imports = wasi.imports();
  attachMacroHost(imports, wasi);
  const api = imports.psiserve_process;
  function invoke(args, streams = [-2, -1, -1]) {
    let cursor = 1024;
    const number = (v) => {
      wasi._writeU32(cursor, v);
      cursor += 4;
    };
    function string(s) {
      const data = new TextEncoder().encode(s);
      number(data.length);
      wasi._writeBytes(cursor, data);
      cursor += data.length;
    }
    number(1);
    number(args.length);
    args.forEach(string);
    number(0);
    string("");
    streams.forEach(number);
    return api.spawn(1024, cursor - 1024, p);
  }
  return { wasi, api, invoke, io: imports.wasi_snapshot_preview1 };
}

test("only exact workspace discovery is accepted and each child has one owner", () => {
  const { wasi, api, io, invoke } = processHost();
  assert.equal(invoke(query), 0);
  const read = (ptr) => wasi._dv().getUint32(ptr, true);
  const id = read(p),
    out = read(p + 8),
    err = read(p + 12);
  assert.notEqual(processHost().api.wait(id, 0, p), 0);
  assert.equal(api.poll(out, err, 240), 0);
  assert.equal(read(240), 3);
  wasi._writeU32(300, 320);
  wasi._writeU32(304, 100);
  assert.equal(io.fd_read(out, 300, 1, 308), 0);
  assert.equal(wasi._readStr(320, read(308)), "/work/Cargo.toml\n");
  assert.equal(io.fd_close(out), 0);
  assert.notEqual(api.poll(out, err, 240), 0);
  assert.equal(api.wait(id, 0, p), 0);
  assert.equal(read(p), 1);
  assert.equal(read(p + 4), 0);
  assert.notEqual(api.wait(id, 0, p), 0);
});

test("no arbitrary child launch, inherited files or malformed process request", () => {
  const { api, invoke } = processHost();
  for (const argv of [
    [],
    ["/bin/sh"],
    ["cargo", "build"],
    ["/sdk/cargo", "test"],
    [...query, "extra"],
    ["cargo\0", ...query.slice(1)],
    ["rustc", "--version"],
  ])
    assert.notEqual(invoke(argv), 0);
  assert.notEqual(invoke(query, [-2, 11, -1]), 0);
  assert.notEqual(api.spawn(65530, 50, 200), 0);
  assert.notEqual(api.spawn(0, 4, 200), 0);
  assert.notEqual(api.spawn(0, 5 << 20, 200), 0);
  assert.notEqual(api.spawn(0, 0, 65530), 0);
});

test("cancellation retires the handle and prevents execution", () => {
  const { api, wasi, invoke } = processHost();
  assert.equal(invoke(query), 0);
  const id = wasi._dv().getUint32(p, true);
  assert.equal(api.kill(id), 0);
  assert.equal(api.wait(id, 0, p), 0);
  assert.equal(wasi._dv().getUint32(p + 4, true), 137);
  assert.notEqual(api.kill(id), 0);
});
