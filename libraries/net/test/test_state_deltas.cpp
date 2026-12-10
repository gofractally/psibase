// State deltas in the node (doc/consensus/state-deltas.md, sections 1 and
// 6): every block's delta is made, filed and named by the next header, and
// a block whose header names another is refused.

#include <psibase/bft.hpp>
#include <psibase/cft.hpp>

#include <psibase/log.hpp>
#include <psibase/mock_routing.hpp>
#include <psibase/mock_timer.hpp>
#include <psibase/node.hpp>
#include <psibase/stateDelta.hpp>

#include <boost/asio/io_context.hpp>

#include <fstream>

#include <catch2/catch_all.hpp>

#include "test_util.hpp"

using namespace psibase::net;
using namespace psibase;
using namespace psibase::test;
using namespace std::literals::chrono_literals;

namespace
{
   using bft_node = node<null_link, mock_routing, bft_consensus, ForkDb>;
   using cft_node = node<null_link, mock_routing, cft_consensus, ForkDb>;

   std::optional<std::vector<unsigned char>> fileOf(ForkDb& chain, const Checksum256& id)
   {
      std::ifstream in{chain.deltaFile(id), std::ios::binary};
      if (!in)
         return std::nullopt;
      return std::vector<unsigned char>{std::istreambuf_iterator<char>{in},
                                        std::istreambuf_iterator<char>{}};
   }
}  // namespace

TEST_CASE("state deltas: every header names the delta of the block before", "[deltas]")
{
   TEST_START(logger);

   boost::asio::io_context ctx;
   NodeSet<cft_node>       nodes(ctx);
   auto                    producers = makeAccounts({"a", "b", "c"});
   for (auto prod : producers)
      nodes.add(prod);
   for (int i = 0; i < 3; ++i)
      nodes[i].chain().stateDeltas = true;
   // one of them takes its blocks in parts
   nodes[2].network().ask_compressed = true;
   nodes.connect_all();
   boot<CftConsensus>(nodes[0], producers);

   runFor(ctx, 2min);

   auto final_state = nodes[0].chain().get_head_state();
   CHECK(final_state->blockId() == nodes[1].chain().get_head_state()->blockId());
   CHECK(final_state->blockId() == nodes[2].chain().get_head_state()->blockId());
   const auto last = final_state->info.header.blockNum;
   REQUIRE(last > 60);

   std::size_t withRows = 0;
   for (BlockNum num = 2; num <= last; ++num)
   {
      INFO("block " << num);
      auto block = nodes[0].chain().get_block_by_num(num);
      REQUIRE(block);
      auto header = (*block)->block().header().unpack();
      auto id     = BlockInfo{header}.blockId;
      // the same file on every node, and it is the block's delta
      auto file = fileOf(nodes[0].chain(), id);
      REQUIRE(file);
      for (int i = 1; i < 3; ++i)
      {
         auto other = fileOf(nodes[i].chain(), id);
         REQUIRE(other);
         CHECK(*other == *file);
      }
      state_delta::Reader reader{*file};
      CHECK(reader.first() == num);
      CHECK(reader.last() == num);
      // 14 bytes are a delta with no row; the status row is in every one
      CHECK(file->size() > 14);
      if (file->size() > 200)
         ++withRows;

      if (num == 2)
      {
         // The first block of a chain names none
         CHECK(!header.previousDelta.has_value());
      }
      if (num < last)
      {
         auto next = nodes[0].chain().get_block_by_num(num + 1);
         REQUIRE(next);
         auto named = (*next)->block().header().previousDelta().unpack();
         REQUIRE(named.has_value());
         auto ref = state_delta::fileId(*file).ref;
         CHECK(named->id == ref.id);
         CHECK(named->size == ref.size);
         CHECK(named->size == file->size());
      }
   }
   // (the boot block's delta has the services)
   CHECK(withRows >= 1);

   // Section 5, rule 3: the deltas alone, applied in order to a database
   // with no state, give the state of the head, row for row. So a delta
   // holds every change its block made to `native` and `service`.
   {
      TempDatabase scratch;
      auto         system = scratch.getSystemContext();
      auto         writer = system->sharedDatabase.createWriter();
      Database     joined{system->sharedDatabase, system->sharedDatabase.emptyRevision()};
      auto         session = joined.startWrite(writer);
      std::uint64_t parts = 0, removes = 0;
      for (BlockNum num = 2; num <= last; ++num)
      {
         auto id   = nodes[0].chain().get_block_id(num);
         auto file = fileOf(nodes[0].chain(), id);
         REQUIRE(file);
         auto applied = state_delta::apply(joined, *file);
         CHECK(applied.first == num);
         removes += applied.records[1];
         parts += applied.records[2];
      }
      // (most blocks change a few bytes of the status row)
      CHECK(parts > 60);
      Database state{nodes.nodes[0]->system->sharedDatabase, final_state->revision};
      auto     reading = state.startRead();
      for (auto db : {DbId::native, DbId::service})
      {
         std::vector<char> key;
         std::size_t       rows = 0;
         while (true)
         {
            auto mine   = joined.kvGreaterEqualRaw(db, key, 0);
            auto theirs = state.kvGreaterEqualRaw(db, key, 0);
            REQUIRE(mine.has_value() == theirs.has_value());
            if (!mine)
               break;
            REQUIRE(std::ranges::equal(mine->key, theirs->key));
            REQUIRE(std::ranges::equal(mine->value, theirs->value));
            key.assign(mine->key.begin(), mine->key.end());
            key.push_back(0);
            ++rows;
         }
         INFO("database " << int(db));
         // (this chain is thin: its boot installs nothing in `service`,
         // so the rows compared are the native ones)
         if (db == DbId::native)
            CHECK(rows >= 3);
      }
      // the state says which block it is the state of (rule 4)
      auto status = joined.kvGet<StatusRow>(StatusRow::db, statusKey());
      REQUIRE(status);
      REQUIRE(status->head);
      CHECK(status->head->blockId == final_state->blockId());
   }

   // Section 6a: the checksum a producer signs for the state of a block
   // carries what names the block's delta (headDelta), which the state
   // itself does not hold. It is what the next header will name, and the
   // same on every node. This chain has no index thread, so the checksum
   // has no eventsRoots.
   {
      auto file = fileOf(nodes[0].chain(), final_state->blockId());
      REQUIRE(file);
      auto                                   ref = state_delta::fileId(*file).ref;
      std::optional<snapshot::StateChecksum> first;
      for (int i = 0; i < 3; ++i)
      {
         INFO("node " << i);
         auto checksum = nodes[i].chain().snapshot_builder(nodes[i].chain().get_head_state())();
         REQUIRE(checksum.headDelta.has_value());
         CHECK(checksum.headDelta->id == ref.id);
         CHECK(checksum.headDelta->size == ref.size);
         CHECK(!checksum.eventsRoots.has_value());
         CHECK(checksum.isCanonical());
         if (first)
            CHECK(checksum == *first);
         else
            first = checksum;
      }
      // The member is under the signature: the same roots with another
      // delta, or with none, are signed as other bytes
      auto other = *first;
      other.headDelta->size += 1;
      auto none = *first;
      none.headDelta.reset();
      auto preimage = [](const snapshot::StateChecksum& checksum)
      {
         snapshot::StateSignatureInfo info{checksum};
         std::span<const char>        bytes = info;
         return std::vector<char>(bytes.begin(), bytes.end());
      };
      CHECK(preimage(other) != preimage(*first));
      CHECK(preimage(none) != preimage(*first));
   }
}

