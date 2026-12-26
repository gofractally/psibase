// Run after regenerating the native fixture and its default scenario.
// Only the checked-in test examples and the offline clpsi profile are updated.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFile, writeFile } from "node:fs/promises";
import { parseArgs } from "node:util";

const { values: { update } } = parseArgs({ options: { update: { type: "boolean" } } });
const file = path => new URL(path, import.meta.url);
const read = path => readFile(file(path), "utf8");
const kit = path => read("../test-chain/kit/" + path);
const sha = bytes => createHash("sha256").update(bytes).digest();
const [manifest, fixture, script, launcher] = await Promise.all([
  kit("services.json"), kit("native.json"), kit("chain.json"), read("test-chain.sh"),
]);
const { chainId } = JSON.parse(fixture);
assert.match(chainId, /^[0-9a-f]{64}$/);
const fingerprint = sha(Buffer.concat([sha(manifest), sha(fixture)])).toString("hex");
const scenario = JSON.parse(script);
assert.equal(scenario.kit, fingerprint, "Regenerate kit/chain.json for this capture.");
const field = /"chain":"[0-9a-f]{64}"/g;
assert.equal(launcher.match(field)?.length, 1, "Missing offline clpsi profile.");
const files = new Map([
  ["examples/tickets/tests/chain.json", script],
  ["test/native-ticket-reference/test/chain.json", script],
  ["test-chain.sh", launcher.replace(field, '"chain":"' + chainId + '"')],
]);
// The fork edits the same first event, then takes a different path. Preserve
// those edits while keeping the event relative to the new genesis clock.
const creation = scenario.steps[0].actions[0];
assert.equal(creation.method, "create");
assert.equal(creation.args.starts, JSON.parse(fixture).clock);
const branch = JSON.parse(await read("examples/tickets/tests/branch.chain.json"));
const fork = branch.steps[0].actions[0];
assert.equal(fork.method, creation.method);
for (const key of ["sale", "starts", "ends"]) fork.args[key] = creation.args[key];
for (const dir of ["examples/tickets/tests", "test/native-ticket-reference/test"])
  files.set(dir + "/branch.chain.json", JSON.stringify(branch, null, 2) + "\n");
for (const [path, expected] of files) {
  if (await read(path) === expected) continue;
  if (!update) throw Error(path + " is stale. Review the capture, then run prepare-test-kit.mjs --update.");
  await writeFile(file(path), expected);
}
console.log("Verified both Tickets scenarios and the offline clpsi chain", chainId);
