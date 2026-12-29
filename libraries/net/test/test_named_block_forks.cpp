// One transaction on two forks that differ at the block it names
// (doc/consensus/claims.md: what a key signs is the id of the named block
// and the transaction's id).
//
// The chain has the verify service from its first block. Two blocks of
// one number stand on the same parent, so the slot of that number holds
// another id on each fork. A transaction names that number and its key
// signs for the id the first fork has there. In a block on the first
// fork it is taken; in a block on the second, the same bytes with the
// same proof are refused, and the block with them. The control: the same
// transaction, its key having signed for the second fork's id, is taken
// there. So the one thing that decides is the id in the named slot.

#include <psibase/BlockContext.hpp>
#include <psibase/OpenSSLProver.hpp>
#include <psibase/bft.hpp>
#include <psibase/claims.hpp>
#include <psibase/log.hpp>
#include <psibase/mock_routing.hpp>
#include <psibase/mock_timer.hpp>
#include <psibase/node.hpp>
#include <psibase/verifier.hpp>

#include <boost/asio/io_context.hpp>

#include <catch2/catch_all.hpp>

#include "test_util.hpp"

#include <string>
#include <vector>

using namespace psibase;
using namespace psibase::net;
using namespace psibase::test;
using namespace std::literals::chrono_literals;

namespace
{
   using node_type = node<null_link, mock_routing, bft_consensus, ForkDb>;

   // SingleNode, on a chain that has the verify services
   struct KeyedNode : private ScriptedProducers
   {
      KeyedNode()
      {
         nodes.add(makeAccounts({"a", "main"}));
         nodes.partition(NetworkPartition::all());
         BftConsensus consensus;
         for (auto account : makeAccounts({"a", "b", "c", "d"}))
            consensus.producers.push_back({account});
         boot(nodes[0], ConsensusData{consensus}, true);
         runFor(ctx, 1s);
      }
      boost::asio::io_context ctx;
      NodeSet<node_type>      nodes{ctx};

      void send(auto&& message)
      {
         nodes[1].sendto(nodes[0].producer_name(), message);
         ctx.restart();
         ctx.poll();
      }
      void  send(TestBlock& message) { send(message.block); }
      auto  head() { return nodes[0].chain().get_head_state()->info; }
      auto  headState() { return nodes.nodes[0]->head(); }
      auto& chain() { return nodes[0].chain(); }
      auto& system() { return *nodes.nodes[0]->system; }
   };

   // A block on `prev` that holds `trx`
   TestBlock blockWith(const TestBlock&         prev,
                       std::string_view         producer,
                       TermNum                  view,
                       const SignedTransaction& trx)
   {
      BlockArg arg{prev};
      return makeBlock(arg.info, arg.state, producer, view, {trx}, arg.info.header.commitNum);
   }
}  // namespace

//          --- A --- (T signed for A)
// root
//          --- B --- (T signed for A: refused) / (T signed for B)
TEST_CASE("a transaction is taken only on the fork that has the block it was signed for",
          "[bft][named-block]")
{
   TEST_START(logger);
   KeyedNode node;

   auto root  = node.headState();
   auto fork1 = makeBlock(root, "b", 5);
   auto fork2 = makeBlock(root, "c", 6);
   REQUIRE(fork1.info().header.blockNum == fork2.info().header.blockNum);
   REQUIRE(fork1.id() != fork2.id());
   const BlockNum named = fork1.info().header.blockNum;
   REQUIRE(named >= firstBlock);

   OpenSSLProver key{verifierFor(KeyType::secp256k1)};
   const Claim   claim = claimOf(key.key());

   Transaction t;
   t.tapos.expiration    = std::chrono::time_point_cast<Seconds>(fork1.info().header.time) + 60s;
   t.tapos.refBlockIndex = static_cast<std::uint8_t>(named & 0x7f);
   t.claims.push_back(claim);
   // The budget for its proof: one check of a signature, in the default
   // pair (this chain keeps none of its own). The door of a block
   // refuses a transaction whose budget is under the setup of its claims
   // before it runs any of them, whatever its key signed.
   const std::vector<std::uint64_t> needs{claim_gas::signatureCheck};
   const auto                       budget = claim_gas::budget(claim_gas::defaultPair, needs);
   REQUIRE(budget.has_value());
   t.tapos.claimBudget = *budget;
   const psio::shared_pssz<Transaction> packed{t};
   const auto                           id = sha256(packed.data(), packed.size());

   // The key signs the 86 bytes whose hash the verify service is handed
   const auto signedFor = [&](const Checksum256& blockId)
   {
      const auto bytes = signedHashPreimage(blockId, id);
      return SignedTransaction{packed, {key.prove(bytes, claim)}};
   };
   const auto for1 = signedFor(fork1.id());
   const auto for2 = signedFor(fork2.id());
   // One transaction, one id; the proofs alone differ
   REQUIRE(for1.transaction.size() == for2.transaction.size());
   REQUIRE(sha256(for2.transaction.data(), for2.transaction.size()) == id);
   REQUIRE(for1.proofs != for2.proofs);

   // What the proof check says in the state after block `at`
   const auto proofAt = [&](const Checksum256& at, const SignedTransaction& trx) -> std::string
   {
      auto* state = node.chain().get_state(at);
      REQUIRE(state != nullptr);
      REQUIRE(!!state->revision);
      BlockContext bc{node.system(), state->revision};
      bc.start(blockTimeFrom(state->info.header.time + 1s));
      TransactionTrace trace;
      try
      {
         bc.verifyProof(trx, trace, 0, std::nullopt, nullptr, Checksum256{});
      }
      catch (std::exception& e)
      {
         return e.what();
      }
      return "taken";
   };

   // The first fork, and on it the transaction signed for its block
   node.send(makeViewChange("b", 5));
   node.send(makeViewChange("c", 5));
   node.send(fork1);
   REQUIRE(node.head().blockId == fork1.id());
   CHECK(proofAt(fork1.id(), for1) == "taken");
   CHECK(proofAt(fork1.id(), for2) != "taken");
   auto on1 = blockWith(fork1, "b", 5, for1);
   node.send(on1);
   CHECK(node.head().blockId == on1.id());

   // The second fork: the same bytes and proof are refused there, and
   // the block that holds them is not taken
   node.send(makeViewChange("b", 6));
   node.send(makeViewChange("c", 6));
   node.send(fork2);
   REQUIRE(node.head().blockId == fork2.id());
   const auto refused = proofAt(fork2.id(), for1);
   INFO(refused);
   CHECK(refused != "taken");
   // The slot is there: the refusal is the key's, not the record's
   CHECK(refused != namesNoBlock);
   auto on2 = blockWith(fork2, "c", 6, for1);
   node.send(on2);
   CHECK(node.head().blockId == fork2.id());

   // The control: signed for the second fork's block it is taken there
   CHECK(proofAt(fork2.id(), for2) == "taken");
   auto on2b = blockWith(fork2, "c", 6, for2);
   REQUIRE(on2b.id() != on2.id());
   node.send(on2b);
   CHECK(node.head().blockId == on2b.id());

   // A slot no block of this chain has written
   {
      Transaction other    = t;
      other.tapos.refBlockIndex = 100;
      REQUIRE(named < 100);
      const psio::shared_pssz<Transaction> otherPacked{other};
      const auto otherId = sha256(otherPacked.data(), otherPacked.size());
      const auto bytes   = signedHashPreimage(fork2.id(), otherId);
      const SignedTransaction trx{otherPacked, {key.prove(bytes, claim)}};
      CHECK(proofAt(fork2.id(), trx) == namesNoBlock);
   }
}