TEST_CASE("state deltas: a block whose header names another delta is refused", "[deltas]")
{
   TEST_START(logger);

   boost::asio::io_context ctx;
   NodeSet<bft_node>       nodes{ctx};
   nodes.add(makeAccounts({"a", "main"}));
   nodes[0].chain().stateDeltas = true;
   nodes.partition(NetworkPartition::all());
   boot<BftConsensus>(nodes[0], makeAccounts({"a", "b", "c", "d"}));
   runFor(ctx, 1s);

   auto& chain  = nodes[0].chain();
   auto  head   = [&] { return chain.get_head_state()->info.blockId; };
   auto  rootId = head();
   auto  own    = chain.deltaOf(chain.get_head_state());
   REQUIRE(own.has_value());

   auto bare = makeBlock(nodes.nodes[0]->head(), "b", 5);
   auto with = [&](std::optional<StateDeltaRef> ref)
   {
      SignedBlock copy                 = bare.block.block->unpack();
      copy.block.header.previousDelta = ref;
      return BlockMessage{copy};
   };
   auto send = [&](const auto& message)
   {
      nodes[1].sendto(nodes[0].producer_name(), message);
      ctx.poll();
      nodes[1].sendto(nodes[0].producer_name(), makeViewChange("b", 5));
      nodes[1].sendto(nodes[0].producer_name(), makeViewChange("d", 5));
      ctx.poll();
   };

   // none, another id, another size
   send(with(std::nullopt));
   CHECK(head() == rootId);
   auto wrong = *own;
   wrong.id[31] ^= 1;
   send(with(wrong));
   CHECK(head() == rootId);
   wrong = *own;
   wrong.size += 1;
   send(with(wrong));
   CHECK(head() == rootId);

   // the one this node made
   auto good = with(own);
   send(good);
   CHECK(head() == BlockInfo{good.block->block().header().unpack()}.blockId);
   CHECK(fileOf(chain, head()).has_value());
}
