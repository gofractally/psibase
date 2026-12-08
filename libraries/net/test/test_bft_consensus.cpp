#include <psibase/bft.hpp>

#include <psibase/log.hpp>
#include <psibase/mock_routing.hpp>
#include <psibase/mock_timer.hpp>
#include <psibase/node.hpp>

#include <boost/asio/io_context.hpp>

#include <filesystem>
#include <random>

#include <catch2/catch_all.hpp>

#include "test_util.hpp"

using namespace psibase::net;
using namespace psibase;
using namespace psibase::test;
using namespace std::literals::chrono_literals;

using node_type = node<null_link, mock_routing, bft_consensus, ForkDb>;

TEST_CASE("bft crash", "[bft]")
{
   TEST_START(logger);

   boost::asio::io_context ctx;
   auto                    work = boost::asio::make_work_guard(ctx);
   NodeSet<node_type>      nodes(ctx);

   setup<BftConsensus>(nodes, {"a", "b", "c", "d"});

   timer_type    timer(ctx);
   global_random rng;
   loop(timer, 10s, [&]() { nodes.partition(NetworkPartition::subset(rng, 0.67)); });
   // This should result in a steady stream of empty blocks
   runFor(ctx, 5min);
   ctx.poll();
   timer.cancel();
   ctx.poll();

   PSIBASE_LOG(logger, info) << "Final sync";
   // Make all nodes active
   nodes.connect_all();
   runFor(ctx, 20s);

   auto final_state = nodes[0].chain().get_head_state();
   // Verify that all chains are consistent
   CHECK(final_state->blockId() == nodes[1].chain().get_head_state()->blockId());
   CHECK(final_state->blockId() == nodes[2].chain().get_head_state()->blockId());
   CHECK(final_state->blockId() == nodes[3].chain().get_head_state()->blockId());
   // Verify that the final block looks sane
   mock_clock::time_point final_time{final_state->info.header.time.time_since_epoch()};
   CHECK(final_time <= mock_clock::now());
   CHECK(final_time >= mock_clock::now() - 2s);
   CHECK(final_state->info.header.commitNum == final_state->info.header.blockNum - 2);
}

std::vector<std::tuple<std::vector<std::string_view>, std::size_t>> bft_quorum = {
    {{"a"}, 1},
    {{"a", "b"}, 2},
    {{"a", "b", "c"}, 3},
    {{"a", "b", "c", "d"}, 3},
    {{"a", "b", "c", "d", "e"}, 4},
    {{"a", "b", "c", "d", "e", "f"}, 5},
    {{"a", "b", "c", "d", "e", "f", "g"}, 5},
};

TEST_CASE("bft quorum", "[bft]")
{
   TEST_START(logger);

   auto dataIndex = GENERATE_INDEX(bft_quorum);
   INFO("data-index: " << dataIndex);
   auto [prods, count] = bft_quorum.at(dataIndex);
   auto activeProds    = prods;
   activeProds.resize(count);

   boost::asio::io_context ctx;
   NodeSet<node_type>      nodes(ctx);

   setup<BftConsensus>(nodes, prods);
   nodes.partition(activeProds);
   runFor(ctx, 20s);

   auto final_state = nodes[0].chain().get_head_state();
   for (const auto& node : nodes.nodes)
   {
      if (count == 1 || !node->node.network()._peers.empty())
         CHECK(final_state->blockId() == node->chain().get_head_state()->blockId());
      else
         CHECK(node->chain().get_head_state()->blockId() == Checksum256{});
   }
   // Verify that the final block looks sane
   mock_clock::time_point final_time{final_state->info.header.time.time_since_epoch()};
   CHECK(final_time <= mock_clock::now());
   CHECK(final_time >= mock_clock::now() - 2s);
   CHECK(final_state->info.header.commitNum >= final_state->info.header.blockNum - 2);
}

TEST_CASE("bft partition", "[bft]")
{
   TEST_START(logger);

   boost::asio::io_context ctx;
   NodeSet<node_type>      nodes(ctx);

   setup<BftConsensus>(nodes, {"a", "b", "c", "d"});

   timer_type    timer(ctx);
   global_random rng;
   loop(timer, 15s, [&]() { nodes.partition(NetworkPartition::split(rng)); });
   // This may advance the chain, but should not be expected to
   runFor(ctx, 10min);
   timer.cancel();
   ctx.poll();
   ctx.restart();

   PSIBASE_LOG(logger, info) << "Final sync";
   // Make all nodes active
   nodes.connect_all();
   runFor(ctx, 30s);

   auto final_state = nodes[0].chain().get_head_state();
   for (const auto& node : nodes.nodes)
      CHECK(final_state->blockId() == node->chain().get_head_state()->blockId());
   // Verify that the final block looks sane
   mock_clock::time_point final_time{final_state->info.header.time.time_since_epoch()};
   CHECK(final_time <= mock_clock::now());
   CHECK(final_time >= mock_clock::now() - 2s);
   CHECK(final_state->info.header.commitNum >= final_state->info.header.blockNum - 2);
}

