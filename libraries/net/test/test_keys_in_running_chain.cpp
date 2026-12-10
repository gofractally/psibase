// A running chain whose producers have no keys changes to producers with
// keys.
//
// A signed message that names no block (a confirmation, a vote request
// and its answer, a view change) is verified at the head in the auth
// state of the producer set in which its producer has its claim, the
// current one or the one that is coming (routing_base.hpp
// verify_signature, ForkDb::verifyAtHead). So what the producers sign
// under their next claims is taken while the change is pending, and
// every row ends.
//
// The nodes have psinode's routing (shortest_path_routing over
// peer_manager): the tests' mock routing hands a message over as an
// object and checks no signature, so nothing can be dropped there. These
// are the unit tests' chains of more than one producer with keys.
//
// The rows (one chain each):
//   service "none":  the control, a change to producers that have no keys
//                    either (the same ones in another order)
//   service "known": the chain has the verify service from its first
//                    block
//   service "new":   the running chain takes the verify service by a
//                    change of its own, and when that has ended changes
//                    its producers to claims under it (two changes: a
//                    change of consensus changes one thing,
//                    doc/consensus/header-v2.md, L5)
//   join:  two of the three producers of the next set are not in the
//          current one, so they sign under the next claim only
//   fault: the producer that made the head is cut off as soon as the
//          change has begun, so the others must elect (CFT) or change
//          view (BFT) while the change is under way
//
// The second case: one block is asked for the verify service and for
// producers with claims under it. The service is taken and the producers
// are not; asked for again when the service is the chain's, they are.
//
// The third has chains whose producers have keys from the first block:
// the boot is itself a change to producers with keys, from no producers
// at all, under a verify service that comes in with it (the first change
// of a chain sets both sides).
//
// The twins of a_change_to_claims_under_a_verify_service (three tests)
// and
// producers_are_not_moved_to_claims_under_a_verify_service_in_the_block_that_installs_it
// in rust/node/psinode/tests/consensus_sim/joint.rs, with the controls
// and the faults beside them.

#include <psibase/OpenSSLProver.hpp>
#include <psibase/headerValidation.hpp>
#include <psibase/node_status.hpp>
#include <psibase/peer_manager.hpp>
#include <psibase/shortest_path_routing.hpp>
#include <psibase/verifier.hpp>

#include <catch2/catch_all.hpp>

#include "connection_pair.hpp"
#include "test_util.hpp"

#include <algorithm>
#include <cstdint>
#include <functional>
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
      void mesh()
      {
         for (std::size_t i = 0; i < nodes.size(); ++i)
            for (std::size_t j = i + 1; j < nodes.size(); ++j)
               connect(i, j);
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
      // The signed messages the nodes did not take
      std::uint64_t dropped()
      {
         std::uint64_t result = 0;
         for (auto& n : nodes)
            result += n->node.network().signedDropped;
         return result;
      }
      boost::asio::io_context                             ctx;
      std::vector<std::unique_ptr<TestNode<routed_node>>> nodes;
   };

   // Whether `at` takes, as a message that names no block, bytes that
   // `signer` signed under `claim` as `producer`; if not, what it says
   std::string takes(routed_node&  at,
                     routed_node&  signer,
                     AccountNumber producer,
                     const Claim&  claim)
   {
      std::vector<char> data{'p', 'r', 'o', 'b', 'e'};
      try
      {
         auto signature = signer.chain().sign({data.data(), data.size()}, claim);
         at.chain().verifyAtHead(std::span<const char>{data.data(), data.size()}, producer, claim,
                                 signature);
         return "taken";
      }
      catch (std::exception& e)
      {
         return e.what();
      }
   }

   bool hasService(const BlockHeaderState* state, AccountNumber service)
   {
      return std::ranges::any_of(state->producers->consensus.services,
                                 [&](const auto& s) { return s.codeNum == service; });
   }

   // The block being built makes the K1 module the verify service of the
   // secp256k1 keys. Then until it is one of the consensus on every node,
   // with no change pending.
   void installVerify(Net& net)
   {
      const auto service = verifierFor(KeyType::secp256k1);
      {
         auto* block = net.getBlockContext();
         REQUIRE(block != nullptr);
         setVerify(block, service.str(), "VerifyK1.wasm");
      }
      bool there = false;
      for (int i = 0; i < 600 && !there; ++i)
      {
         runFor(net.ctx, 100ms);
         there = std::ranges::all_of(net.nodes,
                                     [&](auto& n)
                                     {
                                        const auto* head = n->node.chain().get_head_state();
                                        return !head->nextProducers && hasService(head, service);
                                     });
      }
      REQUIRE(there);
   }

   BlockHeader headerOf(routed_node& from, BlockNum num)
   {
      auto block = from.chain().get_block_by_num(num);
      REQUIRE(block.has_value());
      return (*block)->block().header().unpack();
   }

   // Until `done`, a second at a time
   bool waitFor(Net& net, int seconds, const std::function<bool()>& done)
   {
      for (int i = 0; i < seconds; ++i)
      {
         if (done())
            return true;
         runFor(net.ctx, 1s);
      }
      return done();
   }

   // Three more blocks are irreversible on the first node within 20 s
   bool goesOn(Net& net)
   {
      const auto at = net[0].chain().commit_index();
      return waitFor(net, 20, [&] { return net[0].chain().commit_index() >= at + 3; });
   }

   struct Row
   {
      bool             bft;
      std::string_view service;
      bool             join;
      bool             fault;
   };
}  // namespace

