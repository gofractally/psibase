// A service's message for the producers (WasmProducerMessage, what a
// service's sendProds becomes) reaches every producer there is a route
// to, not only the neighbours of the node that sends it. The nodes here
// have the routing psinode has (shortest_path_routing over peer_manager),
// not the tests' mock: what is tested is what a relay does with an
// envelope.
//
// The twin of the Rust node's rust/node/psinode/tests/consensus_sim/
// routing.rs.

#include <psibase/node_status.hpp>
#include <psibase/peer_manager.hpp>
#include <psibase/shortest_path_routing.hpp>

#include "connection_pair.hpp"
#include "test_util.hpp"

#include <catch2/catch_all.hpp>

#include <algorithm>
#include <chrono>
#include <cstdint>
#include <memory>
#include <optional>
#include <string>
#include <string_view>
#include <vector>

using namespace psibase;
using namespace psibase::net;
using namespace psibase::test;
using namespace std::literals::chrono_literals;

namespace
{
   using routed_node = node<peer_manager, shortest_path_routing, any_consensus, ForkDb>;

   // Producers with psinode's routing, connected as the test says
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
      // Every pair connected
      void mesh()
      {
         for (std::size_t i = 0; i < nodes.size(); ++i)
            for (std::size_t j = i + 1; j < nodes.size(); ++j)
               connect(i, j);
      }
      // Node `index` has a message of a service to send to the producers
      // (what the socket of the producers does with what a service sent)
      void send(std::size_t index, const std::vector<char>& data)
      {
         (*this)[index].consensus().send_producer_data(data);
      }
      std::uint64_t received(std::size_t index)
      {
         return (*this)[index].consensus().producer_messages.received;
      }
      std::uint64_t sent(std::size_t index)
      {
         return (*this)[index].consensus().producer_messages.sent;
      }
      std::uint64_t unrouted(std::size_t index)
      {
         return (*this)[index].consensus().producer_messages.unrouted;
      }
      std::uint64_t forwarded(std::size_t index)
      {
         return (*this)[index].network().envelopesForwarded;
      }
      std::uint64_t notReturned(std::size_t index)
      {
         return (*this)[index].network().producerMessagesNotReturned;
      }
      // The chain goes on: every node's irreversible block is past the
      // one that was irreversible on node 0
      void progresses()
      {
         const auto from = (*this)[0].chain().commit_index();
         runFor(ctx, 10s);
         for (std::size_t i = 0; i < nodes.size(); ++i)
         {
            INFO("node " << name(i));
            CHECK((*this)[i].chain().commit_index() > from);
         }
      }
      boost::asio::io_context                             ctx;
      std::vector<std::unique_ptr<TestNode<routed_node>>> nodes;
   };

   std::vector<char> bytes(std::string_view text)
   {
      return {text.begin(), text.end()};
   }

   // What node `index` must say of itself (GET /native/admin/rs/status,
   // rsStatus): the members of the Rust node's Status::json
   // (rust/node/psinode/src/status.rs) that this node has, with its
   // names, in its order, ids in upper-case hex. `producers`: the names
   // in the order of their numbers; `peers`: its connections, all ready.
   std::string shown(Routed&                              net,
                     std::size_t                          index,
                     const std::vector<std::string_view>& producers,
                     std::size_t                          peers)
   {
      const auto number = [](auto n) { return std::to_string(n); };
      const auto block  = [&](BlockNum num, const Checksum256& id)
      {
         static const char digits[] = "0123456789ABCDEF";
         std::string       hex;
         for (auto b : id)
         {
            hex += digits[b >> 4];
            hex += digits[b & 15];
         }
         return "{\"blockNum\":" + number(num) + ",\"id\":\"" + hex + "\"}";
      };
      std::vector<AccountNumber> accounts;
      for (auto name : producers)
         accounts.emplace_back(name);
      std::ranges::sort(accounts, {}, &AccountNumber::value);
      std::string set = "CFT:[";
      for (const auto& account : accounts)
         set += (set.back() == '[' ? "" : ",") + account.str();
      auto&       node         = net[index];
      const auto* head         = node.chain().get_head_state();
      const auto  irreversible = node.chain().commit_index();
      return "{\"implementation\":\"psinode\",\"head\":" +
             block(head->blockNum(), head->blockId()) +
             ",\"irreversible\":" + block(irreversible, node.chain().get_block_id(irreversible)) +
             ",\"term\":" + number(node.consensus().current_term) +
             ",\"termAhead\":null,\"blockStartFailure\":null" +
             ",\"algorithm\":\"cft\",\"producers\":\"" + set + "]\",\"peers\":" + number(peers) +
             ",\"readyPeers\":" + number(peers) +
             ",\"envelopesForwarded\":" + number(net.forwarded(index)) +
             ",\"producerMessages\":{\"received\":" + number(net.received(index)) +
             ",\"sent\":" + number(net.sent(index)) +
             ",\"unrouted\":" + number(net.unrouted(index)) +
             ",\"notReturned\":" + number(net.notReturned(index)) +
             "},\"logStart\":" + number(node.chain().getLogStart()) +
             ",\"blockData\":{\"replaced\":0,\"removed\":0}}";
   }
}  // namespace

