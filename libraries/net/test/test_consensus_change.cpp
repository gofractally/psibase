// A change of consensus changes one thing, and there is one at a time
// (doc/consensus/header-v2.md, section 4, L5 and L6).
//
// 1. The cases of doc/consensus/vectors/consensus-change.json, held to
//    checkConsensusChange (headerValidation.hpp).
//
// 2. Blocks made by a block context, as a producer makes them
//    (ForkDb::start_block, finish_block): what a block announces when it
//    is asked for a change of the producers and of the verify services,
//    or for a change of the verify services while a change is pending;
//    which writes of a service fail; and what a node that is sent a
//    header makes of it (BlockHeaderState). The twin of
//    rust/node/psinode-native/tests/replaced_change.rs.
//
//    The chain: the test chain's genesis (MockTransact as `transact`,
//    producer `a`). The rows `setcode` and `producers` write on a chain
//    (the status row with a pending consensus, a code row with the verify
//    flag, the code itself) are written through the native functions
//    (kvPut and kvRemove on the native database, as a privileged service
//    calls them), so the block context learns of them as on a chain.
//
// 3. A node that joins (the light validator, LightHeaderState::push):
//    the headers of a chain with two changes one after the other, as they
//    are and made to announce what the rules refuse. The twin of the
//    joiner tests of rust/node/psinode/tests/light_records.rs, which
//    script their blocks; here a producer makes them.

#include <psibase/ActionContext.hpp>
#include <psibase/BlockContext.hpp>
#include <psibase/NativeFunctions.hpp>
#include <psibase/TransactionContext.hpp>
#include <psibase/blocknet.hpp>
#include <psibase/headerValidation.hpp>
#include <psibase/nativeTables.hpp>

#include <services/system/Transact.hpp>

#include <algorithm>
#include <fstream>
#include <functional>
#include <iterator>
#include <optional>
#include <rapidjson/document.h>
#include <string>
#include <string_view>
#include <vector>

#include <catch2/catch_all.hpp>

#include "test_util.hpp"

#include "../../psibase/native/tests/HostOfATest.hpp"

using namespace psibase;
using namespace psibase::net;
using namespace psibase::test;
using namespace std::literals::chrono_literals;

namespace
{
   using node_type = node<null_link, mock_routing, any_consensus, ForkDb>;

   std::vector<char> fileBytes(const std::string& name)
   {
      std::ifstream in{name, std::ios::binary};
      REQUIRE(in.good());
      return {std::istreambuf_iterator<char>{in}, std::istreambuf_iterator<char>{}};
   }

   std::vector<char> unhex(const rapidjson::Value& v)
   {
      std::string_view text{v.GetString(), v.GetStringLength()};
      auto             nibble = [](char ch) -> unsigned
      { return ch <= '9' ? ch - '0' : (ch | 0x20) - 'a' + 10; };
      std::vector<char> result;
      for (std::size_t i = 0; i + 1 < text.size(); i += 2)
         result.push_back(static_cast<char>(nibble(text[i]) * 16 + nibble(text[i + 1])));
      return result;
   }

   // What a check says, or nothing
   std::string refusal(const std::function<void()>& f)
   {
      try
      {
         f();
      }
      catch (std::exception& e)
      {
         return e.what();
      }
      return {};
   }

   // The code of a verify service: a module the chain admits. (No block
   // of these chains is verified with it.)
   // The code of a service as it is stored: the module of `file` in a
   // stream, the hash of that stream, and what it inflates to
   struct Code
   {
      std::vector<char> bytes;
      Checksum256       hash;
      std::uint32_t     inflatedSize;
   };
   Code codeOf(const std::string& file)
   {
      auto module = fileBytes(file);
      REQUIRE(!module.empty());
      auto stated = compressCode(module, true);
      auto hash   = sha256(stated.code.data(), stated.code.size());
      return {std::move(stated.code), hash, stated.inflatedSize};
   }

   // One write of a service: a row put, or (no value) removed
   struct Write
   {
      std::vector<char>                key;
      std::optional<std::vector<char>> value;
   };
   std::vector<char> keyOf(const auto& key)
   {
      auto bytes = psio::to_key(key);
      return {bytes.begin(), bytes.end()};
   }
   Write row(const StatusRow& status)
   {
      return {keyOf(StatusRow::key()), psio::to_pssz(status)};
   }
   Write row(const CodeRow& code)
   {
      return {keyOf(code.key()), psio::to_pssz(code)};
   }
   Write row(const CodeByHashRow& code)
   {
      return {keyOf(code.key()), psio::to_pssz(code)};
   }
   Write removeCode(std::string_view name)
   {
      return {keyOf(CodeRow{.codeNum = AccountNumber{name}}.key()), std::nullopt};
   }
   // (the row of stored code, as verifyService writes it)
   Write removeStored(const Code& code)
   {
      return {keyOf(CodeByHashRow{.codeHash = code.hash, .vmType = 0, .vmVersion = 0}.key()),
              std::nullopt};
   }
   CodeRow codeRow(std::string_view name, const Code& code, std::uint64_t flags)
   {
      return CodeRow{.codeNum   = AccountNumber{name},
                     .flags     = flags,
                     .codeHash  = code.hash,
                     .vmType    = 0,
                     .vmVersion = 0};
   }
   // The rows that make `name` a verify service with `code`
   std::vector<Write> verifyService(std::string_view name, const Code& code)
   {
      return {row(CodeByHashRow{.codeHash     = code.hash,
                                .vmType       = 0,
                                .vmVersion    = 0,
                                .inflatedSize = code.inflatedSize,
                                .code         = {code.bytes.begin(), code.bytes.end()}}),
              row(codeRow(name, code, CodeRow::isVerify))};
   }
   BlockHeaderAuthAccount serviceOf(std::string_view name, const Code& code)
   {
      return {.codeNum = AccountNumber{name}, .codeHash = code.hash, .vmType = 0, .vmVersion = 0};
   }
   BlockHeaderCode headerCode(const Code& code)
   {
      return {.vmType = 0, .vmVersion = 0, .code = {code.bytes.begin(), code.bytes.end()}};
   }

   // The hash of the code the account `under` holds in these tests, which
   // is how a claim under it names its code: verify-x holds the K1 module
   // and verify-y the R1 module. Any other account holds no code, and a
   // claim under it names a hash no chain of these tests holds.
   Checksum256 codeUnder(std::string_view under)
   {
      static const Checksum256 x = codeOf("VerifyK1.wasm").hash;
      static const Checksum256 y = codeOf("VerifyR1.wasm").hash;
      if (under == "verify-x")
         return x;
      if (under == "verify-y")
         return y;
      return sha256(under.data(), under.size());
   }

