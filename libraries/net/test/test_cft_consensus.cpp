#include <psibase/cft.hpp>

#include <psibase/log.hpp>
#include <psibase/mock_routing.hpp>
#include <psibase/mock_timer.hpp>
#include <psibase/node.hpp>
#include <psibase/node_status.hpp>

#include <boost/asio/io_context.hpp>

#include <filesystem>
#include <random>

#include <catch2/catch_all.hpp>

#include "test_util.hpp"

using namespace psibase::net;
using namespace psibase;
using namespace psibase::test;
using namespace std::literals::chrono_literals;

using node_type = node<null_link, mock_routing, cft_consensus, ForkDb>;

TEST_CASE("cft crash", "[cft]")
{
   TEST_START(logger);

   boost::asio::io_context ctx;
   NodeSet<node_type>      nodes(ctx);

   setup<CftConsensus>(nodes, {"a", "b", "c"});

   timer_type    timer(ctx);
   global_random rng;
   loop(timer, 10s, [&]() { nodes.partition(NetworkPartition::subset(rng)); });
   // This should result in a steady stream of empty blocks
   runFor(ctx, 5min);
   timer.cancel();
   ctx.poll();

   PSIBASE_LOG(logger, info) << "Final sync";
   // Make all nodes active
   nodes.connect_all();
   runFor(ctx, 30s);

   auto final_state = nodes[0].chain().get_head_state();
   // Verify that all three chains are consistent
   CHECK(final_state->blockId() == nodes[1].chain().get_head_state()->blockId());
   CHECK(final_state->blockId() == nodes[2].chain().get_head_state()->blockId());
   // Verify that the final block looks sane
   mock_clock::time_point final_time{final_state->info.header.time.time_since_epoch()};
   CHECK(final_time <= mock_clock::now());
   CHECK(final_time >= mock_clock::now() - 2s);
   CHECK(final_state->info.header.commitNum == final_state->info.header.blockNum - 2);
}

std::vector<std::tuple<std::vector<std::string_view>, std::size_t>> cft_quorum = {
    {{"a"}, 1},
    {{"a", "b"}, 2},
    {{"a", "b", "c"}, 2},
    {{"a", "b", "c", "d"}, 3},
    {{"a", "b", "c", "d", "e"}, 3},
    {{"a", "b", "c", "d", "e", "f"}, 4},
    {{"a", "b", "c", "d", "e", "f", "g"}, 4},
};

