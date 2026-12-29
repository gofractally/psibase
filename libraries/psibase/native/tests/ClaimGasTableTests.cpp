// THE CLAIM GAS RECORD'S ROW IN THE NODE (native table 32 of `native`,
// doc/consensus/claims-build.md, 4.2; NativeFunctions.hpp).
//
// 1. A put of the row, by the cases of the vector file (`table.puts` of
//    doc/consensus/vectors/claim-gas.json) through the one function a put
//    of the row calls (verifyClaimGasPut): the row there, the number of
//    the block, the key and the value, and what the put ends with (G1 to
//    G5). No test chain reaches 1,048,576 blocks: the cases at the reach
//    are held here. Then the file's `change` cases, each as a put.
// 2. A service's put and its removal, through the host functions kvPut,
//    kvRemove and kvRemoveRange in a block: the put is held to the rule
//    with the block's own number, whether or not its condition holds; the
//    row is never removed, by its key or in a range.
// 3. G6: a put that changes the pair is held to the proofs of the
//    transaction that makes it (ProofsOf), by the cases of
//    `table.changedBy`.
// 4. A row in a state delta, by the cases of `table.rows`: its form and
//    its key, and never its removal. What a delta brought is the record
//    the node reads (claimGasRecord).
//
// The Rust node's tests of the same, over the same file:
// a_put_of_the_claim_gas_row_is_as_the_vectors_say,
// a_put_of_the_claim_gas_row_is_checked_whether_or_not_its_condition_holds
// and the_claim_gas_record_is_not_removed
// (rust/node/psinode-native/tests/native_functions.rs), and
// a_claim_gas_row_in_a_delta_is_held_to_its_form_and_its_key
// (rust/node/psinode-native/tests/state_deltas.rs).
#include <psibase/ActionContext.hpp>
#include <psibase/BlockContext.hpp>
#include <psibase/ExecutionContext.hpp>
#include <psibase/NativeFunctions.hpp>
#include <psibase/SystemContext.hpp>
#include <psibase/TransactionContext.hpp>
#include <psibase/claims.hpp>
#include <psibase/nativeTables.hpp>
#include <psibase/stateDelta.hpp>

#include <psio/key.hpp>

#include <rapidjson/document.h>
#include <catch2/catch_test_macros.hpp>

#include <charconv>
#include <cstdint>
#include <fstream>
#include <functional>
#include <iterator>
#include <map>
#include <optional>
#include <ostream>
#include <set>
#include <string>
#include <string_view>
#include <vector>

#include "HostOfATest.hpp"

using namespace psibase;

namespace
{
   using Json  = rapidjson::Value;
   using Bytes = std::vector<char>;

   // What something was refused with, or nothing (it was taken)
   struct Words
   {
      std::optional<std::string> said;
      Words() = default;
      Words(std::string words) : said{std::move(words)} {}
      explicit             operator bool() const { return said.has_value(); }
      const std::string&   operator*() const { return *said; }
      friend bool          operator==(const Words&, const Words&) = default;
      friend std::ostream& operator<<(std::ostream& os, const Words& words)
      {
         return os << (words ? "refused: " + *words : std::string{"taken"});
      }
   };

   rapidjson::Document vectors()
   {
      std::ifstream in{PSIBASE_CLAIM_GAS_VECTORS, std::ios::binary};
      REQUIRE(in.good());
      const std::string   text{std::istreambuf_iterator<char>{in}, {}};
      rapidjson::Document file;
      file.Parse(text.data(), text.size());
      REQUIRE(!file.HasParseError());
      REQUIRE(file.IsObject());
      REQUIRE(file.HasMember("table"));
      return file;
   }

   std::string_view text(const Json& v)
   {
      REQUIRE(v.IsString());
      return {v.GetString(), v.GetStringLength()};
   }

