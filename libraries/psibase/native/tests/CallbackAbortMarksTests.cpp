// A NODE THAT APPLIES A BLOCK DROPS THE FAILURE OF A CALL IN THE CALLBACK
// MODE, AND THE FAILURE LEAVES NO MARK OF AN ABORT ON THE TRANSACTION
// (gofractally/psibase#3326; doc/consensus/host-api.md, section 4).
//
// What a service does in the callback mode (`call` with the value 2 of its
// flags) is a node's own business: a node may run code of its own in place
// of the chain's there, and what the call answers a transaction is what the
// block recorded. So the node that produced the block ran the call, it
// returned, and the transaction is in the block; a node that applies the
// block runs the call for itself, and where it fails there the failure is
// dropped and the transaction goes on with the recorded answer, as if the
// run had not been: it is not aborting, a later abort is named by itself,
// and a later failure of the node's is the node's.
//
// These are the cases of the Rust node's tests
// (rust/node/psinode-native/tests/native_functions.rs, mod callback_mode
// and the four tests after it), on the node program written in C++.
//
// The chain's services (psizam-callback-*.wat beside this file, assembled
// into the modules of the same names). `transact` reads the transaction it
// is handed. For one that holds the marker CALL it calls `cb` in the
// callback mode and keeps what it was answered: two host calls after the
// call. For one that holds GOTO and an account it calls that account with
// no flag, and where it is told of an abort there it aborts in its turn
// with the bytes it was given. `cb` returns "ok". `aborts` aborts with "no"
// and `denies` with "theirs", whoever calls them. `goeson` and `traps` call
// `cb` in the callback mode themselves, and then: `goeson` calls `denies`,
// is told of its abort, and goes on; `traps` traps.
//
// THE FOUR MARKS (TransactionContext.hpp), and where each is set and
// cleared in libraries/psibase/native/src/NativeFunctions.cpp (the lines
// are of the commit that wrote this):
//   serviceAbort  set at :1382 (abortMessage); CLEARED at :1667
//                 (callService, before each call it runs) and at :1681
//                 (callService, where the caller is told of the abort)
//   abortError    set at :1383 (abortMessage); never cleared
//   aborting      set at :1682 (callService, where the caller is told of
//                 the abort); never cleared
//   firstAbort    set at :1384-1385 (abortMessage, if there is none yet);
//                 never cleared
// So wherever a transaction can make a call, the four have their first
// values: its caller is not aborting, serviceAbort was cleared for the
// call, and the other two are set only by an abort that ends the
// transaction or sets `aborting`. These cases therefore cannot tell marks
// that are put back from marks that are cleared. The case "A dropped
// callback run puts back what the transaction knew of aborts" of
// PsizamTests.cpp sets the four by hand, and can.
//
// PSIBASE_CALLBACK_FIXTURES is the folder the modules are in.

#include <catch2/catch_all.hpp>

#include <psibase/BlockContext.hpp>
#include <psibase/ExecutionContext.hpp>
#include <psibase/Failure.hpp>
#include <psibase/Prover.hpp>
#include <psibase/Socket.hpp>
#include <psibase/TransactionContext.hpp>
#include <psibase/Watchdog.hpp>
#include <psibase/block.hpp>
#include <psibase/crypto.hpp>
#include <psibase/nativeTables.hpp>
#include <psibase/serviceEntry.hpp>
#include <psibase/trace.hpp>
#include <psio/key.hpp>
#include <psio/pssz.hpp>

#include <cstddef>
#include <cstdint>
#include <exception>
#include <fstream>
#include <initializer_list>
#include <iterator>
#include <memory>
#include <optional>
#include <span>
#include <string>
#include <utility>
#include <variant>
#include <vector>

#include "TempDirectory.hpp"

using namespace psibase;

namespace
{
   const bool registered = []
   {
      ExecutionContext::registerHostFunctions();
      return true;
   }();

   // The module psizam-callback-<name>.wasm
   std::vector<char> wasmOf(const std::string& name)
   {
      const std::string path =
          std::string(PSIBASE_CALLBACK_FIXTURES) + "/psizam-callback-" + name + ".wasm";
      INFO(path);
      std::ifstream in(path, std::ios::binary);
      REQUIRE(in.good());
      return {std::istreambuf_iterator<char>(in), std::istreambuf_iterator<char>()};
   }

