// The two messages between producers that attest a delta set
// (doc/consensus/delta-set-attestation.md, sections 3 and 9): `messages`
// of doc/consensus/vectors/delta-attest.json, which the Rust node makes
// (rust/node/psinode-net/tests/delta_attest_vectors.rs), and nodes that
// send and take them (the cases tagged [node]).
//
// And the rules a node holds a block to as it applies it (section 9, "The
// rules, as a block is applied"), on a node: the rows of a chain's first
// blocks (`freshChain` of vectors/delta-attest-rules.json), and blocks
// with commits and a reveal that a node is given. The rules themselves
// are held to the 71 cases of that file by DeltaAttestRulesTests.

#include <psibase/bft.hpp>
#include <psibase/cft.hpp>

#include <psibase/OpenSSLProver.hpp>
#include <psibase/deltaAttest.hpp>
#include <psibase/log.hpp>
#include <psibase/message_serializer.hpp>
#include <psibase/mock_routing.hpp>
#include <psibase/mock_timer.hpp>
#include <psibase/node.hpp>
#include <psibase/verifier.hpp>

#include <boost/asio/io_context.hpp>

#include <rapidjson/document.h>

#include <fstream>
#include <map>

#include <catch2/catch_all.hpp>

#include "test_util.hpp"

using namespace psibase::net;
using namespace psibase;
using namespace psibase::test;
using namespace std::literals::chrono_literals;

