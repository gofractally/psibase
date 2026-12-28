// The code of a claim is named by its whole hash, and what a verify run
// enters is an action by hash (doc/consensus/claims-build.md, H.3, H.5,
// H.7 and 5.3). The twin of the Rust node's rules in
// rust/node/psinode-native/src/transaction_context.rs (`exec_root_called`,
// `exec_called_action`) and execution_context.rs (`get_code`,
// `check_claimed_code`).
//
// The state: a block being built on an empty database, with rows of
// stored code written straight to it. No account holds any of the code:
// a verify run finds code by its hash and asks no account.
//
// The code: two test services of the build. VerifyMirror accepts where
// the proof is the claim's bytes in reverse order, and so shows that it
// was handed the three arguments without the 32 bytes of the hash.
// VerifyWithCall runs the actions its proof holds, and so makes the calls
// of verify code.
//
// 1. The root of a verify run: its three refusals, each before any code
//    is looked for.
// 2. A transaction's claim: no code named (V1), code the chain does not
//    hold (V3), code that does not accept (V5: an abort, and an answer
//    that is not the one byte 01), and what the trace records beside what
//    the code was handed.
// 3. A call by verify code: by hash it runs; code the chain does not hold,
//    an account, and data shorter than a hash are refused.
// 4. A producer's claim (VerifyProver, the listed mode): the list is
//    asked before the store (P1), for the callee too (C1), and a hash
//    the list has with no code in the state is the node's own failure
//    (P2).

#include <psibase/BlockContext.hpp>
#include <psibase/ExecutionContext.hpp>
#include <psibase/TransactionContext.hpp>
#include <psibase/VerifyProver.hpp>
#include <psibase/nativeTables.hpp>
#include <psibase/serviceEntry.hpp>

#include <fstream>
#include <functional>
#include <iterator>
#include <optional>
#include <string>
#include <string_view>
#include <tuple>
#include <vector>

#include <catch2/catch_all.hpp>

#include "test_util.hpp"

using namespace psibase;
using namespace psibase::test;

namespace
{
   const MethodNumber verifySys{"verifySys"};

   // The code of a module as a chain stores it: the module in a stream,
   // and the hash of that stream, which is the code's name
   struct Code
   {
      std::vector<char> bytes;
      Checksum256       hash;
      std::uint32_t     inflatedSize;
   };
   Code codeOf(const std::string& file)
   {
      std::ifstream in{file, std::ios::binary};
      REQUIRE(in.good());
      const std::vector<char> module{std::istreambuf_iterator<char>{in},
                                     std::istreambuf_iterator<char>{}};
      REQUIRE(!module.empty());
      auto       stated = notCompressed(module);
      const auto hash   = sha256(stated.code.data(), stated.code.size());
      return {{stated.code.begin(), stated.code.end()}, hash, stated.inflatedSize};
   }

   // What a run ended with: the text it was refused with (nothing where
   // it was not), whether the refusal was the node's own failure, and the
   // trace of the root action
   struct Ran
   {
      std::string said;
      bool        engineFailure = false;
      ActionTrace root;
   };

   struct State
   {
      TempDatabase                   db;
      std::unique_ptr<SystemContext> system{db.getSystemContext()};
      WriterPtr                      writer;
      std::optional<BlockContext>    block;

      State()
      {
         WasmMemoryCache::instance().init(*system);
         writer = system->sharedDatabase.createWriter();
         block.emplace(*system, system->sharedDatabase.getHead(), writer, true);
      }
      ~State()
      {
         block.reset();
         WasmMemoryCache::instance().cleanup(*system);
      }

      // The row of stored code of `code`
      void store(const Code& code)
      {
         CodeByHashRow row{.codeHash     = code.hash,
                           .vmType       = 0,
                           .vmVersion    = 0,
                           .inflatedSize = code.inflatedSize,
                           .code         = {code.bytes.begin(), code.bytes.end()}};
         block->db.kvPut(CodeByHashRow::db, row.key(), row);
      }

      template <typename F>
      Ran run(DbMode mode, const std::vector<BlockHeaderAuthAccount>* list, F&& f)
      {
         Ran               result;
         SignedTransaction signedTransaction;
         TransactionTrace  trace;
         try
         {
            TransactionContext transaction{*block, signedTransaction, trace, mode};
            if (list)
               transaction.listed = *list;
            f(transaction, trace);
         }
         catch (EngineFailure& e)
         {
            result.said          = e.what();
            result.engineFailure = true;
         }
         catch (std::exception& e)
         {
            result.said = e.what();
         }
         if (!trace.actionTraces.empty())
            result.root = trace.actionTraces.front();
         return result;
      }

