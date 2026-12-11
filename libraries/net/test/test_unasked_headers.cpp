// What a node writes into its own database (65) when a peer sends it block
// headers nobody asked for (gofractally/psibase#2503).
//
// A BlockHeaderMessage is how a snapshot between nodes begins: the sender
// decides that the receiver is too far behind and sends the headers of the
// changes of producers, then the state. The protocol has no request, so a
// node cannot tell a header it needs from one it does not. What these
// cases hold: a header that leads to no verified snapshot leaves nothing
// in the node's own database, the block log or the block proofs.
//
// Each case says what the node should do. Where the node does not, the
// case fails and shows what it found.

#include <psibase/bft.hpp>

#include <psibase/log.hpp>
#include <psibase/mock_routing.hpp>
#include <psibase/mock_timer.hpp>
#include <psibase/node.hpp>

#include <boost/asio/io_context.hpp>

#include <psio/to_hex.hpp>

#include <iostream>
#include <map>
#include <optional>
#include <span>
#include <string>
#include <utility>
#include <variant>
#include <vector>

#include <catch2/catch_all.hpp>

#include "test_util.hpp"

using namespace psibase::net;
using namespace psibase;
using namespace psibase::test;
using namespace std::literals::chrono_literals;

namespace
{
   using node_type = node<null_link, mock_routing, bft_consensus, ForkDb>;
   using Rows      = std::map<std::vector<char>, std::vector<char>>;

   std::vector<char> chars(std::string_view text)
   {
      return {text.begin(), text.end()};
   }

   // The rows of the node's own database whose keys begin with `prefix`
   Rows ownRows(SystemContext* context, const auto& prefix)
   {
      Rows              result;
      auto&             shared = context->sharedDatabase;
      Database          db{shared, shared.getHead()};
      auto              session   = db.startRead();
      const auto        first     = psio::to_key(prefix);
      std::vector<char> from{first.begin(), first.end()};
      const auto        prefixLen = from.size();
      while (auto found = db.kvGreaterEqualRaw(DbId::nativeSubjective, from, prefixLen))
      {
         from.assign(found->key.begin(), found->key.end());
         result[from].assign(found->value.begin(), found->value.end());
         from.push_back(0);
      }
      return result;
   }

   // The rows of the data of blocks, and of the changes of consensus
   Rows blockDataRows(SystemContext* context)
   {
      return ownRows(context, blockDataPrefix());
   }
   Rows consensusChangeRows(SystemContext* context)
   {
      return ownRows(context, consensusChangePrefix());
   }

   // A header with data, as the message a snapshot begins with
   BlockHeaderMessage headerMessage(const BlockHeader& header, const std::vector<char>& data)
   {
      return BlockHeaderMessage{
          psio::shared_pssz<SignedBlock>{SignedBlock{Block{header}, {}, data}}};
   }

   // The state the node's connection to its one peer is in
   template <typename State>
   bool peerIs(node_type& node)
   {
      auto& peers = node.consensus()._peers;
      REQUIRE(peers.size() == 1);
      return std::holds_alternative<State>(peers[0]->state);
   }
}  // namespace

