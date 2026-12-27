// The host functions, held to the vectors both nodes answer:
// doc/consensus/host-api-vectors/conformance.json, written by the Rust
// node's test every_case_ends_as_recorded
// (rust/node/psinode-native/tests/native_functions.rs), which this file
// follows step for step.
//
// Every case is a script of host calls run by the conformance service
// (rust/node/conformance; its committed module is run as it is), and what
// the vectors record of it: the cause of its failure (0 for the service's
// own abort, otherwise the node's code, `causes` of
// doc/consensus/host-api.json; a failure whose place gave none is the
// node's, 12), the text of the error, and the action's return value.
//
// There is no chain around a case: a genesis block with a `transact` that
// does nothing and the conformance service, and each script is a root
// action in `transaction` mode on a producing block context, kept if it
// succeeded, and a block made of it. The scripts run in the order of the
// file on the one chain: what a script leaves is there for the next.
//
// The engine is the node's (PSIBASE_VM_ENGINE): the answers are the same
// on every one, but for the words of a trap. Those are the engine's own,
// and the vectors hold wasmtime's (one has the faulting address and the
// memory's size in it). A failure the node raises returns to no service
// and ends the transaction (doc/consensus/host-api.md, "Aborts"), so its
// words are no rule; its cause is. On psizam's own engines a case that is
// recorded as a trap and ends as one is held to the cause and the return
// value, and its words are not compared.
//
// A case of a rule this node program does not have yet is named in
// `lacking` below, with the rule. Such a case is not compared: it MUST end
// otherwise than recorded, and the test fails when it ends as recorded, so
// the name leaves the list in the commit that builds the rule.

#include <catch2/catch_all.hpp>

#include <psibase/BlockContext.hpp>
#include <psibase/Failure.hpp>
#include <psibase/Prover.hpp>
#include <psibase/Socket.hpp>
#include <psibase/TransactionContext.hpp>
#include <psibase/VmEngine.hpp>
#include <psibase/Watchdog.hpp>
#include <psibase/block.hpp>
#include <psibase/nativeTables.hpp>
#include <psibase/serviceEntry.hpp>
#include <psio/json.hpp>
#include <psio/pssz.hpp>
#include <psizam/utils.hpp>

#include <algorithm>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <fstream>
#include <iterator>
#include <memory>
#include <optional>
#include <string>
#include <string_view>
#include <vector>

#include "TempDirectory.hpp"

using namespace psibase;

namespace
{
   struct Script
   {
      std::string name;
      bool        privileged = false;
      std::string data;
      PSIO_REFLECT(Script, name, privileged, data)
   };

   struct Case
   {
      std::string                  name;
      bool                         privileged = false;
      std::string                  data;
      std::optional<std::uint32_t> cause;
      std::optional<std::string>   error;
      std::string                  retval;
      PSIO_REFLECT(Case, name, privileged, data, cause, error, retval)
   };

   struct Recorded
   {
      std::string       what;
      std::vector<Case> cases;
      PSIO_REFLECT(Recorded, what, cases)
   };

   std::string fileText(const char* path)
   {
      std::ifstream in(path, std::ios::binary);
      REQUIRE(in.good());
      return {std::istreambuf_iterator<char>(in), std::istreambuf_iterator<char>()};
   }

   std::vector<char> unhex(std::string_view text)
   {
      auto digit = [](char c) -> int
      { return c <= '9' ? c - '0' : (c | 0x20) - 'a' + 10; };
      std::vector<char> result;
      for (std::size_t i = 0; i + 1 < text.size(); i += 2)
         result.push_back(static_cast<char>(digit(text[i]) << 4 | digit(text[i + 1])));
      return result;
   }

   std::string hex(std::span<const char> bytes)
   {
      static constexpr char digits[] = "0123456789ABCDEF";
      std::string           result;
      for (unsigned char byte : bytes)
      {
         result += digits[byte >> 4];
         result += digits[byte & 15];
      }
      return result;
   }

   // A `transact` that accepts every call and does nothing:
   //   (module (memory 1) (func (export "called") (param i64 i64 i64 i32 i32)))
   // (it has to exist: it is the service a chain starts with)
   const std::vector<char> transactWasm = {
       0,    'a',  's',  'm',  1,    0,    0,    0,    // the header
       1,    9,    1,    0x60, 5,    0x7e, 0x7e, 0x7e, 0x7f, 0x7f, 0,  // one type
       3,    2,    1,    0,                                            // one function
       5,    3,    1,    0,    1,                                      // a memory of one page
       7,    10,   1,    6,    'c',  'a',  'l',  'l',  'e',  'd',  0,  0,  // the export
       10,   4,    1,    2,    0,    0x0b};                               // its body

