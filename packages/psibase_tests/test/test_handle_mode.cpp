// Run modes and database handles, gofractally/psibase#2416.
//
// The hole. The host checked the run mode of a database handle only when
// the handle was opened: for DbId::writeOnly, kvOpen refuses an
// open-for-write unless the context is sync. kvPut checked only that the
// handle is a write handle. A handle opened for write in callback mode
// (sync) and kept open could therefore write in rpc mode (async), which a
// fresh open in rpc mode forbids. rpc calls are run subjectively and are not
// re-executed on replay, so a row such a write creates exists only on the
// producing node.
//
// The rule now. Every read and write through a handle is held, when it is
// made, to the rule the open is held to, with the same messages
// (NativeFunctions.cpp checkDbAccess; the Rust node's check_db_access). The
// cases named "#2416 ..." are the ones that failed before the fix.
//
// Who may be called in a run mode. A call that asks for rpc mode ("subjective
// mode") or callback mode is refused unless the code row of the service
// called allows that mode (CodeRow::allowSubjectiveMode, allowCallbackMode),
// whoever the caller is. The flags are set the way every flag is: by the
// setcode service acting for itself.
//
// Every case has the tag [handle-mode]: the Rust node's tester runs them too
// (rust-node-handle-mode).

#include <services/system/SetCode.hpp>
#include <services/test/HandleDrive.hpp>
#include <services/test/HandleKeep.hpp>
#include <services/test/HandleUser.hpp>
#include <services/test/HandleUserDrive.hpp>

#include <catch2/catch_all.hpp>
#include <psibase/DefaultTestChain.hpp>

#include <cstdint>
#include <tuple>

using namespace psibase;
using namespace SystemService;
using namespace TestService;

namespace
{
   constexpr std::string_view async = "database cannot be written in async context";
   constexpr std::string_view noSubjective = "service may not be called in subjective mode";
   constexpr std::string_view noCallback   = "service may not be called in callback mode";

   // Did the writeOnly row {service, 1} = 777 land on this (producing) node?
   bool rowPresent(DefaultTestChain& t, AccountNumber service)
   {
      return t.kvGet<std::uint32_t>(DbId::writeOnly, std::tuple{service, std::uint32_t{1}})
          .has_value();
   }

   std::uint64_t flagsOf(DefaultTestChain& t, AccountNumber service)
   {
      auto row = t.kvGet<CodeRow>(DbId::native, codeKey(service));
      return row ? row->flags : 0;
   }
}  // namespace

// ---- privileged: a service that opens writeOnly itself via kvOpen ----

TEST_CASE("run mode: a fresh writeOnly open-for-write in rpc mode is refused (privileged)",
          "[handle-mode]")
{
   DefaultTestChain t;
   t.addService(HandleKeep::service, "HandleKeep.wasm", HandleKeep::flags);
   t.addService(HandleDrive::service, "HandleDrive.wasm", HandleDrive::flags);
   auto drive = t.from(HandleDrive::service).to<HandleDrive>();
   CHECK(drive.controlFresh().failed(async));
}

TEST_CASE(
    "#2416 run mode: a kept writeOnly handle write in rpc mode is refused (privileged, global)",
    "[handle-mode]")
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
    "[handle-mode]")
{
   DefaultTestChain t;
   t.addService(HandleKeep::service, "HandleKeep.wasm", HandleKeep::flags);
   t.addService(HandleDrive::service, "HandleDrive.wasm", HandleDrive::flags);
   auto drive = t.from(HandleDrive::service).to<HandleDrive>();
   CHECK(drive.variantPass().failed(async));
   CHECK_FALSE(rowPresent(t, HandleKeep::service));
}

TEST_CASE("run mode: a kept writeOnly handle still writes in the mode that permits it "
          "(privileged)",
          "[handle-mode]")
{
   DefaultTestChain t;
   t.addService(HandleKeep::service, "HandleKeep.wasm", HandleKeep::flags);
   t.addService(HandleDrive::service, "HandleDrive.wasm", HandleDrive::flags);
   auto drive = t.from(HandleDrive::service).to<HandleDrive>();
   // callback: open and keep; rpc: a call that leaves the handle alone;
   // callback: write through the kept handle
   CHECK(drive.variantPermitted().succeeded());
   CHECK(rowPresent(t, HandleKeep::service));
}

// ---- unprivileged: a service that gets its handle from the db service ----

TEST_CASE("run mode: a fresh db-service writeOnly open-for-write in rpc mode is refused "
          "(unprivileged)",
          "[handle-mode]")
{
   DefaultTestChain t;
   t.addService(HandleUser::service, "HandleUser.wasm", HandleUser::flags);
   t.addService(HandleUserDrive::service, "HandleUserDrive.wasm");
   auto drive = t.from(HandleUserDrive::service).to<HandleUserDrive>();
   CHECK(drive.controlFresh().failed(async));
}

TEST_CASE("#2416 run mode: a kept db-service writeOnly handle write in rpc mode is refused "
          "(unprivileged, global)",
          "[handle-mode]")
{
   DefaultTestChain t;
   t.addService(HandleUser::service, "HandleUser.wasm", HandleUser::flags);
   t.addService(HandleUserDrive::service, "HandleUserDrive.wasm");
   auto drive = t.from(HandleUserDrive::service).to<HandleUserDrive>();
   CHECK(drive.variantGlobal().failed(async));
   CHECK_FALSE(rowPresent(t, HandleUser::service));
}