   // The modules name the chain's accounts by number
   void requireTheAccountsOfTheModules()
   {
      REQUIRE(transactionServiceNum.value == 2293161197941293056ull);
      REQUIRE(AccountNumber{"cb"}.value == 5694238778856570880ull);
      REQUIRE(AccountNumber{"aborts"}.value == 862568383818760192ull);
      REQUIRE(AccountNumber{"denies"}.value == 3791964159634046976ull);
   }

   constexpr AccountNumber conf{"conformcap"};

   // A transaction of the chain after its first block, with these bytes
   // for `transact` to read: callData, or goTo an account.
   Transaction transactionOf(const std::vector<char>& data)
   {
      Transaction result;
      result.tapos.refBlockSuffix = 1;
      result.actions.push_back(Action{.sender = conf, .service = conf, .rawData = data});
      return result;
   }

   std::vector<char> callData()
   {
      return {'C', 'A', 'L', 'L'};
   }

   std::vector<char> goTo(AccountNumber account)
   {
      std::vector<char> data{'G', 'O', 'T', 'O'};
      for (int i = 0; i < 8; ++i)
         data.push_back(static_cast<char>(account.value >> (8 * i)));
      return data;
   }

   // The chain's first transaction: its services
   Transaction genesisTransaction()
   {
      GenesisActionData data;
      auto              service =
          [&](AccountNumber account, std::uint64_t flags, const std::string& name)
      {
         data.services.push_back(
             {.service = account, .flags = flags, .vmVersion = 1, .code = wasmOf(name)});
      };
      service(transactionServiceNum, CodeRow::isPrivileged, "transact");
      service(AccountNumber{"cb"}, CodeRow::allowCallbackMode, "says-ok");
      service(AccountNumber{"aborts"}, 0, "aborts-no");
      service(AccountNumber{"denies"}, 0, "aborts-theirs");
      service(AccountNumber{"goeson"}, 0, "goeson");
      service(AccountNumber{"traps"}, 0, "traps");
      Transaction result;
      result.actions.push_back(Action{.rawData = psio::to_pssz(data)});
      return result;
   }

   struct NullProver : Prover
   {
      std::vector<char> prove(std::span<const char>, const Claim&) const override { return {}; }
      bool              remove(const Claim&) override { return false; }
      void              get(std::vector<Claim>&) const override {}
      void              get(std::vector<ClaimKey>&) const override {}
   };

   // What a node refuses a transaction or a block with
   struct Refusal
   {
      std::string text;
      // Who failed the transaction, as its trace has it
      // (TransactionTrace::cause): 0 a service's abort, otherwise the
      // node's code (Cause); -1 if the trace has none
      int cause = -1;
   };

   int causeOf(const TransactionTrace& trace)
   {
      return trace.cause ? static_cast<int>(*trace.cause) : -1;
   }

   struct Produced
   {
      // Set: the transaction was refused, and there is no block
      std::optional<Refusal> refusal;
      Block                  block;
      Checksum256            id = {};
   };

   struct Applied
   {
      // Set: the block was refused
      std::optional<Refusal> refusal;
      Checksum256            id = {};
   };

   // A node: a store, and the state of the last block it produced or
   // applied (the node of IndexBlockChain.hpp, without index work). No
   // block is signed.
   struct Node
   {
      TempDirectory    directory;
      SharedDatabase   database{directory.path / "db",
                                {64ull << 20, 64ull << 20, 64ull << 20, 64ull << 20}};
      WasmCache        cache{16};
      SystemContext    system{database,
                              cache,
                              {},
                              std::make_shared<WatchdogManager>(),
                              std::make_shared<Sockets>(database)};
      WriterPtr        writer   = database.createWriter();
      ConstRevisionPtr revision = database.getHead();
      // The traces of the transactions of the last block this node
      // applied, or began to apply
      std::vector<TransactionTrace> traces;