// A peer the node is in step with sends headers nobody asked for: made-up
// headers, each of a block number above the node's irreversible block and
// with the consensus state every header of the chain shows, and each with
// bytes as its consensus data. No snapshot follows.
TEST_CASE("headers nobody asked for leave nothing in the node's own database",
          "[unasked-headers]")
{
   TEST_START(logger);
   // One producer: its blocks are irreversible as it makes them. The
   // peer is `main`, a node that produces nothing.
   SingleNode<node_type> node({"a"});
   auto&                 a       = node.nodes[0];
   auto&                 chain   = a.chain();
   auto*                 context = node.nodes.nodes[0]->system.get();
   runFor(node.ctx, 5s);
   REQUIRE(chain.commit_index() >= 4);
   // The peer has what the node has, and the connection is in step
   REQUIRE(node.nodes[1].chain().get_head_state()->blockId() == chain.get_head_state()->blockId());
   REQUIRE(peerIs<ConnectionStateReady>(a));

   const auto dataBefore    = blockDataRows(context);
   const auto changesBefore = consensusChangeRows(context);
   const auto commitBefore  = chain.commit_index();
   INFO("rows of the data of blocks before: " << dataBefore.size());

   // What a header has to show: the hash of the consensus the node is
   // under. Any header of the chain shows it.
   const auto  light = chain.light_validate();
   BlockHeader header;
   header.previous       = Checksum256{};
   header.blockNum       = commitBefore + 1000;
   header.producer       = AccountNumber{"nobody"};
   header.consensusState = light.stateHash;
   REQUIRE(chain.get_head_state()->info.header.consensusState == light.stateHash);
   const auto id   = BlockInfo{header}.blockId;
   const auto data = chars("bytes of the peer's choosing");

   // --- one header ---
   node.send(headerMessage(header, data));
   {
      const auto rows = blockDataRows(context);
      INFO("after one header the node is receiving a snapshot: "
           << peerIs<ConnectionStateReceiveFastForward>(a));
      const auto row = chain.getBlockData(id);
      INFO("the row under the key of the header's id: "
           << (row ? std::string{row->begin(), row->end()} : std::string{"(none)"}));
      CHECK(rows.size() == dataBefore.size());
      CHECK(!chain.getBlockData(id).has_value());
   }

   // --- a hundred more, each of another block number, each with a
   // thousand bytes ---
   std::size_t bytes = 0;
   for (int i = 1; i <= 100; ++i)
   {
      header.blockNum = commitBefore + 1000 + i;
      node.send(headerMessage(header, std::vector<char>(1000, static_cast<char>('a' + i % 26))));
   }
   {
      const auto rows = blockDataRows(context);
      for (const auto& [key, value] : rows)
         if (!dataBefore.contains(key))
            bytes += key.size() + value.size();
      INFO("rows of the data of blocks after 101 headers: " << rows.size() << " (" << bytes
                                                            << " bytes more)");
      CHECK(rows.size() == dataBefore.size());
   }
   CHECK(consensusChangeRows(context) == changesBefore);

   // --- the peer goes, and the node goes on ---
   NodeSet<node_type>::adjust_connection(node.nodes[0], node.nodes[1], false, {});
   REQUIRE(a.consensus()._peers.empty());
   runFor(node.ctx, 5s);
   REQUIRE(chain.commit_index() >= commitBefore + 4);
   {
      const auto rows = blockDataRows(context);
      INFO("rows of the data of blocks when the peer has gone and five more blocks are "
           "irreversible: "
           << rows.size());
      std::size_t left = 0;
      for (const auto& [key, value] : rows)
         if (!dataBefore.contains(key) &&
             getBlockNum(psio::from_pssz<BlockDataRow>(value).blockId) >= commitBefore + 1000)
            ++left;
      INFO("of them, rows of the headers that were sent: " << left);
      CHECK(left == 0);
      CHECK(!chain.getBlockData(id).has_value());
   }
}

