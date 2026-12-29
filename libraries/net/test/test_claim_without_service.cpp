// A claim that names no service has exactly the empty proof
// (doc/consensus/header-v2.md, section 4, L4), where a node holds a proof
// to a claim. The cases of doc/consensus/vectors/claim-without-service.json.
//
// The producers of these chains have no key: each has the claim
// {service 0, no bytes} in the producers' set, and what it signs carries
// the empty proof. Before the rule the check returned for such a claim
// before it looked at the proof, so any bytes were taken as its proof; a
// block's signature and a BlockConfirm are in no hash, so anyone handing
// a block on could put bytes there.
//
// A commit to a delta set has its cases in test_delta_attest.cpp, where a
// block with commits is made. A state signature of a snapshot has its
// cases in test_snapshot_tools.cpp, where the tool that loads a snapshot
// file is run.

#include <psibase/bft.hpp>

#include <psibase/BlockContext.hpp>
#include <psibase/log.hpp>
#include <psibase/mock_routing.hpp>
#include <psibase/mock_timer.hpp>
#include <psibase/node.hpp>

#include <boost/asio/io_context.hpp>

#include <fstream>
#include <map>
#include <rapidjson/document.h>

#include <catch2/catch_all.hpp>

#include "test_util.hpp"

using namespace psibase::net;
using namespace psibase;
using namespace psibase::test;
using namespace std::literals::chrono_literals;

using node_type = node<null_link, mock_routing, bft_consensus, ForkDb>;

namespace
{
   rapidjson::Document loadVectors()
   {
      std::ifstream in{PSIBASE_CLAIM_WITHOUT_SERVICE_VECTORS, std::ios::binary};
      REQUIRE(in.good());
      std::string text{std::istreambuf_iterator<char>{in}, std::istreambuf_iterator<char>{}};
      rapidjson::Document doc;
      doc.Parse(text.data(), text.size());
      REQUIRE(!doc.HasParseError());
      return doc;
   }
   std::vector<char> unhex(const rapidjson::Value& v)
   {
      std::string_view text{v.GetString(), v.GetStringLength()};
      auto             nibble = [](char ch) -> unsigned
      { return ch <= '9' ? ch - '0' : (ch | 0x20) - 'a' + 10; };
      std::vector<char> result;
      for (std::size_t i = 0; i + 1 < text.size(); i += 2)
         result.push_back(static_cast<char>(nibble(text[i]) * 16 + nibble(text[i + 1])));
      return result;
   }

   constexpr std::string_view blockSignature = "a block's signature";
   constexpr std::string_view deltaCommit    = "a commit to a delta set";
   constexpr std::string_view signedMessage =
       "a signed message (prepare, commit, view change) and a signature in a BlockConfirm";
   constexpr std::string_view stateSignature = "a state signature of a snapshot";
   constexpr std::string_view trxClaim       = "a transaction's claim";

   struct Case
   {
      std::vector<char> proof;
      bool              accepted;
   };
   std::vector<Case> casesOf(const rapidjson::Document& doc, std::string_view where)
   {
      std::vector<Case> result;
      for (const auto& c : doc["cases"].GetArray())
      {
         if (std::string_view{c["where"].GetString()} != where)
            continue;
         std::string_view outcome{c["outcome"].GetString()};
         REQUIRE((outcome == "accepted" || outcome == "refused"));
         result.push_back({unhex(c["proof"]), outcome == "accepted"});
      }
      return result;
   }

   TestBlock withSignature(const TestBlock& block, const std::vector<char>& signature)
   {
      SignedBlock copy = block.block.block->unpack();
      copy.signature   = signature;
      return TestBlock{BlockMessage{copy}, block.state};
   }

   // A node that is not a producer, at view 4, which is b's; and b's block
   // on the node's head. No producer has a key.
   struct OneBlock
   {
      SingleNode<node_type>    node{std::vector<std::string_view>{"b", "c", "d", "e"}};
      Checksum256              root;
      std::optional<TestBlock> block;
      OneBlock()
      {
         auto head = node.headState();
         root      = head.first->blockId();
         for (auto producer : {"b", "c", "d"})
            node.send(makeViewChange(producer, 4));
         block = makeBlock(head, "b", 4);
      }
      auto& chain() { return node.nodes[0].chain(); }
   };
}  // namespace