      // Produces a block of this transaction. If the transaction is
      // refused no block is made, and the node is as it was.
      Produced produce(const Transaction& transaction)
      {
         Produced     result;
         BlockContext block{system, revision, writer, true};
         // (as the Rust tests make them: without the start-of-block call a
         // node makes before a block's transactions)
         block.start();
         SignedTransaction signedTransaction;
         signedTransaction.transaction = psio::shared_pssz<Transaction>{transaction};
         TransactionTrace trace;
         try
         {
            block.pushTransaction(std::move(signedTransaction), trace, std::nullopt, true, true);
         }
         catch (const std::exception& e)
         {
            result.refusal = Refusal{e.what(), causeOf(trace)};
            return result;
         }
         auto [after, id] = block.writeRevision(NullProver{}, Claim{});
         revision         = after;
         result.block     = block.current;
         result.id        = id;
         return result;
      }

      // Applies a block another node produced: its id here, or what
      // refuses it; the node is then as it was. The transactions run as
      // BlockContext::execAllInBlock runs them (its loop, line for line),
      // with the trace of each kept here: a node's own trace is the one
      // place that shows what its run of a call in the callback mode did.
      Applied apply(Block block)
      {
         Applied result;
         traces.clear();
         try
         {
            BlockContext context{system, revision, writer, false};
            context.start(std::move(block));
            for (std::size_t i = 0; i < context.current.transactions.size(); ++i)
            {
               auto trx = context.current.signedTransaction(i);
               context.exec(trx, traces.emplace_back(), std::nullopt, false, true);
            }
            auto [after, id] = context.writeRevision(NullProver{}, Claim{});
            revision         = after;
            result.id        = id;
         }
         catch (const std::exception& e)
         {
            result.refusal = Refusal{e.what(), traces.empty() ? -1 : causeOf(traces.back())};
         }
         return result;
      }

      // What this node refuses a block with that no node could have
      // produced: `like`, a block this node could apply, with
      // `transaction` for its transactions and these answers recorded for
      // it. Nothing of the block is kept.
      std::optional<Refusal> refuses(const Block&                          like,
                                     const Transaction&                    transaction,
                                     const std::vector<std::vector<char>>& recorded)
      {
         Block block = like;
         block.transactions.clear();
         block.transactions.push_back(psio::shared_pssz<Transaction>{transaction});
         block.subjectiveData.clear();
         block.subjectiveData.push_back(recorded);
         if (block.proofs)
            block.proofs = std::vector<std::vector<std::vector<char>>>(1);
         return apply(std::move(block)).refusal;
      }

      // This node runs `code` in place of the chain's code of `account`
      // wherever a node may run its own (a call in the callback mode): a
      // node-local service that stands for a chain's, as the node's own
      // packages are stored.
      void runsItsOwn(AccountNumber account, const std::vector<char>& code)
      {
         CodeRow row{
             .codeNum  = account,
             .flags    = CodeRow::isReplacement,
             .codeHash = sha256(code.data(), code.size()),
         };
         database.kvPutSubjective(*writer, DbId::nativeSubjective, psio::to_key(row.key()),
                                  psio::to_pssz(row));
         CodeByHashRow byHash{
             .codeHash = row.codeHash,
             .code     = {code.begin(), code.end()},
         };
         database.kvPutSubjective(*writer, DbId::nativeSubjective, psio::to_key(byHash.key()),
                                  psio::to_pssz(byHash));
      }

      // The row the chain's `transact` keeps, as this node's head has it
      std::optional<std::vector<char>> answer()
      {
         const std::vector<char>          key{'a', 'n', 's', 'w', 'e', 'r'};
         Database                         db{database, revision};
         auto                             session = db.startRead();
         std::optional<std::vector<char>> result;
         if (auto found = db.kvGetRaw(DbId::service, key))
            result.emplace(found->begin(), found->end());
         return result;
      }

      // The error the trace of the last block's first transaction has at
      // the first call its first action made: for a transaction with CALL,
      // at the call in the callback mode. None: the call has no error.
      std::optional<std::string> errorAtTheCall() const
      {
         REQUIRE(!traces.empty());
         REQUIRE(!traces[0].actionTraces.empty());
         for (const auto& inner : traces[0].actionTraces[0].innerTraces)
            if (const auto* made = std::get_if<ActionTrace>(&inner.inner))
               return made->error;
         FAIL("the action made no call");
         return std::nullopt;
      }
   };