// The TRUE header of a block the node holds and has not yet made
// irreversible, sent as a header nobody asked for, with data of the peer's
// making: a BlockConfirm of that block by one producer of four, which no
// check of the node would pass. The node must not take it as the data of
// that block; and what reads a block's data must not meet it.
//
// The chain: four producers under BFT, of which the node `a` is one; the
// peer `main` plays the other three. Block 3 is made irreversible by three
// commits. Block 4 is the node's head and not irreversible when the peer
// sends its header. Block 5 is then made irreversible by three commits, and
// block 4 with it.
TEST_CASE("an unasked header of a block the node holds does not become that block's data",
          "[unasked-headers]")
{
   TEST_START(logger);
   SingleNode<node_type> node({"a", "b", "c", "d"});
   auto&                 a       = node.nodes[0];
   auto&                 chain   = a.chain();
   auto*                 context = node.nodes.nodes[0]->system.get();
   REQUIRE(chain.get_head_state()->blockNum() == 2);
   auto block3 = makeBlock(node.headState(), "b", 5);
   node.send(makeViewChange("b", 5));
   node.send(makeViewChange("c", 5));
   node.send(block3);
   REQUIRE(chain.get_head_state()->blockId() == block3.id());
   node.send(makeCommit(block3, "b"));
   node.send(makeCommit(block3, "c"));
   node.send(makeCommit(block3, "d"));
   REQUIRE(chain.commit_index() == 3);
   auto block4 = makeBlock(block3, "b", 5);
   node.send(block4);
   REQUIRE(chain.get_head_state()->blockId() == block4.id());
   REQUIRE(chain.commit_index() == 3);
   REQUIRE(!chain.getBlockData(block4.id()).has_value());
   REQUIRE(peerIs<ConnectionStateReady>(a));
   const auto dataBefore = blockDataRows(context);

   // What the peer sends as the block's data: it reads as a BlockConfirm
   // of block 4, and is of one producer where three are wanted
   const auto planted =
       psio::to_pssz(BlockConfirm{4, {ProducerConfirm{AccountNumber{"b"}, {}}}, std::nullopt});
   {
      const auto light = chain.light_validate();
      REQUIRE(light.stateHash == block4.info().header.consensusState);
      REQUIRE(!light.state.next.has_value());
   }

   // --- the header nobody asked for ---
   std::string threw;
   try
   {
      node.send(headerMessage(block4.info().header, planted));
   }
   catch (std::exception& e)
   {
      threw = e.what();
   }
   INFO("the receive handler threw: " << (threw.empty() ? "(nothing)" : threw));
   INFO("the node is receiving a snapshot: " << peerIs<ConnectionStateReceiveFastForward>(a));
   {
      const auto row = chain.getBlockData(block4.id());
      INFO("the data the node now has for block 4 is the peer's: " << (row && *row == planted));
      CHECK(!row.has_value());
      CHECK(blockDataRows(context) == dataBefore);
   }

   // --- block 5 becomes irreversible, and block 4 with it ---
   auto block5 = makeBlock(block4, "b", 5);
   try
   {
      node.send(block5);
      node.send(makeCommit(block5, "b"));
      node.send(makeCommit(block5, "c"));
      node.send(makeCommit(block5, "d"));
   }
   catch (std::exception& e)
   {
      threw = e.what();
   }
   INFO("while block 5 was made irreversible the node threw: "
        << (threw.empty() ? "(nothing)" : threw));
   REQUIRE(chain.commit_index() == 5);
   {
      const auto row = chain.getBlockData(block4.id());
      INFO("block 4 is irreversible; the data the node has for it is the peer's: "
           << (row && *row == planted));
      CHECK(!(row && *row == planted));
   }

   // --- reader: the light records ---
   // The node's record of the BlockConfirm of block 4, which it gives to
   // whoever asks for the proof of that block
   {
      const auto record = chain.lightRecord(DbId::blockConfirm, 4);
      INFO("the node's light record of block 4's BlockConfirm: "
           << (!record ? "(none)"
                       : *record == planted ? "the peer's bytes"
                                            : "other bytes"));
      INFO("light record errors: " << chain.lightRecordErrors());
      CHECK(!(record && *record == planted));
   }

   // --- reader: what the node gives a peer for that block ---
   // A later head block: the node drops from memory what is irreversible,
   // and block 4 is from then on read from the log.
   auto block6 = makeBlock(block5, "b", 5);
   node.send(block6);
   REQUIRE(chain.get_head_state()->blockId() == block6.id());
   {
      auto sent = chain.get(block4.id());
      REQUIRE(sent.has_value());
      auto data = (*sent)->auxConsensusData();
      INFO("block 4 as the node gives it has data: " << data.has_value()
                                                     << ", and it is the peer's bytes: "
                                                     << (data && data->unpack() == planted));
      CHECK(!(data && data->unpack() == planted));
   }
   // A node that connects now and has nothing is sent the chain. It must
   // come to the node's head.
   {
      // (the first peer goes: what it plays would otherwise be asked of it)
      NodeSet<node_type>::adjust_connection(node.nodes[0], node.nodes[1], false, {});
      std::string clientThrew;
      try
      {
         node.addClient();
         runFor(node.ctx, 10s);
      }
      catch (std::exception& e)
      {
         clientThrew = e.what();
      }
      INFO("with the new peer connected, thrown: "
           << (clientThrew.empty() ? "(nothing)" : clientThrew));
      INFO("the new peer's head is block " << node.clientHead().header.blockNum
                                           << ", the node's is block "
                                           << node.head().header.blockNum);
      CHECK(node.clientHead().blockId == node.head().blockId);
   }
}

