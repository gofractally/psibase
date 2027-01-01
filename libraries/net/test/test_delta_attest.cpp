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
#include <psibase/blockStore.hpp>
#include <psibase/deltaAttest.hpp>
#include <psibase/deltaJoin.hpp>
#include <psibase/deltaProof.hpp>
#include <psibase/deltaProofVerify.hpp>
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
#include <sstream>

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
   // (a chain that changes from one consensus to the other)
   using any_node = node<null_link, mock_routing, any_consensus, ForkDb>;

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
             BlockHashes::trxHashOf(copy.block.executionRoot(), copy.block.proofHash);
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

   // Three CFT producers a, b, c with keys under the chain's verify
   // service, and a second key each: the chain starts with the first
   // ones, and `changeKeys` asks for the second (the same producers, each
   // with its other key). Every node can sign with both of its keys.
   struct KeyedThree
   {
      static constexpr std::string_view           names[] = {"a", "b", "c"};
      boost::asio::io_context                     ctx;
      NodeSet<cft_node>                           nodes{ctx};
      std::vector<std::shared_ptr<OpenSSLProver>> oldKeys, newKeys;
      std::vector<Producer>                       first, second;
      KeyedThree()
      {
         for (auto name : names)
         {
            auto oldKey = std::make_shared<OpenSSLProver>(verifierFor(KeyType::secp256k1));
            auto newKey = std::make_shared<OpenSSLProver>(verifierFor(KeyType::secp256k1));
            auto prover = std::make_shared<CompoundProver>();
            prover->add(oldKey);
            prover->add(newKey);
            oldKeys.push_back(oldKey);
            newKeys.push_back(newKey);
            nodes.add(AccountNumber{name}, prover);
            first.push_back(Producer{AccountNumber{name}, claimOf(oldKey->key())});
            second.push_back(Producer{AccountNumber{name}, claimOf(newKey->key())});
         }
         nodes.connect_all();
         boot(nodes[0], ConsensusData{CftConsensus{first}}, true);
         runFor(ctx, 12s);
         // (The first election starts when a random timer ends. When that
         // is near the end of its range the chain has seven irreversible
         // blocks by now and not eight: seen with the seed 2649661838.)
         for (int i = 0; i < 20 && irreversibleOnAll(nodes) < 8; ++i)
            runFor(ctx, 1s);
         REQUIRE(irreversibleOnAll(nodes) >= 8);
      }
      static AccountNumber name(std::size_t i) { return AccountNumber{names[i]}; }
      // The key producer `i` commits with in a block after its node's
      // head: 'o' the first, 'n' the second
      char keyOf(std::size_t i)
      {
         const auto claim = nodes[i].chain().deltaCommitClaimAtHead(name(i));
         REQUIRE(claim.has_value());
         const bool isOld = *claim == claimOf(oldKeys[i]->key());
         REQUIRE((isOld || *claim == claimOf(newKeys[i]->key())));
         return isOld ? 'o' : 'n';
      }
      void leaveOut(bool value)
      {
         for (auto& n : nodes.nodes)
            n->node.chain().deltaAttestLeftOut = value;
      }
      // Asks for the second keys. The block that announces the change.
      BlockNum changeKeys()
      {
         BlockContext* block = nullptr;
         for (int i = 0; i < 50 && !(block = nodes.getBlockContext()); ++i)
            runFor(ctx, 100ms);
         REQUIRE(block != nullptr);
         const auto announced = block->current.header.blockNum;
         setProducers(block, ConsensusData{CftConsensus{second}});
         return announced;
      }
      // Every node has the second keys with no change pending
      bool ended()
      {
         for (std::size_t i = 0; i < std::size(names); ++i)
            if (nodes[i].chain().get_head_state()->nextProducers || keyOf(i) != 'n')
               return false;
         return true;
      }
      void untilEnded()
      {
         for (int i = 0; i < 300 && !ended(); ++i)
            runFor(ctx, 100ms);
         REQUIRE(ended());
      }
      void oneHead()
      {
         for (auto& n : nodes.nodes)
            CHECK(n->node.chain().get_head_state()->blockId() ==
                  nodes[0].chain().get_head_state()->blockId());
      }
   };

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

   // What a node gives a joiner (psibase/deltaProof.hpp): the record of
   // its newest revealing block that is proven, `record`, with the header
   // of every block that starts, commits or ends a change of the
   // producers before it, from the chain's first block: each a block of
   // the node's chain without its transactions, in the bytes its id is
   // the hash of.
   template <typename Node>
   DeltaSetProof proofOf(TestNode<Node>& n, const DeltaRevealRecord& record)
   {
      auto&      shared = n.system->sharedDatabase;
      const auto proof  = delta_proof::build(shared);
      REQUIRE(proof.has_value());
      CHECK(proof->reveal == record);
      REQUIRE(!proof->changes.empty());
      BlockNum previous = 1;
      for (const auto& bytes : proof->changes)
      {
         REQUIRE(isExactPssz<SignedBlock>(std::span<const char>{bytes}));
         const auto block = psio::from_pssz<SignedBlock>(bytes);
         const auto num   = block.block.header.blockNum;
         INFO("header of block " << num);
         CHECK(num > previous);
         previous = num;
         CHECK(num < record.reveal);
         CHECK(block.block.transactions.empty());
         CHECK(packedHeaderBlockId(packedSignedBlockHeaderBytes(bytes)) ==
               n.chain().get_block_id(num));
      }
      CHECK(psio::from_pssz<SignedBlock>(proof->changes.front()).block.header.blockNum == 2);
      // The node's reads of it
      const auto packed = psio::to_pssz(*proof);
      CHECK(delta_proof::adminRead(shared, "newest") == std::optional{packed});
      return *proof;
   }

   // A database of the test's own, with no state
   SharedDatabase emptyDatabase()
   {
      return SharedDatabase{std::filesystem::temp_directory_path(),
                            {1ull << 27, 1ull << 27, 1ull << 27, 1ull << 27},
                            storage::open_mode::temporary};
   }
   std::size_t revealRows(SharedDatabase& shared)
   {
      std::size_t rows   = 0;
      auto        writer = shared.createWriter();
      shared.kvScanSubjective(*writer, DbId::deltaReveal, {},
                              [&](std::span<const char>, std::span<const char>) { ++rows; });
      return rows;
   }
   // The block `num` is in the database's block log, with nothing but a
   // header, and is the database's head
   void logBlock(SharedDatabase& shared, BlockNum num)
   {
      auto        writer = shared.createWriter();
      Database    database{shared, shared.getHead()};
      auto        session = database.startWrite(writer);
      BlockHeader header;
      header.blockNum = num;
      database.kvPutRaw(DbId::blockLog, psio::to_key(num),
                        storedFromPacked(psio::to_pssz(Block{header})));
      shared.setHead(*writer, session.writeRevision(BlockInfo{header}.blockId));
   }
   std::string refusal(const auto& f)
   {
      try
      {
         f();
      }
      catch (std::exception& e)
      {
         return e.what();
      }
      return {};
   }

   // Steps 1 and 2 of a join by an attested set
   // (psibase/deltaProofVerify.hpp): what a node with no state finds in
   // `proof`, knowing the id of the chain's first block and nothing
   // else; or what it refuses the proof with.
   struct Checked
   {
      std::optional<delta_proof::Attested> found;
      std::string                          refused;
   };
   Checked checked(const Checksum256& genesis, const DeltaSetProof& proof)
   {
      TempDatabase db;
      auto         system = db.getSystemContext();
      WasmMemoryCache::instance().init(*system);
      Checked result;
      {
         ForkDb chain{system.get()};
         try
         {
            result.found = verifyDeltaProof(chain, genesis, proof);
         }
         catch (std::exception& e)
         {
            result.refused = e.what();
            // (a refusal says why)
            CHECK(!result.refused.empty());
         }
         // The rows of the node's own database that the proof's headers
         // gave (the change of consensus each end of a change gives) are
         // written when the proof holds, and not when it is refused
         // (gofractally/psibase#2503).
         {
            auto&       shared = system->sharedDatabase;
            Database    database{shared, shared.getHead()};
            auto        session = database.startRead();
            const auto  prefix  = psio::to_key(consensusChangePrefix());
            std::vector<char> from{prefix.begin(), prefix.end()};
            std::size_t changes = 0;
            while (auto row = database.kvGreaterEqualRaw(DbId::nativeSubjective, from, prefix.size()))
            {
               from.assign(row->key.begin(), row->key.end());
               from.push_back(0);
               ++changes;
            }
            if (result.found)
               CHECK(changes >= 1);
            else
               CHECK(changes == 0);
         }
      }
      WasmMemoryCache::instance().cleanup(*system);
      db.sharedState->addSystemContext(std::move(system));
      return result;
   }
   // The proof is refused, and for this reason
   void refusedFor(const Checksum256&   genesis,
                   const DeltaSetProof& proof,
                   std::string_view     why,
                   std::string_view     what)
   {
      INFO(what);
      const auto result = checked(genesis, proof);
      CHECK(!result.found.has_value());
      INFO("refused with: " << result.refused);
      CHECK(result.refused.find(why) != std::string::npos);
   }
   // The header of a node's block as a record holds it
   template <typename Node>
   std::vector<char> lightHeader(Node& node, BlockNum num)
   {
      const auto block = node.chain().get_block_by_num(num);
      REQUIRE(block.has_value());
      return ForkDb::lightHeaderBytes((*block)->block().header().unpack());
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
   const Checksum256 set{{1, 2, 3}};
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
   const Checksum256 laterSet{{4, 5, 6}};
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
   const Checksum256 set{{7, 7, 7}};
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
   refused(bad({{commitOf("p", num, Checksum256{{8}})}}, DeltaSetRef{num, set}),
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
   const Checksum256 set{{7, 7, 7}};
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
   const Checksum256 set{{7, 7, 7}};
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
      bc.attestDeltaSets({commitOf("p", num, set)}, {DeltaSetRef{num, Checksum256{{8}}}, ref});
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
      const DeltaSetRef next{.through = later, .id = Checksum256{{9}}};
      auto              at = f.at();
      BlockContext bc{*at.second, at.first->revision, at.second->sharedDatabase.createWriter(),
                      true};
      bc.attestDeltaSets(
          {commitOf("p", later - 1, Checksum256{{9}}), commitOf("p", later, next.id)}, {next});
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
   const Checksum256 set{{7, 7, 7}};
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
      const DeltaSetRef other{.through = through, .id = Checksum256{{8}}};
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
   const Checksum256 first{{7, 7, 7}};
   const Checksum256 second{{8, 8, 8}};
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
   const Checksum256 set{{7, 7, 7}};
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
   boot(nodes[0], ConsensusData{CftConsensus{{Producer{prod, claimOf(ecc->key())}}}}, true);
   runFor(ctx, 5s);
   nodes.connect_all();
   runFor(ctx, 2s);
   REQUIRE(nodes[1].chain().get_head_state()->blockId() ==
           nodes[0].chain().get_head_state()->blockId());
   Logged            logged;
   const Checksum256 set{{7, 7, 7}};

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
   CHECK(*claim == claimOf(ecc->key()));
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
   const Checksum256 set{{7, 7, 7}};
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
   const Checksum256 set{{7, 7, 7}};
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

// What a node gives a node that joins by the attested set
// (delta-set-attestation.md, section 5, steps 1 and 2; section 10): on a
// chain whose producers changed once before the set was revealed, from
// each consensus to the other. The proof has the header of the chain's
// first block, then those of the change, the last with the proof the
// outgoing producers give of it; then the record of the revealing block.
// The twin of the proof's part of rust/node/psinode/src/delta_proof.rs
// (build, build_before, keep, kept, forget_kept).
TEST_CASE("delta attest: the proof a node gives a joiner", "[delta-attest][node][delta-proof]")
{
   TEST_START(logger);
   const bool bftFirst = GENERATE(false, true);
   INFO((bftFirst ? "BFT, then CFT" : "CFT, then BFT"));
   const ConsensusData     start  = bftFirst ? bft("a", "b", "c", "d") : cft("a", "b", "c");
   const ConsensusData     change = bftFirst ? cft("a", "b", "c") : bft("a", "b", "c", "d");
   boost::asio::io_context ctx;
   NodeSet<any_node>       nodes(ctx);
   for (std::string_view name : {"a", "b", "c", "d"})
      nodes.add(AccountNumber{name});
   nodes.connect_all();
   boot(nodes[0], start);
   runFor(ctx, 15s);
   // (nothing is attested: there is nothing to give)
   for (auto& n : nodes.nodes)
   {
      CHECK(!delta_proof::build(n->system->sharedDatabase).has_value());
      CHECK(!delta_proof::adminRead(n->system->sharedDatabase, "newest").has_value());
   }
   setProducers(nodes.getBlockContext(), change);
   runFor(ctx, 15s);
   REQUIRE(!nodes[0].chain().get_head_state()->nextProducers);

   // The change, as the node's record of it has it
   ProducerChangeRecord changed;
   {
      const auto records = nodes[0].chain().lightRecords(DbId::producerChange);
      REQUIRE(records.size() == 2);
      changed = psio::from_pssz<ProducerChangeRecord>(records[1].second);
      REQUIRE(changed.start > 2);
   }
   const auto through = irreversibleOnAll(nodes);
   REQUIRE(through > changed.end);
   const Checksum256 set{{7, 7, 7}};
   const DeltaSetRef ref{.through = through, .id = set};
   for (auto& n : nodes.nodes)
      n->node.delta_set_finished(through, set);
   REQUIRE(waitAttested(ctx, nodes, through, 30s));
   runFor(ctx, 5s);

   std::optional<DeltaSetProof> first;
   for (auto& n : nodes.nodes)
   {
      INFO("node " << n->node.producer_name().str());
      auto& node   = n->node;
      auto& shared = n->system->sharedDatabase;
      REQUIRE(node.delta_set_attested().has_value());
      const auto revealedAt = node.delta_set_attested()->first;
      const auto record     = provenReveal(node, revealedAt, ref);
      CHECK(record.proofKind ==
            (bftFirst ? DeltaRevealRecord::endSignature : DeltaRevealRecord::blockConfirm));
      const auto proof = proofOf(*n, record);

      // Step 1's headers: the first block, then the start, the commit
      // and the end of the change (one block may be two of them)
      std::vector<BlockNum> expected{2};
      for (BlockNum num : {changed.start, changed.commit, changed.end})
         if (num > expected.back())
            expected.push_back(num);
      REQUIRE(proof.changes.size() == expected.size());
      for (std::size_t i = 0; i < expected.size(); ++i)
      {
         const auto block = psio::from_pssz<SignedBlock>(proof.changes[i]);
         INFO("header " << i << ", of block " << expected[i]);
         CHECK(block.block.header.blockNum == expected[i]);
         if (expected[i] == changed.start)
         {
            // (with the verify services of the producers it brings in,
            // where the header has them: not the bytes of a light record)
            CHECK(block.block.header.newConsensus.has_value());
            const auto whole = node.chain().get_block_by_num(changed.start);
            REQUIRE(whole.has_value());
            CHECK(psio::to_pssz(block.block.header) ==
                  psio::to_pssz((*whole)->block().header().unpack()));
         }
         if (expected[i] != changed.end)
         {
            // (the first block ends its own change, and is proven by
            // nothing: the operator names it)
            if (expected[i] != 2)
               CHECK(block.signature.empty());
            CHECK(!block.auxConsensusData.has_value());
         }
         else if (bftFirst)
         {
            // The end, with what proves it: under BFT a BlockConfirm of
            // the block that commits the change
            CHECK(block.signature.empty());
            REQUIRE(block.auxConsensusData.has_value());
            CHECK(*block.auxConsensusData == changed.proof);
            CHECK(ForkDb::confirmBlockNum(*block.auxConsensusData) ==
                  std::optional{changed.commit});
         }
         else
         {
            // under CFT the signature of the end block's producer
            CHECK(!block.auxConsensusData.has_value());
            CHECK(block.signature == changed.proof);
            const auto whole = node.chain().get_block_by_num(changed.end);
            REQUIRE(whole.has_value());
            CHECK(block.signature == (*whole)->signature().unpack());
         }
      }

      // Of the newest set from before a block: this one, or none
      CHECK(delta_proof::build(shared, through + 1) == std::optional{proof});
      CHECK(!delta_proof::build(shared, through).has_value());
      const auto packed = psio::to_pssz(proof);
      CHECK(delta_proof::adminRead(shared, "before/" + std::to_string(through + 1)) ==
            std::optional{packed});
      CHECK(!delta_proof::adminRead(shared, "before/" + std::to_string(through)).has_value());
      CHECK(delta_proof::adminRead(shared, "before/4294967295") == std::optional{packed});
      // (a number as it is written, and nothing else)
      const auto number = std::to_string(through + 1);
      for (const std::string& rest : std::vector<std::string>{
               "", "newer", "newest/", "before", "before/", "before/+" + number,
               "before/0" + number, "before/" + number + "/", "before/4294967296", "before/-1",
               "Before/" + number})
      {
         INFO("rest: " << rest);
         CHECK(!delta_proof::adminRead(shared, rest).has_value());
      }
      // What psinode's server answers the two targets with
      // (http::deltaStreamConfig, handle_request.cpp)
      {
         const auto config = http::deltaStreamConfig(shared, std::filesystem::path{}, 0ms);
         REQUIRE(static_cast<bool>(config->proof));
         CHECK(config->proof("newest") == std::optional{packed});
         CHECK(config->proof("before/" + std::to_string(through + 1)) == std::optional{packed});
         CHECK(!config->proof("before/" + std::to_string(through)).has_value());
         CHECK(http::deltaSetProofTarget == "/native/admin/rs/delta-set-proof/");
      }
      // Every node gives the same headers of the changes
      if (!first)
         first = proof;
      else
         CHECK(proof.changes == first->changes);
   }
   REQUIRE(first.has_value());
   const auto& proof = *first;

   // Steps 1 and 2 of a join by the attested set: a node with no state
   // that knows the id of the chain's first block, and nothing else,
   // accepts the proof a node made.
   const auto genesis = nodes[0].chain().get_block_id(2);
   const auto proven  = ForkDb::readLightHeader(proof.reveal.headers.back()).header.blockNum;
   {
      const auto result = checked(genesis, proof);
      INFO("refused with: " << result.refused);
      REQUIRE(result.found.has_value());
      CHECK(result.found->reveal == proof.reveal.reveal);
      CHECK(result.found->revealId == nodes[0].chain().get_block_id(proof.reveal.reveal));
      CHECK(result.found->set == ref);
      CHECK(result.found->proven == proven);
      CHECK(result.found->changes == 2);
   }
   // And refuses it when any part of it is not the chain's.
   {
      auto refused = [&](const DeltaSetProof& bad, std::string_view why, std::string_view what)
      { refusedFor(genesis, bad, why, what); };
      refusedFor(sha256("another chain", 13), proof, "not at the chain's first block",
                 "another chain");
      // A change of the producers left out: the revealing block is not
      // under the producers the headers lead to.
      {
         auto bad = proof;
         bad.changes.resize(1);
         refused(bad, "a change of the producers is missing or under way", "a change left out");
         bad.changes.clear();
         refused(bad, "the proof has no header of the chain's first block", "no header at all");
      }
      // The headers stop inside the change.
      {
         auto bad = proof;
         bad.changes.resize(2);
         refused(bad, "end inside a change of the producers", "the headers stop in the change");
      }
      // Headers out of order, a header that is not exactly a block, a
      // first header that is not the first block.
      {
         auto bad = proof;
         bad.changes.push_back(bad.changes.back());
         refused(
             bad,
             "the headers of the proof are out of order at block " + std::to_string(changed.end),
             "a header twice");
         // (a byte after a block would be a byte of its signature: the
         // bytes of another block, and exactly its packing)
         bad = proof;
         bad.changes[1].resize(bad.changes[1].size() / 2);
         refused(bad, "header 1 of the proof: ", "half a header");
         bad            = proof;
         bad.changes[1] = {1, 2, 3};
         refused(bad, "header 1 of the proof: ", "bytes that are no block");
         bad = proof;
         bad.changes.erase(bad.changes.begin());
         refused(bad, "the proof begins at block " + std::to_string(changed.start),
                 "without the first block");
      }
      // A header without the root of the deployment tree
      // (doc/consensus/deployment-directory.md, section 2): a header of a
      // change, and each header of the reveal
      {
         auto bad   = proof;
         auto block = psio::from_pssz<SignedBlock>(bad.changes[1]);
         REQUIRE(block.block.header.deploymentRoot.has_value());
         block.block.header.deploymentRoot.reset();
         bad.changes[1] = psio::to_pssz(block);
         refused(bad, "the header has no deploymentRoot", "a header of a change without the root");
      }
      for (std::size_t index = 0; index < proof.reveal.headers.size(); ++index)
      {
         auto bad    = proof;
         auto header = ForkDb::readLightHeader(bad.reveal.headers[index]).header;
         header.deploymentRoot.reset();
         bad.reveal.headers[index] = ForkDb::lightHeaderBytes(header);
         refused(bad, "the header has no deploymentRoot",
                 "header " + std::to_string(index) + " of the reveal without the root");
      }
      // The end of the change without what proves it.
      if (bftFirst)
      {
         auto bad = proof;
         auto end = psio::from_pssz<SignedBlock>(bad.changes.back());
         REQUIRE(end.auxConsensusData.has_value());
         auto confirm = psio::from_pssz<BlockConfirm>(*end.auxConsensusData);
         REQUIRE(confirm.nextCommits.has_value());
         // (a confirm of the old producers alone)
         confirm.nextCommits.reset();
         end.auxConsensusData = psio::to_pssz(confirm);
         bad.changes.back()   = psio::to_pssz(end);
         refused(bad, "nextCommits required during joint consensus",
                 "a confirm of the old producers alone");
         end.auxConsensusData.reset();
         bad.changes.back() = psio::to_pssz(end);
         refused(bad, "Consensus data missing for producer change", "the end without a confirm");
      }
      // The proof of the revealing block.
      if (proof.reveal.proofKind == DeltaRevealRecord::blockConfirm)
      {
         const auto real = psio::from_pssz<BlockConfirm>(proof.reveal.proof);
         REQUIRE(real.blockNum == proven);
         REQUIRE(real.commits.size() >= 3);
         auto with = [&](const BlockConfirm& confirm)
         {
            auto bad         = proof;
            bad.reveal.proof = psio::to_pssz(confirm);
            return bad;
         };
         // By too few, by one that is no producer, by one named twice,
         // out of order, of another block, and bytes that are no confirm
         auto few = real;
         few.commits.resize(2);
         refused(with(few), "Not enough confirmations", "a confirm by two of four");
         auto stranger                    = real;
         stranger.commits.back().producer = AccountNumber{"zz"};
         refused(with(stranger), "Not a valid producer: zz", "a confirm by a stranger");
         auto twice       = real;
         twice.commits[1] = twice.commits[0];
         refused(with(twice), "Confirmations must be ordered by producer", "one producer twice");
         auto unordered = real;
         std::swap(unordered.commits[0], unordered.commits[1]);
         refused(with(unordered), "Confirmations must be ordered by producer", "out of order");
         auto other = real;
         --other.blockNum;
         refused(with(other), "the BlockConfirm of the proof is of another block",
                 "a confirm of the block before");
         auto bad         = proof;
         bad.reveal.proof = {1, 2, 3};
         refused(bad, "BlockConfirm: ", "bytes that are no confirm");
         // The kind of the other consensus, and none
         bad                  = proof;
         bad.reveal.proofKind = DeltaRevealRecord::endSignature;
         refused(bad, "the proof is not of the kind the producers' consensus gives",
                 "a signature where a confirm is due");
      }
      else
      {
         // Under CFT the last header commits the revealing block
         auto bad = proof;
         if (bad.reveal.headers.size() > 1)
         {
            bad.reveal.headers.pop_back();
            refused(bad,
                    "block " + std::to_string(proven - 1) +
                        " does not commit the revealing block " +
                        std::to_string(proof.reveal.reveal),
                    "without the header that commits it");
         }
         bad                  = proof;
         bad.reveal.proofKind = DeltaRevealRecord::blockConfirm;
         refused(bad, "the proof is not of the kind the producers' consensus gives",
                 "a confirm where a signature is due");
      }
      {
         auto bad             = proof;
         bad.reveal.proofKind = DeltaRevealRecord::none;
         refused(bad, "the proof is not of the kind the producers' consensus gives",
                 "a record without a proof");
         bad.reveal.proofKind = 7;
         refused(bad, "the proof is not of the kind the producers' consensus gives",
                 "a kind there is none of");
      }
      // Another set than the header names.
      {
         auto bad      = proof;
         bad.reveal.id = sha256("another set", 11);
         refused(bad, "does not name the delta set the proof is for", "another set id");
         bad = proof;
         ++bad.reveal.through;
         refused(bad, "does not name the delta set the proof is for", "another checkpoint");
      }
      // A header that reveals nothing, headers that are not a chain, no
      // headers, too many.
      {
         auto bad = proof;
         bad.reveal.headers.clear();
         refused(bad, "the proof has no headers from its revealing block, or too many",
                 "no header");
         bad = proof;
         bad.reveal.headers.resize(ProducerChangeRecord::maxFinalityDistance + 2,
                                   bad.reveal.headers.back());
         refused(bad, "the proof has no headers from its revealing block, or too many",
                 "258 headers");
         bad                   = proof;
         bad.reveal.reveal     = proof.reveal.reveal + 1;
         bad.reveal.headers[0] = lightHeader(nodes[0], proof.reveal.reveal + 1);
         refused(bad, "does not name the delta set the proof is for",
                 "from the block after the revealing one");
         bad = proof;
         bad.reveal.headers.push_back(bad.reveal.headers.front());
         refused(bad,
                 "the header of block " + std::to_string(proof.reveal.reveal) +
                     " does not build on the one before it",
                 "headers that are not a chain");
         bad = proof;
         bad.reveal.headers.insert(bad.reveal.headers.begin() + 1,
                                   lightHeader(nodes[0], proof.reveal.reveal + 2));
         refused(bad,
                 "the header of block " + std::to_string(proof.reveal.reveal + 2) +
                     " does not build on the one before it",
                 "a header left out");
      }
      // A revealing block that is not after the last change: its
      // producers are not the ones the headers lead to.
      {
         auto bad           = proof;
         bad.reveal.reveal  = changed.end;
         bad.reveal.headers = {lightHeader(nodes[0], changed.end)};
         refused(bad,
                 "the revealing block " + std::to_string(changed.end) +
                     " is not after the last change of the producers (block " +
                     std::to_string(changed.end) + ")",
                 "a reveal at the end of the change");
      }
      // The revealing block as the next block after the last header of
      // a change: it builds on that header (gofractally/psibase#2502).
      // The chain's block there names no delta set; one that does not
      // build on the header before it is refused for that first.
      {
         auto bad           = proof;
         bad.reveal.reveal  = changed.end + 1;
         bad.reveal.headers = {lightHeader(nodes[0], changed.end + 1)};
         refused(bad, "does not name the delta set the proof is for",
                 "a reveal at the block after the end of the change");
         auto other     = psio::from_pssz<BlockHeader>(bad.reveal.headers[0]);
         other.previous = sha256("another block", 13);
         bad.reveal.headers[0] = psio::to_pssz(other);
         refused(bad,
                 std::string(snapshotHeaderDoesNotLink) + std::to_string(changed.end),
                 "a reveal that does not build on the end of the change");
      }
      // A header of the right number under other producers
      {
         auto bad             = proof;
         auto other           = psio::from_pssz<BlockHeader>(bad.reveal.headers[0]);
         other.consensusState = sha256("other producers", 15);
         bad.reveal.headers.resize(1);
         bad.reveal.headers[0] = psio::to_pssz(other);
         refused(bad, "a change of the producers is missing or under way",
                 "a header under other producers");
      }
      // A database with a state is not checked from the first block.
      CHECK(refusal([&] { verifyDeltaProof(nodes[0].chain(), genesis, proof); }) ==
            "the database has a state: the headers are checked from the chain's first block");
   }

   // A node that joined by it keeps it: the headers it was given under
   // the key of block 0, the record under its block. It has it again as
   // it was given, for a join that is continued; it gives none on, having
   // no block after the set's checkpoint.
   {
      auto joiner = emptyDatabase();
      CHECK(!delta_proof::kept(joiner).has_value());
      CHECK(!delta_proof::build(joiner).has_value());
      delta_proof::keep(joiner, proof);
      CHECK(revealRows(joiner) == 2);
      {
         auto writer = joiner.createWriter();
         CHECK(joiner.kvGetSubjective(*writer, DbId::deltaReveal, delta_proof::inheritedKey()) ==
               std::optional{psio::to_pssz(proof.changes)});
         CHECK(joiner.kvGetSubjective(*writer, DbId::deltaReveal,
                                      psio::to_key(proof.reveal.reveal)) ==
               std::optional{psio::to_pssz(proof.reveal)});
         CHECK(delta_proof::inheritedKey() == std::vector<char>{0, 0, 0, 0});
      }
      CHECK(delta_proof::kept(joiner) == std::optional{proof});
      CHECK(!delta_proof::build(joiner).has_value());
      // Once it has the block after the checkpoint, it gives what it was
      // given: the record, on the headers it holds no block log of
      logBlock(joiner, through + 1);
      CHECK(delta_proof::build(joiner) == std::optional{proof});
      CHECK(delta_proof::kept(joiner) == std::optional{proof});
      // (and the next joiner accepts it from this node as from the first)
      {
         const auto passedOn = delta_proof::build(joiner);
         REQUIRE(passedOn.has_value());
         CHECK(checked(genesis, *passedOn).found.has_value());
      }
      // A joiner that takes an older set forgets the one it kept
      delta_proof::forgetKept(joiner);
      CHECK(revealRows(joiner) == 0);
      CHECK(!delta_proof::kept(joiner).has_value());
      CHECK(!delta_proof::build(joiner).has_value());
      // A joiner keeps one proof, the one it was given last: what it
      // kept before, of a newer set too, is gone with its headers. (The
      // older proof is made of this one: an earlier revealing block and
      // other headers before it. Nothing here checks a proof.)
      auto older = proof;
      REQUIRE(older.reveal.reveal > 2);
      --older.reveal.reveal;
      if (older.changes.size() > 1)
         older.changes.pop_back();
      else
         older.changes.push_back(older.changes.front());
      REQUIRE(older.changes != proof.changes);
      delta_proof::keepAlone(joiner, proof);
      CHECK(delta_proof::kept(joiner) == std::optional{proof});
      delta_proof::keepAlone(joiner, older);
      CHECK(delta_proof::kept(joiner) == std::optional{older});
      CHECK(revealRows(joiner) == 2);
   }
   // A node that holds the record and not the headers before it: it
   // joined after the chain's first producers, and says so
   {
      auto joiner = emptyDatabase();
      auto writer = joiner.createWriter();
      joiner.kvPutSubjective(*writer, DbId::deltaReveal, psio::to_key(proof.reveal.reveal),
                             psio::to_pssz(proof.reveal));
      CHECK(!delta_proof::build(joiner).has_value());
      logBlock(joiner, through + 1);
      CHECK(refusal([&] { delta_proof::build(joiner); }) ==
            "this node has no record of the chain's first producers (it joined after them)");
      // (and gives a joiner nothing)
      CHECK(!delta_proof::adminRead(joiner, "newest").has_value());
      // With the record of a change it has no block of
      joiner.kvPutSubjective(*writer, DbId::producerChange, psio::to_key(changed.start),
                             psio::to_pssz(changed));
      CHECK(refusal([&] { delta_proof::build(joiner); }) ==
            "block " + std::to_string(changed.start) +
                ", of the change of the producers that began at block " +
                std::to_string(changed.start) + ", is not in this node's block log");
   }
   // Proofs that are made wrong, for the tests of the check
   {
      // (the producers of this chain sign nothing, and where there is no
      // signature there is none to change: one is put where it would be)
      CHECK(delta_proof::forged(proof, "bad-signature") == proof);
      auto with = proof;
      if (with.reveal.proofKind == DeltaRevealRecord::blockConfirm)
      {
         auto confirm = psio::from_pssz<LightBlockConfirm>(with.reveal.proof);
         REQUIRE(!confirm.commits.empty());
         confirm.commits.front().signature = {1, 2, 3};
         with.reveal.proof                 = psio::to_pssz(confirm);
      }
      else
         with.reveal.proof = {1, 2, 3};
      const auto bad = delta_proof::forged(with, "bad-signature");
      CHECK(bad.changes == with.changes);
      CHECK(bad.reveal.headers == with.reveal.headers);
      CHECK(bad.reveal.proofKind == with.reveal.proofKind);
      // One bit of it is another: the last byte of the signature
      REQUIRE(bad.reveal.proof.size() == with.reveal.proof.size());
      std::size_t differing = 0;
      for (std::size_t i = 0; i < bad.reveal.proof.size(); ++i)
         if (bad.reveal.proof[i] != with.reveal.proof[i])
         {
            ++differing;
            CHECK(with.reveal.proof[i] == 3);
            CHECK(bad.reveal.proof[i] == 2);
         }
      CHECK(differing == 1);
      const auto other = delta_proof::forged(proof, "other-set");
      CHECK(other.reveal.id != proof.reveal.id);
      CHECK(other.reveal.proof == proof.reveal.proof);
      REQUIRE(other.reveal.headers.size() == proof.reveal.headers.size());
      std::optional<BlockInfo> before;
      for (const auto& header : other.reveal.headers)
      {
         const auto info = ForkDb::readLightHeader(header);
         if (before)
            CHECK(info.header.previous == before->blockId);
         else
            CHECK(info.header.deltaSet ==
                  std::optional{DeltaSetRef{.through = through, .id = other.reveal.id}});
         before = info;
      }
      CHECK(delta_proof::forged(proof, "nothing") == proof);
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
   const Checksum256 set{{7, 7, 7}};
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

// ---- a producer's key changes before its commit is in the chain ----
// (gofractally/psibase#2496)
//
// A commit is verified with the key its producer has in the block that
// takes it (C1). One signed with the key the producer had, which no block
// took before the header that ends the change of its key, verifies in no
// block any more; offered again as it is, it would be dropped for ever,
// and with every producer's commit needed the checkpoint would never be
// attested.

// Every producer commits to a checkpoint with its first key, and the
// keys change before any block has the commits. Each producer signs its
// commit again with its second key, a node that holds the first one
// takes the second in its place, and the checkpoint is attested. The
// twin of a_commit_is_signed_again_when_the_key_of_its_producer_changes
// (rust/node/psinode/tests/consensus_sim/attest.rs).
TEST_CASE("delta attest: a commit is signed again when the key of its producer changes",
          "[delta-attest][node][key-rotation]")
{
   TEST_START(logger);
   KeyedThree f;
   auto&      ctx   = f.ctx;
   auto&      nodes = f.nodes;
   // (no leader puts commits in its blocks until the change has ended)
   f.leaveOut(true);
   const auto through = irreversibleOnAll(nodes);
   const Checksum256 set{{7, 7, 7}};
   const DeltaSetRef ref{.through = through, .id = set};
   for (std::size_t i = 0; i < 3; ++i)
      REQUIRE(f.keyOf(i) == 'o');
   for (auto& n : nodes.nodes)
      n->node.delta_set_finished(through, set);
   runFor(ctx, 2s);
   std::map<AccountNumber, DeltaCommit> signedFirst;
   for (auto& n : nodes.nodes)
   {
      CHECK(n->node.delta_attest_state().commitsMade == 1);
      REQUIRE(n->node.chain().getDeltaCommitsHeld().size() == 3);
      for (const auto& held : n->node.chain().getDeltaCommitsHeld())
      {
         REQUIRE(held.through == through);
         auto [pos, isNew] = signedFirst.try_emplace(held.producer, held);
         CHECK(pos->second == held);
      }
   }
   REQUIRE(signedFirst.size() == 3);

   Logged     logged;
   const auto from      = nodes[0].chain().get_head_state()->blockNum();
   const auto announced = f.changeKeys();
   REQUIRE(through < announced);
   f.untilEnded();
   runFor(ctx, 3s);
   for (auto& n : nodes.nodes)
   {
      INFO("node " << n->node.producer_name().str());
      CHECK(n->node.delta_attest_state().commitsMade == 1);
      CHECK(n->node.delta_attest_state().commitsSignedAgain == 1);
      // each node holds the three, signed with the second keys: to the
      // same set, and not the bytes signed first
      const auto& held = n->node.chain().getDeltaCommitsHeld();
      REQUIRE(held.size() == 3);
      for (const auto& commit : held)
      {
         const auto& before = signedFirst.at(commit.producer);
         CHECK(commit.through == through);
         CHECK(commit.commit == before.commit);
         CHECK(commit.proof != before.proof);
      }
   }
   // (no block had a commit, and nothing was dropped: what was held gave
   // way)
   CHECK(attestOf(nodes[0], from).commits.empty());
   CHECK(logged.count(" is dropped: ") == 0);
   CHECK(logged.count(" held under the key it had is replaced by one under the key it has") == 9);

   // The leaders take what they hold again: a block has the three
   // commits, every node took it (each verified them, C1), and the set is
   // attested
   f.leaveOut(false);
   REQUIRE(waitAttested(ctx, nodes, through, 30s));
   const auto chain = attestOf(nodes[0], from);
   REQUIRE(chain.commits.size() == 3);
   for (const auto& [num, commit] : chain.commits)
   {
      CHECK(commit.through == through);
      CHECK(commit.commit == deltaCommitHash(set, commit.producer, through));
      CHECK(commit.proof != signedFirst.at(commit.producer).proof);
   }
   for (auto& n : nodes.nodes)
   {
      CHECK(n->node.chain().deltaAttestAtHead().revealed == std::optional{ref});
      // signed again once, and not again when nothing changes
      CHECK(n->node.delta_attest_state().commitsSignedAgain == 1);
   }
   f.oneHead();
}

// What a node holds of a producer for a checkpoint gives way to another
// commit only when the held one was taken under a key the producer no
// longer has and the new one verifies. The twin of
// a_held_commit_gives_way_only_when_its_key_is_gone_and_the_new_one_verifies.
TEST_CASE(
    "delta attest: a held commit gives way only when its key is gone and the new one verifies",
    "[delta-attest][node][key-rotation]")
{
   TEST_START(logger);
   KeyedThree f;
   auto&      ctx   = f.ctx;
   auto&      nodes = f.nodes;
   f.leaveOut(true);
   const auto          through = irreversibleOnAll(nodes);
   const AccountNumber b{"b"};
   // b's commit to the set `id`, signed by b's node with one of its keys
   const auto make = [&](const std::shared_ptr<OpenSSLProver>& key, std::uint8_t id)
   { return nodes[1].chain().makeDeltaCommit(b, claimOf(key->key()), through, Checksum256{{id}}); };
   const auto heldOfB = [&]
   {
      std::vector<DeltaCommit> result;
      for (const auto& held : nodes[0].chain().getDeltaCommitsHeld())
         if (held.producer == b)
            result.push_back(held);
      return result;
   };
   const auto hold = [&](const DeltaCommit& commit)
   { return nodes[0].chain().holdDeltaCommit(commit); };
   const auto first      = make(f.oldKeys[1], 1);
   const auto firstOther = make(f.oldKeys[1], 2);
   REQUIRE(first != firstOther);
   CHECK(hold(first));
   // the same again, and another that verifies: the held one stays
   CHECK(!hold(first));
   CHECK(!hold(firstOther));
   CHECK(heldOfB() == std::vector{first});

   f.changeKeys();
   f.untilEnded();
   runFor(ctx, 2s);
   // one that does not verify under the key b has now is refused, and
   // the held one stays
   CHECK_THROWS(hold(firstOther));
   CHECK(heldOfB() == std::vector{first});
   // one that does takes its place
   const auto second = make(f.newKeys[1], 1);
   CHECK(hold(second));
   CHECK(heldOfB() == std::vector{second});
   // and is not replaced in its turn while it verifies
   const auto secondOther = make(f.newKeys[1], 2);
   CHECK(!hold(secondOther));
   CHECK(!hold(first));
   CHECK(heldOfB() == std::vector{second});
}

// Which blocks are within a change (C9), block by block: the change is
// announced by block A and ended by the header of block E (the first
// whose commitNum is at or above A). The state after each of A..E has
// the change pending, E included: the block after E is the one that
// promotes. `changes` is A..E. A checkpoint at E is not attested, and the
// leader says that it leaves its commits out; one at E + 1 is. The twin
// of the_block_whose_header_ends_a_change_is_within_it_and_the_next_is_not
// (doc/consensus/delta-set-attestation.md, section 9, "The blocks inside
// a change").
TEST_CASE("delta attest: the block whose header ends a change is within it and the next is not",
          "[delta-attest][node][key-rotation]")
{
   TEST_START(logger);
   KeyedThree f;
   auto&      ctx   = f.ctx;
   auto&      nodes = f.nodes;
   Logged     logged;
   const auto asked = f.changeKeys();
   // (block, commitNum of its header, the header state has a next set,
   // the state after the block has consensus.next)
   struct Seen
   {
      BlockNum num;
      BlockNum commitNum;
      bool     headerNext;
      bool     pending;
   };
   std::vector<Seen> seen;
   for (int after = 0; after < 4;)
   {
      runFor(ctx, 50ms);
      const auto* head = nodes[0].chain().get_head_state();
      if (!seen.empty() && seen.back().num == head->blockNum())
         continue;
      REQUIRE((seen.empty() || seen.back().num + 1 == head->blockNum()));
      const bool pending = nodes[0].chain().deltaAttestChangesAtHead().first;
      seen.push_back(
          {head->blockNum(), head->info.header.commitNum, !!head->nextProducers, pending});
      if (std::ranges::any_of(seen, &Seen::pending) && !pending)
         ++after;
      REQUIRE(seen.size() < 60);
   }
   const auto changes   = nodes[0].chain().deltaAttestChangesAtHead().second;
   const auto announced = std::ranges::find_if(seen, &Seen::pending)->num;
   const auto ended     = std::ranges::find_if(seen.rbegin(), seen.rend(), &Seen::pending)->num;
   const auto inChanges = [&](BlockNum num)
   {
      return std::ranges::any_of(
          changes, [&](const ProducerChangeBlocks& c) { return c.first <= num && num <= c.last; });
   };
   {
      std::ostringstream out;
      for (const auto& row : seen)
         out << "block " << row.num << ": commitNum " << row.commitNum
             << (row.num == announced ? " (announces)"
                 : row.num == ended   ? " (its header ends the change)"
                                      : "")
             << "; the header state " << (row.headerNext ? "has" : "has not")
             << " a next set; the state after it " << (row.pending ? "has" : "has not")
             << " consensus.next; " << (inChanges(row.num) ? "in" : "not in") << " `changes`\n";
      out << "changes:";
      for (const auto& c : changes)
         out << " [" << c.first << ", " << c.last << "]";
      WARN(out.str());
   }
   CHECK(announced == asked);
   // the header of `ended` is the first whose commitNum reaches the
   // announcing block
   const auto commitNum = [&](BlockNum num)
   { return std::ranges::find(seen, num, &Seen::num)->commitNum; };
   CHECK(commitNum(ended) >= announced);
   for (BlockNum num = announced + 1; num < ended; ++num)
      CHECK(commitNum(num) < announced);
   // the header state and the status row agree on every block
   for (const auto& row : seen)
      CHECK(row.headerNext == row.pending);
   // `changes` has exactly the blocks announced..ended of this change
   CHECK(std::ranges::any_of(changes, [&](const ProducerChangeBlocks& c)
                             { return c.first == announced && c.last == ended; }));
   CHECK(!inChanges(announced - 1));
   CHECK(!inChanges(ended + 1));

   // a checkpoint at the block whose header ends the change: its commits
   // are held and never enter a block
   for (int i = 0; i < 300 && irreversibleOnAll(nodes) <= ended + 1; ++i)
      runFor(ctx, 100ms);
   REQUIRE(irreversibleOnAll(nodes) > ended + 1);
   const Checksum256 atEnd{{7, 7, 7}}, afterEnd{{8, 8, 8}};
   for (auto& n : nodes.nodes)
      n->node.delta_set_finished(ended, atEnd);
   runFor(ctx, 8s);
   for (auto& n : nodes.nodes)
   {
      INFO("node " << n->node.producer_name().str());
      CHECK(!n->node.delta_set_attested().has_value());
      CHECK(n->node.chain().deltaAttestAtHead().commits.empty());
   }
   // (said once, by the node that makes the blocks)
   CHECK(logged.count("Delta commits for block " + std::to_string(ended) +
                      " are left out of this node's blocks (3 held): the block is within a "
                      "change of the producers that began at block " +
                      std::to_string(announced) + ", so its set is not attested") == 1);
   CHECK(logged.count(" are left out of this node's blocks (") == 1);
   // one at the block after it is attested
   for (auto& n : nodes.nodes)
      n->node.delta_set_finished(ended + 1, afterEnd);
   REQUIRE(waitAttested(ctx, nodes, ended + 1, 30s));
   for (auto& n : nodes.nodes)
      CHECK(n->node.chain().deltaAttestAtHead().revealed ==
            std::optional{DeltaSetRef{.through = ended + 1, .id = afterEnd}});
   f.oneHead();
}

// The same change of every producer's key with nothing held back, for
// each checkpoint from two blocks before the change to two after it,
// told to the producers at each of the four heads after it. Block S
// announces the change and E is the block whose header ends it: S to E
// are within the change, and from E on a commit is checked with the
// second key.
//
// - A checkpoint within the change is not attested, and the leader says
//   that it leaves its commits out.
// - Every other one is attested, whichever key its commits were signed
//   with first: one block has the three commits and reveals the set, and
//   a commit in it is the one its producer signed first exactly when the
//   key it was signed with is the key that block checks with. (The
//   producers told at head E-1 sign with the first keys while the block
//   on E-1 is open; the first block that can take the commits is built
//   on E, which checks with the second. Before #2496 was closed those
//   commits reached no block.)
//
// Each row is printed: what was signed with which key, what the block
// checks with, where the commits are.
TEST_CASE("delta attest: the checkpoints around a change of every producer's key",
          "[delta-attest][node][key-rotation]")
{
   TEST_START(logger);
   struct Row
   {
      int checkpoint;  // against S
      int told;        // the head, against S
   };
   const Row         row = GENERATE(from_range(
       []
       {
          std::vector<Row> rows;
          for (int c = -2; c <= 4; ++c)
             for (int t = c + 1; t <= c + 4; ++t)
                rows.push_back({c, t});
          return rows;
       }()));
   KeyedThree        f;
   auto&             ctx   = f.ctx;
   auto&             nodes = f.nodes;
   Logged            logged;
   const BlockNum    S          = f.changeKeys();
   const BlockNum    checkpoint = S + row.checkpoint;
   const BlockNum    tellAt     = S + row.told;
   const Checksum256 set{{7, 7, 7}};
   const DeltaSetRef ref{.through = checkpoint, .id = set};

   // What node a's chain says as it grows
   std::map<BlockNum, BlockNum> commitNumOf;
   std::map<BlockNum, char>     keyAfter;
   bool                         withinAChange = false;
   // What each producer signed first, and with which key
   std::map<AccountNumber, DeltaCommit> signedFirst;
   std::map<AccountNumber, char>        signedWith;
   BlockNum                             toldAt = 0;
   for (int i = 0; i < 300; ++i)
   {
      runFor(ctx, 100ms);
      const auto* head              = nodes[0].chain().get_head_state();
      commitNumOf[head->blockNum()] = head->info.header.commitNum;
      keyAfter[head->blockNum()]    = f.keyOf(0);
      for (const auto& range : nodes[0].chain().deltaAttestChangesAtHead().second)
         if (range.first <= checkpoint && checkpoint <= range.last)
            withinAChange = true;
      if (toldAt == 0 &&
          std::ranges::all_of(nodes.nodes, [&](auto& n)
                              { return n->node.chain().get_head_state()->blockNum() >= tellAt; }))
      {
         toldAt = head->blockNum();
         for (std::size_t k = 0; k < 3; ++k)
         {
            const auto name  = f.name(k);
            signedWith[name] = f.keyOf(k);
            nodes[k].delta_set_finished(checkpoint, set);
            for (const auto& held : nodes[k].chain().getDeltaCommitsHeld())
               if (held.producer == name && held.through == checkpoint)
                  signedFirst.insert_or_assign(name, held);
         }
      }
   }
   REQUIRE(toldAt != 0);
   REQUIRE(signedFirst.size() == 3);

   // The change: announced by S, ended by E's header
   BlockNum E = 0;
   for (const auto& [num, commitNum] : commitNumOf)
      if (num >= S && commitNum >= S && E == 0)
         E = num;
   REQUIRE(E > S);
   for (const auto& [num, key] : keyAfter)
   {
      INFO("the key a commit is checked with after head " << num << ", E is " << E);
      CHECK(key == (num < E ? 'o' : 'n'));
   }
   REQUIRE(f.ended());
   CHECK(withinAChange == (S <= checkpoint && checkpoint <= E));

   const auto chain    = attestOf(nodes[0], S - 3);
   const bool attested = std::ranges::all_of(nodes.nodes,
                                             [&](auto& n)
                                             {
                                                const auto& got = n->node.delta_set_attested();
                                                return got && got->second == ref;
                                             });
   const auto about    = [&](BlockNum num)
   {
      return "S" + std::string(num >= S ? "+" : "-") + std::to_string(num >= S ? num - S : S - num);
   };
   std::ostringstream out;
   out << "S = " << S << ", E = " << about(E) << "; checkpoint " << about(checkpoint)
       << (withinAChange ? " (within the change)" : "") << ", told at head " << about(toldAt)
       << ", signed with ";
   for (std::size_t k = 0; k < 3; ++k)
      out << signedWith[f.name(k)];
   out << "; the first block that can take the commits, " << about(toldAt + 2) << ", checks with "
       << (keyAfter.count(toldAt + 1) ? keyAfter[toldAt + 1] : '?') << "; ";
   if (chain.commits.empty())
      out << "no block has them";
   for (const auto& [num, commit] : chain.commits)
      out << commit.producer.str() << " in " << about(num) << " (checked with " << keyAfter[num - 1]
          << (commit == signedFirst.at(commit.producer) ? ", as signed first) "
                                                        : ", signed again) ");
   out << "; " << (attested ? "attested" : "NOT attested") << "; " << logged.count(" is dropped: ")
       << " dropped";
   WARN(out.str());

   const auto leftOut = logged.count("Delta commits for block " + std::to_string(checkpoint) +
                                     " are left out of this node's blocks (");
   if (withinAChange)
   {
      // C9, as built: no block takes a commit for it, and the leader
      // says so
      CHECK(!attested);
      CHECK(chain.commits.empty());
      CHECK(chain.reveals.empty());
      CHECK(leftOut == 1);
   }
   else
   {
      REQUIRE(attested);
      REQUIRE(chain.commits.size() == 3);
      REQUIRE(chain.reveals.size() == 1);
      CHECK(chain.reveals[0].second == ref);
      for (const auto& [num, commit] : chain.commits)
      {
         INFO("the commit of " << commit.producer.str() << " in block " << num);
         CHECK(num == chain.reveals[0].first);
         CHECK(commit.through == checkpoint);
         CHECK(commit.commit == deltaCommitHash(set, commit.producer, checkpoint));
         const bool asFirst = commit == signedFirst.at(commit.producer);
         CHECK(asFirst == (signedWith.at(commit.producer) == keyAfter.at(num - 1)));
      }
      CHECK(leftOut == 0);
   }
   f.oneHead();
}

// What a node shows of the attested set (GET <admin>/delta-set-attested):
// the rows at its head, what it holds for the blocks it makes and its
// delta files, as the Rust node writes them (delta_set_attested_status in
// rust/node/psinode/src/http.rs), through what psinode's server calls
// (http::deltaStreamConfig). One producer of three commits: its commit is
// open and every node holds it; then the others do, and the set is
// attested and what was held is forgotten.
TEST_CASE("delta attest: what a node shows of the attested set", "[delta-attest][node][shows]")
{
   TEST_START(logger);
   boost::asio::io_context ctx;
   NodeSet<cft_node>       nodes(ctx);
   setup<CftConsensus>(nodes, {"a", "b", "c"});
   runFor(ctx, 10s);
   const auto through = irreversibleOnAll(nodes);
   REQUIRE(through >= 3);
   Checksum256 set;
   set.fill(0xa7);
   const DeltaSetRef ref{.through = through, .id = set};
   // (no merge thread runs here: nothing has looked at the files)
   const std::string files =
       "{\"standingBytes\":0,\"waitingBytes\":0,\"freedBytes\":0,\"removedFiles\":0,"
       "\"slowestRate\":0}";
   const auto config = [](auto& n)
   {
      auto& shared = n->system->sharedDatabase;
      return http::deltaStreamConfig(shared, state_delta::deltasDirectory(shared.directory()), 0ms);
   };
   const auto shows = [&](auto& n)
   {
      const auto reads = config(n);
      REQUIRE(static_cast<bool>(reads->attested));
      return reads->attested();
   };
   CHECK(http::deltaSetAttestedTarget == "/native/admin/rs/delta-set-attested");
   CHECK(http::stateDeltaSetTarget == "/native/admin/rs/state-delta-set");
   for (auto& n : nodes.nodes)
   {
      INFO("node " << n->node.producer_name().str());
      CHECK(shows(n) ==
            "{\"attested\":null,\"revealed\":null,\"commits\":[],"
            "\"held\":{\"commits\":0,\"sets\":0},\"files\":" +
                files + "}");
      // (and of its set: no merge has finished a checkpoint here)
      REQUIRE(static_cast<bool>(config(n)->set));
      CHECK(config(n)->set() == "{\"checkpoint\":null}");
   }

   // One producer commits; the others have the set and do not commit
   const auto one = nodes[0].producer_name().str();
   nodes[0].delta_set_finished(through, set);
   for (std::size_t i = 1; i < nodes.nodes.size(); ++i)
      nodes[i].chain().knowDeltaSet(ref);
   runFor(ctx, 5s);
   for (auto& n : nodes.nodes)
   {
      INFO("node " << n->node.producer_name().str());
      CHECK(n->node.chain().getDeltaCommitsHeld().size() == 1);
      CHECK(n->node.chain().getDeltaSetsKnown().size() == 1);
      CHECK(shows(n) == "{\"attested\":null,\"revealed\":null,\"commits\":[{\"through\":" +
                            std::to_string(through) + ",\"producer\":\"" + one +
                            "\"}],\"held\":{\"commits\":1,\"sets\":1},\"files\":" + files + "}");
   }

   // The others commit: the set is revealed and attested, and what was
   // held is forgotten
   for (std::size_t i = 1; i < nodes.nodes.size(); ++i)
      nodes[i].delta_set_finished(through, set);
   REQUIRE(waitAttested(ctx, nodes, through, 40s));
   runFor(ctx, 3s);
   const auto        revealedBy = nodes[0].chain().deltaAttestRowAtHead().revealedAt;
   const std::string shown      = "{\"through\":" + std::to_string(through) +
                             ",\"id\":\"a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7a7"
                             "a7a7a7a7\",\"revealedBy\":" +
                             std::to_string(revealedBy) + "}";
   REQUIRE(revealedBy > through);
   for (auto& n : nodes.nodes)
   {
      INFO("node " << n->node.producer_name().str());
      CHECK(n->node.chain().getDeltaCommitsHeld().empty());
      CHECK(n->node.chain().getDeltaSetsKnown().empty());
      CHECK(shows(n) ==
            "{\"attested\":" + shown + ",\"revealed\":" + shown +
                ",\"commits\":[],\"held\":{\"commits\":0,\"sets\":0},\"files\":" + files + "}");
   }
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
   const Checksum256 set{{7, 7, 7}};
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
          DeltaSetRef{.through = from + n, .id = Checksum256{{static_cast<unsigned char>(n)}}});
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
   const Checksum256 set{{7, 7, 7}};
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

// A reveal inside a change of the producers
// (delta-set-attestation.md, section 10, "A reveal inside a change of the
// producers"): the chain attests the set as any other, but the node's
// record of that revealing block never gets a proof, because the headers
// from it to a proven block are not under one set of producers. A joiner
// is given the reveal before the change (an older attested set, a longer
// tail) until a reveal after the change is proven; then that one, with
// the change's headers. A node that holds later records and not the
// records of the changes before them (it joined) gives its own record on
// the headers it was given.
//
// The twin of a_reveal_inside_a_change_of_the_producers_has_no_proof,
// a_joiner_is_given_the_reveal_before_a_change_until_one_after_it_is_proven
// and the second half of a_node_that_joined_gives_the_headers_it_was_given
// in rust/node/psinode/tests/light_records.rs, which script their blocks;
// here four producers make them. A change is kept under way until the
// set is revealed: a verify service more in each block, which waits for
// the end of the change that is pending and is announced by the first
// block after it (doc/consensus/header-v2.md, L5 and L6), so that every
// block from the first change on is inside a change.
TEST_CASE("delta attest: a reveal inside a change of the producers has no proof",
          "[delta-attest][node][delta-proof][reveal-in-change]")
{
   TEST_START(logger);
   boost::asio::io_context ctx;
   NodeSet<any_node>       nodes(ctx);
   for (std::string_view name : {"a", "b", "c", "d"})
      nodes.add(AccountNumber{name});
   nodes.connect_all();
   boot(nodes[0], bft("a", "b", "c", "d"));
   runFor(ctx, 15s);
   const auto genesis = nodes[0].chain().get_block_id(2);
   auto&      node    = nodes[0];
   auto&      shared  = nodes.nodes[0]->system->sharedDatabase;
   const auto record  = [&](BlockNum reveal)
   {
      const auto bytes = node.chain().lightRecord(DbId::deltaReveal, reveal);
      REQUIRE(bytes.has_value());
      return psio::from_pssz<DeltaRevealRecord>(*bytes);
   };
   // The block that revealed the set every node says is attested
   const auto revealedAt = [&](BlockNum through)
   {
      REQUIRE(node.delta_set_attested().has_value());
      REQUIRE(node.delta_set_attested()->second.through == through);
      return node.delta_set_attested()->first;
   };

   const auto blockContext = [&]
   {
      BlockContext* block = nullptr;
      for (int i = 0; i < 50 && !(block = nodes.getBlockContext()); ++i)
         runFor(ctx, 100ms);
      REQUIRE(block != nullptr);
      return block;
   };
   const auto pending = [&]
   {
      return std::ranges::all_of(
          nodes.nodes, [](auto& n) { return !!n->node.chain().get_head_state()->nextProducers; });
   };

   // A verify service, before anything else: its code is the chain's from
   // here on, so the services of the same code that are added further
   // down bring no code with them.
   setVerify(blockContext(), "verify-0", "VerifyK1.wasm");
   for (int i = 0; i < 50 && !pending(); ++i)
      runFor(ctx, 100ms);
   REQUIRE(pending());
   runFor(ctx, 10s);
   REQUIRE(!pending());
   for (auto& n : nodes.nodes)
      REQUIRE(!n->node.chain().get_head_state()->nextProducers);

   // A set that is revealed with no change under way: the node has its
   // proof, and gives it.
   const auto        through1 = irreversibleOnAll(nodes);
   const DeltaSetRef ref1{.through = through1, .id = Checksum256{{1, 1, 1}}};
   for (auto& n : nodes.nodes)
      n->node.delta_set_finished(ref1.through, ref1.id);
   REQUIRE(waitAttested(ctx, nodes, through1, 30s));
   runFor(ctx, 5s);
   const auto reveal1 = revealedAt(through1);
   provenReveal(node, reveal1, ref1);
   const auto proof1 = delta_proof::build(shared);
   REQUIRE(proof1.has_value());
   CHECK(proof1->reveal == record(reveal1));
   const auto found1 = checked(genesis, *proof1);
   INFO("refused with: " << found1.refused);
   REQUIRE(found1.found.has_value());
   CHECK(found1.found->reveal == reveal1);
   CHECK(found1.found->set == ref1);

   // The next set: the producers commit to it, and the leaders hold the
   // commits back until a change of the producers is under way.
   for (auto& n : nodes.nodes)
      n->node.chain().deltaAttestLeftOut = true;
   const auto through2 = irreversibleOnAll(nodes);
   REQUIRE(through2 > through1);
   const DeltaSetRef ref2{.through = through2, .id = Checksum256{{2, 2, 2}}};
   for (auto& n : nodes.nodes)
      n->node.delta_set_finished(ref2.through, ref2.id);
   runFor(ctx, 2s);
   const auto changedBefore = node.chain().lightRecords(DbId::producerChange).size();
   // The same producers in another order: a change of the consensus
   // data and of nothing else. Then a verify service more in each block,
   // of the code the chain has: each is a change of the auth services,
   // which waits while a change is pending and is announced by the first
   // block after its end, so a change is under way for as long as the
   // test goes on with it.
   setProducers(blockContext(), bft("d", "c", "b", "a"));
   for (int i = 0; i < 50 && !pending(); ++i)
      runFor(ctx, 100ms);
   REQUIRE(pending());
   const auto begun = node.chain().get_head_state()->blockNum();
   for (auto& n : nodes.nodes)
      n->node.chain().deltaAttestLeftOut = false;
   const auto attested2 = [&]
   {
      return std::ranges::all_of(nodes.nodes,
                                 [&](auto& n)
                                 {
                                    const auto& attested = n->node.delta_set_attested();
                                    return attested && attested->second.through >= through2;
                                 });
   };
   for (char service = 'a'; !attested2() && service <= 'p'; ++service)
   {
      setVerify(blockContext(), "verify-" + std::string(1, service), "VerifyK1.wasm");
      runFor(ctx, 1s);
   }
   REQUIRE(attested2());
   // The revealing block is irreversible, and a change is under way (the
   // first began before the commits were let in, and one has followed
   // another since): the set was revealed inside a change.
   REQUIRE(pending());
   const auto reveal2 = revealedAt(through2);
   INFO("the change is under way from block " << begun << "; block " << reveal2
                                              << " reveals the set at block " << through2);
   REQUIRE(reveal2 > begun);
   // The change ends, and the chain goes on under its producers.
   runFor(ctx, 20s);
   for (auto& n : nodes.nodes)
      REQUIRE(!n->node.chain().get_head_state()->nextProducers);
   REQUIRE(node.chain().lightRecords(DbId::producerChange).size() > changedBefore);
   const auto ended = node.chain().commit_index();
   REQUIRE(ended > reveal2 + 10);

   // The chain says the set is attested, as any other.
   for (auto& n : nodes.nodes)
   {
      REQUIRE(n->node.delta_set_attested().has_value());
      CHECK(n->node.delta_set_attested()->second == ref2);
      CHECK(n->node.delta_set_attested()->first == reveal2);
   }
   // The record of its revealing block has no proof, on any node
   const auto unproven = [&]
   {
      for (auto& n : nodes.nodes)
      {
         INFO("node " << n->node.producer_name().str());
         const auto bytes = n->node.chain().lightRecord(DbId::deltaReveal, reveal2);
         REQUIRE(bytes.has_value());
         const auto row = psio::from_pssz<DeltaRevealRecord>(*bytes);
         CHECK(row.reveal == reveal2);
         CHECK(row.through == ref2.through);
         CHECK(row.id == ref2.id);
         CHECK(row.proofKind == DeltaRevealRecord::none);
         CHECK(row.headers.empty());
         CHECK(row.proof.empty());
         CHECK(n->node.chain().lightRecordErrors() == 0);
      }
   };
   unproven();
   // So a joiner is given the reveal before the change, and accepts it.
   {
      const auto given = delta_proof::build(shared);
      REQUIRE(given.has_value());
      CHECK(*given == *proof1);
      CHECK(delta_proof::build(shared, through2 + 1) == proof1);
      CHECK(checked(genesis, *given).found == found1.found);
   }

   // A set revealed after the change, and proven: the joiner is given
   // that one, with the headers of the change, and accepts it.
   const auto through3 = irreversibleOnAll(nodes);
   REQUIRE(through3 > reveal2);
   const DeltaSetRef ref3{.through = through3, .id = Checksum256{{3, 3, 3}}};
   for (auto& n : nodes.nodes)
      n->node.delta_set_finished(ref3.through, ref3.id);
   REQUIRE(waitAttested(ctx, nodes, through3, 30s));
   runFor(ctx, 5s);
   const auto reveal3 = revealedAt(through3);
   const auto own3    = provenReveal(node, reveal3, ref3);
   const auto proof3  = delta_proof::build(shared);
   REQUIRE(proof3.has_value());
   CHECK(proof3->reveal == own3);
   REQUIRE(proof3->changes.size() > proof1->changes.size());
   CHECK(std::equal(proof1->changes.begin(), proof1->changes.end(), proof3->changes.begin()));
   const auto found3 = checked(genesis, *proof3);
   INFO("refused with: " << found3.refused);
   REQUIRE(found3.found.has_value());
   CHECK(found3.found->reveal == reveal3);
   CHECK(found3.found->revealId == node.chain().get_block_id(reveal3));
   CHECK(found3.found->set == ref3);
   CHECK(found3.found->changes > found1.found->changes);
   // (without the headers of the change it is refused)
   {
      auto bad = *proof3;
      bad.changes.resize(proof1->changes.size());
      refusedFor(genesis, bad, "a change of the producers is missing or under way",
                 "the change left out");
   }
   // The newest from before a block: the record inside the change is
   // passed over, it has no proof
   CHECK(delta_proof::build(shared, through3 + 1) == proof3);
   CHECK(delta_proof::build(shared, through3) == proof1);
   CHECK(delta_proof::build(shared, through2 + 1) == proof1);
   CHECK(!delta_proof::build(shared, through1).has_value());
   // The record of the reveal inside the change never gets one.
   unproven();

   // A node that has the later record and the block after its set's
   // checkpoint, and no record of the changes of the producers (it joined
   // by the first proof, with the headers a node gave it then): it gives
   // its own record on those headers, and the next joiner accepts it.
   {
      auto joiner  = emptyDatabase();
      auto given   = *proof3;
      given.reveal = proof1->reveal;
      delta_proof::keep(joiner, given);
      CHECK(!delta_proof::build(joiner).has_value());
      {
         auto writer = joiner.createWriter();
         joiner.kvPutSubjective(*writer, DbId::deltaReveal, psio::to_key(own3.reveal),
                                psio::to_pssz(own3));
      }
      CHECK(!delta_proof::build(joiner).has_value());
      logBlock(joiner, through3 + 1);
      const auto passedOn = delta_proof::build(joiner);
      REQUIRE(passedOn.has_value());
      CHECK(passedOn->changes == proof3->changes);
      CHECK(passedOn->reveal == own3);
      CHECK(checked(genesis, *passedOn).found == found3.found);
   }
}
