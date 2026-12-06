#include <services/test/HandleDrive.hpp>
#include <services/test/HandleKeep.hpp>

#include <catch2/catch_all.hpp>
#include <psibase/DefaultTestChain.hpp>

#include <cstdint>
#include <tuple>

using namespace psibase;
using namespace TestService;

// The host checks the run mode of a writeOnly-database handle only when it is
// opened: for DbId::writeOnly, kvOpen refuses an open-for-write unless the
// context is sync (NativeFunctions.cpp kvOpen). kvPut re-checks that the
// bucket is a write bucket, but not that the context is still sync
// (NativeFunctions.cpp kvPut / getDbWrite). So a handle opened for write in
// callback mode (sync) and kept open could be used to write in rpc mode
// (async), which a fresh open in rpc mode forbids.
//
// This test asserts the DESIGNED behaviour: a write through the kept handle
// in rpc mode is refused, exactly as a fresh open-for-write in rpc mode is.
// If the hole exists, the kept-handle write is ACCEPTED, the driving action
// succeeds instead of failing, and the two kept-handle CHECKs below fail.
//
// rpc calls are run subjectively and are not re-executed when a block is
// replayed (TransactionContext enterRunMode / the rpc branch), so a row that
// such a write created would exist only on the producing node: a divergence.
TEST_CASE("run mode: a write through a kept writeOnly handle in rpc mode is refused")
{
   DefaultTestChain t;
   t.addService(HandleKeep::service, "HandleKeep.wasm", HandleKeep::flags);
   t.addService(HandleDrive::service, "HandleDrive.wasm", HandleDrive::flags);

   auto drive = t.from(HandleDrive::service).to<HandleDrive>();

   const std::string_view async = "database cannot be written in async context";

   // Control: a FRESH writeOnly open-for-write in rpc mode must be refused.
   // This is the rule the kept handle would be bypassing.
   CHECK(drive.controlFresh().failed(async));

   // Variant A: HandleKeep opens in callback mode, keeps the handle in a
   // global, then writes through it in rpc mode. Designed: refused.
   CHECK(drive.variantGlobal().failed(async));

   // Variant B: the raw handle number is returned to the driver in callback
   // mode and handed back to HandleKeep to write through in rpc mode.
   // Designed: refused. (Also shows whether a handle number is reachable
   // across instances / across a run-mode change.)
   CHECK(drive.variantPass().failed(async));

   // Corroboration: if either kept-handle write slipped through, the row it
   // writes exists in the writeOnly database on this (producing) node.
   auto row =
       t.kvGet<std::uint32_t>(DbId::writeOnly, std::tuple{HandleKeep::service, std::uint32_t{1}});
   INFO("writeOnly row present after the kept-handle writes (should be absent if refused): "
        << row.has_value());
   CHECK_FALSE(row.has_value());
}