   // The chain: its first block, and the node that produced it.
   struct Chain
   {
      Node        producer;
      Block       first;
      Checksum256 firstId = {};

      Chain()
      {
         auto made = producer.produce(genesisTransaction());
         INFO("genesis: " << (made.refusal ? made.refusal->text : std::string{}));
         REQUIRE(!made.refusal);
         first   = made.block;
         firstId = made.id;
      }
   };

   // `node` becomes one more node of the chain: it applies the first
   // block. `own`: what it runs in place of the chain's `cb` (null: the
   // chain's code).
   void follow(Node& node, const Chain& chain, const std::vector<char>* own)
   {
      auto applied = node.apply(chain.first);
      INFO("the first block: " << (applied.refusal ? applied.refusal->text : std::string{}));
      REQUIRE(!applied.refusal);
      REQUIRE(applied.id == chain.firstId);
      if (own)
         node.runsItsOwn(AccountNumber{"cb"}, *own);
   }

   // What `transact` keeps of a call that was answered "ok": the size 2,
   // and the bytes in a destination of 8.
   std::vector<char> toldOk()
   {
      std::vector<char> result(16, 0);
      result[0] = 2;
      result[8] = 'o';
      result[9] = 'k';
      return result;
   }

   // A node of a case: its name, and what it runs in place of the chain's
   // `cb` (null: the chain's code)
   struct Own
   {
      const char*              name;
      const std::vector<char>* code;
   };

   const char* const wentOn = "a service went on after it was told of an abort";
}  // namespace

// The call fails on the applying node in two ways. The service called
// aborts: dropped, and the node agrees with the block. The service called is
// told of the abort of a service IT called, and aborts in its turn: that has
// to be dropped the same way. (As the node was, the second left the
// transaction aborting on that node, which then refused a block the
// producer had made.)
TEST_CASE("A node that applies a block drops a callback's failure that began in its callee",
          "[callback][abort-marks]")
{
   REQUIRE(registered);
   requireTheAccountsOfTheModules();
   // What a node runs in place of the chain's `cb`. One aborts with
   // "mine". The other calls the chain's `aborts`, is told of its abort,
   // and aborts in its turn with the bytes it was given.
   const auto abortsItself  = wasmOf("aborts-mine");
   const auto toldAndAborts = wasmOf("told-aborts");
   // A transaction for which `transact` makes the call
   const auto calling = transactionOf(callData());

   Chain chain;

   // THE NODE THAT PRODUCES runs the chain's `cb`: the call returns "ok",
   // the transaction is in the block, and the block records the answer.
   const auto made = chain.producer.produce(calling);
   {
      INFO("produced: " << (made.refusal ? made.refusal->text : std::string{}));
      REQUIRE(!made.refusal);
   }
   const Block&            block = made.block;
   const std::vector<char> ok{'o', 'k'};
   REQUIRE(block.transactions.size() == 1);
   REQUIRE(block.subjectiveData.size() == 1);
   REQUIRE(block.subjectiveData[0].size() == 1);
   CHECK(block.subjectiveData[0][0] == ok);
   CHECK(chain.producer.answer() == toldOk());
   // A node that applies it and runs the chain's `cb` too agrees
   {
      Node plain;
      follow(plain, chain, nullptr);
      const auto applied = plain.apply(block);
      INFO("plain: " << (applied.refusal ? applied.refusal->text : std::string{}));
      REQUIRE(!applied.refusal);
      CHECK(applied.id == made.id);
      CHECK(plain.answer() == toldOk());
   }

   // WHERE A NODE THAT RUNS SUCH CODE OF ITS OWN PRODUCES, the failure is
   // not dropped: the caller of the call is told of the abort as of any
   // callee's, so the transaction fails on that node and is in no block
   // of its making. With either code.
   for (const auto& own : {Own{"produces-1", &abortsItself}, Own{"produces-2", &toldAndAborts}})
   {
      INFO(own.name);
      Node node;
      follow(node, chain, own.code);
      const auto refused = node.produce(calling).refusal;
      REQUIRE(refused.has_value());
      INFO(refused->text);
      CHECK(refused->text.starts_with(wentOn));
   }

   // A NODE WHOSE OWN `cb` ABORTS. The failure is dropped: the
   // transaction is answered what the block recorded, and the node
   // agrees with the block. THAT THE NODE RAN ITS OWN CODE FOR THE CALL,
   // AND THAT THE RUN FAILED, is in the node's own trace: the error at
   // the call is that code's abort, beside the recorded answer. (A node
   // that did not run the call at all would agree with the block too.)
   {
      Node direct;
      follow(direct, chain, &abortsItself);
      const auto applied = direct.apply(block);
      INFO("direct: " << (applied.refusal ? applied.refusal->text : std::string{}));
      REQUIRE(!applied.refusal);
      CHECK(applied.id == made.id);
      CHECK(direct.answer() == toldOk());
      CHECK(direct.errorAtTheCall() == std::optional<std::string>{"mine"});
   }

   // A NODE WHOSE OWN `cb` IS TOLD OF AN ABORT AND ABORTS IN ITS TURN.
   // The same: the failure of the call is this node's own business. The
   // error at the call is "no": the node's code aborted with the bytes
   // it was told, which are those of the abort of the chain's `aborts`.
   {
      Node nested;
      follow(nested, chain, &toldAndAborts);
      const auto applied = nested.apply(block);
      INFO("nested: " << (applied.refusal ? applied.refusal->text : std::string{}));
      REQUIRE(!applied.refusal);
      CHECK(applied.id == made.id);
      CHECK(nested.answer() == toldOk());
      CHECK(nested.errorAtTheCall() == std::optional<std::string>{"no"});
   }
}

