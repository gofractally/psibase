// Run-mode hole, gofractally/psibase#2416.
//
// The host checks the run mode of a writeOnly-database handle only when it is
// opened: for DbId::writeOnly, kvOpen refuses an open-for-write unless the
// context is sync (NativeFunctions.cpp kvOpen). kvPut re-checks only that the
// bucket is a write bucket, not that the context is still sync
// (NativeFunctions.cpp kvPut / getDbWrite). So a handle opened for write in
// callback mode (sync) and kept open can be used to write in rpc mode (async),
// which a fresh open in rpc mode forbids.
//
// Each control case (a fresh open-for-write in rpc mode is refused) asserts a
// rule that holds today and passes. Each case named "#2416 ..." asserts the
// DESIGNED behaviour (the kept-handle write in rpc mode is refused); that
// behaviour does not hold today, so the case is tagged [!shouldfail] and is an
// expected failure for gofractally/psibase#2416. The fix's commit removes the
// tag.
//
// rpc calls are run subjectively and are not re-executed on replay
// (TransactionContext), so a row such a write creates exists only on the
// producing node: a divergence.

#include <services/test/HandleDrive.hpp>
#include <services/test/HandleKeep.hpp>
#include <services/test/HandleUser.hpp>
#include <services/test/HandleUserDrive.hpp>

#include <catch2/catch_all.hpp>
#include <psibase/DefaultTestChain.hpp>

#include <cstdint>
#include <tuple>

using namespace psibase;
using namespace TestService;

namespace
{
   constexpr std::string_view async = "database cannot be written in async context";

   // Did the writeOnly row {service, 1} = 777 land on this (producing) node?
   bool rowPresent(DefaultTestChain& t, AccountNumber service)
   {
      return t.kvGet<std::uint32_t>(DbId::writeOnly, std::tuple{service, std::uint32_t{1}})
          .has_value();
   }
}  // namespace

// ---- privileged: a service that opens writeOnly itself via kvOpen ----

TEST_CASE("run mode: a fresh writeOnly open-for-write in rpc mode is refused (privileged)")
{
   DefaultTestChain t;
   t.addService(HandleKeep::service, "HandleKeep.wasm", HandleKeep::flags);
   t.addService(HandleDrive::service, "HandleDrive.wasm", HandleDrive::flags);
   auto drive = t.from(HandleDrive::service).to<HandleDrive>();
   CHECK(drive.controlFresh().failed(async));
}

TEST_CASE(
    "#2416 run mode: a kept writeOnly handle write in rpc mode is refused (privileged, global)",
          "[!shouldfail]")
{
   DefaultTestChain t;
   t.addService(HandleKeep::service, "HandleKeep.wasm", HandleKeep::flags);
   t.addService(HandleDrive::service, "HandleDrive.wasm", HandleDrive::flags);
   auto drive = t.from(HandleDrive::service).to<HandleDrive>();
   CHECK(drive.variantGlobal().failed(async));
   CHECK_FALSE(rowPresent(t, HandleKeep::service));
}

TEST_CASE(
    "#2416 run mode: a kept writeOnly handle write in rpc mode is refused (privileged, handle "
    "number carried across)",
          "[!shouldfail]")
{
   DefaultTestChain t;
   t.addService(HandleKeep::service, "HandleKeep.wasm", HandleKeep::flags);
   t.addService(HandleDrive::service, "HandleDrive.wasm", HandleDrive::flags);
   auto drive = t.from(HandleDrive::service).to<HandleDrive>();
   CHECK(drive.variantPass().failed(async));
   CHECK_FALSE(rowPresent(t, HandleKeep::service));
}

// ---- unprivileged: a service that gets its handle from the db service ----

TEST_CASE("run mode: a fresh db-service writeOnly open-for-write in rpc mode is refused "
          "(unprivileged)")
{
   DefaultTestChain t;
   t.addService(HandleUser::service, "HandleUser.wasm");
   t.addService(HandleUserDrive::service, "HandleUserDrive.wasm");
   auto drive = t.from(HandleUserDrive::service).to<HandleUserDrive>();
   CHECK(drive.controlFresh().failed(async));
}

TEST_CASE("#2416 run mode: a kept db-service writeOnly handle write in rpc mode is refused "
          "(unprivileged, global)",
          "[!shouldfail]")
{
   DefaultTestChain t;
   t.addService(HandleUser::service, "HandleUser.wasm");
   t.addService(HandleUserDrive::service, "HandleUserDrive.wasm");
   auto drive = t.from(HandleUserDrive::service).to<HandleUserDrive>();
   CHECK(drive.variantGlobal().failed(async));
   CHECK_FALSE(rowPresent(t, HandleUser::service));
}

TEST_CASE("#2416 run mode: a kept db-service writeOnly handle write in rpc mode is refused "
          "(unprivileged, handle number carried across)",
          "[!shouldfail]")
{
   DefaultTestChain t;
   t.addService(HandleUser::service, "HandleUser.wasm");
   t.addService(HandleUserDrive::service, "HandleUserDrive.wasm");
   auto drive = t.from(HandleUserDrive::service).to<HandleUserDrive>();
   CHECK(drive.variantPass().failed(async));
   CHECK_FALSE(rowPresent(t, HandleUser::service));
}
