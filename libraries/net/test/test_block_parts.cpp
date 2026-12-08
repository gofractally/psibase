// The form a node takes blocks in: InitMessage and BlockPartsMessage
// (doc/consensus/block-sections.md, sections 4 and 12), against the `init`,
// `initBefore` and `blockParts` vectors of
// doc/consensus/vectors/block-sections.json, which the Rust node makes.

#include <psibase/bft.hpp>
#include <psibase/cft.hpp>

#include <psibase/blockStore.hpp>
#include <psibase/log.hpp>
#include <psibase/message_serializer.hpp>
#include <psibase/mock_routing.hpp>
#include <psibase/mock_timer.hpp>
#include <psibase/node.hpp>
#include <psibase/routing_base.hpp>

#include <boost/asio/io_context.hpp>
#include <rapidjson/document.h>

#include <fstream>

#include <catch2/catch_all.hpp>

#include "test_util.hpp"

using namespace psibase::net;
using namespace psibase;
using namespace psibase::test;
using namespace std::literals::chrono_literals;
using Catch::Matchers::ContainsSubstring;

namespace
{
   using bft_node = node<null_link, mock_routing, bft_consensus, ForkDb>;
   using cft_node = node<null_link, mock_routing, cft_consensus, ForkDb>;

   rapidjson::Document loadVectors()
   {
      std::ifstream in{PSIBASE_BLOCK_SECTIONS_VECTORS, std::ios::binary};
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
      return psio::from_pssz<Msg>(std::span<const char>{bytes}.subspan(1));
   }
}  // namespace

TEST_CASE("block parts: the InitMessage vectors", "[parts]")
{
   auto doc = loadVectors();
   REQUIRE(doc["init"].Size() == 4);
   for (const auto& c : doc["init"].GetArray())
   {
      InitMessage msg{.version    = c["version"].GetUint(),
                      .proofs     = c["proofs"].GetBool(),
                      .compressed = c["compressed"].GetBool()};
      INFO(c["log"].GetString());
      CHECK(frame(msg) == unhex(c["frame"]));
      CHECK(msg.to_string() == c["log"].GetString());
      auto read = unframe<InitMessage>(unhex(c["frame"]));
      CHECK(read.version == msg.version);
      CHECK(read.proofs == msg.proofs);
      CHECK(read.compressed == msg.compressed);
   }
   // The frames of the versions before are not this message
   REQUIRE(doc["initBefore"].Size() == 3);
   for (const auto& c : doc["initBefore"].GetArray())
   {
      auto bytes = unhex(c);
      CHECK_THROWS(psio::from_pssz<InitMessage>(std::span<const char>{bytes}.subspan(1)));
   }
}

TEST_CASE("block parts: the BlockPartsMessage vectors", "[parts]")
{
   auto        doc = loadVectors();
   const auto& c   = doc["blockParts"];

   const auto signedBlock = unhex(c["signedBlock"]);
   auto       block       = psio::from_pssz<SignedBlock>(std::span<const char>{signedBlock});
   // BlockMessage is unchanged, to the byte
   CHECK(frame(BlockMessage{block}) == unhex(c["blockMessage"]));

   // deflated parts, and the parts as they are: the same block
   for (const char* name : {"frame", "framePlain"})
   {
      INFO(name);
      const auto bytes = unhex(c[name]);
      auto       msg   = unframe<BlockPartsMessage>(bytes);
      CHECK(frame(msg) == bytes);
      CHECK(psio::to_pssz(blockOfParts(msg)) == signedBlock);
      CHECK(msg.signature == block.signature);
      auto        parts = storedParts(msg.block);
      std::size_t said  = parts[0].size + parts[1].size + parts[2].size;
      CHECK(said == c["inflated"].GetUint64());
      CHECK(msg.to_string() ==
            "block parts: num=" + std::to_string(block.block.header.blockNum) +
                " id=" + loggers::to_string(BlockInfo{block.block.header}.blockId) +
                " bytes=" + std::to_string(msg.block.size()));
   }
   // This node's own parts of the block: sent, and read back
   {
      BlockPartsMessage msg{.block = toStored(block.block), .signature = block.signature};
      CHECK(psio::to_pssz(blockOfParts(unframe<BlockPartsMessage>(frame(msg)))) == signedBlock);
      CHECK(msg.block.size() < unframe<BlockPartsMessage>(unhex(c["framePlain"])).block.size());
   }
   // without proofs: the row with its last part 00, the other parts the
   // same bytes
   {
      auto with    = unframe<BlockPartsMessage>(unhex(c["frame"]));
      auto without = unframe<BlockPartsMessage>(unhex(c["frameWithoutProofs"]));
      CHECK(storedWithoutProofs(with.block) == without.block);
      auto bare = blockOfParts(without);
      CHECK(!bare.block.proofs.has_value());
      auto expected = block;
      expected.block.proofs.reset();
      CHECK(psio::to_pssz(bare) == psio::to_pssz(expected));
   }
   // refused, each under its limit and with its reason (W5)
   REQUIRE(c["refused"].Size() == 5);
   for (const auto& r : c["refused"].GetArray())
   {
      INFO(r["why"].GetString());
      auto msg = unframe<BlockPartsMessage>(unhex(r["frame"]));
      CHECK_THROWS_WITH(blockOfParts(msg, r["limit"].GetUint64()),
                        std::string("block parts are not a block: ") + r["why"].GetString());
   }
}