      // A transaction's claim, as a node checks it before the transaction
      // runs
      Ran claim(const Checksum256& signedHash, const Claim& claim, const std::vector<char>& proof)
      {
         return run(DbMode::verify(), nullptr,
                    [&](TransactionContext& transaction, TransactionTrace&)
                    { transaction.execVerifyProof(signedHash, claim, proof); });
      }

      // `action` as the root of a verify run
      Ran enter(const Action& action)
      {
         return run(
             DbMode::verify(), nullptr,
             [&](TransactionContext& transaction, TransactionTrace& trace)
             { transaction.execNonTrxAction(0, action, trace.actionTraces.emplace_back()); });
      }

      // A producer's claim, on this state with the list `list`
      Ran producerClaim(const std::vector<BlockHeaderAuthAccount>& list,
                        const Checksum256&                         signedHash,
                        const Claim&                               claim,
                        const std::vector<char>&                   proof)
      {
         return run(DbMode::verifyListed(), &list,
                    [&](TransactionContext& transaction, TransactionTrace&)
                    { transaction.execVerifyProof(signedHash, claim, proof); });
      }
   };

   BlockHeaderAuthAccount entry(std::string_view account, const Checksum256& hash)
   {
      return {.codeNum = AccountNumber{account}, .codeHash = hash, .vmType = 0, .vmVersion = 0};
   }

   // A key and the proof VerifyMirror takes for it
   const std::vector<char> key{'k', 'e', 'y', '1'};
   const std::vector<char> mirrored{'1', 'y', 'e', 'k'};

   // The proof that makes VerifyWithCall run `actions`
   std::vector<char> calls(const std::vector<Action>& actions)
   {
      return psio::to_pssz(actions);
   }

   // The three arguments of verifySys, as the code is handed them
   std::vector<char> arguments(const Checksum256&       signedHash,
                               const Claim&             claim,
                               const std::vector<char>& proof)
   {
      return psio::to_pssz(std::tuple{signedHash, claim, proof});
   }
}  // namespace

TEST_CASE("code by hash: the root of a verify run is an action by hash", "[code-by-hash]")
{
   State      state;
   const auto mirror = codeOf("VerifyMirror.wasm");
   state.store(mirror);
   const Checksum256 signedHash = sha256("signed", 6);
   const Claim       claim{mirror.hash, key};
   const auto        args = arguments(signedHash, claim, mirrored);
   const Action      good = actionByHash(mirror.hash, verifySys, args);
   REQUIRE(good.sender == AccountNumber{});
   REQUIRE(good.service == AccountNumber{});
   REQUIRE(good.rawData.size() == 32 + args.size());

   // As it is formed, it runs and the code accepts
   CHECK(state.enter(good).said == "");

   // An account in the place of the code: refused, though the data begins
   // with the hash of code the chain holds
   {
      Action named  = good;
      named.service = AccountNumber{"verify-k1"};
      CHECK(state.enter(named).said == "an action that names code by its hash has service 0");
   }
   // A sender: code named by its hash is told nothing of who called it
   {
      Action sent = good;
      sent.sender = AccountNumber{"alice"};
      CHECK(state.enter(sent).said == "a verify run has sender 0");
   }
   // Both: the service is asked first
   {
      Action both  = good;
      both.service = AccountNumber{"verify-k1"};
      both.sender  = AccountNumber{"alice"};
      CHECK(state.enter(both).said == "an action that names code by its hash has service 0");
   }
   // Data shorter than a hash: 31 bytes, and none
   for (std::size_t size : {std::size_t{31}, std::size_t{0}})
   {
      INFO(size << " bytes of data");
      Action cut = good;
      cut.rawData.resize(size);
      CHECK(state.enter(cut).said ==
            "an action that names code has the code's 32-byte hash before its arguments");
   }
   // Exactly the hash and no arguments names the code: it is run, and
   // refuses what it is handed in its own words
   {
      Action bare = good;
      bare.rawData.resize(32);
      const auto ran = state.enter(bare);
      CHECK(ran.said != "");
      CHECK(ran.said !=
            "an action that names code has the code's 32-byte hash before its arguments");
   }
}

