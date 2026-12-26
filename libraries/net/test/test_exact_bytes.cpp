// A hash is over the bytes received, and bytes that are not exactly a
// packing are refused (doc/consensus/header-v2.md, section 4: L2 and L3),
// where a node takes bytes from a peer: the reader of every native
// message, the message a signed message carries, a BlockConfirm, and a
// block as ForkDb::insert is given it.
//
// The node tests are the ones of claude/cpp-head-trailing-place turned
// round. There, on head, a block whose header has a place this program
// has no member for was TAKEN: it got the id of the header without the
// place, and the node held and passed on the bytes as they came. Here it
// is refused, for each of the three tails.
//
// The forms the library refuses (a header, a block, a stored row, a
// commit) are held in libraries/psibase/common/tests/exact_pssz.cpp.

#include <psibase/bft.hpp>

#include <psibase/exactPssz.hpp>
#include <psibase/log.hpp>
#include <psibase/message_serializer.hpp>
#include <psibase/mock_routing.hpp>
#include <psibase/mock_timer.hpp>
#include <psibase/node.hpp>

#include <boost/asio/io_context.hpp>

#include <cstring>
#include <fstream>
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
   std::size_t le32(const std::vector<char>& bytes, std::size_t at)
   {
      std::uint32_t value;
      std::memcpy(&value, bytes.data() + at, 4);
      return value;
   }
   void setLe32(std::vector<char>& bytes, std::size_t at, std::size_t n)
   {
      auto value = static_cast<std::uint32_t>(n);
      std::memcpy(bytes.data() + at, &value, 4);
   }
   void putLe32(std::vector<char>& out, std::size_t n)
   {
      for (int i = 0; i < 4; ++i)
         out.push_back(static_cast<char>(n >> (8 * i)));
   }

   // A packed record with one more place after its own, as a later
   // program that knew one more member would pack it. `offsets`: where in
   // the fixed part the record's own offsets lie (each is four bytes
   // later then). By hand; nothing here asks the node.
   std::vector<char> withAPlace(const std::vector<char>&        packed,
                                const std::vector<std::size_t>& offsets,
                                const std::vector<char>&        tail)
   {
      const auto        fixed = le32(packed, 0);
      std::vector<char> out;
      putLe32(out, fixed + 4);
      out.insert(out.end(), packed.begin() + 4, packed.begin() + 4 + fixed);
      for (auto at : offsets)
      {
         REQUIRE(at + 4 <= fixed);
         setLe32(out, 4 + at, le32(out, 4 + at) + 4);
      }
      putLe32(out, packed.size() - 4 + 4);
      out.insert(out.end(), packed.begin() + 4 + fixed, packed.end());
      out.insert(out.end(), tail.begin(), tail.end());
      return out;
   }

   const std::vector<std::pair<const char*, std::vector<char>>> tails = {
       {"a number", {7, 0, 0, 0}},
       {"bytes", {1, 1, 2, 3, 4}},
       {"nothing", {}},
   };

   // The members of a header that every header has: 152 bytes (the time
   // is 4 of them)
   constexpr std::size_t fixedMembers = 32 + 4 + 4 + 8 + 4 + 4 + 32 + 32 + 32;
   static_assert(fixedMembers == 152);

   std::size_t placesOf(const std::vector<char>& packed)
   {
      return (le32(packed, 0) - fixedMembers) / 4;
   }

   // The header as a later program might have it: one more member after
   // the last this program knows. What this packs is the header's bytes
   // with a sixth place.
   template <typename More>
   struct HeaderAnd
   {
      Checksum256                                 previous = {};
      BlockNum                                    blockNum = 0;
      BlockTime                                   time;
      AccountNumber                               producer;
      TermNum                                     term = 0;
      BlockNum                                    commitNum;
      Checksum256                                 consensusState;
      Checksum256                                 trxHash;
      Checksum256                                 eventMerkleRoot;
      std::optional<Consensus>                    newConsensus;
      std::optional<std::vector<BlockHeaderCode>> authCode;
      std::optional<StateDeltaRef>                previousDelta;
      std::optional<DeltaSetRef>                  deltaSet;
      std::optional<Checksum256>                  deploymentRoot;
      std::optional<More>                         more;
      PSIO_REFLECT(HeaderAnd,
                   previous,
                   blockNum,
                   time,
                   producer,
                   term,
                   commitNum,
                   consensusState,
                   trxHash,
                   eventMerkleRoot,
                   newConsensus,
                   authCode,
                   previousDelta,
                   deltaSet,
                   deploymentRoot,
                   more)
   };
   template <typename More>
   HeaderAnd<More> withMore(const BlockHeader& h)
   {
      HeaderAnd<More> out;
      out.previous        = h.previous;
      out.blockNum        = h.blockNum;
      out.time            = h.time;
      out.producer        = h.producer;
      out.term            = h.term;
      out.commitNum       = h.commitNum;
      out.consensusState  = h.consensusState;
      out.trxHash         = h.trxHash;
      out.eventMerkleRoot = h.eventMerkleRoot;
      out.newConsensus    = h.newConsensus;
      out.authCode        = h.authCode;
      out.previousDelta   = h.previousDelta;
      out.deltaSet        = h.deltaSet;
      out.deploymentRoot  = h.deploymentRoot;
      return out;
   }

   // The packed header with its last place holding nothing: the bytes the
   // place had are dropped (it is the last, so they are the header's end)
   std::vector<char> withLastPlaceEmptied(const std::vector<char>& packed)
   {
      const auto fixed  = le32(packed, 0);
      const auto offset = le32(packed, 4 + fixed - 4);
      return {packed.begin(), packed.begin() + 4 + offset};
   }

   struct Variant
   {
      const char* name;
      std::vector<char> (*header)(const BlockHeader&);
   };
   // A sixth place, which this program has no member for, after five that
   // are packed as a later program packs them: the three tails of the
   // test on head
   const Variant variants[] = {
       {"the sixth holds a number",
        [](const BlockHeader& h)
        {
           auto more = withMore<std::uint32_t>(h);
           more.more = 7;
           return psio::to_pssz(more);
        }},
       {"the sixth holds four bytes",
        [](const BlockHeader& h)
        {
           auto more = withMore<std::vector<char>>(h);
           more.more = std::vector<char>{1, 2, 3, 4};
           return psio::to_pssz(more);
        }},
       {"the sixth holds nothing",
        [](const BlockHeader& h)
        {
           auto more = withMore<std::uint32_t>(h);
           more.more = 7;
           return withLastPlaceEmptied(psio::to_pssz(more));
        }},
   };

   // A packed signed block with other bytes where its header lies: every
   // offset after the header is moved by what the header grew
   std::vector<char> withHeader(const std::vector<char>& signedBytes,
                                const std::vector<char>& header)
   {
      auto              inside = packedSignedBlockHeaderBytes(signedBytes);
      const std::size_t at     = inside.data() - signedBytes.data();
      const auto        grow   = header.size() - inside.size();
      std::vector<char> out(signedBytes.begin(), signedBytes.begin() + at);
      out.insert(out.end(), header.begin(), header.end());
      out.insert(out.end(), signedBytes.begin() + at + inside.size(), signedBytes.end());
      auto add = [&](std::size_t where) { setLe32(out, where, le32(out, where) + grow); };
      // SignedBlock: the offsets of the members after block
      for (std::size_t where = 8; where < 4 + le32(signedBytes, 0); where += 4)
         add(where);
      // Block: those of transactions and subjectiveData, then proofHash
      // (32 bytes), then the places there are
      const auto blockAt = 4 + le32(signedBytes, 4);
      add(blockAt + 8);
      add(blockAt + 12);
      for (std::size_t where = blockAt + 48; where < blockAt + 4 + le32(signedBytes, blockAt);
           where += 4)
         add(where);
      return out;
   }

   // The frame of message 34 around a signed block's bytes
   struct RawBlockMessage
   {
      std::vector<char> block;
      PSIO_REFLECT(RawBlockMessage, block)
   };
   std::vector<char> frameOf(const std::vector<char>& packedBlock)
   {
      return psio::to_pssz(RawBlockMessage{packedBlock});
   }
   // The frame of a signed message around a message's bytes
   struct RawSignedMessage
   {
      std::vector<char> data;
      std::vector<char> signature;
      PSIO_REFLECT(RawSignedMessage, definitionWillNotChange(), data, signature)
   };

   std::vector<char> bytesOf(const psio::shared_pssz<SignedBlock>& block)
   {
      auto b = block.bytes();
      return {b.begin(), b.end()};
   }

   // The id of a block whose header's bytes are these (none here has
   // authCode: what is hashed is the bytes)
   Checksum256 idOfBytes(const std::vector<char>& header, BlockNum num)
   {
      auto id = sha256(header.data(), header.size());
      for (int i = 0; i < 4; ++i)
         id[i] = static_cast<unsigned char>(num >> (24 - 8 * i));
      return id;
   }

   // A node that is not a producer, at view 4, which is b's; and b's block
   // on the node's head
   struct OneBlock
   {
      SingleNode<node_type>    node{std::vector<std::string_view>{"b", "c", "d", "e"}};
      Checksum256              root;
      std::optional<TestBlock> block;
      SignedBlock              unpacked;
      Checksum256              id;
      BlockNum                 num;
      std::vector<char>        plain;
      OneBlock()
      {
         auto head = node.headState();
         root      = head.first->blockId();
         for (auto producer : {"b", "c", "d"})
            node.send(makeViewChange(producer, 4));
         block    = makeBlock(head, "b", 4);
         unpacked = block->block.block->unpack();
         id       = block->id();
         num      = block->info().header.blockNum;
         plain    = bytesOf(block->block.block);
      }
      auto& chain() { return node.nodes[0].chain(); }
   };

   rapidjson::Document loadAttest()
   {
      std::ifstream in{PSIBASE_DELTA_ATTEST_VECTORS, std::ios::binary};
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
}  // namespace