TEST_CASE("bft latency", "[bft]")
{
   TEST_START(logger);

   static const std::vector latencies{150ms,  450ms,  900ms,   1050ms, 2100ms,
                                      3450ms, 7650ms, 10350ms, 15450ms};
   auto                     dataIndex = GENERATE_INDEX(latencies);
   INFO("data-index: " << dataIndex);
   auto latency = latencies.at(dataIndex);

   INFO("latency: " << latency.count() << " ms");

   boost::asio::io_context ctx;
   NodeSet<node_type>      nodes(ctx);
   auto                    producers = makeAccounts({"a", "b", "c", "d"});
   nodes.add(producers);
   nodes.partition(NetworkPartition::all(), latency);
   boot<BftConsensus>(nodes[0], producers);

   runFor(ctx, 5min);

   // The producers are not guaranteed to be perfectly in sync
   for (const auto& node : nodes.nodes)
   {
      auto final_state = node->chain().get_head_state();
      // Verify that the final block looks sane
      mock_clock::time_point final_time{final_state->info.header.time.time_since_epoch()};
      CHECK(final_time <= mock_clock::now());
      CHECK(final_time >= mock_clock::now() - 2s - latency);
      auto irreversible = node->chain().get_block_by_num(final_state->info.header.commitNum);
      mock_clock::time_point irreversible_time{
          (*irreversible)->block().header().time().unpack().time_since_epoch()};
      CHECK(final_time - irreversible_time >= 3 * latency);
      CHECK(final_time - irreversible_time <= 3 * latency + 2s);
   }
   // Check consistency
   for (const auto& node1 : nodes.nodes)
   {
      auto commit1 = node1->chain().commit_index();
      for (const auto& node2 : nodes.nodes)
      {
         auto commit2    = node2->chain().commit_index();
         auto min_commit = std::min(commit1, commit2);
         CHECK(node1->chain().get_block_id(min_commit) == node1->chain().get_block_id(min_commit));
      }
   }
}

TEST_CASE("commit before prepare", "[bft]")
{
   TEST_START(logger);
   boost::asio::io_context ctx;
   NodeSet<node_type>      nodes(ctx);
   auto                    producers = makeAccounts({"a", "b", "c", "d"});
   nodes.add(makeAccounts({"a", "e"}));
   nodes.partition(NetworkPartition::all());
   boot<BftConsensus>(nodes[0], producers);
   runFor(ctx, 1s);

   auto send = [&](auto&& message)
   {
      nodes[1].sendto(AccountNumber{"a"}, message);
      ctx.poll();
   };
   auto boot_block = nodes.nodes[0]->head();

   auto block1 = makeBlock(boot_block, "b", 5);
   auto block2 = makeBlock(boot_block, "c", 6);
   send(block1.block);
   send(block2.block);

   send(makeCommit(block2, "b"));
   send(makeCommit(block2, "c"));
   send(makeCommit(block2, "d"));
   send(makePrepare(block1, "b"));
   send(makePrepare(block1, "c"));
   send(makePrepare(block1, "d"));
}

TEST_CASE("view change update head", "[bft]")
{
   TEST_START(logger);
   SingleNode<node_type> node({"a", "b", "c", "d"});
   auto                  boot_block = node.headState();
   auto                  block1     = makeBlock(boot_block, "b", 5);
   node.send(block1);
   CHECK(node.head().blockId == boot_block.first->info.blockId);
   node.send(makeViewChange("b", 5));
   node.send(makeViewChange("c", 6));
   CHECK(node.head().blockId == block1.id());
}

//     ------- B
// root
//     --- A ----- X
TEST_CASE("fork before invalid 1", "[bft]")
{
   TEST_START(logger);
   SingleNode<node_type> node({"a", "b", "c", "d"});
   // The final block is ordered between the parent of the
   // invalid block and the invalid block
   auto root    = node.headState();
   auto block1  = makeBlock(root, "b", 5);
   auto block2  = makeBlock(root, "c", 6);
   auto invalid = makeBlock(block1, "d", 7, Transaction{.actions = {Action{}}});
   node.send(block1);
   node.send(block2);
   node.send(invalid);
   node.send(makeViewChange("b", 7));
   node.send(makeViewChange("d", 7));
   CHECK(node.head().blockId == block2.id());
}