// THE SAME WHERE THE SERVICE CALLED IS TOLD OF AN ABORT AND RETURNS. A
// service that was told of an abort and goes on has failed, by the node's
// rule; in the callback mode on a node that applies a block that failure
// is dropped as every other is. The node's own trace shows it at the
// call, beside the answer the block recorded.
TEST_CASE("A callback that was told of an abort and returned is dropped as one that failed",
          "[callback][abort-marks]")
{
   REQUIRE(registered);
   requireTheAccountsOfTheModules();
   const auto toldAndReturns = wasmOf("told-returns");

   Chain      chain;
   const auto made = chain.producer.produce(transactionOf(callData()));
   {
      INFO("produced: " << (made.refusal ? made.refusal->text : std::string{}));
      REQUIRE(!made.refusal);
   }
   {
      Node plain;
      follow(plain, chain, nullptr);
      const auto applied = plain.apply(made.block);
      INFO("plain: " << (applied.refusal ? applied.refusal->text : std::string{}));
      REQUIRE(!applied.refusal);
      CHECK(applied.id == made.id);
      CHECK(plain.errorAtTheCall() == std::optional<std::string>{});
   }
   {
      Node returns;
      follow(returns, chain, &toldAndReturns);
      const auto applied = returns.apply(made.block);
      INFO("returns: " << (applied.refusal ? applied.refusal->text : std::string{}));
      REQUIRE(!applied.refusal);
      CHECK(applied.id == made.id);
      CHECK(returns.answer() == toldOk());
      CHECK(returns.errorAtTheCall() == std::optional<std::string>{std::string(wentOn) + ": no"});
   }
}