TEST_CASE("code by hash: a transaction's claim", "[code-by-hash]")
{
   State      state;
   const auto mirror = codeOf("VerifyMirror.wasm");
   const auto caller = codeOf("VerifyWithCall.wasm");
   REQUIRE(mirror.hash != caller.hash);
   const Checksum256 signedHash = sha256("signed", 6);

   // V3 before the code is stored: the chain does not hold it
   CHECK(state.claim(signedHash, Claim{mirror.hash, key}, mirrored).said ==
         "the claim names code this chain does not hold");
   state.store(mirror);
   state.store(caller);

   // The code accepts: no account holds it, and none is asked
   {
      const Claim claim{mirror.hash, key};
      const auto  ran = state.claim(signedHash, claim, mirrored);
      CHECK(ran.said == "");
      // The trace has the action as it was entered: no sender, no
      // service, and the hash before the arguments. The code was handed
      // the arguments alone, or it could not have read them.
      CHECK(ran.root.action.sender == AccountNumber{});
      CHECK(ran.root.action.service == AccountNumber{});
      CHECK(ran.root.action.method == verifySys);
      const auto args = arguments(signedHash, claim, mirrored);
      REQUIRE(ran.root.action.rawData.size() == 32 + args.size());
      CHECK(std::equal(mirror.hash.begin(), mirror.hash.end(), ran.root.action.rawData.begin(),
                       [](unsigned char a, char b) { return a == static_cast<unsigned char>(b); }));
      CHECK(std::vector<char>(ran.root.action.rawData.begin() + 32,
                              ran.root.action.rawData.end()) == args);
      CHECK(ran.root.action == makeVerify(signedHash, claim, mirrored));
      // It accepted by returning the one byte 01
      CHECK(ran.root.rawRetval == std::vector<char>{1});
      CHECK(!ran.root.error.has_value());
   }
   // V1: a claim that names no code, whatever key and proof it has
   CHECK(state.claim(signedHash, Claim{}, {}).said == "a transaction's claim names no code");
   CHECK(state.claim(signedHash, Claim{Checksum256{}, key}, mirrored).said ==
         "a transaction's claim names no code");
   // V3: a hash of which one bit differs from that of code the chain holds
   {
      auto other = mirror.hash;
      other[31] ^= 1;
      CHECK(state.claim(signedHash, Claim{other, key}, mirrored).said ==
            "the claim names code this chain does not hold");
   }
   // V5: the code aborts, in its own words
   {
      const auto ran = state.claim(signedHash, Claim{mirror.hash, key}, key);
      CHECK_THAT(ran.said,
                 Catch::Matchers::ContainsSubstring(
                     "VerifyMirror: the proof is not the claim's bytes in reverse order"));
      CHECK(ran.root.error.has_value());
   }
}

TEST_CASE("code by hash: code that returns anything but the one byte 01 has not accepted",
          "[code-by-hash]")
{
   State      state;
   const auto flags = codeOf("VerifyFlagsService.wasm");
   state.store(flags);
   // Its verifySys accepts a proof that holds no flag ...
   const std::vector<char> noFlags = psio::to_pssz(std::uint64_t{0});
   CHECK(state.claim(sha256("signed", 6), Claim{flags.hash, key}, noFlags).said == "");
   // ... and its action `recv` returns, with no value: entered as the
   // root of a verify run, that is no acceptance
   const std::vector<char> noArguments = psio::to_pssz(std::tuple<>{});
   const auto ran = state.enter(actionByHash(flags.hash, MethodNumber{"recv"}, noArguments));
   CHECK(ran.said == "the claim's code did not accept the proof");
   CHECK(ran.root.rawRetval != std::vector<char>{1});
}

TEST_CASE("code by hash: a call by verify code names its callee by hash", "[code-by-hash]")
{
   State      state;
   const auto mirror = codeOf("VerifyMirror.wasm");
   const auto caller = codeOf("VerifyWithCall.wasm");
   state.store(caller);
   const Checksum256 signedHash = sha256("signed", 6);
   const Claim       outer{caller.hash, key};
   const Claim       inner{mirror.hash, key};
   const Action      toMirror =
       actionByHash(mirror.hash, verifySys, arguments(signedHash, inner, mirrored));

   // No call: accepted
   CHECK(state.claim(signedHash, outer, {}).said == "");
   // The callee is code the chain does not hold yet
   CHECK(state.claim(signedHash, outer, calls({toMirror})).said ==
         "verify code calls code this chain does not hold");
   state.store(mirror);
   // By hash, it runs: once, and twice (the second call finds the
   // instance of the first)
   CHECK(state.claim(signedHash, outer, calls({toMirror})).said == "");
   CHECK(state.claim(signedHash, outer, calls({toMirror, toMirror})).said == "");
   // The callee's own abort ends the run
   {
      const Action refused =
          actionByHash(mirror.hash, verifySys, arguments(signedHash, inner, key));
      CHECK_THAT(state.claim(signedHash, outer, calls({refused})).said,
                 Catch::Matchers::ContainsSubstring(
                     "VerifyMirror: the proof is not the claim's bytes in reverse order"));
   }
   // An account in the place of the code
   {
      Action named  = toMirror;
      named.service = AccountNumber{"verify-k1"};
      CHECK(state.claim(signedHash, outer, calls({named})).said ==
            "an action that names code by its hash has service 0");
   }
   // Data shorter than a hash
   {
      Action cut = toMirror;
      cut.rawData.resize(31);
      CHECK(state.claim(signedHash, outer, calls({cut})).said ==
            "an action that names code has the code's 32-byte hash before its arguments");
   }
   // A sender that is not the caller's own number, which is 0: the rule
   // of every call refuses it
   {
      Action sent = toMirror;
      sent.sender = AccountNumber{"alice"};
      CHECK(state.claim(signedHash, outer, calls({sent})).said ==
            "service is not authorized to call as another sender");
   }
}