// The live path (not a snapshot): a block's data names a block, and the
// node checks the signatures against that block's state. When the node no
// longer holds the named block's state (the block is below its irreversible
// block and out of memory), validate_aux_consensus_data returns without
// checking. What these two cases hold: data the node could not check is not
// held and not passed on.
//
// The first: an ORDINARY block. Blocks 3 and 5 are made irreversible by
// three commits each; block 6 is the head, so the node has dropped block
// 4's state. A second node connects and is sent the chain; it has block 3
// irreversible and still holds block 4's state. Then block 7 comes, by the
// right leader, with commitNum 4 and as its data a BlockConfirm of block 4
// by ONE producer of four.
TEST_CASE("the data of a block that names a block the node has dropped is not taken unchecked",
          "[unchecked-data]")
{
   TEST_START(logger);
   auto record = [](const std::string& line) { std::cout << "RECORD " << line << std::endl; };
   SingleNode<node_type> node({"a", "b", "c", "d"});
   auto&                 a     = node.nodes[0];
   auto&                 chain = a.chain();
   auto                  block3 = makeBlock(node.headState(), "b", 5);
   node.send(makeViewChange("b", 5));
   node.send(makeViewChange("c", 5));
   node.send(block3);
   for (auto p : {"b", "c", "d"})
      node.send(makeCommit(block3, p));
   REQUIRE(chain.commit_index() == 3);
   // The second node connects now and follows the node from here: it is
   // no producer, and the commits the node counts later are not sent to
   // it. So it stays at block 3 irreversible and keeps block 4's state.
   node.addClient();
   node.poll();
   auto& client = node.nodes[2].chain();
   REQUIRE(client.get_head_state()->blockId() == block3.id());
   auto block4 = makeBlock(block3, "b", 5);
   auto block5 = makeBlock(block4, "b", 5);
   auto block6 = makeBlock(block5, "b", 5);
   node.send(block4);
   node.send(block5);
   for (auto p : {"b", "c", "d"})
      node.send(makeCommit(block5, p));
   REQUIRE(chain.commit_index() == 5);
   node.send(block6);
   REQUIRE(chain.get_head_state()->blockId() == block6.id());
   // The node has dropped block 4's state
   REQUIRE(chain.get_state(block4.id()) == nullptr);
   REQUIRE(client.get_head_state()->blockId() == block6.id());
   REQUIRE(client.commit_index() == 3);
   REQUIRE(client.get_state(block4.id()) != nullptr);

   const BlockConfirm madeUp{4, {ProducerConfirm{AccountNumber{"b"}, {}}}, std::nullopt};
   const auto         madeUpBytes = psio::to_pssz(madeUp);
   auto               block7      = makeBlock(block6, "b", 5, madeUp);
   REQUIRE(block7.info().header.commitNum == 4);
   std::string threw;
   try
   {
      node.send(block7);
   }
   catch (std::exception& e)
   {
      threw = e.what();
   }
   const bool taken = chain.get_head_state()->blockId() == block7.id();
   record("ordinary block 7 with a made-up confirm of block 4 (1 of 4): the node took it: " +
          std::to_string(taken) + "; thrown in the network: " +
          (threw.empty() ? std::string{"(nothing)"} : threw));
   record("the node's row under block 7: " +
          std::string{chain.getBlockData(block7.id()) ? "there" : "none"} +
          "; under block 4: " +
          (chain.getBlockData(block4.id())
               ? (*chain.getBlockData(block4.id()) == madeUpBytes ? "the made-up bytes"
                                                                  : "other bytes")
               : "none"));
   record("the second node's head is block " +
          std::to_string(client.get_head_state()->blockNum()) + ", the node's is block " +
          std::to_string(chain.get_head_state()->blockNum()));
   REQUIRE(taken);
   {
      auto held = chain.get(block7.id());
      REQUIRE(held.has_value());
      auto       data = (*held)->auxConsensusData();
      const bool same = data && data->unpack() == madeUpBytes;
      INFO("block 7 as the node holds it in memory has the made-up data: " << same);
      CHECK(!same);
   }
   INFO("thrown in the network: " << (threw.empty() ? "(nothing)" : threw));
   INFO("the second node's head is block " << client.get_head_state()->blockNum()
                                           << ", the node's is block "
                                           << chain.get_head_state()->blockNum());
   CHECK(client.get_head_state()->blockId() == chain.get_head_state()->blockId());

   // From the log: block 7 irreversible (through block 8's commits) and
   // out of memory (block 9 is the head)
   NodeSet<node_type>::adjust_connection(node.nodes[0], node.nodes[2], false, {});
   auto block8 = makeBlock(block7, "b", 5);
   auto block9 = makeBlock(block8, "b", 5);
   node.send(block8);
   for (auto p : {"b", "c", "d"})
      node.send(makeCommit(block8, p));
   REQUIRE(chain.commit_index() == 8);
   node.send(block9);
   REQUIRE(chain.get_state(block7.id()) == nullptr);
   {
      auto fromLog = chain.get(block7.id());
      REQUIRE(fromLog.has_value());
      auto       data = (*fromLog)->auxConsensusData();
      const bool same = data && data->unpack() == madeUpBytes;
      record("block 7 read from the log has data: " + std::to_string(data.has_value()) +
             ", the made-up bytes: " + std::to_string(same));
      CHECK(!same);
   }
}

