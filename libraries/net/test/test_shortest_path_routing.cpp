#include <psibase/shortest_path_routing.hpp>

#include <psibase/node.hpp>
#include <psibase/peer_manager.hpp>
#include "connection_pair.hpp"

#include <catch2/catch_all.hpp>

using namespace psibase;
using namespace psibase::net;

TEST_CASE("seqno")
{
   CHECK(SequenceNumber{0} < SequenceNumber{1});
   CHECK(SequenceNumber{0} < SequenceNumber{32767});
   CHECK(!(SequenceNumber{0} < SequenceNumber{32768}));
   CHECK(!(SequenceNumber{32768} < SequenceNumber{0}));
}

TEST_CASE("feasibility")
{
   CHECK((Feasibility{SequenceNumber{0}, RouteMetric{2}} <
          Feasibility{SequenceNumber{0}, RouteMetric{3}}));
   CHECK((Feasibility{SequenceNumber{1}, RouteMetric{2}} <
          Feasibility{SequenceNumber{0}, RouteMetric{1}}));
}

struct message1
{
   static constexpr unsigned type = 96;
   std::int32_t              value;
   std::string               to_string() const { return std::to_string(value); }
   friend auto               operator<=>(const message1&, const message1&) = default;
};
PSIO_REFLECT(message1, value)

std::ostream& operator<<(std::ostream& os, const message1& msg)
{
   return os << msg.value;
}

// A message that a relay never sends back to the peer it came from, as
// a service's message for the producers
struct message2
{
   static constexpr unsigned type = 97;
   std::int32_t              value;
   std::string               to_string() const { return std::to_string(value); }
   friend auto               operator<=>(const message2&, const message2&) = default;
};
PSIO_REFLECT(message2, value)

std::ostream& operator<<(std::ostream& os, const message2& msg)
{
   return os << msg.value;
}

template <typename Derived>
struct mock_consensus
{
   explicit mock_consensus(boost::asio::io_context&) {}
   using message_type = std::variant<message1, message2>;
   AccountNumber producer_name() const { return producer; }
   void          set_producer_id(AccountNumber account)
   {
      producer = account;
      if (active_producers)
      {
         static_cast<Derived*>(this)->network().on_producer_change();
      }
   }
   void set_producers(std::set<AccountNumber> prods)
   {
      active_producers = std::move(prods);
      static_cast<Derived*>(this)->network().on_producer_change();
   }
   bool is_producer(AccountNumber account) const
   {
      return !active_producers || active_producers->count(account) != 0;
   }

   bool           validate_message(const message1&) { return true; }
   ForwardNotBack validate_message(const message2& msg) { return {msg.value >= 0}; }

   void connect(peer_id id) {}
   void disconnect(peer_id id) {}
   void recv(peer_id id, message1 msg) { _recv_queue.push_back(msg); }
   void recv(peer_id id, message2 msg) { _recv_queue2.push_back(msg); }
   void expect(std::vector<message1> messages)
   {
      CHECK(_recv_queue == messages);
      _recv_queue.clear();
   }
   std::vector<message1> consume()
   {
      auto result = std::move(_recv_queue);
      _recv_queue.clear();
      return result;
   }
   std::vector<message1> _recv_queue;
   std::vector<message2> _recv_queue2;
   AccountNumber         producer;
   std::string           name = "<anonymous node>";
   //
   std::optional<std::set<AccountNumber>> active_producers;
};

using node_type = node<peer_manager, shortest_path_routing, mock_consensus, int>;

void connect(boost::asio::io_context& ctx, node_type& node1, node_type& node2)
{
   auto [p1, p2] = make_connection_pair(ctx);
   p1->logger.add_attribute("Host", boost::log::attributes::constant(node1.name));
   p2->logger.add_attribute("Host", boost::log::attributes::constant(node2.name));
   p1->logger.add_attribute("RemoteEndpoint", boost::log::attributes::constant(node2.name));
   p2->logger.add_attribute("RemoteEndpoint", boost::log::attributes::constant(node1.name));

   node1.peers().add_connection(std::move(p1));
   node2.peers().add_connection(std::move(p2));
}

