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
// Who may be called in a run mode. The call that CHANGES the run mode (a
// call with CallFlags::runModeRpc, "subjective mode", or runModeCallback) is
// refused unless the code row of the service that call names allows that
// mode (CodeRow::allowSubjectiveMode, allowCallbackMode), whoever the caller
// is. Nothing else is checked: a plain call made from inside such a call
// stays in its run mode, and the service it reaches runs in that mode
// whatever its flags. The flags are set the way every flag is: by the
// setcode service acting for itself, and a change counts from the next call.
//
// Every case has the tag [handle-mode]: the Rust node's tester runs them too
// (rust-node-handle-mode).

#include <services/system/SetCode.hpp>
#include <services/test/HandleDrive.hpp>
#include <services/test/HandleKeep.hpp>
#include <services/test/HandleUser.hpp>
#include <services/test/HandleUserDrive.hpp>
#include <services/user/EventIndex.hpp>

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

   constexpr std::uint8_t rpc      = 1;
   constexpr std::uint8_t callback = 2;
   constexpr auto         keep2    = AccountNumber{"hdl-keep2"};
   constexpr auto         allModes = HandleKeep::flags;
   constexpr auto         onlySubjective = CodeRow::isPrivileged | CodeRow::allowSubjectiveMode;
   constexpr auto         onlyCallback   = CodeRow::isPrivileged | CodeRow::allowCallbackMode;

   // A call for HandleDrive::sequence
   ModeCall in(std::uint8_t mode, const Action& action)
   {
      return ModeCall{action.service, action.method, action.rawData, mode};
   }
   transactor<HandleKeep> keepAt(AccountNumber service)
   {
      return transactor<HandleKeep>{HandleDrive::service, service};
   }
   // HandleKeep's code under two names, and the driver
   struct TwoKeepers
   {
      DefaultTestChain t;
      TwoKeepers(std::uint64_t flags1, std::uint64_t flags2)
      {
         t.addService(HandleKeep::service, "HandleKeep.wasm", flags1);
         t.addService(keep2, "HandleKeep.wasm", flags2);
         t.addService(HandleDrive::service, "HandleDrive.wasm", HandleDrive::flags);
      }
      auto run(std::vector<ModeCall> calls)
      {
         // A block of its own: a test may send the same calls twice
         t.startBlock();
         return t.from(HandleDrive::service).to<HandleDrive>().sequence(std::move(calls));
      }
   };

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
   const auto stated = notCompressed(readWholeFile("HandleUser.wasm"));
   CHECK(t.from(HandleUser::service)
             .to<SetCode>()
             .setCode(HandleUser::service, 0, 0, stated.inflatedSize, stated.code)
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

// ---- every use of a handle, not only kvPut ----

TEST_CASE("run mode: kvRemove through a kept writeOnly handle in rpc mode is refused",
          "[handle-mode]")
{
   TwoKeepers c{allModes, allModes};
   auto       keep = keepAt(HandleKeep::service);
   // The row is there, written in callback mode
   REQUIRE(c.run({in(callback, keep.openForWrite()), in(callback, keep.putKeptCallback())})
               .succeeded());
   REQUIRE(rowPresent(c.t, HandleKeep::service));
   CHECK(c.run({in(callback, keep.openForWrite()), in(rpc, keep.removeKept())}).failed(async));
   CHECK(rowPresent(c.t, HandleKeep::service));
   // In the mode that permits the write it is removed
   CHECK(c.run({in(callback, keep.openForWrite()), in(rpc, keep.idle()),
                in(callback, keep.removeKept())})
             .succeeded());
   CHECK_FALSE(rowPresent(c.t, HandleKeep::service));
}

TEST_CASE("run mode: a kept handle derived with kvOpenAt is refused a write in rpc mode",
          "[handle-mode]")
{
   TwoKeepers c{allModes, allModes};
   auto       keep = keepAt(HandleKeep::service);
   CHECK(c.run({in(callback, keep.openDerived()), in(rpc, keep.putKept())}).failed(async));
   CHECK_FALSE(rowPresent(c.t, HandleKeep::service));
   CHECK(c.run({in(callback, keep.openDerived()), in(callback, keep.putKeptCallback())})
             .succeeded());
   CHECK(rowPresent(c.t, HandleKeep::service));
}

TEST_CASE("run mode: a handle exported inside a run-mode call is held to the mode in which the "
          "importer uses it",
          "[handle-mode]")
{
   TwoKeepers c{allModes, allModes};
   auto       keep  = keepAt(HandleKeep::service);
   auto       other = keepAt(keep2);
   // Subjective mode: a read handle is exported and the importer reads
   CHECK(c.run({in(rpc, keep.exportTo(keep2, false, true))}).succeeded());
   // Callback mode: a write handle is exported, kept by the importer, and
   // refused a write when the importer is next called in rpc mode
   CHECK(c.run({in(callback, keep.exportTo(keep2, true, false)), in(rpc, other.putKept())})
             .failed(async));
   CHECK_FALSE(rowPresent(c.t, keep2));
   // Callback mode: the importer writes through it at once
   CHECK(c.run({in(callback, keep.exportTo(keep2, true, true))}).succeeded());
   CHECK(rowPresent(c.t, keep2));
}

// ---- what the flags gate, precisely ----

TEST_CASE("run mode: the flag gates the call that changes the run mode; a plain call inside "
          "it is not checked",
          "[handle-mode]")
{
   // hdl-keep may be called in subjective mode only, hdl-keep2 in callback
   // mode only
   TwoKeepers c{onlySubjective, onlyCallback};
   auto       keep  = keepAt(HandleKeep::service);
   auto       other = keepAt(keep2);
   // The call that changes the mode names hdl-keep2: refused
   CHECK(c.run({in(rpc, other.idle())}).failed(noSubjective));
   CHECK(c.run({in(callback, keep.idle())}).failed(noCallback));
   // hdl-keep, called in subjective mode, calls hdl-keep2 plainly:
   // hdl-keep2 runs in subjective mode (it reads writeOnly, which only a
   // subjective context may) though its row allows callback mode alone
   CHECK(c.run({in(rpc, keep.exportTo(keep2, false, true))}).succeeded());
   // ... and the other way round: hdl-keep runs in callback mode (it
   // writes writeOnly) though its row allows subjective mode alone
   CHECK(c.run({in(callback, other.exportTo(HandleKeep::service, true, true))}).succeeded());
   CHECK(rowPresent(c.t, HandleKeep::service));
}

TEST_CASE("run mode: a flag given or taken away earlier in a transaction counts at once",
          "[handle-mode]")
{
   TwoKeepers c{CodeRow::isPrivileged, allModes};
   auto&      t       = c.t;
   auto       keep    = keepAt(HandleKeep::service);
   auto       setCode = transactor<SetCode>{SetCode::service, SetCode::service};
   auto       drive   = transactor<HandleDrive>{HandleDrive::service, HandleDrive::service};
   auto       calls   = [&](std::uint8_t mode)
   {
      return drive.sequence(std::vector<ModeCall>{in(mode, keep.idle())});
   };
   auto       push    = [&](std::vector<Action> actions)
   {
      t.startBlock();
      return t.pushTransaction(t.makeTransaction(std::move(actions)));
   };
   auto error = [](const TransactionTrace& trace) { return trace.error.value_or(""); };

   // Not allowed yet
   CHECK(error(push({calls(rpc)})).find(noSubjective) != std::string::npos);
   // Given, then called, in one transaction: both modes
   CHECK(error(push({setCode.setFlags(HandleKeep::service, allModes), calls(rpc),
                     calls(callback)})) == "");
   // Called, taken away, called again, in one transaction: the first call
   // was made, the second is refused
   CHECK(error(push({calls(rpc), setCode.setFlags(HandleKeep::service, onlyCallback),
                     calls(rpc)}))
             .find(noSubjective) != std::string::npos);
   // That transaction failed, so the flags are as they were
   CHECK(flagsOf(t, HandleKeep::service) == allModes);
   CHECK(error(push({calls(callback), setCode.setFlags(HandleKeep::service, onlySubjective),
                     calls(rpc), calls(callback)}))
             .find(noCallback) != std::string::npos);
   // Taken away for good; given back and called in the transaction that
   // gives it
   CHECK(error(push({setCode.setFlags(HandleKeep::service, CodeRow::isPrivileged)})) == "");
   CHECK(error(push({calls(callback)})).find(noCallback) != std::string::npos);
   CHECK(error(push({setCode.setFlags(HandleKeep::service, onlyCallback), calls(callback)})) ==
         "");
   CHECK(error(push({calls(rpc)})).find(noSubjective) != std::string::npos);
}

// ---- the one production service called in callback mode ----

TEST_CASE("run mode: events+2.update is for the events service alone", "[handle-mode]")
{
   using UserService::EventIndex;
   TwoKeepers c{allModes, allModes};
   auto&      t     = c.t;
   auto       alice = t.addAccount("alice"_a);
   auto       mark  = [](AccountNumber sender)
   {
      return transactor<EventIndex>{sender, EventIndex::service}.update(
          EventDb::historyEvent, "alice"_a, MethodNumber{"made"});
   };
   // A service calling it in callback mode, as events does: the row it
   // would write there is charged to nobody
   CHECK(c.run({in(callback, mark(HandleDrive::service))}).failed("wrong sender"));
   // An account calling it in a transaction
   t.startBlock();
   CHECK(t.from(alice)
             .to<EventIndex>()
             .update(EventDb::historyEvent, "alice"_a, MethodNumber{"made"})
             .failed("wrong sender"));
}
