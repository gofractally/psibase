// What this node does with a block whose packed header has places after
// the last one a header of this program can have (BlockHeader has two:
// newConsensus and authCode). A report of behaviour, not of a rule: the
// assertions say what the node does today, not what it ought to do.
//
// In short: a place of no bytes after the last is refused by what reads a
// peer's message. A place this program has no member for, after two places
// packed as a later program would pack them, is taken: the block has the
// id of the header without the place, the node holds and passes on the
// bytes as they came, and writes the block packed again to its block log.

#include <psibase/bft.hpp>

#include <psibase/log.hpp>
#include <psibase/mock_routing.hpp>
#include <psibase/mock_timer.hpp>
#include <psibase/node.hpp>

#include <boost/asio/io_context.hpp>

#include <cstring>
#include <filesystem>
#include <random>

#include <catch2/catch_all.hpp>

#include "test_util.hpp"

using namespace psibase::net;
using namespace psibase;
using namespace psibase::test;
using namespace std::literals::chrono_literals;

using node_type = node<null_link, mock_routing, bft_consensus, ForkDb>;

namespace
{
   // The block and its message with the header as bytes, so that a header
   // this program would never pack can be put in
   struct RawBlock
   {
      std::vector<char>              header;
      std::vector<SignedTransaction> transactions;
      PSIO_REFLECT(RawBlock, header, transactions)
   };
   struct RawSignedBlock
   {
      RawBlock                         block;
      std::vector<char>                signature;
      std::optional<std::vector<char>> auxConsensusData;
      PSIO_REFLECT(RawSignedBlock, block, signature, auxConsensusData)
   };
   struct RawBlockMessage
   {
      std::vector<char> block;
      PSIO_REFLECT(RawBlockMessage, block)
   };

   void putLe32(std::vector<char>& out, std::uint32_t value)
   {
      char bytes[4];
      std::memcpy(bytes, &value, 4);
      out.insert(out.end(), bytes, bytes + 4);
   }

   // The members of a header that every header has: 156 bytes
   constexpr std::size_t fixedMembers = 32 + 4 + 8 + 8 + 4 + 4 + 32 + 32 + 32;

   std::size_t placesOf(const std::vector<char>& packed)
   {
      std::uint32_t fixed;
      std::memcpy(&fixed, packed.data(), 4);
      return (fixed - fixedMembers) / 4;
   }

   // A packed header with one more place after its last, which holds
   // `content` (nothing, unless given): every offset is four further, and
   // the new place begins where the header ended
   std::vector<char> withPlace(const std::vector<char>& packed, std::string_view content = {})
   {
      std::uint32_t fixed;
      std::memcpy(&fixed, packed.data(), 4);
      const auto        places = (fixed - fixedMembers) / 4;
      std::vector<char> out;
      putLe32(out, fixed + 4);
      out.insert(out.end(), packed.begin() + 4, packed.begin() + 4 + fixedMembers);
      for (std::size_t i = 0; i < places; ++i)
      {
         std::uint32_t offset;
         std::memcpy(&offset, packed.data() + 4 + fixedMembers + 4 * i, 4);
         putLe32(out, offset + 4);
      }
      putLe32(out, packed.size() - 4 + 4);
      out.insert(out.end(), packed.begin() + 4 + fixed, packed.end());
      out.insert(out.end(), content.begin(), content.end());
      return out;
   }

   std::vector<char> packedWith(const SignedBlock& block, const std::vector<char>& header)
   {
      return psio::to_pssz(RawSignedBlock{RawBlock{header, block.block.transactions},
                                          block.signature, block.auxConsensusData});
   }

   std::vector<char> frameOf(const std::vector<char>& packedBlock)
   {
      return psio::to_pssz(RawBlockMessage{packedBlock});
   }

   std::vector<char> bytesOf(const psio::shared_pssz<SignedBlock>& block)
   {
      auto b = block.bytes();
      return {b.begin(), b.end()};
   }

   std::string hex(std::span<const char> bytes)
   {
      static const char digits[] = "0123456789abcdef";
      std::string       out;
      for (unsigned char c : bytes)
      {
         out.push_back(digits[c >> 4]);
         out.push_back(digits[c & 15]);
      }
      return out;
   }

