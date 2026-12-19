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
#include <psibase/stateDeltaMerger.hpp>
#include <psibase/stateDeltaStream.hpp>

#include <boost/asio/io_context.hpp>

#include <chrono>
#include <fstream>
#include <mutex>
#include <thread>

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
         CHECK_THAT(*other, sameBytesAs(*file));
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

   // Section 6: what names a block's delta is in the block's entry in the
   // node's store, on every node, for as long as the entry is there: the
   // id and the size of the file. The head has it.
   for (int i = 0; i < 3; ++i)
   {
      INFO("node " << i);
      auto&       shared = nodes.nodes[i]->system->sharedDatabase;
      auto        writer = shared.createWriter();
      std::size_t kept   = 0;
      for (BlockNum num = 2; num <= last; ++num)
      {
         INFO("block " << num);
         auto id     = nodes[0].chain().get_block_id(num);
         auto stored = shared.getDeltaRef(*writer, id);
         if (!shared.getRevision(*writer, id))
         {
            // the reference went with the entry
            CHECK(!stored.has_value());
            continue;
         }
         ++kept;
         auto file = fileOf(nodes[i].chain(), id);
         REQUIRE(file);
         auto ref = state_delta::fileId(*file).ref;
         REQUIRE(stored.has_value());
         CHECK(stored->id == ref.id);
         CHECK(stored->size == ref.size);
      }
      CHECK(kept >= 1);
      CHECK(kept < last - 1);
      CHECK(shared.getDeltaRef(*writer, final_state->blockId()).has_value());
   }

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
   ScriptedProducers roles;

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

namespace
{
   // Stops a node as a kill does and starts it again on its database.
   // `between` runs while the node is down.
   template <typename Node>
   void restart(NodeSet<Node>&               nodes,
                std::size_t                  index,
                AccountNumber                producer,
                const std::function<void()>& between)
   {
      auto& ctx = nodes.ctx;
      nodes[index].async_shutdown(false);
      nodes[index].consensus().cancel();
      nodes[index]._record_timer.cancel();
      for (std::size_t i = 0; i < nodes.nodes.size(); ++i)
         if (i != index)
            NodeSet<Node>::adjust_connection(nodes[index], nodes[i], false, {});
      ctx.restart();
      ctx.poll();
      ctx.restart();
      TempDatabase db = nodes.nodes[index]->db;
      nodes.nodes[index].reset();
      between();
      // (psinode turns deltas on before the node has its name: a node that
      // is the chain's only producer opens a block as soon as it has it)
      nodes.nodes[index] = std::make_unique<TestNode<Node>>(
          ctx, producer, std::make_shared<CompoundProver>(), std::move(db),
          std::filesystem::path{}, [](Node& node) { node.chain().stateDeltas = true; });
   }
}  // namespace

// Section 6, "At start": the head's entry has the reference and the file of
// the delta is gone. The node goes on: it holds the header of the next
// block to the reference in its store.
TEST_CASE("state deltas: after a stop a node checks the next header by the reference in its store",
          "[deltas]")
{
   TEST_START(logger);

   boost::asio::io_context ctx;
   NodeSet<cft_node>       nodes(ctx);
   auto                    producers = makeAccounts({"a", "b", "c"});
   for (auto prod : producers)
      nodes.add(prod);
   for (int i = 0; i < 3; ++i)
      nodes[i].chain().stateDeltas = true;
   nodes.connect_all();
   boot<CftConsensus>(nodes[0], producers);
   runFor(ctx, 30s);

   const std::size_t stopped = 2;
   const auto        headId  = nodes[stopped].chain().get_head_state()->blockId();
   const auto        headNum = nodes[stopped].chain().get_head_state()->blockNum();
   REQUIRE(headNum > 5);
   const auto ref = nodes[stopped].chain().deltaOf(nodes[stopped].chain().get_head_state());
   REQUIRE(ref.has_value());
   const auto file = nodes[stopped].chain().deltaFile(headId);
   REQUIRE(std::filesystem::exists(file));

   // the file of the head's delta is lost while the node is down
   restart(nodes, stopped, producers[stopped], [&] { std::filesystem::remove(file); });

   auto& chain = nodes[stopped].chain();
   REQUIRE(chain.get_head_state()->blockId() == headId);
   CHECK(!fileOf(chain, headId).has_value());
   // nothing in memory and no file: the store
   auto named = chain.deltaOf(chain.get_head_state());
   REQUIRE(named.has_value());
   CHECK(*named == *ref);

   nodes.connect_all();
   runFor(ctx, 30s);
   auto final_state = nodes[0].chain().get_head_state();
   CHECK(final_state->blockNum() > headNum + 5);
   CHECK(chain.get_head_state()->blockId() == final_state->blockId());
   // the block it stopped on is in its chain, and the next one names the
   // delta the store named
   CHECK(chain.get_block_id(headNum) == headId);
   auto next = chain.get_block_by_num(headNum + 1);
   REQUIRE(next);
   auto previousDelta = (*next)->block().header().previousDelta().unpack();
   REQUIRE(previousDelta.has_value());
   CHECK(*previousDelta == *ref);
}