TEST_CASE("producers take keys in a running chain", "[keyed-change]")
{
   using Catch::Matchers::ContainsSubstring;
   TEST_START(logger);
   const Row         row   = GENERATE(values<Row>({
       {false, "new", false, false},
       {false, "new", false, true},
       {false, "none", false, true},
       {false, "known", false, true},
       {false, "new", true, false},
       {false, "known", true, false},
       {true, "new", false, false},
       {true, "known", false, false},
       {true, "known", false, true},
       {true, "none", false, false},
   }));
   const bool        keys  = row.service != "none";
   const std::string label = std::string{row.bft ? "BFT" : "CFT"} + ", verify service " +
                             std::string{row.service} +
                             (row.join ? ", two producers join" : ", the same producers") +
                             (row.fault ? ", leader cut off" : ", no fault");
   INFO(label);
   // (three under CFT, so that two are left to elect when one is cut off)
   std::vector<std::string_view> names = row.bft ? std::vector<std::string_view>{"a", "b", "c", "d"}
                                                 : std::vector<std::string_view>{"a", "b", "c"};
   const std::size_t             current = names.size();
   if (row.join)
   {
      names.push_back("d");
      names.push_back("e");
   }
   Net                                         net;
   std::vector<std::shared_ptr<OpenSSLProver>> held;
   for (auto name : names)
   {
      auto ecc    = std::make_shared<OpenSSLProver>(verifierFor(KeyType::secp256k1));
      auto prover = std::make_shared<CompoundProver>();
      prover->add(ecc);
      held.push_back(ecc);
      net.add(name, prover);
   }
   net.mesh();
   const auto set = [&](const std::vector<std::size_t>& who, bool withKeys) -> ConsensusData
   {
      std::vector<Producer> producers;
      for (auto i : who)
         producers.push_back(
             Producer{AccountNumber{names[i]}, withKeys ? held[i]->get() : Claim{}});
      if (row.bft)
         return BftConsensus{producers};
      return CftConsensus{producers};
   };
   // Producers without keys
   std::vector<std::size_t> first;
   for (std::size_t i = 0; i < current; ++i)
      first.push_back(i);
   boot(net[0], set(first, false), row.service == "known");
   runFor(net.ctx, 15s);
   const auto before = net[0].chain().commit_index();
   REQUIRE(before > 5);
   for (std::size_t n = 0; n < names.size(); ++n)
      REQUIRE(net[n].chain().commit_index() + 2 >= before);

   Logged     logged;
   const auto droppedBefore = net.dropped();
   // The change
   std::vector<std::size_t> second = first;
   if (row.join)
      second = {0, current, current + 1};
   if (!keys)
      std::ranges::reverse(second);
   const ConsensusData next = set(second, keys);
   // (the verify service of the keys comes in by a change of its own,
   // before the change of the producers)
   if (row.service == "new")
      installVerify(net);
   {
      auto* block = net.getBlockContext();
      REQUIRE(block != nullptr);
      setProducers(block, next);
   }
   // Until every node's head has the change pending
   std::optional<std::size_t> leader;
   for (int i = 0; i < 100 && !leader; ++i)
   {
      runFor(net.ctx, 100ms);
      bool all = true;
      for (std::size_t n = 0; n < names.size(); ++n)
         all = all && net[n].chain().get_head_state()->nextProducers;
      if (all)
         for (std::size_t p = 0; p < names.size(); ++p)
            if (AccountNumber{names[p]} == net[0].chain().get_head_state()->info.header.producer)
               leader = p;
   }
   REQUIRE(leader.has_value());
   INFO("the change began in a block of " << names[*leader]);
   // What a node says of itself while the change is pending (GET
   // /native/admin/rs/status): both sets, each in the order of its
   // producers' numbers, as the Rust node writes them
   {
      const auto text = [&](const std::vector<std::size_t>& who)
      {
         std::vector<AccountNumber> accounts;
         for (auto i : who)
            accounts.emplace_back(names[i]);
         std::ranges::sort(accounts, {}, &AccountNumber::value);
         std::string out = row.bft ? "BFT:[" : "CFT:[";
         for (const auto& account : accounts)
            out += (out.back() == '[' ? "" : ",") + account.str();
         return out + "]";
      };
      const auto shows = rsStatus(net[0]);
      INFO(shows);
      CHECK(shows.find(std::string{"\"algorithm\":\""} + (row.bft ? "bft" : "cft") +
                       "\",\"producers\":\"" + text(first) + ", " + text(second) +
                       "\",\"peers\":") != std::string::npos);
   }
   const std::size_t watch = *leader == 0 ? 1 : 0;
   // (a producer of the next set that is neither)
   std::size_t other = names.size();
   for (auto i : second)
      if (i != watch && i != *leader && other == names.size())
         other = i;
   REQUIRE(other < names.size());
   const AccountNumber producer{names[other]};
   // What is taken, as a message that names no block, while the change
   // is pending: a signature of a producer of the next set under its
   // claim there, whichever auth state has the verify service, and one
   // of a producer of the current set under its claim there. Not a claim
   // that is in neither set for that producer, nor an account that is in
   // neither.
   const Claim       nextClaim = held[other]->get();
   const std::string during    = keys ? takes(net[watch], net[other], producer, nextClaim) : "";
   if (keys)
      CHECK(during == "taken");
   CHECK(takes(net[watch], net[watch], AccountNumber{names[watch]}, Claim{}) == "taken");
   CHECK_THAT(takes(net[watch], net[watch], producer, held[watch]->get()),
              ContainsSubstring(producer.str() + " is not an active producer at block"));
   CHECK_THAT(takes(net[watch], net[other], AccountNumber{"nobody"}, nextClaim),
              ContainsSubstring("nobody is not an active producer at block"));

   if (row.fault)
      net.cutOff(*leader);
   const auto at = net[watch].chain().commit_index();

   // The change ends, and the chain goes on after it
   bool ended = false;
   for (int i = 0; i < 180 && !ended; ++i)
   {
      runFor(net.ctx, 1s);
      ended = !net[watch].chain().get_head_state()->nextProducers &&
              net[watch].chain().commit_index() > at + 3;
   }
   const auto        unknownService = logged.count("unknown service account");
   const std::string after   = keys ? takes(net[watch], net[other], producer, nextClaim) : "";
   const bool        pending = !!net[watch].chain().get_head_state()->nextProducers;
   WARN(label << ": the change " << (ended ? "ended" : "DID NOT END in 180 s") << "; "
              << net[watch].chain().commit_index() - at << " more blocks irreversible on "
              << names[watch] << "; head " << net[watch].chain().get_head_state()->blockNum()
              << (pending ? " (change still pending)" : "")
              << "; messages dropped for an unknown service: " << unknownService
              << "; signed messages not taken, of any kind: " << net.dropped() - droppedBefore
              << "; elections begun: " << logged.count("Starting leader election"));
   REQUIRE(ended);
   // (which claims the producers have when it is over)
   const auto* head = net[watch].chain().get_head_state();
   for (auto p : second)
   {
      const auto claim = head->producers->getClaim(AccountNumber{names[p]});
      REQUIRE(claim.has_value());
      CHECK((claim->service != AccountNumber{}) == keys);
   }
   if (keys)
      CHECK(after == "taken");
   // No message was dropped for want of a verify service
   CHECK(unknownService == 0);
   // The producers of the current set alone are none when it is over:
   // what they sign under the old claim is not taken
   if (keys)
      CHECK_THAT(takes(net[watch], net[watch], AccountNumber{names[watch]}, Claim{}),
                 ContainsSubstring("is not an active producer at block"));
}