   constexpr AccountNumber conf{"conformcap"};

   struct NullProver : Prover
   {
      std::vector<char> prove(std::span<const char>, const Claim&) const override { return {}; }
      bool              remove(const Claim&) override { return false; }
      void              get(std::vector<Claim>&) const override {}
      void              get(std::vector<ClaimKey>&) const override {}
   };

   struct Chain
   {
      TempDirectory  directory;
      SharedDatabase database{directory.path / "db",
                              {64ull << 20, 64ull << 20, 64ull << 20, 64ull << 20}};
      WasmCache      cache{16};
      SystemContext  system{database,
                            cache,
                            {},
                            std::make_shared<WatchdogManager>(),
                            std::make_shared<Sockets>(database)};
      WriterPtr      writer = database.createWriter();
      // The cause of the last run's failure; none if it succeeded
      std::optional<std::uint32_t> lastCause;

      // A block on the head, `f` in it, and the block made the head
      template <typename F>
      void inBlock(F&& f)
      {
         BlockContext block{system, database.getHead(), writer, true};
         block.start();
         f(block);
         auto [revision, id] = block.writeRevision(NullProver{}, Claim{});
         database.setHead(*writer, revision);
      }

      explicit Chain(const std::vector<char>& conformance)
      {
         GenesisActionData genesis;
         genesis.services.push_back(
             genesisServiceOfModule(transactionServiceNum, CodeRow::isPrivileged, 1, transactWasm));
         // It calls itself in both run modes (gofractally/psibase#2416)
         genesis.services.push_back(genesisServiceOfModule(
             conf, CodeRow::allowSubjectiveMode | CodeRow::allowCallbackMode, 1, conformance));
         Transaction transaction;
         transaction.actions.push_back(Action{.rawData = psio::to_pssz(genesis)});
         SignedTransaction signedTransaction;
         signedTransaction.transaction = psio::shared_pssz<Transaction>{transaction};
         inBlock(
             [&](BlockContext& block)
             {
                TransactionTrace trace;
                block.pushTransaction(std::move(signedTransaction), trace, std::nullopt, false,
                                      true);
                INFO("genesis: " << trace.error.value_or(""));
                REQUIRE(!trace.error);
             });
      }

      // Gives or takes the conformance service's privilege, as `setcode`
      // does on a chain: by rewriting its code row. (isVerify as well, so
      // that the service can run in verify mode. It calls itself in both
      // run modes, which its row allows with and without the privilege.)
      void setPrivileged(bool privileged)
      {
         inBlock(
             [&](BlockContext& block)
             {
                auto row = block.db.kvGet<CodeRow>(CodeRow::db, codeKey(conf));
                REQUIRE(row.has_value());
                const auto runModes = CodeRow::allowSubjectiveMode | CodeRow::allowCallbackMode;
                row->flags = privileged ? CodeRow::isPrivileged | CodeRow::isVerify | runModes
                                        : runModes;
                block.db.kvPut(CodeRow::db, row->key(), *row);
             });
      }

      // Runs one script as a node runs a posted speculative run
      // (BlockContext::callRun), keeps what it wrote if it succeeded, and
      // makes a block of it.
      TransactionTrace run(std::vector<char> data)
      {
         TransactionTrace trace;
         inBlock(
             [&](BlockContext& block)
             {
                SignedTransaction transaction;
                auto&             action = trace.actionTraces.emplace_back();
                try
                {
                   // (the context is gone before the failure is written
                   // into its trace: failTrace reads what it left there)
                   TransactionContext context{block, transaction, trace, DbMode::transaction()};
                   auto               session = block.db.startWrite(writer);
                   context.execNonTrxAction(0,
                                            Action{.sender  = conf,
                                                   .service = conf,
                                                   .method  = MethodNumber{"run"},
                                                   .rawData = std::move(data)},
                                            action);
                   session.commit();
                   lastCause.reset();
                }
                catch (const std::exception& e)
                {
                   failTrace(trace, e.what());
                   lastCause = trace.cause;
                }
             });
         return trace;
      }
   };

   const bool registered = []
   {
      ExecutionContext::registerHostFunctions();
      return true;
   }();

   // The cases of a rule this node program does not have yet
   // (doc/consensus/cpp-follows.md), by name. Each must end otherwise
   // than recorded (see the top of the file).
   constexpr std::string_view lacking[] = {
       // The row of an account's code entries (`setcode`, the deployment
       // root): this node refuses the key as one it does not know, where
       // the vectors have the row read and its form refused. The same
       // cause, other words.
       "native: code entries row format",
   };
}  // namespace