// The same for a producer: the block it makes after the stop names the
// delta of its head by the reference in its store.
TEST_CASE("state deltas: after a stop a producer names its head's delta by the reference in its store",
          "[deltas]")
{
   TEST_START(logger);

   boost::asio::io_context ctx;
   NodeSet<cft_node>       nodes(ctx);
   auto                    producers = makeAccounts({"a"});
   nodes.add(producers[0]);
   nodes[0].chain().stateDeltas = true;
   boot<CftConsensus>(nodes[0], producers);
   runFor(ctx, 10s);

   const auto headId  = nodes[0].chain().get_head_state()->blockId();
   const auto headNum = nodes[0].chain().get_head_state()->blockNum();
   REQUIRE(headNum > 5);
   const auto ref = nodes[0].chain().deltaOf(nodes[0].chain().get_head_state());
   REQUIRE(ref.has_value());
   const auto file = nodes[0].chain().deltaFile(headId);
   REQUIRE(std::filesystem::exists(file));

   restart(nodes, 0, producers[0], [&] { std::filesystem::remove(file); });

   auto& chain = nodes[0].chain();
   REQUIRE(chain.get_head_state()->blockId() == headId);
   runFor(ctx, 30s);
   CHECK(chain.get_head_state()->blockNum() > headNum + 5);
   CHECK(chain.get_block_id(headNum) == headId);
   auto next = chain.get_block_by_num(headNum + 1);
   REQUIRE(next);
   auto previousDelta = (*next)->block().header().previousDelta().unpack();
   REQUIRE(previousDelta.has_value());
   CHECK(*previousDelta == *ref);
   // (the file of the head's delta was not made again: nothing asks it)
   CHECK(!fileOf(chain, headId).has_value());
}

