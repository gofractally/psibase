// WHAT IS ASKED OF A TRANSACTION'S PROOFS BEFORE ANY CODE OF A CLAIM IS RUN
// (doc/consensus/claims-build.md, 4.3): the order of the checks and their
// words, by the one function that asks them (BlockContext::beforeRuns)
// and through the one check every door asks (BlockContext::verifyProofs)
// and a node's own pre-check asks (BlockContext::checkPushed).
//
// 1. The table's order: the context and the bytes before anything; B1 of
//    a transaction with no claim and no proof, and nothing else of it;
//    B0, B0a and B2 of every other, each before the next, also where a
//    transaction fails two of them.
// 2. B2 is by the pair in force at the block the transaction names.
// 3. B2a to B2d, of limits for proofs put into a state by hand: each in
//    its words and with its cause, each after what comes before it, and
//    none of a transaction with no claim.
// 4. The node's pre-check is a question the check asks ONCE, after all of
//    that has passed and before the first claim is looked at; never of a
//    transaction that is refused before a run, nor of one with no claim.
//    Its failure is the node's own: no trace is made of it.
// 5. A node's own pre-check of a pushed transaction asks the same, in the
//    same order.
// 6. The cases `budget` of doc/consensus/vectors/claim-gas.json, as far
//    as no run decides them: the two refusals of a budget, the
//    transaction with no claim, and of every other case what the budget
//    leaves its runs. What a run used decides the rest (B3 and B4):
//    ClaimBudgetTests has those outcomes, with code that uses what a case
//    says.
// 7. The cases `inForce` of the same file that name a block: the pair a
//    transaction that names it is held to.
//
// No code of a claim is run here but where a claim names none or code the
// chain does not hold (3.2's V1 to V3, which the run asks first): the
// rows are of what needs no run. What a run says is PsizamTests' and the
// chain tests'.
//
// The Rust node's rows of the same order:
// a_node_that_runs_no_code_of_a_claim_holds_a_block_to_the_rules_that_need_no_run
// and
// a_node_that_runs_no_code_of_a_claim_holds_a_budget_to_the_pair_at_the_block_named
// (rust/node/psinode-native/tests/native_functions.rs).
#include <psibase/BlockContext.hpp>
#include <psibase/ExecutionContext.hpp>
#include <psibase/Failure.hpp>
#include <psibase/NativeFunctions.hpp>
#include <psibase/SystemContext.hpp>
#include <psibase/TransactionContext.hpp>
#include <psibase/claims.hpp>
#include <psibase/nativeTables.hpp>
#include <psibase/serviceEntry.hpp>

#include <rapidjson/document.h>
#include <boost/log/core.hpp>
#include <boost/log/sinks/sync_frontend.hpp>
#include <boost/log/sinks/text_ostream_backend.hpp>
#include <boost/smart_ptr/make_shared.hpp>
#include <catch2/catch_test_macros.hpp>

#include <charconv>
#include <cstdint>
#include <fstream>
#include <functional>
#include <iterator>
#include <memory>
#include <optional>
#include <ostream>
#include <sstream>
#include <stdexcept>
#include <string>
#include <string_view>
#include <vector>

using namespace psibase;

namespace
{
   // The words of the table (4.3), written out: the test holds the node to
   // the text, not to its own constants.
   const std::string notActive    = "block is not active";
   const std::string noClaim      = "a transaction with no claim states the budget 0";
   const std::string blockNotHeld = "the transaction names a block this chain does not hold";
   const std::string sizes        = "proofs and claims must have same size";
   const std::string underSetup   = "the budget is under the setup of its claims";
   const std::string stackSetting =
       "max_stack_bytes is larger than the wasmtime engine's native stack allows";
   const std::string noRoom        = "exceeded maximum number of running services";
   const std::string pages         = "native WASM policy exceeds memory32 page limit";
   const std::string stackOverflow = "stack overflow";
   // (3.2: what the run of a claim asks first, V1 and V3)
   const std::string namesNoCode = "a transaction's claim names no code";
   const std::string codeNotHeld = "the claim names code this chain does not hold";

   // (3.2: what the run of a claim may not ask, the three section calls;
   // and what a service that may is told of a section it did not open)
   const std::string noSections     = "subjective sections are disabled during proof verification";
   const std::string commitNeedsOne = "commitSubjective requires checkoutSubjective";
   const std::string abortNeedsOne  = "abortSubjective requires checkoutSubjective";

   // The node's cause codes (doc/consensus/host-api.json, `causes`)
   constexpr int causeStack   = 2;
   constexpr int causeGas     = 6;
   constexpr int causeRefused = 7;
   constexpr int causeCode    = 10;
   constexpr int causeNode    = 12;

   // What something was refused with and the node's cause for it, or
   // nothing (it was taken). A refusal whose place gave no cause is the
   // node's (12), as a trace says it.
   struct Said
   {
      std::optional<std::string> words;
      int                        cause = 0;
      Said()                           = default;
      Said(std::string words, int cause) : words{std::move(words)}, cause{cause} {}
      friend bool          operator==(const Said&, const Said&) = default;
      friend std::ostream& operator<<(std::ostream& os, const Said& said)
      {
         if (!said.words)
            return os << "taken";
         return os << "refused (" << said.cause << "): " << *said.words;
      }
   };
   const Said taken{};

   SharedDatabase temporaryDatabase()
   {
      return SharedDatabase{
          {}, {1 << 26, 1 << 26, 1 << 26, 1 << 26}, psibase::storage::open_mode::temporary};
   }

   // The id of block `number`: its number is its first 4 bytes
   Checksum256 idOfBlock(std::uint32_t number)
   {
      Checksum256 id;
      id.fill(0x5a);
      id[0] = static_cast<std::uint8_t>(number >> 24);
      id[1] = static_cast<std::uint8_t>(number >> 16);
      id[2] = static_cast<std::uint8_t>(number >> 8);
      id[3] = static_cast<std::uint8_t>(number);
      return id;
   }

   // The slot of the record of recent blocks that holds block 128, and one
   // that holds nothing
   constexpr std::uint8_t  held       = 3;
   constexpr std::uint8_t  unheld     = 9;
   constexpr std::uint32_t heldNumber = 128;

   // Code no chain here holds, and the claim that names none
   Checksum256 neverStored()
   {
      Checksum256 hash;
      hash.fill(0x11);
      return hash;
   }
   // (other code no chain here holds)
   Checksum256 neverStoredEither()
   {
      Checksum256 hash;
      hash.fill(0x22);
      return hash;
   }
   const Checksum256 none{};

   // A state a check is made on: a context that is active, with one block
   // in the record of recent blocks and no other row. The pair is the
   // rule's default and the limits for proofs are those of a chain that
   // has written none, until a test writes others by hand.
   struct AState
   {
      SharedDatabase                 database = temporaryDatabase();
      SharedState                    shared{database, WasmCache{4}};
      std::unique_ptr<SystemContext> system = shared.getSystemContext();
      std::optional<BlockContext>    block;

      AState()
      {
         ExecutionContext::registerHostFunctions();
         block.emplace(*system, database.getHead(), database.createWriter(), true);
         block->active = true;
         holdBlock(held, heldNumber);
      }
      ~AState()
      {
         block.reset();
         shared.addSystemContext(std::move(system));
      }

      // (by the test's own hand, as no service could)
      void holdBlock(std::uint8_t slot, std::uint32_t number)
      {
         RecentBlockRow row{.slot = slot, .blockId = idOfBlock(number)};
         block->db.kvPut(row.db, row.key(), row);
      }
      void holdPair(const ClaimGasRow& row) { block->db.kvPut(row.db, ClaimGasRow::key(), row); }
      void holdLimits(const WasmConfigRow& row)
      {
         block->db.kvPut(WasmConfigRow::db, WasmConfigRow::key(proofWasmConfigTable), row);
      }
      // Code a claim can name: the row of `module` as a chain stores it.
      // The hash a claim names it by.
      Checksum256 holdCode(const std::vector<unsigned char>& module)
      {
         const auto row = codeRowOfModule(module, 0, 0);
         block->db.kvPut(row.db, row.key(), row);
         return row.codeHash;
      }