TEST_CASE("claim without service: the vectors are of the claim a producer without a key has",
          "[bft][no-service]")
{
   auto doc = loadVectors();
   CHECK(psio::to_pssz(Claim{}) == unhex(doc["claim"]));
   CHECK(std::string_view{doc["why"].GetString()} == noServiceProof);
   std::map<std::string_view, std::pair<int, int>> count;  // accepted, refused
   for (const auto& c : doc["cases"].GetArray())
   {
      auto& n = count[std::string_view{c["where"].GetString()}];
      ++(std::string_view{c["outcome"].GetString()} == "accepted" ? n.first : n.second);
   }
   CHECK(count.size() == 5);
   CHECK(count[blockSignature] == std::pair{1, 2});
   CHECK(count[deltaCommit] == std::pair{1, 1});
   CHECK(count[signedMessage] == std::pair{1, 1});
   CHECK(count[stateSignature] == std::pair{1, 2});
   // Not new with the rule: refused whatever the proof
   CHECK(count[trxClaim] == std::pair{0, 2});
   // What such a producer's node signs a state with, as a snapshot of its
   // chain holds it
   CHECK(psio::to_pssz(snapshot::StateSignature{AccountNumber{"prod"}, Claim{}, {}}) ==
         unhex(doc["stateSignature"]));
}

// A block of a producer without a key, with bytes where its signature is.
// The signature is in no hash: the block's id is the same, and before the
// rule the node took the block and held and sent on those bytes.
TEST_CASE("claim without service: a block of a producer without a key has the empty signature",
          "[bft][no-service]")
{
   using Catch::Matchers::ContainsSubstring;
   auto       doc   = loadVectors();
   const auto cases = casesOf(doc, blockSignature);
   REQUIRE(cases.size() == 3);
   auto index = GENERATE(range(std::size_t(0), std::size_t(3)));
   TEST_START(logger);
   const auto& c = cases[index];
   INFO("proof of " << c.proof.size() << " bytes");
   OneBlock   f;
   auto&      node   = f.node;
   const auto id     = f.block->id();
   auto       signed_ = withSignature(*f.block, c.proof);
   // The signature is no part of the id
   REQUIRE(signed_.id() == id);
   REQUIRE(f.block->block.block->signature().unpack().empty());
   REQUIRE(signed_.block.block->signature().unpack() == c.proof);
   if (c.accepted)
   {
      CHECK(c.proof.empty());
      node.send(signed_);
      CHECK(node.head().blockId == id);
   }
   else
   {
      CHECK(!c.proof.empty());
      // The block is its packing; what is refused is its signature
      CHECK(isExactPssz(signed_.block.block));
      CHECK_THROWS_WITH(f.chain().insert(signed_.block.block),
                        ContainsSubstring(std::string(noServiceProof)));
      CHECK_THROWS_WITH(node.send(signed_), ContainsSubstring(std::string(noServiceProof)));
      CHECK(node.head().blockId == f.root);
      // The node holds nothing of it
      CHECK(!f.chain().get(id));
      CHECK(!f.chain().get_state(id));
      // The block as it was made, coming afterwards, is taken, and the
      // node holds it with the empty signature
      node.send(*f.block);
      CHECK(node.head().blockId == id);
      auto held = f.chain().get(id);
      REQUIRE(!!held);
      CHECK((*held)->signature().unpack().empty());
   }
}