TEST_CASE("cft quorum", "[cft]")
{
   TEST_START(logger);

   auto dataIndex = GENERATE_INDEX(cft_quorum);
   INFO("data-index: " << dataIndex);
   auto [prods, count] = cft_quorum.at(dataIndex);
   auto activeProds    = prods;
   activeProds.resize(count);

   boost::asio::io_context ctx;
   NodeSet<node_type>      nodes(ctx);

   setup<CftConsensus>(nodes, prods);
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

TEST_CASE("cft partition", "[cft]")
{
   TEST_START(logger);

   boost::asio::io_context ctx;
   NodeSet<node_type>      nodes(ctx);

   setup<CftConsensus>(nodes, {"a", "b", "c", "d"});

   timer_type    timer(ctx);
   global_random rng;
   loop(timer, 20s, [&]() { nodes.partition(NetworkPartition::split(rng)); });
   // This may advance the chain, because some information is propagated
   // between nodes as the network is repartitioned, but since a quorum is
   // never simultaneously connected, the chain should not be expected
   // to advance.
   runFor(ctx, 10min);
   ctx.poll();
   timer.cancel();
   ctx.poll();

   PSIBASE_LOG(logger, info) << "Final sync";
   // Make all nodes active
   nodes.connect_all();
   runFor(ctx, 20s);

   auto final_state = nodes[0].chain().get_head_state();
   for (const auto& node : nodes.nodes)
      CHECK(final_state->blockId() == node->chain().get_head_state()->blockId());
   // Verify that the final block looks sane
   mock_clock::time_point final_time{final_state->info.header.time.time_since_epoch()};
   CHECK(final_time <= mock_clock::now());
   CHECK(final_time >= mock_clock::now() - 2s);
   CHECK(final_state->info.header.commitNum >= final_state->info.header.blockNum - 2);
}

// A node that is the only producer cannot be replaced, so however long its
// thread is kept busy (a slow transaction, a loaded machine) it has to go on
// with the block it is building instead of standing down for an election
// that only it can win.
//
// The case that matters: a timer's handler is already queued when a long
// handler starts ahead of it, so by the time it runs the election deadline
// it would have found still in the future has passed.
TEST_CASE("cft sole producer survives a stall", "[cft]")
{
   TEST_START(logger);

   boost::asio::io_context ctx;
   NodeSet<node_type>      nodes(ctx);

   setup<CftConsensus>(nodes, {"a"});
   runFor(ctx, 20s);

   auto term     = nodes[0].chain().get_head_state()->info.header.term;
   auto blockNum = nodes[0].chain().get_head_state()->info.header.blockNum;

   for (int i = 0; i < 200; ++i)
   {
      // Timers that are due have their handlers queued...
      mock_clock::advance(mock_clock::now() + 1h);
      // ...behind something that takes longer than any election timeout
      mock_clock::stall(15s);
      ctx.poll();
      ctx.restart();
   }
   runFor(ctx, 5s);

   auto state = nodes[0].chain().get_head_state();
   CHECK(state->info.header.term == term);
   CHECK(state->info.header.blockNum > blockNum + 20);
   mock_clock::time_point final_time{state->info.header.time.time_since_epoch()};
   CHECK(final_time >= mock_clock::now() - 2s);
}

// doc/consensus/leaving.md: a leader that stops cleanly says so, and the
// others choose the next leader then, not when their timers end.
TEST_CASE("cft a leader that leaves is replaced at once", "[cft]")
{
   TEST_START(logger);

   boost::asio::io_context ctx;
   NodeSet<node_type>      nodes(ctx);

   setup<CftConsensus>(nodes, {"a", "b", "c"});
   runFor(ctx, 30s);

   auto head   = nodes[0].chain().get_head_state()->info.header;
   auto leader = head.producer;
   std::size_t leaving = 0;
   std::size_t staying = 0;
   for (std::size_t i = 0; i < 3; ++i)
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
// stop while blocks were moving.) The blocks of the leader still arrive at
// the nodes that stopped first, and start no wait again.
TEST_CASE("cft a node that is told to stop leaves no timer waiting", "[cft][leave]")
{
   TEST_START(logger);

   boost::asio::io_context ctx;
   NodeSet<node_type>      nodes(ctx);

   setup<CftConsensus>(nodes, {"a", "b", "c"});
   runFor(ctx, 30s);

   auto        head    = nodes[0].chain().get_head_state()->info.header;
   auto        leader  = head.producer;
   std::size_t leading = 0;
   for (std::size_t i = 0; i < 3; ++i)
      if (nodes[i].consensus().producer_name() == leader)
         leading = i;
   REQUIRE(nodes[leading].consensus().producer_name() == leader);
   // (every node has something to wait for while it runs)
   ctx.poll();
   REQUIRE(!ctx.stopped());
   ctx.restart();

   for (std::size_t i = 0; i < 3; ++i)
      if (i != leading)
         nodes[i].async_shutdown();
   runFor(ctx, 2s);
   CHECK(nodes[leading].chain().get_head_state()->info.header.blockNum > head.blockNum);
   nodes[leading].async_shutdown();
   ctx.poll();
   CHECK(ctx.stopped());
   ctx.restart();
   // Nor does what looks at the election timer again start a wait in a
   // node that is stopping (a change of the producers that arrives while
   // its connections are still open does).
   for (std::size_t i = 0; i < 3; ++i)
      nodes[i].consensus().randomize_timer();
   ctx.poll();
   CHECK(ctx.stopped());
}

// doc/consensus/state-deltas.md, section 1, rule 6: a leader that cannot
// start a block makes none, stays up and tries again at each block time,
// whatever the error. It says so at the first failure and then after 1,
// 2, 4 ... seconds (60 at most), and in its status; and once more when a
// block starts again. The twin of
// cft::a_leader_that_cannot_start_a_block_tries_again_and_says_so_less_and_less
// in rust/node/psinode/tests/consensus_sim.
TEST_CASE("cft a leader that cannot start a block tries again and says so less and less",
          "[cft][start-failure]")
{
   TEST_START(logger);

   boost::asio::io_context ctx;
   NodeSet<node_type>      nodes(ctx);

   setup<CftConsensus>(nodes, {"a"});
   runFor(ctx, 5s);

   auto& node   = nodes[0];
   auto& chain  = node.chain();
   auto  status = [&] { return rsBlockStartFailure(node.consensus()); };
   auto  height = [&] { return chain.get_head_state()->blockNum(); };
   CHECK(status() == "null");
   CHECK(!node.start_failure);

   const std::string error = "the store said \"no\"";
   const std::string line  = "Failed to start a block: " + error;
   const std::string again = "A block starts again (block ";
   Logged            logged;
   chain.startBlockFails = error;
   const auto head       = height();
   const auto setAt =
       std::chrono::duration_cast<std::chrono::seconds>(mock_clock::now().time_since_epoch())
           .count();
   CHECK_NOTHROW(runFor(ctx, 20s));
   // (the block that was open when the failure began is finished)
   const auto stoppedAt = height();
   CHECK(stoppedAt <= head + 1);
   CHECK(chain.getBlockContext() == nullptr);
   REQUIRE(node.start_failure);
   const auto failure = *node.start_failure;
   // an attempt at each block time
   CHECK(failure.attempts >= 17);
   CHECK(failure.attempts <= 21);
   // lines at 0, 1, 3, 7 and 15 s
   CHECK(failure.logged == 5);
   CHECK(logged.count(line) == 5);
   CHECK(logged.count(line + ". No block is made; the node tries again at each block time") == 1);
   CHECK(logged.count(line +
                      " (2 attempts failed in 1 s; the node tries again at each block time)") == 1);
   CHECK(logged.count(line +
                      " (4 attempts failed in 3 s; the node tries again at each block time)") == 1);
   CHECK(logged.count(line +
                      " (8 attempts failed in 7 s; the node tries again at each block time)") == 1);
   CHECK(logged.count(
             line + " (16 attempts failed in 15 s; the node tries again at each block time)") == 1);
   CHECK(status() ==
         "{\"error\":\"the store said \\\"no\\\"\",\"since\":" + std::to_string(failure.since) +
             ",\"attempts\":" + std::to_string(failure.attempts) + "}");
   // (seconds of the test's clock: the first failure came when the block
   // that was open had ended)
   CHECK(failure.since >= static_cast<std::uint64_t>(setAt));
   CHECK(failure.since <= static_cast<std::uint64_t>(setAt) + 2);

   // much later a line a minute
   CHECK_NOTHROW(runFor(ctx, 300s));
   REQUIRE(node.start_failure);
   const auto later = *node.start_failure;
   CHECK(later.since == failure.since);
   CHECK(later.attempts >= failure.attempts + 290);
   // 0, 1, 3, 7, 15, 31, 63, 123, 183, 243, 303
   CHECK(later.logged == 11);
   CHECK(logged.count(line) == 11);
   CHECK(height() == stoppedAt);
   CHECK(logged.count(again) == 0);

   // the cause goes: blocks again, and nothing is left of the failure
   chain.startBlockFails.reset();
   CHECK_NOTHROW(runFor(ctx, 3s));
   CHECK(height() > stoppedAt);
   CHECK(!node.start_failure);
   CHECK(status() == "null");
   CHECK(logged.count(line) == 11);
   CHECK(logged.count(again) == 1);
   CHECK(logged.count(again + std::to_string(stoppedAt + 1) + "), after ") == 1);
   CHECK(logged.count(". The last error was: " + error) == 1);
}

// The texts of a status are JSON whatever an error holds.
TEST_CASE("the status writes an error text as a JSON string", "[cft][start-failure]")
{
   CHECK(rsJsonString("") == "\"\"");
   CHECK(rsJsonString("plain") == "\"plain\"");
   CHECK(rsJsonString("a \"b\" \\ c") == "\"a \\\"b\\\" \\\\ c\"");
   CHECK(rsJsonString("one\ntwo\ttab\x01\x1f") == "\"one\\ntwo\\u0009tab\\u0001\\u001f\"");
   // UTF-8 as it is: two, three and four bytes
   CHECK(rsJsonString("\xc3\xa9 \xe2\x82\xac \xf0\x9f\x98\x80") ==
         "\"\xc3\xa9 \xe2\x82\xac \xf0\x9f\x98\x80\"");
   // what is not UTF-8 (a lone byte, a cut sequence, an overlong form, a
   // surrogate, a value past U+10FFFF) is U+FFFD for each byte
   CHECK(rsJsonString("a\xffz") == "\"a\xef\xbf\xbdz\"");
   CHECK(rsJsonString("a\xe2\x82") == "\"a\xef\xbf\xbd\xef\xbf\xbd\"");
   CHECK(rsJsonString("\xc0\x80") == "\"\xef\xbf\xbd\xef\xbf\xbd\"");
   CHECK(rsJsonString("\xed\xa0\x80") == "\"\xef\xbf\xbd\xef\xbf\xbd\xef\xbf\xbd\"");
   CHECK(rsJsonString("\xf4\x90\x80\x80") ==
         "\"\xef\xbf\xbd\xef\xbf\xbd\xef\xbf\xbd\xef\xbf\xbd\"");
}
