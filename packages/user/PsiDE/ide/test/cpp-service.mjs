// Standalone integration test for an installed C++ service SDK.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { compileCppService } from "../cpp-service.mjs";
import { compilerCache } from "../compiler-cache.mjs";
import { execute } from "../sdk/test-chain.mjs";

const bytes = (text) => new TextEncoder().encode(text);
const source = "services/venue.cpp";
const local = "libraries/prices/include/prices.hpp";
const dependency = "deps/fees/cpp/include/services/user/Fees.hpp";
const self = "cpp/include/services/user/Venue.hpp";
const project = new Map([
  [
    source,
    bytes(`
#include <boost/mp11.hpp>
#include <psibase/dispatch.hpp>
#include <generated/services/user/Venue.hpp>
#include <generated/services/user/Fees.hpp>
#include <prices.hpp>
#include "venue.hpp"
namespace test {
  class Venue : public psibase::Service {
    public:
      static constexpr auto service = psibase::AccountNumber("venue");
      int price(int seats) {
        static_assert(boost::mp11::mp_size<boost::mp11::mp_list<int>>::value == 1);
        return seats * (base + fee + tax + reserve);
      }
  };
  PSIO_REFLECT(Venue, method(price, seats))
}
PSIBASE_DISPATCH(test::Venue)
`),
  ],
  ["services/venue.hpp", bytes("constexpr int reserve = 2;")],
  [dependency, bytes("constexpr int fee = 3;")],
  [local, bytes("constexpr int base = 24;")],
  [
    "libraries/prices/include/psibase/dispatch.hpp",
    bytes("#error SDK header shadowed"),
  ],
]);
const bindings = new Map([[self, bytes("constexpr int tax = 1;")]]);
const logs = [];
const log = (text) => logs.push(text);
const records = new Map();
const cache = await compilerCache({ sdk: "a".repeat(64) }, log, () => ({
  get: (key) => records.get(key),
  put: (key, data) => records.set(key, data),
}));
// The cache must include the release profile so a non-LTO object or a
// different linker setting cannot satisfy the request.
const measured = {
  run(label, args, input, compile) {
    for (const flag of ["-Os", "-flto=full", "--threads=1", "--lto-O2"])
      assert.ok(args.includes(flag), "Missing release option " + flag);
    return cache.run(label, args, input, compile);
  },
};
const build = () => compileCppService(project, source, log, measured, bindings);
const code = await build();
project.set("ui/main.tsx", bytes("// UI only"));
assert.deepEqual(await build(), code);
assert(logs.some((line) => line.startsWith("Cache  Hit clang")));
assert.equal(logs.filter((line) => line.startsWith("Clang  ")).length, 1);

// Check every mounted header class against the real cache key, without
// invoking the compiler again for each edit.
const expectMiss = {
  run(label, args, input) {
    return cache.run(label, args, input, () => {
      throw Error("expected miss");
    });
  },
};
for (const [files, name] of [
  [project, source],
  [project, "services/venue.hpp"],
  [project, dependency],
  [project, local],
  [bindings, self],
]) {
  const original = files.get(name);
  files.set(name, bytes("// changed"));
  await assert.rejects(
    compileCppService(project, source, log, expectMiss, bindings),
    /expected miss/,
  );
  files.set(name, original);
}
const duplicate = new Map(project);
duplicate.set("deps/second/cpp/include/services/user/Fees.hpp", bytes(""));
await assert.rejects(
  compileCppService(duplicate, source, log, cache, bindings),
  /Duplicate generated header/,
);

// Source-level debugging keeps the user's object unoptimized, even with
// the SDK support archives supplied as bitcode.
const debug = await compileCppService(project, source, log, expectMiss, bindings, true);
assert(WebAssembly.Module.customSections(new WebAssembly.Module(debug), ".debug_info").length);
assert.equal(WebAssembly.Module.customSections(new WebAssembly.Module(code), ".debug_info").length, 0);

const install = [
  {
    account: "venue",
    wasm: Buffer.from(code).toString("hex"),
    sha256: createHash("sha256").update(code).digest("hex"),
  },
];
const steps = [
  {
    name: "Price four seats",
    as: "alice",
    actions: [{ service: "venue", method: "price", bytes: "0404000000" }],
    expect: "ok",
    returns: ["78000000"],
  },
];
const report = await execute(
  JSON.stringify({ suite: "tickets", install, steps }),
);
assert(report.ok, JSON.stringify(report.results));
console.log(
  "C++ service ran with PSIDK, Boost, project and generated headers. Release LTO, debug info and cache invalidation passed.",
);