namespace
{
   rapidjson::Document load(const char* path)
   {
      std::ifstream in{path, std::ios::binary};
      REQUIRE(in.good());
      std::string text{std::istreambuf_iterator<char>{in}, std::istreambuf_iterator<char>{}};
      rapidjson::Document doc;
      doc.Parse(text.data(), text.size());
      REQUIRE(!doc.HasParseError());
      return doc;
   }
   rapidjson::Document loadVectors()
   {
      return load(PSIBASE_DELTA_ATTEST_VECTORS);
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

   Checksum256 checksum(const rapidjson::Value& v)
   {
      auto        bytes = unhex(v);
      Checksum256 result;
      REQUIRE(bytes.size() == result.size());
      std::memcpy(result.data(), bytes.data(), result.size());
      return result;
   }

   template <typename Msg>
   std::vector<char> frame(const Msg& msg)
   {
      return message_serializer<int>::serialize_unsigned_message(msg);
   }

   template <typename Msg>
   Msg unframe(const std::vector<char>& bytes)
   {
      REQUIRE(!bytes.empty());
      REQUIRE(static_cast<unsigned>(bytes[0]) == Msg::type);
      auto body = std::span<const char>{bytes}.subspan(1);
      REQUIRE(psio::validate_pssz<Msg>(body).ok());
      return psio::from_pssz<Msg>(body);
   }

   using cft_node = node<null_link, mock_routing, cft_consensus, ForkDb>;
   using bft_node = node<null_link, mock_routing, bft_consensus, ForkDb>;

   // The rows of attesting delta sets that a state has
   struct AttestRows
   {
      std::vector<DeltaCommitRow>   commits;
      std::optional<DeltaAttestRow> attest;
      friend bool                   operator==(const AttestRows&, const AttestRows&) = default;
   };
   AttestRows rowsAt(std::pair<const BlockHeaderState*, SystemContext*> at)
   {
      Database                  db(at.second->sharedDatabase, at.first->revision);
      auto                      session = db.startRead();
      deltaAttest::DatabaseRows rows{db};
      AttestRows                result;
      result.commits = deltaAttest::commits(rows);
      if (deltaAttest::hasState(rows))
         result.attest = deltaAttest::state(rows);
      return result;
   }

   std::optional<DeltaSetRef> setRef(const rapidjson::Value& v)
   {
      if (v.IsNull())
         return std::nullopt;
      return DeltaSetRef{.through = v["through"].GetUint(), .id = checksum(v["id"])};
   }
   // The rows of an `after` of delta-attest-rules.json
   AttestRows rowsOf(const rapidjson::Value& v)
   {
      AttestRows result;
      for (const auto& c : v["commits"].GetArray())
         result.commits.push_back(
             DeltaCommitRow{.producer = AccountNumber{std::string_view{c["producer"].GetString()}},
                            .through  = c["through"].GetUint(),
                            .commit   = checksum(c["commit"])});
      if (const auto& row = v["attest"]; !row.IsNull())
      {
         result.attest.emplace();
         result.attest->revealed   = setRef(row["revealed"]);
         result.attest->revealedAt = row["revealedAt"].GetUint();
         result.attest->attested   = setRef(row["attested"]);
         result.attest->attestedAt = row["attestedAt"].GetUint();
         for (const auto& range : row["changes"].GetArray())
            result.attest->changes.push_back({range[0].GetUint(), range[1].GetUint()});
      }
      return result;
   }

   // A node that is given the blocks of a chain whose one producer is
   // "p". The node is not "p": it makes no block after the first, and
   // every other block is made here by hand and sent to it.
   struct Follower
   {
      Follower()
      {
         nodes.add(makeAccounts({"x", "main"}));
         nodes.partition(NetworkPartition::all());
         boot<CftConsensus>(nodes[0], makeAccounts({"p"}));
         runFor(ctx, 1s);
      }
      boost::asio::io_context ctx;
      NodeSet<cft_node>       nodes{ctx};

      auto     at() { return nodes.nodes[0]->head(); }
      auto     headId() { return nodes[0].chain().get_head_state()->blockId(); }
      BlockNum headNum() { return nodes[0].chain().get_head_state()->blockNum(); }
      // The next block of "p" on the node's head, with these commits and
      // this reveal. With one producer a block's commitNum is its own
      // number: the block says of itself that it is irreversible, and
      // one that the node then refuses ends in a consensus failure (seen
      // here as an exception out of the node that is no std::exception),
      // which is no use to a test of what is refused. `ownWord` false:
      // the header names the block before as the irreversible one, which
      // no block of one producer does; the node runs such a block as any
      // other and refuses it at the end for its id, if for nothing
      // before.
      TestBlock next(std::optional<std::vector<DeltaCommit>> commits = {},
                     std::optional<DeltaSetRef>              reveal  = {},
                     bool                                    ownWord = true)
      {
         BlockArg prev{at()};
         auto     plain = makeBlock(prev.info, prev.state, "p", 1, {},
                                    prev.info.header.blockNum + (ownWord ? 1 : 0));
         SignedBlock copy           = plain.block.block->unpack();
         copy.block.deltaCommits    = std::move(commits);
         copy.block.header.deltaSet = reveal;
         copy.block.header.trxHash =
             BlockHashes::trxHashOf(copy.block.executionHash(), copy.block.proofHash);
         return TestBlock{BlockMessage{copy}, plain.state};
      }
      void send(const TestBlock& block)
      {
         nodes[1].sendto(nodes[0].producer_name(), block.block);
         ctx.restart();
         ctx.poll();
      }
      // `count` plain blocks
      void grow(int count)
      {
         for (int i = 0; i < count; ++i)
         {
            auto block = next();
            send(block);
            REQUIRE(headId() == block.id());
         }
      }
   };

   // The commit of "p" to the set `id` at `through`. The producers of
   // these chains have a claim that names no service: the proof is empty.
   DeltaCommit commitOf(std::string_view producer, BlockNum through, const Checksum256& id)
   {
      AccountNumber name{producer};
      return DeltaCommit{.producer = name,
                         .through  = through,
                         .commit   = deltaCommitHash(id, name, through),
                         .proof    = {}};
   }

   // What the blocks of a node's chain, from `from` to its head, have of
   // attesting delta sets
   struct ChainAttest
   {
      std::vector<std::pair<BlockNum, DeltaCommit>> commits;
      std::vector<std::pair<BlockNum, DeltaSetRef>> reveals;
      std::map<BlockNum, AccountNumber>             producers;
   };
   ChainAttest attestOf(cft_node& node, BlockNum from)
   {
      ChainAttest result;
      const auto  head = node.chain().get_head_state()->blockNum();
      for (BlockNum num = from; num <= head; ++num)
      {
         auto found = node.chain().get_block_by_num(num);
         REQUIRE(found.has_value());
         const SignedBlock block = found->unpack();
         REQUIRE(block.block.header.blockNum == num);
         result.producers[num] = block.block.header.producer;
         if (block.block.deltaCommits)
         {
            // (a list that is there holds something)
            CHECK(!block.block.deltaCommits->empty());
            for (const auto& commit : *block.block.deltaCommits)
               result.commits.emplace_back(num, commit);
         }
         if (block.block.header.deltaSet)
            result.reveals.emplace_back(num, *block.block.header.deltaSet);
      }
      return result;
   }

   // The lowest of what the nodes say is irreversible: a checkpoint every
   // leader's next block can take a commit to
   template <typename Node>
   BlockNum irreversibleOnAll(NodeSet<Node>& nodes)
   {
      BlockNum result = std::numeric_limits<BlockNum>::max();
      for (auto& n : nodes.nodes)
         result = std::min(result, n->node.chain().commit_index());
      return result;
   }

   // Runs until every node says the set at `through`, or a later one, is
   // attested; false if `limit` passes first
   template <typename Node>
   bool waitAttested(boost::asio::io_context& ctx,
                     NodeSet<Node>&           nodes,
                     BlockNum                 through,
                     std::chrono::seconds     limit)
   {
      auto all = [&]
      {
         return std::ranges::all_of(nodes.nodes, [&](auto& n)
                                    {
                                       const auto& attested = n->node.delta_set_attested();
                                       return attested && attested->second.through >= through;
                                    });
      };
      for (std::chrono::milliseconds waited{0}; waited < limit; waited += 500ms)
      {
         if (all())
            return true;
         runFor(ctx, 500ms);
      }
      return all();
   }

   // Rule L1 (doc/consensus/delta-set-attestation.md): the record a node
   // has of the block `revealedAt`, which revealed `ref`, when it has its
   // proof. The headers are of the blocks from the revealing one to the
   // proven one, each the bytes its block's id is the hash of, each
   // building on the one before.
   template <typename Node>
   DeltaRevealRecord provenReveal(Node& node, BlockNum revealedAt, const DeltaSetRef& ref)
   {
      auto&      chain = node.chain();
      const auto bytes = chain.lightRecord(DbId::deltaReveal, revealedAt);
      REQUIRE(bytes.has_value());
      REQUIRE(psio::validate_strict<DeltaRevealRecord>(psio::pssz{}, *bytes).ok());
      auto record = psio::from_pssz<DeltaRevealRecord>(*bytes);
      CHECK(record.reveal == revealedAt);
      CHECK(record.through == ref.through);
      CHECK(record.id == ref.id);
      REQUIRE(record.proofKind != DeltaRevealRecord::none);
      REQUIRE(!record.headers.empty());
      CHECK(record.headers.size() <= ProducerChangeRecord::maxFinalityDistance + 1);
      std::optional<BlockInfo> before;
      for (const auto& header : record.headers)
      {
         const auto info = ForkDb::readLightHeader(header);
         const auto num  = before ? before->header.blockNum + 1 : revealedAt;
         CHECK(info.header.blockNum == num);
         CHECK(info.blockId == chain.get_block_id(num));
         if (before)
            CHECK(info.header.previous == before->blockId);
         else
            CHECK(info.header.deltaSet == std::optional{ref});
         before = info;
      }
      CHECK(chain.lightRecordErrors() == 0);
      return record;
   }
}  // namespace

TEST_CASE("delta attest: DeltaCommitMessage, the vector", "[delta-attest]")
{
   auto        doc    = loadVectors();
   const auto  bytes  = unhex(doc["messages"]["deltaCommit"]);
   const auto  packed = unhex(doc["commit"]["packed"]);
   const auto  commit = psio::from_pssz<DeltaCommit>(std::span<const char>{packed});
   const auto& c      = doc["commit"];

   CHECK(DeltaCommitMessage::type == 48);
   // The type, then the PSSZ of {commit}
   CHECK(frame(DeltaCommitMessage{commit}) == bytes);
   auto msg = unframe<DeltaCommitMessage>(bytes);
   CHECK(msg.commit == commit);
   CHECK(msg.commit.producer == AccountNumber{c["producer"].GetString()});
   CHECK(msg.commit.through == c["through"].GetUint());
   CHECK(msg.commit.commit == checksum(c["hash"]));
   CHECK(msg.commit.proof == unhex(c["proof"]));
   CHECK(frame(msg) == bytes);
   // The frame ends with the commit as a block carries it
   REQUIRE(bytes.size() > packed.size());
   CHECK(std::equal(packed.begin(), packed.end(), bytes.end() - packed.size()));
   // As it is logged
   CHECK(msg.to_string() == std::string("delta commit: producer=") + c["producer"].GetString() +
                                " through=" + std::to_string(c["through"].GetUint()) +
                                " commit=" + loggers::to_string(checksum(c["hash"])));
}

TEST_CASE("delta attest: DeltaRevealMessage, the vector", "[delta-attest]")
{
   auto        doc   = loadVectors();
   const auto  bytes = unhex(doc["messages"]["deltaReveal"]);
   const auto& c     = doc["commit"];
   const auto  set   = checksum(c["set"]);

   CHECK(DeltaRevealMessage::type == 49);
   CHECK(frame(DeltaRevealMessage{c["through"].GetUint(), set}) == bytes);
   auto msg = unframe<DeltaRevealMessage>(bytes);
   CHECK(msg.through == c["through"].GetUint());
   CHECK(msg.id == set);
   CHECK(frame(msg) == bytes);
   // The frame ends with the 36 bytes of a DeltaSetRef: the checkpoint and
   // the id name the same set in a header
   const auto ref = unhex(doc["deltaSetRef"]);
   REQUIRE(bytes.size() > ref.size());
   CHECK(std::equal(ref.begin(), ref.end(), bytes.end() - ref.size()));
   CHECK(msg.to_string() == "delta reveal: through=" + std::to_string(c["through"].GetUint()) +
                                " id=" + loggers::to_string(set));
}

// Neither message is one a node takes yet: the list of messages a node
// reads has no type 48 or 49, so a frame of either is dropped as any
// frame of a type the node does not know (routing_base::recv)
TEST_CASE("delta attest: the two types are no other message's", "[delta-attest]")
{
   // (blocknet's own, the consensus algorithms' and the routing's types
   // are checked for uniqueness where a node is made; these two are not
   // in a node's list, so they are held apart here)
   for (unsigned type : {unsigned{DeltaCommitMessage::type}, unsigned{DeltaRevealMessage::type}})
   {
      CHECK(type != BlockMessage::type);
      CHECK(type != BlockPartsMessage::type);
      CHECK(type != BlockHeaderMessage::type);
      CHECK(type != StateChecksumMessage::type);
      CHECK(type < 128);
   }
   CHECK(DeltaCommitMessage::type != DeltaRevealMessage::type);
}

// `freshChain` of delta-attest-rules.json on a node: a chain's one
// producer makes its first blocks, and the state of each has the rows the
// file says. The first block of a chain leaves a change of the producers
// pending, so block 3 writes the row of table 26 with the range [2, 2]; a
// node that does not has another state than the Rust node, another delta
// of block 3, and refuses block 4 for its previousDelta.
TEST_CASE("delta attest: the rows of the first blocks of a chain", "[delta-attest]")
{
   TEST_START(logger);
   auto rules = load(PSIBASE_DELTA_ATTEST_RULES_VECTORS);

   boost::asio::io_context ctx;
   NodeSet<cft_node>       nodes(ctx);
   auto                    producers = makeAccounts({"a"});
   nodes.add(producers[0]);
   nodes[0].chain().stateDeltas = true;
   boot<CftConsensus>(nodes[0], producers);

   // Each head as it is made
   std::map<BlockNum, std::pair<AttestRows, BlockHeader>> seen;
   for (int i = 0; i < 40; ++i)
   {
      auto at = nodes.nodes[0]->head();
      seen.try_emplace(at.first->blockNum(), rowsAt(at), at.first->info.header);
      runFor(ctx, 250ms);
   }
   std::size_t blocks = 0;
   for (const auto& entry : rules["freshChain"].GetArray())
   {
      const BlockNum num = entry["block"]["num"].GetUint();
      INFO("block " << num);
      auto pos = seen.find(num);
      REQUIRE(pos != seen.end());
      CHECK(pos->second.first == rowsOf(entry["after"]));
      CHECK(pos->second.second.commitNum == entry["block"]["commitNumInTheHeader"].GetUint());
      CHECK(!pos->second.second.deltaSet.has_value());
      ++blocks;
   }
   CHECK(blocks == 5);
}

// A block that is given to a node with a commit and the reveal it
// completes (one producer: step 3 writes the row, step 4 counts it), and
// the block after it (C8).
TEST_CASE("delta attest: a block's commit and reveal are applied as it starts", "[delta-attest]")
{
   TEST_START(logger);
   Follower f;
   f.grow(4);
   const auto through = f.headNum();
   REQUIRE(through >= 5);
   // (blocks 3 and later are in no change of the producers)
   {
      auto rows = rowsAt(f.at());
      REQUIRE(rows.attest.has_value());
      CHECK(rows.attest->changes == std::vector<ProducerChangeBlocks>{{2, 2}});
      CHECK(rows.commits.empty());
   }
   f.grow(1);

   // A commit alone: the row
   const Checksum256 set{1, 2, 3};
   auto              committing = f.next({{commitOf("p", through, set)}});
   f.send(committing);
   REQUIRE(f.headId() == committing.id());
   {
      auto rows = rowsAt(f.at());
      REQUIRE(rows.commits.size() == 1);
      CHECK(rows.commits[0] == DeltaCommitRow{.producer = AccountNumber{"p"},
                                              .through  = through,
                                              .commit =
                                                  deltaCommitHash(set, AccountNumber{"p"}, through)});
      REQUIRE(rows.attest.has_value());
      CHECK(!rows.attest->revealed.has_value());
   }

   // The reveal of that set, and in the same block a commit to a later
   // checkpoint: the commit at the revealed checkpoint is removed (C3),
   // the later one stays, the set is the one revealed, by this block, and
   // the range of blocks within a change that ends before it is dropped
   // (C6)
   const auto        later = through + 1;
   const Checksum256 laterSet{4, 5, 6};
   auto revealing = f.next({{commitOf("p", later, laterSet)}}, DeltaSetRef{through, set});
   f.send(revealing);
   REQUIRE(f.headId() == revealing.id());
   const auto revealedAt = f.headNum();
   {
      auto at = f.at();
      CHECK(at.first->info.header.deltaSet == std::optional{DeltaSetRef{through, set}});
      auto rows = rowsAt(at);
      REQUIRE(rows.commits.size() == 1);
      CHECK(rows.commits[0].through == later);
      REQUIRE(rows.attest.has_value());
      CHECK(rows.attest->revealed == std::optional{DeltaSetRef{through, set}});
      CHECK(rows.attest->revealedAt == revealedAt);
      CHECK(!rows.attest->attested.has_value());
      CHECK(rows.attest->changes.empty());
   }

   // C8: the next block says the revealing block is irreversible, and the
   // set is the attested one
   f.grow(1);
   {
      auto rows = rowsAt(f.at());
      REQUIRE(rows.attest.has_value());
      CHECK(rows.attest->attested == std::optional{DeltaSetRef{through, set}});
      CHECK(rows.attest->attestedAt == revealedAt);
      CHECK(rows.commits.size() == 1);
   }
   // The commit and the reveal in one block
   auto both = f.next({}, DeltaSetRef{later, laterSet});
   f.send(both);
   REQUIRE(f.headId() == both.id());
   {
      auto rows = rowsAt(f.at());
      CHECK(rows.commits.empty());
      REQUIRE(rows.attest.has_value());
      CHECK(rows.attest->revealed == std::optional{DeltaSetRef{later, laterSet}});
      CHECK(rows.attest->attested == std::optional{DeltaSetRef{through, set}});
   }
}

// A block that breaks a rule is not run: the node stays on its head and
// says why, and takes the block that keeps the rules.
TEST_CASE("delta attest: a block that breaks a rule is refused", "[delta-attest]")
{
   TEST_START(logger);
   Follower f;
   f.grow(5);
   const auto        head = f.headId();
   const auto        num  = f.headNum();
   const Checksum256 set{7, 7, 7};
   const auto        before = rowsAt(f.at());
   Logged            logged;
   auto              refused = [&](const TestBlock& block, std::string_view why)
   {
      INFO(why);
      const auto said = logged.count(why);
      f.send(block);
      CHECK(f.headId() == head);
      CHECK(logged.count(why) == said + 1);
      CHECK(rowsAt(f.at()) == before);
   };
   // (each of these blocks is run: see Follower::next)
   auto bad = [&](std::optional<std::vector<DeltaCommit>> commits,
                  std::optional<DeltaSetRef>              reveal = {})
   { return f.next(std::move(commits), reveal, false); };
   // C2: a commit for a block that is not irreversible in the block's
   // chain (with one producer: the block before it)
   refused(bad({{commitOf("p", num + 1, set)}}), "is not irreversible in this block's chain");
   // C2: a block within a change of the producers
   refused(bad({{commitOf("p", 2, set)}}), "the block is within a change of the producers");
   // C2 and C1: not a producer of the block
   refused(bad({{commitOf("q", num, set)}}), "delta commit of q: not a producer of this block");
   // one commit of a producer in a block
   refused(bad({{commitOf("p", num, set), commitOf("p", num - 1, set)}}),
           "deltaCommits has two commits of one producer");
   // the section is there and empty
   refused(bad(std::vector<DeltaCommit>{}), "deltaCommits is an empty list");
   // C5: a reveal that no commit matches
   refused(bad({}, DeltaSetRef{num, set}), "the commits of 0 of the 1 producers match it");
   // C5: the commit is to another set
   refused(bad({{commitOf("p", num, Checksum256{8})}}, DeltaSetRef{num, set}),
           "the commits of 0 of the 1 producers match it");
   // (and a block of that form that breaks no rule is run to its end:
   // what refuses it is its id)
   refused(bad({{commitOf("p", num, set)}}, DeltaSetRef{num, set}), "blockId does not match");
   // The block that keeps them is taken
   auto good = f.next({{commitOf("p", num, set)}}, DeltaSetRef{num, set});
   f.send(good);
   CHECK(f.headId() == good.id());
}

// L4 of doc/consensus/header-v2.md, for a commit to a delta set
// (doc/consensus/vectors/claim-without-service.json): "p" has no key, its
// claim names no service, and its commit has exactly the empty proof. A
// commit's proof is under trxHash, so only the block's producer chooses
// it; before the rule every node took the block and stored the bytes.
TEST_CASE("delta attest: a commit of a producer without a key has the empty proof",
          "[delta-attest][no-service]")
{
   TEST_START(logger);
   auto doc = load(PSIBASE_CLAIM_WITHOUT_SERVICE_VECTORS);
   CHECK(std::string_view{doc["why"].GetString()} == noServiceProof);
   Follower f;
   f.grow(5);
   const Checksum256 set{7, 7, 7};
   Logged            logged;
   int               accepted = 0, refused = 0;
   for (const auto& c : doc["cases"].GetArray())
   {
      if (std::string_view{c["where"].GetString()} != "a commit to a delta set")
         continue;
      const auto head   = f.headId();
      const auto num    = f.headNum();
      auto       commit = commitOf("p", num, set);
      commit.proof      = unhex(c["proof"]);
      INFO("proof of " << commit.proof.size() << " bytes");
      if (std::string_view{c["outcome"].GetString()} == "accepted")
      {
         CHECK(commit.proof.empty());
         auto good = f.next({{commit}});
         f.send(good);
         CHECK(f.headId() == good.id());
         ++accepted;
      }
      else
      {
         REQUIRE(std::string_view{c["outcome"].GetString()} == "refused");
         CHECK(!commit.proof.empty());
         const auto why = "delta commit of p for block " + std::to_string(num) +
                          ": its signature does not verify: " + std::string(noServiceProof);
         const auto before = rowsAt(f.at());
         const auto said   = logged.count(why);
         // (the block is run: see Follower::next)
         f.send(f.next({{commit}}, {}, false));
         CHECK(f.headId() == head);
         CHECK(logged.count(why) == said + 1);
         CHECK(rowsAt(f.at()) == before);
         // and the same block with the empty proof is run to its end:
         // what refuses it is its id
         const auto idSaid = logged.count("blockId does not match");
         f.send(f.next({{commitOf("p", num, set)}}, {}, false));
         CHECK(logged.count("blockId does not match") == idSaid + 1);
         ++refused;
      }
   }
   CHECK(accepted == 1);
   CHECK(refused == 1);
}

// The block a node makes (BlockContext::attestDeltaSets): of the commits
// it is offered the block takes those that are valid in it, at most one
// of a producer, and of the sets it is told the id of it reveals the
// newest its state lets it. The block is started here on the node's head
// as its producer "p" would start it, and what it took is read from it;
// then the same block, made by hand, is given to the node, which holds it
// to the rules of a block it receives and ends with the same rows.
TEST_CASE("delta attest: a block this node makes takes what it is offered",
          "[delta-attest][leader]")
{
   using Catch::Matchers::ContainsSubstring;
   TEST_START(logger);
   Follower f;
   f.grow(5);
   const auto        num = f.headNum();
   const Checksum256 set{7, 7, 7};
   const DeltaSetRef ref{.through = num, .id = set};
   struct Made
   {
      std::optional<std::vector<DeltaCommit>> commits;
      std::optional<DeltaSetRef>              reveal;
      AttestRows                              rows;
   };
   struct Offer
   {
      std::vector<DeltaCommit> commits;
      std::vector<DeltaSetRef> known;
   };
   auto make = [&](std::optional<Offer> offer)
   {
      auto         at = f.at();
      BlockContext bc{*at.second, at.first->revision, at.second->sharedDatabase.createWriter(),
                      true};
      if (offer)
         bc.attestDeltaSets(offer->commits, offer->known);
      bc.start(std::nullopt, AccountNumber{"p"}, at.first->info.header.term, at.first->blockNum());
      // (what was offered is the block's or is gone)
      CHECK(!bc.offeredForAttest.has_value());
      CHECK_THROWS_WITH(bc.attestDeltaSets({}, {}),
                        ContainsSubstring("block has already been started"));
      Made                      made{bc.current.deltaCommits, bc.current.header.deltaSet, {}};
      deltaAttest::DatabaseRows rows{bc.db};
      made.rows.commits = deltaAttest::commits(rows);
      if (deltaAttest::hasState(rows))
         made.rows.attest = deltaAttest::state(rows);
      // The state has the header from the block that carries it
      auto status = bc.db.kvGet<StatusRow>(StatusRow::db, statusKey());
      REQUIRE(status.has_value());
      CHECK(status->current.deltaSet == made.reveal);
      CHECK(status->current.blockNum == num + 1);
      return made;
   };

   // Offered nothing, or nothing that is valid: the block has neither
   const auto plain = make(std::nullopt);
   CHECK(!plain.commits.has_value());
   CHECK(!plain.reveal.has_value());
   CHECK(plain.rows.commits.empty());
   {
      auto made = make(Offer{});
      CHECK(!made.commits.has_value());
      CHECK(!made.reveal.has_value());
      CHECK(made.rows == plain.rows);
      // not a producer; not irreversible in this block; a set no commit
      // is to
      made = make(Offer{{commitOf("q", num, set), commitOf("p", num + 1, set)}, {ref}});
      CHECK(!made.commits.has_value());
      CHECK(!made.reveal.has_value());
      CHECK(made.rows == plain.rows);
   }

   // A commit alone: taken, and its row
   {
      auto made = make(Offer{{commitOf("p", num, set)}, {}});
      REQUIRE(made.commits.has_value());
      CHECK(*made.commits == std::vector{commitOf("p", num, set)});
      CHECK(!made.reveal.has_value());
      REQUIRE(made.rows.commits.size() == 1);
      CHECK(made.rows.commits[0].through == num);
      CHECK(made.rows.commits[0].commit == deltaCommitHash(set, AccountNumber{"p"}, num));
      // The block by hand with that commit, received: the same rows
      auto block = f.next({{commitOf("p", num, set)}});
      f.send(block);
      REQUIRE(f.headId() == block.id());
      CHECK(rowsAt(f.at()) == made.rows);
   }
   // (the head is one block on: `num` is still the checkpoint, and the
   // chain has p's commit to it)
   REQUIRE(f.headNum() == num + 1);
   // The commit the chain has is not taken again, and with the set's id
   // the block reveals the set: one of one producer has committed to it
   {
      auto at = f.at();
      BlockContext bc{*at.second, at.first->revision, at.second->sharedDatabase.createWriter(),
                      true};
      bc.attestDeltaSets({commitOf("p", num, set)}, {DeltaSetRef{num, Checksum256{8}}, ref});
      bc.start(std::nullopt, AccountNumber{"p"}, at.first->info.header.term, at.first->blockNum());
      CHECK(!bc.current.deltaCommits.has_value());
      REQUIRE(bc.current.header.deltaSet.has_value());
      CHECK(*bc.current.header.deltaSet == ref);
      deltaAttest::DatabaseRows rows{bc.db};
      CHECK(deltaAttest::commits(rows).empty());
      const auto row = deltaAttest::state(rows);
      CHECK(row.revealed == std::optional{ref});
      CHECK(row.revealedAt == num + 2);
      // The block by hand that reveals it, received: the same row
      auto block = f.next({}, ref);
      f.send(block);
      REQUIRE(f.headId() == block.id());
      const auto after = rowsAt(f.at());
      CHECK(after.commits.empty());
      REQUIRE(after.attest.has_value());
      CHECK(*after.attest == row);
   }
   // Of two commits of a producer, the one to the newest checkpoint
   // (C10), and commit and reveal in one block
   {
      const auto        later = f.headNum();
      const DeltaSetRef next{.through = later, .id = Checksum256{9}};
      auto              at = f.at();
      BlockContext bc{*at.second, at.first->revision, at.second->sharedDatabase.createWriter(),
                      true};
      bc.attestDeltaSets({commitOf("p", later - 1, Checksum256{9}), commitOf("p", later, next.id)},
                         {next});
      bc.start(std::nullopt, AccountNumber{"p"}, at.first->info.header.term, at.first->blockNum());
      REQUIRE(bc.current.deltaCommits.has_value());
      CHECK(*bc.current.deltaCommits == std::vector{commitOf("p", later, next.id)});
      CHECK(bc.current.header.deltaSet == std::optional{next});
      deltaAttest::DatabaseRows rows{bc.db};
      CHECK(deltaAttest::commits(rows).empty());
      CHECK(deltaAttest::state(rows).revealed == std::optional{next});
      // received, by hand
      auto block = f.next({{commitOf("p", later, next.id)}}, next);
      f.send(block);
      REQUIRE(f.headId() == block.id());
      CHECK(rowsAt(f.at()).attest == std::optional{deltaAttest::state(rows)});
   }
}

// The node's part (sections 2 and 3). Three producers each have the set
// of a checkpoint (as their merge threads will tell them:
// delta_set_finished): each makes its commit, holds it and sends it to
// the others (message 48); the leader's block takes the three and, since
// it has the set too, reveals it; when that block is irreversible the set
// is attested on every node (C8).
TEST_CASE("delta attest: producers commit to the set they have and a block reveals it",
          "[delta-attest][node]")
{
   TEST_START(logger);
   boost::asio::io_context ctx;
   NodeSet<cft_node>       nodes(ctx);
   setup<CftConsensus>(nodes, {"a", "b", "c"});
   runFor(ctx, 10s);
   const auto through = irreversibleOnAll(nodes);
   REQUIRE(through >= 3);
   const auto        from = nodes[0].chain().get_head_state()->blockNum();
   const Checksum256 set{7, 7, 7};
   const DeltaSetRef ref{.through = through, .id = set};
   for (auto& n : nodes.nodes)
   {
      CHECK(!n->node.delta_set_attested().has_value());
      n->node.delta_set_finished(through, set);
      // (told of it again: nothing more. With another id: no second
      // commit; the node knows that id too, and no block can reveal it)
      n->node.delta_set_finished(through, set);
      CHECK(n->node.chain().getDeltaSetsKnown() == std::vector{ref});
      CHECK(n->node.delta_attest_state().ownSetsChanged == 0);
      const DeltaSetRef other{.through = through, .id = Checksum256{8}};
      n->node.delta_set_finished(through, other.id);
      // (it says so, at error level, and goes on)
      CHECK(n->node.delta_attest_state().ownSetsChanged == 1);
      CHECK(n->node.delta_attest_state().commitsMade == 1);
      REQUIRE(n->node.chain().getDeltaCommitsHeld().size() == 1);
      CHECK(n->node.chain().getDeltaCommitsHeld()[0] ==
            commitOf(n->node.producer_name().str(), through, set));
      CHECK(n->node.chain().getDeltaSetsKnown() == std::vector{ref, other});
   }
   runFor(ctx, 10s);

   const auto head = nodes[0].chain().get_head_state();
   REQUIRE(head->blockNum() > from + 3);
   const auto chain = attestOf(nodes[0], from);
   // Each producer's commit once, and the set revealed once, in the block
   // that has the last of them or a later one
   REQUIRE(chain.commits.size() == 3);
   for (std::string_view name : {"a", "b", "c"})
   {
      CHECK(std::ranges::count_if(chain.commits, [&](const auto& c)
                                  { return c.second == commitOf(name, through, set); }) == 1);
   }
   REQUIRE(chain.reveals.size() == 1);
   CHECK(chain.reveals[0].second == ref);
   const auto revealedAt = chain.reveals[0].first;
   for (const auto& [num, commit] : chain.commits)
      CHECK(num <= revealedAt);
   for (auto& n : nodes.nodes)
   {
      INFO("node " << n->node.producer_name().str());
      auto& node = n->node;
      CHECK(node.chain().get_head_state()->blockId() == head->blockId());
      const auto state = node.delta_attest_state();
      CHECK(state.commitsMade == 1);
      CHECK(state.commitsReceived == 2);
      const auto held = node.chain().deltaAttestAtHead();
      CHECK(held.revealed == std::optional{ref});
      CHECK(held.commits.empty());
      const auto row = node.chain().deltaAttestRowAtHead();
      CHECK(row.revealedAt == revealedAt);
      // C8
      REQUIRE(node.chain().commit_index() >= revealedAt);
      REQUIRE(node.delta_set_attested().has_value());
      CHECK(node.delta_set_attested()->first == revealedAt);
      CHECK(node.delta_set_attested()->second == ref);
      // What the reveal closed is forgotten by a node when it next makes
      // a block; nothing of it is offered again
      CHECK(!node.chain().deltaSetRevealable(ref));
      // L1: the revealing block has its record, proven by the first
      // irreversible block whose header commits it: under CFT the proof
      // is that block's signature.
      {
         const auto record = provenReveal(node, revealedAt, ref);
         CHECK(record.proofKind == DeltaRevealRecord::endSignature);
         const auto last   = ForkDb::readLightHeader(record.headers.back());
         CHECK(last.header.commitNum >= revealedAt);
         // (no earlier block commits it: the proof is of the first)
         if (record.headers.size() > 1)
            CHECK(ForkDb::readLightHeader(record.headers[record.headers.size() - 2])
                      .header.commitNum < revealedAt);
         const auto block = node.chain().get_block_by_num(last.header.blockNum);
         REQUIRE(block.has_value());
         CHECK(record.proof == (*block)->signature().unpack());
         CHECK(node.chain().lightRecords(DbId::deltaReveal).size() == 1);
         CHECK(node.chain().deltaRevealsRecorded() == 1);
      }
   }
}

// A node told of its own set at a checkpoint again with another id (its
// merge made other bytes from the same blocks: a fault of the node, or
// its files were changed) stays committed to the first, and says so:
// "Delta set: this node made its set at block C twice with different ids:
// X first, Y now. It stays committed to the first", at error level. The
// twin of a_node_told_of_its_own_set_with_another_id_stays_committed_to_
// the_first (rust/node/psinode/tests/consensus_sim/attest.rs).
TEST_CASE("delta attest: a node told of its own set with another id stays committed to the first",
          "[delta-attest][node]")
{
   TEST_START(logger);
   boost::asio::io_context ctx;
   NodeSet<cft_node>       nodes(ctx);
   setup<CftConsensus>(nodes, {"a"});
   runFor(ctx, 5s);
   const auto through = irreversibleOnAll(nodes);
   REQUIRE(through >= 3);
   auto&             node = nodes[0];
   const Checksum256 first{7, 7, 7};
   const Checksum256 second{8, 8, 8};
   node.delta_set_finished(through, first);
   node.delta_set_finished(through, first);
   // (the same id again is nothing)
   CHECK(node.delta_attest_state().ownSetsChanged == 0);
   node.delta_set_finished(through, second);
   CHECK(node.delta_attest_state().ownSetsChanged == 1);
   node.delta_set_finished(through, second);
   CHECK(node.delta_attest_state().ownSetsChanged == 2);
   CHECK(node.delta_attest_state().commitsMade == 1);
   REQUIRE(waitAttested(ctx, nodes, through, 10s));
   // (the first id is the one revealed)
   REQUIRE(node.delta_set_attested().has_value());
   CHECK(node.delta_set_attested()->second == DeltaSetRef{.through = through, .id = first});
   // The ids of the node's own sets at the newest 64 checkpoints are
   // kept to tell by
   REQUIRE(node.delta_attest_state().ownSets.size() == 1);
   for (BlockNum later = 1; later <= 70; ++later)
      node.delta_set_finished(through + 4 * later, first);
   CHECK(node.delta_attest_state().ownSets.size() == 64);
   CHECK(node.delta_attest_state().ownSets.front().first == through + 4 * 7);
   CHECK(node.delta_attest_state().ownSets.back().first == through + 4 * 70);
   CHECK(node.delta_attest_state().ownSetsChanged == 2);
}

// C7: the leader does not have the set (its merge is behind, or it does
// not merge). The three others of four commit; its blocks take their
// commits (it cannot say what they are commits to); each of the three,
// seeing in its head that the commits let a block reveal the set, sends
// the id to the producers once (message 49); the leader holds the id to
// the commits by hashing and its next block reveals the set.
TEST_CASE("delta attest: a leader that does not have the set is told its id",
          "[delta-attest][node]")
{
   TEST_START(logger);
   boost::asio::io_context ctx;
   NodeSet<cft_node>       nodes(ctx);
   setup<CftConsensus>(nodes, {"a", "b", "c", "d"});
   runFor(ctx, 10s);
   const auto through = irreversibleOnAll(nodes);
   REQUIRE(through >= 3);
   const auto        from   = nodes[0].chain().get_head_state()->blockNum();
   const auto        leader = nodes[0].chain().get_head_state()->info.header.producer;
   const Checksum256 set{7, 7, 7};
   const DeltaSetRef ref{.through = through, .id = set};
   // (two thirds of four is three: not revealable before the commits are
   // in the chain, and not with another id)
   for (auto& n : nodes.nodes)
   {
      CHECK(!n->node.chain().deltaSetRevealable(ref));
      if (n->node.producer_name() != leader)
         n->node.delta_set_finished(through, set);
   }
   runFor(ctx, 10s);

   const auto head = nodes[0].chain().get_head_state();
   REQUIRE(head->blockNum() > from + 3);
   const auto chain = attestOf(nodes[0], from);
   // (the leader led throughout)
   for (const auto& [num, producer] : chain.producers)
      REQUIRE(producer == leader);
   REQUIRE(chain.commits.size() == 3);
   BlockNum lastCommit = 0;
   for (const auto& [num, commit] : chain.commits)
   {
      CHECK(commit.producer != leader);
      CHECK(commit == commitOf(commit.producer.str(), through, set));
      lastCommit = std::max(lastCommit, num);
   }
   REQUIRE(chain.reveals.size() == 1);
   CHECK(chain.reveals[0].second == ref);
   const auto revealedAt = chain.reveals[0].first;
   // The id came after the others saw the commits in a block
   CHECK(revealedAt > lastCommit);
   for (auto& n : nodes.nodes)
   {
      INFO("node " << n->node.producer_name().str());
      auto&      node  = n->node;
      const auto state = node.delta_attest_state();
      CHECK(node.chain().get_head_state()->blockId() == head->blockId());
      if (node.producer_name() == leader)
      {
         CHECK(state.commitsMade == 0);
         CHECK(state.commitsReceived == 3);
         CHECK(state.revealsReceived == 3);
         // (it tells the others only if it learns the id and a block of
         // its own is not the next thing that happens)
         CHECK(state.revealsSent <= 1);
      }
      else
      {
         CHECK(state.commitsMade == 1);
         CHECK(state.commitsReceived == 2);
         // once (C7)
         CHECK(state.revealsSent == 1);
         CHECK(state.revealsReceived >= 2);
      }
      CHECK(node.chain().deltaAttestAtHead().revealed == std::optional{ref});
      CHECK(node.chain().deltaAttestAtHead().commits.empty());
      REQUIRE(node.delta_set_attested().has_value());
      CHECK(node.delta_set_attested()->first == revealedAt);
      CHECK(node.delta_set_attested()->second == ref);
   }
}

// A producer with a key: its commit carries its signature (C1), which a
// node that takes the block verifies. And what comes as message 48 is not
// believed: a commit whose signature does not verify with the producer's
// key at the node's head is not held at all, and no block has it (the
// first in a producer's name between two blocks is said in the log); nor
// is one of an account that is no producer, which costs no verification.
TEST_CASE("delta attest: a producer signs its commit and a commit that does not verify is not held",
          "[delta-attest][node]")
{
   TEST_START(logger);
   boost::asio::io_context ctx;
   NodeSet<cft_node>       nodes(ctx);
   AccountNumber           prod{"prod"};
   auto ecc    = std::make_shared<OpenSSLProver>(verifierFor(KeyType::secp256k1));
   auto prover = std::make_shared<CompoundProver>();
   prover->add(ecc);
   nodes.add(prod, prover);
   nodes.add(AccountNumber{"client"});
   boot(nodes[0], ConsensusData{CftConsensus{{Producer{prod, ecc->get()}}}}, true);
   runFor(ctx, 5s);
   nodes.connect_all();
   runFor(ctx, 2s);
   REQUIRE(nodes[1].chain().get_head_state()->blockId() ==
           nodes[0].chain().get_head_state()->blockId());
   Logged            logged;
   const Checksum256 set{7, 7, 7};

   // By message, from a node that is no producer: prod's commit to an
   // earlier block with a signature that is not one, with none, and a
   // commit of an account that is no producer
   const auto earlier = nodes[0].chain().get_head_state()->blockNum() - 1;
   auto       forged  = commitOf("prod", earlier, set);
   forged.proof       = {1, 2, 3};
   const auto unsignedCommit = commitOf("prod", earlier - 1, set);
   const auto stranger       = commitOf("client", earlier, set);
   nodes[1].network().sendto(prod, DeltaCommitMessage{forged});
   nodes[1].network().sendto(prod, DeltaCommitMessage{unsignedCommit});
   nodes[1].network().sendto(prod, DeltaCommitMessage{stranger});
   ctx.restart();
   ctx.poll();
   CHECK(nodes[0].delta_attest_state().commitsReceived == 3);
   CHECK(nodes[0].delta_attest_state().commitsRefused == 3);
   CHECK(nodes[0].chain().getDeltaCommitsHeld().empty());
   CHECK(logged.count("A delta commit of prod for block " + std::to_string(earlier) +
                      " is not held: ") == 1);
   CHECK(logged.count("A delta commit of prod for block " + std::to_string(earlier - 1) +
                      " is not held: ") == 1);
   CHECK(logged.count("A delta commit of client for block " + std::to_string(earlier) +
                      " is not held: delta commit of client: not a producer at this node's "
                      "head") == 1);
   // (said once a producer a block: of the two in prod's name, the first)
   CHECK(logged.count("A delta commit of prod for block " + std::to_string(earlier) +
                      " is dropped: ") == 1);
   CHECK(logged.count(" is dropped: ") == 1);
   const auto from = nodes[0].chain().get_head_state()->blockNum();
   runFor(ctx, 3s);
   REQUIRE(nodes[0].chain().get_head_state()->blockNum() > from);
   CHECK(nodes[0].chain().getDeltaCommitsHeld().empty());
   CHECK(logged.count(" is dropped: ") == 1);
   {
      const auto chain = attestOf(nodes[0], from);
      CHECK(chain.commits.empty());
      CHECK(chain.reveals.empty());
      CHECK(nodes[0].chain().deltaAttestAtHead().commits.empty());
   }

   // Its own, signed with its key
   const auto through = nodes[0].chain().commit_index();
   const DeltaSetRef ref{.through = through, .id = set};
   const auto        claim = nodes[0].chain().deltaCommitClaimAtHead(prod);
   REQUIRE(claim.has_value());
   CHECK(*claim == ecc->get());
   CHECK(!nodes[0].chain().deltaCommitClaimAtHead(AccountNumber{"client"}).has_value());
   const auto before = nodes[0].chain().get_head_state()->blockNum();
   nodes[0].delta_set_finished(through, set);
   REQUIRE(nodes[0].chain().getDeltaCommitsHeld().size() == 1);
   const auto own = nodes[0].chain().getDeltaCommitsHeld()[0];
   CHECK(own.producer == prod);
   CHECK(own.through == through);
   CHECK(own.commit == deltaCommitHash(set, prod, through));
   CHECK(!own.proof.empty());
   // (the block that is open does not have it; the next one does, and
   // the one after that says it is irreversible)
   runFor(ctx, 6s);
   // One producer: the commit and the reveal are in one block, which the
   // other node took, signature and all
   const auto chain = attestOf(nodes[0], before);
   REQUIRE(chain.commits.size() == 1);
   CHECK(chain.commits[0].second == own);
   REQUIRE(chain.reveals.size() == 1);
   CHECK(chain.reveals[0] == std::pair{chain.commits[0].first, ref});
   CHECK(nodes[1].chain().get_head_state()->blockId() ==
         nodes[0].chain().get_head_state()->blockId());
   CHECK(nodes[1].chain().deltaAttestAtHead().revealed == std::optional{ref});
   for (auto& n : nodes.nodes)
   {
      INFO("node " << n->node.producer_name().str() << ", irreversible "
                   << n->node.chain().commit_index() << ", revealed at "
                   << chain.reveals[0].first);
      REQUIRE(n->node.delta_set_attested().has_value());
      CHECK(n->node.delta_set_attested()->first == chain.reveals[0].first);
      CHECK(n->node.delta_set_attested()->second == ref);
   }
   // The node that is no producer makes no commit of its own when it is
   // told of a set. (What it holds is what came as message 48: the test's
   // network gives every node what goes to the producers.)
   const auto heldBefore = nodes[1].chain().getDeltaCommitsHeld();
   nodes[1].delta_set_finished(through + 1, set);
   CHECK(nodes[1].delta_attest_state().commitsMade == 0);
   CHECK(nodes[1].chain().getDeltaCommitsHeld() == heldBefore);
   for (const auto& held : heldBefore)
      CHECK(held.producer == prod);
}

// Message 48 is not signed and comes from any peer. A commit somebody
// made up in a producer's name for its next checkpoint, arriving before
// the producer's own, is not held (it does not verify at the head), so
// the real one is not a duplicate of it: the set is attested. The twin of
// a_made_up_commit_that_comes_first_does_not_shut_out_the_real_one
// (rust/node/psinode/tests/consensus_sim/attest.rs).
TEST_CASE("delta attest: a made-up commit that comes first does not shut out the real one",
          "[delta-attest][node]")
{
   TEST_START(logger);
   boost::asio::io_context ctx;
   NodeSet<cft_node>       nodes(ctx);
   setup<CftConsensus>(nodes, {"a"});
   runFor(ctx, 5s);
   const auto through = irreversibleOnAll(nodes);
   REQUIRE(through >= 2);
   const auto        producer = nodes[0].producer_name();
   const Checksum256 set{7, 7, 7};
   const DeltaSetRef ref{.through = through, .id = set};
   Checksum256       madeUp;
   madeUp.fill(7);
   nodes[0].consensus().recv(0, DeltaCommitMessage{DeltaCommit{.producer = producer,
                                                               .through  = through,
                                                               .commit   = madeUp,
                                                               .proof    = {1, 2, 3}}});
   CHECK(nodes[0].delta_attest_state().commitsReceived == 1);
   CHECK(nodes[0].delta_attest_state().commitsRefused == 1);
   CHECK(nodes[0].chain().getDeltaCommitsHeld().empty());
   nodes[0].delta_set_finished(through, set);
   REQUIRE(nodes[0].chain().getDeltaCommitsHeld().size() == 1);
   CHECK(nodes[0].chain().getDeltaCommitsHeld()[0] == commitOf(producer.str(), through, set));
   REQUIRE(waitAttested(ctx, nodes, through, 10s));
   CHECK(nodes[0].chain().deltaAttestAtHead().revealed == std::optional{ref});
}

// The same from the other side: among four producers, every node is
// given made-up commits of every producer for the checkpoint before the
// producers finish it. (The producers of this harness have no key: the
// one proof that verifies for them is the empty one, L4, so a made-up
// commit has another.) The twin of
// made_up_commits_of_every_producer_do_not_stop_four_producers.
TEST_CASE("delta attest: made-up commits of every producer do not stop four producers",
          "[delta-attest][node]")
{
   TEST_START(logger);
   boost::asio::io_context ctx;
   NodeSet<bft_node>       nodes(ctx);
   setup<BftConsensus>(nodes, {"a", "b", "c", "d"});
   runFor(ctx, 15s);
   const auto through = irreversibleOnAll(nodes);
   REQUIRE(through >= 3);
   const Checksum256 set{7, 7, 7};
   const DeltaSetRef ref{.through = through, .id = set};
   Checksum256       madeUp;
   madeUp.fill(9);
   for (auto& n : nodes.nodes)
   {
      for (std::string_view name : {"a", "b", "c", "d"})
         n->node.consensus().recv(0, DeltaCommitMessage{DeltaCommit{.producer = AccountNumber{name},
                                                                    .through  = through,
                                                                    .commit   = madeUp,
                                                                    .proof    = {4, 5, 6}}});
      CHECK(n->node.delta_attest_state().commitsRefused == 4);
      CHECK(n->node.chain().getDeltaCommitsHeld().empty());
   }
   for (auto& n : nodes.nodes)
      n->node.delta_set_finished(through, set);
   REQUIRE(waitAttested(ctx, nodes, through, 30s));
   for (auto& n : nodes.nodes)
      CHECK(n->node.chain().deltaAttestAtHead().revealed == std::optional{ref});
   // L1 under BFT: the record of the revealing block is proven by a
   // BlockConfirm the node holds of that block or of a later one, with
   // the headers up to it.
   runFor(ctx, 5s);
   for (auto& n : nodes.nodes)
   {
      INFO("node " << n->node.producer_name().str());
      auto& node = n->node;
      REQUIRE(node.delta_set_attested().has_value());
      const auto revealedAt = node.delta_set_attested()->first;
      const auto record     = provenReveal(node, revealedAt, ref);
      CHECK(record.proofKind == DeltaRevealRecord::blockConfirm);
      const auto last = ForkDb::readLightHeader(record.headers.back());
      CHECK(ForkDb::confirmBlockNum(record.proof) == std::optional{last.header.blockNum});
      CHECK(node.chain().deltaRevealsRecorded() == 1);
   }
}

// A producer offers its commit again until an irreversible block has it.
// The leader lost what the producers sent it (once, before this rule, and
// for good); it stays the leader, and the set is attested. The twin of
// a_commit_the_leader_lost_is_offered_again.
TEST_CASE("delta attest: a commit the leader lost is offered again", "[delta-attest][node]")
{
   TEST_START(logger);
   boost::asio::io_context ctx;
   NodeSet<bft_node>       nodes(ctx);
   setup<BftConsensus>(nodes, {"a", "b", "c", "d"});
   runFor(ctx, 15s);
   const auto through = irreversibleOnAll(nodes);
   REQUIRE(through >= 3);
   const Checksum256 set{7, 7, 7};
   const auto        leader = nodes[0].chain().get_head_state()->info.header.producer;
   bft_node*         leading = nullptr;
   for (auto& n : nodes.nodes)
      if (n->node.producer_name() == leader)
         leading = &n->node;
   REQUIRE(leading != nullptr);
   // the leader leaves everything out while the commits come, then loses
   // them
   leading->chain().deltaAttestLeftOut = true;
   for (auto& n : nodes.nodes)
      n->node.delta_set_finished(through, set);
   runFor(ctx, 2s);
   CHECK(leading->chain().getDeltaCommitsHeld().size() == 4);
   leading->chain().loseDeltaCommitsHeld();
   leading->chain().deltaAttestLeftOut = false;
   for (auto& n : nodes.nodes)
      CHECK(!n->node.delta_set_attested().has_value());
   REQUIRE(waitAttested(ctx, nodes, through, 40s));
   CHECK(nodes[0].chain().get_head_state()->info.header.producer == leader);
   auto offered = [&]
   {
      std::vector<std::uint64_t> result;
      for (auto& n : nodes.nodes)
         result.push_back(n->node.delta_attest_state().commitsOfferedAgain);
      return result;
   };
   {
      bool another = false;
      for (auto& n : nodes.nodes)
         another = another || (n->node.producer_name() != leader &&
                               n->node.delta_attest_state().commitsOfferedAgain >= 1);
      CHECK(another);
   }
   // and once it is irreversible nobody offers it any more
   runFor(ctx, 10s);
   const auto before = offered();
   runFor(ctx, 10s);
   CHECK(offered() == before);
}

// What a node holds is bounded whether it makes blocks or not. A node
// that follows is sent 5000 commits of accounts that are no producers,
// 5000 ids of checkpoints nobody committed to, and commits in each
// producer's name: nothing of it is held. What it holds of the real
// commits and ids is forgotten when a block reveals the set, on the node
// that makes no block too; and a set is attested all the while. The twin
// of what_a_node_that_makes_no_block_holds_is_bounded.
TEST_CASE("delta attest: what a node that makes no block holds is bounded",
          "[delta-attest][node]")
{
   TEST_START(logger);
   boost::asio::io_context ctx;
   NodeSet<bft_node>       nodes(ctx);
   setup<BftConsensus>(nodes, {"a", "b", "c", "d"});
   runFor(ctx, 15s);
   const auto through = irreversibleOnAll(nodes);
   REQUIRE(through >= 3);
   const Checksum256 set{7, 7, 7};
   const auto        leader   = nodes[0].chain().get_head_state()->info.header.producer;
   bft_node*         follower = nullptr;
   for (auto& n : nodes.nodes)
      if (!follower && n->node.producer_name() != leader)
         follower = &n->node;
   REQUIRE(follower != nullptr);
   const auto  head = follower->chain().get_head_state()->blockNum();
   Checksum256 three, four;
   three.fill(3);
   four.fill(4);
   for (std::uint32_t n = 0; n < 5000; ++n)
   {
      follower->consensus().recv(
          0, DeltaCommitMessage{DeltaCommit{.producer = AccountNumber{std::uint64_t{0x1000'0000} + n},
                                            .through  = std::min(through, head),
                                            .commit   = three,
                                            .proof    = {1, 2, 3}}});
      follower->consensus().recv(0, DeltaRevealMessage{.through = head + 1 + n, .id = four});
   }
   for (std::string_view name : {"a", "b", "c", "d"})
      for (int n = 0; n < 20; ++n)
      {
         Checksum256 madeUp;
         madeUp.fill(static_cast<unsigned char>(n));
         follower->consensus().recv(
             0, DeltaCommitMessage{DeltaCommit{.producer = AccountNumber{name},
                                               .through  = through,
                                               .commit   = madeUp,
                                               .proof    = {static_cast<char>(n), 1}}});
      }
   CHECK(follower->chain().getDeltaCommitsHeld().empty());
   CHECK(follower->chain().getDeltaSetsKnown().empty());
   CHECK(follower->delta_attest_state().commitsRefused == 5000 + 80);
   CHECK(follower->delta_attest_state().revealsRefused == 5000);
   // the real ones: held, the set attested, and then forgotten by the
   // nodes that made no block as well
   for (auto& n : nodes.nodes)
      n->node.delta_set_finished(through, set);
   REQUIRE(waitAttested(ctx, nodes, through, 40s));
   runFor(ctx, 3s);
   CHECK(nodes[0].chain().get_head_state()->info.header.producer == leader);
   for (auto& n : nodes.nodes)
   {
      INFO("node " << n->node.producer_name().str());
      CHECK(n->node.chain().getDeltaCommitsHeld().empty());
      CHECK(n->node.chain().getDeltaSetsKnown().empty());
   }
   // a commit and an id for the checkpoint a reveal has closed
   {
      const auto before = follower->delta_attest_state().revealsRefused;
      follower->consensus().recv(0, DeltaRevealMessage{.through = through, .id = set});
      follower->delta_set_finished(through, set);
      CHECK(follower->delta_attest_state().revealsRefused == before + 1);
   }
   runFor(ctx, 2s);
   CHECK(follower->chain().getDeltaCommitsHeld().empty());
   CHECK(follower->chain().getDeltaSetsKnown().empty());

   // The sets a node made itself: the newest 16 checkpoints
   const auto from = follower->chain().get_head_state()->blockNum();
   for (BlockNum n = 1; n <= 40; ++n)
      follower->chain().knowDeltaSet(
          DeltaSetRef{.through = from + n, .id = Checksum256{static_cast<unsigned char>(n)}});
   const auto& known = follower->chain().getDeltaSetsKnown();
   REQUIRE(known.size() == 16);
   CHECK(std::ranges::min_element(known, {}, &DeltaSetRef::through)->through == from + 25);
}

// Message 49 is not signed. An id is kept only if a commit the node has
// is to it: a made-up id for the very checkpoint the producers committed
// to is not kept, and does not take the place of the right one, which the
// leader that did not merge then reveals. The twin of
// a_made_up_id_is_not_kept_and_does_not_shut_out_the_right_one.
TEST_CASE("delta attest: a made-up id is not kept and does not shut out the right one",
          "[delta-attest][node]")
{
   TEST_START(logger);
   boost::asio::io_context ctx;
   NodeSet<bft_node>       nodes(ctx);
   setup<BftConsensus>(nodes, {"a", "b", "c", "d"});
   runFor(ctx, 15s);
   const auto through = irreversibleOnAll(nodes);
   REQUIRE(through >= 3);
   const Checksum256 set{7, 7, 7};
   const DeltaSetRef ref{.through = through, .id = set};
   const auto        leader  = nodes[0].chain().get_head_state()->info.header.producer;
   bft_node*         leading = nullptr;
   for (auto& n : nodes.nodes)
      if (n->node.producer_name() == leader)
         leading = &n->node;
   REQUIRE(leading != nullptr);
   Checksum256 madeUp;
   madeUp.fill(5);
   leading->consensus().recv(0, DeltaRevealMessage{.through = through, .id = madeUp});
   CHECK(leading->delta_attest_state().revealsRefused == 1);
   CHECK(leading->chain().getDeltaSetsKnown().empty());
   for (auto& n : nodes.nodes)
      if (&n->node != leading)
         n->node.delta_set_finished(through, set);
   // (again while the commits are there)
   runFor(ctx, 300ms);
   leading->consensus().recv(0, DeltaRevealMessage{.through = through, .id = madeUp});
   REQUIRE(waitAttested(ctx, nodes, through, 40s));
   CHECK(nodes[0].chain().get_head_state()->info.header.producer == leader);
   CHECK(leading->chain().deltaAttestAtHead().revealed == std::optional{ref});
   CHECK(leading->delta_attest_state().revealsRefused >= 2);
}