struct TestNode : node_type
{
   TestNode(boost::asio::io_context& ctx, const std::string& name) : node_type(ctx), ctx(ctx)
   {
      this->name = name;
      this->network().logger.add_attribute("Host", boost::log::attributes::constant(name));
   }
   ~TestNode() { disconnect_all(false); }
   boost::asio::io_context& ctx;
};

TEST_CASE("deferred messages select every payload for exactly one peer and block")
{
   boost::asio::io_context ctx;
   TestNode                node(ctx, "deferred");
   using DeferredMessage = shortest_path_routing<node_type>::DeferredMessage;
   Checksum256 first{};
   Checksum256 second{};
   second.back() = 1;
   auto& messages = node.network().deferredMessages;
   messages.insert({1, first, {'a'}});
   messages.insert({1, first, {'b'}});
   messages.insert({1, second, {'c'}});
   messages.insert({2, first, {'d'}});
   messages.insert({2, second, {'e'}});

   auto [begin, end] = messages.equal_range(DeferredMessage::MessageKey{1, first});
   REQUIRE(std::distance(begin, end) == 2);
   CHECK(begin->message == std::vector<char>{'a'});
   CHECK(std::next(begin)->message == std::vector<char>{'b'});
   messages.erase(begin, end);
   auto remaining = messages.equal_range(DeferredMessage::MessageKey{1, first});
   CHECK(remaining.first == remaining.second);
   CHECK(messages.size() == 3);
   auto peer = messages.equal_range(peer_id{1});
   REQUIRE(std::distance(peer.first, peer.second) == 1);
   CHECK(peer.first->blockid == second);
   CHECK(peer.first->message == std::vector<char>{'c'});
}

void connect(TestNode& node1, TestNode& node2)
{
   connect(node1.ctx, node1, node2);
}

void disconnect(TestNode& node1, TestNode& node2)
{
   for (const auto& [id, ptr] : node1.connections())
   {
      if (boost::log::attribute attr = ptr->logger.get_attributes()["RemoteEndpoint"];
          attr && attr.get_value().extract<std::string>() == node2.name)
      {
         node1.peers().disconnect(id);
         return;
      }
   }
   FAIL("Disconnect failed to find connection");
}

TEST_CASE("basic routing")
{
   boost::asio::io_context ctx;
   TestNode                node1(ctx, "a"), node2(ctx, "b"), node3(ctx, "c");
   node3.set_producer_id(AccountNumber{"c"});
   connect(node1, node2);
   connect(node2, node3);
   ctx.run();
   ctx.restart();
   // a message sent by node1 to node3 will reach node3
   node1.network().sendto(AccountNumber{"c"}, message1{42});
   ctx.run();
   node3.consensus().expect({message1{42}});
}

TEST_CASE("cycle")
{
   boost::asio::io_context ctx;
   TestNode                node1(ctx, "a"), node2(ctx, "b"), node3(ctx, "c");
   node3.set_producer_id(AccountNumber{"c"});
   connect(node1, node2);
   connect(node2, node3);
   connect(node1, node3);
   ctx.run();
   ctx.restart();
   // a message sent by node1 to node3 will reach node3
   node1.network().sendto(AccountNumber{"c"}, message1{42});
   ctx.run();
   ctx.restart();
   CHECK(node3.consume() == std::vector{message1{42}});

   disconnect(node1, node3);
   ctx.run();
   ctx.restart();

   node1.network().sendto(AccountNumber{"c"}, message1{7});
   ctx.run();
   ctx.restart();
   CHECK(node3.consume() == std::vector{message1{7}});
}

TEST_CASE("producers only")
{
   boost::asio::io_context ctx;
   TestNode                node1(ctx, "a"), node2(ctx, "b"), node3(ctx, "c");
   node3.set_producer_id(AccountNumber{"c"});
   connect(node1, node2);
   connect(node2, node3);
   node2.set_producers({});
   ctx.run();
   ctx.restart();

   // node2 should not route message to c
   node1.network().sendto(AccountNumber{"c"}, message1{42});
   ctx.run();
   ctx.restart();
   CHECK(node3.consume() == std::vector<message1>{});

   // making node2 recognize c as a producer allows routing
   node2.set_producers({AccountNumber{"c"}});
   ctx.run();
   ctx.restart();
   node1.network().sendto(AccountNumber{"c"}, message1{42});
   ctx.run();
   ctx.restart();
   CHECK(node3.consume() == std::vector{message1{42}});
}