TEST_CASE("exact bytes: the test's way of putting a header in a block gives the block's own bytes",
          "[bft][places][exact]")
{
   TEST_START(logger);
   OneBlock   f;
   const auto header = psio::to_pssz(f.unpacked.block.header);
   CHECK(withHeader(f.plain, header) == f.plain);
   CHECK(frameOf(f.plain) == psio::to_pssz(f.block->block));
   // a later program's header without its new member is this program's
   CHECK(psio::to_pssz(withMore<std::uint32_t>(f.unpacked.block.header)) == header);
   CHECK(psio::to_pssz(withMore<std::vector<char>>(f.unpacked.block.header)) == header);
   // and the block as it is packed is exactly its packing, and its id is
   // that of its header's bytes
   CHECK(isExactPssz(f.block->block.block));
   CHECK(isExactPssz<SignedBlock>(f.plain));
   CHECK(packedHeaderBlockId(packedSignedBlockHeaderBytes(f.plain)) == f.id);
}

TEST_CASE("exact bytes: a block whose header has a place this program has no member for is refused",
          "[bft][places][exact]")
{
   using Catch::Matchers::ContainsSubstring;
   using Catch::Matchers::Equals;
   auto        index   = GENERATE(range(std::size_t(0), std::size(variants)));
   const auto& variant = variants[index];
   INFO(variant.name);
   TEST_START(logger);
   OneBlock   f;
   auto&      node    = f.node;
   const auto header  = variant.header(f.unpacked.block.header);
   const auto altered = withHeader(f.plain, header);
   const auto frame   = frameOf(altered);
   REQUIRE(altered != f.plain);
   REQUIRE(placesOf(header) == 6);
   const std::string refusal = "block: " + std::string(notExactPssz);

   // A reader that skips places it does not know reads this program's
   // block from the bytes, which are not what packing that block gives:
   // their header hashes to another id
   REQUIRE(psio::validate_pssz<SignedBlock>(std::span<const char>{altered}).ok());
   CHECK(psio::to_pssz(psio::from_pssz<SignedBlock>(std::span<const char>{altered})) == f.plain);
   CHECK(idOfBytes(header, f.num) != f.id);

   // Where a peer's message is read (routing_base::try_recv_impl), the
   // frame is a message: it carries the block as bytes, so that the
   // block's id is of them
   auto read = unpackMessage<BlockMessage>(std::span<const char>{frame});
   CHECK(bytesOf(read.block) == altered);
   // The block is not exactly its packing, and the node does not take it
   CHECK(!isExactPssz(read.block));
   CHECK_THROWS_WITH(f.chain().insert(read.block), Equals(refusal));
   CHECK_THROWS_WITH(node.send(read), ContainsSubstring(refusal));
   CHECK(node.head().blockId == f.root);
   // It holds nothing of it, under either id
   CHECK(!f.chain().get(f.id));
   CHECK(!f.chain().get(idOfBytes(header, f.num)));
   CHECK(!f.chain().get_state(f.id));
   CHECK(!f.chain().get_state(idOfBytes(header, f.num)));

   // The block as this program packs it, coming afterwards, is taken,
   // and those are the bytes the node holds
   node.send(*f.block);
   CHECK(node.head().blockId == f.id);
   {
      auto held = f.chain().get(f.id);
      REQUIRE(!!held);
      CHECK(bytesOf(*held) == f.plain);
   }
   // and the other bytes are still not taken
   CHECK_THROWS_WITH(f.chain().insert(read.block), Equals(refusal));
}

