// Verify the actual Wasm compiler's platform crates, even when a stale catalog
// and all local dependency locks agree. Run after assembling a network SDK.
import assert from "node:assert/strict";
import { resolve } from "node:path";
import { home, readTree } from "../host.mjs";
import { cargoDriver } from "../cargo-driver.mjs";
import { generateBindingSchemas } from "../cargo-schema.mjs";
import { compareContracts, json } from "../interface-compat.mjs";
import { catalogSchemas, checkDependencies } from "../interface-project.mjs";

const projects = [
  resolve(home, "examples/tickets"),
  resolve(home, "templates/funding"),
  ...process.argv.slice(2).map((name) => resolve(name)),
];
const services = ["transact", "tokens", "nft", "setcode"];
const driver = await cargoDriver(await readTree(projects[0]), console.log);
const { psio, psibase } = driver.units.get("tickets").externs;
const probe = await driver.helper(
  "sdk_interfaces",
  `use psibase::{services, ToServiceSchema};
#[no_mangle]
pub extern "C" fn pside_schema(i: u32) -> u64 {
    let schema = match i {
        0 => services::transact::Wrapper::schema(),
        1 => services::tokens::Wrapper::schema(),
        2 => services::nft::Wrapper::schema(),
        3 => services::setcode::Wrapper::schema(),
        _ => return 0,
    };
    let bytes = Box::leak(psio::to_ijson(&schema).into_bytes().into_boxed_slice());
    ((bytes.len() as u64) << 32) | (bytes.as_ptr() as u64)
}`,
  { psio, psibase },
);
const linked = await generateBindingSchemas(driver.tools.schema(probe), services);
const catalog = await catalogSchemas();
for (const id of services) {
  const service = json(linked.get(id));
  if (id === "transact") {
    assert.ok(service.actions.signingHead, "SDK predates signingHead");
    assert.ok(!service.actions.headTapos, "Old Transact ABI in Rust SDK");
  }
  if (id === "setcode") {
    for (const action of ["setCode", "stageCode"]) {
      const ref = service.actions[action].params.value.Type.type;
      const row = service.types.types.find((entry) => entry.name === ref);
      const fields = row.type.value.Object.members.map((m) => m.name);
      assert.deepEqual(fields.slice(-2), ["inflatedSize", "code"], action);
    }
  }
  const methods = Object.keys(service.actions);
  const result = compareContracts(service, catalog[id], { methods });
  assert.deepEqual(result.issues, [], id + " SDK and catalog disagree");
  console.log(id, methods.length, "linked action contracts match the SDK catalog");
}
for (const path of projects) {
  const report = await checkDependencies(await readTree(path));
  assert.deepEqual(report.rows.filter((r) => r.issues?.length), [], path);
  assert.ok(report.ok, "Incompatible dependencies in " + path);
  console.log(path, "compatible");
}
