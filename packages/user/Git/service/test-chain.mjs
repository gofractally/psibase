// Run after building git.wasm with cargo psibase. No live accounts or network.
import { execute } from "../../PsiDE/ide/sdk/test-chain.mjs";
import { accountNumber } from "../../PsiDE/ide/sdk/account-codec.mjs";
import { readFile } from "node:fs/promises";
import { createHash } from "node:crypto";
import { join } from "node:path";
import assert from "node:assert/strict";

const wasm = await readFile(
  process.argv[2] ||
    join(process.env.CARGO_TARGET_DIR, "wasm32-wasip1/release/git.wasm"),
);
const key =
  "ecdsa-sha2-nistp256 AAAAE2VjZHNhLXNoYTItbmlzdHAyNTYAAAAIbmlzdHAyNTYAAABBBNyhQZvPHejtqzZsanuerhm46SeIjgMi9HOkmEPT/cgvevgZ3Vxca/BmbvvdTyYCu6FMJoTfYfLtzCGL221jb14=";
const install = [
  {
    account: "git",
    wasm: wasm.toString("hex"),
    sha256: createHash("sha256").update(wasm).digest("hex"),
  },
];
function arg(value) {
  const b = Buffer.alloc(9);
  if (typeof value === "bigint") {
    b.writeBigUInt64LE(value, 1);
    b[0] = 8;
    return b.toString("hex");
  }
  return "0400000004000000" + Buffer.from(value).toString("hex");
}
function step(as, method, value, expect = "ok") {
  return {
    as,
    name: method + " " + as,
    actions: [{ service: "git", method, bytes: arg(value) }],
    expect,
  };
}
const steps = [
  step("alice", "registerKey", "bogus", "Expected one OpenSSH"),
  step("alice", "registerKey", key + " test"),
  step("alice", "registerKey", key, "already registered"),
  step("bob", "revokeKey", key, "not registered by the sender"),
  step("bob", "getKeys", accountNumber("alice")),
  step("alice", "revokeKey", key),
  step("alice", "registerKey", key + " renamed", "already registered"),
  step("alice", "revokeKey", key + " again", "already revoked"),
  step("alice", "getKeys", accountNumber("alice")),
  step("alice", "getKeys", accountNumber("bob")),
];
const report = await execute(
  JSON.stringify({ suite: "tickets", install, steps }),
);
assert.equal(report.ok, true, report.error);
const returned = (index) =>
  Buffer.from(report.results[index].returns[0], "hex");
const registered = returned(4),
  revoked = returned(8);
// PSSZ list of one record. Its account and registration block must survive
// revocation; the optional revocation block is now present.
assert.equal(registered.readBigUInt64LE(8), accountNumber("alice"));
assert.equal(registered.subarray(24).toString(), key);
assert.equal(revoked.readBigUInt64LE(8), accountNumber("alice"));
assert.equal(registered.readUInt32LE(20), revoked.readUInt32LE(20));
assert.equal(revoked.subarray(28, -4).toString(), key);
assert.ok(
  revoked.readUInt32LE(revoked.length - 4) >= registered.readUInt32LE(20),
);
assert.equal(returned(9).length, 0);
console.log(
  "Git registration, sender restrictions, revocation and retained history passed.",
);
