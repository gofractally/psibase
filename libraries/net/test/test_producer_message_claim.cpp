// Who a service's message for the producers (WasmProducerMessage) is
// taken from: a producer of the head's schedule or of the one that is
// coming, under the claim that schedule has for it. The same holds where
// the message arrives and at a relay.
//
// The nodes of the second case have psinode's routing
// (shortest_path_routing over peer_manager): the tests' mock routing
// hands a message over as an object and checks no signature.
//
// The twin of producer_claim_tests in rust/node/psinode/src/node.rs and
// of a_producer_message_of_someone_who_is_not_the_producer_is_dropped in
// rust/node/psinode/tests/consensus_sim/routing.rs. There the producers
// have the claim that names no service; here they have keys of the
// chain's verify service, so a producer's own message is one that it
// signed, and the chain is one of two producers with keys that reach
// each other through a node that is none.

#include <psibase/OpenSSLProver.hpp>
#include <psibase/peer_manager.hpp>
#include <psibase/shortest_path_routing.hpp>
#include <psibase/verifier.hpp>

#include "connection_pair.hpp"
#include "test_util.hpp"

#include <catch2/catch_all.hpp>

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

   std::vector<char> bytes(std::string_view text)
   {
      return {text.begin(), text.end()};
   }

   struct Net
   {
      ~Net()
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
      // The connection node `i` has to node `j`
      peer_id peerOf(std::size_t i, std::size_t j)
      {
         for (const auto& [id, connection] : (*this)[i].peers().connections())
            if (boost::log::attribute attr = connection->logger.get_attributes()["RemoteEndpoint"];
                attr && attr.get_value().extract<std::string>() == name(j))
               return id;
         FAIL("no connection of " << name(i) << " to " << name(j));
         return {};
      }
      std::uint64_t received(std::size_t index)
      {
         return (*this)[index].consensus().producer_messages.received;
      }
      std::uint64_t dropped(std::size_t index) { return (*this)[index].network().signedDropped; }
      std::uint64_t sent(std::size_t index)
      {
         return (*this)[index].consensus().producer_messages.sent;
      }
      boost::asio::io_context                             ctx;
      std::vector<std::unique_ptr<TestNode<routed_node>>> nodes;
   };
}  // namespace

TEST_CASE("producer message: it is taken under the schedule's claim alone",
          "[producer-message][claim]")
{
   const auto key = [](char tag)
   { return Claim{sha256("verify-sig", 10), std::vector<char>(33, tag)}; };
   const auto set = [](std::vector<Producer> producers)
   { return ProducerSet{ConsensusData{CftConsensus{std::move(producers)}}}; };
   const auto name = [](std::string_view text) { return AccountNumber{text}; };

   const auto current = set({{name("a"), key(1)}, {name("b"), key(2)}});
   // The change that is coming: b has a new key, c is new.
   const auto next  = set({{name("a"), key(1)}, {name("b"), key(7)}, {name("c"), key(3)}});
   const auto check = [&](const ProducerSet* next, std::string_view producer, const Claim& claim)
   { return producerClaimRefusal(&current, next, name(producer), claim); };
   const std::optional<std::string> taken;

   // The producer's own claim, in the current set or the next.
   CHECK(check(nullptr, "a", key(1)) == taken);
   CHECK(check(&next, "b", key(2)) == taken);
   CHECK(check(&next, "b", key(7)) == taken);
   CHECK(check(&next, "c", key(3)) == taken);
   // Not a producer: whatever the claim, its own valid key too.
   const std::optional<std::string> notOne{
       "mallory is not a producer of the head's schedule nor of the next"};
   CHECK(check(&next, "mallory", key(9)) == notOne);
   CHECK(check(&next, "mallory", Claim{}) == notOne);
   CHECK(check(nullptr, "c", key(3)) ==
         std::optional<std::string>{"c is not a producer of the head's schedule nor of the next"});
   // A producer's name with another key, or with the key b has only
   // after the change.
   const auto wrong = [](std::string_view who)
   {
      return std::optional<std::string>{"the claim it names is not the one the schedule has for " +
                                        std::string{who}};
   };
   CHECK(check(&next, "a", key(9)) == wrong("a"));
   CHECK(check(nullptr, "b", key(7)) == wrong("b"));
   // A producer's name with the claim that names no service (which needs
   // no signature): not the schedule's claim.
   CHECK(check(&next, "a", Claim{}) == wrong("a"));
   // Nothing is known of the schedule yet: nothing is taken.
   CHECK(producerClaimRefusal(nullptr, nullptr, name("a"), key(1)).has_value());
   const ProducerSet none{};
   CHECK(producerClaimRefusal(&none, nullptr, name("a"), Claim{}).has_value());
}