// A line a - b - c: a message of a reaches c through b, which is not its
// destination, and b gets its own once.
TEST_CASE("producer message: it reaches a producer that is not a neighbour",
          "[producer-message][routing]")
{
   TEST_START(logger);
   Routed net{{"a", "b", "c"}};
   net.connect(0, 1);
   net.connect(1, 2);
   boot<CftConsensus>(net[0], makeAccounts({"a", "b", "c"}));
   runFor(net.ctx, 15s);
   net.progresses();
   CHECK(net[0].network().is_reachable(AccountNumber{"c"}));
   const auto b = net.received(1), c = net.received(2), relayed = net.forwarded(1);
   const auto sentBefore = net.sent(0);
   for (char n = 0; n < 4; ++n)
      net.send(0, std::vector<char>(20, n));
   runFor(net.ctx, 3s);
   // four messages, each to b and to c
   CHECK(net.sent(0) - sentBefore == 8);
   CHECK(net.unrouted(0) == 0);
   // b got each once
   CHECK(net.received(1) - b == 4);
   // c, which a is not connected to, got each once, through b
   CHECK(net.received(2) - c == 4);
   // b forwarded them
   CHECK(net.forwarded(1) - relayed >= 4);
   CHECK(net.received(0) == 0);
   // and back: c to a
   net.send(2, bytes("from c"));
   runFor(net.ctx, 3s);
   CHECK(net.received(0) == 1);
   CHECK(net.received(1) - b == 5);
   for (std::size_t i = 0; i < 3; ++i)
      CHECK(net.notReturned(i) == 0);
   // What each says of itself: a has one peer, b two, c one
   for (std::size_t i = 0; i < 3; ++i)
   {
      INFO("node " << net.name(i));
      const auto shows = rsStatus(net[i]);
      CHECK(shows == shown(net, i, {"a", "b", "c"}, i == 1 ? 2 : 1));
      // (the numbers this test knows, by their names)
      if (i == 0)
         CHECK(shows.find("\"producerMessages\":{\"received\":1,\"sent\":" +
                          std::to_string(sentBefore + 8) + ",\"unrouted\":0,\"notReturned\":0}") !=
               std::string::npos);
      if (i == 2)
         CHECK(shows.find("\"producerMessages\":{\"received\":" + std::to_string(c + 4) +
                          ",\"sent\":2,\"unrouted\":0,\"notReturned\":0}") != std::string::npos);
   }
}

// Every producer connected to every other: each gets a message once, and
// nobody forwards it.
TEST_CASE("producer message: on a full mesh it is delivered once", "[producer-message][routing]")
{
   TEST_START(logger);
   Routed net{{"a", "b", "c", "d"}};
   net.mesh();
   boot<CftConsensus>(net[0], makeAccounts({"a", "b", "c", "d"}));
   runFor(net.ctx, 8s);
   net.progresses();
   std::vector<std::uint64_t> forwarded, received;
   for (std::size_t i = 0; i < 4; ++i)
   {
      forwarded.push_back(net.forwarded(i));
      received.push_back(net.received(i));
   }
   const auto sentBefore = net.sent(0);
   for (char n = 0; n < 5; ++n)
      net.send(0, std::vector<char>(20, n));
   runFor(net.ctx, 3s);
   CHECK(net.sent(0) - sentBefore == 15);
   CHECK(net.unrouted(0) == 0);
   CHECK(net.received(0) == received[0]);
   for (std::size_t i = 1; i < 4; ++i)
   {
      INFO("node " << net.name(i));
      CHECK(net.received(i) - received[i] == 5);
   }
   // (consensus messages go by envelopes too, each to its destination
   // directly: on a full mesh nothing is forwarded at all)
   for (std::size_t i = 0; i < 4; ++i)
   {
      INFO("node " << net.name(i));
      CHECK(net.forwarded(i) == forwarded[i]);
      CHECK(net.notReturned(i) == 0);
   }
}

