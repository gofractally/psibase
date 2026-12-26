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
#include <psibase/storedCode.hpp>
#include <psibase/Actor.hpp>
#include <services/system/SetCode.hpp>
#include <psibase/dispatch.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/InclusionProof.hpp>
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
        static_assert(SystemService::Accounts::service == psibase::AccountNumber("accounts"));
        // Exercise the linked transaction tree and the block header decoder.
        // The short header cannot describe a valid block.
        SystemService::InclusionProof proof{};
        proof.header.resize(static_cast<unsigned>(seats) % 16);
        if (SystemService::checkInclusionProof({}, proof, {})) return -1;
        // doc/consensus/vectors/stored-code.json, setCode.
        const psibase::AccountNumber account{std::uint64_t{655149500968468480ULL}};
        const std::vector<char> module{
          0,97,115,109,1,0,0,0,1,9,1,96,5,126,126,126,127,127,0,3,2,1,0,
          7,10,1,6,99,97,108,108,101,100,0,0,10,4,1,2,0,11};
        const auto frame = psibase::notCompressed(module);
        if (frame.inflatedSize != 41) return -2;
        std::vector<char> stream{-128,2,16};
        stream.insert(stream.end(), module.begin(), module.end());
        stream.push_back(3);
        if (frame.code != stream) return -3;
        std::vector<char> expected{18,0,0,0,0,0,0,0,0,-113,23,9,0,0,41,0,0,0,18,0,0,0};
        expected.insert(expected.end(), stream.begin(), stream.end());
        const psibase::transactor<SystemService::SetCode> tx{account, SystemService::SetCode::service};
        auto uploaded = tx.setCode(account, 0, 0, frame.inflatedSize, frame.code);
        if (uploaded.rawData != expected) return -4;
        auto staged = tx.stageCode(account, std::uint64_t{7}, 0, 0, frame.inflatedSize, frame.code);
        auto args = std::tuple{account, std::uint64_t{7}, std::uint8_t{0},
                               std::uint8_t{0}, frame.inflatedSize, frame.code};
        if (staged.rawData != psio::to_pssz(args)) return -5;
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
const build = () => compileCppService(project, source, log, cache, bindings);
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
  "C++ service ran with PSIDK, Boost, project and generated headers. Cache invalidation passed.",
);