   // The header as a later program might have it: one more member after
   // the last. What this packs is the header's bytes with a third place.
   struct HeaderAndNumber
   {
      Checksum256                                 previous = {};
      BlockNum                                    blockNum = 0;
      BlockTime                                   time;
      AccountNumber                               producer;
      TermNum                                     term = 0;
      BlockNum                                    commitNum;
      Checksum256                                 consensusState;
      Checksum256                                 trxMerkleRoot;
      Checksum256                                 eventMerkleRoot;
      std::optional<Consensus>                    newConsensus;
      std::optional<std::vector<BlockHeaderCode>> authCode;
      std::optional<std::uint32_t>                more;
      PSIO_REFLECT(HeaderAndNumber,
                   previous,
                   blockNum,
                   time,
                   producer,
                   term,
                   commitNum,
                   consensusState,
                   trxMerkleRoot,
                   eventMerkleRoot,
                   newConsensus,
                   authCode,
                   more)
   };
   struct HeaderAndBytes
   {
      Checksum256                                 previous = {};
      BlockNum                                    blockNum = 0;
      BlockTime                                   time;
      AccountNumber                               producer;
      TermNum                                     term = 0;
      BlockNum                                    commitNum;
      Checksum256                                 consensusState;
      Checksum256                                 trxMerkleRoot;
      Checksum256                                 eventMerkleRoot;
      std::optional<Consensus>                    newConsensus;
      std::optional<std::vector<BlockHeaderCode>> authCode;
      std::optional<std::vector<char>>            more;
      PSIO_REFLECT(HeaderAndBytes,
                   previous,
                   blockNum,
                   time,
                   producer,
                   term,
                   commitNum,
                   consensusState,
                   trxMerkleRoot,
                   eventMerkleRoot,
                   newConsensus,
                   authCode,
                   more)
   };
   template <typename H>
   H withMore(const BlockHeader& h)
   {
      H out;
      out.previous        = h.previous;
      out.blockNum        = h.blockNum;
      out.time            = h.time;
      out.producer        = h.producer;
      out.term            = h.term;
      out.commitNum       = h.commitNum;
      out.consensusState  = h.consensusState;
      out.trxMerkleRoot   = h.trxMerkleRoot;
      out.eventMerkleRoot = h.eventMerkleRoot;
      out.newConsensus    = h.newConsensus;
      out.authCode        = h.authCode;
      return out;
   }

   // The packed header with its last place holding nothing: the bytes the
   // place had are dropped (it is the last, so they are the header's end)
   std::vector<char> withLastPlaceEmptied(const std::vector<char>& packed)
   {
      std::uint32_t fixed;
      std::memcpy(&fixed, packed.data(), 4);
      std::uint32_t offset;
      std::memcpy(&offset, packed.data() + 4 + fixed - 4, 4);
      return {packed.begin(), packed.begin() + 4 + offset};
   }

   struct Variant
   {
      const char* name;
      std::vector<char> (*header)(const BlockHeader&);
      // what the reader of a peer's message says, where it refuses
      const char* refusal = nullptr;
   };
   // (a block without a consensus change has no place at all)
   const Variant refusedVariants[] = {
       // the place of newConsensus, which a packed header leaves out
       {"one place, of no bytes", [](const BlockHeader& h) { return withPlace(psio::to_pssz(h)); },
        "pssz: trailing absent optional field was not pruned"},
       // those of newConsensus and authCode
       {"two places, of no bytes",
        [](const BlockHeader& h) { return withPlace(withPlace(psio::to_pssz(h))); },
        "pssz: trailing absent optional field was not pruned"},
       // A third place. The first two are not as a member that is absent
       // before a present one is packed, and that is what is refused
       {"three places, of no bytes",
        [](const BlockHeader& h) { return withPlace(withPlace(withPlace(psio::to_pssz(h)))); },
        "pssz: optional<var> missing selector"},
   };
   // A third place, which this program has no member for, after two that
   // are packed as a later program packs them
   const Variant takenVariants[] = {
       {"the third holds a number",
        [](const BlockHeader& h)
        {
           auto more = withMore<HeaderAndNumber>(h);
           more.more = 7;
           return psio::to_pssz(more);
        }},
       {"the third holds four bytes",
        [](const BlockHeader& h)
        {
           auto more = withMore<HeaderAndBytes>(h);
           more.more = std::vector<char>{1, 2, 3, 4};
           return psio::to_pssz(more);
        }},
       {"the third holds nothing",
        [](const BlockHeader& h)
        {
           auto more = withMore<HeaderAndNumber>(h);
           more.more = 7;
           return withLastPlaceEmptied(psio::to_pssz(more));
        }},
   };