TEST_CASE("producer message: one of someone who is not the producer is dropped",
          "[producer-message][claim][routing]")
{
   TEST_START(logger);
   const auto key = []
   {
      auto ecc    = std::make_shared<OpenSSLProver>(verifierFor(KeyType::secp256k1));
      auto prover = std::make_shared<CompoundProver>();
      prover->add(ecc);
      return std::pair{ecc, prover};
   };
   const auto [keyA, proverA] = key();
   const auto [keyB, proverB] = key();
   const auto [keyX, proverX] = key();
   const AccountNumber a{"a"}, b{"b"}, mallory{"mallory"};
   // a and b are the chain's producers, each with a key, and reach each
   // other through r alone. r and x are no producers: r has no key, x
   // has a key of its own that the chain's verify service takes as it
   // takes any key.
   //
   //    a - r - b
   //        |
   //        x
   enum : std::size_t
   {
      A,
      B,
      R,
      X
   };
   Net net;
   net.add("a", proverA);
   net.add("b", proverB);
   net.add("r", std::make_shared<CompoundProver>());
   net.add("x", proverX);
   net.connect(A, R);
   net.connect(B, R);
   net.connect(X, R);
   boot(net[A],
        ConsensusData{
            CftConsensus{{Producer{a, claimOf(keyA->key())}, Producer{b, claimOf(keyB->key())}}}},
        true);
   runFor(net.ctx, 20s);
   // Two producers with keys: nothing is irreversible without what b
   // signs under its key, which reaches a through r.
   const auto irreversible = net[A].chain().commit_index();
   REQUIRE(irreversible > 5);
   for (std::size_t n : {B, R, X})
      REQUIRE(net[n].chain().commit_index() + 2 >= irreversible);
   for (std::size_t n : {A, B, R, X})
   {
      const auto* head = net[n].chain().get_head_state();
      REQUIRE(!head->nextProducers);
      REQUIRE(head->producers->getClaim(a) == std::optional{claimOf(keyA->key())});
      REQUIRE(head->producers->getClaim(b) == std::optional{claimOf(keyB->key())});
   }
   CHECK(!claimOf(keyA->key()).namesNoCode());
   CHECK(claimOf(keyX->key()).verifier == claimOf(keyA->key()).verifier);
   CHECK(claimOf(keyX->key()) != claimOf(keyA->key()));
   CHECK(claimOf(keyX->key()) != claimOf(keyB->key()));
   REQUIRE(net[X].network().is_reachable(a));
   REQUIRE(net[A].network().is_reachable(b));

   struct Form
   {
      std::string_view what;
      AccountNumber    producer;
      Claim            signer;
   };
   const std::vector<Form> forms{
       {"naming someone who is no producer, with the sender's own claim and signature", mallory,
        claimOf(keyX->key())},
       {"naming a producer, with the sender's own claim and signature", a, claimOf(keyX->key())},
       {"naming someone who is no producer, with no claim and no signature", mallory, Claim{}},
       {"naming a producer, with no claim and no signature", a, Claim{}},
   };
   const auto counts = [&]
   {
      std::vector<std::uint64_t> result;
      for (std::size_t n : {A, B, R, X})
      {
         result.push_back(net.received(n));
         result.push_back(net.dropped(n));
         result.push_back(net.sent(n));
      }
      return result;
   };
   enum : std::size_t
   {
      received,
      dropped,
      sent
   };
   const auto at = [](const std::vector<std::uint64_t>& all, std::size_t node, std::size_t what)
   { return all.at(node * 3 + what); };

   // From x, in an envelope for a that goes to r: r does not carry it
   // on. (r carries the producers' own messages for each other all the
   // while, so its count of envelopes says nothing here.)
   for (const auto& form : forms)
   {
      INFO("in an envelope, " << form.what);
      const auto                before = counts();
      const WasmProducerMessage message{.data     = bytes("run this on the producer socket"),
                                        .producer = form.producer,
                                        .signer   = form.signer};
      CHECK(net[X].network().sign_message(message).signature.empty() == (form.signer == Claim{}));
      CHECK(net[X].network().sendto(a, message));
      runFor(net.ctx, 2s);
      const auto after = counts();
      for (std::size_t n : {A, B, R, X})
         CHECK(at(after, n, received) == at(before, n, received));
      CHECK(at(after, R, dropped) == at(before, R, dropped) + 1);
      // (a neither took it nor dropped it: r did not carry it on)
      CHECK(at(after, A, dropped) == at(before, A, dropped));
   }
   // Not in an envelope: handed to a by its neighbour r. a drops it.
   for (const auto& form : forms)
   {
      INFO("bare, " << form.what);
      const auto before = counts();
      net[R].network().async_send(
          net.peerOf(R, A),
          net[X].network().sign_message(WasmProducerMessage{.data     = bytes("from a neighbour"),
                                                            .producer = form.producer,
                                                            .signer   = form.signer}));
      runFor(net.ctx, 2s);
      const auto after = counts();
      for (std::size_t n : {A, B, R, X})
         CHECK(at(after, n, received) == at(before, n, received));
      CHECK(at(after, A, dropped) == at(before, A, dropped) + 1);
   }
   // A producer's name and its claim, with a signature that is not of
   // its key: the signature is looked at when the claim is the
   // schedule's.
   {
      const auto before = counts();
      net[R].network().async_send(
          net.peerOf(R, A),
          SignedMessage<WasmProducerMessage>{
              WasmProducerMessage{
                  .data = bytes("x says it is b"), .producer = b, .signer = claimOf(keyB->key())},
              std::vector<char>{1, 2, 3}});
      auto other = net[B].network().sign_message(WasmProducerMessage{
          .data = bytes("from b"), .producer = b, .signer = claimOf(keyB->key())});
      REQUIRE(!other.signature.empty());
      other.signature.back() ^= 1;
      net[R].network().async_send(net.peerOf(R, A), other);
      runFor(net.ctx, 2s);
      const auto after = counts();
      CHECK(at(after, A, received) == at(before, A, received));
      CHECK(at(after, A, dropped) == at(before, A, dropped) + 2);
   }

   // The producers' own still go: by envelope through r, and bare.
   {
      const auto before = counts();
      net[A].consensus().send_producer_data(bytes("from a"));
      net[B].consensus().send_producer_data(bytes("from b"));
      net[R].network().async_send(
          net.peerOf(R, A),
          net[B].network().sign_message(WasmProducerMessage{.data = bytes("from b, handed on bare"),
                                                            .producer = b,
                                                            .signer   = claimOf(keyB->key())}));
      runFor(net.ctx, 2s);
      const auto after = counts();
      CHECK(at(after, A, received) - at(before, A, received) == 2);
      CHECK(at(after, B, received) - at(before, B, received) == 1);
      CHECK(at(after, R, received) == at(before, R, received));
      CHECK(at(after, X, received) == at(before, X, received));
      for (std::size_t n : {A, B, R, X})
         CHECK(at(after, n, dropped) == at(before, n, dropped));
   }
   // (r and x, which are no producers, send nothing of their services)
   {
      const auto before = counts();
      net[R].consensus().send_producer_data(bytes("from r"));
      net[X].consensus().send_producer_data(bytes("from x"));
      runFor(net.ctx, 2s);
      CHECK(counts() == before);
   }
}