      // What beforeRuns says of a transaction that came with `proofs`
      // proofs: its refusal, or what it found
      Said before(const SignedTransaction&   trx,
                  std::optional<std::size_t> proofs,
                  BlockContext::BeforeRuns*  found = nullptr)
      {
         const std::span<const char> body{trx.transaction.data(), trx.transaction.size()};
         return before(body, proofs, found);
      }
      Said before(std::span<const char>      body,
                  std::optional<std::size_t> proofs,
                  BlockContext::BeforeRuns*  found = nullptr)
      {
         const auto id = sha256(body.data(), body.size());
         try
         {
            auto answer = block->beforeRuns(body, id, proofs);
            if (found)
               *found = answer;
            return taken;
         }
         catch (const Failure& failure)
         {
            return {failure.what(), static_cast<int>(failure.cause)};
         }
         catch (const std::exception& e)
         {
            return {e.what(), causeNode};
         }
      }
   };

   // The smallest budget that states `gas` under the default pair
   std::uint16_t budgetOf(std::uint64_t gas)
   {
      const auto pattern = claim_gas::smallest(claim_gas::defaultLimit, gas);
      REQUIRE(pattern.has_value());
      return *pattern;
   }
   // The budget that covers the setup of one claim and the run of nothing
   std::uint16_t one()
   {
      return budgetOf(claim_gas::defaultSetup);
   }
   // The budget that covers the setup of one claim and a run of the code
   // of this file. A run is counted: it is held to what the budget leaves
   // after the setup, and pays out of that for its page, for what little
   // it runs, and where it calls other code for that code's setup and
   // page.
   std::uint16_t ran()
   {
      return budgetOf(claim_gas::defaultSetup + 2'000'000);
   }

   // A transaction that names the block of `slot`, states `budget`, and
   // has the claims `claims` and `proofs` proofs
   SignedTransaction made(std::uint8_t                    slot,
                          std::uint16_t                   budget,
                          const std::vector<Checksum256>& claims,
                          std::size_t                     proofs)
   {
      Transaction body;
      body.tapos.refBlockIndex = slot;
      body.tapos.claimBudget   = budget;
      for (const auto& code : claims)
         body.claims.push_back({.verifier = code});
      SignedTransaction trx{psio::shared_pssz<Transaction>{body}, {}};
      for (std::size_t i = 0; i < proofs; ++i)
         trx.proofs.push_back({'p', 'r', 'o', 'o', 'f'});
      return trx;
   }
   // (as many proofs as claims)
   SignedTransaction made(std::uint8_t                    slot,
                          std::uint16_t                   budget,
                          const std::vector<Checksum256>& claims)
   {
      return made(slot, budget, claims, claims.size());
   }

   // What the node writes in its log while this exists, and how often a
   // text is in it.
   struct Logged
   {
      using Sink = boost::log::sinks::synchronous_sink<boost::log::sinks::text_ostream_backend>;
      boost::shared_ptr<std::ostringstream> stream = boost::make_shared<std::ostringstream>();
      boost::shared_ptr<Sink>               sink   = boost::make_shared<Sink>();
      Logged()
      {
         sink->locked_backend()->add_stream(stream);
         boost::log::core::get()->add_sink(sink);
      }
      ~Logged() { boost::log::core::get()->remove_sink(sink); }
      std::size_t times(std::string_view text) const
      {
         sink->flush();
         const auto  all   = stream->str();
         std::size_t count = 0;
         for (auto at = all.find(text); at != std::string::npos; at = all.find(text, at + 1))
            ++count;
         return count;
      }
   };
   // What the node says of a token that came and stands for no run of this
   // state
   const std::string notThisStates = "is out-dated or invalid";

   // What the one check says of a transaction: the refusal that left it
   // (or none), what its trace says, how often the question was asked,
   // and how many actions of claims the trace has.
   struct Checked
   {
      Said                        thrown;
      Said                        traced;
      int                         asked   = 0;
      std::size_t                 actions = 0;
      BlockContext::ProofsChecked answer;
   };
   Said saidOf(const TransactionTrace& trace)
   {
      if (!trace.error)
         return taken;
      return {*trace.error, trace.cause ? static_cast<int>(*trace.cause) : -1};
   }
   Checked checkOf(
       AState&                                         state,
       const SignedTransaction&                        trx,
       const std::function<std::vector<Checksum256>()> tokens = []
       { return std::vector<Checksum256>{}; })
   {
      Checked          result;
      TransactionTrace trace;
      try
      {
         result.answer = state.block->verifyProofs(trx, trace, std::nullopt, nullptr,
                                                   [&]
                                                   {
                                                      ++result.asked;
                                                      return tokens();
                                                   });
      }
      catch (const Failure& failure)
      {
         result.thrown = {failure.what(), static_cast<int>(failure.cause)};
      }
      catch (const std::exception& e)
      {
         result.thrown = {e.what(), causeNode};
      }
      result.traced  = saidOf(trace);
      result.actions = trace.actionTraces.size();
      return result;
   }

   // doc/consensus/vectors/claim-gas.json
   using Json = rapidjson::Value;
   rapidjson::Document vectors()
   {
      std::ifstream in{PSIBASE_CLAIM_GAS_VECTORS, std::ios::binary};
      REQUIRE(in.good());
      const std::string   text{std::istreambuf_iterator<char>{in}, {}};
      rapidjson::Document file;
      file.Parse(text.data(), text.size());
      REQUIRE(!file.HasParseError());
      REQUIRE(file.IsObject());
      REQUIRE(file.HasMember("budget"));
      REQUIRE(file.HasMember("inForce"));
      return file;
   }
   std::string text(const Json& v)
   {
      REQUIRE(v.IsString());
      return {v.GetString(), v.GetStringLength()};
   }
   // A 64-bit integer, which the file writes as decimal text
   std::uint64_t n64(const Json& v)
   {
      const auto    s     = text(v);
      std::uint64_t value = 0;
      const auto    end   = std::from_chars(s.data(), s.data() + s.size(), value);
      REQUIRE(end.ec == std::errc{});
      REQUIRE(end.ptr == s.data() + s.size());
      return value;
   }
   std::uint32_t n32(const Json& v)
   {
      REQUIRE(v.IsUint());
      return v.GetUint();
   }
}  // namespace