// AN ABORT THAT IS THE TRANSACTION'S OWN STILL ENDS IT, after a failure
// of a call in the callback mode that the node dropped. The chain's
// `goeson` makes the call in the callback mode, then calls `denies`, is
// told of its abort ("theirs"), and goes on. No node takes that
// transaction: not one that produces, and not one that applies a block
// with it, whatever the node ran for the call before and however that
// failed. And the abort that is named is the transaction's own, not one
// that was dropped with the call.
TEST_CASE("An abort of the transaction's own still ends it after a dropped callback failure",
          "[callback][abort-marks]")
{
   REQUIRE(registered);
   requireTheAccountsOfTheModules();
   const std::string theirs         = std::string(wentOn) + ": theirs";
   const auto        abortsItself   = wasmOf("aborts-mine");
   const auto        toldAndAborts  = wasmOf("told-aborts");
   const auto        toldAndReturns = wasmOf("told-returns");
   const auto        toldAndGoesOn  = transactionOf(goTo(AccountNumber{"goeson"}));
   // What a block records for a transaction whose one call in the callback
   // mode was answered "ok"
   const std::vector<std::vector<char>> recordedOk(1, std::vector<char>{'o', 'k'});

   Chain chain;
   // The node that produces refuses the transaction
   {
      const auto refused = chain.producer.produce(toldAndGoesOn).refusal;
      REQUIRE(refused.has_value());
      CHECK(refused->text == theirs);
   }
   // A block the chain can have next, for its header
   const auto like = chain.producer.produce(transactionOf(callData()));
   {
      INFO("produced: " << (like.refusal ? like.refusal->text : std::string{}));
      REQUIRE(!like.refusal);
   }
   // Every node that applies a block with it refuses the block, for the
   // same reason
   for (const auto& own : {Own{"plain", nullptr}, Own{"direct", &abortsItself},
                           Own{"nested", &toldAndAborts}, Own{"returns", &toldAndReturns}})
   {
      INFO(own.name);
      Node node;
      follow(node, chain, own.code);
      const auto refused = node.refuses(like.block, toldAndGoesOn, recordedOk);
      REQUIRE(refused.has_value());
      CHECK(refused->text == theirs);
      CHECK(refused->cause == static_cast<int>(Cause::refused));
   }
}

// NOTHING OF A DROPPED FAILURE IS TOLD TO THE TRANSACTION LATER. Where a
// node's own code aborted in the callback mode and the failure was
// dropped, what the node raises afterwards is the node's failure still: a
// trap of the transaction's own code is a trap, and its caller is not
// told of an abort, with the bytes of the dropped one, to run on with. The
// chain's `traps` makes the call in the callback mode and traps; and a
// block that records no answer for the call is refused for that.
//
// (The words of a trap are the engine's own, so they are not written
// here: a node that applies refuses with the words the node that produces
// refused with, and the cause is the node's for a trap.)
TEST_CASE("A trap after a dropped callback abort is a trap and no abort",
          "[callback][abort-marks]")
{
   REQUIRE(registered);
   requireTheAccountsOfTheModules();
   const auto abortsItself  = wasmOf("aborts-mine");
   const auto toldAndAborts = wasmOf("told-aborts");
   const auto thenTraps     = transactionOf(goTo(AccountNumber{"traps"}));
   const auto calling       = transactionOf(callData());
   // What a block records for a transaction whose one call in the callback
   // mode was answered "ok", and for one that made no such call
   const std::vector<std::vector<char>> recordedOk(1, std::vector<char>{'o', 'k'});
   const std::vector<std::vector<char>> recordedNothing;

   Chain      chain;
   const auto trap = chain.producer.produce(thenTraps).refusal;
   REQUIRE(trap.has_value());
   INFO("the trap: " << trap->text);
   CHECK(trap->cause == static_cast<int>(Cause::trap));
   const auto like = chain.producer.produce(calling);
   {
      INFO("produced: " << (like.refusal ? like.refusal->text : std::string{}));
      REQUIRE(!like.refusal);
   }
   for (const auto& own :
        {Own{"plain", nullptr}, Own{"direct", &abortsItself}, Own{"nested", &toldAndAborts}})
   {
      INFO(own.name);
      Node node;
      follow(node, chain, own.code);
      // The trap of the transaction's own code, after the call
      {
         const auto refused = node.refuses(like.block, thenTraps, recordedOk);
         REQUIRE(refused.has_value());
         CHECK(refused->text == trap->text);
         CHECK(refused->cause == static_cast<int>(Cause::trap));
      }
      // No answer recorded for the call: the node's refusal, raised
      // where the call would be answered
      {
         const auto refused = node.refuses(like.block, calling, recordedNothing);
         REQUIRE(refused.has_value());
         CHECK(refused->text == "missing subjective data");
         CHECK(refused->cause == static_cast<int>(Cause::node));
      }
   }
}