// A block whose body is not the one its header names is refused when it
// arrives (doc/consensus/block-sections.md, R7), and it is not kept: the
// same id with its right body is still taken afterwards.
TEST_CASE("a block with an altered body is refused on arrival", "[bft]")
{
   TEST_START(logger);
   SingleNode<node_type> node({"a", "b", "c", "d"});
   auto                  root = node.headState();
   auto                  good = makeBlock(root, "b", 5);
   auto                  rootId = node.head().blockId;

   auto altered = [&](auto&& change)
   {
      SignedBlock copy = good.block.block->unpack();
      change(copy.block);
      BlockMessage result{copy};
      // The header is untouched, so the id is the same
      REQUIRE(BlockInfo{result.block->block().header().unpack()}.blockId == good.id());
      return result;
   };

   using Catch::Matchers::ContainsSubstring;
   // no proofs section
   CHECK_THROWS_WITH(node.send(altered([](Block& b) { b.proofs.reset(); })),
                     ContainsSubstring("block has no proofs section"));
   CHECK(node.head().blockId == rootId);
   // a proofs hash that the header's trxHash does not cover
   CHECK_THROWS_WITH(node.send(altered([](Block& b) { b.proofHash[0] ^= 1; })),
                     ContainsSubstring("block body does not match trxHash"));
   CHECK(node.head().blockId == rootId);
   // sections that differ in length
   CHECK_THROWS_WITH(node.send(altered([](Block& b) { b.subjectiveData.emplace_back(); })),
                     ContainsSubstring("block body does not match trxHash"));
   CHECK(node.head().blockId == rootId);

   node.send(good);
   node.send(makeViewChange("b", 5));
   node.send(makeViewChange("d", 5));
   CHECK(node.head().blockId == good.id());
}

//     ------- B
// root
//     --- X ----- A
TEST_CASE("fork before invalid 2", "[bft]")
{
   TEST_START(logger);
   SingleNode<node_type> node({"a", "b", "c", "d"});
   // The final block is ordered between the invalid block
   // and a descendant of the invalid block
   auto root    = node.headState();
   auto invalid = makeBlock(root, "b", 5, Transaction{.actions = {Action{}}});
   auto block1  = makeBlock(root, "c", 6);
   auto block2  = makeBlock(invalid, "d", 7);
   node.send(invalid);
   node.send(block1);
   node.send(block2);
   node.send(makeViewChange("b", 7));
   node.send(makeViewChange("d", 7));
   CHECK(node.head().blockId == block1.id());
}

//     --- A --- B
// root
//     ------------ C --- X
//
// This test switches from B to C in between sending A and B to a peer.
TEST_CASE("truncated fork switch", "[bft]")
{
   TEST_START(logger);
   SingleNode<node_type> node({"a", "b", "c", "d"});
   //
   auto root    = node.headState();
   auto block1a = makeBlock(root, "b", 5);
   auto block1b = makeBlock(block1a, "b", 5);
   auto block1c = makeBlock(block1b, "b", 5);
   auto block2  = makeBlock(root, "c", 6, setProducers(bft("a", "b", "c", "e")));
   auto invalid = makeBlock(block2, "c", 6, Transaction{.actions = {Action{}}});
   node.addClient();
   node.send(block1a);
   node.send(makeViewChange("b", 5));
   node.send(makeViewChange("c", 5));
   node.send0(block1b);
   node.send0(block1c);
   node.send0(block2);
   node.send0(invalid);
   node.send0(makeViewChange("b", 6));
   node.send0(makeViewChange("c", 6));
   node.poll();
   CHECK(node.head().blockId == block2.id());
}

//           --- B
// root --- X
//           --- A
TEST_CASE("fork after invalid", "[bft]")
{
   TEST_START(logger);
   SingleNode<node_type> node({"a", "b", "c", "d"});
   // If there are multiple forks that descend from an invalid
   // block, they should all get blacklisted.
   auto root    = node.headState();
   auto invalid = makeBlock(root, "b", 5, Transaction{.actions = {Action{}}});
   auto block1  = makeBlock(invalid, "b", 5);
   auto block2  = makeBlock(invalid, "c", 6);
   node.send(invalid);
   node.send(block1);
   node.send(block2);
   node.send(makeViewChange("b", 6));
   node.send(makeViewChange("c", 6));
   CHECK(node.head().blockId == root.first->info.blockId);
}