   // CFT producers, each with a claim under the code of `under` (its name
   // as the key) or with no key
   ConsensusData producers(std::initializer_list<std::string_view> names,
                           std::optional<std::string_view>         under = {})
   {
      CftConsensus result;
      for (auto name : names)
         result.producers.push_back(
             Producer{AccountNumber{name},
                      under ? Claim{codeUnder(*under), {name.begin(), name.end()}} : Claim{}});
      return result;
   }
   std::size_t announcedProducers(const BlockHeader& header)
   {
      REQUIRE(header.newConsensus.has_value());
      return std::visit([](const auto& c) { return c.producers.size(); },
                        header.newConsensus->data);
   }
   std::vector<AccountNumber> services(const Consensus& consensus)
   {
      std::vector<AccountNumber> result;
      for (const auto& service : consensus.services)
         result.push_back(service.codeNum);
      return result;
   }
   std::vector<AccountNumber> services(const BlockHeader& header)
   {
      return header.newConsensus ? services(*header.newConsensus) : std::vector<AccountNumber>{};
   }
   std::vector<AccountNumber> accounts(std::initializer_list<std::string_view> names)
   {
      std::vector<AccountNumber> result;
      for (auto name : names)
         result.emplace_back(name);
      // The service list is in numeric account order.
      std::sort(result.begin(), result.end());
      return result;
   }
   // The hashes of the code a header carries, in order
   std::optional<std::vector<Checksum256>> codeHashes(const BlockHeader& header)
   {
      if (!header.authCode)
         return {};
      std::vector<Checksum256> result;
      for (const auto& code : *header.authCode)
         result.push_back(sha256(code.code.data(), code.code.size()));
      std::ranges::sort(result);
      return result;
   }
   std::optional<std::vector<Checksum256>> hashes(std::vector<Checksum256> list)
   {
      std::ranges::sort(list);
      return list;
   }

   // Signs for every claim under the code of `service`. (The bytes are no
   // signature that a verify service would take: a fork database does not
   // verify the block it has just made, and no other node is sent it.)
   struct KeysOf : Prover
   {
      explicit KeysOf(std::string_view service) : code{codeUnder(service)} {}
      std::vector<char> prove(std::span<const char>, const Claim& claim) const override
      {
         if (claim.verifier == code)
            return {'k', 'e', 'y'};
         return {};
      }
      bool        remove(const Claim&) override { return false; }
      void        get(std::vector<HeldKey>&) const override {}
      void        get(std::vector<ClaimKey>&) const override {}
      Checksum256 code;
   };

   // A producer that makes its blocks when the test says, with the
   // irreversible block the test says
   struct Producing
   {
      static constexpr AccountNumber transact = SystemService::Transact::service;

      TempDatabase                   db;
      std::unique_ptr<SystemContext> system{db.getSystemContext()};
      std::optional<ForkDb>          chain;
      WriterPtr                      writer;
      std::int64_t                   seconds = 0;

      // `keys`: the accounts under whose code (codeUnder) the producer
      // signs
      Producing(std::initializer_list<std::string_view> keys = {"verify-x"})
      {
         WasmMemoryCache::instance().init(*system);
         auto prover = std::make_shared<CompoundProver>();
         for (auto key : keys)
            prover->add(std::make_shared<KeysOf>(key));
         chain.emplace(system.get(), prover);
         writer = system->sharedDatabase.createWriter();
         // The genesis block: producer `a`
         auto* bc = start();
         REQUIRE(bc->needGenesisAction);
         for (auto& trx : makeBoot(producers({"a"})))
         {
            TransactionTrace trace;
            bc->pushTransaction(std::move(trx), trace, std::nullopt);
         }
         const auto* genesis = finish();
         REQUIRE(genesis != nullptr);
         REQUIRE(genesis->blockNum() == 2);
      }
      ~Producing()
      {
         chain.reset();
         WasmMemoryCache::instance().cleanup(*system);
         db.sharedState->addSystemContext(std::move(system));
      }

      // Starts a block of `a`. `irreversible`: what the producer has as
      // its irreversible block. With 2, nothing after the genesis block
      // is irreversible, so a change of the producers stays pending.
      BlockContext* start(BlockNum irreversible = 2)
      {
         ++seconds;
         chain->start_block(blockTimeFromSeconds(seconds), AccountNumber{"a"}, TermNum{0},
                            irreversible);
         auto* bc = chain->getBlockContext();
         REQUIRE(bc != nullptr);
         return bc;
      }
      // Finishes the block being built: its state, if the producer made
      // the block (its header is the state's)
      const BlockHeaderState* finish()
      {
         return chain->finish_block([](const BlockHeaderState*)
                                    { return std::optional<std::vector<char>>{}; });
      }

      // Writes rows of the native database from inside the block being
      // built, through kvPut and kvRemove. What the first write that
      // fails says, or nothing. The writes are a transaction's: where one
      // fails none of them is kept, the one that failed neither (a rule
      // that is asked of the state after a write leaves the row written
      // until the transaction is undone).
      std::string tryPut(BlockContext* bc, const std::vector<Write>& rows)
      {
         SignedTransaction  signedTransaction;
         TransactionTrace   trace;
         auto               mode    = DbMode::transaction();
         auto               session = bc->db.startWrite(bc->writer);
         TransactionContext transaction{*bc, signedTransaction, trace, mode};
         Action             action{.sender = transact, .service = transact};
         ActionTrace        actionTrace;
         ActionContext      context{transaction, action, actionTrace};
         HostOfATest    host{{bc->db,
                              transaction,
                              mode,
                                 {.codeNum = transact, .flags = CodeRow::isPrivileged},
                              &context}};
         auto               said = refusal(
             [&]
             {
                auto handle = host.kvOpen(static_cast<std::uint32_t>(DbId::native), {},
                                          static_cast<std::uint32_t>(KvMode::write));
                for (const auto& write : rows)
                {
                   if (write.value)
                      host.kvPut(handle, write.key, *write.value);
                   else
                      host.kvRemove(handle, write.key);
                }
             });
         if (said.empty())
            session.commit();
         return said;
      }
      void put(BlockContext* bc, const std::vector<Write>& rows)
      {
         const auto error = tryPut(bc, rows);
         INFO("a write failed: " << error);
         REQUIRE(error.empty());
      }