// Section 1, rule 6: a node that has no reference of the delta of its head
// neither runs nor produces the next block. No way of getting a state
// leaves a node there; here the chain so far was run without deltas, so
// its entries have none.
TEST_CASE("state deltas: a node without the reference of its head's delta does not run the next block",
          "[deltas]")
{
   TEST_START(logger);
   ScriptedProducers roles;

   boost::asio::io_context ctx;
   NodeSet<bft_node>       nodes{ctx};
   nodes.add(makeAccounts({"a", "main"}));
   nodes.partition(NetworkPartition::all());
   boot<BftConsensus>(nodes[0], makeAccounts({"a", "b", "c", "d"}));
   runFor(ctx, 1s);

   auto& chain  = nodes[0].chain();
   auto  head   = [&] { return chain.get_head_state()->info.blockId; };
   auto  rootId = head();
   chain.stateDeltas = true;
   const auto text = "this node has no reference of the state delta of block " +
                     loggers::to_string(rootId);
   CHECK_THROWS_WITH(chain.deltaOf(chain.get_head_state()),
                     Catch::Matchers::ContainsSubstring(text));

   // a block on it is not run, whatever its header names
   auto bare = makeBlock(nodes.nodes[0]->head(), "b", 5);
   auto with = [&](std::optional<StateDeltaRef> ref)
   {
      SignedBlock copy                = bare.block.block->unpack();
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
   send(with(std::nullopt));
   CHECK(head() == rootId);
   send(with(StateDeltaRef{Checksum256{}, 14}));
   CHECK(head() == rootId);
}

TEST_CASE("state deltas: a producer without the reference of its head's delta does not produce",
          "[deltas]")
{
   TEST_START(logger);

   boost::asio::io_context ctx;
   NodeSet<cft_node>       nodes(ctx);
   auto                    producers = makeAccounts({"a"});
   nodes.add(producers[0]);
   boot<CftConsensus>(nodes[0], producers);
   runFor(ctx, 10s);

   auto& chain = nodes[0].chain();
   auto  head  = [&] { return chain.get_head_state()->blockId(); };
   // (a block may be open: the one being made closes as a block without a delta)
   chain.stateDeltas = true;
   Logged logged;
   // Nothing leaves the handler of the block timer: the node stays up
   CHECK_NOTHROW(runFor(ctx, 5s));
   const auto stuck = head();
   const auto text  = "Failed to start a block: this node has no reference of the state delta of "
                      "block " +
                      loggers::to_string(stuck);
   // no block is left open, and none is made on that head
   CHECK(chain.getBlockContext() == nullptr);
   // It says so at the first failure and 1 and 3 s after it (rule 6:
   // each wait twice the one before), not each time it tries
   CHECK(logged.count(text) == 3);
   REQUIRE(nodes[0].start_failure);
   const auto since = nodes[0].start_failure->since;
   CHECK(nodes[0].start_failure->error ==
         std::string_view{text}.substr(std::string_view{"Failed to start a block: "}.size()));
   CHECK_NOTHROW(runFor(ctx, 15s));
   CHECK(head() == stuck);
   CHECK(chain.getBlockContext() == nullptr);
   // it tries once a block time, and has said so at 7 and 15 s too
   REQUIRE(nodes[0].start_failure);
   CHECK(nodes[0].start_failure->since == since);
   CHECK(nodes[0].start_failure->attempts >= 18);
   CHECK(nodes[0].start_failure->attempts <= 21);
   CHECK(nodes[0].start_failure->logged == 5);
   CHECK(logged.count(text) == 5);
   CHECK(logged.count("A block starts again") == 0);
   // It is still the producer and still trying: when a block can be
   // opened again (here: a chain that names no deltas), it produces
   chain.stateDeltas = false;
   CHECK_NOTHROW(runFor(ctx, 5s));
   CHECK(chain.get_head_state()->blockNum() >= getBlockNum(stuck) + 3);
   CHECK(logged.count(text) == 5);
   CHECK(!nodes[0].start_failure);
   CHECK(logged.count("A block starts again (block " + std::to_string(getBlockNum(stuck) + 1) +
                      "), after ") == 1);
}

// The merge thread of a node (doc/consensus/state-deltas.md, section 12)
// on a node that makes blocks: it finishes the set of every checkpoint
// that is irreversible, from the node's own files, reading the status row
// and the block log with a session of its own while the node goes on;
// its sets are those a merger makes from the same block deltas by
// itself. Then with the slot given to the node: the producer commits to
// each set as it is finished, its blocks take the commit and reveal the
// set, and the set is attested (doc/consensus/delta-set-attestation.md).
TEST_CASE("state deltas: the merge thread makes each checkpoint's set and the producer attests it",
          "[deltas][merge-thread]")
{
   TEST_START(logger);
   namespace sd = psibase::state_delta;

   boost::asio::io_context ctx;
   NodeSet<cft_node>       nodes(ctx);
   auto                    producers = makeAccounts({"a"});
   nodes.add(producers);
   nodes[0].chain().stateDeltas = true;
   boot<CftConsensus>(nodes[0], producers);
   runFor(ctx, 50s);

   auto&      node   = nodes[0];
   auto&      chain  = node.chain();
   auto       shared = nodes.nodes[0]->system->sharedDatabase;
   const auto deltas = sd::deltasDirectory(shared.directory());
   const sd::Parameters params{.fanOut = 4, .lowestLevel = 1, .rate = 100000000};
   auto                 readBytes = [](const std::filesystem::path& path)
   {
      std::ifstream in{path, std::ios::binary};
      REQUIRE(in.good());
      return sd::Bytes{std::istreambuf_iterator<char>{in}, std::istreambuf_iterator<char>{}};
   };
   auto setFile = [&](std::uint32_t checkpoint)
   {
      char name[16];
      std::snprintf(name, sizeof(name), "%08x.set", checkpoint);
      return sd::setsDirectory(deltas) / name;
   };
   // The last checkpoint the head's own header says is irreversible
   auto lastCheckpoint = [&]() -> std::uint32_t
   {
      const auto irreversible = chain.get_head_state()->info.header.commitNum;
      return (irreversible + 1) / 4 * 4 - 1;
   };
   // (real time: the thread is a thread)
   auto waitFor = [](auto&& done)
   {
      for (int i = 0; i < 3000; ++i)
      {
         if (done())
            return true;
         std::this_thread::sleep_for(std::chrono::milliseconds(10));
      }
      return false;
   };

   const auto expected = lastCheckpoint();
   REQUIRE(expected >= 39);
   {
      sd::MergeThread thread{shared, deltas, params};
      REQUIRE(waitFor([&]
                      {
                         auto last = thread.slot->last();
                         return last && last->first == expected;
                      }));
      CHECK(!thread.stopped());
      // A merger by itself over the same block deltas: the same sets
      const auto reference = deltas / "reference";
      sd::Merger merger{params, reference};
      for (std::uint32_t checkpoint = 3; checkpoint <= expected; checkpoint += 4)
      {
         const auto set = merger.checkpoint(
             checkpoint, [&](std::uint32_t number)
             { return readBytes(sd::blockDeltaFile(deltas, chain.get_block_id(number))); });
         INFO(set.line());
         CHECK_THAT(readBytes(setFile(checkpoint)), sameBytesAs(set.directory));
         for (const auto& entry : set.entries)
            CHECK_THAT(readBytes(sd::fileOf(sd::mergedDirectory(deltas), entry.file.ref.id)),
                       sameBytesAs(readBytes(sd::fileOf(reference, entry.file.ref.id))));
         if (checkpoint == expected)
         {
            const auto finished = thread.slot->get();
            REQUIRE(finished.has_value());
            CHECK(finished->set == set);
            CHECK(sd::Schedule::fromText(finished->state, [](auto words)
                                         { return words[0] == "ready"; }) == merger.schedule);
         }
      }
      // (a base stands, and four deltas of level 1 were merged to one of
      // level 2: the first block's delta is large, so the base does not
      // move while the chain is this short)
      CHECK(merger.schedule.entries.front().rank.base);
      CHECK(std::ranges::any_of(merger.schedule.entries, [](const sd::Standing& entry)
                                { return entry.rank == sd::Rank::of(2); }));
      std::filesystem::remove_all(reference);
      // No commit without the slot
      runFor(ctx, 4s);
      CHECK(node.delta_attest_state().commitsMade == 0);
      CHECK(!node.delta_set_attested().has_value());
   }

   // A thread that starts again goes on from its state; the node has its
   // slot now. (No grace time: what an attested set has replaced goes at
   // the thread's next pass.)
   {
      sd::MergeThread thread{shared, deltas, params, 0};
      REQUIRE(thread.slot->last().has_value());
      CHECK(thread.slot->last()->first >= expected);
      node.delta_set_slot = thread.slot;
      std::optional<std::pair<BlockNum, DeltaSetRef>> attested;
      for (int i = 0; i < 400; ++i)
      {
         runFor(ctx, 1s);
         attested = node.delta_set_attested();
         // (a set of a checkpoint the thread finished after the slot was given)
         if (attested && attested->second.through > expected + 8)
            break;
         // The node reads the slot after each block and never waits for
         // the thread, and it commits once to each checkpoint it sees
         // there. A thread that is two checkpoints behind when a block is
         // made shows the node the later one only, and the count of the
         // node's commits below would then be the load of the machine. So
         // the test's clock waits for the thread (real time) before the
         // next block: the node sees each checkpoint's set.
         REQUIRE(waitFor([&]
                         {
                            auto last = thread.slot->last();
                            return last && last->first >= lastCheckpoint();
                         }));
      }
      REQUIRE(attested.has_value());
      const auto [block, set] = *attested;
      INFO("attested: the set at block " << set.through << ", revealed by block " << block);
      CHECK(set.through > expected + 8);
      CHECK((set.through + 1) % 4 == 0);
      // It is the set the thread wrote for that checkpoint
      const auto directory = readBytes(setFile(set.through));
      CHECK(sha256(directory.data(), directory.size()) == set.id);
      // and the chain has it: revealed by that block, attested in the state
      auto revealing = chain.get_block_by_num(block);
      REQUIRE(revealing.has_value());
      CHECK(revealing->unpack().block.header.deltaSet == std::optional{set});
      const auto row = chain.deltaAttestRowAtHead();
      REQUIRE(row.attested.has_value());
      CHECK(row.attested->through >= set.through);
      CHECK(node.delta_attest_state().commitsMade >= 3);
      CHECK(!thread.stopped());
      node.delta_set_slot.reset();

      // What the attested set has replaced is removed
      // (doc/consensus/delta-set-attestation.md, section 11): the older
      // sets, the merged deltas they alone named, and the deltas of the
      // blocks below the attested checkpoint. The chain stands still
      // here, so the attested set does.
      const auto through = row.attested->through;
      CHECK(row.attestedAt <= chain.commit_index());
      CHECK(sd::prune::irreversibleOf(deltas) == chain.commit_index());
      auto olderThere = [&]
      {
         for (std::uint32_t checkpoint = 3; checkpoint < through; checkpoint += 4)
            if (std::filesystem::exists(sd::scheduleFile(sd::setsDirectory(deltas), checkpoint)) ||
                std::filesystem::exists(setFile(checkpoint)))
               return true;
         for (std::uint32_t number = 2; number < through; ++number)
            if (std::filesystem::exists(sd::blockDeltaFile(deltas, chain.get_block_id(number))))
               return true;
         return false;
      };
      REQUIRE(waitFor([&] { return !olderThere(); }));
      CHECK(!thread.stopped());
      const auto held = sd::prune::heldOf(deltas);
      CHECK(held.removedFiles >= (through - 3) / 4 * 2 + (through - 2));
      CHECK(held.freedBytes > 0);
      CHECK(held.waitingBytes == 0);
   }
   // With the thread stopped: every set that is kept has every file it
   // names, each of its id and size, and no merged delta is left that
   // nothing names
   {
      const auto row     = chain.deltaAttestRowAtHead();
      const auto through = row.attested->through;
      const auto [checked, unnamed] = sd::prune::check(deltas);
      REQUIRE(!checked.empty());
      CHECK(checked.front().checkpoint == through);
      CHECK(checked.front().id == row.attested->id);
      for (const auto& path : unnamed)
      {
         // (a merge that was under way when the thread stopped)
         INFO(path.string());
         CHECK(path.extension() == ".partial");
      }
      for (std::uint32_t number = through; number <= chain.get_head()->blockNum; ++number)
      {
         INFO("block " << number);
         CHECK(std::filesystem::exists(sd::blockDeltaFile(deltas, chain.get_block_id(number))));
      }
      // A joiner that asks this node for a set from before the attested
      // one is told what became of the older ones. (A node that removed
      // nothing and has no older set says that: test_delta_join.cpp.)
      CHECK(sd::prune::heldOf(deltas).removedFiles > 0);
      std::vector<sd::Bytes> frames;
      sd::serve(
          shared, deltas, sd::Request{1, std::nullopt, true, through},
          [&](sd::Bytes frame)
          {
             frames.push_back(std::move(frame));
             return true;
          },
          std::chrono::milliseconds{0});
      REQUIRE(frames.size() == 1);
      REQUIRE(!frames[0].empty());
      CHECK(frames[0][0] == sd::frameError);
      CHECK(std::string(frames[0].begin() + 1, frames[0].end()) ==
            "this node's delta sets below block " + std::to_string(through) +
                " have been removed: a newer set is attested and has replaced them");
   }

   // Other parameters than the node's merged deltas were made with: the
   // thread does not start
   CHECK_THROWS_WITH((sd::MergeThread{shared, deltas, {.fanOut = 4, .lowestLevel = 1, .rate = 401}}),
                     "state delta merge: this node's merged deltas were made with fan-out 4, "
                     "lowest level 1 and rate 100000000, and it is started with 4, 1 and 401");
   CHECK_THROWS_AS((sd::MergeThread{shared, deltas, {.fanOut = 1}}), sd::Fault);
   // A thread that ends by itself later, on an error of a file or of the
   // database, says why, once, to whoever started it: a node stops on it
   // (psinode: "Stopping: the merge thread has stopped, and a node does
   // not run without it: ...", exit status 1). A thread that runs has
   // nothing to say.
   {
      std::mutex               mutex;
      std::vector<std::string> told;
      auto                     tell = [&](const std::string& why)
      {
         std::lock_guard lock{mutex};
         told.push_back(why);
      };
      const std::string why = "PSINODE_TEST_STATE_DELTA_MERGE_FAILS is set";
      ::setenv("PSINODE_TEST_STATE_DELTA_MERGE_FAILS", "1", 1);
      {
         sd::MergeThread thread{shared, deltas, params, 0, tell};
         const bool      stopped = waitFor([&] { return thread.stopped(); });
         ::unsetenv("PSINODE_TEST_STATE_DELTA_MERGE_FAILS");
         REQUIRE(stopped);
         CHECK(thread.failure() == std::optional{why});
      }
      {
         std::lock_guard lock{mutex};
         CHECK(told == std::vector{why});
         told.clear();
      }
      {
         sd::MergeThread thread{shared, deltas, params, 0, tell};
         std::this_thread::sleep_for(std::chrono::milliseconds(300));
         CHECK(!thread.stopped());
         CHECK(!thread.failure());
      }
      std::lock_guard lock{mutex};
      CHECK(told.empty());
   }
   CHECK(sd::parametersOf("4,1,100000000") == params);
   CHECK(sd::parametersOf(" 16 , 2 ,100000000") == sd::Parameters{});
   CHECK_THROWS_AS(sd::parametersOf("4,1"), sd::Fault);
   CHECK_THROWS_AS(sd::parametersOf("4,1,x"), sd::Fault);
   CHECK_THROWS_AS(sd::parametersOf("2,1,1"), sd::Fault);
}