// One block is asked for a verify service and for producers with claims
// under it: the service is taken, the change of the producers is not (the
// transaction fails), and it is taken when asked for again after the
// change of the services has ended (doc/consensus/header-v2.md, L5).
TEST_CASE("producers are not moved to claims under a verify service in the block that installs it",
          "[keyed-change]")
{
   using Catch::Matchers::ContainsSubstring;
   TEST_START(logger);
   const std::vector<std::string_view>         names = {"a", "b", "c"};
   Net                                         net;
   std::vector<std::shared_ptr<OpenSSLProver>> held;
   std::vector<Producer>                       without, keyed;
   for (auto name : names)
   {
      auto ecc    = std::make_shared<OpenSSLProver>(verifierFor(KeyType::secp256k1));
      auto prover = std::make_shared<CompoundProver>();
      prover->add(ecc);
      held.push_back(ecc);
      net.add(name, prover);
      without.push_back(Producer{AccountNumber{name}, Claim{}});
      keyed.push_back(Producer{AccountNumber{name}, ecc->get()});
   }
   net.mesh();
   boot(net[0], CftConsensus{without});
   runFor(net.ctx, 15s);
   REQUIRE(net[0].chain().commit_index() > 5);

   const auto service   = verifierFor(KeyType::secp256k1);
   BlockNum   changedAt = 0;
   {
      auto* block = net.getBlockContext();
      REQUIRE(block != nullptr);
      changedAt = block->current.header.blockNum;
      setVerify(block, service.str(), "VerifyK1.wasm");
      CHECK_THROWS_WITH(setProducers(block, CftConsensus{keyed}),
                        ContainsSubstring(consensusChange::claimWithoutService));
   }
   REQUIRE(waitFor(net, 60,
                   [&]
                   {
                      return std::ranges::all_of(
                          net.nodes,
                          [&](auto& n)
                          {
                             const auto* head = n->node.chain().get_head_state();
                             return head->blockNum() > changedAt && !head->nextProducers &&
                                    hasService(head, service);
                          });
                   }));
   // The producers have no keys still; the block announced the service,
   // and the producers as they were.
   CHECK(net[0].chain().get_head_state()->producers->getClaim(AccountNumber{"a"}) ==
         std::optional{Claim{}});
   {
      const auto header = headerOf(net[0], changedAt);
      REQUIRE(header.newConsensus.has_value());
      CHECK(header.newConsensus->data == ConsensusData{CftConsensus{without}});
      REQUIRE(header.newConsensus->services.size() == 1);
      CHECK(header.newConsensus->services[0].codeNum == service);
   }
   // Asked for again, it is taken
   {
      auto* block = net.getBlockContext();
      REQUIRE(block != nullptr);
      setProducers(block, CftConsensus{keyed});
   }
   REQUIRE(waitFor(net, 120,
                   [&]
                   {
                      return std::ranges::all_of(
                          net.nodes,
                          [&](auto& n)
                          {
                             const auto* head = n->node.chain().get_head_state();
                             return !head->nextProducers &&
                                    head->producers->getClaim(AccountNumber{"a"}) ==
                                        std::optional{held[0]->get()};
                          });
                   }));
   CHECK(goesOn(net));
}