//     --- A --- X
// root
//     ------------ B --- P
TEST_CASE("producer fork 1", "[bft]")
{
   TEST_START(logger);
   SingleNode<node_type> node({"a", "b", "c", "d"});

   auto root    = node.headState();
   auto fork1   = makeBlock(root, "b", 5);
   auto invalid = makeBlock(fork1, "b", 5, Transaction{.actions = {Action{}}});
   // start block production for "a"
   node.send(makeViewChange("b", 8));
   node.send(makeViewChange("c", 8));
   CHECK(!!node.nodes[0].chain().getBlockContext());
   runFor(node.ctx, 1s);
   node.send(fork1);
   node.send(invalid);
   // Force switch to fork 1
   BlockInfo fork1info{fork1.info()};
   node.send(makeViewChange("b", 12, fork1info, {"b", "c", "d"}));
   node.send(makeViewChange("c", 12, fork1info, {"b", "c", "d"}));
   node.send(makeViewChange("d", 12, fork1info, {"b", "c", "d"}));
   CHECK(node.head().blockId == fork1info.blockId);
   runFor(node.ctx, 1s);
   // The block should be built off fork1
   CHECK(node.head().header.previous == fork1info.blockId);
   CHECK(node.head().header.producer.str() == "a");
}

//     ------ B --- X
// root
//     --- A --- P
TEST_CASE("producer cancel fork switch")
{
   TEST_START(logger);
   SingleNode<node_type> node({"a", "b", "c", "d"});

   auto root    = node.headState();
   auto fork1   = makeBlock(root, "b", 5);
   auto fork2   = makeBlock(root, "c", 6);
   auto invalid = makeBlock(fork2, "a", 8, Transaction{.actions = {Action{}}});
   node.send(fork1);
   node.send(makeViewChange("b", 5));
   node.send(makeViewChange("c", 5));
   // start block production for "a"
   node.send(makeViewChange("b", 8));
   node.send(makeViewChange("c", 8));
   // We should not switch forks, because the pending block is better fork2
   node.send(fork2);
   CHECK(node.head().blockId == fork1.id());
   // We should still not switch forks, because invalid gets discarded after it fails
   node.send(invalid);
   CHECK(node.head().blockId == fork1.id());
   // The next block should be built off fork1
   while (node.head().blockId == fork1.id())
      runFor(node.ctx, 1s);
   CHECK(node.head().header.previous == fork1.id());
   CHECK(node.head().header.producer.str() == "a");
}

TEST_CASE("better block after commit", "[bft]")
{
   TEST_START(logger);
   SingleNode<node_type> node({"a", "b", "c", "d"});
   // fork2 should be excluded after fork1 is prepared
   auto root  = node.headState();
   auto fork1 = makeBlock(root, "b", 5);
   auto fork2 = makeBlock(root, "c", 6);
   node.send(makeViewChange("b", 5));
   node.send(makeViewChange("c", 5));
   node.send(fork1);
   node.send(makePrepare(fork1, "b"));
   node.send(makePrepare(fork1, "c"));
   node.send(makeViewChange("b", 6));
   node.send(makeViewChange("c", 6));
   node.send(fork2);
   CHECK(node.head().blockId == fork1.id());
}

TEST_CASE("return to previous fork", "[bft]")
{
   TEST_START(logger);
   SingleNode<node_type> node({"a", "b", "c", "d"});

   auto root   = node.headState();
   auto fork1  = makeBlock(root, "b", 5);
   auto fork2  = makeBlock(root, "c", 6);
   auto fork1b = makeBlock(fork1, "b", 5);
   node.send(makeViewChange("b", 5));
   node.send(makeViewChange("c", 5));
   node.send(fork1);
   node.send(makeViewChange("b", 6));
   node.send(makeViewChange("c", 6));
   node.send(fork2);
   CHECK(node.head().blockId == fork2.id());
   // return to the worse fork
   node.send(fork1b);
   node.send(makeViewChange("b", 7, fork1.info(), {"b", "c", "d"}));
   node.send(makeViewChange("d", 7, fork1.info(), {"b", "c", "d"}));
   node.send(makePrepare(fork1b, "b"));
   node.send(makePrepare(fork1b, "d"));
   CHECK(node.head().blockId == fork1b.id());
   // Must not generate commit for fork1b because this conflicts
   // with the view change.  Note that d's commit also violates
   // the protocol, so we have to consider it to be the one adversary node..
   node.send(makeCommit(fork1b, "c"));
   node.send(makeCommit(fork1b, "d"));

   node.send(makeViewChange("b", 8, fork2.info(), {"b", "c", "d"}));
   node.send(makeViewChange("c", 8, fork2.info(), {"b", "c", "d"}));

   // should switch to fork 2
   CHECK(node.head().blockId == fork2.id());
}