      static StatusRow status(BlockContext* bc)
      {
         auto result = bc->db.kvGet<StatusRow>(StatusRow::db, statusKey());
         REQUIRE(result.has_value());
         return *result;
      }
      // The status row with a consensus pending from the block being
      // built: the current one as `change` leaves it. What the
      // `producers` service writes.
      static Write ask(BlockContext* bc, const std::function<void(Consensus&)>& change)
      {
         auto status    = Producing::status(bc);
         auto consensus = status.consensus.current;
         change(consensus);
         status.consensus.next = PendingConsensus{std::move(consensus), status.current.blockNum};
         return row(status);
      }
      static Write askProducers(BlockContext*                           bc,
                                std::initializer_list<std::string_view> names,
                                std::optional<std::string_view>         under = {})
      {
         return ask(bc, [&](Consensus& consensus) { consensus.data = producers(names, under); });
      }

      // The number of the head block in the shared database (where a
      // node that starts again reads its head)
      BlockNum storedHead()
      {
         Database database{system->sharedDatabase, system->sharedDatabase.getHead()};
         auto     session = database.startRead();
         auto     status  = database.kvGet<StatusRow>(StatusRow::db, statusKey());
         REQUIRE((status && status->head));
         return status->head->header.blockNum;
      }

      // What a node that is sent the header makes of it: the state is
      // made from the header before the block is run (ForkDb::insert).
      // What it is refused with, or nothing.
      std::string follow(const BlockHeaderState* prev, const BlockHeader& header)
      {
         return refusal([&]
                        { BlockHeaderState next{system.get(), writer, *prev, BlockInfo{header}}; });
      }
   };

   void append(std::vector<Write>& to, const std::vector<Write>& rows)
   {
      to.insert(to.end(), rows.begin(), rows.end());
   }

   rapidjson::Document loadVectors()
   {
      std::ifstream in{PSIBASE_CONSENSUS_CHANGE_VECTORS, std::ios::binary};
      REQUIRE(in.good());
      std::string text{std::istreambuf_iterator<char>{in}, std::istreambuf_iterator<char>{}};
      rapidjson::Document doc;
      doc.Parse(text.data(), text.size());
      REQUIRE(!doc.HasParseError());
      return doc;
   }
}  // namespace

TEST_CASE("consensus change: the vectors", "[consensus-change]")
{
   using namespace consensusChange;
   auto        doc   = loadVectors();
   const auto& cases = doc["cases"].GetArray();
   // (17 when this was written: 10 taken, 7 refused)
   CHECK(cases.Size() >= 17);
   std::size_t taken = 0, both = 0, claims = 0;
   for (const auto& c : cases)
   {
      INFO(c["name"].GetString());
      const auto currentBytes   = unhex(c["current"]);
      const auto announcedBytes = unhex(c["announced"]);
      REQUIRE(psio::validate_strict<Consensus>(psio::pssz{}, currentBytes).ok());
      REQUIRE(psio::validate_strict<Consensus>(psio::pssz{}, announcedBytes).ok());
      const auto current   = psio::from_pssz<Consensus>(currentBytes);
      const auto announced = psio::from_pssz<Consensus>(announcedBytes);
      // (the bytes are the packing of what they are read as)
      CHECK(psio::to_pssz(current) == currentBytes);
      CHECK(psio::to_pssz(announced) == announcedBytes);
      const auto             why = refusal([&] { checkConsensusChange(current, announced); });
      const std::string_view outcome{c["outcome"].GetString()};
      if (outcome == "taken")
      {
         REQUIRE(c["why"].IsNull());
         CHECK(why == "");
         ++taken;
      }
      else
      {
         REQUIRE(outcome == "refused");
         REQUIRE(c["why"].IsString());
         CHECK(why == c["why"].GetString());
         both += why == changesBoth;
         claims += why == claimWithoutService;
      }
   }
   CHECK(taken >= 10);
   CHECK(both >= 3);
   CHECK(claims >= 4);
   CHECK(taken + both + claims == cases.Size());
}

// Block 3 is asked for the producers {a, b, c} and for the verify service
// verify-x: it announces the producers alone. Block 4, while that change
// is pending, is asked for verify-y: it announces nothing. Block 5 ends
// the change. Block 6, the first after it, announces both services, with
// their code, and takes no change of the producers. Every block is taken
// by the producer and by a node that is sent the header.
TEST_CASE(
    "consensus change: a block asked for producers and a verify service announces the "
    "producers",
    "[consensus-change]")
{
   using namespace consensusChange;
   const auto x = codeOf("VerifyK1.wasm");
   const auto y = codeOf("VerifyR1.wasm");
   Producing  node;

   auto* bc   = node.start();
   auto  rows = std::vector{Producing::askProducers(bc, {"a", "b", "c"})};
   append(rows, verifyService("verify-x", x));
   node.put(bc, rows);
   CHECK(!bc->servicesChangeDue);
   const auto* state3 = node.finish();
   REQUIRE(state3 != nullptr);
   const auto header3 = state3->info.header;
   CHECK(header3.blockNum == 3);
   CHECK(announcedProducers(header3) == 3);
   CHECK(services(header3).empty());
   CHECK(!header3.authCode);
   CHECK(state3->nextProducersBlockNum == 3);

   // Block 4: y, while the change is pending (block 4 commits 2). A
   // service asks nothing of the consensus now (L6): not other producers,
   // not the same again, not that the change be dropped.
   bc = node.start();
   node.put(bc, verifyService("verify-y", y));
   {
      auto dropped = Producing::status(bc);
      dropped.consensus.next.reset();
      for (const auto& asked : {Producing::askProducers(bc, {"a", "b"}),
                                Producing::askProducers(bc, {"a", "b", "c"}), row(dropped)})
         CHECK(node.tryPut(bc, {asked}) == changePending);
   }
   const auto* state4 = node.finish();
   REQUIRE(state4 != nullptr);
   const auto header4 = state4->info.header;
   CHECK(header4.blockNum == 4);
   CHECK(header4.commitNum == 2);
   CHECK(!header4.newConsensus);
   CHECK(!header4.authCode);
   REQUIRE(!!state4->nextProducers);
   CHECK(state4->nextProducersBlockNum == 3);
   CHECK(node.follow(state3, header4) == "");
   // The same block announcing, whatever it announces, is refused by a
   // node that is sent the header (L6): the same again, other producers,
   // what it changes from, a verify service, nothing at all.
   {
      const auto first = *header3.newConsensus;
      auto       other = first;
      other.data       = producers({"a", "b", "d"});
      auto back        = first;
      back.data        = producers({"a"});
      auto more        = first;
      more.services.push_back(serviceOf("verify-y", y));
      for (const auto& announced : {first, other, back, more, Consensus{}})
      {
         auto second         = header4;
         second.newConsensus = announced;
         CHECK(node.follow(state3, second) == changePending);
      }
   }

   // Block 5 commits 3: the change ends with it.
   bc                 = node.start(3);
   const auto* state5 = node.finish();
   REQUIRE(state5 != nullptr);
   CHECK(state5->info.header.commitNum == 3);
   CHECK(!state5->info.header.newConsensus);

   // Block 6: the services, and no change of the producers.
   bc = node.start(5);
   CHECK(bc->servicesChangeDue);
   CHECK(node.tryPut(bc, {Producing::askProducers(bc, {"a", "b"})}) == changesBoth);
   const auto* state6 = node.finish();
   REQUIRE(state6 != nullptr);
   const auto header6 = state6->info.header;
   CHECK(announcedProducers(header6) == 3);
   CHECK(services(header6) == accounts({"verify-x", "verify-y"}));
   CHECK(codeHashes(header6) == hashes({x.hash, y.hash}));
   CHECK(state6->nextProducersBlockNum == 6);
   CHECK(node.follow(state5, header6) == "");
   CHECK(node.storedHead() == 6);

   // Block 7 ends that change; block 8 has nothing to announce.
   bc = node.start(6);
   REQUIRE(node.finish() != nullptr);
   bc = node.start(7);
   CHECK(!bc->servicesChangeDue);
   const auto* state8 = node.finish();
   REQUIRE(state8 != nullptr);
   CHECK(!state8->info.header.newConsensus);
}