namespace
{
   // THE CODE OF THIS FILE'S CASES THAT IS RUN, assembled here:
   //
   //   (module
   //     (import "env" "setRetval" (func (param i32 i32)))
   //     (import "env" "call"
   //       (func (param i64 i64 i64 i32 i32 i64 i32 i32) (result i64)))
   //     (memory (export "memory") 1)
   //     (data (i32.const 0) RETURNS)
   //     (data (i32.const 32768) ASKS)
   //     (func (export "psibase_alloc") (param i32) (result i32) (i32.const 49152))
   //     (func (export "called") (param i64 i64 i64 i32 i32)
   //       ;; only with ASKS: the code of that hash is called, with no
   //       ;; flag and no argument, and what it answers is dropped
   //       (drop (call 1 (i64.const 0) (i64.const 0) (i64.const 0)
   //                     (i32.const 32768) (i32.const 32) (i64.const 0)
   //                     (i32.const 40960) (i32.const 16)))
   //       (call 0 (i32.const 0) (i32.const SIZE OF RETURNS))))
   //
   // and `mark` as the one byte of a custom section named "m" at its end,
   // so that two marks are two codes. Its memory is one page.
   using Module = std::vector<unsigned char>;
   void uleb(Module& out, std::uint32_t value)
   {
      do
      {
         unsigned char byte = value & 0x7f;
         value >>= 7;
         out.push_back(value ? byte | 0x80 : byte);
      } while (value);
   }
   // (a constant that is not negative)
   void constant(Module& out, unsigned char op, std::uint32_t value)
   {
      out.push_back(op);
      while (value >= 0x40)
      {
         out.push_back((value & 0x7f) | 0x80);
         value >>= 7;
      }
      out.push_back(value);
   }
   void named(Module& out, std::string_view name)
   {
      uleb(out, name.size());
      out.insert(out.end(), name.begin(), name.end());
   }
   void section(Module& out, unsigned char id, const Module& payload)
   {
      out.push_back(id);
      uleb(out, payload.size());
      out.insert(out.end(), payload.begin(), payload.end());
   }
   Module moduleOf(const Module&                     returns,
                   const std::optional<Checksum256>& asks,
                   unsigned char                     mark)
   {
      constexpr unsigned char i32 = 0x7f, i64 = 0x7e;
      Module                  module{0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00};
      // types: 0 setRetval's, 1 psibase_alloc's, 2 called's, 3 call's
      section(module, 1,
              {4,   0x60, 2, i32,  i32, 0,   0x60, 1,   i32, 1,   i32, 0x60, 5,   i64, i64, i64,
               i32, i32,  0, 0x60, 8,   i64, i64,  i64, i32, i32, i64, i32,  i32, 1,   i64});
      Module imports{2};
      named(imports, "env");
      named(imports, "setRetval");
      imports.insert(imports.end(), {0, 0});
      named(imports, "env");
      named(imports, "call");
      imports.insert(imports.end(), {0, 3});
      section(module, 2, imports);
      // functions 2 and 3, of the types 1 and 2; one memory of one page
      section(module, 3, {2, 1, 2});
      section(module, 5, {1, 0, 1});
      Module exports{3};
      named(exports, "memory");
      exports.insert(exports.end(), {2, 0});
      named(exports, "psibase_alloc");
      exports.insert(exports.end(), {0, 2});
      named(exports, "called");
      exports.insert(exports.end(), {0, 3});
      section(module, 7, exports);
      Module alloc{0};
      constant(alloc, 0x41, 49152);
      alloc.push_back(0x0b);
      Module called{0};
      if (asks)
      {
         for (int i = 0; i < 3; ++i)
            constant(called, 0x42, 0);
         constant(called, 0x41, 32768);
         constant(called, 0x41, 32);
         constant(called, 0x42, 0);
         constant(called, 0x41, 40960);
         constant(called, 0x41, 16);
         called.insert(called.end(), {0x10, 1, 0x1a});
      }
      constant(called, 0x41, 0);
      constant(called, 0x41, returns.size());
      called.insert(called.end(), {0x10, 0, 0x0b});
      Module code{2};
      uleb(code, alloc.size());
      code.insert(code.end(), alloc.begin(), alloc.end());
      uleb(code, called.size());
      code.insert(code.end(), called.begin(), called.end());
      section(module, 10, code);
      Module data{static_cast<unsigned char>(asks ? 2 : 1), 0};
      constant(data, 0x41, 0);
      data.push_back(0x0b);
      uleb(data, returns.size());
      data.insert(data.end(), returns.begin(), returns.end());
      if (asks)
      {
         data.push_back(0);
         constant(data, 0x41, 32768);
         data.push_back(0x0b);
         uleb(data, asks->size());
         data.insert(data.end(), asks->begin(), asks->end());
      }
      section(module, 11, data);
      section(module, 0, {1, 'm', mark});
      return module;
   }
   // Code that accepts whatever it is handed (V5: it returns the one byte
   // 01), and code that first calls the code of a hash and then accepts
   Module accepting(unsigned char mark)
   {
      return moduleOf({1}, std::nullopt, mark);
   }
   Module calling(const Checksum256& asks, unsigned char mark)
   {
      return moduleOf({1}, asks, mark);
   }

   // CODE THAT MAKES SECTION CALLS AND THEN ACCEPTS, assembled as the
   // code above is:
   //
   //   (module
   //     (import "env" "setRetval" (func (param i32 i32)))
   //     (import "env" "checkoutSubjective" (func))
   //     (import "env" "commitSubjective" (func (result i32)))
   //     (import "env" "abortSubjective" (func))
   //     (memory (export "memory") 1)
   //     (data (i32.const 0) "\01")
   //     (func (export "psibase_alloc") (param i32) (result i32) (i32.const 49152))
   //     (func (export "called") (param i64 i64 i64 i32 i32)
   //       ;; each of CALLS in its order: (call 1), (drop (call 2)), (call 3)
   //       (call 0 (i32.const 0) (i32.const 1))))
   //
   // (the value of a call is the index of its import)
   enum class SectionCall : unsigned char
   {
      checkout = 1,
      commit   = 2,
      abort    = 3,
   };
   Module sectionCalls(const std::vector<SectionCall>& calls, unsigned char mark)
   {
      constexpr unsigned char i32 = 0x7f, i64 = 0x7e;
      Module                  module{0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00};
      // types: 0 setRetval's, 1 psibase_alloc's, 2 called's, 3 of no
      // argument and no result, 4 commitSubjective's
      section(module, 1, {5,   0x60, 2,   i32, i32, 0, 0x60, 1, i32, 1,    i32, 0x60, 5,
                          i64, i64,  i64, i32, i32, 0, 0x60, 0, 0,   0x60, 0,   1,    i32});
      Module imports{4};
      named(imports, "env");
      named(imports, "setRetval");
      imports.insert(imports.end(), {0, 0});
      named(imports, "env");
      named(imports, "checkoutSubjective");
      imports.insert(imports.end(), {0, 3});
      named(imports, "env");
      named(imports, "commitSubjective");
      imports.insert(imports.end(), {0, 4});
      named(imports, "env");
      named(imports, "abortSubjective");
      imports.insert(imports.end(), {0, 3});
      section(module, 2, imports);
      // functions 4 and 5, of the types 1 and 2; one memory of one page
      section(module, 3, {2, 1, 2});
      section(module, 5, {1, 0, 1});
      Module exports{3};
      named(exports, "memory");
      exports.insert(exports.end(), {2, 0});
      named(exports, "psibase_alloc");
      exports.insert(exports.end(), {0, 4});
      named(exports, "called");
      exports.insert(exports.end(), {0, 5});
      section(module, 7, exports);
      Module alloc{0};
      constant(alloc, 0x41, 49152);
      alloc.push_back(0x0b);
      Module called{0};
      for (const auto call : calls)
      {
         called.insert(called.end(), {0x10, static_cast<unsigned char>(call)});
         if (call == SectionCall::commit)
            called.push_back(0x1a);
      }
      constant(called, 0x41, 0);
      constant(called, 0x41, 1);
      called.insert(called.end(), {0x10, 0, 0x0b});
      Module code{2};
      uleb(code, alloc.size());
      code.insert(code.end(), alloc.begin(), alloc.end());
      uleb(code, called.size());
      code.insert(code.end(), called.begin(), called.end());
      section(module, 10, code);
      Module data{1, 0};
      constant(data, 0x41, 0);
      data.insert(data.end(), {0x0b, 1, 1});
      section(module, 11, data);
      section(module, 0, {1, 'm', mark});
      return module;
   }

   // What a run of something other than a transaction's claim ended with
   template <typename F>
   Said saidBy(F&& run)
   {
      try
      {
         run();
         return taken;
      }
      catch (const Failure& failure)
      {
         return {failure.what(), static_cast<int>(failure.cause)};
      }
      catch (const std::exception& e)
      {
         return {e.what(), causeNode};
      }
   }
   // A producer's claim on `state`, checked by the code of `hash` as
   // listed code: what a block's signature is checked by (VerifyProver)
   Said listedOf(AState& state, const Checksum256& hash)
   {
      SignedTransaction none;
      TransactionTrace  trace;
      return saidBy(
          [&]
          {
             TransactionContext context{*state.block, none, trace, DbMode::verifyListed()};
             context.listed = {BlockHeaderAuthAccount{.codeNum   = AccountNumber{"verify"},
                                                      .codeHash  = hash,
                                                      .vmType    = 0,
                                                      .vmVersion = 0}};
             context.execVerifyProof(sha256("signed", 6), Claim{.verifier = hash}, {'p'});
          });
   }
   // The code of `hash` as the code of an account, run as an ordinary
   // action of that service in a transaction
   Said actionOf(AState& state, const Checksum256& hash)
   {
      const AccountNumber account{"sections"};
      CodeRow             row{.codeNum = account, .codeHash = hash};
      state.block->db.kvPut(row.db, row.key(), row);
      SignedTransaction none;
      TransactionTrace  trace;
      return saidBy(
          [&]
          {
             TransactionContext context{*state.block, none, trace, DbMode::transaction()};
             const Action       action{.sender = account, .service = account};
             context.execNonTrxAction(0, action, trace.actionTraces.emplace_back());
          });
   }

