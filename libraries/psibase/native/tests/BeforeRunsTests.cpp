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
//    leaves its runs. What a run used decides the rest (B3 and B4), which
//    this node does not count yet: those outcomes are held nowhere here.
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
#include <catch2/catch_test_macros.hpp>

#include <charconv>
#include <cstdint>
#include <fstream>
#include <functional>
#include <iterator>
#include <memory>
#include <optional>
#include <ostream>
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

   // The node's cause codes (doc/consensus/host-api.json, `causes`)
   constexpr int causeStack = 2;
   constexpr int causeGas   = 6;
   constexpr int causeCode  = 10;
   constexpr int causeNode  = 12;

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

   // The token of the run of claim `i` of `trx` on a state (the envelope
   // BlockContext.cpp hashes; PsizamTests has the same)
   struct TokenOfRun
   {
      bool        success;
      RunMode     mode;
      Action      action;
      Checksum256 context;
      PSIO_REFLECT(TokenOfRun, success, mode, action, context)
   };
   Checksum256 tokenOf(AState& state, const SignedTransaction& trx, std::size_t i)
   {
      const auto id = sha256(trx.transaction.data(), trx.transaction.size());
      return sha256(TokenOfRun{true, RunMode::verify,
                               makeVerifyByHash(trx, state.block->signedHashOf(trx, id), i),
                               state.block->getVerifyContextId()});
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

   SECTION("asked once for a transaction of two claims, and a token stands for its run")
   {
      // The pre-check left the token of each claim's run on this state:
      // no code is looked for, and the transaction is accepted with the
      // whole gas it states.
      const auto budget = budgetOf(2 * claim_gas::defaultSetup + 12'345);
      const auto trx    = made(held, budget, {neverStored(), neverStoredEither()});
      const auto both   = std::vector{tokenOf(state, trx, 0), tokenOf(state, trx, 1)};
      REQUIRE(both[0] != both[1]);
      const auto taken2 = checkOf(state, trx, [&] { return both; });
      CHECK(taken2.asked == 1);
      CHECK(taken2.thrown == taken);
      CHECK(taken2.traced == taken);
      CHECK(taken2.actions == 0);
      CHECK(taken2.answer.id == sha256(trx.transaction.data(), trx.transaction.size()));
      CHECK(taken2.answer.budget == budget);
      CHECK(taken2.answer.gas == claim_gas::gas(claim_gas::defaultLimit, budget));
      CHECK(taken2.answer.gas >= 2 * claim_gas::defaultSetup + 12'345);
      // A token for the first claim alone: the second claim is run (an
      // answer shorter than the claims is zeros for the rest)
      const auto first = checkOf(state, trx, [&] { return std::vector{both[0]}; });
      CHECK(first.asked == 1);
      CHECK(first.thrown.words == codeNotHeld);
      CHECK(first.actions == 1);
      // A token of another run stands for nothing: the first claim is
      // run
      const auto swapped = checkOf(state, trx, [&] { return std::vector{both[1], both[0]}; });
      CHECK(swapped.asked == 1);
      CHECK(swapped.thrown.words == codeNotHeld);
      CHECK(swapped.actions == 1);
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
      const auto trx = made(held, budget, std::vector<Checksum256>(claims, neverStored()));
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
         // WHAT ITS RUNS USED DECIDES THE REST (B3 and B4), and this node
         // does not count a run yet: all that is asked before a run lets
         // the transaction by, under the case's pair, with what the budget
         // leaves its runs.
         CHECK(said == taken);
         CHECK(!found.noClaim);
         CHECK(found.pair == pair);
         CHECK(found.budget == budget);
         CHECK(found.limit == n64(c["gas"]) - claims * pair.setup);
         if (outcome == "accepted")
         {
            // With the token of each run for the run, the check answers
            // what the file says the sender is billed
            std::vector<Checksum256> tokens;
            for (std::size_t i = 0; i < claims; ++i)
               tokens.push_back(tokenOf(state, trx, i));
            const auto checked = checkOf(state, trx, [&] { return tokens; });
            CHECK(checked.thrown == taken);
            CHECK(checked.asked == 1);
            CHECK(checked.actions == 0);
            CHECK(checked.answer.gas == n64(c["billed"]));
            CHECK(checked.answer.budget == budget);
         }
         else
         {
            const bool byARun = outcome == "refused: a run is over the budget" ||
                                outcome == "refused: the runs together are over the budget";
            CHECK(byARun);
         }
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