// No change of the producers, on a chain of one producer: verify-x is
// installed in block 3 and verify-y in block 4, where the change that
// block 3 announced is pending. Block 4 announces nothing and ends that
// change; block 5 announces verify-y, with its code alone.
TEST_CASE(
    "consensus change: a verify service installed while a change is pending is announced "
    "after it",
    "[consensus-change]")
{
   const auto x = codeOf("VerifyK1.wasm");
   const auto y = codeOf("VerifyR1.wasm");
   Producing  node;

   auto* bc = node.start();
   node.put(bc, verifyService("verify-x", x));
   const auto* state3 = node.finish();
   REQUIRE(state3 != nullptr);
   CHECK(services(state3->info.header) == accounts({"verify-x"}));
   CHECK(codeHashes(state3->info.header) == hashes({x.hash}));
   CHECK(state3->info.header.commitNum == 2);

   bc = node.start(3);
   node.put(bc, verifyService("verify-y", y));
   const auto* state4 = node.finish();
   REQUIRE(state4 != nullptr);
   CHECK(state4->info.header.commitNum == 3);
   CHECK(!state4->info.header.newConsensus);
   CHECK(!state4->info.header.authCode);

   bc = node.start(4);
   CHECK(bc->servicesChangeDue);
   const auto* state5 = node.finish();
   REQUIRE(state5 != nullptr);
   const auto header5 = state5->info.header;
   CHECK(services(header5) == accounts({"verify-x", "verify-y"}));
   CHECK(codeHashes(header5) == hashes({y.hash}));
   CHECK(node.chain->get_head_state()->blockNum() == 5);
   CHECK(node.storedHead() == 5);
   CHECK(node.follow(state4, header5) == "");
}

// The control: with a block in between, in which the first change takes
// over, the second installation is announced by its own block.
TEST_CASE("consensus change: two verify services with the first change ended in between",
          "[consensus-change]")
{
   const auto x = codeOf("VerifyK1.wasm");
   const auto y = codeOf("VerifyR1.wasm");
   Producing  node;

   auto* bc = node.start();
   node.put(bc, verifyService("verify-x", x));
   REQUIRE(node.finish() != nullptr);
   // Block 4 commits 3 and ends the change; block 5 is under the new
   // consensus.
   bc                 = node.start(3);
   const auto* state4 = node.finish();
   REQUIRE(state4 != nullptr);
   CHECK(!state4->info.header.newConsensus);
   bc = node.start(4);
   CHECK(!bc->servicesChangeDue);
   node.put(bc, verifyService("verify-y", y));
   const auto* state5 = node.finish();
   REQUIRE(state5 != nullptr);
   CHECK(services(state5->info.header) == accounts({"verify-x", "verify-y"}));
   CHECK(codeHashes(state5->info.header) == hashes({y.hash}));
   CHECK(node.chain->get_head_state()->blockNum() == 5);
}