   // What this node's own pre-check of a pushed transaction leaves on a
   // state: the token of each claim's run (none where it refused), how
   // many claims it ran, and what its trace says
   struct PreChecked
   {
      std::vector<Checksum256> tokens;
      std::size_t              runs = 0;
      Said                     traced;
   };
   PreChecked preCheckOf(AState& state, const SignedTransaction& trx)
   {
      TransactionTrace trace;
      const auto       packed = psio::to_pssz(trx);
      const auto       left   = state.block->checkPushed(packed, std::nullopt, true, trace);
      PreChecked       result{.runs = left.runs, .traced = saidOf(trace)};
      REQUIRE(left.tokens.size() % 32 == 0);
      for (std::size_t at = 0; at < left.tokens.size(); at += 32)
      {
         Checksum256 token;
         std::copy_n(left.tokens.begin() + at, 32, token.begin());
         result.tokens.push_back(token);
      }
      return result;
   }
}  // namespace

TEST_CASE("Before any run a transaction's proofs are asked 4.3's checks in their order")
{
   AState     state;
   const auto code = neverStored();
   struct Row
   {
      std::string       name;
      SignedTransaction trx;
      Said              expected;
   };
   const std::vector<Row> rows = {
       // B1
       {"a budget and no claim", made(held, 1, {}), {noClaim, causeGas}},
       {"the whole budget and no claim", made(held, 0xffff, {}), {noClaim, causeGas}},
       // (and nothing else is asked of a transaction with no claim: not
       // which block it names)
       {"no claim, the budget 0", made(held, 0, {}), taken},
       {"no claim, the budget 0, a block not held", made(unheld, 0, {}), taken},
       {"no claim, a budget, a block not held", made(unheld, 1, {}), {noClaim, causeGas}},
       // B2
       {"a claim and the budget 0", made(held, 0, {code}), {underSetup, causeGas}},
       {"a claim and a budget one pattern under its setup",
        made(held, static_cast<std::uint16_t>(one() - 1), {code}),
        {underSetup, causeGas}},
       {"two claims and the budget of one",
        made(held, one(), {code, code}),
        {underSetup, causeGas}},
       // B0, and B0 before B2
       {"a claim and a block not held", made(unheld, one(), {code}), {blockNotHeld, causeNode}},
       {"a claim, a block not held and the budget 0",
        made(unheld, 0, {code}),
        {blockNotHeld, causeNode}},
       // B0a, and B0a before B2
       {"a claim and no proof", made(held, one(), {code}, 0), {sizes, causeNode}},
       {"a proof and no claim", made(held, 0, {}, 1), {sizes, causeNode}},
       {"a claim and two proofs", made(held, one(), {code}, 2), {sizes, causeNode}},
       {"a claim, no proof and the budget 0", made(held, 0, {code}, 0), {sizes, causeNode}},
       // (a proof and no claim is not B1's: whatever budget it states)
       {"a proof, no claim and a budget", made(held, 1, {}, 1), {sizes, causeNode}},
       // B0 BEFORE B0a: a transaction whose proofs are not as many as its
       // claims AND that names a block not held is refused for the block
       {"a claim, no proof and a block not held",
        made(unheld, one(), {code}, 0),
        {blockNotHeld, causeNode}},
       {"a proof, no claim and a block not held",
        made(unheld, 0, {}, 1),
        {blockNotHeld, causeNode}},
       // (what the run of a claim asks first comes after all of them)
       {"a claim that names no code and the budget 0",
        made(held, 0, {none}),
        {underSetup, causeGas}},
       {"a claim that names no code and a block not held",
        made(unheld, one(), {none}),
        {blockNotHeld, causeNode}},
       {"a claim that names no code and no proof",
        made(held, one(), {none}, 0),
        {sizes, causeNode}},
   };
   for (const auto& row : rows)
   {
      INFO(row.name);
      // By the one function
      CHECK(state.before(row.trx, row.trx.proofs.size()) == row.expected);
      // Through the check every door asks: the same refusal leaves it,
      // and is in the trace with who failed it. No pre-check was asked
      // and no claim was looked at.
      const auto checked = checkOf(state, row.trx);
      CHECK(checked.thrown == row.expected);
      CHECK(checked.traced == row.expected);
      CHECK(checked.asked == 0);
      CHECK(checked.actions == 0);
      if (!row.expected.words)
      {
         // (accepted with no claim: its id, no gas, the budget 0)
         const auto id = sha256(row.trx.transaction.data(), row.trx.transaction.size());
         CHECK(checked.answer.id == id);
         CHECK(checked.answer.gas == 0);
         CHECK(checked.answer.budget == 0);
      }
   }

   SECTION("with no proofs section to count, a claim's proofs are not counted")
   {
      // (how many proofs there are is not known: B0a is not asked, and a
      // transaction with no claim is one with no proof)
      BlockContext::BeforeRuns found;
      CHECK(state.before(made(held, one(), {code}, 0), std::nullopt, &found) == taken);
      CHECK(!found.noClaim);
      CHECK(state.before(made(unheld, 0, {}, 1), std::nullopt, &found) == taken);
      CHECK(found.noClaim);
      CHECK(state.before(made(held, 1, {}, 1), std::nullopt) == Said{noClaim, causeGas});
      CHECK(state.before(made(unheld, one(), {code}, 0), std::nullopt) ==
            Said{blockNotHeld, causeNode});
      CHECK(state.before(made(held, 0, {code}, 0), std::nullopt) == Said{underSetup, causeGas});
   }

   SECTION("the context and the bytes come before everything")
   {
      const std::vector<char> junk{'n', 'o', 't', ' ', 'o', 'n', 'e'};
      const auto              said = state.before(junk, 0);
      REQUIRE(said.words.has_value());
      CHECK(said.words->starts_with("invalid transaction: "));
      CHECK(said.words->size() > std::string_view{"invalid transaction: "}.size());
      CHECK(said.cause == causeNode);
      // (a context no check is made on: asked before the bytes are read)
      state.block->active = false;
      CHECK(state.before(junk, 0) == Said{notActive, causeNode});
      CHECK(state.before(made(held, 1, {}), 0) == Said{notActive, causeNode});
      state.block->active = true;
   }
}

TEST_CASE("A budget is held to the pair in force at the block the transaction names")
{
   AState state;
   // The pair changed in block 200: a claim's setup is three times what it
   // was. Block 199 is before the change, block 200 is the change's own.
   const claim_gas::Pair before{.limit = claim_gas::defaultLimit, .setup = 1'000'000};
   const claim_gas::Pair after{.limit = claim_gas::defaultLimit, .setup = 3'000'000};
   state.holdPair(ClaimGasRow{.limit         = after.limit,
                              .setup         = after.setup,
                              .previousLimit = before.limit,
                              .previousSetup = before.setup,
                              .changeBlock   = 200});
   constexpr std::uint8_t old = 20, changed = 21;
   state.holdBlock(old, 199);
   state.holdBlock(changed, 200);
   const auto code = neverStored();
   // A budget that covers two setups of the pair before and not one of
   // the pair after
   const auto budget = budgetOf(2 * before.setup);
   const auto stated = claim_gas::gas(claim_gas::defaultLimit, budget);
   REQUIRE(stated >= 2 * before.setup);
   REQUIRE(stated < after.setup);

   BlockContext::BeforeRuns found;
   const auto               named = made(old, budget, {code, code});
   REQUIRE(state.before(named, 2, &found) == taken);
   CHECK(!found.noClaim);
   CHECK(found.pair == before);
   CHECK(found.budget == budget);
   // (`R`: what the budget leaves the runs after the setups)
   CHECK(found.limit == stated - 2 * before.setup);
   // (what the keys of its claims signed: the hash over the whole id of
   // the block it names and its own id)
   const auto id = sha256(named.transaction.data(), named.transaction.size());
   CHECK(found.signedHash == signedHash(idOfBlock(199), id));

   // The same transaction but for the block it names
   CHECK(state.before(made(changed, budget, {code, code}), 2) == Said{underSetup, causeGas});
   CHECK(state.before(made(changed, budget, {code}), 1) == Said{underSetup, causeGas});
   // ... which a budget of the pair after covers
   const auto dear = budgetOf(after.setup);
   REQUIRE(state.before(made(changed, dear, {code}), 1, &found) == taken);
   CHECK(found.pair == after);
   CHECK(found.limit == claim_gas::gas(claim_gas::defaultLimit, dear) - after.setup);
   // B1 looks at no pair
   CHECK(state.before(made(changed, 0, {}), 0) == taken);
   CHECK(state.before(made(changed, 1, {}), 0) == Said{noClaim, causeGas});
}

