// The chain of five blocks the Rust node recorded for a second
// implementation (rust/node/psinode-native/tests/data/index-block-vectors.txt)
// and a node to make and take such blocks with: what IndexBlockVectorsTests
// and the tester's test of its index work (programs/psitest/tests/index.cpp)
// share. A test's helpers: every name is the including file's own, and a
// check that fails is the including test's.
//
// PSIBASE_INDEX_BLOCK_VECTORS is the file's path.

#pragma once

#include <catch2/catch_test_macros.hpp>

#include <psibase/BlockContext.hpp>
#include <psibase/ExecutionContext.hpp>
#include <psibase/ForkDb.hpp>
#include <psibase/IndexThreads.hpp>
#include <psibase/Socket.hpp>
#include <psibase/TransactionContext.hpp>
#include <psibase/Watchdog.hpp>
#include <psibase/nativeTables.hpp>
#include <psibase/stateDelta.hpp>
#include <psio/key.hpp>
#include <psio/pssz.hpp>

#include <array>
#include <cstdint>
#include <fstream>
#include <map>
#include <memory>
#include <optional>
#include <span>
#include <string>
#include <utility>
#include <vector>

#include "TempDirectory.hpp"

namespace
{
   using namespace psibase;

   const bool registered = []
   {
      ExecutionContext::registerHostFunctions();
      return true;
   }();

   std::vector<char> unhex(const std::string& text)
   {
      if (text == "-")
         return {};
      REQUIRE(text.size() % 2 == 0);
      auto digit = [](char c) -> int
      {
         if (c >= '0' && c <= '9')
            return c - '0';
         if (c >= 'a' && c <= 'f')
            return c - 'a' + 10;
         FAIL("not a hexadecimal digit");
         return 0;
      };
      std::vector<char> result(text.size() / 2);
      for (std::size_t i = 0; i < result.size(); ++i)
         result[i] = static_cast<char>(digit(text[2 * i]) * 16 + digit(text[2 * i + 1]));
      return result;
   }

   // Bytes as the file has them ("-": none)
   template <typename Bytes>
   std::string hexOf(const Bytes& bytes)
   {
      static const char digits[] = "0123456789abcdef";
      std::string       result;
      for (auto c : bytes)
      {
         const auto b = static_cast<std::uint8_t>(c);
         result += digits[b >> 4];
         result += digits[b & 15];
      }
      return result.empty() ? "-" : result;
   }

   std::vector<std::string> fields(const std::string& line)
   {
      std::vector<std::string> result{""};
      for (char c : line)
         if (c == '\t')
            result.emplace_back();
         else
            result.back() += c;
      return result;
   }

   // The lines of the file that are not its head
   std::vector<std::string> readVectors()
   {
      std::ifstream in(PSIBASE_INDEX_BLOCK_VECTORS);
      REQUIRE(in.good());
      std::vector<std::string> result;
      std::string              text;
      while (std::getline(in, text))
         if (!text.empty() && text[0] != '#')
            result.push_back(text);
      return result;
   }

   // The file's blocks, in its order
   std::vector<Block> blocksOf(const std::vector<std::string>& lines)
   {
      std::vector<Block> result;
      for (const auto& line : lines)
      {
         auto f = fields(line);
         if (f[0] != "block")
            continue;
         REQUIRE(f.size() == 4);
         result.push_back(psio::from_pssz<Block>(unhex(f[3])));
      }
      return result;
   }

   // The lines the file has for block `num`, the block's own line first
   std::vector<std::string> linesOf(const std::vector<std::string>& lines, BlockNum num)
   {
      std::vector<std::string> result;
      for (const auto& line : lines)
         if (fields(line).at(1) == std::to_string(num))
            result.push_back(line);
      return result;
   }

   struct NullProver : Prover
   {
      std::vector<char> prove(std::span<const char>, const Claim&) const override { return {}; }
      bool              remove(const Claim&) override { return false; }
      void              get(std::vector<HeldKey>&) const override {}
      void              get(std::vector<ClaimKey>&) const override {}
   };