TEST_CASE("highest view change inconsistent with commit", "[bft]")
{
   TEST_START(logger);
   SingleNode<node_type> node({"a", "b", "c", "d"});

   auto root  = node.headState();
   auto fork1 = makeBlock(root, "b", 5);
   auto fork2 = makeBlock(root, "c", 6);
   // Make sure that we're on term 6
   node.send(makeViewChange("a", 6));
   node.send(makeViewChange("b", 6));
   node.send(makeViewChange("c", 6));
   node.send(fork1);
   node.send(fork2);
   // Commit fork2
   node.send(makePrepare(fork2, "b"));
   node.send(makePrepare(fork2, "c"));
   node.send(makeCommit(fork2, "b"));
   node.send(makeCommit(fork2, "c"));

   // This view change refers to a block which conflicts with the committed fork2,
   // but is better than any block referenced by any other view change.
   node.send(makeViewChange("d", 6, fork1.info(), {"a", "b", "d"}));
   // this view change makes term 6 non-viable
   node.send(makeViewChange("b", 7, fork2.info(), {"a", "b", "c"}));
   CHECK(node.head().blockId == fork2.id());
}

// gofractally/psibase#2450. The leader of a view names no prepared block
// but claims a view for it. Nothing in such a view change can be checked,
// and its (term, block) pair must not be the limit that the other
// producers' view changes are held to: it would outrank the ones that
// carry real prepares, and the view would start below a block that a
// quorum prepared.
TEST_CASE("leader view change with a term and no block", "[bft]")
{
   TEST_START(logger);
   SingleNode<node_type> node({"a", "b", "c", "d"});

   auto root   = node.headState();
   auto block1 = makeBlock(root, "b", 5);
   node.send(makeViewChange("b", 5));
   node.send(makeViewChange("c", 5));
   node.send(block1);
   // a, b and c prepare block1 (a signs a commit for it); no node has
   // seen a quorum of commits, so the committed head is still root.
   node.send(makePrepare(block1, "b"));
   node.send(makePrepare(block1, "c"));
   CHECK(node.head().blockId == block1.id());

   // View 7 is d's. b and c report block1 with its prepares.
   node.send(makeViewChange("b", 7, block1.info(), {"a", "b", "c"}));
   node.send(makeViewChange("c", 7, block1.info(), {"a", "b", "c"}));
   // d reports no block, prepared in the last view there is.
   auto lie               = makeViewChange("d", 7);
   lie.best_prepared_term = 0xFFFFFFFFu;
   node.send(lie);
   // d's block of view 7 does not descend from block1
   auto sibling = makeBlock(root, "d", 7);
   node.send(sibling);
   node.send(makePrepare(sibling, "d"));

   // The view is not ready, so a stays on the block it prepared.
   CHECK(node.head().blockId == block1.id());
}

TEST_CASE("new consensus at view change", "[bft]")
{
   TEST_START(logger);
   boost::asio::io_context ctx;
   NodeSet<node_type>      nodes(ctx);

   setup<BftConsensus>(nodes, {"a", "b", "c", "d"});
   runFor(nodes.ctx, 1s);
   nodes.partition(NetworkPartition{});
   // This should be long enough to trigger a view change
   runFor(nodes.ctx, 15s);
   nodes.partition(NetworkPartition::all());
   // Advance in increments of 1s to ensure that the first block
   // in the new view contains the new producers.
   nodes.ctx.poll();
   while (true)
   {
      if (auto ctx = nodes.getBlockContext())
      {
         setProducers(ctx, bft("e", "f", "g", "h"));
         runFor(nodes.ctx, 1s);
         break;
      }
      assert(!"Actually, the producers should come to an agreement immediately");
      runFor(nodes.ctx, 1s);
   }
   // Verify that the test case is actually testing the condition
   // that we want to test.
   REQUIRE(!!nodes[0].chain().get_head()->newConsensus);
   REQUIRE(nodes[0].chain().get_head()->term >
           nodes[0].chain().get_state((nodes[0].chain().get_head()->previous))->info.header.term);

   nodes.add(makeAccounts({"e", "f", "g", "h"}));
   nodes.partition(NetworkPartition::all());
   runFor(nodes.ctx, 30s);

   auto final_state = nodes[0].chain().get_head_state();
   for (const auto& node : nodes.nodes)
      CHECK(final_state->blockId() == node->chain().get_head_state()->blockId());
}

TEST_CASE("new consensus quick recovery")
{
   TEST_START(logger);
   boost::asio::io_context ctx;
   NodeSet<node_type>      nodes(ctx);
   setup<BftConsensus>(nodes, {"a"});
   nodes.add(makeAccounts({"b", "c", "d", "e"}));
   runFor(nodes.ctx, 1s);
   setProducers(nodes.getBlockContext(), bft("b", "c", "d", "e"));
   runFor(nodes.ctx, 1s);

   // propagate to other nodes
   nodes.partition(NetworkPartition{{"a", "b"}});
   runFor(nodes.ctx, 60s);
   nodes.partition(NetworkPartition{{"b", "c"}});
   runFor(nodes.ctx, 1s);
   nodes.partition(NetworkPartition{{"c", "d"}});
   runFor(nodes.ctx, 15s);

   // Check that block productions restarts immediately
   nodes.partition(NetworkPartition::all());
   runFor(nodes.ctx, 3s);

   // Check that all nodes are in sync and blocks are being produced
   auto final_state = nodes[0].chain().get_head_state();
   for (const auto& node : nodes.nodes)
      CHECK(final_state->blockId() == node->chain().get_head_state()->blockId());

   mock_clock::time_point final_time{final_state->info.header.time.time_since_epoch()};
   CHECK(final_time <= mock_clock::now());
   CHECK(final_time >= mock_clock::now() - 2s);
   CHECK(final_state->info.header.commitNum >= final_state->info.header.blockNum - 2);
}