TEST_CASE("code by hash: a producer's claim is checked by listed code", "[code-by-hash]")
{
   State             state;
   const auto        mirror     = codeOf("VerifyMirror.wasm");
   const auto        caller     = codeOf("VerifyWithCall.wasm");
   const Checksum256 signedHash = sha256("signed", 6);
   const Claim       claim{mirror.hash, key};
   const std::vector both = {entry("verify-a", caller.hash), entry("verify-b", mirror.hash)};

   // P2: the list has the hash and the state holds no code of it. That is
   // no answer about the signature: it is the node's own failure.
   {
      const auto ran = state.producerClaim(both, signedHash, claim, mirrored);
      CHECK(ran.said ==
            "the state a producer's claim is checked on holds no code of a hash its list has");
      CHECK(ran.engineFailure);
   }
   state.store(mirror);
   state.store(caller);

   // Listed and held: the code accepts, and refuses another proof
   CHECK(state.producerClaim(both, signedHash, claim, mirrored).said == "");
   CHECK_THAT(state.producerClaim(both, signedHash, claim, key).said,
              Catch::Matchers::ContainsSubstring(
                  "VerifyMirror: the proof is not the claim's bytes in reverse order"));

   // P1: the state holds the code and the list does not have it. The
   // signature is refused, and that is an answer.
   for (const auto& list :
        {std::vector<BlockHeaderAuthAccount>{}, std::vector{entry("verify-a", caller.hash)},
         // (an entry of another virtual machine lists nothing)
         std::vector{BlockHeaderAuthAccount{.codeNum   = AccountNumber{"verify-b"},
                                            .codeHash  = mirror.hash,
                                            .vmType    = 1,
                                            .vmVersion = 0}}})
   {
      INFO(list.size() << " entries");
      const auto ran = state.producerClaim(list, signedHash, claim, mirrored);
      CHECK(ran.said == "a producer's claim names code the consensus does not list");
      CHECK(!ran.engineFailure);
   }
   // The same claim as a transaction's is taken: that mode asks the
   // store alone
   CHECK(state.claim(signedHash, claim, mirrored).said == "");

   // C1: listed code calls code. Listed, it runs; held by the state and
   // not listed, the call is refused.
   {
      const Claim  outer{caller.hash, key};
      const Action toMirror =
          actionByHash(mirror.hash, verifySys, arguments(signedHash, claim, mirrored));
      CHECK(state.producerClaim(both, signedHash, outer, calls({toMirror})).said == "");
      const auto ran = state.producerClaim({entry("verify-a", caller.hash)}, signedHash, outer,
                                           calls({toMirror}));
      CHECK(ran.said == "listed verify code calls code that is not listed");
      CHECK(!ran.engineFailure);
   }

   // The whole way a node takes it (VerifyProver): a claim that names no
   // code has exactly the empty proof and asks no code; any other is
   // answered by the list handed with the state.
   {
      const std::vector<char> data{'d', 'a', 't', 'a'};
      CHECK(VerifyProver{*state.block, both, {}}.prove(data, Claim{}).empty());
      CHECK_THROWS(VerifyProver{*state.block, both, mirrored}.prove(data, Claim{}));
      CHECK(VerifyProver{*state.block, both, mirrored}.prove(data, claim) == mirrored);
      CHECK_THROWS_WITH(
          (VerifyProver{*state.block, {}, mirrored}.prove(data, claim)),
          Catch::Matchers::Equals("a producer's claim names code the consensus does not list"));
   }
}