// L2 on its own, at the node: with the guard off (a test's switch) the
// bytes are let in, and the id the node gives the block is that of the
// header's bytes as they came, not of the header packed again (which is
// the id of this program's block).
TEST_CASE("exact bytes: the id a node gives a block is that of the bytes that came",
          "[bft][places][exact]")
{
   auto        index   = GENERATE(range(std::size_t(0), std::size(variants)));
   const auto& variant = variants[index];
   INFO(variant.name);
   TEST_START(logger);
   OneBlock   f;
   const auto header  = variant.header(f.unpacked.block.header);
   const auto altered = withHeader(f.plain, header);
   const auto theirs  = idOfBytes(header, f.num);
   REQUIRE(theirs != f.id);
   {
      ExactGuardOffForATest off;
      auto [state, inserted] = f.chain().insert(psio::shared_pssz<SignedBlock>{altered});
      REQUIRE(inserted);
      REQUIRE(state);
      CHECK(state->blockId() == theirs);
      CHECK(state->blockId() != f.id);
      auto held = f.chain().get(theirs);
      REQUIRE(!!held);
      CHECK(bytesOf(*held) == altered);
      CHECK(!f.chain().get(f.id));
      f.chain().erase(state);
   }
   // (and the guard is on again)
   CHECK_THROWS(f.chain().insert(psio::shared_pssz<SignedBlock>{altered}));
}