// -----------------------------------------------------
// The following test cases excercise messages sequences
// in which more than f producers violate the protocol.
// While the protocol specifies that the result is
// undefined, a node should not crash.
// -----------------------------------------------------

// The invalid block is attempted and flagged before the fork switch
TEST_CASE("invalid prepared block 1", "[bft]")
{
   TEST_START(logger);
   SingleNode<node_type> node({"a", "b", "c", "d"});

   auto root    = node.headState();
   auto invalid = makeBlock(root, "b", 5, Transaction{.actions = {Action{}}});
   node.send(invalid);
   node.send(makeViewChange("b", 5));
   node.send(makeViewChange("c", 5));
   node.send(makePrepare(invalid, "b"));
   node.send(makePrepare(invalid, "c"));
   try
   {
      node.send(makePrepare(invalid, "d"));
   }
   catch (consensus_failure&)
   {
   }
}

// The invalid block is executed at the fork switch
TEST_CASE("invalid prepared block 2", "[bft]")
{
   TEST_START(logger);
   SingleNode<node_type> node({"a", "b", "c", "d"});

   auto root    = node.headState();
   auto invalid = makeBlock(root, "b", 5, Transaction{.actions = {Action{}}});
   auto block1  = makeBlock(root, "c", 6);
   node.send(block1);
   node.send(makeViewChange("b", 6));
   node.send(makeViewChange("c", 6));
   node.send(invalid);
   node.send(makePrepare(invalid, "b"));
   node.send(makePrepare(invalid, "c"));
   try
   {
      node.send(makePrepare(invalid, "d"));
   }
   catch (consensus_failure&)
   {
   }
}

TEST_CASE("invalid committed block", "[bft]")
{
   TEST_START(logger);
   SingleNode<node_type> node({"a", "b", "c", "d"});

   auto root    = node.headState();
   auto invalid = makeBlock(root, "b", 5, Transaction{.actions = {Action{}}});
   node.send(invalid);
   node.send(makeViewChange("b", 5));
   node.send(makeViewChange("c", 5));
   node.send(makeCommit(invalid, "b"));
   node.send(makeCommit(invalid, "c"));
   CHECK_THROWS_AS(node.send(makeCommit(invalid, "d")), consensus_failure);
}

TEST_CASE("double commit 1", "[bft]")
{
   TEST_START(logger);
   SingleNode<node_type> node({"a", "b", "c", "d"});

   auto root   = node.headState();
   auto block1 = makeBlock(root, "b", 5);
   auto block2 = makeBlock(root, "c", 6);
   node.send(block1);
   node.send(block2);

   node.send(makeCommit(block1, "b"));
   node.send(makeCommit(block1, "c"));
   node.send(makeCommit(block1, "d"));

   node.send(makeCommit(block2, "b"));
   node.send(makeCommit(block2, "c"));
   // At the time of writing, this throws. However, if block2 is
   // pruned, the commits will simply be ignored.
   try
   {
      node.send(makeCommit(block2, "d"));
   }
   catch (consensus_failure&)
   {
   }
   CHECK(node.head().blockId == block1.id());
}

TEST_CASE("double commit 2", "[bft]")
{
   TEST_START(logger);
   SingleNode<node_type> node({"a", "b", "c", "d"});

   auto root    = node.headState();
   auto block1a = makeBlock(root, "b", 5);
   auto block1b = makeBlock(block1a, "b", 5);
   auto block2  = makeBlock(root, "c", 6);
   node.send(block1a);
   node.send(block1b);
   node.send(block2);

   node.send(makeCommit(block1b, "b"));
   node.send(makeCommit(block1b, "c"));
   node.send(makeCommit(block1b, "d"));

   node.send(makeCommit(block2, "b"));
   node.send(makeCommit(block2, "c"));
   // At the time of writing, this throws. However, if block2 is
   // pruned, the commits will simply be ignored.
   try
   {
      node.send(makeCommit(block2, "d"));
   }
   catch (consensus_failure&)
   {
   }
   CHECK(node.head().blockId == block1b.id());
}

