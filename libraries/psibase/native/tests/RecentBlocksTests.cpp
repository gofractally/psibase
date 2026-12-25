// The record of recent blocks as a node writes it
// (doc/consensus/claims-build.md, 2.2, and test 3 of 2.7): after block N
// the record holds N's id in each slot N writes, and nothing else of it
// changed. The blocks are made with the node's own library
// (BlockContext::writeRevision); the model is kept slot by slot from the
// rule's words: the number's low 7 bits, and the chain's first block also
// slot 128. (The slots of multiples of 8,192 are held by the rule's own
// test, libraries/psibase/common/tests/claims_vectors.cpp, and by the
// check of a row that a state delta brings, PsitriDatabaseTests.)

#include <psibase/BlockContext.hpp>
#include <psibase/ExecutionContext.hpp>
#include <psibase/Prover.hpp>
#include <psibase/Socket.hpp>
#include <psibase/SystemContext.hpp>
#include <psibase/TransactionContext.hpp>
#include <psibase/Watchdog.hpp>
#include <psibase/nativeTables.hpp>
#include <psibase/serviceEntry.hpp>
#include <psibase/stateDelta.hpp>

#include <catch2/catch_test_macros.hpp>

#include <cstdint>
#include <map>
#include <memory>
#include <optional>
#include <utility>
#include <vector>

#include "TempDirectory.hpp"

using namespace psibase;

namespace
{
   // (module
   //   (memory 1)
   //   (func (export "start") (param i64))
   //   (func (export "called") (param i64 i64 i64 i32 i32)))
   // (the entry points a service has since the host API of
   // doc/consensus/host-api.json: PsizamPolicy.cpp refuses a module whose
   // `called` is of another type when its code is stored)
   const unsigned char transactWasm[] = {0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00,
                                         // types: (i64) -> (), (i64, i64, i64, i32, i32) -> ()
                                         0x01, 0x0d, 0x02, 0x60, 0x01, 0x7e, 0x00, 0x60, 0x05, 0x7e,
                                         0x7e, 0x7e, 0x7f, 0x7f, 0x00,
                                         // functions: of type 0 and of type 1
                                         0x03, 0x03, 0x02, 0x00, 0x01,
                                         // memory: one page
                                         0x05, 0x03, 0x01, 0x00, 0x01,
                                         // exports: "start" is function 0, "called" is function 1
                                         0x07, 0x12, 0x02, 0x05, 's', 't', 'a', 'r', 't', 0x00,
                                         0x00, 0x06, 'c', 'a', 'l', 'l', 'e', 'd', 0x00, 0x01,
                                         // code: two empty bodies
                                         0x0a, 0x07, 0x02, 0x02, 0x00, 0x0b, 0x02, 0x00, 0x0b};

   const storage::database_config sizes{1ull << 27, 1ull << 27, 1ull << 27, 1ull << 27};

   // Every row of native table 30 in a state: key and value, in the order
   // of the keys
   using Record = std::vector<std::pair<std::vector<char>, std::vector<char>>>;
   Record recordOf(Database& db)
   {
      Record            record;
      std::vector<char> from{0, 30};
      while (auto next = db.kvGreaterEqualRaw(DbId::native, from, 2))
      {
         record.emplace_back(std::vector<char>(next->key.begin(), next->key.end()),
                             std::vector<char>(next->value.begin(), next->value.end()));
         from = record.back().first;
         from.push_back(0);
      }
      return record;
   }
}  // namespace

TEST_CASE("each block is written to its slots of the record of recent blocks", "[recent-blocks]")
{
   ExecutionContext::registerHostFunctions();
   TempDirectory  directory;
   SharedDatabase database{directory.path / "db", sizes};
   WasmCache      cache{16};
   SystemContext  system{database,
                         cache,
                         {},
                         std::make_shared<WatchdogManager>(),
                         std::make_shared<Sockets>(database)};
   auto           writer = database.createWriter();

   const BlockNum                      last = 262;
   std::map<std::uint8_t, Checksum256> model;
   std::vector<Checksum256>            ids;
   std::optional<StateDeltaRef>        previousDelta;
   for (BlockNum num = 2; num <= last; ++num)
   {
      INFO("block " << num);
      BlockContext bc{system, database.getHead(), writer, true};
      // (as a node makes its blocks: the record's rows are part of each
      // block's state delta)
      bc.makeDelta     = true;
      bc.previousDelta = previousDelta;
      // (no start-of-block transaction: the blocks after the first have
      // no transaction at all, and `transact` here has no entry for one)
      bc.start();
      if (num == 2)
      {
         GenesisActionData data;
         data.services.push_back(
             {.service   = transactionServiceNum,
              .flags     = CodeRow::isPrivileged,
              .vmType    = 0,
              .vmVersion = 1,
              .code      = {reinterpret_cast<const char*>(transactWasm),
                            reinterpret_cast<const char*>(transactWasm) + sizeof(transactWasm)}});
         Transaction transaction;
         transaction.actions.push_back(Action{.rawData = psio::to_pssz(data)});
         SignedTransaction trx;
         trx.transaction = psio::shared_pssz<Transaction>{transaction};
         TransactionTrace trace;
         bc.pushTransaction(std::move(trx), trace, std::nullopt, false, true);
         REQUIRE_FALSE(trace.error.has_value());
      }
      auto [revision, id] = bc.writeRevision(FixedProver{{}}, Claim{});
      database.setHead(*writer, revision);
      previousDelta = bc.deltaRef;
      ids.push_back(id);
      // (an id begins with its block's number)
      REQUIRE(id[3] == static_cast<std::uint8_t>(num));
      REQUIRE(id[2] == static_cast<std::uint8_t>(num >> 8));

      model[static_cast<std::uint8_t>(num % 128)] = id;
      if (num == 2)
         model[128] = id;

      Database   db{database, revision};
      auto       session = db.startRead();
      const auto record  = recordOf(db);
      REQUIRE(record.size() == model.size());
      auto row = record.begin();
      for (const auto& [slot, blockId] : model)
      {
         // The key: the table, index 0, the slot. The row: the slot and
         // the 32 bytes of the id.
         CHECK(row->first == std::vector<char>{0, 30, 0, static_cast<char>(slot)});
         std::vector<char> value{static_cast<char>(slot)};
         value.insert(value.end(), blockId.begin(), blockId.end());
         CHECK(row->second == value);
         ++row;
      }
   }
   // What the chain holds at the end: 128 recent blocks, each in the slot
   // of its number, and the first block in slot 128 although its own slot
   // was written again (by blocks 130 and 258)
   CHECK(model.size() == 129);
   CHECK(model[2] == ids[258 - 2]);
   CHECK(model[128] == ids[0]);
   CHECK(model[0] == ids[256 - 2]);
}