// What a service may ask of the consensus, and what it may do to a verify
// service that a claim names: the writes that fail, and the change that
// is taken.
TEST_CASE("consensus change: the writes of a service that would change both", "[consensus-change]")
{
   using namespace consensusChange;
   const auto x     = codeOf("VerifyK1.wasm");
   const auto other = codeOf("VerifyR1.wasm");
   Producing  node;

   // Block 3: claims under a service the consensus does not have, before
   // and after the block installs it; a consensus with other services.
   auto* bc = node.start();
   CHECK(node.tryPut(bc, {Producing::askProducers(bc, {"a"}, "verify-x")}) == claimWithoutService);
   node.put(bc, verifyService("verify-x", x));
   CHECK(node.tryPut(bc, {Producing::askProducers(bc, {"a"}, "verify-x")}) == claimWithoutService);
   CHECK(node.tryPut(
             bc, {Producing::ask(bc, [&](Consensus& consensus)
                                 { consensus.services.push_back(serviceOf("verify-x", x)); })}) ==
         changesBoth);
   CHECK(node.tryPut(bc, {Producing::ask(bc, [](Consensus& consensus)
                                         { consensus.wasmConfig.numExecutionMemories += 1; })}) ==
         changesBoth);
   const auto* state3 = node.finish();
   REQUIRE(state3 != nullptr);
   CHECK(services(state3->info.header) == accounts({"verify-x"}));
   CHECK(announcedProducers(state3->info.header) == 1);
   bc = node.start(3);
   REQUIRE(node.finish() != nullptr);

   // Block 5: the service is one of the consensus. While the state does
   // not have it as a verify service, a claim under it is not taken.
   bc = node.start(4);
   node.put(bc, {row(codeRow("verify-x", x, 0))});
   CHECK(node.tryPut(bc, {Producing::askProducers(bc, {"a"}, "verify-x")}) == claimWithoutService);
   node.put(bc, {row(codeRow("verify-x", x, CodeRow::isVerify))});
   node.put(bc, {Producing::askProducers(bc, {"a"}, "verify-x")});
   // A claim names it now (of the pending consensus): it stays.
   CHECK(node.tryPut(bc, {row(codeRow("verify-x", x, 0))}) == serviceOfAClaim);
   CHECK(node.tryPut(bc, {removeCode("verify-x")}) == serviceOfAClaim);
   const auto* state5 = node.finish();
   REQUIRE(state5 != nullptr);
   const auto header5 = state5->info.header;
   REQUIRE(header5.newConsensus.has_value());
   CHECK(header5.newConsensus->data == producers({"a"}, "verify-x"));
   CHECK(services(header5) == accounts({"verify-x"}));
   CHECK(!header5.authCode);
   bc = node.start(5);
   REQUIRE(node.finish() != nullptr);

   // Block 7: the claim is of the current consensus: the same.
   bc = node.start(6);
   CHECK(node.tryPut(bc, {row(codeRow("verify-x", x, 0))}) == serviceOfAClaim);
   CHECK(node.tryPut(bc, {removeCode("verify-x")}) == serviceOfAClaim);
   // And its code stays: the claim names the code by its hash, so other
   // code under the account would leave the claim with no code the list
   // holds (doc/consensus/claims-build.md, 5.2).
   CHECK(node.tryPut(bc, verifyService("verify-x", other)) == serviceOfAClaim);
   const auto* state7 = node.finish();
   REQUIRE(state7 != nullptr);
   // (nothing of the list changed)
   CHECK(!state7->info.header.newConsensus);
   CHECK(!state7->info.header.authCode);
}

// Test 13 of 5.10 (doc/consensus/claims-build.md, 5.2), the Rust node's
// `the_code_under_a_producers_claim_stays`
// (rust/node/psinode-native/tests/replaced_change.rs). THE CODE UNDER A
// PRODUCER'S CLAIM STAYS. One rule, stated by its result: after every
// write a service makes, each hash a claim names, of the record in office
// and of a pending one, is held by an entry of that record's own list: the
// entry has the hash, its account's code row carries the flag, that hash
// and vmType 0, and the code is stored. Five writes can take that away,
// and each is tried by a write of the row itself: the code replaced, the
// flag taken off, the code row removed, vmType changed, the stored code
// removed.
//
// The chain, block by block:
// - 5: no claim names the code. Each of the five is taken.
// - 6: a pending claim, with the set and the write asked in one block.
//   Each of the five is refused.
// - 7: the same a block later, the change still pending.
// - 8: the claim is in office: the same. The first case of 5.2: another
//   account is flagged with the same code in this block, and then the
//   five are tried on the first: refused, the other is no entry of the
//   list yet.
// - 10: the second case: both are entries. The first account's code is
//   replaced: taken, the other's row holds the hash. Then the five on the
//   other: refused, though the list shows the first with the hash until
//   the block ends.
// - 12: (here alone: the first account is given the old code again for
//   a moment, and does not hold it for the list, which has it with the
//   new one.) The producers are asked for again under the new code of the
//   first account (the three steps of 5.2). Until that is in office the five
//   are refused on the second account, and from now on the first
//   account's new code stays too.
// - 14: taken once the producers have moved: the five on the second
//   account, whose code no claim names now.
TEST_CASE("consensus change: the code under a producer's claim stays", "[consensus-change]")
{
   using namespace consensusChange;
   const std::string_view x = "verify-x", y = "verify-y";
   // (A claim "under verify-x" names the first code and one "under
   // verify-y" the second: codeUnder. Which account holds which code is
   // this test's to say, block by block.)
   const auto old   = codeOf("VerifyK1.wasm");
   const auto fresh = codeOf("VerifyR1.wasm");
   const auto other = codeOf("VerifyMirror.wasm");
   REQUIRE(old.hash == codeUnder(x));
   REQUIRE(fresh.hash == codeUnder(y));

   // The five writes that take the code `code` from the account `name`,
   // which holds it with the flag
   struct Taking
   {
      std::string_view   what;
      std::vector<Write> rows;
   };
   auto five = [&](std::string_view name, const Code& code) -> std::vector<Taking>
   {
      auto ofOtherType   = codeRow(name, code, CodeRow::isVerify);
      ofOtherType.vmType = 1;
      return {{"the code replaced", verifyService(name, other)},
              {"the flag taken off", {row(codeRow(name, code, 0))}},
              {"the code row removed", {removeCode(name)}},
              {"vmType changed", {row(ofOtherType)}},
              {"the stored code removed", {removeStored(code)}}};
   };
   Producing node{"verify-x", "verify-y"};
   auto      refused =
       [&](BlockContext* bc, std::string_view name, const Code& code, std::string_view when)
   {
      for (const auto& taking : five(name, code))
      {
         INFO(taking.what << ", of " << name << ", " << when);
         CHECK(node.tryPut(bc, taking.rows) == serviceOfAClaim);
      }
   };
   // The producer `a` is asked for, its claim naming the code "under"
   auto asksFor = [&](BlockContext* bc, std::string_view under)
   { return node.tryPut(bc, {Producing::askProducers(bc, {"a"}, under)}); };
   using Entries = std::vector<std::pair<AccountNumber, Checksum256>>;
   // (of the newest record: the block that ends a change still has the
   // two)
   auto entries = [&]() -> Entries
   {
      const auto* state  = node.chain->get_head_state();
      const auto& newest = state->nextProducers ? state->nextProducers : state->producers;
      REQUIRE(!!newest->authState);
      Entries result;
      for (const auto& entry : newest->authState->services)
         result.emplace_back(entry.codeNum, entry.codeHash);
      return result;
   };
   auto inOrder = [](Entries list)
   {
      std::ranges::sort(list);
      return list;
   };
   const AccountNumber xAccount{x}, yAccount{y};

   // Block 3 flags X with the code; block 4 ends that change.
   auto* bc = node.start();
   node.put(bc, verifyService(x, old));
   REQUIRE(node.finish() != nullptr);
   bc = node.start(3);
   REQUIRE(node.finish() != nullptr);

   // Block 5: no claim names the code, and each of the five is taken.
   // (After each the account is given the code and the flag again.)
   bc = node.start(4);
   for (const auto& taking : five(x, old))
   {
      INFO(taking.what << ", while no claim names the code");
      CHECK(node.tryPut(bc, taking.rows) == "");
      node.put(bc, verifyService(x, old));
   }
   const auto* state5 = node.finish();
   REQUIRE(state5 != nullptr);
   // (the list is as it was)
   CHECK(!state5->info.header.newConsensus);
   CHECK((entries() == Entries{{xAccount, old.hash}}));

   // Block 6: the set is asked for, and the five in the same block
   bc = node.start(5);
   CHECK(asksFor(bc, x) == "");
   refused(bc, x, old, "in the block that asks for the set");
   const auto* state6 = node.finish();
   REQUIRE(state6 != nullptr);
   REQUIRE(state6->info.header.newConsensus.has_value());
   CHECK(state6->info.header.newConsensus->data == producers({"a"}, x));
   // Block 7: the change is pending still
   bc = node.start(6);
   refused(bc, x, old, "while the set is pending");
   REQUIRE(node.finish() != nullptr);

   // Block 8: the claim is in office. And Y is flagged with the same code
   // in this block: no entry of the list yet.
   bc = node.start(7);
   refused(bc, x, old, "under the claim in office");
   node.put(bc, {row(codeRow(y, old, CodeRow::isVerify))});
   refused(bc, x, old, "with another account flagged with the code in the same block");
   // (block 8, signed under the claim)
   REQUIRE(node.finish() != nullptr);
   bc = node.start(8);
   REQUIRE(node.finish() != nullptr);
   // X and Y are entries, with one hash
   CHECK((entries() == inOrder({{xAccount, old.hash}, {yAccount, old.hash}})));

   // Block 10: X's code is replaced, since Y's row holds the hash. Then
   // the five on Y.
   bc = node.start(9);
   node.put(bc, verifyService(x, fresh));
   refused(bc, y, old, "the one row left that holds the code");
   REQUIRE(node.finish() != nullptr);
   bc = node.start(10);
   REQUIRE(node.finish() != nullptr);
   CHECK((entries() == inOrder({{xAccount, fresh.hash}, {yAccount, old.hash}})));

   // Block 12. First a step the Rust node program's test does not have: AN
   // ENTRY HOLDS THE HASH IT HAS, AND NO OTHER. X is listed with the new
   // code. Given the old code again, with the flag, its row does not hold
   // the old hash for the list: Y's row is still the one that does, and
   // the five on Y are refused. Then X has the new code again.
   bc = node.start(11);
   node.put(bc, {row(codeRow(x, old, CodeRow::isVerify))});
   refused(bc, y, old, "with the code under an account that is listed with another");
   node.put(bc, {row(codeRow(x, fresh, CodeRow::isVerify))});
   // The producer is asked for again, under the new code
   CHECK(asksFor(bc, y) == "");
   refused(bc, y, old, "under the claim still in office");
   refused(bc, x, fresh, "under the pending claim");
   REQUIRE(node.finish() != nullptr);
   bc = node.start(12);
   REQUIRE(node.finish() != nullptr);

   // Block 14: the producers have moved. The old code is under no claim.
   bc = node.start(13);
   refused(bc, x, fresh, "under the new claim in office");
   for (const auto& taking : five(y, old))
   {
      INFO(taking.what << ", of " << y << ", once the producers have moved");
      CHECK(node.tryPut(bc, taking.rows) == "");
      // (the account is given the code and the flag again, but for the
      // last: the old code leaves the chain)
      if (taking.what != "the stored code removed")
         node.put(bc, verifyService(y, old));
   }
   // (block 14, signed under the new claim)
   REQUIRE(node.finish() != nullptr);
}