// ---------------------------------------------------------------------
// A threshold of confirmations is a threshold of distinct producers.
// ---------------------------------------------------------------------

namespace
{
   std::vector<ProducerConfirm> confirmsOf(std::initializer_list<std::string_view> names)
   {
      std::vector<ProducerConfirm> result;
      for (auto name : names)
         result.push_back(ProducerConfirm{AccountNumber{name}});
      return result;
   }
}  // namespace

// A relayed block can carry any auxConsensusData: it is not covered by the
// block's signature. One producer's commit, repeated, is not a proof.
TEST_CASE("irreversibility proof with a repeated producer", "[bft][proof]")
{
   TEST_START(logger);
   SingleNode<node_type> node({"a", "b", "c", "d"});

   auto root   = node.headState();
   auto block1 = makeBlock(root, "b", 5);
   // Bring the node to view 5, so that block1 is its head before the block
   // that carries the proof arrives
   node.send(makeViewChange("b", 5));
   node.send(makeViewChange("c", 5));
   node.send(block1);
   REQUIRE(node.head().blockId == block1.id());
   auto before = node.nodes[0].chain().commit_index();
   REQUIRE(before < block1.info().header.blockNum);

   auto forged = makeBlock(
       block1, "b", 5,
       BlockConfirm{block1.info().header.blockNum, confirmsOf({"b", "b", "b"}), std::nullopt});
   try
   {
      node.send(forged);
   }
   catch (std::exception&)
   {
   }
   CHECK(node.nodes[0].chain().commit_index() == before);
   CHECK(node.nodes[0].chain().get_state(forged.id()) == nullptr);
}

TEST_CASE("irreversibility proof with distinct producers", "[bft][proof]")
{
   TEST_START(logger);
   SingleNode<node_type> node({"a", "b", "c", "d"});

   auto root   = node.headState();
   auto block1 = makeBlock(root, "b", 5);
   // Bring the node to view 5, so that block1 is its head before the block
   // that carries the proof arrives
   node.send(makeViewChange("b", 5));
   node.send(makeViewChange("c", 5));
   node.send(block1);
   REQUIRE(node.head().blockId == block1.id());
   REQUIRE(node.nodes[0].chain().commit_index() < block1.info().header.blockNum);

   auto block2 = makeBlock(
       block1, "b", 5,
       BlockConfirm{block1.info().header.blockNum, confirmsOf({"b", "c", "d"}), std::nullopt});
   node.send(block2);
   CHECK(node.nodes[0].chain().commit_index() == block1.info().header.blockNum);
}

// verifyMsig is what checks the commits of a block's proof, the commits
// that light validation follows, and the prepares of a view change.
TEST_CASE("verifyMsig counts distinct producers", "[bft][proof]")
{
   TEST_START(logger);
   SingleNode<node_type> node({"a", "b", "c", "d"});

   auto root   = node.headState();
   auto block1 = makeBlock(root, "b", 5);
   // Bring the node to view 5, so that block1 is its head before the block
   // that carries the proof arrives
   node.send(makeViewChange("b", 5));
   node.send(makeViewChange("c", 5));
   node.send(block1);
   REQUIRE(node.head().blockId == block1.id());
   auto& n     = node.nodes[0];
   auto* state = n.chain().get_state(block1.id());
   REQUIRE(state != nullptr);
   REQUIRE(state->producers->threshold() == 3);

   auto verify = [&]<typename M>(std::type_identity<M>, std::initializer_list<std::string_view> names)
   {
      n.template verifyMsig<M>(state->getProdsAuthRevision(), state->blockId(), confirmsOf(names),
                               *state->producers);
   };
   for (bool prepare : {false, true})
   {
      auto run = [&](std::initializer_list<std::string_view> names)
      {
         if (prepare)
            verify(std::type_identity<PrepareMessage>{}, names);
         else
            verify(std::type_identity<CommitMessage>{}, names);
      };
      // One producer, as many times as the threshold asks for
      CHECK_THROWS(run({"b", "b", "b"}));
      CHECK_THROWS(run({"b", "b", "b", "b"}));
      // Two producers are still not three
      CHECK_THROWS(run({"b", "b", "c"}));
      CHECK_THROWS(run({"b", "c", "c", "c"}));
      // Too few, not a producer, the null account
      CHECK_THROWS(run({"b", "c"}));
      CHECK_THROWS(run({"b", "c", "x"}));
      CHECK_THROWS(run({"", "b", "c"}));
      // Out of order: no honest node sends this
      CHECK_THROWS(run({"c", "b", "d"}));
      CHECK_THROWS(run({"b", "c", "b", "d"}));
      // A threshold of distinct producers, in order
      CHECK_NOTHROW(run({"b", "c", "d"}));
      CHECK_NOTHROW(run({"a", "b", "c", "d"}));
      // A producer listed twice with a threshold of others: never in a
      // proof of irreversibility; in the prepares of a view change it is
      // counted once (an older node can send a view change like this
      // during a BFT -> CFT joint consensus)
      if (prepare)
         CHECK_NOTHROW(run({"b", "b", "c", "d"}));
      else
         CHECK_THROWS(run({"b", "b", "c", "d"}));
   }
}

