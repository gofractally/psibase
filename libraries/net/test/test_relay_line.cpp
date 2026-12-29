// A line a - r - b that the producers a and b come to after they were
// connected to each other: the relay r was there all the time, or was
// away and comes back when the link between a and b is gone; and the
// producers took new claims meanwhile, or did not. In each case a and b
// get routes to each other through r and the chain goes on. (A relay
// that was away during a change of claims does not carry what is signed
// under the new claims until it has the blocks of the change; it gets
// them from a and b themselves.)
//
// The nodes have psinode's routing (shortest_path_routing over
// peer_manager), not the tests' mock.
//
// The twin of a_line_through_a_relay_goes_on in
// rust/node/psinode/tests/consensus_sim/joint.rs. There the relay that
// is away is a node that was stopped and is started again with what it
// had; here it is a node that has no connection meanwhile.

#include <psibase/OpenSSLProver.hpp>
#include <psibase/peer_manager.hpp>
#include <psibase/shortest_path_routing.hpp>
#include <psibase/verifier.hpp>

#include <catch2/catch_all.hpp>

#include "connection_pair.hpp"
#include "test_util.hpp"

#include <algorithm>
#include <cstdint>
#include <memory>
#include <string>
#include <string_view>
#include <thread>
#include <vector>

using namespace psibase;
using namespace psibase::net;
using namespace psibase::test;
using namespace std::literals::chrono_literals;

namespace
{
   using routed_node = node<peer_manager, shortest_path_routing, any_consensus, ForkDb>;

   struct Line
   {
      ~Line()
      {
         for (auto& n : nodes)
            n->node.disconnect_all(false);
         ctx.restart();
         ctx.poll();
      }
      void add(std::string_view name, std::shared_ptr<Prover> prover)
      {
         nodes.push_back(
             std::make_unique<TestNode<routed_node>>(ctx, AccountNumber{name}, std::move(prover)));
      }
      routed_node& operator[](std::size_t index) { return nodes.at(index)->node; }
      std::string  name(std::size_t index) { return (*this)[index].producer_name().str(); }
      void         connect(std::size_t i, std::size_t j)
      {
         auto [p1, p2] = make_connection_pair(ctx);
         p1->logger.add_attribute("Host", boost::log::attributes::constant(name(i)));
         p2->logger.add_attribute("Host", boost::log::attributes::constant(name(j)));
         p1->logger.add_attribute("RemoteEndpoint", boost::log::attributes::constant(name(j)));
         p2->logger.add_attribute("RemoteEndpoint", boost::log::attributes::constant(name(i)));
         (*this)[i].peers().add_connection(std::move(p1));
         (*this)[j].peers().add_connection(std::move(p2));
      }
      void disconnect(std::size_t i, std::size_t j)
      {
         for (const auto& [id, connection] : (*this)[i].peers().connections())
         {
            if (boost::log::attribute attr = connection->logger.get_attributes()["RemoteEndpoint"];
                attr && attr.get_value().extract<std::string>() == name(j))
            {
               (*this)[i].peers().disconnect(id);
               return;
            }
         }
         FAIL("no connection of " << name(i) << " to " << name(j));
      }
      // Node `index` loses every connection it has
      void cutOff(std::size_t index)
      {
         std::vector<peer_id> ids;
         for (const auto& [id, connection] : (*this)[index].peers().connections())
            ids.push_back(id);
         for (auto id : ids)
            (*this)[index].peers().disconnect(id);
      }
      BlockContext* getBlockContext()
      {
         for (auto& n : nodes)
            if (auto result = n->node.chain().getBlockContext())
               return result;
         return nullptr;
      }
      // The block that is irreversible on both producers
      BlockNum irreversible()
      {
         return std::min((*this)[0].chain().commit_index(), (*this)[1].chain().commit_index());
      }
      boost::asio::io_context                             ctx;
      std::vector<std::unique_ptr<TestNode<routed_node>>> nodes;
   };

   struct Row
   {
      bool away;
      bool change;
   };
}  // namespace