// A signed message's signature (routing_base::verify_signature) and each
// signature in a BlockConfirm (bft's verify of a list of confirmations)
// are held to the producer's claim by ForkDb::verify. The mock network of
// these tests hands a signed message to the node without that check, so
// the function is called here as the network calls it; the BlockConfirm
// is given to the node in a block.
TEST_CASE("claim without service: a message's signature and a signature in a BlockConfirm",
          "[bft][no-service]")
{
   using Catch::Matchers::ContainsSubstring;
   auto       doc   = loadVectors();
   const auto cases = casesOf(doc, signedMessage);
   REQUIRE(cases.size() == 2);
   auto index = GENERATE(range(std::size_t(0), std::size_t(2)));
   TEST_START(logger);
   const auto& c = cases[index];
   INFO("proof of " << c.proof.size() << " bytes");
   SingleNode<node_type> node({"a", "b", "c", "d"});
   auto&                 chain = node.nodes[0].chain();

   auto root   = node.headState();
   auto block1 = makeBlock(root, "b", 5);
   node.send(makeViewChange("b", 5));
   node.send(makeViewChange("c", 5));
   node.send(block1);
   REQUIRE(node.head().blockId == block1.id());
   const auto num    = block1.info().header.blockNum;
   const auto before = chain.commit_index();
   REQUIRE(before < num);

   // The message a producer signs, as the network checks it
   {
      auto              commit = makeCommit(block1, "b");
      std::vector<char> data{static_cast<char>(CommitMessage::type)};
      data.insert(data.end(), commit.data.data(), commit.data.data() + commit.data.size());
      const Claim claim = commit.data->signer().unpack();
      REQUIRE(claim == Claim{});
      if (c.accepted)
      {
         CHECK_NOTHROW(
             chain.verifyAtHead(std::span<const char>{data}, scriptProducer("b"), claim, c.proof));
         CHECK_NOTHROW(
             chain.verify(block1.id(), std::span<char>{data}, scriptProducer("b"), claim, c.proof));
      }
      else
      {
         CHECK_THROWS_WITH(
             chain.verifyAtHead(std::span<const char>{data}, scriptProducer("b"), claim, c.proof),
             ContainsSubstring(std::string(noServiceProof)));
         CHECK_THROWS_WITH(
             chain.verify(block1.id(), std::span<char>{data}, scriptProducer("b"), claim, c.proof),
             ContainsSubstring(std::string(noServiceProof)));
      }
   }

   // A block that carries the commits of b, c and d for block1, the one
   // of c signed with the case's proof
   std::vector<ProducerConfirm> confirms{{scriptProducer("b"), {}},
                                         {scriptProducer("c"), c.proof},
                                         {scriptProducer("d"), {}}};
   auto block2 = makeBlock(block1, "b", 5, BlockConfirm{num, confirms, std::nullopt});
   if (c.accepted)
   {
      node.send(block2);
      CHECK(chain.commit_index() == num);
      CHECK(node.head().blockId == block2.id());
   }
   else
   {
      // The confirm does not hold, for the rule's reason. The block is
      // taken without it (gofractally/psibase#2504; until that rule the
      // block was refused with the same words): nothing is irreversible
      // by it, and the copy the node holds has no data.
      Logged log;
      CHECK_NOTHROW(node.send(block2));
      const std::string notUsed = "the consensus data of block " + std::to_string(num + 1) +
                                  " does not verify and is not used: ";
      CHECK(std::ranges::count_if(log.backend->lines,
                                  [&](const std::string& line)
                                  {
                                     const auto at = line.find(notUsed);
                                     return at != std::string::npos &&
                                            line.find(noServiceProof, at) != std::string::npos;
                                  }) == 1);
      CHECK(log.count(notUsed) == 1);
      CHECK(chain.commit_index() == before);
      REQUIRE(chain.get_state(block2.id()) != nullptr);
      CHECK(node.head().blockId == block2.id());
      const auto held = chain.get(block2.id());
      REQUIRE(held.has_value());
      CHECK(!(*held)->auxConsensusData());
   }
}

// Not new with the rule: a transaction's claim is checked by calling the
// service it names, and a claim that names none is refused whatever its
// proof, the empty one too.
TEST_CASE("claim without service: a transaction's claim that names no service is refused",
          "[bft][no-service]")
{
   auto       doc   = loadVectors();
   const auto cases = casesOf(doc, trxClaim);
   REQUIRE(cases.size() == 2);
   TEST_START(logger);
   OneBlock f;
   auto&    system = *f.node.nodes.nodes[0]->system;
   auto*    head   = f.chain().get_head_state();
   for (const auto& c : cases)
   {
      INFO("proof of " << c.proof.size() << " bytes");
      CHECK(!c.accepted);
      Transaction t;
      t.actions.push_back(Action{.sender = AccountNumber{"alice"}, .service = AccountNumber{"alice"}});
      t.claims.push_back(Claim{});
      // (it names the head, which the record holds: a transaction that
      // names no block of the chain is refused before its claims are read)
      t.tapos.refBlockIndex = static_cast<std::uint8_t>(head->info.header.blockNum & 0x7f);
      SignedTransaction trx{psio::shared_pssz<Transaction>{t}, {c.proof}};
      BlockContext      bc{system, head->revision};
      bc.start(blockTimeFrom(head->info.header.time + 1s));
      TransactionTrace trace;
      std::string      said;
      try
      {
         bc.verifyProof(trx, trace, 0, std::nullopt, nullptr, Checksum256{});
         FAIL("the proof was taken");
      }
      catch (std::exception& e)
      {
         said = e.what();
      }
      INFO(said);
      // Another refusal than L4's: the claim names no code to ask
      // (doc/consensus/claims-build.md, H.7: V1)
      CHECK(said == "a transaction's claim names no code");
   }
}