// A prepare that arrives twice is one prepare, also when the second
// producer set is CFT and its prepares are not counted.
TEST_CASE("a repeated prepare is stored once", "[bft][proof]")
{
   auto p0 = std::make_shared<ProducerSet>(bft("a", "b", "c", "d"));
   for (auto p1 : {std::make_shared<ProducerSet>(cft("a", "b", "c")),
                   std::make_shared<ProducerSet>(bft("a", "b", "c")), std::shared_ptr<ProducerSet>()})
   {
      node_type::block_info info{p0, p1};
      PrepareMessage        prepare{Checksum256{}, AccountNumber{"b"}};
      SignedMessage<PrepareMessage> msg{prepare};
      auto idx0 = p0->getIndex(prepare.producer, prepare.signer);
      auto idx1 = p1 ? p1->getIndex(prepare.producer, prepare.signer) : std::optional<std::size_t>();
      info.confirm(idx0, idx1, node_type::confirm_type::prepare, msg);
      info.confirm(idx0, idx1, node_type::confirm_type::prepare, msg);
      info.confirm(idx0, idx1, node_type::confirm_type::prepare, msg);
      CHECK(info.prepares.size() == 1);
   }
}

// The signatures of a snapshot: the weak threshold is of distinct producers.
TEST_CASE("snapshot signatures count distinct producers", "[bft][proof]")
{
   TEST_START(logger);
   SingleNode<node_type> node({"a", "b", "c", "d"});

   auto root   = node.headState();
   auto block1 = makeBlock(root, "b", 5);
   node.send(makeViewChange("b", 5));
   node.send(makeViewChange("c", 5));
   node.send(block1);
   auto& chain = node.nodes[0].chain();
   auto* state = chain.get_state(block1.id());
   REQUIRE(state != nullptr);
   REQUIRE(state->producers->weak_threshold() == 2);
   snapshot::StateChecksum checksum{};
   auto sigs = [](std::initializer_list<std::string_view> names)
   {
      std::vector<snapshot::StateSignature> result;
      for (auto name : names)
         result.push_back({AccountNumber{name}});
      return result;
   };
   CHECK_THROWS(chain.verifySnapshotSignatures(*state->producers, checksum, sigs({"b", "b"})));
   CHECK_THROWS(chain.verifySnapshotSignatures(*state->producers, checksum, sigs({"b", "b", "b"})));
   CHECK_THROWS(chain.verifySnapshotSignatures(*state->producers, checksum, sigs({"b"})));
   CHECK_THROWS(chain.verifySnapshotSignatures(*state->producers, checksum, sigs({"b", "x"})));
   CHECK_NOTHROW(chain.verifySnapshotSignatures(*state->producers, checksum, sigs({"b", "c"})));
   // The order a node stores and sends them in is the order they arrived
   CHECK_NOTHROW(chain.verifySnapshotSignatures(*state->producers, checksum, sigs({"c", "b"})));
   CHECK_NOTHROW(chain.verifySnapshotSignatures(*state->producers, checksum, sigs({"c", "b", "c"})));
}

// doc/consensus/leaving.md: a leader that stops cleanly says so, and the
// others choose the next leader then, not when their timers end.
TEST_CASE("bft a leader that leaves is replaced at once", "[bft]")
{
   TEST_START(logger);

   boost::asio::io_context ctx;
   NodeSet<node_type>      nodes(ctx);

   setup<BftConsensus>(nodes, {"a", "b", "c", "d"});
   runFor(ctx, 30s);

   auto head   = nodes[0].chain().get_head_state()->info.header;
   auto leader = head.producer;
   std::size_t leaving = 0;
   std::size_t staying = 0;
   for (std::size_t i = 0; i < 4; ++i)
   {
      if (nodes[i].consensus().producer_name() == leader)
         leaving = i;
      else
         staying = i;
   }
   REQUIRE(nodes[leaving].consensus().producer_name() == leader);
   nodes[leaving].async_shutdown();
   // Less than any timeout that would notice a leader that is gone
   runFor(ctx, 2s);

   auto after = nodes[staying].chain().get_head_state()->info.header;
   CHECK(after.term > head.term);
   CHECK(after.producer != leader);
   CHECK(after.blockNum > head.blockNum);
}