// A producer there is no route to does not get the message: that is
// counted on the node that sent it, and said.
TEST_CASE("producer message: a producer with no route is counted", "[producer-message][routing]")
{
   TEST_START(logger);
   Routed net{{"a", "b", "c"}};
   net.mesh();
   boot<CftConsensus>(net[0], makeAccounts({"a", "b", "c"}));
   runFor(net.ctx, 5s);
   net.progresses();
   net.disconnect(0, 2);
   net.disconnect(1, 2);
   for (int i = 0; i < 120 && net[0].network().is_reachable(AccountNumber{"c"}); ++i)
      runFor(net.ctx, 1s);
   // (a still has a route to c)
   REQUIRE(!net[0].network().is_reachable(AccountNumber{"c"}));
   const auto b = net.received(1), c = net.received(2);
   const auto sentBefore = net.sent(0), unroutedBefore = net.unrouted(0);
   Logged     logged;
   net.send(0, bytes("to whoever is there"));
   net.send(0, bytes("and again"));
   runFor(net.ctx, 2s);
   CHECK(net.sent(0) - sentBefore == 2);
   CHECK(net.unrouted(0) - unroutedBefore == 2);
   CHECK(net.received(1) - b == 2);
   CHECK(net.received(2) == c);
   // It is said for each, and is no warning: c has had no route for two
   // seconds, not for the ten after which it is one
   // (UnroutedProducers::note, below).
   CHECK(logged.count("A service's message for the producers did not go to 1 of them: this node "
                      "has no route to c") == 2);
   CHECK(logged.count("has had no route to") == 0);
   // It says so of itself: one peer is left, and two were not sent
   const auto shows = rsStatus(net[0]);
   CHECK(shows == shown(net, 0, {"a", "b", "c"}, 1));
   CHECK(shows.find(",\"unrouted\":" + std::to_string(unroutedBefore + 2) + ",") !=
         std::string::npos);
}

// ---- when a producer with no route is a warning ----
//
// The twin of unrouted_tests in rust/node/psinode/src/producer.rs.

namespace
{
   using Warning = std::optional<UnroutedProducers::Warning>;
   Warning warning(std::vector<AccountNumber> producers, std::uint64_t messages)
   {
      return UnroutedProducers::Warning{std::move(producers), messages};
   }
}  // namespace

// A producer with no route is a warning only when it has had none for
// the period, with messages for it all the while, and this node has a
// peer.
TEST_CASE("producer message: a producer without a route is a warning only after a while",
          "[producer-message][unrouted]")
{
   const AccountNumber b{"b"}, c{"c"};
   const auto          start = std::chrono::steady_clock::now();
   const auto          at    = [&](int ms) { return start + std::chrono::milliseconds(ms); };
   UnroutedProducers   unrouted;
   // Right after a start: b is not connected yet. Not a warning.
   CHECK(unrouted.note({c}, {b}, 1, at(0)) == std::nullopt);
   CHECK(unrouted.note({c}, {b}, 1, at(5'000)) == std::nullopt);
   CHECK(unrouted.note({c}, {b}, 1, at(9'999)) == std::nullopt);
   // Still none after the period: a warning, with the messages so far.
   CHECK(unrouted.note({c}, {b}, 1, at(10'000)) == warning({b}, 4));
   // Not said again at once.
   CHECK(unrouted.note({c}, {b}, 1, at(12'000)) == std::nullopt);
   CHECK(unrouted.note({c}, {b}, 1, at(20'000)) == warning({b}, 2));
   // The route is there: the producer starts anew when it is lost again.
   CHECK(unrouted.note({b, c}, {}, 1, at(21'000)) == std::nullopt);
   CHECK(unrouted.note({c}, {b}, 1, at(31'000)) == std::nullopt);
   CHECK(unrouted.note({c}, {b}, 1, at(40'999)) == std::nullopt);
   CHECK(unrouted.note({c}, {b}, 1, at(41'000)) == warning({b}, 3));
}

TEST_CASE("producer message: a node without a peer does not warn", "[producer-message][unrouted]")
{
   const AccountNumber b{"b"}, c{"c"};
   const auto          start = std::chrono::steady_clock::now();
   const auto          at    = [&](int ms) { return start + std::chrono::milliseconds(ms); };
   UnroutedProducers   unrouted;
   CHECK(unrouted.note({}, {b, c}, 0, at(0)) == std::nullopt);
   CHECK(unrouted.note({}, {b, c}, 0, at(8'000)) == std::nullopt);
   CHECK(unrouted.note({}, {b, c}, 0, at(16'000)) == std::nullopt);
   // With a peer, and both without a route for that long: a warning.
   CHECK(unrouted.note({}, {b, c}, 1, at(17'000)) == warning({b, c}, 4));
}

// Only the producers that have had no route for the period are named,
// and a producer nothing was tried for in the period starts anew.
TEST_CASE("producer message: each producer without a route has its own time",
          "[producer-message][unrouted]")
{
   const AccountNumber b{"b"}, c{"c"};
   const auto          start = std::chrono::steady_clock::now();
   const auto          at    = [&](int ms) { return start + std::chrono::milliseconds(ms); };
   UnroutedProducers   unrouted;
   CHECK(unrouted.note({c}, {b}, 2, at(0)) == std::nullopt);
   CHECK(unrouted.note({}, {b, c}, 2, at(6'000)) == std::nullopt);
   CHECK(unrouted.note({}, {b, c}, 2, at(11'000)) == warning({b}, 3));
   // No message for a long time: what is known of b and c is old.
   CHECK(unrouted.note({}, {b, c}, 2, at(60'000)) == std::nullopt);
   CHECK(unrouted.note({}, {b, c}, 2, at(69'000)) == std::nullopt);
   CHECK(unrouted.note({}, {b, c}, 2, at(70'000)) == warning({b, c}, 3));
}