   // Lower-case hex
   Bytes unhex(const Json& v)
   {
      const auto hex = text(v);
      REQUIRE(hex.size() % 2 == 0);
      const auto digit = [](char c) -> unsigned
      {
         const bool known = (c >= '0' && c <= '9') || (c >= 'a' && c <= 'f');
         REQUIRE(known);
         return c <= '9' ? c - '0' : c - 'a' + 10;
      };
      Bytes out;
      for (std::size_t i = 0; i + 1 < hex.size(); i += 2)
         out.push_back(static_cast<char>(digit(hex[i]) << 4 | digit(hex[i + 1])));
      return out;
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

   claim_gas::Pair pairOf(const Json& v)
   {
      return {.limit = n64(v["limit"]), .setup = n64(v["setup"])};
   }

   // What a case of the file says its put ends with: nothing, or the
   // words of the refusal
   Words stated(const Json& c)
   {
      const auto outcome = text(c["outcome"]);
      REQUIRE((outcome == "accepted" || outcome == "refused"));
      if (outcome == "accepted")
         return {};
      return std::string{text(c["why"])};
   }

   // What `f` fails with, or nothing
   Words failure(const std::function<void()>& f)
   {
      try
      {
         f();
      }
      catch (const std::exception& e)
      {
         return std::string{e.what()};
      }
      return {};
   }

   Bytes rowOf(const claim_gas::Record& record)
   {
      return psio::to_pssz(ClaimGasRow{.limit         = record.current.limit,
                                       .setup         = record.current.setup,
                                       .previousLimit = record.previous.limit,
                                       .previousSetup = record.previous.setup,
                                       .changeBlock   = record.changeBlock});
   }

   Bytes theKey()
   {
      const auto key = psio::to_key(ClaimGasRow::key());
      return Bytes(key.begin(), key.end());
   }

   SharedDatabase temporaryDatabase()
   {
      return SharedDatabase{
          {}, {1 << 26, 1 << 26, 1 << 26, 1 << 26}, psibase::storage::open_mode::temporary};
   }

   // A block that is being built, and a privileged service that writes
   // `native` in it through the host functions. The block has the number
   // the test gives it: the rule reads that number and nothing else of
   // the block.
   struct ABlock
   {
      SharedDatabase                 database = temporaryDatabase();
      SharedState                    shared{database, WasmCache{4}};
      std::unique_ptr<SystemContext> system = shared.getSystemContext();
      std::optional<BlockContext>    block;
      AccountNumber                  service{"setter"};

      ABlock()
      {
         ExecutionContext::registerHostFunctions();
         block.emplace(*system, database.getHead(), database.createWriter(), true);
      }
      ~ABlock()
      {
         block.reset();
         shared.addSystemContext(std::move(system));
      }

      // The row of the record in the block's state, or nothing
      std::optional<Bytes> stored()
      {
         auto row = block->db.kvGetRaw(DbId::native, theKey());
         if (!row)
            return std::nullopt;
         return Bytes(row->begin(), row->end());
      }
      // (by the test's own hand, as no service could)
      void store(const Bytes& row) { block->db.kvPutRaw(DbId::native, theKey(), row); }

      // One run of the service in block `number`, of a transaction whose
      // proofs left `proofs`: what the first host call that fails says, or
      // nothing.
      Words run(BlockNum                                                number,
                const ProofsOf&                                         proofs,
                const std::function<void(HostOfATest&, std::uint32_t)>& calls)
      {
         block->current.header.blockNum = number;
         SignedTransaction  signedTransaction;
         TransactionTrace   trace;
         auto               mode = DbMode::transaction();
         TransactionContext transaction{*block, signedTransaction, trace, mode};
         transaction.proofs = proofs;
         Action        action{.sender = service, .service = service};
         ActionTrace   actionTrace;
         ActionContext context{transaction, action, actionTrace};
         HostOfATest   host{{block->db,
                             transaction,
                             mode,
                             {.codeNum = service, .flags = CodeRow::isPrivileged},
                             &context}};
         return failure(
             [&]
             {
                // (a put's condition and a range are of a handle that reads)
                const auto handle = host.kvOpen(static_cast<std::uint32_t>(DbId::native), {},
                                                static_cast<std::uint32_t>(KvMode::readWrite));
                calls(host, handle);
             });
      }
      // A put of `value` under `key`, with the condition `flags` (0: none)
      Words put(BlockNum        number,
                const ProofsOf& proofs,
                const Bytes&    key,
                const Bytes&    value,
                std::uint32_t   flags = 0)
      {
         return run(number, proofs, [&](HostOfATest& host, std::uint32_t handle)
                    { host.kvPut(handle, key, value, flags); });
      }
   };

   // A run the rule G6 is not asked of (a trial run): what is left is G1
   // to G5.
   const ProofsOf notJudged{.kind = ProofsOf::notJudged};
   // A run that is no transaction whose proofs were checked
   const ProofsOf unchecked{};
}  // namespace

TEST_CASE("a put of the claim gas row is as the vectors say", "[claim-gas]")
{
   const auto  file  = vectors();
   const auto& table = file["table"];
   CHECK(table["number"].GetUint() == 32);
   CHECK(claimGasTable == 32);
   CHECK(unhex(table["key"]) == theKey());
   CHECK(text(table["removed"]) == claimGasRowRemoved);

   std::map<std::string, int> texts;
   int                        accepted = 0;
   for (const auto& c : table["puts"].GetArray())
   {
      INFO(text(c["name"]));
      std::optional<Bytes> before;
      if (!c["before"].IsNull())
         before = unhex(c["before"]);
      const auto key   = unhex(c["key"]);
      const auto value = unhex(c["value"]);
      const auto said  = failure(
          [&]
          {
             verifyClaimGasPut(
                 key, value, before ? std::optional<std::span<const char>>{*before} : std::nullopt,
                 n32(c["block"]));
          });
      const auto expected = stated(c);
      CHECK(said == expected);
      if (expected)
         ++texts[*expected];
      else
         ++accepted;
   }
   // G1 to G5: the form, the key, and the three of the record's own rule
   std::set<std::string> seen;
   for (const auto& [words, count] : texts)
      seen.insert(words);
   const std::set<std::string> all{
       std::string{claimGasRowFormat},
       std::string{claimGasRowKey},
       to_string(claim_gas::NotWritten{.kind = claim_gas::NotWritten::withoutPair}),
       to_string(claim_gas::NotWritten{.kind = claim_gas::NotWritten::tooSoon}),
       to_string(claim_gas::NotWritten{.kind = claim_gas::NotWritten::notRecorded}),
   };
   CHECK(seen == all);
   CHECK(accepted >= 11);

   // `change`: a record and a block in which its pair may change or may
   // not. As a put: the record changed in that block to another pair.
   const auto tooSoon = to_string(claim_gas::NotWritten{.kind = claim_gas::NotWritten::tooSoon});
   int        may     = 0;
   int        mayNot  = 0;
   for (const auto& c : file["change"].GetArray())
   {
      INFO(text(c["name"]));
      const claim_gas::Record before{
          .current     = {.limit = n64(c["limit"]), .setup = n64(c["setup"])},
          .previous    = {.limit = n64(c["previousLimit"]), .setup = n64(c["previousSetup"])},
          .changeBlock = n32(c["changeBlock"]),
      };
      const auto            block = n32(c["block"]);
      const claim_gas::Pair to{.limit = before.current.limit + 1, .setup = before.current.setup};
      const auto            there = rowOf(before);
      const auto            put   = rowOf(claim_gas::changed(before, block, to));
      const auto            said  = failure(
          [&]
          {
             verifyClaimGasPut(theKey(), put, std::optional<std::span<const char>>{there}, block);
          });
      const auto outcome = text(c["outcome"]);
      REQUIRE((outcome == "accepted" || outcome == "refused"));
      const bool refused = outcome == "refused";
      CHECK(said == (refused ? Words{tooSoon} : Words{}));
      ++(refused ? mayNot : may);
   }
   CHECK(may >= 3);
   CHECK(mayNot >= 3);
}

TEST_CASE("a service's put of the claim gas row is held to the record's rule in its block",
          "[claim-gas]")
{
   const auto            file = vectors();
   const claim_gas::Pair other{.limit = 2'000'000'000, .setup = 60'000};
   const claim_gas::Pair third{.limit = 3'000'000'000, .setup = 60'000};
   const auto            key = theKey();
   const auto            notRecorded =
       to_string(claim_gas::NotWritten{.kind = claim_gas::NotWritten::notRecorded});
   const auto tooSoon = to_string(claim_gas::NotWritten{.kind = claim_gas::NotWritten::tooSoon});
   const auto withoutPair =
       to_string(claim_gas::NotWritten{.kind = claim_gas::NotWritten::withoutPair});

   // A chain that never wrote the row is held to the default record
   {
      ABlock chain;
      CHECK(!chain.stored());
      CHECK(claimGasRecord(chain.block->db) == claim_gas::defaultRecord);
      // (the default record, put as it is: it is the record put again)
      CHECK(chain.put(7, notJudged, key, rowOf(claim_gas::defaultRecord)) == Words{});
      CHECK(chain.stored() == std::optional{rowOf(claim_gas::defaultRecord)});
      CHECK(claimGasRecord(chain.block->db) == claim_gas::defaultRecord);
   }
   // G5: a change is the record changed in the block of the put, which
   // is the number of the block the put is made in and no other
   {
      ABlock     chain;
      const auto change = [&](BlockNum block)
      { return claim_gas::changed(claim_gas::defaultRecord, block, other); };
      for (const BlockNum recorded : {BlockNum{6}, BlockNum{8}, BlockNum{0}})
      {
         INFO("recorded in block " << recorded << ", put in block 7");
         CHECK(chain.put(7, notJudged, key, rowOf(change(recorded))) == Words{notRecorded});
         CHECK(!chain.stored());
      }
      {
         auto record     = change(7);
         record.previous = other;
         CHECK(chain.put(7, notJudged, key, rowOf(record)) == Words{notRecorded});
         CHECK(!chain.stored());
      }
      CHECK(chain.put(7, notJudged, key, rowOf(change(7))) == Words{});
      CHECK(chain.stored() == std::optional{rowOf(change(7))});
      CHECK(claimGasRecord(chain.block->db) == change(7));
      // G3 and G4, of the row that is there now: the same record again
      // is taken in any block; the same pair with another record is not;
      // another pair is too soon until the reach
      const auto first = change(7);
      CHECK(chain.put(8, notJudged, key, rowOf(first)) == Words{});
      {
         auto moved        = first;
         moved.changeBlock = 8;
         CHECK(chain.put(8, notJudged, key, rowOf(moved)) == Words{withoutPair});
      }
      const auto next = [&](BlockNum block) { return claim_gas::changed(first, block, third); };
      CHECK(chain.put(8, notJudged, key, rowOf(next(8))) == Words{tooSoon});
      CHECK(chain.put(7 + claim_gas::reach - 1, notJudged, key,
                      rowOf(next(7 + claim_gas::reach - 1))) == Words{tooSoon});
      CHECK(chain.stored() == std::optional{rowOf(first)});
      CHECK(chain.put(7 + claim_gas::reach, notJudged, key, rowOf(next(7 + claim_gas::reach))) ==
            Words{});
      CHECK(claimGasRecord(chain.block->db) == next(7 + claim_gas::reach));
   }
   // G1 and G2, in that order, before the record's rule
   {
      ABlock      chain;
      const Bytes junk{'j', 'u', 'n', 'k'};
      auto        long37 = rowOf(claim_gas::defaultRecord);
      long37.push_back(0);
      CHECK(chain.put(7, notJudged, key, junk) == Words{std::string{claimGasRowFormat}});
      CHECK(chain.put(7, notJudged, key, long37) == Words{std::string{claimGasRowFormat}});
      CHECK(chain.put(7, notJudged, key, {}) == Words{std::string{claimGasRowFormat}});
      for (const Bytes& wrong : {Bytes{0, 32, 1}, Bytes{0, 32, 0, 0}, Bytes{0, 32}})
      {
         INFO("a key of " << wrong.size() << " bytes");
         CHECK(chain.put(7, notJudged, wrong, rowOf(claim_gas::defaultRecord)) ==
               Words{std::string{claimGasRowKey}});
         CHECK(chain.put(7, notJudged, wrong, junk) == Words{std::string{claimGasRowFormat}});
      }
      CHECK(!chain.stored());
   }
   // A PUT WHOSE CONDITION DOES NOT HOLD WRITES NOTHING, AND ITS ROW IS
   // HELD TO THE RULE ALL THE SAME, as every row of `native` a service
   // writes.
   {
      // A row is there, and the condition is "where there is none" (1).
      ABlock     chain;
      const auto record = claim_gas::changed(claim_gas::defaultRecord, 5'000, other);
      chain.store(rowOf(record));
      const auto soon = rowOf(claim_gas::changed(record, 5'001, third));
      CHECK(chain.put(5'001, notJudged, key, soon, 1) == Words{tooSoon});
      CHECK(chain.put(5'001, notJudged, key, Bytes{'j', 'u', 'n', 'k'}, 1) ==
            Words{std::string{claimGasRowFormat}});
      CHECK(chain.stored() == std::optional{rowOf(record)});
   }
   {
      // No row is there, and the condition is "where there is one" (2).
      ABlock chain;
      CHECK(chain.put(7, notJudged, key, Bytes{'j', 'u', 'n', 'k'}, 2) ==
            Words{std::string{claimGasRowFormat}});
      const auto unrecorded = rowOf(claim_gas::changed(claim_gas::defaultRecord, 0, other));
      CHECK(chain.put(7, notJudged, key, unrecorded, 2) == Words{notRecorded});
      // A row the rule takes, under that condition: no error, and no row.
      const auto taken = rowOf(claim_gas::changed(claim_gas::defaultRecord, 7, other));
      CHECK(chain.put(7, notJudged, key, taken, 2) == Words{});
      CHECK(!chain.stored());
   }
}

TEST_CASE("the claim gas record is not removed", "[claim-gas]")
{
   const auto            removed = Words{std::string{claimGasRowRemoved}};
   const claim_gas::Pair other{.limit = 2'000'000'000, .setup = 60'000};
   const auto            key = theKey();
   ABlock                chain;
   const auto            record = claim_gas::changed(claim_gas::defaultRecord, 5'000, other);
   chain.store(rowOf(record));
   // By its key
   CHECK(chain.run(5'001, notJudged, [&](HostOfATest& host, std::uint32_t handle)
                   { host.kvRemove(handle, key); }) == removed);
   CHECK(chain.stored() == std::optional{rowOf(record)});
   // In a range: every key of the table
   CHECK(chain.run(5'001, notJudged, [&](HostOfATest& host, std::uint32_t handle)
                   { host.kvRemoveRange(handle, Bytes{0, 32}, Bytes{0, 33}, 100); }) == removed);
   CHECK(chain.stored() == std::optional{rowOf(record)});
   CHECK(claimGasRecord(chain.block->db) == record);
   // Of a key that has no row nothing is asked, as everywhere in `native`
   ABlock none;
   CHECK(none.run(7, notJudged, [&](HostOfATest& host, std::uint32_t handle)
                  { host.kvRemove(handle, key); }) == Words{});
   CHECK(claimGasRecord(none.block->db) == claim_gas::defaultRecord);
}

// G6. THE PUT THAT CHANGES THE PAIR IS HELD TO THE PROOFS OF THE
// TRANSACTION THAT MAKES IT. Each case of `table.changedBy` is a chain
// whose pair in force is `inForce` and a put of the record changed to
// `written`, made by a transaction whose check left the case's runs.
//
// WHAT THIS DOES NOT SHOW: that a transaction's runs reach the put. No
// function of this node checks all the proofs of a transaction and keeps
// what each run left yet (doc/consensus/claims-build.md, 4.3): the runs
// are given to the context by the test's own hand.
TEST_CASE("a change of the claim gas pair is held to the proofs of its transaction", "[claim-gas]")
{
   const auto file       = vectors();
   const auto key        = theKey();
   const auto noClaim    = to_string(claim_gas::NotWritten{.kind = claim_gas::NotWritten::noClaim});
   const auto underSetup = to_string(claim_gas::NotWritten{
       .kind = claim_gas::NotWritten::notAccepted, .refusal = claim_gas::Refusal::underSetup});
   std::map<std::string, int> outcomes;
   for (const auto& c : file["table"]["changedBy"].GetArray())
   {
      INFO(text(c["name"]));
      const auto              inForce = pairOf(c["inForce"]);
      const auto              written = pairOf(c["written"]);
      const claim_gas::Record before{.current = inForce, .previous = inForce, .changeBlock = 0};
      const auto              put = rowOf(claim_gas::changed(before, 9, written));
      ProofsOf                checked{.kind   = ProofsOf::checked,
                                      .budget = static_cast<std::uint16_t>(n32(c["claimBudget"]))};
      for (rapidjson::SizeType i = 0; i < c["counted"].Size(); ++i)
         checked.runs.push_back({.counted = n64(c["counted"][i]),
                                 .called  = c["called"][i].GetUint64(),
                                 .pages   = c["pages"][i].GetUint64()});
      const auto expected = stated(c);
      // The transaction whose proofs were checked
      {
         ABlock chain;
         chain.store(rowOf(before));
         CHECK(chain.put(9, checked, key, put) == expected);
         CHECK(chain.stored() == std::optional{expected ? rowOf(before) : put});
         ++outcomes[expected ? *expected : "accepted"];
      }
      // A run that is no transaction whose proofs were checked changes
      // no pair, whatever the pair
      {
         ABlock chain;
         chain.store(rowOf(before));
         CHECK(chain.put(9, unchecked, key, put) == Words{noClaim});
         CHECK(chain.stored() == std::optional{rowOf(before)});
         // (and puts the record that is there again: no change, no G6)
         CHECK(chain.put(9, unchecked, key, rowOf(before)) == Words{});
      }
      // A node that ran no code of the transaction's claims asks the two
      // parts that need no run, and takes the other two on the
      // producers' word
      {
         ABlock         chain;
         const ProofsOf notRun{
             .kind = ProofsOf::notRun, .budget = checked.budget, .claims = checked.runs.size()};
         chain.store(rowOf(before));
         const bool needsNoRun = expected == Words{noClaim} || expected == Words{underSetup};
         CHECK(chain.put(9, notRun, key, put) == (needsNoRun ? expected : Words{}));
      }
      // A trial run is not asked
      {
         ABlock chain;
         chain.store(rowOf(before));
         CHECK(chain.put(9, notJudged, key, put) == Words{});
      }
   }
   // accepted, no claim, and the three refusals of a budget
   CHECK(outcomes.size() == 5);
   CHECK(outcomes["accepted"] >= 4);
   CHECK(outcomes.count(noClaim) == 1);
   CHECK(outcomes.count(underSetup) == 1);

   // G6 comes after G5: a change that is not recorded is refused for
   // that, also where its transaction has no claim
   {
      ABlock                chain;
      const claim_gas::Pair other{.limit = 2'000'000'000, .setup = 60'000};
      CHECK(chain.put(7, unchecked, key,
                      rowOf(claim_gas::changed(claim_gas::defaultRecord, 6, other))) ==
            Words{to_string(claim_gas::NotWritten{.kind = claim_gas::NotWritten::notRecorded})});
      CHECK(chain.put(7, unchecked, key,
                      rowOf(claim_gas::changed(claim_gas::defaultRecord, 7, other))) ==
            Words{noClaim});
      CHECK(!chain.stored());
   }
}

TEST_CASE("a claim gas row in a delta is held to its form and its key", "[claim-gas]")
{
   namespace sd         = psibase::state_delta;
   const auto  file     = vectors();
   const auto& table    = file["table"];
   auto        database = temporaryDatabase();
   const auto  writer   = database.createWriter();
   const auto  bytesOf  = [](const Bytes& chars) { return sd::Bytes(chars.begin(), chars.end()); };
   const std::string prefix = "state delta: native table 32: ";
   // What a delta of one record leaves of the row in a state that has
   // none, and what it was refused with if it was; then the record the
   // node reads from that state
   struct After
   {
      Words                refusal;
      std::optional<Bytes> row;
      claim_gas::Record    record;
   };
   const auto after =
       [&](const std::function<void(sd::Writer&)>& records, const std::optional<Bytes>& there = {})
   {
      sd::Writer out{7, 7};
      records(out);
      const auto delta = out.finish();
      Database   state{database, database.emptyRevision()};
      auto       session = state.startWrite(writer);
      if (there)
         state.kvPutRaw(DbId::native, theKey(), *there);
      After result;
      try
      {
         sd::apply(state, delta);
      }
      catch (sd::Fault& e)
      {
         result.refusal = std::string{e.what()};
      }
      if (auto row = state.kvGetRaw(DbId::native, theKey()))
         result.row = Bytes(row->begin(), row->end());
      result.record = claimGasRecord(state);
      return result;
   };

   std::set<std::string> texts;
   int                   taken = 0;
   for (const auto& c : table["rows"].GetArray())
   {
      INFO(text(c["name"]));
      const auto key   = unhex(c["key"]);
      const auto value = unhex(c["value"]);
      const auto got =
          after([&](sd::Writer& out) { out.put(sd::dbNative, bytesOf(key), bytesOf(value)); });
      if (const auto why = stated(c))
      {
         CHECK(got.refusal == Words{prefix + *why});
         CHECK(!got.row);
         texts.insert(*why);
      }
      else
      {
         CHECK(got.refusal == Words{});
         CHECK(got.row == std::optional{value});
         ++taken;
      }
   }
   // the form and the key
   CHECK(taken == 3);
   CHECK(texts ==
         std::set<std::string>{std::string{claimGasRowFormat}, std::string{claimGasRowKey}});

   // The row is never removed, where it is there and where it is not
   const auto row = unhex(table["row"]["value"]);
   for (const auto& there : {std::optional<Bytes>{}, std::optional<Bytes>{row}})
   {
      const auto got =
          after([&](sd::Writer& out) { out.remove(sd::dbNative, bytesOf(theKey())); }, there);
      CHECK(got.refusal == Words{prefix + "Unrecognized key in nativeConstrained"});
      CHECK(got.row == there);
   }
   // What a delta brought is the record the node reads from that state
   CHECK(after([](sd::Writer&) {}).record == claim_gas::defaultRecord);
   const auto brought =
       after([&](sd::Writer& out) { out.put(sd::dbNative, bytesOf(theKey()), bytesOf(row)); });
   CHECK(brought.refusal == Words{});
   CHECK(!(brought.record == claim_gas::defaultRecord));
   CHECK(rowOf(brought.record) == row);
}