   // The id as BlockInfo makes it, over header bytes as they are
   Checksum256 idOfBytes(const std::vector<char>& header, BlockNum num)
   {
      auto id = sha256(header.data(), header.size());
      id[0]   = static_cast<unsigned char>(num >> 24);
      id[1]   = static_cast<unsigned char>(num >> 16);
      id[2]   = static_cast<unsigned char>(num >> 8);
      id[3]   = static_cast<unsigned char>(num);
      return id;
   }

   std::vector<char> blockLogRow(SingleNode<node_type>& node, BlockNum num)
   {
      auto [state, system] = node.headState();
      Database db{system->sharedDatabase, state->revision};
      auto     session = db.startRead();
      auto     row     = db.kvGetRaw(DbId::blockLog, psio::encode(psio::key{}, num));
      if (!row)
         return {};
      return {row->begin(), row->end()};
   }
}  // namespace

TEST_CASE("the test's way of packing a block gives the block's own bytes", "[bft][places]")
{
   TEST_START(logger);
   SingleNode<node_type> node({"a", "b", "c", "d"});
   auto                  root   = node.headState();
   auto                  block  = makeBlock(root, "b", 5);
   auto                  signed_ = block.block.block->unpack();
   auto                  header = psio::to_pssz(signed_.block.header);
   CHECK(header.size() == 4 + fixedMembers);
   CHECK(placesOf(header) == 0);
   CHECK(packedWith(signed_, header) == bytesOf(block.block.block));
   CHECK(frameOf(bytesOf(block.block.block)) == psio::to_pssz(block.block));
   // a later program's header without its new member is this program's
   CHECK(psio::to_pssz(withMore<HeaderAndNumber>(signed_.block.header)) == header);
   CHECK(psio::to_pssz(withMore<HeaderAndBytes>(signed_.block.header)) == header);
}

namespace
{
   // A node that is not a producer, at view 4, which is b's; and b's block
   // on the node's head
   struct OneBlock
   {
      SingleNode<node_type> node{std::vector<std::string_view>{"b", "c", "d", "e"}};
      std::optional<TestBlock> block;
      SignedBlock              unpacked;
      Checksum256              id;
      BlockNum                 num;
      std::vector<char>        plain;
      explicit OneBlock(bool client = false)
      {
         if (client)
         {
            node.addClient();
            runFor(node.ctx, 1s);
         }
         auto root = node.headState();
         for (auto producer : {"b", "c", "d"})
            node.send(makeViewChange(producer, 4));
         block    = makeBlock(root, "b", 4);
         unpacked = block->block.block->unpack();
         id       = block->id();
         num      = block->info().header.blockNum;
         plain    = bytesOf(block->block.block);
      }
      std::vector<char> withHeader(const std::vector<char>& header) const
      {
         return packedWith(unpacked, header);
      }
      auto& chain() { return node.nodes[0].chain(); }
   };
}  // namespace

TEST_CASE("a header with a place of no bytes after its last is refused where a peer's message is read",
          "[bft][places]")
{
   auto        index   = GENERATE(range(std::size_t(0), std::size(refusedVariants)));
   const auto& variant = refusedVariants[index];
   INFO(variant.name);
   TEST_START(logger);
   OneBlock   f;
   const auto header  = variant.header(f.unpacked.block.header);
   const auto altered = f.withHeader(header);
   const auto frame   = frameOf(altered);
   INFO("header: " << hex(header));
   // what routing_base::try_recv_impl calls on a peer's bytes (it logs the
   // text and drops the peer)
   CHECK_THROWS_WITH(psio::from_pssz<BlockMessage>(std::span<const char>{frame}),
                     Catch::Matchers::ContainsSubstring(variant.refusal));
   CHECK(!psio::shared_pssz<SignedBlock>::unchecked(altered).validate().ok());
   // the header by itself is refused as well
   CHECK_THROWS_WITH(psio::from_pssz<BlockHeader>(std::span<const char>{header}),
                     Catch::Matchers::ContainsSubstring(variant.refusal));
}