// The second: the END block of a change of producers, the one block whose
// data a node keeps under the block's own id (keepProof) and the one block
// that needs data. Block 3 announces {a, b, c, e} for {a, b, c, d}; blocks
// 3 and 4 are made irreversible by commits of both sets; block 5 is the
// head, so the node has dropped block 3's state. A second node connects: it
// has block 3 irreversible and holds its state. Then block 6 comes with
// commitNum 3, which ends the change, and as its data a BlockConfirm of
// block 3 by ONE producer of each set.
TEST_CASE("the data of the end block of a change is not kept unchecked", "[unchecked-data]")
{
   TEST_START(logger);
   auto record = [](const std::string& line) { std::cout << "RECORD " << line << std::endl; };
   SingleNode<node_type> node({"a", "b", "c", "d"});
   auto&                 a     = node.nodes[0];
   auto&                 chain = a.chain();
   auto block3 = makeBlock(node.headState(), "b", 5, setProducers(bft("a", "b", "c", "e")));
   node.send(makeViewChange("b", 5));
   node.send(makeViewChange("c", 5));
   node.send(block3);
   REQUIRE(chain.get_head_state()->blockId() == block3.id());
   REQUIRE(chain.get_head_state()->nextProducers != nullptr);
   for (auto p : {"b", "c", "d", "e"})
      node.send(makeCommit(block3, p));
   REQUIRE(chain.commit_index() == 3);
   // (the second node connects now, as in the case before)
   node.addClient();
   node.poll();
   auto& client = node.nodes[2].chain();
   REQUIRE(client.get_head_state()->blockId() == block3.id());
   auto block4 = makeBlock(block3, "b", 5);
   auto block5 = makeBlock(block4, "b", 5);
   node.send(block4);
   for (auto p : {"b", "c", "d", "e"})
      node.send(makeCommit(block4, p));
   REQUIRE(chain.commit_index() == 4);
   node.send(block5);
   REQUIRE(chain.get_head_state()->blockId() == block5.id());
   // (blocks 4 and 5 say commitNum 2: they do not end the change)
   REQUIRE(chain.get_head_state()->nextProducers != nullptr);
   REQUIRE(!chain.get_head_state()->needsIrreversibleSignature());
   // The node has dropped block 3's state
   REQUIRE(chain.get_state(block3.id()) == nullptr);
   REQUIRE(client.get_head_state()->blockId() == block5.id());
   REQUIRE(client.commit_index() == 3);
   REQUIRE(client.get_state(block3.id()) != nullptr);

   const BlockConfirm madeUp{3,
                             {ProducerConfirm{AccountNumber{"b"}, {}}},
                             std::vector{ProducerConfirm{AccountNumber{"b"}, {}}}};
   const auto         madeUpBytes = psio::to_pssz(madeUp);
   auto               block6      = makeBlock(block5, "b", 5, madeUp);
   std::string        threw;
   try
   {
      node.send(block6);
   }
   catch (std::exception& e)
   {
      threw = e.what();
   }
   const bool taken = chain.get_head_state()->blockId() == block6.id();
   record("END block 6 with a made-up confirm of block 3 (1 of 4 in each set): the node took "
          "it: " +
          std::to_string(taken) + "; thrown in the network: " +
          (threw.empty() ? std::string{"(nothing)"} : threw));
   record("the second node's head is block " +
          std::to_string(client.get_head_state()->blockNum()) + ", the node's is block " +
          std::to_string(chain.get_head_state()->blockNum()));
   REQUIRE(taken);
   REQUIRE(chain.get_head_state()->needsIrreversibleSignature());
   {
      const auto row  = chain.getBlockData(block6.id());
      const bool same = row && *row == madeUpBytes;
      INFO("the node's row under block 6 is the made-up data: " << same);
      record("the node's row under END block 6: " +
             std::string{!row ? "none" : same ? "the made-up bytes" : "other bytes"});
      CHECK(!same);
   }
   INFO("thrown in the network: " << (threw.empty() ? "(nothing)" : threw));
   INFO("the second node's head is block " << client.get_head_state()->blockNum()
                                           << ", the node's is block "
                                           << chain.get_head_state()->blockNum());
   CHECK(client.get_head_state()->blockId() == chain.get_head_state()->blockId());

   // From the log: block 6 irreversible through block 7's commits (the new
   // set alone from block 7 on) and out of memory
   NodeSet<node_type>::adjust_connection(node.nodes[0], node.nodes[2], false, {});
   auto block7 = makeBlock(block6, "b", 5);
   auto block8 = makeBlock(block7, "b", 5);
   node.send(block7);
   for (auto p : {"b", "c", "e"})
      node.send(makeCommit(block7, p));
   REQUIRE(chain.commit_index() == 7);
   node.send(block8);
   REQUIRE(chain.get_state(block6.id()) == nullptr);
   {
      auto fromLog = chain.get(block6.id());
      REQUIRE(fromLog.has_value());
      auto       data = (*fromLog)->auxConsensusData();
      const bool same = data && data->unpack() == madeUpBytes;
      record("END block 6 read from the log has data: " + std::to_string(data.has_value()) +
             ", the made-up bytes: " + std::to_string(same));
      INFO("END block 6 read from the log has the made-up data: " << same);
      CHECK(!same);
   }
}