TEST_CASE("Every script of the host API conformance service ends as the vectors record",
          "[host-api][conformance]")
{
   REQUIRE(registered);
   auto scriptsText = fileText(PSIBASE_CONFORMANCE_SCRIPTS);
   auto vectorsText = fileText(PSIBASE_CONFORMANCE_VECTORS);
   const auto scripts  = psio::from_json<std::vector<Script>>(scriptsText);
   const auto recorded = psio::from_json<Recorded>(vectorsText);
   REQUIRE(scripts.size() >= 100);
   REQUIRE(recorded.cases.size() == scripts.size());

   const auto module = psizam::read_wasm(PSIBASE_CONFORMANCE_WASM);
   Chain      chain{{reinterpret_cast<const char*>(module.data()),
                     reinterpret_cast<const char*>(module.data()) + module.size()}};

   // PSIBASE_CONFORMANCE_REPORT: a file that gets a line for every case
   // that does not end as recorded (name, then recorded and found), for
   // comparing an engine or a node with the vectors
   std::ofstream report;
   if (const char* path = std::getenv("PSIBASE_CONFORMANCE_REPORT"); path && *path)
      report.open(path);

   // (see the top of the file)
   const bool          engineWords = psibase::vm::selected().name != "wasmtime";
   const std::uint32_t trap        = static_cast<std::uint32_t>(psibase::Cause::trap);
   std::size_t         ownWords    = 0;

   bool        privileged = false;
   std::size_t differing  = 0;
   std::size_t failures   = 0;
   std::size_t lacked     = 0;
   for (std::size_t i = 0; i < scripts.size(); ++i)
   {
      const auto& script = scripts[i];
      const auto& want   = recorded.cases[i];
      REQUIRE(want.name == script.name);
      REQUIRE(want.data == script.data);
      REQUIRE(want.privileged == script.privileged);
      if (script.privileged != privileged)
      {
         privileged = script.privileged;
         chain.setPrivileged(privileged);
      }
      const auto trace = chain.run(unhex(script.data));
      REQUIRE(trace.actionTraces.size() == 1);
      // (the return value of an action that failed is what it had set
      // before it failed)
      const auto retval = hex(trace.actionTraces[0].rawRetval);
      failures += trace.error.has_value();
      INFO("case " << i << ": " << script.name);
      const bool trapInOwnWords = engineWords && want.cause == trap && chain.lastCause == trap &&
                                  trace.error.has_value() && want.error.has_value() &&
                                  trace.error != want.error;
      ownWords += trapInOwnWords;
      const bool same = chain.lastCause == want.cause &&
                        (trapInOwnWords || trace.error == want.error) && retval == want.retval;
      const bool lacks =
          std::find(std::begin(lacking), std::end(lacking), std::string_view{script.name}) !=
          std::end(lacking);
      if (!same)
      {
         differing += !lacks;
         if (report.is_open())
         {
            auto number = [](const std::optional<std::uint32_t>& cause)
            { return cause ? std::to_string(*cause) : std::string("-"); };
            report << i << "\t" << script.name << "\n"
                   << "   recorded: cause " << number(want.cause) << " error ["
                   << want.error.value_or("-") << "] retval " << want.retval << "\n"
                   << "   found:    cause " << number(chain.lastCause) << " error ["
                   << trace.error.value_or("-") << "] retval " << retval << "\n";
         }
      }
      if (lacks)
      {
         // Not compared. Where it ends as recorded the rule is built, and
         // the name is to leave `lacking`.
         ++lacked;
         CHECK_FALSE(same);
         continue;
      }
      CHECK(chain.lastCause == want.cause);
      if (!trapInOwnWords)
         CHECK(trace.error == want.error);
      CHECK(retval == want.retval);
   }
   INFO(scripts.size() << " cases, " << failures << " of them end with an error, " << differing
                       << " not as recorded; " << ownWords
                       << " traps in the engine's own words");
   CHECK(differing == 0);
   // (a name in `lacking` that is no case's would hold nothing)
   CHECK(lacked == std::size(lacking));
   // (wasmtime's words are the vectors')
   if (!engineWords)
      CHECK(ownWords == 0);
   // What the run compared, for whoever reads the log
   std::printf("conformance on %s: %zu cases, %zu traps held to their cause alone, %zu of a rule "
               "this node does not have yet\n",
               std::string(psibase::vm::selected().name).c_str(), scripts.size(), ownWords,
               lacked);
}