// What a node that is sent a header makes of its newConsensus
// (BlockHeaderState), on a chain whose consensus is the producer `a` and
// the verify service verify-x: a header that changes one side is taken,
// one that changes both is refused, and one whose claims are under a
// service that is not a verify service of it.
TEST_CASE("consensus change: a header that changes both is refused", "[consensus-change]")
{
   using namespace consensusChange;
   const auto x = codeOf("VerifyK1.wasm");
   const auto y = codeOf("VerifyR1.wasm");
   Producing  node;
   auto*      bc = node.start();
   node.put(bc, verifyService("verify-x", x));
   REQUIRE(node.finish() != nullptr);
   bc                 = node.start(3);
   const auto* state4 = node.finish();
   REQUIRE(state4 != nullptr);
   // Block 5, with nothing asked of it: the header the rows change.
   bc                 = node.start(4);
   const auto* state5 = node.finish();
   REQUIRE(state5 != nullptr);
   const auto header5 = state5->info.header;
   CHECK(!header5.newConsensus);
   REQUIRE(!!state4->nextProducers);
   REQUIRE(state4->endsJointConsensus());
   const auto current = state4->nextProducers->consensus;
   REQUIRE(current.services.size() == 1);
   const auto announce = [&](const std::function<void(Consensus&)>&      change,
                             std::optional<std::vector<BlockHeaderCode>> code)
   {
      auto header    = header5;
      auto consensus = current;
      change(consensus);
      header.newConsensus = consensus;
      header.authCode     = std::move(code);
      return node.follow(state4, header);
   };
   const auto codeY = std::vector{headerCode(y)};
   // the verify services alone
   CHECK(announce([&](Consensus& c) { c.services.push_back(serviceOf("verify-y", y)); }, codeY) ==
         "");
   CHECK(announce([](Consensus& c) { c.wasmConfig.numExecutionMemories = 7; },
                  std::vector<BlockHeaderCode>{}) == "");
   // the producers alone, to claims under a service that is there
   CHECK(announce([](Consensus& c) { c.data = producers({"a", "b", "c"}, "verify-x"); }, {}) == "");
   CHECK(announce([](Consensus& c) { c.data = producers({"a", "b", "c"}); }, {}) == "");
   // both
   CHECK(announce(
             [&](Consensus& c)
             {
                c.services.push_back(serviceOf("verify-y", y));
                c.data = producers({"a", "b", "c"});
             },
             codeY) == changesBoth);
   CHECK(announce(
             [&](Consensus& c)
             {
                c.services.push_back(serviceOf("verify-y", y));
                c.data = producers({"a"}, "verify-y");
             },
             codeY) == changesBoth);
   CHECK(announce(
             [](Consensus& c)
             {
                c.wasmConfig.numExecutionMemories = 7;
                c.data                            = producers({"a", "b", "c"});
             },
             std::vector<BlockHeaderCode>{}) == changesBoth);
   // the producers, to a claim under a service that is not there
   CHECK(announce([](Consensus& c) { c.data = producers({"a", "b", "c"}, "verify-y"); }, {}) ==
         claimWithoutService);
   // the verify services, less one that a claim would name: on a chain
   // whose producer has a claim under verify-x
   {
      bc = node.start(5);
      node.put(bc, {Producing::askProducers(bc, {"a"}, "verify-x")});
      const auto* state6 = node.finish();
      REQUIRE(state6 != nullptr);
      bc                 = node.start(6);
      const auto* state7 = node.finish();
      REQUIRE(state7 != nullptr);
      REQUIRE(state7->endsJointConsensus());
      bc                 = node.start(7);
      const auto* state8 = node.finish();
      REQUIRE(state8 != nullptr);
      auto header    = state8->info.header;
      auto consensus = state7->nextProducers->consensus;
      REQUIRE(consensus.data == producers({"a"}, "verify-x"));
      consensus.services.clear();
      header.newConsensus = consensus;
      header.authCode     = std::vector<BlockHeaderCode>{};
      CHECK(node.follow(state7, header) == claimWithoutService);
   }
}