TEST_CASE("a line through a relay goes on", "[routing][relay-line]")
{
   TEST_START(logger);
   const Row         row  = GENERATE(values<Row>({
       {false, false},
       {false, true},
       {true, false},
       {true, true},
   }));
   const std::string what = std::string{"the relay was "} + (row.away ? "away" : "there") + ", " +
                            (row.change ? "a change of claims" : "no change");
   INFO(what);

   const std::vector<std::string_view>         names = {"a", "b", "r"};
   const AccountNumber                         a{"a"}, b{"b"};
   Line                                        net;
   std::vector<std::shared_ptr<OpenSSLProver>> held;
   for (auto name : names)
   {
      auto ecc    = std::make_shared<OpenSSLProver>(verifierFor(KeyType::secp256k1));
      auto prover = std::make_shared<CompoundProver>();
      prover->add(ecc);
      held.push_back(ecc);
      net.add(name, prover);
   }
   net.connect(0, 1);
   net.connect(0, 2);
   net.connect(1, 2);
   boot(net[0], CftConsensus{{Producer{a, Claim{}}, Producer{b, Claim{}}}});
   runFor(net.ctx, 15s);
   REQUIRE(net.irreversible() > 5);
   REQUIRE(net[2].chain().commit_index() + 2 >= net.irreversible());

   if (row.away)
      net.cutOff(2);
   if (row.change)
   {
      // The verify service of the keys by a change of its own, and when
      // that has ended the producers to claims under it (a change of
      // consensus changes one thing: doc/consensus/header-v2.md, L5)
      {
         const auto service = verifierFor(KeyType::secp256k1);
         {
            auto* block = net.getBlockContext();
            REQUIRE(block != nullptr);
            setVerify(block, service.str(), "VerifyK1.wasm");
         }
         bool there = false;
         for (int i = 0; i < 60 && !there; ++i)
         {
            runFor(net.ctx, 1s);
            there = true;
            for (std::size_t n = 0; n < 2; ++n)
            {
               const auto* head = net[n].chain().get_head_state();
               there            = there && !head->nextProducers &&
                       std::ranges::any_of(head->producers->consensus.services,
                                           [&](const auto& s) { return s.codeNum == service; });
            }
         }
         REQUIRE(there);
      }
      {
         // (the code as setVerify stored it)
         const auto code  = setVerifyCodeHash("VerifyK1.wasm");
         auto*      block = net.getBlockContext();
         REQUIRE(block != nullptr);
         setProducers(block, CftConsensus{{Producer{a, claimOf(held[0]->key(), code)},
                                           Producer{b, claimOf(held[1]->key(), code)}}});
      }
      bool ended = false;
      for (int i = 0; i < 60 && !ended; ++i)
      {
         runFor(net.ctx, 1s);
         ended = true;
         for (std::size_t n = 0; n < 2; ++n)
         {
            const auto* head  = net[n].chain().get_head_state();
            const auto  claim = head->producers->getClaim(a);
            ended             = ended && !head->nextProducers && claim && !claim->namesNoCode();
         }
      }
      REQUIRE(ended);
   }
   {
      const auto from = net.irreversible();
      runFor(net.ctx, 10s);
      REQUIRE(net.irreversible() > from);
   }

   net.disconnect(0, 1);
   if (row.away)
   {
      // (a and b have no peer at all for a while)
      runFor(net.ctx, 3s);
      net.connect(0, 2);
      net.connect(1, 2);
   }
   const auto behind       = net[2].chain().get_head_state()->blockNum();
   const auto from         = std::max(net[0].chain().commit_index(), net[1].chain().commit_index());
   const auto droppedFirst = net[2].network().signedDropped;
   const auto carriedFirst = net[2].network().envelopesForwarded;
   const auto routes       = [&]
   { return net[0].network().is_reachable(b) && net[1].network().is_reachable(a); };
   int seconds = 0;
   int wentOn  = 0;  // after how many seconds
   int routed  = routes() ? 0 : -1;
   while (seconds < 60 && !(wentOn && routed >= 0))
   {
      runFor(net.ctx, 1s);
      ++seconds;
      if (!wentOn && net.irreversible() >= from + 3)
         wentOn = seconds;
      if (routed < 0 && routes())
         routed = seconds;
      // A producer raises its own sequence number once a second at most,
      // and that second is the machine's, not the test's
      // (minSeqnoUpdateInterval, a steady timer): one that was asked
      // twice in a second of the machine answers the second request when
      // the second is over. It is let pass, once. (On a running node the
      // two are the same second; only a test's clock runs ahead of the
      // machine's.)
      if (seconds == 2 && !(wentOn && routed >= 0))
         std::this_thread::sleep_for(1100ms);
   }
   const bool aToB = net[0].network().is_reachable(b);
   const bool bToA = net[1].network().is_reachable(a);
   WARN(what << ": the relay was at block " << behind << ", the others had block " << from
             << " irreversible; three more were "
             << (wentOn ? "irreversible " + std::to_string(wentOn) + " s later"
                        : std::string{"NOT irreversible 60 s later"})
             << "; a has " << (aToB ? "a" : "NO") << " route to b, b has " << (bToA ? "a" : "NO")
             << " route to a"
             << (routed >= 0 ? " (both after " + std::to_string(routed) + " s)" : std::string{})
             << "; the relay dropped " << net[2].network().signedDropped - droppedFirst
             << " signed messages and carried "
             << net[2].network().envelopesForwarded - carriedFirst << " envelopes on");
   CHECK(wentOn > 0);
   CHECK(aToB);
   CHECK(bToA);
   // One head
   runFor(net.ctx, 3s);
   const auto head = net[0].chain().get_head_state()->blockNum();
   for (std::size_t n = 1; n < names.size(); ++n)
   {
      INFO("node " << names[n]);
      const auto other = net[n].chain().get_head_state()->blockNum();
      CHECK(other + 1 >= head);
      CHECK(head + 1 >= other);
      const auto num = std::min(head, other) - 1;
      CHECK(net[n].chain().get_block_id(num) == net[0].chain().get_block_id(num));
   }
}