TEST_CASE("Limits for proofs put into a state by hand are refused before any claim is looked at")
{
   const auto code = neverStored();
   // What a transaction with a claim within its budget is told under
   // limits for proofs that differ from a chain's own in `change`
   auto under = [&](const std::function<void(WasmConfigRow&)>& change, bool withBudget = true)
   {
      AState state;
      auto   limits = WasmConfigRow::defaultFor(proofWasmConfigTable);
      change(limits);
      state.holdLimits(limits);
      const auto trx     = made(held, withBudget ? one() : 0, {code});
      const auto said    = state.before(trx, 1);
      const auto checked = checkOf(state, trx);
      if (said.words)
      {
         // The same through the check, with nothing asked and no claim
         // looked at
         CHECK(checked.thrown == said);
         CHECK(checked.traced == said);
         CHECK(checked.asked == 0);
         CHECK(checked.actions == 0);
      }
      else
      {
         // (let by: the pre-check is asked, and the claim is looked at)
         CHECK(checked.asked == 1);
         CHECK(checked.thrown.words == codeNotHeld);
      }
      // No such limits are asked of a transaction with no claim
      CHECK(state.before(made(held, 0, {}), 0) == taken);
      return said;
   };
   constexpr std::uint32_t engineStack = 16 * 1024 * 1024;
   auto                    stack       = [](std::uint32_t bytes)
   { return [=](WasmConfigRow& row) { row.vmOptions.max_stack_bytes = bytes; }; };
   auto memories = [](std::uint32_t count)
   { return [=](WasmConfigRow& row) { row.numExecutionMemories = count; }; };
   auto maxPages = [](std::uint32_t count)
   { return [=](WasmConfigRow& row) { row.vmOptions.max_pages = count; }; };

   // (a chain's own limits pass)
   CHECK(under([](WasmConfigRow&) {}) == taken);
   // B2a
   CHECK(under(stack(engineStack)) == taken);
   CHECK(under(stack(engineStack + 1)) == Said{stackSetting, causeNode});
   CHECK(under(stack(0xffff'ffffu)) == Said{stackSetting, causeNode});
   // B2b
   CHECK(under(memories(1)) == taken);
   CHECK(under(memories(0)) == Said{noRoom, causeNode});
   // B2c
   CHECK(under(maxPages(65536)) == taken);
   CHECK(under(maxPages(65537)) == Said{pages, causeCode});
   // B2d: the stack the entry of a claim's code costs at the least
   CHECK(under(stack(48)) == taken);
   CHECK(under(stack(47)) == Said{stackOverflow, causeStack});
   CHECK(under(stack(0)) == Said{stackOverflow, causeStack});

   // THEIR ORDER. B2 before all four:
   auto all = [&](WasmConfigRow& row)
   {
      row.vmOptions.max_stack_bytes = engineStack + 1;
      row.numExecutionMemories      = 0;
      row.vmOptions.max_pages       = 65537;
   };
   CHECK(under(all, false) == Said{underSetup, causeGas});
   // B2a before B2b and B2c
   CHECK(under(all) == Said{stackSetting, causeNode});
   // B2b before B2c and B2d
   CHECK(under(
             [&](WasmConfigRow& row)
             {
                row.numExecutionMemories      = 0;
                row.vmOptions.max_pages       = 65537;
                row.vmOptions.max_stack_bytes = 47;
             }) == Said{noRoom, causeNode});
   // B2c before B2d
   CHECK(under(
             [&](WasmConfigRow& row)
             {
                row.vmOptions.max_pages       = 65537;
                row.vmOptions.max_stack_bytes = 47;
             }) == Said{pages, causeCode});
}

TEST_CASE("The node's pre-check is asked once, after the checks before a run and before a claim")
{
   AState state;

   SECTION("asked, and then the first claim is looked at")
   {
      // A claim within its budget that names no code: everything before
      // a run lets it by, the question is asked, and the run of the claim
      // refuses it (V1), with the action of the claim in the trace.
      const auto checked = checkOf(state, made(held, one(), {none}));
      CHECK(checked.asked == 1);
      CHECK(checked.thrown.words == namesNoCode);
      CHECK(checked.traced.words == namesNoCode);
      CHECK(checked.actions == 1);
      // (and code the chain does not hold: V3)
      const auto other = checkOf(state, made(held, one(), {neverStored()}));
      CHECK(other.asked == 1);
      CHECK(other.thrown.words == codeNotHeld);
      CHECK(other.traced.words == codeNotHeld);
   }

   SECTION("asked once for a transaction of two claims, whatever tokens it is answered")
   {
      // The node's own pre-check left the token of each claim's run on
      // this state. NOT YET A TOKEN THAT STANDS FOR A RUN: a claim taken
      // by a token is held to the budget by what its run used, and this
      // program remembers no run (doc/consensus/cpp-follows.md). So each
      // claim is run, and the transaction is accepted with the whole gas
      // it states.
      const auto runs   = 2 * claim_gas::page(claim_gas::defaultSetup) + 12'345;
      const auto budget = budgetOf(2 * claim_gas::defaultSetup + runs);
      const auto trx =
          made(held, budget, {state.holdCode(accepting(1)), state.holdCode(accepting(2))});
      const auto both = preCheckOf(state, trx).tokens;
      REQUIRE(both.size() == 2);
      REQUIRE(both[0] != both[1]);
      const auto taken2 = checkOf(state, trx, [&] { return both; });
      CHECK(taken2.asked == 1);
      CHECK(taken2.thrown == taken);
      CHECK(taken2.traced == taken);
      CHECK(taken2.actions == 2);
      CHECK(taken2.answer.id == sha256(trx.transaction.data(), trx.transaction.size()));
      CHECK(taken2.answer.budget == budget);
      CHECK(taken2.answer.gas == claim_gas::gas(claim_gas::defaultLimit, budget));
      CHECK(taken2.answer.gas >= 2 * claim_gas::defaultSetup + runs);
      CHECK(taken2.answer.runs.size() == 2);
      // A token for the first claim alone (an answer shorter than the
      // claims is zeros for the rest): the same
      const auto first = checkOf(state, trx, [&] { return std::vector{both[0]}; });
      CHECK(first.asked == 1);
      CHECK(first.thrown == taken);
      CHECK(first.actions == 2);
      CHECK(first.answer.runs == taken2.answer.runs);
   }

   SECTION("a failure of the question is the node's own")
   {
      // It leaves the check as it was thrown: no trace of a refusal is
      // made, and no claim was looked at.
      const auto failed = checkOf(state, made(held, one(), {none}), []() -> std::vector<Checksum256>
                                  { throw std::runtime_error("the node's store failed"); });
      CHECK(failed.asked == 1);
      CHECK(failed.thrown.words == "the node's store failed");
      CHECK(failed.traced == taken);
      CHECK(failed.actions == 0);
   }

   SECTION("not asked of a transaction with no claim")
   {
      const auto checked = checkOf(state, made(unheld, 0, {}));
      CHECK(checked.asked == 0);
      CHECK(checked.thrown == taken);
   }
}

TEST_CASE("A node's own pre-check of a pushed transaction asks the same, in the same order")
{
   AState state;
   // What the check a `verifyTransaction` row asks for leaves of a packed
   // transaction: the trace's words, its tokens, how many claims it ran
   struct Pushed
   {
      Said        traced;
      std::size_t tokens = 0;
      std::size_t runs   = 0;
   };
   auto pushed = [&](std::span<const char> packed)
   {
      TransactionTrace trace;
      const auto       left = state.block->checkPushed(packed, std::nullopt, true, trace);
      return Pushed{saidOf(trace), left.tokens.size(), left.runs};
   };
   auto pushedTrx = [&](const SignedTransaction& trx)
   {
      const auto packed = psio::to_pssz(trx);
      return pushed(packed);
   };
   const auto code = neverStored();

   // B1, B2, B0 and B0a, and B0 before B0a (the pre-check asked the count
   // itself, first)
   auto refusedBefore = [&](const SignedTransaction& trx, const Said& expected)
   {
      const auto left = pushedTrx(trx);
      CHECK(left.traced == expected);
      CHECK(left.tokens == 0);
      CHECK(left.runs == 0);
   };
   refusedBefore(made(held, 1, {}), {noClaim, causeGas});
   refusedBefore(made(held, 0, {code}), {underSetup, causeGas});
   refusedBefore(made(unheld, one(), {code}), {blockNotHeld, causeNode});
   refusedBefore(made(held, one(), {code}, 0), {sizes, causeNode});
   refusedBefore(made(unheld, one(), {code}, 0), {blockNotHeld, causeNode});
   refusedBefore(made(unheld, 0, {}, 1), {blockNotHeld, causeNode});

   // With no claim and the budget 0: accepted, nothing run, no token
   const auto nothing = pushedTrx(made(unheld, 0, {}));
   CHECK(nothing.traced == taken);
   CHECK(nothing.tokens == 0);
   CHECK(nothing.runs == 0);

   // A claim within its budget is run, and where its run refuses the
   // transaction has no token
   const auto run = pushedTrx(made(held, one(), {none}));
   CHECK(run.traced.words == namesNoCode);
   CHECK(run.tokens == 0);
   CHECK(run.runs == 1);

   // Bytes that are no transaction
   const std::vector<char> junk{'n', 'o', 't', ' ', 'o', 'n', 'e'};
   const auto              refused = pushed(junk);
   REQUIRE(refused.traced.words.has_value());
   CHECK(refused.traced.words->starts_with("invalid transaction: "));
   CHECK(refused.runs == 0);
}

// WHAT A TOKEN IS MADE OVER, AND WHAT A CHECK THAT IS HANDED ONE ASKS
// (doc/consensus/claims-build.md, 3.2 and 4.5; the Rust node's
// BlockContext::remembered_run). A node's own pre-check of a pushed
// transaction leaves a token for each claim whose run accepted. The
// pre-check was made on the state of ITS moment. The check is made on the
// state of the block, which is a later one: code that was held may be held
// no longer, and the limits for proofs may be others. So the token is made
// over the hash the claim names, as the state holds it, and over that
// state's limits for proofs; and what the run of a claim asks first (V1,
// V3) is asked whatever token came.
//
// NOT YET: A TOKEN THAT STANDS FOR A RUN. A claim's run is counted, and a
// claim taken by a token is held to the budget by what its run used, which
// only a process that remembers the run knows. This program remembers no
// run yet (doc/consensus/cpp-follows.md), so a check that is handed a
// token RUNS THE CLAIM ALL THE SAME, on every state of these rows: the
// same verdict as a node that was handed none.
//
// Every token here is one this program's own pre-check made, of code that
// is run: nothing of the token's form is written in this test.
TEST_CASE(
    "A check that is handed the token of a pre-check asks the state first, and runs the claim")
{
   const auto code   = accepting(1);
   const auto budget = ran();
   // The state of the pre-check: it holds the code, under the limits for
   // proofs of a chain that has written none
   AState     found;
   const auto hash = found.holdCode(code);
   const auto trx  = made(held, budget, {hash});
   const auto pre  = preCheckOf(found, trx);
   REQUIRE(pre.traced == taken);
   REQUIRE(pre.runs == 1);
   REQUIRE(pre.tokens.size() == 1);
   REQUIRE(pre.tokens[0] != none);
   const auto with = [&] { return pre.tokens; };

   SECTION("nothing changed: the claim is run all the same, and its run accepts")
   {
      // On the state of the pre-check, and on another that holds the same
      const auto here = checkOf(found, trx, with);
      CHECK(here.thrown == taken);
      CHECK(here.actions == 1);
      AState same;
      REQUIRE(same.holdCode(code) == hash);
      const auto there = checkOf(same, trx, with);
      CHECK(there.thrown == taken);
      CHECK(there.traced == taken);
      CHECK(there.asked == 1);
      CHECK(there.actions == 1);
      CHECK(there.answer.budget == budget);
      // (and with no token: the same run, and the same answer)
      const auto run = checkOf(same, trx);
      CHECK(run.thrown == taken);
      CHECK(run.actions == 1);
      REQUIRE(run.answer.runs.size() == 1);
      CHECK(there.answer.runs == run.answer.runs);
      CHECK(there.answer.gas == run.answer.gas);
   }

   SECTION("the code is held no longer: refused in the claim's words, with the token and without")
   {
      AState     later;
      const auto without = checkOf(later, trx);
      CHECK(without.thrown == Said{codeNotHeld, causeCode});
      CHECK(without.actions == 1);
      const auto handed = checkOf(later, trx, with);
      CHECK(handed.thrown == Said{codeNotHeld, causeCode});
      CHECK(handed.traced == Said{codeNotHeld, causeCode});
      CHECK(handed.asked == 1);
      // (with a token the state is asked for the code before anything is
      // compared and before any run: the trace has no action of a claim)
      CHECK(handed.actions == 0);
      // (this state holds other code, and not the claim's)
      later.holdCode(accepting(2));
      CHECK(checkOf(later, trx, with).thrown == Said{codeNotHeld, causeCode});
   }

   SECTION("what a token hangs on is made from the state it is asked of")
   {
      // Of the state of the pre-check, for a run that made no call and for
      // one that made one
      const auto here = found.block->claimRunContext(hash, false);
      REQUIRE(here.has_value());
      CHECK(found.block->claimRunContext(hash, true).has_value());
      CHECK(found.block->claimRunContext(hash, true) != here);
      // None for a claim that names no code, and none for code the state
      // does not hold
      CHECK(found.block->claimRunContext(Checksum256{}, false) == std::nullopt);
      AState other;
      CHECK(other.block->claimRunContext(hash, false) == std::nullopt);
      // The same on a state that holds the same, and another for other
      // code that state holds
      const auto second = other.holdCode(accepting(2));
      REQUIRE(other.holdCode(code) == hash);
      CHECK(other.block->claimRunContext(hash, false) == here);
      REQUIRE(other.block->claimRunContext(second, false).has_value());
      CHECK(other.block->claimRunContext(second, false) != here);
      // The limits for proofs as the state stores them: a row that says
      // what a chain with no row is held to is a row all the same
      AState stated;
      REQUIRE(stated.holdCode(code) == hash);
      stated.holdLimits(WasmConfigRow::defaultFor(proofWasmConfigTable));
      const auto ofStated = stated.block->claimRunContext(hash, false);
      REQUIRE(ofStated.has_value());
      CHECK(ofStated != here);
      AState changed;
      REQUIRE(changed.holdCode(code) == hash);
      auto limits                = WasmConfigRow::defaultFor(proofWasmConfigTable);
      limits.vmOptions.max_pages = 3;
      changed.holdLimits(limits);
      const auto ofChanged = changed.block->claimRunContext(hash, false);
      REQUIRE(ofChanged.has_value());
      CHECK(ofChanged != here);
      CHECK(ofChanged != ofStated);
   }

   SECTION("limits for proofs under what the run needs: the claim is run again, and refused")
   {
      // The code's memory is one page, and these limits allow none
      AState later;
      REQUIRE(later.holdCode(code) == hash);
      auto limits                = WasmConfigRow::defaultFor(proofWasmConfigTable);
      limits.vmOptions.max_pages = 0;
      later.holdLimits(limits);
      const auto without = checkOf(later, trx);
      REQUIRE(without.thrown.words.has_value());
      CHECK(without.actions == 1);
      const auto handed = checkOf(later, trx, with);
      CHECK(handed.thrown == without.thrown);
      CHECK(handed.traced == without.thrown);
      CHECK(handed.actions == 1);
   }

   SECTION("a token of a state with other limits for proofs: the claim is run")
   {
      // Limits the run passes under too: the token is of another state all
      // the same, and the code is run
      AState later;
      REQUIRE(later.holdCode(code) == hash);
      auto limits = WasmConfigRow::defaultFor(proofWasmConfigTable);
      REQUIRE(limits.vmOptions.max_pages != 3);
      limits.vmOptions.max_pages = 3;
      later.holdLimits(limits);
      const auto handed = checkOf(later, trx, with);
      CHECK(handed.thrown == taken);
      CHECK(handed.actions == 1);
      // (the pre-check of that state leaves another token; handed that
      // one, the claim is run too)
      const auto again = preCheckOf(later, trx);
      REQUIRE(again.tokens.size() == 1);
      CHECK(again.tokens[0] != pre.tokens[0]);
      const auto its = checkOf(later, trx, [&] { return again.tokens; });
      CHECK(its.thrown == taken);
      CHECK(its.actions == 1);
   }

   SECTION("the tokens of two claims, in their order, swapped, and of another transaction: run")
   {
      // Two claims of one transaction that name two codes the state holds
      AState     state;
      const auto first  = state.holdCode(code);
      const auto second = state.holdCode(accepting(2));
      REQUIRE(first != second);
      const auto two =
          made(held, budgetOf(2 * claim_gas::defaultSetup + 1'000'000), {first, second});
      const auto both = preCheckOf(state, two);
      REQUIRE(both.traced == taken);
      REQUIRE(both.tokens.size() == 2);
      CHECK(both.runs == 2);
      CHECK(both.tokens[0] != both.tokens[1]);
      CHECK(checkOf(state, two, [&] { return both.tokens; }).actions == 2);
      const auto swapped = std::vector{both.tokens[1], both.tokens[0]};
      Logged     said;
      const auto runBoth = checkOf(state, two, [&] { return swapped; });
      CHECK(runBoth.thrown == taken);
      CHECK(runBoth.actions == 2);
      // (with nothing said of a token in the node's log: no token of a
      // counted run is compared)
      CHECK(said.times(notThisStates) == 0);
      // (the token of the one claim's transaction is no token of this one)
      const auto other = checkOf(state, two, with);
      CHECK(other.thrown == taken);
      CHECK(other.actions == 2);
   }

   SECTION("a run that made a call leaves a token no check takes: the claim is run")
   {
      // The claim's code calls other code by its hash and accepts. What
      // such a run comes to hangs on the called code too, as the state of
      // the check holds it, and this program keeps nothing of what a run
      // called: so its token stands for no run.
      AState     state;
      const auto asked  = state.holdCode(accepting(3));
      const auto asking = state.holdCode(calling(asked, 4));
      const auto asks   = made(held, budget, {asking});
      const auto its    = preCheckOf(state, asks);
      REQUIRE(its.traced == taken);
      REQUIRE(its.runs == 1);
      REQUIRE(its.tokens.size() == 1);
      Logged     said;
      const auto here = checkOf(state, asks, [&] { return its.tokens; });
      CHECK(here.thrown == taken);
      CHECK(here.actions == 1);
      // (with nothing said of the token: it is the token of a run, which
      // no check takes, and neither out-dated nor invalid)
      CHECK(said.times(notThisStates) == 0);
      // A state that holds the claim's code and not the code it calls:
      // the run is refused there, with that token as without
      AState later;
      REQUIRE(later.holdCode(calling(asked, 4)) == asking);
      const auto without = checkOf(later, asks);
      REQUIRE(without.thrown.words.has_value());
      CHECK(without.actions == 1);
      const auto handed = checkOf(later, asks, [&] { return its.tokens; });
      CHECK(handed.thrown == without.thrown);
      CHECK(handed.actions == 1);
   }
}

// HOW THE TOKENS REACH A CHECK (4.5): a service of the node answers
// `preverifyTransaction` with what the continuation of the node's own
// pre-check was handed, as it got it: the tokens of all the claims of the
// transaction as one string, in ONE entry. So an entry is the tokens of
// the claims it holds, 32 bytes each, and the entries follow each other;
// one that is none, or whose bytes are no whole number of tokens, stands
// for one claim with no token (zeros). The cases of the Rust node's test
// (a_pushed_transactions_pre_check_is_held_to_the_budget_it_states,
// rust/node/psinode-native/tests/native_functions.rs) and four more.
TEST_CASE("An entry of the pre-check's answer is the tokens of the claims it holds")
{
   AState                state;
   constexpr std::size_t claims = 8;
   const auto            trx = made(held, one(), std::vector<Checksum256>(claims, neverStored()));
   // Eight tokens, as bytes: the reading is of bytes
   std::vector<Checksum256> tokens(claims);
   std::vector<char>        string;
   for (std::size_t i = 0; i < claims; ++i)
   {
      tokens[i].fill(static_cast<std::uint8_t>(0xa0 + i));
      tokens[i][31] = static_cast<std::uint8_t>(i);
      string.insert(string.end(), tokens[i].begin(), tokens[i].end());
   }
   const auto part = [&](std::size_t from, std::size_t to)
   { return std::optional{RunToken{string.begin() + from, string.begin() + to}}; };
   using Entries = std::vector<std::optional<RunToken>>;
   using Answer  = std::optional<Entries>;
   // What the node reads where its service answers `answer`
   const auto handed = [&](const Answer& answer)
   {
      const auto          packed = psio::to_pssz(answer);
      const AccountNumber service{"x-tokens"};
      const auto          byHash =
          codeRowOfModule(moduleOf({packed.begin(), packed.end()}, std::nullopt, 0), 0, 0);
      const CodeRow   code{.codeNum = service, .flags = 0, .codeHash = byHash.codeHash};
      const NotifyRow asked{
          .type    = NotifyType::preverifyTransaction,
          .actions = {Action{.service = service, .method = MethodNumber{"tokens"}}}};
      auto& writer = *state.block->writer;
      auto& shared = state.system->sharedDatabase;
      shared.kvPutSubjective(writer, DbId::nativeSubjective, psio::to_key(code.key()),
                             psio::to_pssz(code));
      shared.kvPutSubjective(writer, DbId::nativeSubjective, psio::to_key(byHash.key()),
                             psio::to_pssz(byHash));
      shared.kvPutSubjective(writer, DbId::nativeSubjective, psio::to_key(asked.key()),
                             psio::to_pssz(asked));
      return state.block->callPreverify(trx);
   };
   const std::vector<Checksum256> zeros(claims);

   // The one string of the transaction's check, in one entry: the eight
   CHECK(handed(Entries{part(0, 8 * 32)}) == tokens);
   // Entries follow each other; one that is none, or whose bytes are no
   // tokens, stands for one claim
   auto some = tokens;
   some[3] = some[5] = Checksum256{};
   CHECK(handed(Entries{part(0, 3 * 32), std::nullopt, part(4 * 32, 5 * 32),
                        part(5 * 32, 5 * 32 + 31), part(6 * 32, 8 * 32)}) == some);
   // An entry for each claim, as a row of its own left them
   {
      Entries each;
      for (std::size_t i = 0; i < claims; ++i)
         each.push_back(part(i * 32, (i + 1) * 32));
      CHECK(handed(each) == tokens);
   }
   // An entry of no byte stands for one claim
   {
      auto shifted = zeros;
      std::copy(tokens.begin(), tokens.begin() + 7, shifted.begin() + 1);
      CHECK(handed(Entries{std::optional{RunToken{}}, part(0, 7 * 32)}) == shifted);
   }
   // An answer shorter than the claims: no token for the rest. One that
   // is longer: what is past the last claim is not read
   {
      auto first = zeros;
      first[0]   = tokens[0];
      first[1]   = tokens[1];
      CHECK(handed(Entries{part(0, 2 * 32)}) == first);
      auto longer = string;
      longer.insert(longer.end(), 64, 'x');
      CHECK(handed(Entries{std::optional{RunToken{longer.begin(), longer.end()}}}) == tokens);
      CHECK(handed(Entries{part(0, 8 * 32), part(0, 32)}) == tokens);
   }
   // No answer, and an answer with no entry: no token
   CHECK(handed(std::nullopt) == zeros);
   CHECK(handed(Entries{}) == zeros);
}

TEST_CASE("The vectors' cases of a budget, as far as no run decides them")
{
   const auto        file          = vectors();
   const std::string refusedPrefix = "refused: ";
   int               refusedBefore = 0, withNoClaim = 0, letBy = 0;
   for (const auto& c : file["budget"].GetArray())
   {
      INFO(text(c["name"]));
      const claim_gas::Pair pair{.limit = n64(c["limit"]), .setup = n64(c["setup"])};
      REQUIRE(n32(c["claimBudget"]) <= 0xffff);
      const auto        budget  = static_cast<std::uint16_t>(n32(c["claimBudget"]));
      const std::size_t claims  = c["used"].Size();
      const auto        outcome = text(c["outcome"]);
      // (the gas the pattern states under the case's pair)
      CHECK(claim_gas::gas(pair.limit, budget) == n64(c["gas"]));

      // A state whose pair is the case's from the block the transaction
      // names on, and a transaction with a claim for each run of the case
      AState state;
      state.holdPair(ClaimGasRow{.limit         = pair.limit,
                                 .setup         = pair.setup,
                                 .previousLimit = claim_gas::defaultLimit,
                                 .previousSetup = claim_gas::defaultSetup,
                                 .changeBlock   = heldNumber});
      const auto trx =
          made(held, budget, std::vector<Checksum256>(claims, state.holdCode(accepting(1))));
      BlockContext::BeforeRuns found;
      const auto               said = state.before(trx, claims, &found);

      if (outcome == refusedPrefix + underSetup || outcome == refusedPrefix + noClaim)
      {
         // Refused for its budget alone, in the file's words, and through
         // the check with nothing asked and no claim looked at
         CHECK(said == Said{outcome.substr(refusedPrefix.size()), causeGas});
         const auto checked = checkOf(state, trx);
         CHECK(checked.thrown == said);
         CHECK(checked.traced == said);
         CHECK(checked.asked == 0);
         CHECK(checked.actions == 0);
         ++refusedBefore;
      }
      else if (claims == 0)
      {
         CHECK(outcome == "accepted");
         CHECK(said == taken);
         CHECK(found.noClaim);
         const auto checked = checkOf(state, trx);
         CHECK(checked.thrown == taken);
         CHECK(checked.asked == 0);
         CHECK(checked.answer.gas == n64(c["billed"]));
         CHECK(checked.answer.budget == budget);
         ++withNoClaim;
      }
      else
      {
         // WHAT ITS RUNS USED DECIDES THE REST (B3 and B4): all that is
         // asked before a run lets the transaction by, under the case's
         // pair, with what the budget leaves its runs. The outcome is
         // ClaimBudgetTests', where each claim's code uses what the case
         // says its run used.
         CHECK(said == taken);
         CHECK(!found.noClaim);
         CHECK(found.pair == pair);
         CHECK(found.budget == budget);
         CHECK(found.limit == n64(c["gas"]) - claims * pair.setup);
         const bool byARun = outcome == "accepted" ||
                             outcome == "refused: a run is over the budget" ||
                             outcome == "refused: the runs together are over the budget";
         CHECK(byARun);
         ++letBy;
      }
   }
   // (the file's cases by what decides them: a count that changes with
   // the file)
   CHECK(refusedBefore == 4);
   CHECK(withNoClaim == 1);
   CHECK(letBy == 10);
}

TEST_CASE("The vectors' pair in force at the block a transaction names")
{
   const auto file  = vectors();
   int        named = 0, unnamed = 0;
   for (const auto& c : file["inForce"].GetArray())
   {
      INFO(text(c["record"]));
      // (the pair where no block is named: a transaction names one)
      if (c["namedBlock"].IsNull())
      {
         ++unnamed;
         continue;
      }
      const auto number = n32(c["namedBlock"]);
      INFO("named: " << number);
      AState state;
      state.holdPair(ClaimGasRow{.limit         = n64(c["limit"]),
                                 .setup         = n64(c["setup"]),
                                 .previousLimit = n64(c["previousLimit"]),
                                 .previousSetup = n64(c["previousSetup"]),
                                 .changeBlock   = n32(c["changeBlock"])});
      constexpr std::uint8_t slot = 40;
      state.holdBlock(slot, number);
      // A transaction with one claim that states the whole of whatever
      // limit is in force
      BlockContext::BeforeRuns found;
      REQUIRE(state.before(made(slot, 0xffff, {neverStored()}), 1, &found) == taken);
      const claim_gas::Pair expected{.limit = n64(c["limitInForce"]),
                                     .setup = n64(c["setupInForce"])};
      CHECK(found.pair == expected);
      CHECK(found.limit == expected.limit - expected.setup);
      ++named;
   }
   CHECK(named == 9);
   CHECK(unnamed == 3);
}

// WHAT A CLAIM'S RUN MAY NOT ASK, THE THREE SECTION CALLS (the builders'
// text, 3.2: the row of the table that is new with it; the Rust node's
// no_sections_in_verify). Verify code of either kind opens, commits and
// aborts no section of the node's own data. The calls read no row, since
// such code can open no database of them, but they touch the state of the
// node's own data, which no check of a proof may hang on. THE REFUSAL
// HANGS ON THE MODE ALONE: the same code, run as an ordinary action of a
// service, is answered as it always was.
TEST_CASE("A claim's run is refused the three section calls, and no other run is")
{
   using enum SectionCall;
   const Said refused{noSections, causeRefused};
   struct Row
   {
      std::string              name;
      std::vector<SectionCall> calls;
      // (what the same code is told as an ordinary action of a service)
      Said asAnAction;
   };
   const std::vector<Row> rows = {
       {"checkoutSubjective", {checkout}, taken},
       {"commitSubjective", {commit}, {commitNeedsOne, causeRefused}},
       {"abortSubjective", {abort}, {abortNeedsOne, causeRefused}},
       {"a section opened and committed", {checkout, commit}, taken},
       {"a section opened and aborted", {checkout, abort}, taken},
   };
   unsigned char mark = 0;
   for (const auto& row : rows)
   {
      INFO(row.name);
      const auto module = sectionCalls(row.calls, ++mark);
      {
         // The code a transaction's claim names by its hash: at the one
         // check, and at this node's own pre-check, which leaves no token
         AState     state;
         const auto hash    = state.holdCode(module);
         const auto trx     = made(held, ran(), {hash});
         const auto checked = checkOf(state, trx);
         CHECK(checked.thrown == refused);
         CHECK(checked.actions == 1);
         const auto pre = preCheckOf(state, trx);
         CHECK(pre.traced == refused);
         CHECK(pre.runs == 1);
         CHECK(pre.tokens.empty());
      }
      {
         // A listed verify service, as at a block's signature
         AState     state;
         const auto hash = state.holdCode(module);
         CHECK(listedOf(state, hash) == refused);
      }
      {
         // The same code as an ordinary action of a service: answered
         AState     state;
         const auto hash = state.holdCode(module);
         CHECK(actionOf(state, hash) == row.asAnAction);
      }
   }
   // (and the code of these cases is run at all: with no section call it
   // accepts, in each of the three runs)
   {
      const auto module = sectionCalls({}, ++mark);
      AState     state;
      const auto hash = state.holdCode(module);
      CHECK(checkOf(state, made(held, ran(), {hash})).thrown == taken);
      CHECK(listedOf(state, hash) == taken);
      CHECK(actionOf(state, hash) == taken);
   }
}
