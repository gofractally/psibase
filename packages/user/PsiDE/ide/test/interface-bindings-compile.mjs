// Opt-in conformance check, run from a prepared SDK:
//   node test/interface-bindings-compile.mjs
// Recompile each generated Rust interface with the browser Wasm toolchain,
// extract its reflected API, and compare the actual contract to the source.
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { join } from "node:path";
import { readTree, home } from "../host.mjs";
import { cargoDriver } from "../cargo-driver.mjs";
import { generateBindingSchemas } from "../cargo-schema.mjs";
import { generateBindings } from "../interface-bindings.mjs";
import { PsszSchema } from "../sdk/pql/pssz.js";
import { psszEquivalent } from "../sdk/pql/pssz-evolve.js";

const decode = (data) => new TextDecoder().decode(data);
const catalog = JSON.parse(await readFile(join(home, "sdk/interfaces.json")));
const sources = [catalog.tokens, catalog.nft];
for (const file of ["tickets", "tickets-rpc", "verify-tkt"]) {
  const path = join(
    home,
    "test/native-ticket-reference/schema",
    file + ".json",
  );
  sources.push(JSON.parse(await readFile(path)).schema);
}
const driver = await cargoDriver(
  await readTree(join(home, "examples/tickets")),
  console.log,
);
const sdk = driver.units.get("tickets").externs;
const deps = { psio: sdk.psio, psibase: sdk.psibase };
const cases = [];
for (const s of sources) {
  const binding = generateBindings(new TextEncoder().encode(JSON.stringify(s)));
  const cargo = binding.get("rust/Cargo.toml");
  const [manifest] = driver.tools.manifests([decode(cargo)]);
  const name = manifest.package.name;
  const root = "generated/" + name;
  const entry = root + "/src/lib.rs";
  driver.fs.writeFile(driver.root + "/" + root + "/Cargo.toml", cargo);
  driver.fs.writeFile(
    driver.root + "/" + entry,
    binding.get("rust/src/lib.rs"),
  );
  const externs = {};
  for (const crate of Object.keys(manifest.dependencies)) {
    const alias = crate.replaceAll("-", "_");
    assert.ok(sdk[alias], "Unknown SDK dependency " + crate);
    externs[alias] = sdk[alias];
  }
  driver.units.set(name, {
    root,
    entry,
    types: ["rlib"],
    package: { description: "" },
    cfg: [],
    externs,
  });
  await driver.compile(name);
  const alias = name.replaceAll("-", "_");
  deps[alias] = "@" + name;
  cases.push(
    cases.length +
      " => psio::to_ijson(&" +
      alias +
      "::Wrapper::schema()).into_bytes(),",
  );
}
const wasm = await driver.helper(
  "binding_check",
  `use psibase::ToServiceSchema;
#[no_mangle]
pub extern "C" fn pside_schema(index: u32) -> u64 {
    let bytes = match index {
        ${cases.join("\n        ")}
        _ => return 0,
    };
    let bytes = Box::leak(bytes.into_boxed_slice());
    ((bytes.len() as u64) << 32) | (bytes.as_ptr() as u64)
}
`,
  deps,
);
const outputs = await generateBindingSchemas(
  driver.tools.schema(wasm),
  sources.map((s) => s.service),
);
let count = 0;
for (const source of sources) {
  const actual = JSON.parse(decode(outputs.get(source.service)));
  const [a, b] = [source, actual].map((s) =>
    PsszSchema.fromJson(JSON.stringify(s.types)),
  );
  for (const group of ["actions", "history", "merkle"]) {
    assert.deepEqual(
      Object.keys(actual[group]).sort(),
      Object.keys(source[group]).sort(),
    );
    for (const [name, item] of Object.entries(source[group])) {
      const other = actual[group][name];
      for (const k of ["params", "result", "type"]) {
        assert.equal(Boolean(other[k]), Boolean(item[k]));
        if (!item[k]) continue;
        const result = psszEquivalent(
          a.type(item[k].value.Type.type),
          b.type(other[k].value.Type.type),
        );
        assert.ok(
          result.ok,
          [source.service, group, name, k, JSON.stringify(result)].join(" "),
        );
        count++;
      }
    }
  }
}
console.log(
  count +
    " generated Rust parameter, result and event contracts match the published APIs.",
);