// L3 where a peer's message is read: a message with a place no node
// knows after its own is refused whole (one function reads every native
// message), and so is a signed message whose message has one, and a
// BlockConfirm.
TEST_CASE("exact bytes: a message with a place nobody knows is refused", "[bft][places][exact]")
{
   using Catch::Matchers::Equals;
   TEST_START(logger);
   OneBlock          f;
   const std::string notExact{notExactPssz};
   // message 34 as it is packed is the message
   const auto blockMessage = frameOf(f.plain);
   CHECK(bytesOf(unpackMessage<BlockMessage>(std::span<const char>{blockMessage}).block) ==
         f.plain);
   // a prepare (38): block_id 32, producer 8, then the offset of signer
   const PrepareMessage prepare{.block_id = f.id,
                                .producer = AccountNumber{"b"},
                                .signer   = Claim{.service = AccountNumber{"verify-sig"},
                                                  .rawData = {'k', 'e', 'y'}}};
   const auto           prepareBody = psio::to_pssz(prepare);
   {
      auto frame = psio::to_pssz(RawSignedMessage{prepareBody, std::vector<char>(64, 5)});
      CHECK(frame == psio::to_pssz(SignedMessage<PrepareMessage>{prepare, std::vector<char>(64, 5)}));
      auto read = unpackMessage<PrepareMessage>(std::span<const char>{frame});
      CHECK(read.data->unpack().block_id == f.id);
   }
   // A BlockConfirm with every member this program knows, so that a
   // place added is one it does not know
   const BlockConfirm confirm{
       .blockNum      = f.num,
       .commits       = {ProducerConfirm{AccountNumber{"b"}, {1, 2}}},
       .nextCommits   = std::vector<ProducerConfirm>{ProducerConfirm{AccountNumber{"c"}, {3}}},
       .aggregate     = AggregateConfirm{.signers = {0x0f}, .signature = {4, 5}},
       .nextAggregate = AggregateConfirm{.signers = {0x03}, .signature = {6}}};
   const auto         packedConfirm = psio::to_pssz(confirm);
   CHECK(psio::to_pssz(exactPssz<BlockConfirm>(packedConfirm)) == packedConfirm);

   int count = 0;
   for (const auto& [name, tail] : tails)
   {
      INFO("a place that holds " << name);
      // message 34 with the place: block is its one member
      {
         auto frame = withAPlace(blockMessage, {0}, tail);
         REQUIRE(psio::validate_pssz<BlockMessage>(std::span<const char>{frame}).ok());
         CHECK(bytesOf(psio::from_pssz<BlockMessage>(std::span<const char>{frame}).block) ==
               f.plain);
         CHECK_THROWS_WITH(unpackMessage<BlockMessage>(std::span<const char>{frame}),
                           Equals(notExact));
         ++count;
      }
      // a prepare with the place, in a frame that is as it is packed: a
      // reader that skips reads the prepare; its signature would be over
      // these bytes, and could not be verified again inside a
      // BlockConfirm, where the message is packed from its members
      {
         auto body = withAPlace(prepareBody, {40}, tail);
         REQUIRE(psio::validate_pssz<PrepareMessage>(std::span<const char>{body}).ok());
         CHECK(psio::to_pssz(psio::from_pssz<PrepareMessage>(std::span<const char>{body})) ==
               prepareBody);
         auto frame = psio::to_pssz(RawSignedMessage{body, std::vector<char>(64, 5)});
         REQUIRE(psio::validate_pssz<SignedMessage<PrepareMessage>>(std::span<const char>{frame})
                     .ok());
         CHECK_THROWS_WITH(unpackMessage<PrepareMessage>(std::span<const char>{frame}),
                           Equals(notExact));
         ++count;
      }
      // a BlockConfirm with the place: blockNum, then the offsets of
      // its four other members
      {
         auto bytes = withAPlace(packedConfirm, {4, 8, 12, 16}, tail);
         REQUIRE(psio::validate_pssz<BlockConfirm>(std::span<const char>{bytes}).ok());
         CHECK(psio::to_pssz(psio::from_pssz<BlockConfirm>(std::span<const char>{bytes})) ==
               packedConfirm);
         CHECK(!isExactPssz<BlockConfirm>(bytes));
         CHECK_THROWS_WITH(exactPssz<BlockConfirm>(bytes), Equals(notExact));
         ++count;
      }
   }
   CHECK(count == 9);
}

