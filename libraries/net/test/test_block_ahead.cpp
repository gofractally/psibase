// A block dated ahead of a node's clock (gofractally/psibase#2591;
// blocknet.hpp, blockAheadBound): a node does not build on it, confirm it,
// vote for it or make it irreversible before its clock is within the bound
// of the block's time. The block waits at the door of the node, with the
// votes that name it, and is taken when its time has come.
//
// The nodes of a test share one clock, so no node can be given a clock
// that is behind the others'. The block is made by the leader itself: the
// block it has open is opened again with a later time and goes out the
// usual way, when the leader's block timer ends one second later. To the
// other nodes it is a received block dated ahead of their clock. (A leader
// that keeps the rule makes no such block: start_leader.)
//
// The Rust node's tests of the same rule have the names of the first
// three cases.

#include <psibase/bft.hpp>
#include <psibase/cft.hpp>

#include <psibase/log.hpp>
#include <psibase/mock_routing.hpp>
#include <psibase/mock_timer.hpp>
#include <psibase/node.hpp>
#include <psibase/peer_manager.hpp>
#include <psibase/shortest_path_routing.hpp>

#include <boost/asio/io_context.hpp>

#include <algorithm>
#include <chrono>
#include <cstdint>
#include <cstdlib>
#include <cstring>
#include <functional>
#include <memory>
#include <optional>
#include <span>
#include <string>
#include <string_view>
#include <utility>
#include <variant>
#include <vector>

#include <catch2/catch_all.hpp>

#include "connection_pair.hpp"
#include "test_util.hpp"

using namespace psibase::net;
using namespace psibase;
using namespace psibase::test;
using namespace std::literals::chrono_literals;

namespace
{
   constexpr std::int64_t bound = blockAheadBound.count();

   std::int64_t clockSeconds()
   {
      return std::chrono::duration_cast<std::chrono::seconds>(mock_clock::now().time_since_epoch())
          .count();
   }

   // What every node has, as a text (shown when a check fails, and printed
   // with PSIBASE_SAY_BLOCK_AHEAD=1)
   template <typename Nodes>
   std::string seen(Nodes& nodes, std::string_view when)
   {
      std::string text{when};
      text += ": clock " + std::to_string(clockSeconds());
      for (auto& n : nodes.nodes)
      {
         auto  head = n->chain().get_head_state();
         auto* open = n->chain().getBlockContext();
         auto  held = n->node.held();
         text += "\n   " + n->node.producer_name().str() + ": head " +
                 std::to_string(head->info.header.blockNum) + " by " +
                 head->info.header.producer.str() + " term " +
                 std::to_string(head->info.header.term) + " time " +
                 std::to_string(secondsOf(head->info.header.time)) + " commit " +
                 std::to_string(n->chain().commit_index()) + " held " + std::to_string(held.first) +
                 " (" + std::to_string(held.second) + " bytes)";
         if (open)
            text += " OPEN " + std::to_string(open->current.header.blockNum) + " time " +
                    std::to_string(secondsOf(open->current.header.time)) + " term " +
                    std::to_string(open->current.header.term);
      }
      if (std::getenv("PSIBASE_SAY_BLOCK_AHEAD"))
         WARN(text);
      return text;
   }

   template <typename Node>
   struct Ahead
   {
      TestNode<Node>* leader = nullptr;
      BlockNum        num    = 0;
      BlockTime       time;
      // Known when the block has gone out (sent)
      Checksum256 id;
   };

   // The nodes of a test are a NodeSet (the tests' mock routing) or a
   // Routed (psinode's routing): both have `nodes`.
   template <typename Nodes>
   using AheadIn = Ahead<std::remove_cvref_t<decltype(std::declval<Nodes&>().nodes.front()->node)>>;

   // The leader's open block is opened again with the time `time`. It goes
   // out when the leader's block timer ends: one second from now.
   template <typename Nodes>
   AheadIn<Nodes> openAt(Nodes& nodes, BlockTime time)
   {
      AheadIn<Nodes> result;
      for (auto& n : nodes.nodes)
         if (n->chain().getBlockContext())
         {
            REQUIRE(!result.leader);
            result.leader = n.get();
         }
      REQUIRE(result.leader);
      const auto open = result.leader->chain().getBlockContext()->current.header;
      // (the open block is that of this second, so its timer ends at the next)
      REQUIRE(secondsOf(open.time) == clockSeconds());
      result.num  = open.blockNum;
      result.time = time;
      result.leader->chain().abort_block();
      result.leader->chain().start_block(time, open.producer, open.term, open.commitNum);
      return result;
   }

   // The same, dated `seconds` after the clock of the moment it goes out
   template <typename Nodes>
   AheadIn<Nodes> openAhead(Nodes& nodes, std::int64_t seconds)
   {
      return openAt(nodes, blockTimeFromSeconds(clockSeconds() + 1 + seconds));
   }

   // The block has gone out: the leader has it as its head
   template <typename Node>
   void sent(Ahead<Node>& x)
   {
      auto head = x.leader->chain().get_head_state();
      REQUIRE(head->info.header.blockNum == x.num);
      REQUIRE(head->info.header.time == x.time);
      x.id = head->blockId();
   }

   template <typename Nodes>
   std::size_t openBlocks(Nodes& nodes)
   {
      std::size_t result = 0;
      for (auto& n : nodes.nodes)
         result += n->chain().getBlockContext() != nullptr;
      return result;
   }

   template <typename Node>
   bool has(TestNode<Node>& n, const Checksum256& id)
   {
      return n.chain().get_state(id) != nullptr;
   }

   template <typename Nodes>
   std::size_t irreversibleAt(Nodes& nodes, BlockNum num)
   {
      std::size_t result = 0;
      for (auto& n : nodes.nodes)
         result += n->chain().commit_index() >= num;
      return result;
   }

   template <typename Node>
   BlockTime timeOf(TestNode<Node>& n, BlockNum num)
   {
      auto block = n.chain().get_block_by_num(num);
      REQUIRE(!!block);
      return (*block)->block().header().time().unpack();
   }

   // No node has a block that is dated after the clock, apart from `x`,
   // and none is open that is
   template <typename Nodes>
   void nothingDatedAhead(Nodes& nodes, const AheadIn<Nodes>& x)
   {
      for (auto& n : nodes.nodes)
      {
         auto head = n->chain().get_head_state();
         if (head->blockId() != x.id)
            CHECK(secondsOf(head->info.header.time) <= clockSeconds());
         if (auto* open = n->chain().getBlockContext())
            CHECK(secondsOf(open->current.header.time) <= clockSeconds());
      }
   }

   // The block is held by every node but the one that made it: it is not
   // in their fork database, and it is irreversible nowhere. The leader
   // builds nothing on it.
   template <typename Nodes>
   void isHeld(Nodes& nodes, const AheadIn<Nodes>& x)
   {
      for (auto& n : nodes.nodes)
      {
         if (n.get() == x.leader)
            continue;
         CHECK(!has(*n, x.id));
         CHECK(n->node.held().first >= 1);
         CHECK(n->node._held_ids.count(x.id) == 1);
      }
      CHECK(irreversibleAt(nodes, x.num) == 0);
      CHECK(x.leader->chain().get_head_state()->blockId() == x.id);
      CHECK(x.leader->chain().getBlockContext() == nullptr);
   }

   // {blocks, votes} that a node holds, over all its connections
   template <typename Node>
   std::pair<std::size_t, std::size_t> heldKinds(Node& node)
   {
      std::pair<std::size_t, std::size_t> result{};
      for (const auto& peer : node.consensus()._peers)
         for (const auto& entry : peer->held)
            ++(entry.block ? result.first : result.second);
      return result;
   }

   template <typename Nodes>
   void nothingHeld(Nodes& nodes)
   {
      for (auto& n : nodes.nodes)
      {
         CHECK(n->node.held() == std::pair<std::size_t, std::size_t>{});
         CHECK(n->node._held_ids.empty());
      }
   }

   // After the wait the chain runs again, and every node has `x` in it
   template <typename Nodes>
   void runsOnFrom(Nodes& nodes, const AheadIn<Nodes>& x)
   {
      for (auto& n : nodes.nodes)
      {
         auto head = n->chain().get_head_state();
         CHECK(head->info.header.blockNum > x.num);
         CHECK(n->chain().get_block_id(x.num) == x.id);
         CHECK(secondsOf(timeOf(*n, x.num + 1)) > secondsOf(x.time));
         CHECK(secondsOf(head->info.header.time) <= clockSeconds());
      }
   }
}  // namespace

using cft_node = node<null_link, mock_routing, cft_consensus, ForkDb>;
using bft_node = node<null_link, mock_routing, bft_consensus, ForkDb>;

