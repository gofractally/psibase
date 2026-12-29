#include <psibase/bft.hpp>

#include <psibase/log.hpp>
#include <psibase/mock_routing.hpp>
#include <psibase/mock_timer.hpp>
#include <psibase/node.hpp>
#include <psibase/node_status.hpp>

#include <boost/asio/io_context.hpp>

#include <algorithm>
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
         CHECK(node1->chain().get_block_id(min_commit) == node2->chain().get_block_id(min_commit));
      }
   }
}

TEST_CASE("commit before prepare", "[bft]")
{
   TEST_START(logger);
   ScriptedProducers roles;
   boost::asio::io_context ctx;
   NodeSet<node_type>      nodes(ctx);
   auto                    producers = makeAccounts({"a", "b", "c", "d"});
   nodes.add(makeAccounts({"a", "e"}));
   nodes.partition(NetworkPartition::all());
   boot<BftConsensus>(nodes[0], producers);
   runFor(ctx, 1s);

   auto send = [&](auto&& message)
   {
      nodes[1].sendto(scriptProducer("a"), message);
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

// Every header has the root of the deployment tree
// (doc/consensus/deployment-directory.md, section 2). A block whose header
// has none is refused where its header is read, and is never executed.
// The fork database knows the block itself by then, as it knows any block
// whose header it refuses, so the same block sent again is skipped: it has
// no state still. A block whose header has a root that is not the root of
// the tree its own writes leave reads as a block; the node executes it,
// ends it with the root of its own tree, and has another block than the
// one that came: that one is never the head. The twins of
// a_header_without_the_deployment_root_is_refused_before_execution
// (rust/node/psinode-native/tests/fork_db.rs) and of
// a_block_whose_header_has_a_root_that_is_not_the_trees_is_not_taken
// (rust/node/psinode-native/tests/refused_where_it_arrives.rs).
TEST_CASE("a block's header has the deployment root, and it is the root of the tree", "[bft]")
{
   TEST_START(logger);
   SingleNode<node_type> node({"a", "b", "c", "d"});
   auto                  root   = node.headState();
   auto                  good   = makeBlock(root, "b", 5);
   auto                  rootId = node.head().blockId;
   auto&                 chain  = node.nodes[0].chain();
   // The block made here changes no code, so its root is the head's
   REQUIRE(good.info().header.deploymentRoot.has_value());
   CHECK(good.info().header.deploymentRoot == node.head().header.deploymentRoot);

   auto withRoot = [&](const std::optional<Checksum256>& value)
   {
      SignedBlock copy                 = good.block.block->unpack();
      copy.block.header.deploymentRoot = value;
      return BlockMessage{copy};
   };
   auto idOf = [](const BlockMessage& message)
   { return BlockInfo{message.block->block().header().unpack()}.blockId; };

   using Catch::Matchers::ContainsSubstring;
   // No root: refused where the header is read
   const auto without = withRoot(std::nullopt);
   REQUIRE(idOf(without) != good.id());
   CHECK_THROWS_WITH(chain.insert(without.block),
                     ContainsSubstring("the header has no deploymentRoot"));
   for (bool sentAgain : {false, true})
   {
      INFO("sent again: " << sentAgain);
      if (sentAgain)
      {
         const auto [state, inserted] = chain.insert(without.block);
         CHECK(state == nullptr);
         CHECK(!inserted);
      }
      CHECK(!!chain.get(idOf(without)));
      CHECK(chain.get_state(idOf(without)) == nullptr);
      CHECK(node.head().blockId == rootId);
   }

   // A root that is not the tree's: each of them is another block than
   // the good one, is executed where the node would make it its head, and
   // is never the head
   std::vector<BlockMessage> wrong;
   for (std::size_t at : {std::size_t{0}, std::size_t{31}})
   {
      auto other = *good.info().header.deploymentRoot;
      other[at] ^= 1;
      wrong.push_back(withRoot(other));
   }
   for (const auto& block : wrong)
   {
      REQUIRE(idOf(block) != good.id());
      node.send(block);
   }
   node.send(makeViewChange("b", 5));
   node.send(makeViewChange("d", 5));
   CHECK(node.head().blockId == rootId);
   for (const auto& block : wrong)
   {
      const auto* state = chain.get_state(idOf(block));
      CHECK(!!chain.get(idOf(block)));
      REQUIRE(state != nullptr);
      CHECK(state->invalid);
      CHECK(state->revision == nullptr);
   }

   // The block as it was made is taken afterwards
   node.send(good);
   CHECK(node.head().blockId == good.id());
   CHECK(node.head().header.deploymentRoot == good.info().header.deploymentRoot);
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
   CHECK(node.head().header.producer == scriptProducer("a"));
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
   // (fork1 is dated the clock's second: a producer does not date its
   // own block ahead of its clock, gofractally/psibase#2591, so a second
   // goes by before "a" can have a block open on it)
   runFor(node.ctx, 1s);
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
   CHECK(node.head().header.producer == scriptProducer("a"));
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
         result.push_back(ProducerConfirm{scriptProducer(name)});
      return result;
   }
   std::vector<ProducerConfirm> confirmsOf(const std::vector<std::string_view>& names)
   {
      std::vector<ProducerConfirm> result;
      for (auto name : names)
         result.push_back(ProducerConfirm{scriptProducer(name)});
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
   // A block whose proof does not hold is taken without it
   // (gofractally/psibase#2504): nothing is irreversible by it, and the
   // copy the node holds has no data. (Until that rule the block was
   // refused and its peer dropped.)
   Logged log;
   CHECK_NOTHROW(node.send(forged));
   CHECK(node.nodes[0].chain().commit_index() == before);
   REQUIRE(node.nodes[0].chain().get_state(forged.id()) != nullptr);
   CHECK(node.head().blockId == forged.id());
   const auto held = node.nodes[0].chain().get(forged.id());
   REQUIRE(held.has_value());
   CHECK(!(*held)->auxConsensusData());
   CHECK(log.count("the consensus data of block " +
                   std::to_string(forged.info().header.blockNum) +
                   " does not verify and is not used: ") == 1);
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

// gofractally/psibase#2468. A node, not a producer, on a fork that the
// producers left. Nobody is faulty except d, which only stops:
//
// - b leads view 4: block1, then block2, which changes the producers.
//   b, c and d prepare block1, and only this node sees all three prepares.
// - View 5 is c's. b, c and e have seen no block prepared and say so; that
//   is a quorum, and c rightly builds on the root. b, c and e prepare and
//   commit c's block.
//
// The node holds block1 as prepared and is on block2, where the new set is
// pending. View 5 never becomes ready for it (it would need the new set as
// well, which does not exist on the chain that won), c's blocks are outside
// its tree, and it is sent no commit messages because it is not a producer.
// The proof of irreversibility in c's next block is all it gets.
namespace
{
   struct LeftFork
   {
      SingleNode<node_type> node{std::vector<std::string_view>{"b", "c", "d", "e"}};
      std::optional<TestBlock> block1, block2, other1;
      LeftFork()
      {
         auto root = node.headState();
         for (auto producer : {"b", "c", "d"})
            node.send(makeViewChange(producer, 4));
         block1 = makeBlock(root, "b", 4);
         node.send(*block1);
         for (auto producer : {"b", "c", "d"})
            node.send(makePrepare(*block1, producer));
         block2 = makeBlock(*block1, "b", 4, setProducers(bft("a", "b", "c", "d", "e", "f", "g")));
         node.send(*block2);
         // the test's premise: the node is on the block that changes the producers
         REQUIRE(node.head().blockId == block2->id());

         for (auto producer : {"b", "c", "e"})
            node.send(makeViewChange(producer, 5));
         other1 = makeBlock(root, "c", 5);
         node.send(*other1);
         for (auto producer : {"b", "c", "e"})
            node.send(makePrepare(*other1, producer));
         // the test's premise: the view is not ready for the node, and c's block is kept
         REQUIRE(node.head().blockId == block2->id());
         REQUIRE(node.nodes[0].chain().get_state(other1->id()) != nullptr);
      }
   };
}  // namespace

TEST_CASE("a node on a fork the producers left follows the proof in a block", "[bft][proof]")
{
   TEST_START(logger);
   LeftFork f;
   auto&    chain  = f.node.nodes[0].chain();
   auto     before = chain.commit_index();
   // (the node is not sent the commits themselves)
   auto other2 = makeBlock(
       *f.other1, "c", 5,
       BlockConfirm{f.other1->info().header.blockNum, confirmsOf({"b", "c", "e"}), std::nullopt});
   f.node.send(other2);
   CHECK(chain.commit_index() == f.other1->info().header.blockNum);
   CHECK(chain.commit_index() > before);
   CHECK(f.node.head().blockId == other2.id());
   // The fork it left is dropped
   CHECK(chain.get_state(f.block1->id()) == nullptr);
   CHECK(chain.get_state(f.block2->id()) == nullptr);
   // It goes on with the chain
   auto other3 = makeBlock(other2, "c", 5);
   f.node.send(other3);
   CHECK(f.node.head().blockId == other3.id());
   runFor(f.node.ctx, 60s);
   CHECK(f.node.head().blockId == other3.id());
}

TEST_CASE("a node on a fork the producers left is not moved without a quorum's proof",
          "[bft][proof]")
{
   TEST_START(logger);
   LeftFork f;
   auto&    chain  = f.node.nodes[0].chain();
   auto     before = chain.commit_index();
   auto     stays  = [&](const char* what)
   {
      INFO(what);
      CHECK(f.node.head().blockId == f.block2->id());
      CHECK(chain.commit_index() == before);
   };
   auto sendRefused = [&](TestBlock& block)
   {
      try
      {
         f.node.send(block);
      }
      catch (std::exception&)
      {
      }
   };

   // A block on the other fork with no proof
   auto plain = makeBlock(*f.other1, "c", 5);
   sendRefused(plain);
   stays("a block without a proof");

   auto num = f.other1->info().header.blockNum;
   // the children of other1 that the node holds: `plain`, and the blocks
   // it takes without the proof they came with
   std::vector<Checksum256> children{plain.id()};
   Logged                   notUsed;
   // (each of the five is dated another second after `real`: which of the
   // seven has the greatest id is the luck of the hash and is not what
   // this case is about)
   int secondsLater = 0;
   for (auto [signers, what] :
        std::vector<std::pair<std::vector<std::string_view>, const char*>>{
            {{"b", "c"}, "two commits"},
            {{"c", "c", "c"}, "one producer three times"},
            {{"b", "b", "c"}, "two producers, one twice"},
            {{"a", "f", "g"}, "the producers that the node's fork proposes"},
            {{"b", "c", "x"}, "an account that is no producer"}})
   {
      auto fake = makeOtherBlock(
          makeBlock(*f.other1, "c", 5, BlockConfirm{num, confirmsOf(signers), std::nullopt}),
          ++secondsLater);
      INFO(what);
      CHECK_NOTHROW(f.node.send(fake));
      stays(what);
      // (The block is taken without the proof, gofractally/psibase#2504;
      // until that rule it was refused.)
      REQUIRE(chain.get_state(fake.id()) != nullptr);
      const auto held = chain.get(fake.id());
      REQUIRE(held.has_value());
      CHECK(!(*held)->auxConsensusData());
      // nothing is stored as consensus data
      CHECK(!chain.getBlockData(f.other1->id()).has_value());
      CHECK(!chain.getBlockData(fake.id()).has_value());
      children.push_back(fake.id());
   }
   CHECK(notUsed.count(" does not verify and is not used: ") == 5);

   // And then the real one moves it
   auto real =
       makeBlock(*f.other1, "c", 5, BlockConfirm{num, confirmsOf({"b", "c", "e"}), std::nullopt});
   f.node.send(real);
   CHECK(chain.commit_index() == num);
   // The node left its fork for the chain that won
   CHECK(chain.get_state(f.block2->id()) == nullptr);
   CHECK(f.node.head().header.previous == f.other1->id());
   // `plain`, `real` and the five blocks taken without their proofs are
   // seven blocks, not copies of one (commitNum is in the header, and the
   // five differ by their time). All are children of other1 in view 5 and
   // the node holds them all, so its head is one of them: the one with
   // the greatest id (BlockHeaderState::order()), whichever that is. A
   // block whose data was dropped is a valid block and can be the head;
   // what the test holds is that the node stays in the tree of the block
   // that is irreversible.
   REQUIRE(plain.id() != real.id());
   CHECK(chain.get_state(real.id()) != nullptr);
   children.push_back(real.id());
   REQUIRE(children.size() == 7);
   for (const auto& id : children)
      CHECK(chain.get_state(id) != nullptr);
   CHECK(std::ranges::find(children, f.node.head().blockId) != children.end());
}

// gofractally/psibase#2469. A block's id does not cover its proof of
// irreversibility: the same block is sent with one and without. A node
// that holds a block without takes the proof from a copy that has it,
// verifies it and acts on it as if it had come with the block; a proof
// that does not verify changes nothing; and a copy without a proof takes
// nothing from a block that the node holds with one.
TEST_CASE("a proof that comes with a later copy of a block is taken", "[bft][proof]")
{
   TEST_START(logger);
   LeftFork f;
   auto&    chain  = f.node.nodes[0].chain();
   auto     before = chain.commit_index();
   auto     num    = f.other1->info().header.blockNum;
   // c's next block, which says that other1 is irreversible: without the
   // proof, with a proof of two producers, with the proof.
   auto with =
       makeBlock(*f.other1, "c", 5, BlockConfirm{num, confirmsOf({"b", "c", "e"}), std::nullopt});
   auto copyWith = [&](std::optional<std::vector<char>> aux)
   {
      SignedBlock copy      = with.block.block->unpack();
      copy.auxConsensusData = std::move(aux);
      return TestBlock{BlockMessage{copy}, with.state};
   };
   auto without = copyWith(std::nullopt);
   auto forged  = copyWith(
       psio::to_pssz(BlockConfirm{num, confirmsOf({"b", "c"}), std::nullopt}));
   REQUIRE(without.id() == with.id());
   REQUIRE(forged.id() == with.id());
   auto id       = with.id();
   auto hasProof = [&] { return !!(*chain.get(id))->auxConsensusData(); };
   auto send     = [&](TestBlock& block)
   {
      try
      {
         f.node.send(block);
      }
      catch (std::exception&)
      {
      }
   };

   send(without);
   REQUIRE(chain.get_state(id) != nullptr);
   CHECK(!hasProof());
   CHECK(f.node.head().blockId == f.block2->id());

   send(forged);
   REQUIRE(chain.get_state(id) != nullptr);
   CHECK(!hasProof());
   CHECK(f.node.head().blockId == f.block2->id());
   CHECK(chain.commit_index() == before);

   send(with);
   CHECK(chain.commit_index() == num);
   CHECK(f.node.head().blockId == id);
   CHECK(hasProof());

   // The reverse: the copy without, and the forged one, again.
   send(without);
   send(forged);
   CHECK(hasProof());
   CHECK(f.node.head().blockId == id);
}

// gofractally/psibase#2469. The block that ends a change of the producers
// must carry the proof that the block that began it is irreversible; a
// node that is sent it without refuses it ("Missing irreversibility
// proof"). The proof is not part of the block, and it used to be written
// only when the block itself became irreversible: a node stopped before
// that held the block without its proof when it came back, and sent it so.
TEST_CASE("a block that ends a producer change keeps its proof across a restart", "[bft][proof]")
{
   TEST_START(logger);
   SingleNode<node_type> node(std::vector<std::string_view>{"b", "c", "d", "e"});
   auto&                 ctx = node.ctx;

   auto root = node.headState();
   for (auto producer : {"b", "c", "d"})
      node.send(makeViewChange(producer, 4));
   // block1 begins the change, block2 ends it: it says that block1 is
   // irreversible, and proves it.
   auto block1 = makeBlock(root, "b", 4, setProducers(bft("b", "c", "d", "f")));
   node.send(block1);
   auto block2 = makeBlock(block1, "b", 4,
                           makeBlockConfirm(block1, {"b", "c", "d"}, {"b", "c", "d"}));
   node.send(block2);
   auto id = block2.id();
   {
      auto& chain = node.nodes[0].chain();
      REQUIRE(node.head().blockId == id);
      // the test's premise: the block needs its proof and is not irreversible
      REQUIRE(chain.get_state(id)->needsIrreversibleSignature());
      REQUIRE(chain.commit_index() < block2.info().header.blockNum);
      REQUIRE(!!(*chain.get(id))->auxConsensusData());
   }

   // Stop the node as a kill does, and start it on its database
   node.nodes[0].async_shutdown(false);
   node.nodes[0].consensus().cancel();
   node.nodes[0]._record_timer.cancel();
   NodeSet<node_type>::adjust_connection(node.nodes[0], node.nodes[1], false, {});
   ctx.restart();
   ctx.poll();
   ctx.restart();
   TempDatabase db = node.nodes.nodes[0]->db;
   node.nodes.nodes[0].reset();
   node.nodes.nodes[0] = std::make_unique<TestNode<node_type>>(
       ctx, scriptProducer("a"), std::make_shared<CompoundProver>(), std::move(db));

   auto& chain = node.nodes[0].chain();
   REQUIRE(chain.get_head_state()->blockId() == id);
   auto held = chain.get(id);
   REQUIRE(!!held);
   CHECK(!!(*held)->auxConsensusData());
   CHECK(!chain.lacksProof(id));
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

   auto verify =
       [&]<typename M>(std::type_identity<M>, std::initializer_list<std::string_view> names)
   {
      n.template verifyMsig<M>(state->getProdsListed(), state->blockId(), confirmsOf(names),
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
      PrepareMessage        prepare{Checksum256{}, scriptProducer("b")};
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
         result.push_back({scriptProducer(name)});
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

// A node that is told to stop waits for nothing: its consensus leaves no
// timer waiting. psinode's context ends when it has nothing left to wait
// for, so a timer that is left holds the process until it expires. (Noah's
// gate, part 4: a node took 7.6 to 10 seconds to exit after it was told to
// stop while blocks were moving, held by the timer of its view, which is
// set again at every commit.) What the leader still sends arrives at the
// nodes that stopped first, and starts no wait again.
TEST_CASE("bft a node that is told to stop leaves no timer waiting", "[bft][leave]")
{
   TEST_START(logger);

   boost::asio::io_context ctx;
   NodeSet<node_type>      nodes(ctx);

   setup<BftConsensus>(nodes, {"a", "b", "c", "d"});
   runFor(ctx, 30s);

   auto        head    = nodes[0].chain().get_head_state()->info.header;
   auto        leader  = head.producer;
   std::size_t leading = 0;
   for (std::size_t i = 0; i < 4; ++i)
      if (nodes[i].consensus().producer_name() == leader)
         leading = i;
   REQUIRE(nodes[leading].consensus().producer_name() == leader);
   // (every node has something to wait for while it runs)
   ctx.poll();
   REQUIRE(!ctx.stopped());
   ctx.restart();

   for (std::size_t i = 0; i < 4; ++i)
      if (i != leading)
         nodes[i].async_shutdown();
   runFor(ctx, 2s);
   nodes[leading].async_shutdown();
   ctx.poll();
   CHECK(ctx.stopped());
}

// ---- a leave only while a quorum is connected ----
// doc/consensus/leaving.md, section 3 (gofractally/psibase#2479). The
// twins of the tests of the Rust node: bft_a_leave_moves_the_view in
// rust/node/psinode/tests/leaving.rs for the receiver, and the three
// cases at the end of rust/node/psinode/tests/consensus_sim/bft.rs.

namespace
{
   const std::vector<std::string_view> seven{"a", "b", "c", "d", "e", "f", "g"};

   std::size_t indexOf(NodeSet<node_type>& nodes, AccountNumber producer)
   {
      for (std::size_t i = 0; i < nodes.nodes.size(); ++i)
      {
         if (nodes[i].producer_name() == producer)
            return i;
      }
      FAIL("no node of producer " << producer.str());
      return 0;
   }

   // Cuts every link of a node: what the others have of a process that
   // has ended. (With these nodes a route to a producer is a link to it.)
   void cutOff(NodeSet<node_type>& nodes, std::size_t index)
   {
      for (std::size_t i = 0; i < nodes.nodes.size(); ++i)
      {
         if (i != index)
            NodeSet<node_type>::adjust_connection(nodes[index], nodes[i], false, {});
      }
   }

   // A node that is neither `leader` nor the leader of the term after `term`
   std::size_t notNextLeader(NodeSet<node_type>& nodes, std::size_t leader, TermNum term)
   {
      for (std::size_t i = 0; i < nodes.nodes.size(); ++i)
      {
         if (i != leader && !node_type::is_leader(*nodes[leader].active_producers[0], term + 1,
                                                  nodes[i].producer_name()))
            return i;
      }
      FAIL("every node leads term " << term + 1);
      return 0;
   }

   bool runUntil(boost::asio::io_context& ctx, mock_clock::duration limit, auto&& done)
   {
      for (auto left = limit; !done(); left -= 500ms)
      {
         if (left <= mock_clock::duration{})
            return false;
         runFor(ctx, 500ms);
      }
      return true;
   }

   // Every node gets `blocks` more irreversible blocks in the time given
   void checkProgress(boost::asio::io_context&        ctx,
                      NodeSet<node_type>&             nodes,
                      const std::vector<std::size_t>& which,
                      mock_clock::duration            time,
                      BlockNum                        blocks)
   {
      std::vector<BlockNum> before;
      for (auto i : which)
         before.push_back(nodes[i].chain().commit_index());
      runFor(ctx, time);
      for (std::size_t k = 0; k < which.size(); ++k)
      {
         INFO("node " << nodes[which[k]].producer_name().str());
         CHECK(nodes[which[k]].chain().commit_index() >= before[k] + blocks);
      }
   }

   // Producers that keep their consensus records, as psinode does: one
   // that is stopped and started again comes back in the view it was in.
   struct KeptNodes
   {
      explicit KeptNodes(const std::vector<std::string_view>& names)
      {
         std::filesystem::create_directories(dir.path);
         for (auto name : names)
            nodes.nodes.push_back(make(AccountNumber{name}, TempDatabase{}));
         nodes.connect_all();
         boot<BftConsensus>(nodes[0], names);
      }
      std::unique_ptr<TestNode<node_type>> make(AccountNumber name, TempDatabase db)
      {
         return std::make_unique<TestNode<node_type>>(
             ctx, name, std::make_shared<CompoundProver>(), std::move(db),
             dir.path / ("record-" + name.str()),
             // (the chain is new: none of them has signed anything on it
             // before its record begins)
             [](node_type& node) { node._skip_record_wait = true; });
      }
      // Ends the process of a node that has no links any more, and
      // starts it again on its database and its record.
      void restart(std::size_t index)
      {
         auto& held = nodes.nodes[index];
         held->node.async_shutdown(false);
         held->node.consensus().cancel();
         held->node._record_timer.cancel();
         ctx.poll();
         ctx.restart();
         auto         name = held->node.producer_name();
         TempDatabase db   = held->db;
         held.reset();
         held = make(name, std::move(db));
      }
      boost::asio::io_context ctx;
      TempDir                 dir{"psibase-bft-leave"};
      NodeSet<node_type>      nodes{ctx};
   };
}  // namespace

// The receiver. Four producers: a view change takes three, and the leader
// that leaves is not one of them, so a producer acts on the leave only
// when it has a route to both of the others that stay.
TEST_CASE("bft a leave moves a producer only while it is connected to a quorum", "[bft][leave]")
{
   TEST_START(logger);
   // The producers that stay, other than the receiver, that the receiver
   // has a route to when the leave comes
   auto others = GENERATE(0, 1, 2);
   INFO("connected to " << others << " of the other producers that stay");

   boost::asio::io_context ctx;
   NodeSet<node_type>      nodes(ctx);
   setup<BftConsensus>(nodes, {"a", "b", "c", "d"});
   runFor(ctx, 30s);

   auto              head   = nodes[0].chain().get_head_state()->info.header;
   const std::size_t leader = indexOf(nodes, head.producer);
   REQUIRE(nodes[leader]._state == node_type::producer_state::leader);
   const std::size_t receiver = (leader + 1) % 4;
   const std::size_t first    = (leader + 2) % 4;
   const std::size_t second   = (leader + 3) % 4;
   const auto        term     = nodes[receiver].current_term;
   REQUIRE(term == head.term);
   // (a route to the leader that leaves is not one to a producer that
   // stays: the receiver keeps its link to the leader throughout)
   if (others < 2)
      NodeSet<node_type>::adjust_connection(nodes[receiver], nodes[second], false, {});
   if (others < 1)
      NodeSet<node_type>::adjust_connection(nodes[receiver], nodes[first], false, {});

   Logged logged;
   nodes[leader].async_shutdown();
   // Less than any timeout that would notice a leader that is gone
   runFor(ctx, 2s);

   // The leader has a route to all three: it has said that it goes
   CHECK(nodes[leader].leaves_not_sent == 0);
   const auto said = "The leader of term " + std::to_string(term) + " (" +
                     nodes[leader].producer_name().str() + ") is leaving";
   if (others == 2)
   {
      CHECK(nodes[receiver].current_term > term);
      CHECK(nodes[receiver].leaves_ignored == 0);
      CHECK(logged.count(said + ": not acted on") == 0);
      // (the three of them)
      CHECK(logged.count(said) == 3);
   }
   else
   {
      CHECK(nodes[receiver].current_term == term);
      CHECK(nodes[receiver].leaves_ignored == 1);
      CHECK(logged.count(said + ": not acted on, since this node is connected to " +
                         std::to_string(others + 1) +
                         " of the producers that stay (itself counted) and a view change "
                         "takes 3. The timer covers a leader that is gone") >= 1);
   }
}

// The issue: a network of seven is stopped node by node, and the leader
// stops while one other producer is still up. That producer must not be
// moved to a term by the leader's leave: no other producer would be there
// with it, a term is never lowered, and after the start it would sign
// nothing until the others' next view change.
TEST_CASE("bft a leader that stops when one producer is left does not move it", "[bft][leave]")
{
   TEST_START(logger);
   KeptNodes net(seven);
   auto&     ctx   = net.ctx;
   auto&     nodes = net.nodes;
   runFor(ctx, 20s);

   const auto        term   = nodes[0].current_term;
   const std::size_t leader = indexOf(nodes, nodes[0].chain().get_head()->producer);
   REQUIRE(nodes[leader]._state == node_type::producer_state::leader);
   const std::size_t last = (leader + 1) % 7;
   // (all of it well within the 10 s of the view timer)
   for (std::size_t i = 0; i < 7; ++i)
   {
      if (i != leader && i != last)
      {
         nodes[i].async_shutdown();
         cutOff(nodes, i);
         runFor(ctx, 300ms);
      }
   }
   Logged logged;
   nodes[leader].async_shutdown();
   runFor(ctx, 500ms);
   // The leader has a route to one producer that stays, of the five a
   // view change takes: it has said nothing, and the producer that is
   // left has heard nothing and is where it was
   CHECK(nodes[leader].leaves_not_sent == 1);
   CHECK(logged.count("Stopping: the producers are not told that term " + std::to_string(term) +
                      " has lost its leader: this node has a route to 1 of the producers that "
                      "stay, and a view change takes 5. Their timers cover it") == 1);
   CHECK(nodes[last].leaves_ignored == 0);
   CHECK(nodes[last].current_term == term);
   cutOff(nodes, leader);
   nodes[last].async_shutdown();

   for (std::size_t i = 0; i < 7; ++i)
      net.restart(i);
   nodes.connect_all();
   runFor(ctx, 8s);
   // all seven are in one term, and the seventh signs
   for (std::size_t i = 0; i < 7; ++i)
   {
      INFO("node " << nodes[i].producer_name().str());
      CHECK(nodes[i].current_term == term);
      CHECK(!nodes[i].term_ahead);
   }
   checkProgress(ctx, nodes, {0, 1, 2, 3, 4, 5, 6}, 30s, 5);
   for (std::size_t i = 1; i < 7; ++i)
   {
      CHECK(nodes[i].chain().get_head_state()->blockId() ==
            nodes[0].chain().get_head_state()->blockId());
   }
}

// A leader that leaves while a quorum of the others is up still moves
// them at once: six of seven up, the leader stops, the five that stay are
// a quorum.
TEST_CASE("bft a leader that leaves a quorum behind is replaced at once", "[bft][leave]")
{
   TEST_START(logger);
   boost::asio::io_context ctx;
   NodeSet<node_type>      nodes(ctx);
   setup<BftConsensus>(nodes, seven);
   runFor(ctx, 20s);

   auto              head   = nodes[0].chain().get_head_state()->info.header;
   const std::size_t leader = indexOf(nodes, head.producer);
   REQUIRE(nodes[leader]._state == node_type::producer_state::leader);
   const std::size_t down = notNextLeader(nodes, leader, head.term);
   nodes[down].async_shutdown();
   cutOff(nodes, down);
   runFor(ctx, 3s);
   head = nodes[leader].chain().get_head_state()->info.header;
   REQUIRE(indexOf(nodes, head.producer) == leader);

   nodes[leader].async_shutdown();
   // Less than any timeout that would notice a leader that is gone
   runFor(ctx, 2s);
   for (std::size_t i = 0; i < 7; ++i)
   {
      if (i != leader && i != down)
      {
         INFO("node " << nodes[i].producer_name().str());
         auto after = nodes[i].chain().get_head_state()->info.header;
         CHECK(nodes[i].current_term > head.term);
         CHECK(after.term > head.term);
         CHECK(after.blockNum > head.blockNum);
         CHECK(nodes[i].leaves_ignored == 0);
      }
   }
   CHECK(nodes[leader].leaves_not_sent == 0);
}

// A producer that was cut off long enough for its own timer to move its
// view comes back above the term the network commits in. It says so, in
// its status too, signs nothing, and is back with the others at their
// next view change.
TEST_CASE("bft a producer ahead of the network says so and rejoins at the next view change",
          "[bft][leave]")
{
   TEST_START(logger);
   boost::asio::io_context ctx;
   NodeSet<node_type>      nodes(ctx);
   setup<BftConsensus>(nodes, seven);
   runFor(ctx, 20s);

   const auto        term   = nodes[0].current_term;
   std::size_t       leader = indexOf(nodes, nodes[0].chain().get_head()->producer);
   const std::size_t alone  = notNextLeader(nodes, leader, term);
   NetworkPartition  cut;
   for (std::size_t i = 0; i < 7; ++i)
      cut.groups.insert({nodes[i].producer_name(), i == alone ? 1 : 0});
   nodes.partition(cut);
   Logged logged;
   // the timer of the producer that is cut off moves its view
   REQUIRE(runUntil(ctx, 60s, [&] { return nodes[alone].current_term > term; }));
   const auto ahead = nodes[alone].current_term;
   CHECK(!nodes[alone].term_ahead);
   CHECK(rsTermAhead(nodes[alone].consensus()) == "null");

   nodes.connect_all();
   REQUIRE(runUntil(ctx, 30s, [&] { return !!nodes[alone].term_ahead; }));
   const auto said = *nodes[alone].term_ahead;
   CHECK(said.term == ahead);
   CHECK(said.committedTerm == term);
   CHECK(said.since > 1);
   CHECK(said.since <= nodes[alone].chain().commit_index());
   CHECK(rsTermAhead(nodes[alone].consensus()) ==
         "{\"term\":" + std::to_string(ahead) + ",\"committedTerm\":" + std::to_string(term) +
             ",\"since\":" + std::to_string(said.since) + "}");
   const auto warning =
       "This producer is in term " + std::to_string(ahead) +
       " and the network commits blocks of term " + std::to_string(term) + " (from block " +
       std::to_string(said.since) +
       " on): it can prepare and commit nothing until the other producers come to its term, at "
       "their next view change. A term is never lowered";
   CHECK(logged.count(warning) == 1);
   for (std::size_t i = 0; i < 7; ++i)
   {
      if (i != alone)
      {
         INFO("node " << nodes[i].producer_name().str());
         CHECK(nodes[i].current_term == term);
         CHECK(!nodes[i].term_ahead);
         CHECK(rsTermAhead(nodes[i].consensus()) == "null");
      }
   }
   // it stays so while the network runs in the lower term, and says it once
   runFor(ctx, 10s);
   REQUIRE(!!nodes[alone].term_ahead);
   CHECK(nodes[alone].term_ahead->since == said.since);
   CHECK(nodes[alone].current_term == ahead);
   CHECK(logged.count("it can prepare and commit nothing until") == 1);
   CHECK(logged.count("This producer was in term") == 0);

   // the next view change of the others: their leader leaves
   leader = indexOf(nodes, nodes[0].chain().get_head()->producer);
   REQUIRE(leader != alone);
   nodes[leader].async_shutdown();
   REQUIRE(runUntil(ctx, 60s,
                    [&]
                    {
                       if (nodes[alone].term_ahead)
                          return false;
                       for (std::size_t i = 0; i < 7; ++i)
                       {
                          if (i != leader && nodes[i].current_term != nodes[alone].current_term)
                             return false;
                       }
                       return true;
                    }));
   CHECK(nodes[alone].current_term >= ahead);
   CHECK(logged.count("it can prepare and commit nothing until") == 1);
   CHECK(logged.count("This producer was in term " + std::to_string(ahead) +
                      " while the network committed in term " + std::to_string(term) +
                      " (from block " + std::to_string(said.since) + "): ") == 1);
   std::vector<std::size_t> up;
   for (std::size_t i = 0; i < 7; ++i)
   {
      if (i != leader)
         up.push_back(i);
   }
   checkProgress(ctx, nodes, up, 30s, 5);
}

// gofractally/psibase#2679. best_prepared is raised by a quorum of prepares
// and also by a quorum of commits, among them the proof of irreversibility
// that a later block carries. A node that has the commits does not always
// have the prepares: one that was no producer is sent those the peer that
// gave it the block held at that moment. A view change names a block only
// with the prepares its peers ask (validate_view_change); otherwise it
// names no block.
namespace
{
   // What validate_view_change asks of a view change, at the node that
   // made it
   void checkProven(auto& n, const ViewChangeMessage& viewChange)
   {
      if (viewChange.best_prepared == Checksum256{})
      {
         CHECK(viewChange.best_prepared_term == 0);
         CHECK(viewChange.prepares.empty());
         CHECK(!viewChange.nextPrepares);
         return;
      }
      auto* state = n.chain().get_state(viewChange.best_prepared);
      REQUIRE(state != nullptr);
      CHECK(viewChange.best_prepared_term == state->info.header.term);
      CHECK_NOTHROW(n.template verifyMsig<PrepareMessage>(state->getProdsListed(), state->blockId(),
                                                          viewChange.prepares, *state->producers));
      bool nextBft =
          state->nextProducers && state->nextProducers->algorithm == ConsensusAlgorithm::bft;
      REQUIRE(nextBft == !!viewChange.nextPrepares);
      if (nextBft)
      {
         CHECK_NOTHROW(n.template verifyMsig<PrepareMessage>(
             state->nextProducers->authState->listed(), state->blockId(), *viewChange.nextPrepares,
             *state->nextProducers));
      }
   }
}  // namespace

// Node a follows a chain of [b,c,d,e]. The leader, e, sends it blocks of
// view 3 and its own prepare of the first, as a leader does; the third
// proves the first irreversible and the fourth puts a in the next set.
// Then a block of the joint phase with the prepares of c, d and e (a quorum
// of [b,c,d,e], two of [a,b,c,d]) and a block that proves it irreversible.
//
// Fails if a signs a view change that its peers refuse: one that names a
// block without the prepares of a quorum of its producers, or, in the
// joint phase, of the next set.
TEST_CASE("a joining producer's view change names only what it can prove", "[bft][view-change]")
{
   TEST_START(logger);
   SingleNode<node_type> node({"b", "c", "d", "e"});
   auto&                 n = node.nodes[0];

   auto root   = node.headState();
   auto block1 = makeBlock(root, "e", 3);
   auto block2 = makeBlock(block1, "e", 3);
   auto block3 = makeBlock(
       block2, "e", 3,
       BlockConfirm{block1.info().header.blockNum, confirmsOf({"b", "c", "d"}), std::nullopt});
   auto start = makeBlock(block3, "e", 3, setProducers(bft("a", "b", "c", "d")));

   Logged logged;
   node.send(block1);
   node.send(makePrepare(block1, "e"));
   node.send(block2);
   node.send(block3);
   node.send(start);
   runFor(node.ctx, 1s);
   REQUIRE(node.head().blockId == start.id());
   REQUIRE(orderToXid(n.best_prepared).id() == block1.id());
   REQUIRE(n.is_producer());
   {
      INFO("the block that makes a a producer");
      checkProven(n, n.make_view_change());
      CHECK(logged.count("invalid view change") == 0);
   }

   // The joint phase: the peers ask the next set's prepares too
   auto joint = makeBlock(start, "e", 3);
   auto proving =
       makeBlock(joint, "e", 3, makeBlockConfirm(joint, {"b", "c", "d"}, {"b", "c", "d"}));
   node.send(joint);
   node.send(makePrepare(joint, "c"));
   node.send(makePrepare(joint, "d"));
   node.send(makePrepare(joint, "e"));
   node.send(proving);
   runFor(node.ctx, 1s);
   REQUIRE(node.head().blockId == proving.id());
   REQUIRE(orderToXid(n.best_prepared).id() == joint.id());
   {
      auto pos = n.confirmations.find(joint.id());
      REQUIRE(pos != n.confirmations.end());
      REQUIRE(pos->second.prepares.size() == 3);
   }
   {
      INFO("a block of the joint phase");
      checkProven(n, n.make_view_change());
      CHECK(logged.count("invalid view change") == 0);
   }
}

// The leader's case. Producer a of [a,b,c,d] has the first block's
// irreversibility from the proof in the third and holds no prepare of it
// but its own; then the others go to view 8, which a leads, and their view
// changes name the first block with its prepares.
//
// Fails if a signs a view change it cannot prove, if a view change is
// refused, or if a does not go on to lead the view on top of the blocks it
// has.
TEST_CASE("a leader that learned of a commit from a block names what it can prove",
          "[bft][view-change]")
{
   TEST_START(logger);
   SingleNode<node_type> node({"a", "b", "c", "d"});
   auto&                 n = node.nodes[0];

   auto root   = node.headState();
   auto block1 = makeBlock(root, "b", 5);
   auto block2 = makeBlock(block1, "b", 5);
   auto block3 = makeBlock(
       block2, "b", 5,
       BlockConfirm{block1.info().header.blockNum, confirmsOf({"b", "c", "d"}), std::nullopt});
   node.send(makeViewChange("b", 5));
   node.send(makeViewChange("c", 5));
   node.send(block1);
   node.send(block2);
   node.send(block3);
   REQUIRE(node.head().blockId == block3.id());
   REQUIRE(n.chain().commit_index() == block1.info().header.blockNum);
   REQUIRE(orderToXid(n.best_prepared).id() == block1.id());

   Logged logged;
   for (auto producer : {"b", "c", "d"})
   {
      node.send(makeViewChange(producer, 8, block1.info(), {"b", "c", "d"}));
   }
   runFor(node.ctx, 6s);

   CHECK(logged.count("invalid view change") == 0);
   auto viewChange = n.make_view_change();
   checkProven(n, viewChange);
   CHECK(viewChange.best_prepared == block1.id());
   auto head = node.head().header;
   CHECK(head.blockNum > block3.info().header.blockNum);
   CHECK(head.producer == scriptProducer("a"));
   CHECK(head.term == 8);
   CHECK(n.chain().get_block_id(block3.info().header.blockNum) == block3.id());
}