// W2, W4 and W5 on a node: parts it did not ask for, parts that are not a
// block, and parts taken
TEST_CASE("block parts: a node takes a block in parts only if it asked", "[parts]")
{
   TEST_START(logger);
   SingleNode<bft_node> node({"a", "b", "c", "d"});
   auto                 root  = node.headState();
   auto                 good  = makeBlock(root, "b", 5);
   auto                 block = good.block.block->unpack();
   BlockPartsMessage    parts{.block            = toStored(block.block),
                              .signature        = block.signature,
                              .auxConsensusData = block.auxConsensusData};
   auto                 rootId = node.head().blockId;

   // (the mock network's nodes ask for whole blocks unless told)
   CHECK_THROWS_WITH(node.send(parts), ContainsSubstring("block parts were not asked for"));
   CHECK(node.head().blockId == rootId);

   node.nodes[0].network().ask_compressed = true;
   auto cut = parts;
   cut.block.pop_back();
   CHECK_THROWS_WITH(node.send(cut), ContainsSubstring("block parts are not a block: it ends in a part"));
   // R7 holds for a block in parts as for any block
   auto bare  = parts;
   bare.block = storedWithoutProofs(parts.block);
   CHECK_THROWS_WITH(node.send(bare), ContainsSubstring("block has no proofs section"));
   CHECK(node.head().blockId == rootId);

   node.send(parts);
   node.send(makeViewChange("b", 5));
   node.send(makeViewChange("d", 5));
   CHECK(node.head().blockId == good.id());
   // W4: the row it keeps is the bytes that came
   auto row = node.nodes[0].chain().getStored(good.id());
   REQUIRE(row);
   CHECK(*row == parts.block);
   // W6: the block again, in either form, changes nothing
   node.send(parts);
   node.send(good);
   CHECK(node.head().blockId == good.id());
}

// Nodes that ask for parts and nodes that do not, on one chain
TEST_CASE("block parts: a network of both forms", "[parts]")
{
   TEST_START(logger);

   boost::asio::io_context ctx;
   NodeSet<cft_node>       nodes(ctx);
   auto                    producers = makeAccounts({"a", "b", "c"});
   for (auto prod : producers)
      nodes.add(prod);
   nodes[0].network().ask_compressed = true;
   nodes[2].network().ask_compressed = true;
   nodes.connect_all();
   boot<CftConsensus>(nodes[0], producers);

   runFor(ctx, 2min);

   auto final_state = nodes[0].chain().get_head_state();
   CHECK(final_state->blockId() == nodes[1].chain().get_head_state()->blockId());
   CHECK(final_state->blockId() == nodes[2].chain().get_head_state()->blockId());
   CHECK(final_state->info.header.blockNum > 60);
   // Every node's log has every block, and the same block
   for (BlockNum num = 2; num + 5 < final_state->info.header.blockNum; ++num)
   {
      auto id = nodes[0].chain().get_block_id(num);
      INFO("block " << num);
      auto row0 = nodes[0].chain().getStored(id);
      auto row1 = nodes[1].chain().getStored(id);
      auto row2 = nodes[2].chain().getStored(id);
      REQUIRE(row0);
      REQUIRE(row1);
      REQUIRE(row2);
      CHECK(psio::to_pssz(fromStored(*row0)) == psio::to_pssz(fromStored(*row1)));
      // The two that asked for parts have the same parts
      CHECK(*row0 == *row2);
   }
}