// When a block is closed (BlockContext::writeRevision). The writes of a
// service that would make such a block fail (the test above), so here the
// status row is written past them, straight to the block's database: the
// producer makes no block of it.
TEST_CASE("consensus change: a block whose rows would announce both is not made",
          "[consensus-change]")
{
   using namespace consensusChange;
   Producing  node;
   const auto pending = [](BlockContext* bc, const std::function<void(Consensus&)>& change)
   {
      auto status    = Producing::status(bc);
      auto consensus = status.consensus.current;
      change(consensus);
      status.consensus.next = PendingConsensus{std::move(consensus), status.current.blockNum};
      bc->db.kvPut(StatusRow::db, status.key(), status);
   };
   struct Row
   {
      std::string_view                what;
      std::function<void(Consensus&)> change;
      std::string_view                why;
   };
   const std::vector<Row> rows = {
       {"both",
        [](Consensus& c)
        {
           c.data = producers({"a", "b"});
           c.wasmConfig.numExecutionMemories += 1;
        },
        changesBoth},
       {"a claim under a service that is not there",
        [](Consensus& c) { c.data = producers({"a"}, "verify-x"); }, claimWithoutService},
       {"the producers alone", [](Consensus& c) { c.data = producers({"a", "b"}); }, ""},
   };
   for (const auto& row : rows)
   {
      INFO(row.what);
      // (each on the head the genesis block left: a block that is not
      // made leaves nothing)
      const auto before = node.chain->get_head_state()->blockNum();
      REQUIRE(before == 2);
      Logged logged;
      auto*  bc = node.start();
      pending(bc, row.change);
      const auto* state = node.finish();
      if (row.why.empty())
      {
         // (the control, last: it is the block that is made)
         REQUIRE(state != nullptr);
         CHECK(announcedProducers(state->info.header) == 2);
      }
      else
      {
         CHECK(state == nullptr);
         CHECK(logged.count(row.why) == 1);
         CHECK(node.chain->get_head_state()->blockNum() == before);
         CHECK(node.storedHead() == before);
      }
   }
}

namespace
{
   using Headers = std::vector<psio::shared_pssz<SignedBlock>>;

   // A header as a node sends it before a snapshot: the block without its
   // transactions, with its signature and its consensus data. `change`:
   // what is done to the header first (it is then not the chain's).
   psio::shared_pssz<SignedBlock> headerOf(node_type&                               from,
                                           BlockNum                                 num,
                                           const std::function<void(BlockHeader&)>& change = {})
   {
      auto block = from.chain().get_block_by_num(num);
      REQUIRE(block.has_value());
      auto header = (*block)->block().header().unpack();
      if (change)
         change(header);
      return psio::shared_pssz<SignedBlock>(SignedBlock{Block{std::move(header)},
                                                        (*block)->signature().unpack(),
                                                        (*block)->auxConsensusData().unpack()});
   }

   struct Outcome
   {
      std::optional<BlockNum>    refusedAt;
      std::string                refusal;
      bool                       pending = false;
      std::vector<AccountNumber> services;
      std::size_t                producers = 0;
   };

   // The validator of a node that has no state, given the headers in
   // order until it refuses one
   Outcome validate(node_type& fresh, const Headers& headers)
   {
      Outcome result;
      auto    state = fresh.chain().light_validate();
      REQUIRE(state.prevBlockNum == 1);
      for (const auto& header : headers)
      {
         try
         {
            fresh.chain().push_light_header(state, header, fresh.consensus());
         }
         catch (std::exception& e)
         {
            result.refusedAt = header->block().header().unpack().blockNum;
            result.refusal   = e.what();
            return result;
         }
      }
      state.maybeAdvance();
      result.pending  = state.state.next.has_value();
      result.services = services(state.state.current);
      result.producers =
          std::visit([](const auto& c) { return c.producers.size(); }, state.state.current.data);
      return result;
   }
}  // namespace

