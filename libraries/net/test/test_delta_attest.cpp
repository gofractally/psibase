// The two messages between producers that attest a delta set
// (doc/consensus/delta-set-attestation.md, sections 3 and 9): `messages`
// of doc/consensus/vectors/delta-attest.json, which the Rust node makes
// (rust/node/psinode-net/tests/delta_attest_vectors.rs). The forms only:
// no node sends or takes them yet.
//
// And the rules a node holds a block to as it applies it (section 9, "The
// rules, as a block is applied"), on a node: the rows of a chain's first
// blocks (`freshChain` of vectors/delta-attest-rules.json), and blocks
// with commits and a reveal that a node is given. The rules themselves
// are held to the 71 cases of that file by DeltaAttestRulesTests.

#include <psibase/bft.hpp>
#include <psibase/cft.hpp>

#include <psibase/deltaAttest.hpp>
#include <psibase/log.hpp>
#include <psibase/message_serializer.hpp>
#include <psibase/mock_routing.hpp>
#include <psibase/mock_timer.hpp>
#include <psibase/node.hpp>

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