   // The record of a block: the count of its index requests and the
   // numbers of the events that failed; none if the block has no record
   std::optional<std::pair<std::uint32_t, std::vector<std::uint32_t>>> recordOf(const Block& block)
   {
      if (!block.failedEvents)
         return std::nullopt;
      auto record = unpackIndexRecord(*block.failedEvents);
      REQUIRE(record.has_value());
      std::vector<std::uint32_t> failed;
      for (std::uint32_t i = 0; i < record->count; ++i)
         if (record->failed.at(i / 64) >> (i % 64) & 1)
            failed.push_back(i);
      return std::pair{record->count, std::move(failed)};
   }

   // A record of `count` index requests of which these failed, as a block
   // carries it
   std::vector<char> recordWith(std::uint32_t count, std::initializer_list<std::uint32_t> failed)
   {
      IndexRecord record{.count = count, .failed = std::vector<std::uint64_t>((count + 63) / 64)};
      for (auto n : failed)
         record.failed.at(n / 64) |= std::uint64_t{1} << (n % 64);
      auto packed = packIndexRecord(record);
      REQUIRE(packed.has_value());
      return *packed;
   }

   // A node: a store, and the state of the last block it built or applied.
   // No block is signed.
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
      // A node that makes a state delta of every block it produces: the
      // header of the next names it. The last one made, and its bytes
      bool                         makesDeltas = false;
      std::optional<StateDeltaRef> lastDelta;
      std::vector<unsigned char>   lastDeltaBytes;

      // What psinode makes its index contexts with, on a node that is
      // asked to do it that way
      std::unique_ptr<SharedState> shared;

      // The index requests of its blocks are run at the join. `asPsinode`:
      // in contexts SharedState makes (makeIndexContext), as psinode's are
      explicit Node(bool asPsinode = false)
      {
         if (asPsinode)
            shared = std::make_unique<SharedState>(database, cache);
         system.indexPartition = std::make_shared<IndexPartition>(
             [this](bool metered)
             {
                auto ofThread = metered ? WasmCache::metered(16, nullptr) : cache;
                if (shared)
                   return shared->makeIndexContext(std::move(ofThread));
                auto context = std::make_unique<SystemContext>(
                    SystemContext{database, std::move(ofThread), {},
                                  std::make_shared<WatchdogManager>(),
                                  std::make_shared<Sockets>(database)});
                context->trace = false;
                return context;
             });
      }

      // The block of these transactions at `time` (none: the genesis
      // block's), produced here. `errors`: a transaction may fail, and is
      // then no part of the block; what each ended with is put there.
      std::pair<Block, Checksum256> produce(
          std::optional<BlockTime>                            time,
          const std::vector<psio::shared_pssz<Transaction>>& transactions,
          std::vector<std::optional<std::string>>*            errors = nullptr)
      {
         BlockContext block{system, revision, writer, true};
         block.keepUiEvents = true;
         if (makesDeltas)
         {
            block.makeDelta     = true;
            block.previousDelta = lastDelta;
         }
         // (as the Rust test made them: without the start-of-block call a
         // node makes before a block's transactions)
         block.start(time);
         for (const auto& transaction : transactions)
         {
            SignedTransaction signedTransaction;
            signedTransaction.transaction = transaction;
            TransactionTrace trace;
            if (errors)
            {
               try
               {
                  block.pushTransaction(std::move(signedTransaction), trace, std::nullopt, true,
                                        true);
               }
               catch (const std::exception& e)
               {
                  if (!trace.error)
                     trace.error = e.what();
               }
               errors->push_back(trace.error);
               continue;
            }
            block.pushTransaction(std::move(signedTransaction), trace, std::nullopt, true, true);
            INFO(trace.error.value_or("(no error)"));
            REQUIRE(!trace.error);
         }
         auto [after, id] = block.writeRevision(NullProver{}, Claim{});
         revision         = after;
         if (makesDeltas)
         {
            lastDelta      = block.deltaRef;
            lastDeltaBytes = block.delta;
         }
         return {block.current, id};
      }