// Producers with keys from the chain's first block, three under CFT and
// four under BFT. The node that boots makes block 2 alone; from there
// nothing is irreversible without what the others sign under their keys,
// and the verify service of those keys is in the next set's auth state
// alone until the first change ends. Then the producer that made the
// head is cut off: the others elect (CFT) or change view (BFT) with
// messages that name no block, signed under keys, and the chain goes on.
TEST_CASE("producers with keys from the first block", "[keyed-change][keyed-boot]")
{
   TEST_START(logger);
   const bool bft = GENERATE(false, true);
   INFO((bft ? "BFT" : "CFT"));
   const std::vector<std::string_view> names =
       bft ? std::vector<std::string_view>{"a", "b", "c", "d"}
           : std::vector<std::string_view>{"a", "b", "c"};
   Net                                         net;
   std::vector<std::shared_ptr<OpenSSLProver>> held;
   std::vector<Producer>                       producers;
   for (auto name : names)
   {
      auto ecc    = std::make_shared<OpenSSLProver>(verifierFor(KeyType::secp256k1));
      auto prover = std::make_shared<CompoundProver>();
      prover->add(ecc);
      held.push_back(ecc);
      net.add(name, prover);
      producers.push_back(Producer{AccountNumber{name}, ecc->get()});
   }
   net.mesh();
   Logged logged;
   boot(net[0],
        bft ? ConsensusData{BftConsensus{producers}} : ConsensusData{CftConsensus{producers}},
        true);
   runFor(net.ctx, 20s);
   const auto before = net[0].chain().commit_index();
   REQUIRE(before > 5);
   for (std::size_t n = 0; n < names.size(); ++n)
   {
      REQUIRE(net[n].chain().commit_index() + 2 >= before);
      const auto* head = net[n].chain().get_head_state();
      REQUIRE(!head->nextProducers);
      for (std::size_t p = 0; p < names.size(); ++p)
         REQUIRE(head->producers->getClaim(AccountNumber{names[p]}) ==
                 std::optional{held[p]->get()});
   }
   CHECK(held[0]->get().service != AccountNumber{});

   // The producer that made the head is cut off
   std::optional<std::size_t> leader;
   for (std::size_t p = 0; p < names.size(); ++p)
      if (AccountNumber{names[p]} == net[0].chain().get_head_state()->info.header.producer)
         leader = p;
   REQUIRE(leader.has_value());
   INFO("the head is a block of " << names[*leader]);
   const std::size_t watch = *leader == 0 ? 1 : 0;
   const auto        at    = net[watch].chain().commit_index();
   net.cutOff(*leader);
   bool went = false;
   for (int i = 0; i < 180 && !went; ++i)
   {
      runFor(net.ctx, 1s);
      went = net[watch].chain().commit_index() > at + 5 &&
             net[watch].chain().get_head_state()->info.header.producer !=
                 AccountNumber{names[*leader]};
   }
   const auto unknownService = logged.count("unknown service account");
   WARN((bft ? "BFT" : "CFT") << ", keys from the first block: " << before
                              << " blocks irreversible after 20 s; with " << names[*leader]
                              << " cut off the chain "
                              << (went ? "goes on" : "DOES NOT GO ON in 180 s") << ", "
                              << net[watch].chain().commit_index() - at
                              << " more blocks irreversible on " << names[watch]
                              << "; messages dropped for an unknown service: " << unknownService
                              << "; signed messages not taken, of any kind: " << net.dropped());
   REQUIRE(went);
   // No message was dropped for want of a verify service
   CHECK(unknownService == 0);
   // The others agree
   for (std::size_t n = 0; n < names.size(); ++n)
      if (n != *leader)
         CHECK(net[n].chain().commit_index() + 2 >= net[watch].chain().commit_index());
}