// Not a check of the node: what an honest sender's header message holds,
// and how large the things are that the headers of a snapshot carry. The
// numbers are printed (lines that begin with MEASURE).
TEST_CASE("the size and shape of the headers of a snapshot", "[unasked-headers][shape]")
{
   TEST_START(logger);
   SingleNode<node_type> node({"a"});
   auto&                 chain   = node.nodes[0].chain();
   auto*                 context = node.nodes.nodes[0]->system.get();
   runFor(node.ctx, 3s);
   auto hex = [](std::span<const char> bytes) { return psio::to_hex(bytes.begin(), bytes.end()); };
   auto say = [](const std::string& line) { std::cout << "MEASURE " << line << std::endl; };

   // The message as blocknet's async_send_next makes it
   const auto num      = chain.commit_index();
   auto       blockptr = chain.get_block_by_num(num);
   REQUIRE(blockptr.has_value());
   auto header    = (*blockptr)->block().header().unpack();
   auto signature = (*blockptr)->signature().unpack();
   auto aux       = (*blockptr)->auxConsensusData().unpack();
   auto headerptr = psio::shared_pssz<SignedBlock>(SignedBlock{Block{header}, signature, aux});
   const std::span<const char> whole  = psio::bytes(headerptr);
   const auto                  block  = packedSignedBlockBlockBytes(whole);
   const auto                  packed = packedBlockHeaderBytes(block);
   say("block " + std::to_string(num) + " as a header message: signed block " +
       std::to_string(whole.size()) + " bytes, of which the block " + std::to_string(block.size()) +
       ", of which the header " + std::to_string(packed.size()) + "; signature " +
       std::to_string(signature.size()) + " bytes; data " +
       (aux ? std::to_string(aux->size()) + " bytes" : std::string{"absent"}));
   say("the block's bytes: " + hex(block));
   say("the header's bytes: " + hex(packed));
   say("as the validator's block log holds it: " + hex(storedFromPacked(block)));
   {
      const auto unpacked = psio::from_pssz<Block>(block);
      say("transactions " + std::to_string(unpacked.transactions.size()) + ", subjectiveData " +
          std::to_string(unpacked.subjectiveData.size()) + ", proofHash is zero: " +
          std::to_string(unpacked.proofHash == Checksum256{}) + ", proofs present: " +
          std::to_string(unpacked.proofs.has_value()) + ", failedEvents present: " +
          std::to_string(unpacked.failedEvents.has_value()) + ", deltaCommits present: " +
          std::to_string(unpacked.deltaCommits.has_value()));
      say("the true block's proofHash is zero: " +
          std::to_string((*blockptr)->block().unpack().proofHash == Checksum256{}) +
          "; the true block's proofs present: " +
          std::to_string((*blockptr)->block().unpack().proofs.has_value()) +
          "; the header message's block matches its header (bodyMatchesHeader): " +
          std::to_string(unpacked.bodyMatchesHeader()));
   }

   // A header that announces a consensus of n BFT producers, each with a
   // key of `keyBytes` bytes
   auto announcing = [&](std::size_t n, std::size_t keyBytes)
   {
      BlockHeader  h = header;
      Consensus    c = chain.get_head_state()->readState(context).current;
      BftConsensus bft;
      for (std::size_t i = 0; i < n; ++i)
         bft.producers.push_back(Producer{
             AccountNumber{"producer"},
             Claim{AccountNumber{"verify-sig"}, std::vector<char>(keyBytes, 'k')}, std::nullopt});
      c.data         = std::move(bft);
      h.newConsensus = std::move(c);
      return psio::to_pssz(h).size();
   };
   say("a header: " + std::to_string(psio::to_pssz(header).size()) + " bytes");
   for (std::size_t n : {0, 1, 2, 21, 100, 1000})
      say("a header that announces " + std::to_string(n) + " producers with 91-byte keys: " +
          std::to_string(announcing(n, 91)) + " bytes");
   // A BlockConfirm of n producers, each signature of `sigBytes` bytes
   auto confirm = [&](std::size_t n, std::size_t sigBytes, bool both)
   {
      std::vector<ProducerConfirm> commits(
          n, ProducerConfirm{AccountNumber{"producer"}, std::vector<char>(sigBytes, 's')});
      return psio::to_pssz(BlockConfirm{num, commits,
                                        both ? std::optional{commits} : std::nullopt})
          .size();
   };
   for (std::size_t n : {0, 1, 2, 21, 100, 1000})
      say("a BlockConfirm of " + std::to_string(n) + " commits with 64-byte signatures: " +
          std::to_string(confirm(n, 64, false)) + " bytes; of both sets: " +
          std::to_string(confirm(n, 64, true)) + " bytes");
   SUCCEED();
}