TEST_CASE("a block is ahead when its time is more than the bound after the clock's second",
          "[ahead]")
{
   using time_point = mock_clock::time_point;
   const auto at    = [](std::int64_t s) { return blockTimeFromSeconds(s); };
   CHECK(!blockIsAhead(at(1000), time_point{1000s}));
   CHECK(!blockIsAhead(at(1000 + bound), time_point{1000s}));
   CHECK(blockIsAhead(at(1000 + bound + 1), time_point{1000s}));
   // The clock in whole seconds: 999 ms later the same blocks are ahead
   CHECK(!blockIsAhead(at(1000 + bound), time_point{1000s + 999ms}));
   CHECK(blockIsAhead(at(1000 + bound + 1), time_point{1000s + 999ms}));
   CHECK(!blockIsAhead(at(1000 + bound + 1), time_point{1001s}));
   // A block of the past, the first and the last time a block can have
   CHECK(!blockIsAhead(at(5), time_point{1000s}));
   CHECK(!blockIsAhead(at(0), time_point{0s}));
   CHECK(blockIsAhead(at(0xffff'fffell), time_point{1000s}));
   CHECK(!blockIsAhead(at(0xffff'fffell), time_point{std::chrono::seconds{0xffff'fffell - bound}}));
   // The instant the timer of a held block is set for: at it the block is
   // not ahead, a moment before it is
   for (std::int64_t s : {0ll, 29ll, 30ll, 31ll, 1000ll, 0xffff'fffell})
   {
      const auto from = blockNotAheadFrom<time_point>(at(s));
      CHECK(from == time_point{std::chrono::seconds{s - bound}});
      CHECK(!blockIsAhead(at(s), from));
      CHECK(blockIsAhead(at(s), from - time_point::duration{1}));
   }
}

// BFT, four producers: the block is dated bound + 5 s ahead. For five
// seconds no node but its maker has it; then every node has it as its
// head, and it is irreversible at all four while it is still the head and
// no later block exists. (The three that held it are a quorum without
// its maker: that the maker's votes waited behind the block is shown by
// the cases with one producer away, below.) Nothing is built on it before
// the clock has reached its time.
TEST_CASE("a_block_dated_past_the_bound_is_held_until_its_time (BFT)", "[ahead]")
{
   TEST_START(logger);
   boost::asio::io_context ctx;
   NodeSet<bft_node>       nodes(ctx);
   setup<BftConsensus>(nodes, {"a", "b", "c", "d"});
   runFor(ctx, 20s);
   INFO(seen(nodes, "before"));

   auto x = openAhead(nodes, bound + 5);
   runFor(ctx, 1500ms);
   sent(x);
   INFO(seen(nodes, "0.5 s after it went out"));
   isHeld(nodes, x);

   runFor(ctx, 4s);
   INFO(seen(nodes, "4.5 s after"));
   isHeld(nodes, x);
   CHECK(openBlocks(nodes) == 0);

   // Its time less the bound has come
   runFor(ctx, 1s);
   INFO(seen(nodes, "5.5 s after"));
   for (auto& n : nodes.nodes)
   {
      CHECK(has(*n, x.id));
      CHECK(n->chain().get_head_state()->blockId() == x.id);
   }
   CHECK(irreversibleAt(nodes, x.num) == 4);
   nothingHeld(nodes);
   CHECK(openBlocks(nodes) == 0);

   // No block follows before the clock is at its time
   runFor(ctx, std::chrono::seconds{bound});
   INFO(seen(nodes, "0.5 s before the clock is at its time plus a second"));
   for (auto& n : nodes.nodes)
      CHECK(n->chain().get_head_state()->blockId() == x.id);
   CHECK(openBlocks(nodes) == 0);

   runFor(ctx, 90s);
   INFO(seen(nodes, "90 s later"));
   runsOnFrom(nodes, x);
}

// CFT, three producers. A follower that hears nothing of its leader for
// two to four seconds stands for election, so the block is dated only
// bound + 1 s ahead: it is held for the one second; then every node has
// it as its head and the leader has it irreversible.
TEST_CASE("a_block_dated_past_the_bound_is_held_until_its_time (CFT)", "[ahead]")
{
   TEST_START(logger);
   boost::asio::io_context ctx;
   NodeSet<cft_node>       nodes(ctx);
   setup<CftConsensus>(nodes, {"a", "b", "c"});
   runFor(ctx, 20s);
   INFO(seen(nodes, "before"));

   auto x = openAhead(nodes, bound + 1);
   runFor(ctx, 1500ms);
   sent(x);
   INFO(seen(nodes, "0.5 s after it went out"));
   isHeld(nodes, x);
   CHECK(openBlocks(nodes) == 0);

   runFor(ctx, 1s);
   INFO(seen(nodes, "1.5 s after"));
   for (auto& n : nodes.nodes)
   {
      CHECK(has(*n, x.id));
      CHECK(n->chain().get_head_state()->blockId() == x.id);
   }
   CHECK(x.leader->chain().commit_index() >= x.num);
   nothingHeld(nodes);
   CHECK(openBlocks(nodes) == 0);

   runFor(ctx, std::chrono::seconds{bound});
   INFO(seen(nodes, "0.5 s before the clock is at its time plus a second"));
   for (auto& n : nodes.nodes)
      CHECK(n->chain().get_head_state()->blockId() == x.id);
   CHECK(openBlocks(nodes) == 0);

   runFor(ctx, 90s);
   INFO(seen(nodes, "90 s later"));
   runsOnFrom(nodes, x);
}

// Inside the bound, and exactly at it: the block is taken as any block,
// at once, and nothing is ever held.
template <typename Consensus, typename Node>
void takenAtOnce(const std::vector<std::string_view>& producers,
                 std::int64_t                         ahead,
                 std::size_t                          irreversible)
{
   TEST_START(logger);
   boost::asio::io_context ctx;
   NodeSet<Node>           nodes(ctx);
   setup<Consensus>(nodes, producers);
   runFor(ctx, 20s);
   INFO(seen(nodes, "before"));

   auto x = openAhead(nodes, ahead);
   runFor(ctx, 1500ms);
   sent(x);
   INFO(seen(nodes, "0.5 s after it went out"));
   for (auto& n : nodes.nodes)
   {
      CHECK(n->chain().get_head_state()->blockId() == x.id);
      CHECK(n->node.heldTotal == 0);
   }
   CHECK(irreversibleAt(nodes, x.num) >= irreversible);
   nothingHeld(nodes);
   // The next block waits for the clock all the same
   CHECK(openBlocks(nodes) == 0);
}

TEST_CASE("a_block_dated_inside_the_bound_is_taken_at_once (CFT)", "[ahead]")
{
   takenAtOnce<CftConsensus, cft_node>({"a", "b", "c"}, bound - 5, 1);
}

TEST_CASE("a_block_dated_inside_the_bound_is_taken_at_once (BFT)", "[ahead]")
{
   takenAtOnce<BftConsensus, bft_node>({"a", "b", "c", "d"}, bound - 5, 4);
}

TEST_CASE("a block dated exactly the bound ahead is taken at once (CFT)", "[ahead]")
{
   takenAtOnce<CftConsensus, cft_node>({"a", "b", "c"}, bound, 1);
}

TEST_CASE("a block dated exactly the bound ahead is taken at once (BFT)", "[ahead]")
{
   takenAtOnce<BftConsensus, bft_node>({"a", "b", "c", "d"}, bound, 4);
}

// One producer, so that no election comes between: its head is dated 10 s
// ahead of its clock. It opens no block until its clock is a second past
// the head's time, then one dated that second, and from there one a second.
TEST_CASE("a_producer_waits_for_a_parent_dated_ahead", "[ahead]")
{
   TEST_START(logger);
   boost::asio::io_context ctx;
   NodeSet<cft_node>       nodes(ctx);
   setup<CftConsensus>(nodes, {"a"});
   runFor(ctx, 20s);
   INFO(seen(nodes, "before"));

   auto x = openAhead(nodes, 10);
   runFor(ctx, 1500ms);
   sent(x);
   auto& a = *x.leader;
   // 0.5 s after it went out the clock is 10 s before its time, and the
   // block after it is dated one second later still: eleven seconds
   for (int i = 0; i < 11; ++i)
   {
      INFO(seen(nodes, "waiting, second " + std::to_string(i)));
      CHECK(a.chain().get_head_state()->blockId() == x.id);
      CHECK(a.chain().getBlockContext() == nullptr);
      CHECK(secondsOf(x.time) + 1 > clockSeconds());
      if (i == 3)
      {
         // A transaction that did not fit the last block is held for the
         // next one, and the transaction loop runs while the leader has
         // no block open: the transaction stays where it is. (The loop
         // asks the open block whether it fits.)
         auto& node             = a.node.consensus();
         node._held_transaction = SignedTransaction{};
         node.schedule_process_transactions();
         ctx.restart();
         ctx.poll();
         CHECK(node._held_transaction.has_value());
         CHECK(!node._trx_loop_running);
         node._held_transaction.reset();
      }
      runFor(ctx, 1s);
   }
   // The clock is at the head's time plus a second: the block is open
   INFO(seen(nodes, "at the time"));
   CHECK(clockSeconds() == secondsOf(x.time) + 1);
   REQUIRE(a.chain().getBlockContext() != nullptr);
   CHECK(a.chain().getBlockContext()->current.header.blockNum == x.num + 1);
   CHECK(secondsOf(a.chain().getBlockContext()->current.header.time) == secondsOf(x.time) + 1);

   for (int i = 1; i <= 5; ++i)
   {
      runFor(ctx, 1s);
      INFO(seen(nodes, "running again, second " + std::to_string(i)));
      auto head = a.chain().get_head_state();
      CHECK(head->info.header.blockNum == x.num + i);
      CHECK(secondsOf(head->info.header.time) == secondsOf(x.time) + i);
      nothingDatedAhead(nodes, x);
   }
}

// The same with other producers about: no block is opened on the head
// before the clock is at the head's time plus a second, and no block is
// ever dated after the clock.
template <typename Consensus, typename Node>
void producersWait(const std::vector<std::string_view>& producers)
{
   TEST_START(logger);
   boost::asio::io_context ctx;
   NodeSet<Node>           nodes(ctx);
   setup<Consensus>(nodes, producers);
   runFor(ctx, 20s);
   INFO(seen(nodes, "before"));

   auto x = openAhead(nodes, 10);
   runFor(ctx, 1500ms);
   sent(x);
   for (int i = 0; i < 11; ++i)
   {
      INFO(seen(nodes, "waiting, second " + std::to_string(i)));
      for (auto& n : nodes.nodes)
         CHECK(n->chain().get_head_state()->blockId() == x.id);
      CHECK(openBlocks(nodes) == 0);
      runFor(ctx, 1s);
   }
   for (int i = 0; i < 90; ++i)
   {
      runFor(ctx, 1s);
      INFO(seen(nodes, "after, second " + std::to_string(i)));
      nothingDatedAhead(nodes, x);
   }
   INFO(seen(nodes, "at the end"));
   runsOnFrom(nodes, x);
   nothingHeld(nodes);
}

TEST_CASE("producers wait for a parent dated ahead (CFT)", "[ahead]")
{
   producersWait<CftConsensus, cft_node>({"a", "b", "c"});
}

TEST_CASE("producers wait for a parent dated ahead (BFT)", "[ahead]")
{
   producersWait<BftConsensus, bft_node>({"a", "b", "c", "d"});
}

// A block at the last second a block can have. The nodes that did not make
// it never take it: they choose a leader that builds on the block before
// it, and the chain goes on from there. The node that made it follows.
// (That what a connection sends after a held block waits behind it, and
// the refusal at the limit, are in the case of the limits.)
template <typename Consensus, typename Node>
void neverTaken(const std::vector<std::string_view>& producers)
{
   TEST_START(logger);
   boost::asio::io_context ctx;
   NodeSet<Node>           nodes(ctx);
   setup<Consensus>(nodes, producers);
   runFor(ctx, 20s);
   INFO(seen(nodes, "before"));

   auto x = openAt(nodes, blockTimeFromSeconds(0xffff'fffell));
   runFor(ctx, 1500ms);
   sent(x);
   INFO(seen(nodes, "0.5 s after it went out"));
   isHeld(nodes, x);

   runFor(ctx, 120s);
   INFO(seen(nodes, "two minutes later"));
   for (auto& n : nodes.nodes)
   {
      // irreversible blocks at its height and after, and it is none of them
      CHECK(n->chain().commit_index() >= x.num + 20);
      CHECK(n->chain().get_block_id(x.num) != x.id);
      CHECK(secondsOf(n->chain().get_head_state()->info.header.time) <= clockSeconds());
      if (n.get() != x.leader)
      {
         CHECK(!has(*n, x.id));
         CHECK(n->node._held_ids.count(x.id) == 1);
      }
   }
}

TEST_CASE("a block dated at the last second is never taken, and the chain goes on (CFT)", "[ahead]")
{
   neverTaken<CftConsensus, cft_node>({"a", "b", "c"});
}

TEST_CASE("a block dated at the last second is never taken, and the chain goes on (BFT)", "[ahead]")
{
   neverTaken<BftConsensus, bft_node>({"a", "b", "c", "d"});
}

// Two blocks ahead, one on the other, and held for longer than the nodes
// wait for a leader: a block that is not ahead is made at the first one's
// height and chosen. When the two come due they are taken as any late
// fork is: nothing of them is held any more, no peer is given up for
// them, and the chain stays as it is.
template <typename Consensus, typename Node>
void forkNotAheadIsChosen(const std::vector<std::string_view>& producers, std::int64_t hold)
{
   TEST_START(logger);
   boost::asio::io_context ctx;
   NodeSet<Node>           nodes(ctx);
   setup<Consensus>(nodes, producers);
   runFor(ctx, 20s);
   INFO(seen(nodes, "before"));

   auto x = openAhead(nodes, bound + hold);
   runFor(ctx, 1500ms);
   sent(x);
   // A second block on it, made the same way: opened by hand, a second
   // later, and finished at once
   {
      const auto head = x.leader->chain().get_head_state()->info.header;
      REQUIRE(x.leader->chain().getBlockContext() == nullptr);
      // (the leader waits for the clock: that wait is ended as where a
      // leader is told to finish its block at once)
      ++x.leader->node._leader_cancel;
      x.leader->node._block_timer.cancel();
      x.leader->chain().start_block(blockTimeFromSeconds(secondsOf(x.time) + 1), head.producer,
                                    head.term, head.commitNum);
      x.leader->node.produce_block();
   }
   const auto second = x.leader->chain().get_head_state()->blockId();
   REQUIRE(x.leader->chain().get_head_state()->info.header.blockNum == x.num + 1);
   runFor(ctx, 500ms);
   INFO(seen(nodes, "1 s after the first went out"));
   for (auto& n : nodes.nodes)
   {
      if (n.get() == x.leader)
         continue;
      CHECK(!has(*n, x.id));
      CHECK(!has(*n, second));
      CHECK(n->node._held_ids.count(x.id) == 1);
      CHECK(n->node._held_ids.count(second) == 1);
   }
   CHECK(irreversibleAt(nodes, x.num) == 0);

   // Half a second before the first comes due: the others have a block at
   // its height that is not it
   runFor(ctx, std::chrono::seconds{hold - 2});
   INFO(seen(nodes, "0.5 s before the first comes due"));
   for (auto& n : nodes.nodes)
   {
      if (n.get() == x.leader)
         continue;
      CHECK(n->chain().get_head_state()->info.header.blockNum >= x.num);
      CHECK(n->chain().get_block_id(x.num) != x.id);
      CHECK(n->node._held_ids.count(x.id) == 1);
      CHECK(n->node._held_ids.count(second) == 1);
   }

   // Both have come due
   runFor(ctx, 2s);
   INFO(seen(nodes, "1.5 s after the first came due"));
   for (auto& n : nodes.nodes)
   {
      CHECK(n->node._held_ids.count(x.id) == 0);
      CHECK(n->node._held_ids.count(second) == 0);
   }

   runFor(ctx, 60s);
   INFO(seen(nodes, "a minute later"));
   for (auto& n : nodes.nodes)
   {
      CHECK(n->chain().commit_index() >= x.num + 20);
      CHECK(n->chain().get_block_id(x.num) != x.id);
      CHECK(n->chain().get_block_id(x.num + 1) != second);
      CHECK(secondsOf(n->chain().get_head_state()->info.header.time) <= clockSeconds());
      // (no peer was given up for the two blocks that came due)
      CHECK(n->node.network().dropped.empty());
   }
   nothingHeld(nodes);
}

TEST_CASE("a fork that is not ahead is chosen over a longer one that is (CFT)", "[ahead]")
{
   forkNotAheadIsChosen<CftConsensus, cft_node>({"a", "b", "c"}, 15);
}

TEST_CASE("a fork that is not ahead is chosen over a longer one that is (BFT)", "[ahead]")
{
   forkNotAheadIsChosen<BftConsensus, bft_node>({"a", "b", "c", "d"}, 25);
}

// The block that ends the wait of a held one comes behind it. The clock
// reaches a held block's time and the node's timer has not run yet; the
// next thing that comes is the block built on the held one. It does not
// overtake the block it builds on: it waits behind it though it is not
// ahead itself, and the timer, which is due, takes the two in their order.
TEST_CASE("a_block_that_arrives_when_a_held_ones_time_has_come_is_taken_after_it", "[ahead]")
{
   TEST_START(logger);
   boost::asio::io_context ctx;
   NodeSet<bft_node>       nodes(ctx);
   setup<BftConsensus>(nodes, {"a", "b", "c", "d"});
   runFor(ctx, 20s);

   auto x = openAhead(nodes, bound + 5);
   runFor(ctx, 1500ms);
   sent(x);
   isHeld(nodes, x);

   // The clock moves and nothing runs
   mock_clock::stall(6s);
   REQUIRE(secondsOf(x.time) + 1 <= clockSeconds() + bound);
   // The next thing is the child, made as the first was and sent at once
   {
      const auto head = x.leader->chain().get_head_state()->info.header;
      REQUIRE(x.leader->chain().getBlockContext() == nullptr);
      ++x.leader->node._leader_cancel;
      x.leader->node._block_timer.cancel();
      x.leader->chain().start_block(blockTimeFromSeconds(secondsOf(x.time) + 1), head.producer,
                                    head.term, head.commitNum);
      x.leader->node.produce_block();
   }
   const auto second = x.leader->chain().get_head_state()->blockId();
   REQUIRE(x.leader->chain().get_head_state()->info.header.blockNum == x.num + 1);
   ctx.restart();
   ctx.poll();
   INFO(seen(nodes, "the child has come, no timer has run"));
   for (auto& n : nodes.nodes)
   {
      if (n.get() == x.leader)
         continue;
      CHECK(!has(*n, x.id));
      CHECK(!has(*n, second));
      CHECK(heldKinds(n->node).first == 2);
   }

   // The timers that are due run
   runFor(ctx, 1ms);
   INFO(seen(nodes, "the timers that were due have run"));
   for (auto& n : nodes.nodes)
   {
      CHECK(has(*n, x.id));
      CHECK(has(*n, second));
      CHECK(n->chain().get_head_state()->blockId() == second);
      CHECK(n->node.network().dropped.empty());
   }
   nothingHeld(nodes);
}

// The votes that come for a held block wait behind it. Three of four BFT
// producers are up, so a block needs the prepare and the commit of all
// three. The leader's prepare reaches the other two while they hold the
// block; a vote for a block that is not in the fork database is dropped,
// and no producer sends its vote again later. With the vote kept behind
// the block, the
// block is irreversible at all three as soon as it is taken, and no later
// block is needed for it: none is made before the clock is at its time.
TEST_CASE("the votes for a held block wait behind it (BFT)", "[ahead]")
{
   TEST_START(logger);
   boost::asio::io_context ctx;
   NodeSet<bft_node>       nodes(ctx);
   setup<BftConsensus>(nodes, {"a", "b", "c", "d"});
   runFor(ctx, 20s);
   // The node that has no block open goes away, whichever it is not the leader
   TestNode<bft_node>* leader = nullptr;
   for (auto& n : nodes.nodes)
      if (n->chain().getBlockContext())
         leader = n.get();
   REQUIRE(leader);
   std::vector<std::string_view> up;
   std::string                   names[4];
   TestNode<bft_node>*           away = nullptr;
   for (std::size_t i = 0; i < nodes.nodes.size(); ++i)
   {
      auto& n  = nodes.nodes[i];
      names[i] = n->node.producer_name().str();
      if (!away && n.get() != leader)
         away = n.get();
      else
         up.push_back(names[i]);
   }
   REQUIRE(up.size() == 3);
   nodes.partition(NetworkPartition{up});
   runFor(ctx, 20s);
   INFO(seen(nodes, "before, one producer away"));
   REQUIRE(leader->chain().getBlockContext());

   auto x = openAhead(nodes, bound + 5);
   REQUIRE(x.leader == leader);
   runFor(ctx, 1500ms);
   sent(x);
   INFO(seen(nodes, "0.5 s after it went out"));
   for (auto& n : nodes.nodes)
   {
      if (n.get() == leader || n.get() == away)
         continue;
      CHECK(!has(*n, x.id));
      // The block, once, and the leader's prepare behind it. (The leader
      // sends its prepare when it produces the block and again when it
      // accepts it, so there are two copies of the one vote.)
      const auto kinds = heldKinds(n->node);
      CHECK(kinds.first == 1);
      CHECK(kinds.second >= 1);
      CHECK(n->node.held().first == kinds.first + kinds.second);
   }
   CHECK(irreversibleAt(nodes, x.num) == 0);

   runFor(ctx, 5s);
   INFO(seen(nodes, "5.5 s after"));
   for (auto& n : nodes.nodes)
   {
      if (n.get() == away)
         continue;
      CHECK(n->chain().get_head_state()->blockId() == x.id);
      CHECK(n->chain().commit_index() >= x.num);
      CHECK(n->node.held() == std::pair<std::size_t, std::size_t>{});
   }
   CHECK(openBlocks(nodes) == 0);
}

// (The nodes of this case have the tests' mock routing, which checks no
// signature. The same with psinode's routing is below.)
//
// What a connection may hold, by direct delivery to one node: the door is
// before the signature, so any block of the chain dated at the last second
// will do.
TEST_CASE("a connection holds maxHeldEntries entries and maxHeldBytes bytes, and no more",
          "[ahead]")
{
   TEST_START(logger);
   boost::asio::io_context ctx;
   NodeSet<cft_node>       nodes(ctx);
   setup<CftConsensus>(nodes, {"a", "b", "c"});
   runFor(ctx, 20s);

   auto& node = nodes.nodes[0]->node;
   REQUIRE(node.consensus()._peers.size() == 2);
   const auto first  = node.consensus()._peers[0]->id;
   const auto second = node.consensus()._peers[1]->id;

   auto stored = node.chain().get_block_by_num(2);
   REQUIRE(!!stored);
   const auto old = *stored;
   auto       far = [&](std::size_t signatureBytes)
   {
      SignedBlock block       = old->unpack();
      block.block.header.time = blockTimeFromSeconds(0xffff'fffell);
      if (signatureBytes)
         block.signature.assign(signatureBytes, 'x');
      return psio::shared_pssz<SignedBlock>{block};
   };
   const auto        block = far(0);
   const std::size_t bytes = psio::bytes(block).size();
   const Checksum256 id    = packedHeaderBlockId(packedSignedBlockHeaderBytes(psio::bytes(block)));
   using Held              = std::pair<std::size_t, std::size_t>;

   // A block that is not ahead, on a connection that holds nothing: taken
   // at once (the node has it, so nothing comes of it)
   node.recv(first, BlockMessage{old});
   CHECK(node.held() == Held{});

   // Bytes that are a block to a reader that skips what it does not
   // know, and that are not exactly a block's packing, are refused at the
   // door when they are dated ahead, as the fork database refuses them:
   // nothing of them is held. (The signed block with one more place
   // after its own three, as a later program might pack it; by hand, as
   // in test_exact_bytes.cpp.)
   {
      SignedBlock full       = old->unpack();
      full.block.header.time = blockTimeFromSeconds(0xffff'fffell);
      full.signature         = {'s'};
      full.auxConsensusData  = std::vector<char>{'a'};
      const auto packed      = psio::to_pssz(full);
      auto       le32        = [](const std::vector<char>& bytes, std::size_t at)
      {
         std::uint32_t value;
         std::memcpy(&value, bytes.data() + at, 4);
         return value;
      };
      auto put = [](std::vector<char>& out, std::uint32_t n)
      {
         for (int i = 0; i < 4; ++i)
            out.push_back(static_cast<char>(n >> (8 * i)));
      };
      const auto fixed = le32(packed, 0);
      REQUIRE(fixed == 12);
      std::vector<char> more;
      put(more, fixed + 4);
      for (std::size_t at = 0; at < fixed; at += 4)
         put(more, le32(packed, 4 + at) + 4);
      put(more, static_cast<std::uint32_t>(packed.size()));
      more.insert(more.end(), packed.begin() + 4 + fixed, packed.end());
      for (char c : {7, 0, 0, 0})
         more.push_back(c);
      REQUIRE(psio::validate_pssz<SignedBlock>(std::span<const char>{more}).ok());
      const psio::shared_pssz<SignedBlock> other{more};
      REQUIRE(!isExactPssz(other));
      REQUIRE(blockIsAhead(other->block().header().time().unpack(), mock_clock::now()));
      CHECK_THROWS_WITH(node.recv(first, BlockMessage{other}),
                        "block: " + std::string(notExactPssz));
      CHECK(node.held() == Held{});
      CHECK(node._held_ids.empty());
      // (the same block as this program packs it is exactly its packing:
      // the place is the whole difference)
      CHECK(isExactPssz(psio::shared_pssz<SignedBlock>{full}));
   }

   // The block that is ahead is held; the same bytes again are held again
   // and kept once
   node.recv(first, BlockMessage{block});
   CHECK(node.held() == Held{1, bytes});
   CHECK(node._held_ids.size() == 1);
   CHECK(node._held_ids.at(id).entries == 1);
   node.recv(first, BlockMessage{far(0)});
   CHECK(node.held() == Held{2, 2 * bytes});
   CHECK(node._held_ids.at(id).entries == 2);
   CHECK(node._held_ids.at(id).first.use_count() == 2);

   // A block that is not ahead waits behind what its connection holds, and
   // passes on a connection that holds nothing
   node.recv(first, BlockMessage{old});
   CHECK(node.held().first == 3);
   node.recv(second, BlockMessage{old});
   CHECK(node.held().first == 3);

   // The same block from the other peer: an entry of its connection, the
   // same copy. Other bytes with the same header: a copy of their own.
   node.recv(second, BlockMessage{far(0)});
   CHECK(node.held().first == 4);
   CHECK(node._held_ids.at(id).entries == 3);
   CHECK(node._held_ids.at(id).first.use_count() == 3);
   node.recv(second, BlockMessage{far(100)});
   CHECK(node.held().first == 5);
   CHECK(node._held_ids.at(id).entries == 4);
   CHECK(node._held_ids.at(id).first.use_count() == 3);
   CHECK(node._held_ids.size() == 2);

   // maxHeldEntries of one connection, and not one more. (The routing
   // layer closes a connection whose message is refused; here the refusal
   // is seen as it is thrown.)
   for (std::size_t n = node.consensus()._peers[0]->held.size(); n < maxHeldEntries; ++n)
      node.recv(first, BlockMessage{block});
   REQUIRE(node.consensus()._peers[0]->held.size() == maxHeldEntries);
   const auto full = node.held();
   CHECK_THROWS_WITH(node.recv(first, BlockMessage{block}), std::string(tooMuchHeld));
   CHECK_THROWS_WITH(node.recv(first, BlockMessage{old}), std::string(tooMuchHeld));
   CHECK(node.held() == full);
   CHECK(node.heldRefusedTotal == 2);

   // maxHeldBytes of the other: a block that is larger alone, and two that
   // are larger together
   CHECK_THROWS_WITH(node.recv(second, BlockMessage{far(maxHeldBytes)}), std::string(tooMuchHeld));
   node.recv(second, BlockMessage{far(maxHeldBytes / 2)});
   CHECK_THROWS_WITH(node.recv(second, BlockMessage{far(maxHeldBytes / 2)}),
                     std::string(tooMuchHeld));
   CHECK(node.consensus()._peers[1]->held.size() == 3);
   CHECK(node.consensus()._peers[1]->heldBytes <= maxHeldBytes);

   // What a connection holds goes with it
   nodes.partition(NetworkPartition{});
   CHECK(node.held() == Held{});
   CHECK(node._held_ids.empty());
}

namespace
{
   // Everything the sender of a snapshot sends of a state
   struct Part
   {
      DbId                      db;
      std::vector<char>         low;
      std::vector<char>         high;
      std::vector<SnapshotItem> rows;
   };
   std::vector<Part> partsOf(SystemContext* context, ConstRevisionPtr state)
   {
      SnapshotSender    sender(context, std::move(state));
      std::vector<Part> result;
      while (true)
      {
         Part part;
         if (!sender.next(part.db, part.low, part.high, part.rows))
            return result;
         result.push_back(std::move(part));
      }
   }

   // What the one peer of a node is told when it offers the node's own
   // state as a snapshot, whole, under a block the node does not have and
   // with no signature. The head of that state is dated `seconds` after
   // the node's clock (0: as the node made it).
   std::string snapshotRefusal(std::int64_t                                   seconds,
                               const std::function<void(std::vector<char>&)>& spoil = {})
   {
      SingleNode<bft_node> node({"a"});
      auto&                a       = node.nodes[0];
      auto&                chain   = a.chain();
      auto*                context = node.nodes.nodes[0]->system.get();
      // (the clock of the tests runs on from one node to the next: the
      // block that is opened again is that of a whole second)
      if (const auto now = mock_clock::now(); now != std::chrono::floor<std::chrono::seconds>(now))
         runFor(node.ctx, std::chrono::ceil<std::chrono::seconds>(now) - now);
      runFor(node.ctx, 5s);
      REQUIRE(chain.commit_index() >= 4);
      if (seconds)
      {
         auto x = openAhead(node.nodes, seconds);
         runFor(node.ctx, 1500ms);
         sent(x);
         REQUIRE(secondsOf(x.time) == clockSeconds() + seconds);
      }
      const auto head   = chain.get_head_state();
      const auto commit = chain.commit_index();
      auto       parts  = partsOf(context, head->revision);
      REQUIRE(!parts.empty());
      if (spoil)
      {
         const auto  key   = psio::encode(psio::key{}, statusKey());
         std::size_t found = 0;
         for (auto& part : parts)
            if (part.db == StatusRow::db)
               for (auto& row : part.rows)
                  if (std::ranges::equal(row.key, key))
                  {
                     REQUIRE(psio::validate_pssz<StatusRow>(std::span<const char>{row.value}).ok());
                     spoil(row.value);
                     ++found;
                  }
         REQUIRE(found == 1);
      }

      BlockHeader header;
      header.previous       = Checksum256{};
      header.blockNum       = chain.commit_index() + 1000;
      header.producer       = AccountNumber{"nobody"};
      header.consensusState = chain.light_validate().stateHash;
      // (every header has the root of the deployment tree: which root is not
      // looked at where a header comes without its block)
      header.deploymentRoot = Checksum256{};
      const auto id         = BlockInfo{header}.blockId;
      node.send(BlockHeaderMessage{psio::shared_pssz<SignedBlock>{SignedBlock{Block{header}}}});
      for (const auto& part : parts)
         node.send(SnapshotPartMessage{id, part.db, part.low, part.high, part.rows});
      REQUIRE(a.consensus()._peers.size() == 1);
      REQUIRE(
          std::holds_alternative<ConnectionStateReceiveSnapshot>(a.consensus()._peers[0]->state));

      std::string result = "taken";
      try
      {
         // (the routing of the tests does not catch what a handler throws)
         node.send(SnapshotVerifyMessage{id, {}, {}});
      }
      catch (std::exception& e)
      {
         result = e.what();
      }
      // Refused either way: the node is where it was
      CHECK(chain.get_head_state()->blockId() == head->blockId());
      CHECK(chain.commit_index() == commit);
      return result;
   }
}  // namespace

// A snapshot does not pass the door of the blocks, and it moves the head
// and the irreversible block at once. One whose block is dated ahead of
// the node's clock is refused at the message that ends it, before its
// signatures are looked at; one that is not ahead goes on to its
// signatures (it has none here, which shows that it got there: no case
// of this harness lands a snapshot, see test_snapshot_events.cpp). The
// date is read from the snapshot's own status row, which nothing has
// verified yet: a row that is not a status row is refused as one, not
// read as one.
TEST_CASE("a_snapshot_whose_block_is_dated_ahead_is_refused", "[ahead]")
{
   TEST_START(logger);
   const std::string unsignedSnapshot = "Not enough signatures on snapshot";
   CHECK(snapshotRefusal(0) == unsignedSnapshot);
   CHECK(snapshotRefusal(bound) == unsignedSnapshot);
   CHECK(snapshotRefusal(bound + 1) == std::string(blockAheadRefused));
   CHECK(snapshotRefusal(0xffff'fff0ll - clockSeconds()) == std::string(blockAheadRefused));

   const std::string notARow = "The status row of the snapshot is not a status row";
   CHECK(snapshotRefusal(0, [](std::vector<char>& row) { row = {'x', 'y', 'z'}; }) == notARow);
   CHECK(snapshotRefusal(0, [](std::vector<char>& row) { row.clear(); }) == notARow);
   CHECK(snapshotRefusal(0, [](std::vector<char>& row) { row.resize(row.size() / 2); }) == notARow);
   // (an offset in it that points far past its end)
   CHECK(snapshotRefusal(0,
                         [](std::vector<char>& row)
                         {
                            for (std::size_t at = 0; at + 4 <= row.size() && at < 16; at += 4)
                               row[at + 3] = static_cast<char>(0x7f);
                         }) != "taken");
}

// A SNAPSHOT CANNOT INVENT A DEPLOYMENT ROOT OR COME WITHOUT ONE, AND IT
// IS REFUSED FOR THAT FIRST (doc/consensus/deployment-directory.md, 7.3).
// The state that came names a head; the head's header has the root of the
// deployment tree, is the header of the head's id, and the state's root
// row names that root. A snapshot that fails this is refused for its
// head, in the plain words of the check and as what a peer sent, before a
// signature is looked at (it has none here: "Not enough signatures on
// snapshot" is what a snapshot that passes the head check is refused
// with). The twins of
// a_snapshot_cannot_invent_a_deployment_root_or_come_without_one and
// a_snapshot_whose_state_fails_the_head_check_is_refused_for_that_first
// in rust/node/psinode/tests/light_records.rs.
TEST_CASE("a snapshot cannot invent a deployment root or come without one",
          "[ahead][deployment-tree]")
{
   TEST_START(logger);
   // The status row with another header for its head, under the id that
   // header has (`ofHeader`), or under the id the head had
   auto withHead = [](const std::function<void(BlockHeader&)>& change, bool ofHeader)
   {
      return [change, ofHeader](std::vector<char>& row)
      {
         auto status = psio::from_pssz<StatusRow>(row);
         REQUIRE(status.head.has_value());
         REQUIRE(status.head->header.deploymentRoot.has_value());
         change(status.head->header);
         if (ofHeader)
            status.head->blockId = BlockInfo{status.head->header}.blockId;
         const auto packed = psio::to_pssz(status);
         row.assign(packed.begin(), packed.end());
      };
   };
   // (the control: the row written back as it is passes the head check)
   CHECK(snapshotRefusal(0, withHead([](BlockHeader&) {}, true)) ==
         "Not enough signatures on snapshot");
   // The head names a root the state's tree does not have
   CHECK(snapshotRefusal(
             0, withHead([](BlockHeader& header) { header.deploymentRoot->fill(8); }, true)) ==
         "deployment directory disagrees with head commitment");
   // The head's header has no root
   CHECK(snapshotRefusal(0, withHead([](BlockHeader& header) { header.deploymentRoot.reset(); },
                                     true)) == "the header has no deploymentRoot");
   CHECK(snapshotRefusal(0, withHead([](BlockHeader& header) { header.deploymentRoot.reset(); },
                                     false)) == "the header has no deploymentRoot");
   // The head's header is not the header of the head's id
   CHECK(snapshotRefusal(0, withHead([](BlockHeader& header) { header.deploymentRoot->fill(8); },
                                     false)) == "deployment header differs from head id");
}

// What has come due is taken in the order it arrived, across connections.
// e produces nothing and has two peers, f and g, which produce nothing
// either; the three hear nothing of the producers after the block that
// the one dated ahead builds on. The block dated ahead and the block
// built on it are given to e by hand: the parent on one connection, then
// the child on the other (the connection e looks at first). The clock
// passes the time of both before e's timer runs. In the order they
// arrived both are blocks e has; the child first would be dropped as a
// block without its parent, and nobody would send it again.
TEST_CASE("held blocks of two connections are taken in the order they arrived", "[ahead]")
{
   TEST_START(logger);
   boost::asio::io_context ctx;
   NodeSet<bft_node>       nodes(ctx);
   for (std::string_view name : {"a", "b", "c", "d", "e", "f", "g"})
      nodes.add(AccountNumber{name});
   nodes.connect_all();
   boot<BftConsensus>(nodes[0], makeAccounts({"a", "b", "c", "d"}));
   runFor(ctx, 20s);
   for (std::size_t i = 0; i < 4; ++i)
      for (std::size_t j = 4; j < 7; ++j)
         NodeSet<bft_node>::adjust_connection(nodes[i], nodes[j], false, {});
   auto& e = *nodes.nodes[4];
   REQUIRE(e.node.consensus()._peers.size() == 2);

   auto x = openAhead(nodes, bound + 5);
   REQUIRE(e.chain().get_head_state()->blockId() == x.leader->chain().get_head_state()->blockId());
   runFor(ctx, 1500ms);
   sent(x);
   {
      const auto head = x.leader->chain().get_head_state()->info.header;
      REQUIRE(x.leader->chain().getBlockContext() == nullptr);
      ++x.leader->node._leader_cancel;
      x.leader->node._block_timer.cancel();
      x.leader->chain().start_block(blockTimeFromSeconds(secondsOf(x.time) + 1), head.producer,
                                    head.term, head.commitNum);
      x.leader->node.produce_block();
   }
   const auto second = x.leader->chain().get_head_state()->blockId();
   ctx.restart();
   ctx.poll();
   using Kinds = std::pair<std::size_t, std::size_t>;
   REQUIRE(e.node.held() == Kinds{});
   REQUIRE(!has(e, x.id));

   auto parent = x.leader->chain().get_block_by_num(x.num);
   auto child  = x.leader->chain().get_block_by_num(x.num + 1);
   REQUIRE(!!parent);
   REQUIRE(!!child);
   e.node.recv(e.node.consensus()._peers[1]->id, BlockMessage{*parent});
   e.node.recv(e.node.consensus()._peers[0]->id, BlockMessage{*child});
   REQUIRE(heldKinds(e.node) == Kinds{2, 0});
   REQUIRE(e.node.consensus()._peers[0]->held.size() == 1);
   REQUIRE(e.node.consensus()._peers[1]->held.size() == 1);

   mock_clock::stall(7s);
   runFor(ctx, 1ms);
   CHECK(has(e, x.id));
   CHECK(has(e, second));
   CHECK(e.chain().get_head_state()->blockId() == second);
   CHECK(e.node.held() == Kinds{});
   CHECK(e.node.network().dropped.empty());
}

// A block can come with the row of its parts (from a peer that sends
// blocks in parts): it is held with the row it came with, the row counts
// against what the connection may hold, and the same block with another
// row, or with none, is a copy of its own.
TEST_CASE("a held block is kept with the row it came with", "[ahead]")
{
   TEST_START(logger);
   boost::asio::io_context ctx;
   NodeSet<cft_node>       nodes(ctx);
   setup<CftConsensus>(nodes, {"a", "b", "c"});
   runFor(ctx, 20s);
   auto&      node  = nodes.nodes[0]->node;
   const auto first = node.consensus()._peers.at(0)->id;

   auto stored = node.chain().get_block_by_num(2);
   REQUIRE(!!stored);
   SignedBlock far         = (*stored)->unpack();
   far.block.header.time   = blockTimeFromSeconds(0xffff'fffell);
   const auto        block = psio::shared_pssz<SignedBlock>{far};
   const std::size_t bytes = psio::bytes(block).size();
   const Checksum256 id    = packedHeaderBlockId(packedSignedBlockHeaderBytes(psio::bytes(block)));
   using Held              = std::pair<std::size_t, std::size_t>;
   const auto row          = std::make_shared<const std::vector<char>>(100, 'r');

   node.recv_block(first, block, nullptr);
   CHECK(node.held() == Held{1, bytes});
   CHECK(node._held_ids.at(id).first.use_count() == 1);
   // With a row: 100 bytes more, and not the copy without one
   node.recv_block(first, block, row);
   CHECK(node.held() == Held{2, 2 * bytes + 100});
   CHECK(node._held_ids.at(id).entries == 2);
   CHECK(node._held_ids.at(id).first.use_count() == 1);
   // Without one again: the first copy
   node.recv_block(first, block, nullptr);
   CHECK(node.held() == Held{3, 3 * bytes + 100});
   CHECK(node._held_ids.at(id).first.use_count() == 2);
}

// A node that is shut down does not take what it holds: the timer of
// the hold is ended with the node's other timers (one that stayed would
// also keep psinode's loop from running out of work until the block's
// time). The node beside it, which held the same block, takes it when
// its time comes. (The two are parted first, so that the block cannot
// come to the stopped node another way: a node that is shut down still
// takes what arrives.)
TEST_CASE("a node that is shut down does not take what it holds", "[ahead]")
{
   TEST_START(logger);
   boost::asio::io_context ctx;
   NodeSet<cft_node>       nodes(ctx);
   setup<CftConsensus>(nodes, {"a", "b", "c"});
   runFor(ctx, 20s);

   auto x = openAhead(nodes, bound + 1);
   runFor(ctx, 1500ms);
   sent(x);
   isHeld(nodes, x);
   TestNode<cft_node>* stopped = nullptr;
   TestNode<cft_node>* running = nullptr;
   for (auto& n : nodes.nodes)
      if (n.get() != x.leader)
         (stopped ? running : stopped) = n.get();
   REQUIRE(stopped);
   REQUIRE(running);
   NodeSet<cft_node>::adjust_connection(stopped->node, running->node, false, {});
   REQUIRE(stopped->node._held_ids.contains(x.id));
   stopped->node.async_shutdown();
   runFor(ctx, 5s);
   CHECK(!has(*stopped, x.id));
   CHECK(stopped->node._held_ids.contains(x.id));
   CHECK(has(*running, x.id));
   CHECK(!running->node._held_ids.contains(x.id));
}

// What has waited is received once. e, f and g produce nothing and hear
// nothing of the producers, so nothing else comes on e's connections. e
// holds, from f: a block, three messages that name it, and the same block
// once more. The block is one the fork database has no use for (the chain
// is irreversible past its height), so e does not have it when the first
// copy has been taken, and its second copy still waits: the messages are
// received all the same, and do not wait again behind the second copy.
TEST_CASE("what has waited behind a block is received once", "[ahead]")
{
   TEST_START(logger);
   boost::asio::io_context ctx;
   NodeSet<bft_node>       nodes(ctx);
   for (std::string_view name : {"a", "b", "c", "d", "e", "f", "g"})
      nodes.add(AccountNumber{name});
   nodes.connect_all();
   boot<BftConsensus>(nodes[0], makeAccounts({"a", "b", "c", "d"}));
   runFor(ctx, 20s);
   for (std::size_t i = 0; i < 4; ++i)
      for (std::size_t j = 4; j < 7; ++j)
         NodeSet<bft_node>::adjust_connection(nodes[i], nodes[j], false, {});
   auto& e = nodes.nodes[4]->node;
   REQUIRE(e.consensus()._peers.size() == 2);
   REQUIRE(e.chain().commit_index() > 2);
   const auto        from   = e.consensus()._peers[0]->id;
   const std::size_t sender = e.network()._peers.at(from).ptr == &nodes[5].network() ? 5 : 6;

   auto stored = e.chain().get_block_by_num(2);
   REQUIRE(!!stored);
   SignedBlock dated       = (*stored)->unpack();
   dated.block.header.time = blockTimeFromSeconds(clockSeconds() + bound + 5);
   const auto        block = psio::shared_pssz<SignedBlock>{dated};
   const Checksum256 id    = packedHeaderBlockId(packedSignedBlockHeaderBytes(psio::bytes(block)));
   using Kinds             = std::pair<std::size_t, std::size_t>;
   const auto before       = e.heldTotal;
   e.recv(from, BlockMessage{block});
   for (int i = 0; i < 3; ++i)
   {
      nodes[sender].sendto(e.producer_name(), StateChecksumMessage{id, {}, {}});
      ctx.restart();
      ctx.poll();
   }
   e.recv(from, BlockMessage{block});
   REQUIRE(heldKinds(e) == Kinds{2, 3});
   REQUIRE(e.heldTotal == before + 5);

   runFor(ctx, 6s);
   // (the first message was refused: the node does not have the block)
   REQUIRE(e.network().dropped.size() == 1);
   CHECK(e.network().dropped[0].first == from);
   CHECK(e.held() == Kinds{});
   CHECK(!e.chain().get_state(id));
   CHECK(e.heldTotal == before + 5);
}

// ---- With psinode's routing ----
//
// The cases above have the tests' mock routing: a message goes straight
// to the consensus and no signature is looked at. In the node a signed
// message that names a block is verified in that block's state before the
// consensus sees it (routing_base), and a relay verifies what it carries
// on (shortest_path_routing): without the block neither can be done, and
// before the rule a message was simply dropped there. So the wait of the
// messages is in the routing layers, and these cases have them.

namespace
{
   using routed_node = node<peer_manager, shortest_path_routing, any_consensus, ForkDb>;

   struct Routed
   {
      explicit Routed(const std::vector<std::string_view>& names)
      {
         for (auto name : names)
            nodes.push_back(std::make_unique<TestNode<routed_node>>(ctx, AccountNumber{name}));
      }
      ~Routed()
      {
         for (auto& n : nodes)
            n->node.disconnect_all(false);
         ctx.restart();
         ctx.poll();
      }
      std::string name(std::size_t index) { return nodes.at(index)->node.producer_name().str(); }
      void        connect(std::size_t i, std::size_t j)
      {
         auto [p1, p2] = make_connection_pair(ctx);
         p1->logger.add_attribute("Host", boost::log::attributes::constant(name(i)));
         p2->logger.add_attribute("Host", boost::log::attributes::constant(name(j)));
         p1->logger.add_attribute("RemoteEndpoint", boost::log::attributes::constant(name(j)));
         p2->logger.add_attribute("RemoteEndpoint", boost::log::attributes::constant(name(i)));
         nodes[i]->node.peers().add_connection(std::move(p1));
         nodes[j]->node.peers().add_connection(std::move(p2));
      }
      // Node `index` loses every connection it has
      void cutOff(std::size_t index)
      {
         std::vector<peer_id> ids;
         for (const auto& [id, connection] : nodes[index]->node.peers().connections())
            ids.push_back(id);
         for (auto id : ids)
            nodes[index]->node.peers().disconnect(id);
      }
      std::size_t indexOf(const TestNode<routed_node>* n)
      {
         for (std::size_t i = 0; i < nodes.size(); ++i)
            if (nodes[i].get() == n)
               return i;
         FAIL("not a node of the test");
         return 0;
      }
      TestNode<routed_node>* leader()
      {
         for (auto& n : nodes)
            if (n->chain().getBlockContext())
               return n.get();
         return nullptr;
      }
      boost::asio::io_context                             ctx;
      std::vector<std::unique_ptr<TestNode<routed_node>>> nodes;
   };
}  // namespace

// BFT, four producers that are all connected to each other; one that is
// not the leader loses its connections, so that a block needs the votes
// of the three that are left, its maker among them. The maker's prepare
// comes to the two others right behind the block, while
// they hold the block: it waits, is verified when the block has been
// taken (no signed message is dropped for lack of its block), and the
// block is irreversible at the three while it is still the head. (Which
// routing layer held the prepare is not asked here: the case of the
// relay has the envelope, the case of the state checksum sent directly
// has routing_base.)
TEST_CASE("the votes for a held block wait behind it, with psinode's routing (BFT)", "[ahead]")
{
   TEST_START(logger);
   Routed net({"a", "b", "c", "d"});
   for (std::size_t i = 0; i < 4; ++i)
      for (std::size_t j = i + 1; j < 4; ++j)
         net.connect(i, j);
   boot<BftConsensus>(net.nodes[0]->node, std::vector<std::string_view>{"a", "b", "c", "d"});
   runFor(net.ctx, 20s);
   auto* leader = net.leader();
   REQUIRE(leader);
   const std::size_t away = (net.indexOf(leader) + 1) % 4;
   net.cutOff(away);
   runFor(net.ctx, 20s);
   INFO(seen(net, "before, one producer away"));
   REQUIRE(net.leader() == leader);

   std::uint64_t droppedBefore = 0;
   for (auto& n : net.nodes)
      droppedBefore += n->node.network().signedDropped;

   auto x = openAhead(net, bound + 5);
   REQUIRE(x.leader == leader);
   runFor(net.ctx, 1500ms);
   sent(x);
   INFO(seen(net, "0.5 s after it went out"));
   for (std::size_t i = 0; i < 4; ++i)
   {
      auto& n = *net.nodes[i];
      if (&n == leader || i == away)
         continue;
      CHECK(!has(n, x.id));
      const auto kinds = heldKinds(n.node);
      CHECK(kinds.first == 1);
      CHECK(kinds.second >= 1);
   }
   CHECK(irreversibleAt(net, x.num) == 0);

   runFor(net.ctx, 5s);
   INFO(seen(net, "5.5 s after"));
   std::uint64_t droppedAfter = 0;
   for (std::size_t i = 0; i < 4; ++i)
   {
      auto& n = *net.nodes[i];
      droppedAfter += n.node.network().signedDropped;
      if (i == away)
         continue;
      CHECK(n.chain().get_head_state()->blockId() == x.id);
      CHECK(n.chain().commit_index() >= x.num);
      CHECK(n.node.held() == std::pair<std::size_t, std::size_t>{});
      CHECK(n.node._held_ids.empty());
   }
   // No signed message was dropped for lack of its block
   CHECK(droppedAfter == droppedBefore);
   CHECK(openBlocks(net) == 0);
}

// A line a - r - b: two BFT producers and a relay between them that
// produces nothing. The block of one producer comes to the relay, and
// behind it the maker's prepare for the other producer, in an envelope.
// The relay holds the block, so it cannot verify what the envelope
// carries, and a relay does not carry on what it cannot verify: the
// envelope waits at the relay behind the block. After the relay has
// taken the block the envelope has gone on (the relay's count of
// envelopes carried on), and the block is irreversible at both producers
// while it is still the head.
TEST_CASE("a relay that holds a block holds the votes it carries for it", "[ahead]")
{
   TEST_START(logger);
   Routed net({"a", "r", "b"});
   net.connect(0, 1);
   net.connect(1, 2);
   boot<BftConsensus>(net.nodes[0]->node, std::vector<std::string_view>{"a", "b"});
   runFor(net.ctx, 20s);
   INFO(seen(net, "before"));
   auto* leader = net.leader();
   REQUIRE(leader);
   auto& relay = *net.nodes[1];
   REQUIRE(leader != &relay);
   auto& other = *net.nodes[net.indexOf(leader) == 0 ? 2 : 0];
   REQUIRE(std::min(leader->chain().commit_index(), other.chain().commit_index()) > 5);
   const auto carriedBefore = relay.node.network().envelopesForwarded;
   const auto droppedBefore = relay.node.network().signedDropped;

   auto x = openAhead(net, bound + 5);
   REQUIRE(x.leader == leader);
   runFor(net.ctx, 1500ms);
   sent(x);
   INFO(seen(net, "0.5 s after it went out"));
   // The relay holds the block and the envelope; the other producer has
   // seen nothing of either
   CHECK(!has(relay, x.id));
   CHECK(!has(other, x.id));
   CHECK(heldKinds(relay.node).first == 1);
   CHECK(heldKinds(relay.node).second >= 1);
   CHECK(other.node.held() == std::pair<std::size_t, std::size_t>{});
   CHECK(relay.node.network().envelopesForwarded == carriedBefore);
   CHECK(irreversibleAt(net, x.num) == 0);

   runFor(net.ctx, 5s);
   INFO(seen(net, "5.5 s after"));
   CHECK(leader->chain().commit_index() >= x.num);
   CHECK(other.chain().commit_index() >= x.num);
   for (auto& n : net.nodes)
   {
      CHECK(n->chain().get_head_state()->blockId() == x.id);
      CHECK(n->node.held() == std::pair<std::size_t, std::size_t>{});
   }
   CHECK(relay.node.network().envelopesForwarded > carriedBefore);
   CHECK(relay.node.network().signedDropped == droppedBefore);
   CHECK(openBlocks(net) == 0);
}

// A state checksum goes to a peer as it is, not in an envelope, behind
// the block it names: it is read by routing_base, and waits there. a
// produces, r follows it and holds a's block. When the block's time has
// come r takes the block and then receives the message, which no
// producer signed: it is refused, and the refusal closes the connection
// as it would have on arrival.
TEST_CASE("a state checksum sent directly waits behind its block, with psinode's routing",
          "[ahead]")
{
   TEST_START(logger);
   Routed net({"a", "r"});
   net.connect(0, 1);
   boot<CftConsensus>(net.nodes[0]->node, std::vector<std::string_view>{"a"});
   runFor(net.ctx, 20s);
   auto& a = *net.nodes[0];
   auto& r = *net.nodes[1];
   REQUIRE(r.chain().get_head_state()->info.header.blockNum > 5);

   auto x = openAhead(net, bound + 5);
   REQUIRE(x.leader == &a);
   runFor(net.ctx, 1500ms);
   sent(x);
   using Kinds = std::pair<std::size_t, std::size_t>;
   REQUIRE(heldKinds(r.node) == Kinds{1, 0});
   REQUIRE(r.node.peers().connections().size() == 1);

   a.node.network().multicast(x.id, StateChecksumMessage{x.id, {}, {}});
   net.ctx.restart();
   net.ctx.poll();
   CHECK(heldKinds(r.node) == Kinds{1, 1});
   CHECK(!has(r, x.id));
   CHECK(r.node.peers().connections().size() == 1);

   runFor(net.ctx, 5s);
   CHECK(has(r, x.id));
   CHECK(r.chain().get_head_state()->blockId() == x.id);
   CHECK(r.node.held() == Kinds{});
   CHECK(r.node._held_ids.empty());
   CHECK(r.node.peers().connections().size() == 0);
}

// What has waited is received once, also an envelope, which is received
// again by the layer that looks into envelopes. r holds, from a: a block,
// an envelope that carries a message naming it, and the same block once
// more. The block is one the fork database has no use for, so r does not
// have it when the first copy has been taken and the second still waits:
// the envelope is received all the same (and what it carries is refused,
// which closes the connection), and does not wait again behind the second
// copy. (a is shut down first, so that no block of the chain comes on the
// connection meanwhile.)
TEST_CASE("an envelope that has waited is received once, with psinode's routing", "[ahead]")
{
   TEST_START(logger);
   Routed net({"a", "r"});
   net.connect(0, 1);
   boot<CftConsensus>(net.nodes[0]->node, std::vector<std::string_view>{"a"});
   runFor(net.ctx, 20s);
   auto& a = *net.nodes[0];
   auto& r = *net.nodes[1];
   a.node.async_shutdown();
   runFor(net.ctx, 3s);
   REQUIRE(r.chain().commit_index() > 2);
   REQUIRE(r.node.peers().connections().size() == 1);
   REQUIRE(a.node.peers().connections().size() == 1);
   const peer_id fromA = r.node.peers().connections().begin()->first;
   const peer_id toR   = a.node.peers().connections().begin()->first;

   auto stored = r.chain().get_block_by_num(2);
   REQUIRE(!!stored);
   SignedBlock dated       = (*stored)->unpack();
   dated.block.header.time = blockTimeFromSeconds(clockSeconds() + bound + 5);
   const auto        block = psio::shared_pssz<SignedBlock>{dated};
   const Checksum256 id    = packedHeaderBlockId(packedSignedBlockHeaderBytes(psio::bytes(block)));
   using Kinds             = std::pair<std::size_t, std::size_t>;
   const auto before       = r.node.heldTotal;

   r.node.consensus().recv(fromA, BlockMessage{block});
   REQUIRE(heldKinds(r.node) == Kinds{1, 0});
   a.node.network().async_send(
       toR, RoutingEnvelope{r.node.producer_name(),
                            a.node.network().serialize_message(StateChecksumMessage{id, {}, {}})});
   net.ctx.restart();
   net.ctx.poll();
   REQUIRE(heldKinds(r.node) == Kinds{1, 1});
   r.node.consensus().recv(fromA, BlockMessage{block});
   REQUIRE(heldKinds(r.node) == Kinds{2, 1});
   REQUIRE(r.node.heldTotal == before + 3);

   runFor(net.ctx, 6s);
   CHECK(r.node.held() == Kinds{});
   CHECK(r.node._held_ids.empty());
   CHECK(!r.chain().get_state(id));
   CHECK(r.node.peers().connections().size() == 0);
   CHECK(r.node.heldTotal == before + 3);
}

// A state checksum names a block and needs its state: one that names a
// block its connection holds waits behind it there, and counts against
// what that connection may hold. One that names a block the node neither
// has nor holds, or a block that only another connection holds, goes its
// ordinary way (and is refused there, as before the rule). When the
// block's time has come the block is taken and then what waited behind
// it; a message that is refused then drops its peer, as it would have
// on arrival, and what else that connection holds goes with it.
TEST_CASE("a state checksum for a held block waits behind it", "[ahead]")
{
   TEST_START(logger);
   boost::asio::io_context ctx;
   NodeSet<cft_node>       nodes(ctx);
   setup<CftConsensus>(nodes, {"a", "b", "c"});
   runFor(ctx, 20s);

   auto& node = nodes.nodes[0]->node;
   REQUIRE(node.consensus()._peers.size() == 2);
   const auto first = node.consensus()._peers[0]->id;

   // A block of the chain with another date: the door is before the
   // signature. When it is taken the fork database has no use for it
   // (the chain is irreversible past its height), and the node does not
   // have it.
   auto stored = node.chain().get_block_by_num(2);
   REQUIRE(!!stored);
   SignedBlock dated       = (*stored)->unpack();
   dated.block.header.time = blockTimeFromSeconds(clockSeconds() + bound + 5);
   const auto        block = psio::shared_pssz<SignedBlock>{dated};
   const Checksum256 id    = packedHeaderBlockId(packedSignedBlockHeaderBytes(psio::bytes(block)));
   node.recv(first, BlockMessage{block});
   using Kinds = std::pair<std::size_t, std::size_t>;
   REQUIRE(heldKinds(node) == Kinds{1, 0});

   // Through the routing, from the producer whose connection holds the
   // block (holder) and from the other
   const std::size_t holder  = node.network()._peers.at(first).ptr == &nodes[1].network() ? 1 : 2;
   const std::size_t other   = 3 - holder;
   auto              deliver = [&](std::size_t from, const Checksum256& named)
   {
      nodes[from].sendto(node.producer_name(), StateChecksumMessage{named, {}, {}});
      ctx.restart();
      ctx.poll();
   };
   deliver(holder, id);
   CHECK(heldKinds(node) == Kinds{1, 1});
   CHECK(node.held().second ==
         psio::bytes(block).size() + psio::pssz_size(StateChecksumMessage{id, {}, {}}));
   // A block the node neither has nor holds: not held. (The routing of
   // the tests does not catch what a handler throws.)
   Checksum256 unknown = id;
   unknown[31] ^= 1;
   std::string unknownRefusal;
   try
   {
      deliver(holder, unknown);
   }
   catch (std::exception& e)
   {
      unknownRefusal = e.what();
   }
   CHECK(!unknownRefusal.empty());
   CHECK(heldKinds(node) == Kinds{1, 1});
   // A block the node has: not held
   CHECK_THROWS(deliver(holder, node.chain().get_block_id(2)));
   CHECK(heldKinds(node) == Kinds{1, 1});
   // The held block, named on the connection that does not hold it: not
   // held, and refused as a block the node does not have
   CHECK_THROWS_WITH(deliver(other, id), unknownRefusal);
   CHECK(heldKinds(node) == Kinds{1, 1});

   // The messages count against what their connection may hold
   bool refused = false;
   for (std::size_t i = 0; i < maxHeldEntries + 2 && !refused; ++i)
   {
      try
      {
         deliver(holder, id);
      }
      catch (std::exception& e)
      {
         CHECK(std::string(e.what()) == std::string(tooMuchHeld));
         refused = true;
      }
   }
   CHECK(refused);
   CHECK(heldKinds(node) == Kinds{1, maxHeldEntries - 1});
   CHECK(node.consensus()._peers[0]->held.size() == maxHeldEntries);

   // What a connection holds goes with it, the messages too. (And a
   // connection that is full would refuse the next block of its peer.)
   NodeSet<cft_node>::adjust_connection(nodes[0], nodes[holder], false, {});
   CHECK(node.held() == Kinds{});
   CHECK(node._held_ids.empty());

   // The same block and three messages on the connection that is left
   REQUIRE(node.consensus()._peers.size() == 1);
   const auto second = node.consensus()._peers[0]->id;
   node.recv(second, BlockMessage{block});
   for (int i = 0; i < 3; ++i)
      deliver(other, id);
   REQUIRE(heldKinds(node) == Kinds{1, 3});

   // Until the block's time everything waits
   REQUIRE(node.network().dropped.empty());
   runFor(ctx, 4s);
   CHECK(heldKinds(node).second == 3);
   CHECK(node._held_ids.contains(id));
   // The block's time comes: it is taken, and the first message behind
   // it is received and refused, which drops the peer; the rest of what
   // waited on that connection goes with it.
   runFor(ctx, 2s);
   CHECK(node.held() == Kinds{});
   CHECK(node._held_ids.empty());
   CHECK(!node.chain().get_state(id));
   REQUIRE(node.network().dropped.size() == 1);
   CHECK(node.network().dropped[0].first == second);
   CHECK(node.network().dropped[0].second == unknownRefusal);
}

// The headers on the way to a snapshot do not pass the door of the blocks
// either: one that is dated ahead is refused, and nothing of it is held.
// The head and the irreversible block are where they were, whatever the
// date.
TEST_CASE("a_fast_forward_header_dated_ahead_is_refused", "[ahead]")
{
   TEST_START(logger);
   auto offer = [](std::int64_t seconds) -> std::string
   {
      SingleNode<bft_node> node({"a"});
      auto&                a     = node.nodes[0];
      auto&                chain = a.chain();
      runFor(node.ctx, 5s);
      REQUIRE(chain.commit_index() >= 4);
      const auto  head   = chain.get_head_state()->blockId();
      const auto  commit = chain.commit_index();
      BlockHeader header;
      header.previous       = Checksum256{};
      header.blockNum       = chain.commit_index() + 1000;
      header.time           = blockTimeFromSeconds(clockSeconds() + seconds);
      header.producer       = AccountNumber{"nobody"};
      header.consensusState = chain.light_validate().stateHash;
      // (every header has the root of the deployment tree: which root is not
      // looked at where a header comes without its block)
      header.deploymentRoot = Checksum256{};
      std::string result    = "taken";
      try
      {
         node.send(BlockHeaderMessage{psio::shared_pssz<SignedBlock>{SignedBlock{Block{header}}}});
      }
      catch (std::exception& e)
      {
         result = e.what();
      }
      REQUIRE(a.consensus()._peers.size() == 1);
      CHECK(std::holds_alternative<ConnectionStateReceiveFastForward>(
                a.consensus()._peers[0]->state) == (result == "taken"));
      CHECK(a.held() == std::pair<std::size_t, std::size_t>{});
      CHECK(chain.get_head_state()->blockId() == head);
      CHECK(chain.commit_index() == commit);
      return result;
   };
   CHECK(offer(0) == "taken");
   CHECK(offer(bound) == "taken");
   CHECK(offer(bound + 1) == std::string(blockAheadRefused));
   CHECK(offer(0xffff'fff0ll - clockSeconds()) == std::string(blockAheadRefused));
}

// The door reads a block's time where it lies before the block's bytes
// are held to their exact packing. That is safe because no bytes come to
// it that are not a block's: a frame whose block is not one is refused
// where the frame is read (unpackMessage, which a routing layer calls
// before any handler), and whatever is let through is a block's bytes to
// psio's own validation, with the time read where it lies the same as
// the time of the block unpacked.
TEST_CASE("a frame whose block is not a block's bytes does not reach the door", "[ahead]")
{
   SignedBlock block{};
   block.block.header.blockNum = 7;
   block.block.header.time     = blockTimeFromSeconds(1'234'567);
   block.block.header.producer = AccountNumber{"a"};
   block.signature             = {'s', 'i', 'g'};
   block.auxConsensusData      = std::vector<char>{'a', 'u', 'x'};
   const auto whole            = psio::to_pssz(block);
   auto       frame            = [](std::vector<char> bytes)
   { return psio::to_pssz(psibase::net::detail::CarriedBlockExactShape{std::move(bytes)}); };
   CHECK_NOTHROW(unpackMessage<BlockMessage>(frame(whole)));
   CHECK_THROWS(unpackMessage<BlockMessage>(frame({'a', 'b', 'c'})));
   CHECK_THROWS(unpackMessage<BlockMessage>(frame({})));

   std::size_t taken   = 0;
   std::size_t refused = 0;
   // Refused where the frame is read; or a block's bytes, and then the
   // time read where it lies is the time of the block unpacked
   auto offer = [&](const std::vector<char>& bytes)
   {
      std::optional<BlockMessage> msg;
      try
      {
         msg = unpackMessage<BlockMessage>(frame(bytes));
      }
      catch (std::exception&)
      {
         ++refused;
         return;
      }
      ++taken;
      REQUIRE(psio::validate_pssz<SignedBlock>(std::span<const char>(bytes)).ok());
      CHECK(secondsOf(msg->block->block().header().time().unpack()) ==
            secondsOf(msg->block->unpack().block.header.time));
   };
   // The block without its end. (Without the last bytes of its last list
   // of bytes it is a block still, a shorter one; cut anywhere before
   // that it is none.)
   for (std::size_t cut = 1; cut < whole.size(); ++cut)
   {
      INFO("the block without its last " << cut << " bytes");
      offer(std::vector<char>(whole.begin(), whole.end() - cut));
   }
   CHECK(taken == block.auxConsensusData->size());
   CHECK(refused == whole.size() - 1 - taken);
   // Every byte of the block set to each of a few values: offsets that
   // point past the end, lengths that do not fit, and plain data
   taken   = 0;
   refused = 0;
   for (std::size_t at = 0; at < whole.size(); ++at)
   {
      for (unsigned value : {0x00u, 0x01u, 0x7fu, 0x80u, 0xffu})
      {
         auto bytes = whole;
         if (bytes[at] == static_cast<char>(value))
            continue;
         bytes[at] = static_cast<char>(value);
         INFO("byte " << at << " of " << whole.size() << " set to " << value);
         offer(bytes);
      }
   }
   CHECK(taken > 0);
   CHECK(refused > 0);
}
