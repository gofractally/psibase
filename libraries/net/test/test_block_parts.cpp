// The form a node takes blocks in: InitMessage and BlockPartsMessage
// (doc/consensus/block-sections.md, sections 4 and 12), against the `init`,
// `initBefore` and `blockParts` vectors of
// doc/consensus/vectors/block-sections.json, which the Rust node makes.
// And a block's record of failed events in either form
// (doc/consensus/header-v2.md, section 10, M4): `failedEvents` of the
// same file.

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
   CHECK_THAT(frame(BlockMessage{block}), sameBytesAs(unhex(c["blockMessage"])));

   // deflated parts, and the parts as they are: the same block
   for (const char* name : {"frame", "framePlain"})
   {
      INFO(name);
      const auto bytes = unhex(c[name]);
      auto       msg   = unframe<BlockPartsMessage>(bytes);
      CHECK_THAT(frame(msg), sameBytesAs(bytes));
      CHECK_THAT(psio::to_pssz(blockOfParts(msg)), sameBytesAs(signedBlock));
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
      CHECK_THAT(psio::to_pssz(blockOfParts(unframe<BlockPartsMessage>(frame(msg)))),
                 sameBytesAs(signedBlock));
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
      CHECK_THAT(psio::to_pssz(bare), sameBytesAs(psio::to_pssz(expected)));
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

// header-v2.md, M4: the record of failed events is the fourth part of the
// block a BlockPartsMessage carries, to a peer with the proofs sections
// and to one without
TEST_CASE("block parts: the record of failed events, the vectors", "[parts][failed-events]")
{
   auto        doc    = loadVectors();
   const auto& c      = doc["failedEvents"];
   const auto  record = unhex(c["failedEvents"]);

   const auto signedBytes = unhex(c["signedBlock"]);
   auto       block       = psio::from_pssz<SignedBlock>(std::span<const char>{signedBytes});
   REQUIRE(block.block.failedEvents.has_value());
   CHECK(*block.block.failedEvents == record);
   // BlockMessage carries the member of the PSSZ: the frame ends with the
   // signed block's bytes, and gives the block back
   {
      auto bytes = frame(BlockMessage{block});
      REQUIRE(bytes.size() > signedBytes.size());
      CHECK(std::equal(signedBytes.begin(), signedBytes.end(), bytes.end() - signedBytes.size()));
      auto read = unframe<BlockMessage>(bytes).block->unpack();
      CHECK(read.block.failedEvents == block.block.failedEvents);
      CHECK(psio::to_pssz(read) == signedBytes);
   }

   for (const char* name : {"frame", "frameWithoutProofs"})
   {
      INFO(name);
      const bool proofs = std::string_view{name} == "frame";
      const auto bytes  = unhex(c[name]);
      auto       msg    = unframe<BlockPartsMessage>(bytes);
      CHECK(frame(msg) == bytes);
      CHECK(msg.block == unhex(c[proofs ? "storedPlain" : "storedPlainWithoutProofs"]));
      auto read = blockOfParts(msg);
      CHECK(read.block.proofs.has_value() == proofs);
      REQUIRE(read.block.failedEvents.has_value());
      CHECK(*read.block.failedEvents == record);
      CHECK(read.block.bodyMatchesHeader());
      CHECK(psio::to_pssz(read) == unhex(c[proofs ? "signedBlock" : "signedBlockWithoutProofs"]));
      CHECK(storedParts(msg.block)[3] == StoredPart{storedPartPlain, record.size()});
   }
   // The parts made here: the block's row with nothing deflated, and the
   // same row with 00 for its proofs
   {
      BlockPartsMessage msg{.block     = toStored(block.block, std::nullopt),
                            .signature = block.signature};
      CHECK(frame(msg) == unhex(c["frame"]));
      msg.block = storedWithoutProofs(msg.block);
      CHECK(frame(msg) == unhex(c["frameWithoutProofs"]));
      // This node's own parts of the block: sent, and read back
      msg.block = toStored(block.block);
      CHECK(psio::to_pssz(blockOfParts(unframe<BlockPartsMessage>(frame(msg)))) == signedBytes);
   }
   // W5, step 1: the fourth part's length is in the sum held to the limit
   {
      auto        msg   = unframe<BlockPartsMessage>(unhex(c["frame"]));
      auto        parts = storedParts(msg.block);
      std::size_t said  = parts[0].size + parts[1].size + parts[2].size + record.size();
      CHECK(psio::to_pssz(blockOfParts(msg, said)) == signedBytes);
      CHECK_THROWS_WITH(blockOfParts(msg, said - 1),
                        "block parts are not a block: its parts say they are longer than a block "
                        "may be");
   }
   // S8: the rows that are refused are refused as parts
   REQUIRE(c["notStored"].Size() == 3);
   for (const auto& r : c["notStored"].GetArray())
   {
      INFO(r["why"].GetString());
      BlockPartsMessage msg{.block = unhex(r["row"]), .signature = block.signature};
      CHECK_THROWS_WITH(blockOfParts(msg),
                        "block parts are not a block: it has bytes after its last part");
   }
}

// M4 on a node: a block with a record of failed events is held to its
// header on arrival (R7) with the section, in parts and whole. And the
// record is held to the block's index requests (header-v2.md, section
// 10): this node makes none, so a block that has the section is refused
// when it is to be executed, whatever the section holds. The Rust node
// refuses the same blocks (tests/index_threads.rs, "A record on a block
// without index requests"; its text for a section that is no record is
// "the block's record of failed events is not valid").
TEST_CASE("block parts: a node refuses a block with a record of failed events",
          "[parts][failed-events]")
{
   TEST_START(logger);
   // A record of twelve requests of which three failed; the Rust test's
   // record of one request that failed; bytes that are no record. The
   // block makes no index request, so the first two are not its record;
   // the third is none at all, which is told as the block starts.
   const std::vector<std::vector<char>> records{
       {0, 12, 0, 0b11, 0b0100'0100, 0b0100}, {1, 1, 0, 0, 0}, {7}};
   for (const auto& record : records)
      for (bool inParts : {true, false})
      {
         const std::string why =
             record.size() == 1
                 ? "the block's record of failed events is not valid"
                 : "the block's record of failed events does not match its index requests";
         INFO("record of " << record.size() << " bytes, " << (inParts ? "in parts" : "whole"));
         SingleNode<bft_node> node({"a", "b", "c", "d"});
         node.nodes[0].network().ask_compressed = inParts;
         auto root                              = node.headState();
         auto good                              = makeBlock(root, "b", 5);
         auto rootId                            = node.head().blockId;
         auto send                              = [&](const SignedBlock& block)
         {
            if (inParts)
               node.send(BlockPartsMessage{.block            = toStored(block.block),
                                           .signature        = block.signature,
                                           .auxConsensusData = block.auxConsensusData});
            else
               node.send(BlockMessage{block});
         };

         // The section on a block whose header was made without it
         auto block               = good.block.block->unpack();
         block.block.failedEvents = record;
         CHECK_THROWS_WITH(send(block), ContainsSubstring("block body does not match trxHash"));
         CHECK(node.head().blockId == rootId);

         // The block its producer made with the section: M3
         block.block.header.trxHash =
             BlockHashes::trxHashOf(block.block.executionRoot(), block.block.proofHash);
         REQUIRE(block.block.bodyMatchesHeader());
         const auto id = BlockInfo{block.block.header}.blockId;
         CHECK(id != good.id());
         // and the same header with the record changed, or left off
         {
            auto changed = block;
            changed.block.failedEvents->back() ^= 1;
            CHECK_THROWS_WITH(send(changed),
                              ContainsSubstring("block body does not match trxHash"));
            changed = block;
            changed.block.failedEvents.reset();
            CHECK_THROWS_WITH(send(changed),
                              ContainsSubstring("block body does not match trxHash"));
            CHECK(node.head().blockId == rootId);
         }

         // It passes the checks of arrival, and is refused when the node
         // comes to execute it: the head stays
         Logged logged;
         send(block);
         node.send(makeViewChange("b", 5));
         node.send(makeViewChange("d", 5));
         CHECK(node.head().blockId == rootId);
         CHECK(logged.count(why) == 1);
         // the block again, in either form, changes nothing
         send(block);
         node.send(BlockMessage{block});
         CHECK(node.head().blockId == rootId);

         // The same block without the section, under its own header, is
         // taken
         node.send(good.block);
         node.send(makeViewChange("b", 5));
         node.send(makeViewChange("d", 5));
         CHECK(node.head().blockId == good.id());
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

// A block the node still has in memory goes to a peer that asked for parts
// with the consensus data the block carries there, as a whole-block
// message has it: the proof that the block it commits is irreversible.
// (The Rust node sent such a block without it, rs-index-v2 51581971e; its
// test is a_block_in_memory_is_sent_with_the_consensus_data_it_has in
// rust/node/psinode/tests/bft_producer.rs. Here both forms take the
// signature and the data from the one ForkDb::get.)
TEST_CASE("block parts: a block in memory is sent with the consensus data it has", "[parts]")
{
   TEST_START(logger);
   SingleNode<bft_node> node({"a", "b", "c", "d"});
   // A peer that takes its blocks in parts
   node.nodes.add(AccountNumber{"client"});
   node.nodes[2].network().ask_compressed = true;
   NodeSet<bft_node>::adjust_connection(node.nodes[0], node.nodes[2], true, {});

   auto root = node.headState();
   auto b1   = makeBlock(root, "b", 5);
   // The next block commits b1 and carries the proof of it
   std::vector<ProducerConfirm> commits;
   for (std::string_view name : {"b", "c", "d"})
      commits.push_back(ProducerConfirm{scriptProducer(name)});
   auto b2 = makeBlock(b1, "b", 5, BlockConfirm{b1.info().header.blockNum, commits, std::nullopt});
   auto sent = b2.block.block->unpack();
   REQUIRE(sent.auxConsensusData.has_value());
   REQUIRE(sent.block.header.commitNum == b1.info().header.blockNum);

   node.send(makeViewChange("b", 5));
   node.send(makeViewChange("c", 5));
   node.send(b1);
   REQUIRE(node.head().blockId == b1.id());
   node.send(b2);
   node.poll();
   REQUIRE(node.head().blockId == b2.id());
   CHECK(node.nodes[0].chain().commit_index() == b1.info().header.blockNum);

   // The node's block, and the block the peer was sent
   for (int i : {0, 2})
   {
      INFO("node " << i);
      auto held = node.nodes[i].chain().get(b2.id());
      REQUIRE(held);
      auto block = (*held)->unpack();
      REQUIRE(block.auxConsensusData.has_value());
      CHECK(*block.auxConsensusData == *sent.auxConsensusData);
      CHECK(block.signature == sent.signature);
      CHECK(psio::to_pssz(block.block) == psio::to_pssz(sent.block));
   }
   // (it went in parts: the row the peer keeps is the row the node sent)
   auto row0 = node.nodes[0].chain().getStored(b2.id());
   auto row2 = node.nodes[2].chain().getStored(b2.id());
   REQUIRE(row0);
   REQUIRE(row2);
   CHECK(*row0 == *row2);
   CHECK(node.clientHead().blockId == b2.id());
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
