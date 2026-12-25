// node test/debug-native.mjs PROJECT RELEASE [service query plugin verify]
// Works for service-v1, funding and both implementations of Tickets.
import assert from "node:assert/strict";
import { compileDebug, debugTargets } from "../debug-compile.mjs";
import { extractSchemas } from "../schema.mjs";
import { readTree } from "../host.mjs";

const [, , source, release, ...roles] = process.argv;
assert(source && release, "Pass the source tree and its compiled release.");
const project = await readTree(source);
const files = await readTree(release);
const entries = debugTargets(project);
for (const role of roles)
  assert(entries.some((item) => item.role === role), "Unknown role " + role);
assert(entries.length);
for (const item of entries) {
  if (roles.length && !roles.includes(item.role)) continue;
  const { wasm, root, target } = await compileDebug(project, {
    target: item.target, files, log: console.log,
  });
  assert.ok(root.startsWith("/work"));
  assert.equal(target, item.target);
  const original = files.get(target);
  assert.deepEqual(extractSchemas(wasm), extractSchemas(original));
  const module = await WebAssembly.compile(wasm);
  const sections = WebAssembly.Module.customSections;
  const lines = new TextDecoder().decode(sections(module, ".debug_line")[0]);
  assert.ok(lines.includes(item.source.split("/").pop()), "Missing source " + item.source);
  assert.ok(sections(module, ".debug_info")[0].byteLength);
  const shipped = await WebAssembly.compile(original);
  assert.equal(sections(shipped, ".debug_info").length, 0);
  const exports = new Set(WebAssembly.Module.exports(module).map((e) => e.name));
  for (const { name } of WebAssembly.Module.exports(shipped))
    assert.ok(exports.has(name), "Missing ABI export " + name);
  console.log("Debug and release ABI checked for " + target);
}