// A chain of one producer has three changes one after the other: the
// verify service verify-x; verify-y, installed either when that change has
// ended or in the block after it, where the change is pending and verify-y
// waits for its end (L5); then a second producer. Each change has its
// record. A node that joins is given the headers of the three and takes
// them, by the records and by the rule a node sends headers before a
// snapshot by.
//
// Then the same headers with one made to announce what the rules refuse:
// a header inside a change that announces again (L6), a header that
// changes both sides and one whose claims are under a service the
// consensus does not have (L5).
TEST_CASE("consensus change: a node that joins takes the changes of a chain one after the other",
          "[consensus-change][light]")
{
   using namespace consensusChange;
   TEST_START(logger);
   const bool waited = GENERATE(false, true);
   INFO((waited ? "verify-y is installed while the change to verify-x is pending"
                : "verify-y is installed when the change to verify-x has ended"));

   boost::asio::io_context ctx;
   NodeSet<node_type>      nodes(ctx);
   nodes.add(makeAccounts({"a"}));
   nodes.add(AccountNumber{"client"});
   nodes.connect_all();
   boot<CftConsensus>(nodes[0], makeAccounts({"a"}));
   runFor(ctx, 3s);
   // Nodes with no state, connected to nobody: one validator each
   boost::asio::io_context apart;
   NodeSet<node_type>      fresh(apart);
   const auto              validator = [&]() -> node_type&
   {
      fresh.add(AccountNumber{"j" + std::to_string(fresh.nodes.size())});
      return fresh[fresh.nodes.size() - 1];
   };

   setVerify(nodes.getBlockContext(), "verify-x", "VerifyK1.wasm");
   const auto first = nodes[0].chain().get_head_state()->blockNum() + 1;
   runFor(ctx, waited ? 1s : 4s);
   setVerify(nodes.getBlockContext(), "verify-y", "VerifyR1.wasm");
   const auto second = nodes[0].chain().get_head_state()->blockNum() + 1;
   REQUIRE((second == first + 1) == waited);
   runFor(ctx, 6s);
   REQUIRE(!nodes[0].chain().get_head_state()->nextProducers);
   setProducers(nodes.getBlockContext(), cft("a", "client"));
   const auto third = nodes[0].chain().get_head_state()->blockNum() + 1;
   runFor(ctx, 15s);

   // The chain went on, on the producer and on the node that follows it
   // block by block, and has the services and the producers.
   const auto* head = nodes[0].chain().get_head_state();
   REQUIRE(!head->nextProducers);
   for (const auto& node : nodes.nodes)
      CHECK(head->blockId() == node->chain().get_head_state()->blockId());
   CHECK(services(head->producers->consensus) == accounts({"verify-x", "verify-y"}));
   CHECK(head->producers->size() == 2);
   const auto irreversible = nodes[0].chain().commit_index();
   REQUIRE(irreversible > third + 3);

   // What the blocks announced: each change has its own header, and
   // verify-y is not in the block that installed it where the first
   // change was pending then.
   std::vector<std::pair<BlockNum, Consensus>> announced;
   for (BlockNum num = first; num <= irreversible; ++num)
      if (auto header = headerOf(nodes[0], num)->block().header().unpack(); header.newConsensus)
         announced.push_back({num, *header.newConsensus});
   REQUIRE(announced.size() == 3);
   CHECK(announced[0].first == first);
   CHECK(services(announced[0].second) == accounts({"verify-x"}));
   if (waited)
      CHECK(announced[1].first > second);
   else
      CHECK(announced[1].first == second);
   CHECK(services(announced[1].second) == accounts({"verify-x", "verify-y"}));
   CHECK(announced[1].second.data == announced[0].second.data);
   CHECK(announced[2].first == third);
   CHECK(announced[2].second.services == announced[1].second.services);
   CHECK(announced[2].second.wasmConfig == announced[1].second.wasmConfig);

   // The records of the changes
   std::vector<BlockNum> byRecords;
   std::vector<BlockNum> starts;
   std::vector<BlockNum> ends;
   for (const auto& [key, bytes] : nodes[0].chain().lightRecords(DbId::producerChange))
   {
      const auto record = psio::from_pssz<ProducerChangeRecord>(bytes);
      starts.push_back(record.start);
      ends.push_back(record.end);
      for (BlockNum num : {record.start, record.commit, record.end})
         if (byRecords.empty() || num > byRecords.back())
            byRecords.push_back(num);
   }
   REQUIRE(starts ==
           std::vector<BlockNum>{2, announced[0].first, announced[1].first, announced[2].first});
   // (a change starts after the end of the one before it)
   for (std::size_t i = 1; i < starts.size(); ++i)
      CHECK(starts[i] > ends[i - 1]);
   // verify-y, where it waited, is announced by the first block after the
   // end of the change it waited for
   if (waited)
      CHECK(announced[1].first == ends[1] + 1);

   // The headers a node sends before a snapshot of the irreversible
   // block, to a peer that has nothing
   std::vector<BlockNum> bySnapshot;
   {
      const auto snapshot = nodes[0].chain().get_block_id(irreversible);
      BlockNum   prev     = 1;
      while (auto next = nodes[0].chain().get_next_light_header_num(prev, snapshot))
      {
         if (*next > irreversible)
            break;
         bySnapshot.push_back(*next);
         prev = *next;
      }
   }
   CHECK(bySnapshot == byRecords);

   const auto headers = [&](const std::vector<BlockNum>& nums, BlockNum changed = 0,
                            const std::function<void(BlockHeader&)>& change = {})
   {
      Headers result;
      for (auto num : nums)
         result.push_back(headerOf(nodes[0], num, num == changed ? change : nullptr));
      return result;
   };
   for (const auto* nums : {&byRecords, &bySnapshot})
   {
      const auto outcome = validate(validator(), headers(*nums));
      INFO("refused at block " << outcome.refusedAt.value_or(0) << ": " << outcome.refusal);
      REQUIRE(!outcome.refusedAt);
      CHECK(!outcome.pending);
      CHECK(outcome.services == accounts({"verify-x", "verify-y"}));
      CHECK(outcome.producers == 2);
   }

   // The same headers, one of them not the chain's
   const auto refused = [&](BlockNum num, const std::function<void(BlockHeader&)>& change)
   {
      const auto outcome = validate(validator(), headers(byRecords, num, change));
      CHECK(outcome.refusedAt == std::optional{num});
      return outcome.refusal;
   };
   // L6: the header that ends the first change announces again, whatever
   // it announces
   {
      const auto end = ends[1];
      REQUIRE(end > announced[0].first);
      REQUIRE(std::ranges::count(byRecords, end) == 1);
      CHECK(refused(end, [&](BlockHeader& header) { header.newConsensus = announced[0].second; }) ==
            changePending);
      CHECK(refused(end, [&](BlockHeader& header) { header.newConsensus = announced[1].second; }) ==
            changePending);
      CHECK(refused(end, [](BlockHeader& header) { header.newConsensus = Consensus{}; }) ==
            changePending);
   }
   // L5: the header that announces verify-y changes the producers too
   CHECK(refused(announced[1].first, [](BlockHeader& header)
                 { header.newConsensus->data = producers({"a", "b"}); }) == changesBoth);
   // the header that announces the second producer changes the wasm
   // configuration too
   CHECK(refused(announced[2].first, [](BlockHeader& header)
                 { header.newConsensus->wasmConfig.numExecutionMemories += 1; }) == changesBoth);
   // and its producers have claims under a service the consensus does
   // not have
   CHECK(refused(announced[2].first, [](BlockHeader& header)
                 { header.newConsensus->data = producers({"a", "client"}, "verify-z"); }) ==
         claimWithoutService);
}