TEST_CASE("a block whose header has a place this program has no member for is taken", "[bft][places]")
{
   auto        index   = GENERATE(range(std::size_t(0), std::size(takenVariants)));
   const auto& variant = takenVariants[index];
   INFO(variant.name);
   TEST_START(logger);
   OneBlock   f{true};
   auto&      node    = f.node;
   const auto id      = f.id;
   const auto header  = variant.header(f.unpacked.block.header);
   const auto altered = f.withHeader(header);
   const auto frame   = frameOf(altered);
   INFO("header: " << hex(header));
   REQUIRE(altered != f.plain);
   REQUIRE(placesOf(header) == 3);

   // Where a peer's message is read (routing_base::try_recv_impl), the
   // bytes are taken and kept as they are
   auto read = psio::from_pssz<BlockMessage>(std::span<const char>{frame});
   CHECK(bytesOf(read.block) == altered);
   CHECK(psio::to_pssz(read) == frame);
   CHECK(read.block.validate().ok());
   // (the check that refuses bytes this program would not have packed.
   // Nothing applies it to a block that a peer sends.)
   CHECK(!read.block.validate_strict().ok());

   // The id is that of the header read and packed again, which is the id
   // of the block without the place. It is not a hash of the bytes that
   // came.
   BlockInfo info{read.block->block().header().unpack()};
   CHECK(info.blockId == id);
   CHECK(idOfBytes(psio::to_pssz(f.unpacked.block.header), f.num) == id);
   CHECK(idOfBytes(header, f.num) != id);

   // The node runs the block and is on it
   node.send(read);
   CHECK(node.head().blockId == id);
   // What it holds, and sends to a peer (blocknet.hpp: BlockMessage{*chain().get(id)}),
   // is the bytes that came
   {
      auto held = f.chain().get(id);
      REQUIRE(!!held);
      CHECK(bytesOf(*held) == altered);
   }
   // What it writes to its block log is the block packed again
   CHECK(blockLogRow(node, f.num) == psio::to_pssz(f.unpacked.block));

   // The block as this program packs it, coming afterwards, is a block
   // the node has: the bytes held stay
   node.send(*f.block);
   {
      auto held = f.chain().get(id);
      REQUIRE(!!held);
      CHECK(bytesOf(*held) == altered);
   }

   // The node's peer is on the block, and holds the same bytes
   runFor(node.ctx, 5s);
   CHECK(node.clientHead().blockId == id);
   {
      auto held = node.nodes[2].chain().get(id);
      REQUIRE(!!held);
      CHECK(bytesOf(*held) == altered);
   }
}

TEST_CASE("the block as this program packs it, coming first, is not replaced by a copy with another place",
          "[bft][places]")
{
   TEST_START(logger);
   OneBlock   f;
   const auto altered = f.withHeader(takenVariants[0].header(f.unpacked.block.header));
   f.node.send(*f.block);
   REQUIRE(f.node.head().blockId == f.id);
   f.node.send(BlockMessage{psio::shared_pssz<SignedBlock>{altered}});
   CHECK(f.node.head().blockId == f.id);
   auto held = f.chain().get(f.id);
   REQUIRE(!!held);
   CHECK(bytesOf(*held) == f.plain);
}

TEST_CASE("after a restart the node has a block that came with another place as it packs it",
          "[bft][places]")
{
   TEST_START(logger);
   OneBlock   f;
   auto&      node    = f.node;
   auto&      ctx     = node.ctx;
   const auto id      = f.id;
   const auto altered = f.withHeader(takenVariants[0].header(f.unpacked.block.header));
   node.send(BlockMessage{psio::shared_pssz<SignedBlock>{altered}});
   REQUIRE(node.head().blockId == id);
   REQUIRE(bytesOf(*f.chain().get(id)) == altered);

   // Stop the node as a kill does, and start it on its database
   node.nodes[0].async_shutdown(false);
   node.nodes[0].consensus().cancel();
   node.nodes[0]._record_timer.cancel();
   NodeSet<node_type>::adjust_connection(node.nodes[0], node.nodes[1], false, {});
   ctx.restart();
   ctx.poll();
   ctx.restart();
   TempDatabase db = node.nodes.nodes[0]->db;
   node.nodes.nodes[0].reset();
   node.nodes.nodes[0] = std::make_unique<TestNode<node_type>>(
       ctx, AccountNumber{"a"}, std::make_shared<CompoundProver>(), std::move(db));

   auto& chain = node.nodes[0].chain();
   REQUIRE(chain.get_head_state()->blockId() == id);
   auto held = chain.get(id);
   REQUIRE(!!held);
   // The block of the block log: the place is gone
   CHECK(bytesOf(*held) != altered);
   CHECK(bytesOf(*held) == f.plain);
}
