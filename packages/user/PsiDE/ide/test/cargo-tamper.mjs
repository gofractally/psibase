// Run on a local copy of your output. Never touch the original release.
import { readTree, createTree } from "../host.mjs";
import { resolve } from "node:path";
import { execFileSync } from "node:child_process";
import assert from "node:assert/strict";
import { schemaPaths } from "../cargo-schema.mjs";
import { writeFile } from "node:fs/promises";
const directory = resolve(process.argv[2]);
const files = await readTree(resolve(directory, "release"));
const altered = [
  ...schemaPaths,
  "schema/tickets.docs.json",
  ...[...files.keys()].filter((key) => key.endsWith(".wasm")),
].sort();
assert.equal(altered.length, 16);
for (const path of altered) {
  const data = files.get(path);
  data[data.length - 1] ^= 1;
}
files.set("site/unexpected.txt", new TextEncoder().encode("extra"));
const out = resolve(directory, "bad");
await createTree(out, files);
let report;
try {
  execFileSync(
    process.env.CLPSI_VERIFY_BIN || resolve("bin/clpsi"),
    ["pside", "verify", out, "--sdk", process.cwd(), "--report", "json"],
    { stdio: "pipe" },
  );
} catch (e) {
  if (e.status !== 1) throw e;
  report = JSON.parse(e.stdout);
}
assert.equal(report?.status, "mismatch");
assert.equal(report.ok, false);
const paths = (status) =>
  report.files
    .filter((row) => row.status === status)
    .map((row) => row.path)
    .sort();
assert.deepEqual(paths("changed"), altered);
assert.deepEqual(paths("unexpected"), ["site/unexpected.txt"]);
await writeFile(
  resolve(directory, "tampered.json"),
  JSON.stringify(report, null, 2) + "\n",
);
console.log("Rejected all 16 changed outputs and the unexpected file.");