peer_id peerOf(TestNode& from, TestNode& to)
{
   for (const auto& [id, ptr] : from.connections())
   {
      if (boost::log::attribute attr = ptr->logger.get_attributes()["RemoteEndpoint"];
          attr && attr.get_value().extract<std::string>() == to.name)
         return id;
   }
   FAIL("no connection");
   return {};
}

// An envelope has no hop limit: its way is bounded by the selected routes
// having no loop. A message that comes once for every transaction (a
// service's message for the producers) is besides never sent back to the
// peer it came from: the consensus says which (ForwardNotBack).
TEST_CASE("a message that is never sent back to the peer it came from")
{
   boost::asio::io_context ctx;
   TestNode                a(ctx, "a"), b(ctx, "b"), c(ctx, "c");
   const AccountNumber     toC{"c"};
   c.set_producer_id(toC);
   connect(a, b);
   connect(a, c);
   ctx.run();
   ctx.restart();
   // b's way to c is through a
   REQUIRE(b.network().is_reachable(toC));
   const auto atB = peerOf(a, b);
   // a gives b an envelope for c: b's next hop for c is a, the peer it
   // came from. A message that may go back does, and a passes it on.
   a.network().async_send(atB, RoutingEnvelope{toC, a.network().serialize_message(message1{1})});
   ctx.run();
   ctx.restart();
   CHECK(c.consume() == std::vector{message1{1}});
   CHECK(b.network().envelopesForwarded == 1);
   CHECK(a.network().envelopesForwarded == 1);
   CHECK(b.network().producerMessagesNotReturned == 0);
   // One that may not is dropped at b, and counted.
   a.network().async_send(atB, RoutingEnvelope{toC, a.network().serialize_message(message2{2})});
   ctx.run();
   ctx.restart();
   CHECK(c._recv_queue2.empty());
   CHECK(b.network().producerMessagesNotReturned == 1);
   CHECK(b.network().envelopesForwarded == 1);
   CHECK(a.network().envelopesForwarded == 1);
   // Along the selected route it goes on as the other does: from b
   // through a to c.
   CHECK(b.network().sendto(toC, message2{3}));
   ctx.run();
   ctx.restart();
   CHECK(c._recv_queue2 == std::vector{message2{3}});
   CHECK(a.network().envelopesForwarded == 2);
   CHECK(a.network().producerMessagesNotReturned == 0);
   // One the consensus does not pass on is dropped by the relay.
   CHECK(b.network().sendto(toC, message2{-1}));
   ctx.run();
   ctx.restart();
   CHECK(c._recv_queue2 == std::vector{message2{3}});
   CHECK(a.network().envelopesForwarded == 2);
   // Where there is no route, sendto says so.
   CHECK(!a.network().sendto(AccountNumber{"d"}, message1{4}));
   CHECK(!b.network().sendto(AccountNumber{"d"}, message2{4}));
}

struct ConsoleLog
{
   std::string type   = "console";
   std::string filter = "Severity > critical";
   std::string format = "[{Severity}] [{Host}]{?:-[{RemoteEndpoint}]}: {Message}";
};
PSIO_REFLECT(ConsoleLog, type, filter, format);

struct Loggers
{
   ConsoleLog stderr;
};
PSIO_REFLECT(Loggers, stderr);

int main(int argc, const char* const* argv)
{
   Loggers logConfig;

   Catch::Session session;

   using Catch::Clara::Opt;
   auto cli = session.cli() | Opt(logConfig.stderr.filter,
                                  "filter")["--log-filter"]("The filter to apply to node loggers");
   session.cli(cli);

   if (int res = session.applyCommandLine(argc, argv))
      return res;

   loggers::configure(
       loggers::Config::fromJson(psio::from_ijson<psio::json_value>(psio::to_ijson(logConfig))));
   return session.run();
}