TEST_CASE("#2416 run mode: a kept db-service writeOnly handle write in rpc mode is refused "
          "(unprivileged, handle number carried across)",
          "[handle-mode]")
{
   DefaultTestChain t;
   t.addService(HandleUser::service, "HandleUser.wasm", HandleUser::flags);
   t.addService(HandleUserDrive::service, "HandleUserDrive.wasm");
   auto drive = t.from(HandleUserDrive::service).to<HandleUserDrive>();
   CHECK(drive.variantPass().failed(async));
   CHECK_FALSE(rowPresent(t, HandleUser::service));
}

TEST_CASE("run mode: a kept db-service writeOnly handle still writes in the mode that permits "
          "it (unprivileged)",
          "[handle-mode]")
{
   DefaultTestChain t;
   t.addService(HandleUser::service, "HandleUser.wasm", HandleUser::flags);
   t.addService(HandleUserDrive::service, "HandleUserDrive.wasm");
   auto drive = t.from(HandleUserDrive::service).to<HandleUserDrive>();
   CHECK(drive.variantPermitted().succeeded());
   CHECK(rowPresent(t, HandleUser::service));
}

// ---- who may be called in a run mode ----

TEST_CASE("run mode: a call in a run mode to a service whose code row does not allow it is "
          "refused (unprivileged caller)",
          "[handle-mode]")
{
   DefaultTestChain t;
   // No flag: an ordinary service, installed the ordinary way
   t.addService(HandleUser::service, "HandleUser.wasm");
   t.addService(HandleUserDrive::service, "HandleUserDrive.wasm");
   REQUIRE(flagsOf(t, HandleUser::service) == 0);
   auto drive = t.from(HandleUserDrive::service).to<HandleUserDrive>();
   // rpc mode first
   CHECK(drive.controlFresh().failed(noSubjective));
   // callback mode first
   CHECK(drive.variantGlobal().failed(noCallback));
   CHECK(drive.variantPermitted().failed(noCallback));
   CHECK_FALSE(rowPresent(t, HandleUser::service));
}

TEST_CASE("run mode: a call in a run mode to a service whose code row does not allow it is "
          "refused (privileged caller)",
          "[handle-mode]")
{
   DefaultTestChain t;
   // Privileged, and that is all: privilege is not leave to be called in
   // a run mode, for the caller or for the service called
   t.addService(HandleKeep::service, "HandleKeep.wasm", CodeRow::isPrivileged);
   t.addService(HandleDrive::service, "HandleDrive.wasm", HandleDrive::flags);
   auto drive = t.from(HandleDrive::service).to<HandleDrive>();
   CHECK(drive.controlFresh().failed(noSubjective));
   CHECK(drive.variantGlobal().failed(noCallback));
   CHECK_FALSE(rowPresent(t, HandleKeep::service));
}

TEST_CASE("run mode: each mode has its own flag", "[handle-mode]")
{
   DefaultTestChain t;
   t.addService(HandleDrive::service, "HandleDrive.wasm", HandleDrive::flags);
   auto drive   = t.from(HandleDrive::service).to<HandleDrive>();
   auto setCode = t.from(SetCode::service).to<SetCode>();

   // Callback mode alone: the open in callback mode is made, the call in
   // rpc mode that follows is refused
   t.addService(HandleKeep::service, "HandleKeep.wasm",
                CodeRow::isPrivileged | CodeRow::allowCallbackMode);
   CHECK(drive.controlFresh().failed(noSubjective));
   CHECK(drive.variantGlobal().failed(noSubjective));

   // Subjective mode alone
   REQUIRE(setCode
               .setFlags(HandleKeep::service,
                         CodeRow::isPrivileged | CodeRow::allowSubjectiveMode)
               .succeeded());
   t.startBlock();
   CHECK(drive.controlFresh().failed(async));
   CHECK(drive.variantGlobal().failed(noCallback));
   CHECK_FALSE(rowPresent(t, HandleKeep::service));
}

TEST_CASE("run mode: the flags are set by the setcode service acting for itself and by nobody "
          "else",
          "[handle-mode]")
{
   DefaultTestChain t;
   auto             alice = t.addAccount("alice"_a);
   t.addService(HandleUser::service, "HandleUser.wasm");
   t.addService(HandleUserDrive::service, "HandleUserDrive.wasm");
   auto drive = t.from(HandleUserDrive::service).to<HandleUserDrive>();

   // Setting code sets no flag
   CHECK(flagsOf(t, HandleUser::service) == 0);
   // Not the service for itself, not another account
   for (auto sender : {HandleUser::service, alice})
   {
      for (auto flags : {CodeRow::allowSubjectiveMode, CodeRow::allowCallbackMode, HandleUser::flags})
      {
         CHECK(t.from(sender)
                   .to<SetCode>()
                   .setFlags(HandleUser::service, flags)
                   .failed("incorrect sender"));
      }
   }
   // Setting the code again does not either
   CHECK(t.from(HandleUser::service)
             .to<SetCode>()
             .setCode(HandleUser::service, 0, 0, readWholeFile("HandleUser.wasm"))
             .succeeded());
   CHECK(flagsOf(t, HandleUser::service) == 0);
   CHECK(drive.controlFresh().failed(noSubjective));
   CHECK(drive.variantGlobal().failed(noCallback));

   // The setcode service acting for itself: the way isPrivileged is set
   REQUIRE(t.from(SetCode::service)
               .to<SetCode>()
               .setFlags(HandleUser::service, HandleUser::flags)
               .succeeded());
   CHECK(flagsOf(t, HandleUser::service) == HandleUser::flags);
   t.startBlock();
   CHECK(drive.controlFresh().failed(async));
   CHECK(drive.variantPermitted().succeeded());
   CHECK(rowPresent(t, HandleUser::service));
}