      // Applies a block another node produced. Throws what refuses it;
      // the node is then as it was. `ofTheChain`: the block is one that
      // may become the head, as every block a node's ForkDb runs is.
      Checksum256 apply(Block block, bool ofTheChain = true)
      {
         BlockContext context{system, revision, writer, false};
         context.keepUiEvents = ofTheChain;
         context.start(std::move(block));
         // (with no check of its transactions' proofs: none of them
         // changes a claim gas pair)
         context.execAllInBlock(std::nullopt);
         auto [after, id] = context.writeRevision(NullProver{}, Claim{});
         revision         = after;
         return id;
      }

      // A row written to the state of the head between blocks, outside
      // any block: as a tester's kvPut and commitState write one
      template <typename K, typename V>
      void put(DbId id, const K& key, const V& value)
      {
         BlockContext context{system, revision, writer, true};
         auto         status = context.db.kvGet<StatusRow>(StatusRow::db, statusKey());
         REQUIRE(status.has_value());
         REQUIRE(status->head.has_value());
         context.db.kvPut(id, key, value);
         revision = context.session.writeRevision(status->head->blockId);
      }

      // The row a block has in the node's block log
      std::vector<char> storedRow(BlockNum num)
      {
         Database db{database, revision};
         auto     session = db.startRead();
         auto     row     = db.kvGetRaw(DbId::blockLog, psio::encode(psio::key{}, num));
         REQUIRE(row.has_value());
         return {row->begin(), row->end()};
      }

      // Why the node refuses a block; none if it takes it (it is then
      // applied)
      std::optional<std::string> refuses(Block block)
      {
         try
         {
            apply(std::move(block));
         }
         catch (const std::exception& e)
         {
            return e.what();
         }
         return std::nullopt;
      }

      using Rows = std::map<std::vector<char>, std::vector<char>>;
      // Every row of a database of the node's state
      Rows rows(DbId id)
      {
         Rows              result;
         Database          db{database, revision};
         auto              session = db.startRead();
         std::vector<char> from;
         while (auto found = db.kvGreaterEqualRaw(id, from, 0))
         {
            from.assign(found->key.begin(), found->key.end());
            result[from].assign(found->value.begin(), found->value.end());
            from.push_back(0);
         }
         return result;
      }
      std::array<Rows, 3> events()
      {
         return {rows(DbId::events1), rows(DbId::events2), rows(DbId::events3)};
      }
      snapshot::StateChecksum checksum() { return BuildStateChecksum{revision, database}(); }

      // What the file says of a node after a block: its lines for it
      std::vector<std::string> lines(const Block& block, const Checksum256& id)
      {
         const auto               num = std::to_string(block.header.blockNum);
         std::vector<std::string> result;
         result.push_back("block\t" + num + "\t" + hexOf(id) + "\t" + hexOf(psio::to_pssz(block)));
         // (the time is the count the header holds: seconds since
         // gofractally/psibase#2581, microseconds before it. The file's
         // "header" lines hold the same count.)
         result.push_back("header\t" + num + "\t" + std::to_string(secondsOf(block.header.time)) +
                          "\t" + hexOf(block.header.previous) + "\t" + hexOf(block.header.trxHash) +
                          "\t" + hexOf(block.header.eventMerkleRoot));
         if (auto record = recordOf(block))
         {
            std::string failed;
            for (auto n : record->second)
               failed += (failed.empty() ? "" : ",") + std::to_string(n);
            result.push_back("record\t" + num + "\t" + std::to_string(record->first) + "\t" +
                             (failed.empty() ? "-" : failed));
         }
         else
            result.push_back("record\t" + num + "\tnone\t-");
         {
            Database db{database, revision};
            auto     session = db.startRead();
            for (DbId events : {DbId::events1, DbId::events2, DbId::events3})
            {
               std::vector<char> from;
               while (auto found = db.kvGreaterEqualRaw(events, from, 0))
               {
                  result.push_back("row\t" + num + "\t" +
                                   std::to_string(static_cast<std::uint32_t>(events)) + "\t" +
                                   hexOf(found->key) + "\t" + hexOf(found->value));
                  from.assign(found->key.begin(), found->key.end());
                  from.push_back(0);
               }
            }
         }
         auto checksum = BuildStateChecksum{revision, database}();
         result.push_back("checksum\t" + num + "\t" + hexOf(psio::to_pssz(checksum)));
         return result;
      }
   };
}  // namespace