// `notExact` of delta-attest.json: message 48 with a commit that has a
// second place is refused; the same frame with the commit as it is packed
// is the message of the file.
TEST_CASE("exact bytes: message 48 with a commit that is not exactly one is refused",
          "[delta-attest][exact]")
{
   using Catch::Matchers::Equals;
   auto        doc   = loadAttest();
   const auto  exact = unhex(doc["commit"]["packed"]);
   const auto& forms = doc["notExact"];
   REQUIRE(forms.Size() == 2);
   CHECK(std::string_view{doc["notExactWhy"]["message"].GetString()} == "refused as malformed");
   for (const auto& form : forms.GetArray())
   {
      INFO(form["what"].GetString());
      const auto frame = unhex(form["message"]);
      REQUIRE(static_cast<unsigned>(frame[0]) == DeltaCommitMessage::type);
      auto body = std::span<const char>{frame}.subspan(1);
      // a reader that skips reads the message
      REQUIRE(psio::validate_pssz<DeltaCommitMessage>(body).ok());
      CHECK(psio::to_pssz(psio::from_pssz<DeltaCommitMessage>(body).commit) == exact);
      // the node does not
      CHECK_THROWS_WITH(unpackMessage<DeltaCommitMessage>(body), Equals(std::string(notExactPssz)));
      // the same frame with the commit as it is packed is the message
      std::vector<char> good(frame.begin(), frame.begin() + 9);
      good.insert(good.end(), exact.begin(), exact.end());
      CHECK(good == unhex(doc["messages"]["deltaCommit"]));
      CHECK(psio::to_pssz(
                unpackMessage<DeltaCommitMessage>(std::span<const char>{good}.subspan(1)).commit) ==
            exact);
   }
}

// L2: the header of a block the node holds is of the bytes it holds it
// as. Where those bytes do not give a header there is an error, and no
// header packed in their place. The twin of
// a_header_is_not_packed_again_where_the_held_bytes_are_refused in
// rust/node/psinode-native/src/fork_db_light_records.rs.
TEST_CASE("exact bytes: a header is not packed again where the held bytes are refused",
          "[exact][held]")
{
   SignedBlock signedBlock;
   signedBlock.block.header.blockNum = 9;
   const auto packed = psio::to_pssz(signedBlock);
   CHECK(lightHeaderOfHeld(packed, 9) == lightHeaderBytes(signedBlock.block.header));
   const std::vector<char> none;
   const std::vector<char> cut(packed.begin(), packed.begin() + 40);
   for (const auto& bad : {none, cut})
   {
      INFO(bad.size() << " bytes");
      CHECK_THROWS_WITH(
          lightHeaderOfHeld(bad, 9),
          Catch::Matchers::StartsWith(
              "block 9: the bytes this node holds for it do not give its header (") &&
              Catch::Matchers::EndsWith("); a header is not packed again in their place"));
   }
}
