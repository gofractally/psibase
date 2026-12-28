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
#include <psibase/deltaProofVerify.hpp>

#include <psibase/log.hpp>
#include <psibase/mock_routing.hpp>
#include <psibase/mock_timer.hpp>
#include <psibase/node.hpp>

#include <boost/asio/io_context.hpp>

#include <psio/to_hex.hpp>

#include <chrono>
#include <functional>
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

   // The key of a row as the store has it
   std::vector<char> keyOf(const auto& row)
   {
      const auto key = psio::to_key(row.key());
      return {key.begin(), key.end()};
   }

   // Every row of the node's own database
   Rows everyOwnRow(SystemContext* context)
   {
      Rows              result;
      auto&             shared = context->sharedDatabase;
      Database          db{shared, shared.getHead()};
      auto              session = db.startRead();
      std::vector<char> from;
      while (auto found = db.kvGreaterEqualRaw(DbId::nativeSubjective, from, 0))
      {
         from.assign(found->key.begin(), found->key.end());
         result[from].assign(found->value.begin(), found->value.end());
         from.push_back(0);
      }
      return result;
   }

   // The text something is refused with; "taken" if it is not refused.
   const std::string taken = "taken";
   std::string       refusal(auto&& f)
   {
      try
      {
         f();
      }
      catch (std::exception& e)
      {
         return e.what();
      }
      return taken;
   }

   // The header of block `num` of `chain` as the message a snapshot
   // begins with (blocknet's async_send_next): the block's header and
   // nothing of its body, its signature, its consensus data
   psio::shared_pssz<SignedBlock> headerAsSent(ForkDb& chain, BlockNum num)
   {
      auto blockptr = chain.get_block_by_num(num);
      REQUIRE(blockptr.has_value());
      return psio::shared_pssz<SignedBlock>(
          SignedBlock{Block{(*blockptr)->block().header().unpack()},
                      (*blockptr)->signature().unpack(),
                      (*blockptr)->auxConsensusData().unpack()});
   }

   // The bytes of the header in a header message, as they came
   std::size_t headerBytes(const psio::shared_pssz<SignedBlock>& message)
   {
      const std::span<const char> whole = psio::bytes(message);
      return packedBlockHeaderBytes(packedSignedBlockBlockBytes(whole)).size();
   }

   // One part of a snapshot, and everything the sender sends of a state
   struct Part
   {
      DbId                      db;
      std::vector<char>         low;
      std::vector<char>         high;
      std::vector<SnapshotItem> rows;
   };
   std::vector<Part> partsOf(SystemContext* context, ConstRevisionPtr state)
   {
      SnapshotSender    sender(context, std::move(state));
      std::vector<Part> result;
      while (true)
      {
         Part part;
         if (!sender.next(part.db, part.low, part.high, part.rows))
            return result;
         result.push_back(std::move(part));
      }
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
   // (every header has the root of the deployment tree: which root is not
   // looked at where a header comes without its block)
   header.deploymentRoot = Checksum256{};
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

   // --- a hundred more, each of the next block number and built on the
   // one before (neighbours have to be a chain), each with a thousand
   // bytes ---
   std::size_t bytes = 0;
   for (int i = 1; i <= 100; ++i)
   {
      header.previous = BlockInfo{header}.blockId;
      header.blockNum = commitBefore + 1000 + i;
      node.send(headerMessage(header, std::vector<char>(1000, static_cast<char>('a' + i % 26))));
   }
   // (one whose block is more than its header is refused: here the next
   // header with a proofs section that is there and empty)
   {
      auto next     = header;
      next.previous = BlockInfo{header}.blockId;
      next.blockNum = header.blockNum + 1;
      Block block{next};
      block.proofs.emplace();
      CHECK(refusal([&] {
               node.send(BlockHeaderMessage{
                   psio::shared_pssz<SignedBlock>{SignedBlock{std::move(block), {}, data}}});
            }) == std::string(snapshotHeaderCarriesBody));
   }
   // (one that does not build on the one before is refused)
   {
      auto loose     = header;
      loose.previous = Checksum256{};
      loose.blockNum = header.blockNum + 1;
      CHECK(refusal([&] { node.send(headerMessage(loose, data)); }) ==
            std::string(snapshotHeaderDoesNotLink) + std::to_string(header.blockNum));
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
       psio::to_pssz(BlockConfirm{4, {ProducerConfirm{scriptProducer("b"), {}}}, std::nullopt});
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
// A part of a snapshot names the database its rows are of. The node's own
// database is no part of a snapshot: nothing signed covers it. A part of
// it is refused with the words of the loader of a snapshot file, and the
// node's own database is as it was.
TEST_CASE("a part of a snapshot that is of the node's own database is refused",
          "[unasked-headers][own-part]")
{
   TEST_START(logger);
   SingleNode<node_type> node({"a"});
   auto&                 a       = node.nodes[0];
   auto&                 chain   = a.chain();
   auto*                 context = node.nodes.nodes[0]->system.get();
   runFor(node.ctx, 3s);
   REQUIRE(peerIs<ConnectionStateReady>(a));
   const auto before = everyOwnRow(context);

   // A snapshot of a block far ahead (a made-up id)
   BlockHeader header;
   header.blockNum = chain.commit_index() + 1000;
   const auto id   = BlockInfo{header}.blockId;
   // a row that would be the node's change of consensus, and a row that
   // would be a block's data
   ConsensusChangeRow change{header.blockNum, header.blockNum, header.blockNum};
   BlockDataRow       data{id, chars("bytes of the peer's choosing")};
   for (const auto& [key, value] : {std::pair{keyOf(change), psio::to_pssz(change)},
                                    std::pair{keyOf(data), psio::to_pssz(data)}})
   {
      SnapshotPartMessage part{.blockId = id,
                               .db      = DbId::nativeSubjective,
                               .lowKey  = {},
                               .highKey = {},
                               .rows    = {SnapshotItem{key, value}}};
      CHECK(refusal([&] { node.send(part); }) ==
            std::string(snapshotNotBlockData) + psio::to_hex(key));
      CHECK(everyOwnRow(context) == before);
   }
   // A part with no row: the key the part begins at is named
   {
      SnapshotPartMessage part{.blockId = id,
                               .db      = DbId::nativeSubjective,
                               .lowKey  = chars("k"),
                               .highKey = {},
                               .rows    = {}};
      CHECK(refusal([&] { node.send(part); }) == std::string(snapshotNotBlockData) + "6B");
      CHECK(everyOwnRow(context) == before);
   }
}

// The rows of its own database that a node makes from the headers a
// snapshot comes with (the change of consensus each end of a change gives,
// the data of a header's block) are written when the snapshot is verified
// and applied: not when the header comes, not when the snapshot is refused,
// and not when the node has no use for it.
//
// The sender is a chain of one producer. The receiver is a fork database
// with no state, as a node that joins has; it is given what the sender
// sends: the header of block 2 (the one change of consensus this chain
// has), the parts of the state of the head, the checksum and who signed.
TEST_CASE("the rows the headers of a snapshot give are written when it is applied",
          "[unasked-headers][applied]")
{
   TEST_START(logger);
   SingleNode<node_type> node({"a"});
   auto&                 chain   = node.nodes[0].chain();
   auto*                 context = node.nodes.nodes[0]->system.get();
   runFor(node.ctx, 3s);
   const auto* head = chain.get_head_state();
   REQUIRE(head->blockNum() >= 3);
   REQUIRE(head->revision);
   const auto id       = head->blockId();
   const auto parts    = partsOf(context, head->revision);
   const auto checksum = BuildStateChecksum{head->revision, context->sharedDatabase}();
   std::vector<snapshot::StateSignature> signatures;
   for (const auto& [name, claim] : head->producers->activeProducers)
      signatures.push_back({name, claim});
   const auto first = headerAsSent(chain, 2);
   // what the sender has of the change itself
   const auto senderChanges = consensusChangeRows(context);
   REQUIRE(senderChanges.size() == 1);

   TempDatabase db;
   auto         system = db.getSystemContext();
   WasmMemoryCache::instance().init(*system);
   {
      ForkDb                joiner{system.get()};
      LightVerifier<ForkDb> verifier{joiner};
      // (`joined`: the receiver has the snapshot's block already, and
      // its validator, which starts there, passes over the header)
      auto                  loaderOf = [&](bool joined = false)
      {
         auto validator = std::make_unique<LightHeaderState>(joiner.light_validate());
         joiner.push_light_header(*validator, first, verifier);
         if (!joined)
         {
            // held with the validator
            REQUIRE(validator->records.ownRows.size() >= 1);
            CHECK(validator->records.ownRows.front().first == senderChanges.begin()->first);
            CHECK(validator->records.ownRows.front().second == senderChanges.begin()->second);
         }
         auto loader = joiner.start_snapshot(std::move(validator), id);
         for (const auto& part : parts)
            joiner.add_to_snapshot(loader, part.db, part.low, part.high, part.rows);
         REQUIRE(loader.complete());
         return loader;
      };
      // --- the header has come and every part: nothing is written ---
      {
         auto loader = loaderOf();
         CHECK(everyOwnRow(system.get()).empty());
         CHECK(!joiner.lightRecord(DbId::firstBlock, 2));
      }
      CHECK(everyOwnRow(system.get()).empty());
      // --- a snapshot that is refused: nothing is written ---
      {
         auto wrong = checksum;
         wrong.serviceRoot[0] ^= 1;
         BlockHeaderState* loaded = nullptr;
         CHECK(refusal([&] { loaded = joiner.apply_snapshot(loaderOf(), wrong, signatures); }) ==
               "State checksum does not match");
         CHECK(!loaded);
         CHECK(refusal([&] { loaded = joiner.apply_snapshot(loaderOf(), checksum, {}); }) ==
               "Not enough signatures on snapshot");
         CHECK(!loaded);
         CHECK(everyOwnRow(system.get()).empty());
         CHECK(!joiner.lightRecord(DbId::firstBlock, 2));
         CHECK(joiner.get_head_state()->blockNum() == 1);
      }
      // --- the snapshot is applied: the rows are there ---
      {
         BlockHeaderState* loaded = nullptr;
         CHECK(refusal([&] { loaded = joiner.apply_snapshot(loaderOf(), checksum, signatures); }) ==
               taken);
         REQUIRE(loaded);
         CHECK(loaded->blockId() == id);
         CHECK(joiner.commit_index() == head->blockNum());
         CHECK(consensusChangeRows(system.get()) == senderChanges);
         CHECK(joiner.lightRecord(DbId::firstBlock, 2).has_value());
      }
      // --- the same snapshot again: the node has no use for it, and
      // what its headers gave is not written. (A row of the peer's
      // making, put where the headers' rows are held, shows it.)
      {
         const auto         before = everyOwnRow(system.get());
         ConsensusChangeRow made{1000, 1000, 1000};
         auto               loader = loaderOf(true);
         loader.validator->records.holdRow(keyOf(made), psio::to_pssz(made));
         BlockHeaderState* loaded = nullptr;
         CHECK(refusal([&]
                       { loaded = joiner.apply_snapshot(std::move(loader), checksum, signatures); }) ==
               taken);
         CHECK(!loaded);
         CHECK(everyOwnRow(system.get()) == before);
      }
   }
   WasmMemoryCache::instance().cleanup(*system);
   db.sharedState->addSystemContext(std::move(system));
}

// The headers a peer sends before the parts of a snapshot are a chain
// wherever they are neighbours (gofractally/psibase#2502): a header of the
// next number after the last one the node was given, or after the block
// the node starts from, builds on it; and the last header, if it is of the
// snapshot's block or of the one before, is that block or the one it
// builds on. Headers that are not neighbours cannot be held to one another.
TEST_CASE("the headers of a snapshot that are neighbours are a chain", "[unasked-headers][link]")
{
   TEST_START(logger);
   SingleNode<node_type> node({"a"});
   auto&                 chain   = node.nodes[0].chain();
   auto*                 context = node.nodes.nodes[0]->system.get();
   runFor(node.ctx, 6s);
   const auto* head = chain.get_head_state();
   REQUIRE(head->blockNum() >= 6);
   REQUIRE(head->revision);
   const auto id       = head->blockId();
   const auto num      = head->blockNum();
   const auto parts    = partsOf(context, head->revision);
   const auto checksum = BuildStateChecksum{head->revision, context->sharedDatabase}();
   std::vector<snapshot::StateSignature> signatures;
   for (const auto& [name, claim] : head->producers->activeProducers)
      signatures.push_back({name, claim});
   const auto first = headerAsSent(chain, 2);
   // A header of the chain's making with something changed: another
   // block of that number, under the producers the chain has
   auto madeUp = [&](BlockNum n, auto&& change)
   {
      auto header = (*chain.get_block_by_num(n))->block().header().unpack();
      change(header);
      return psio::shared_pssz<SignedBlock>(SignedBlock{Block{header}, {}, {}});
   };
   auto other = [](BlockHeader& header) { header.producer = AccountNumber{"nobody"}; };
   const std::string text{snapshotHeaderDoesNotLink};

   TempDatabase db;
   auto         system = db.getSystemContext();
   WasmMemoryCache::instance().init(*system);
   {
      ForkDb                joiner{system.get()};
      LightVerifier<ForkDb> verifier{joiner};
      auto                  fresh = [&]
      { return std::make_unique<LightHeaderState>(joiner.light_validate()); };
      auto push = [&](LightHeaderState& state, const psio::shared_pssz<SignedBlock>& block)
      { return refusal([&] { joiner.push_light_header(state, block, verifier); }); };
      // What the node says to the snapshot that the headers `given` come
      // before; whether it took it
      auto applied = [&](const std::vector<psio::shared_pssz<SignedBlock>>& given)
      {
         auto validator = fresh();
         for (const auto& block : given)
            REQUIRE(push(*validator, block) == taken);
         auto loader = joiner.start_snapshot(std::move(validator), id);
         for (const auto& part : parts)
            joiner.add_to_snapshot(loader, part.db, part.low, part.high, part.rows);
         return refusal([&] { joiner.apply_snapshot(std::move(loader), checksum, signatures); });
      };

      // --- the first header builds on the block the node starts from ---
      {
         auto validator = fresh();
         CHECK(push(*validator, madeUp(2, [](BlockHeader& header)
                                       { header.previous = sha256("another block", 13); })) ==
               text + "1");
         CHECK(validator->records.ownRows.empty());
      }
      // --- a header of the next number builds on the one before it ---
      {
         auto validator = fresh();
         REQUIRE(push(*validator, first) == taken);
         CHECK(push(*validator, madeUp(3, [](BlockHeader& header)
                                       { header.previous = sha256("another block", 13); })) ==
               text + "2");
         // the chain's block 3 is taken, and block 4 on it
         CHECK(push(*validator, headerAsSent(chain, 3)) == taken);
         CHECK(push(*validator, madeUp(4, [](BlockHeader& header)
                                       { header.previous = sha256("another block", 13); })) ==
               text + "3");
         CHECK(push(*validator, headerAsSent(chain, 4)) == taken);
      }
      // --- headers that are not neighbours are not held to one another:
      // a made-up block 4 after block 2 is pushed ---
      {
         auto validator = fresh();
         REQUIRE(push(*validator, first) == taken);
         CHECK(push(*validator, madeUp(4, other)) == taken);
         // ... and the block after it has to build on it
         CHECK(push(*validator, headerAsSent(chain, 5)) == text + "4");
      }
      CHECK(everyOwnRow(system.get()).empty());
      // --- the last header and the snapshot's block ---
      // another block at the number of the snapshot's block
      CHECK(applied({first, madeUp(num, other)}) == text + std::to_string(num));
      // another block before it than the one it builds on
      CHECK(applied({first, madeUp(num - 1, other)}) == text + std::to_string(num - 1));
      // nothing of them is left
      CHECK(everyOwnRow(system.get()).empty());
      CHECK(joiner.get_head_state()->blockNum() == 1);
      // a made-up block further back cannot be told
      CHECK(applied({first, madeUp(num - 2, other)}) == taken);
      CHECK(joiner.get_head_state()->blockId() == id);
   }
   WasmMemoryCache::instance().cleanup(*system);
   db.sharedState->addSystemContext(std::move(system));
}

// The consensus data a header of a snapshot comes with is kept only if it
// passes the check the data of the end of a change gets: under BFT, a
// BlockConfirm of one of the blocks of the pending change by the producers
// before and the producers after (gofractally/psibase#2503).
//
// - the header that ends a change: verified as it was; what does not pass
//   refuses the header;
// - a header of a change that is pending (the block that announces it,
//   every block up to a snapshot taken inside the change): kept if it
//   passes, dropped if not. A dropped row never refuses the header;
// - any other header: dropped.
//
// A node that joins inside a change needs the second kind: the block it
// makes next carries the data of the block it commits, which is then the
// snapshot's block.
//
// The chain: four producers a, b, c, d under BFT. Block 3 announces a, b,
// c, e. Blocks 4 and 5 are inside the change; block 6 ends it, carrying
// what proves block 3; block 7 is under the new producers alone. (The
// producers have no key: what proves a block is the names of three of the
// four before and three of the four after.)
TEST_CASE("the consensus data of a header of a snapshot is kept only if it is verified",
          "[unasked-headers][data]")
{
   TEST_START(logger);
   SingleNode<node_type> node({"a", "b", "c", "d"});
   auto&                 chain   = node.nodes[0].chain();
   auto*                 context = node.nodes.nodes[0]->system.get();
   auto block3 = makeBlock(node.headState(), "b", 5, setProducers(bft("a", "b", "c", "e")));
   node.send(makeViewChange("b", 5));
   node.send(makeViewChange("c", 5));
   node.send(block3);
   REQUIRE(chain.get_head_state()->blockId() == block3.id());
   REQUIRE(chain.get_head_state()->nextProducers != nullptr);
   auto commitAll = [&](TestBlock& block)
   {
      for (auto p : {"b", "c", "d", "e"})
         node.send(makeCommit(block, p));
   };
   commitAll(block3);
   REQUIRE(chain.commit_index() == 3);
   auto block4 = makeBlock(block3, "b", 5);
   auto block5 = makeBlock(block4, "b", 5);
   node.send(block4);
   commitAll(block4);
   node.send(block5);
   commitAll(block5);
   REQUIRE(chain.commit_index() == 5);
   // The state of block 5, inside the change: what a snapshot of it is
   const auto* at5 = chain.get_head_state();
   REQUIRE(at5->blockId() == block5.id());
   REQUIRE(at5->revision);
   REQUIRE(at5->nextProducers != nullptr);
   const auto id5      = at5->blockId();
   const auto parts    = partsOf(context, at5->revision);
   const auto checksum = BuildStateChecksum{at5->revision, context->sharedDatabase}();
   std::vector<snapshot::StateSignature> signatures;
   for (const auto& [name, claim] : at5->producers->activeProducers)
      signatures.push_back({name, claim});
   // What proves a block of the change
   auto names = [](std::initializer_list<const char*> producers)
   {
      std::vector<ProducerConfirm> result;
      for (auto p : producers)
         result.push_back(ProducerConfirm{scriptProducer(p), {}});
      return result;
   };
   auto confirmOf = [&](BlockNum num)
   { return psio::to_pssz(BlockConfirm{num, names({"b", "c", "d"}), names({"b", "c", "e"})}); };
   // The block that ends the change, and one after it
   auto block6 = makeBlock(block5, "b", 5,
                           BlockConfirm{3, names({"b", "c", "d"}), names({"b", "c", "e"})});
   node.send(block6);
   REQUIRE(chain.get_head_state()->blockId() == block6.id());
   auto block7 = makeBlock(block6, "b", 5);
   node.send(block7);
   REQUIRE(chain.get_head_state()->blockId() == block7.id());
   REQUIRE(chain.get_head_state()->nextProducers == nullptr);

   auto headerOf = [&](BlockNum num)
   {
      auto block = chain.get_block_by_num(num);
      REQUIRE(block.has_value());
      return (*block)->block().header().unpack();
   };
   const auto first = headerAsSent(chain, 2);
   const auto h3 = headerOf(3), h4 = headerOf(4), h5 = headerOf(5), h6 = headerOf(6),
              h7 = headerOf(7);
   REQUIRE(h3.newConsensus.has_value());
   REQUIRE(h4.commitNum < 3);
   REQUIRE(h5.commitNum < 3);
   REQUIRE(h6.commitNum == 3);
   // A header with data, as the sender sends it
   auto message = [](const BlockHeader& header, const std::vector<char>& data)
   { return psio::shared_pssz<SignedBlock>(SignedBlock{Block{header}, {}, data}); };
   using Held   = std::vector<std::pair<std::vector<char>, std::vector<char>>>;
   auto dataRow = [](const BlockHeader& header, const std::vector<char>& data)
   {
      BlockDataRow row{BlockInfo{header}.blockId, data};
      return std::pair{keyOf(row), psio::to_pssz(row)};
   };
   const auto true3 = confirmOf(3);
   const auto true5 = confirmOf(5);

   TempDatabase db;
   auto         system = db.getSystemContext();
   WasmMemoryCache::instance().init(*system);
   {
      ForkDb                joiner{system.get()};
      LightVerifier<ForkDb> verifier{joiner};
      auto                  fresh = [&]
      { return std::make_unique<LightHeaderState>(joiner.light_validate()); };
      auto push = [&](LightHeaderState& state, const psio::shared_pssz<SignedBlock>& block)
      { return refusal([&] { joiner.push_light_header(state, block, verifier); }); };
      // A validator that has the first block and block 3 with what proves
      // it; what it holds then
      Held afterThree;
      auto withThree = [&]
      {
         auto validator = fresh();
         REQUIRE(push(*validator, first) == taken);
         const Held afterFirst = validator->records.ownRows;
         // (the first block: the row of its change, and no data)
         REQUIRE(afterFirst.size() == 1);
         // (and the count of what is held starts again at a verified end)
         REQUIRE(validator->bytesSinceVerified == 0);
         REQUIRE(push(*validator, message(h3, true3)) == taken);
         // counted: the header and the data that is kept
         CHECK(validator->bytesSinceVerified == headerBytes(message(h3, true3)) + true3.size());
         afterThree = afterFirst;
         afterThree.push_back(dataRow(h3, true3));
         // block 3's data is kept: a confirm of block 3, a block of the
         // change, by both sets
         CHECK(validator->records.ownRows == afterThree);
         return validator;
      };

      // --- a header of the pending change: data that does not pass is
      // dropped, and the header is taken ---
      const std::vector<std::pair<std::string, std::vector<char>>> dropped = {
          {"bytes that are no BlockConfirm", chars("bytes of the peer's choosing")},
          {"one producer of each set",
           psio::to_pssz(BlockConfirm{4, names({"b"}), names({"b"})})},
          {"the producers before alone",
           psio::to_pssz(BlockConfirm{4, names({"b", "c", "d"}), std::nullopt})},
          {"a producer that is not of the set after",
           psio::to_pssz(BlockConfirm{4, names({"b", "c", "d"}), names({"b", "c", "d"})})},
          {"a block that is not of the change",
           psio::to_pssz(BlockConfirm{2, names({"b", "c", "d"}), names({"b", "c", "e"})})},
      };
      for (const auto& [what, data] : dropped)
      {
         INFO(what);
         auto       validator = withThree();
         const auto counted   = validator->bytesSinceVerified;
         CHECK(push(*validator, message(h4, data)) == taken);
         CHECK(validator->records.ownRows == afterThree);
         CHECK(validator->prevBlockNum == 4);
         // data that is dropped counts nothing
         CHECK(validator->bytesSinceVerified == counted + headerBytes(message(h4, data)));
      }
      // ... and data that passes is kept: of the block itself, or of an
      // earlier block of the change
      for (BlockNum of : {BlockNum{4}, BlockNum{3}})
      {
         INFO("a confirm of block " << of << " with block 4");
         auto       validator = withThree();
         const auto counted   = validator->bytesSinceVerified;
         CHECK(push(*validator, message(h4, confirmOf(of))) == taken);
         auto expected = afterThree;
         expected.push_back(dataRow(h4, confirmOf(of)));
         CHECK(validator->records.ownRows == expected);
         CHECK(validator->bytesSinceVerified ==
               counted + headerBytes(message(h4, confirmOf(of))) + confirmOf(of).size());
      }

      // --- the header that ends the change ---
      {
         // data that does not pass refuses it, as it did
         auto refused = withThree();
         CHECK(push(*refused, message(h6, psio::to_pssz(BlockConfirm{3, names({"b"}),
                                                                      names({"b"})})))
                   .starts_with("Not enough confirmations"));
         CHECK(refused->records.ownRows == afterThree);
         // what proves block 3 is taken and kept, with the row of the change
         auto       validator = withThree();
         const auto end6      = confirmOf(3);
         CHECK(push(*validator, message(h6, end6)) == taken);
         auto               expected = afterThree;
         ConsensusChangeRow change{3, 3, 6};
         expected.emplace_back(keyOf(change), psio::to_pssz(change));
         expected.push_back(dataRow(h6, end6));
         CHECK(validator->records.ownRows == expected);
         // (a verified end: the count of what is held starts again)
         CHECK(validator->bytesSinceVerified == 0);
         // --- a header that is of no change: dropped, whatever it is ---
         CHECK(push(*validator,
                    message(h7, psio::to_pssz(BlockConfirm{7, names({"b", "c", "e"}),
                                                           std::nullopt}))) == taken);
         CHECK(validator->records.ownRows == expected);
         CHECK(validator->prevBlockNum == 7);
         CHECK(validator->bytesSinceVerified == headerBytes(message(h7, {})));
      }
      // --- the block the data names is from the header's commitNum to
      // the header, as for a block that arrives ---
      {
         auto withFive = [&]
         {
            auto validator = withThree();
            REQUIRE(push(*validator, message(h4, confirmOf(4))) == taken);
            REQUIRE(push(*validator, message(h5, confirmOf(5))) == taken);
            return validator;
         };
         // The header that ends the change, as it is: of a block after it
         CHECK(push(*withFive(), message(h6, confirmOf(7))).starts_with("blockNum out of range"));
         // A header that ends the change by committing block 4, with what
         // proves block 3: a true confirm of a block of the change, and
         // of a block before the one the header commits
         auto h6x      = h6;
         h6x.commitNum = 4;
         CHECK(push(*withFive(), message(h6x, confirmOf(3))).starts_with("blockNum out of range"));
         // ... and with what proves block 4 it is taken
         {
            auto validator = withFive();
            CHECK(push(*validator, message(h6x, confirmOf(4))) == taken);
            ConsensusChangeRow change{3, 4, 6};
            REQUIRE(validator->records.ownRows.size() >= 2);
            CHECK(validator->records.ownRows[validator->records.ownRows.size() - 2] ==
                  std::pair{keyOf(change), psio::to_pssz(change)});
         }
      }
      CHECK(everyOwnRow(system.get()).empty());

      // --- a node that joins inside the change, at block 5: it has the
      // data of the blocks of the change that came with what proves
      // them, the snapshot's block among them, and not the other ---
      {
         auto validator = withThree();
         CHECK(push(*validator,
                    message(h4, psio::to_pssz(BlockConfirm{4, names({"b"}), names({"b"})}))) ==
               taken);
         CHECK(push(*validator, message(h5, true5)) == taken);
         auto loader = joiner.start_snapshot(std::move(validator), id5);
         for (const auto& part : parts)
            joiner.add_to_snapshot(loader, part.db, part.low, part.high, part.rows);
         CHECK(everyOwnRow(system.get()).empty());
         BlockHeaderState* loaded = nullptr;
         CHECK(refusal([&]
                       { loaded = joiner.apply_snapshot(std::move(loader), checksum, signatures); }) ==
               taken);
         REQUIRE(loaded);
         CHECK(loaded->blockId() == id5);
         CHECK(loaded->nextProducers != nullptr);
         CHECK(joiner.getBlockData(BlockInfo{h3}.blockId) == std::optional{true3});
         CHECK(!joiner.getBlockData(BlockInfo{h4}.blockId).has_value());
         CHECK(joiner.getBlockData(id5) == std::optional{true5});
         // (the change is pending: the one row of a change is the first
         // block's)
         CHECK(consensusChangeRows(system.get()).size() == 1);
         CHECK(blockDataRows(system.get()).size() == 2);
      }
   }
   WasmMemoryCache::instance().cleanup(*system);
   db.sharedState->addSystemContext(std::move(system));
}

// What a light validator holds for the headers pushed since the last end of
// a change it verified is bounded (gofractally/psibase#2503): for each
// header its packed header, its signature, and its consensus data if that
// is kept, 32 MiB in all. (What is counted with data that is kept and
// dropped, and that a verified end starts the count again, is with the
// headers of a change of consensus, in the case above.)
TEST_CASE("the headers of a snapshot since the last verified change are bounded",
          "[unasked-headers][budget]")
{
   TEST_START(logger);
   SingleNode<node_type> node({"a"});
   auto&                 chain = node.nodes[0].chain();
   runFor(node.ctx, 4s);
   REQUIRE(chain.get_head_state()->blockNum() >= 4);
   const auto first = headerAsSent(chain, 2);
   // Headers of the peer's making after block 2, each built on the one
   // before, each with a signature of the peer's choosing
   auto header = (*chain.get_block_by_num(3))->block().header().unpack();
   auto next   = [&](std::size_t signature, std::optional<std::vector<char>> data = {})
   {
      auto result = psio::shared_pssz<SignedBlock>(
          SignedBlock{Block{header}, std::vector<char>(signature, 's'), std::move(data)});
      header.previous = BlockInfo{header}.blockId;
      header.blockNum += 1;
      return result;
   };
   const std::size_t mebibyte = std::size_t{1} << 20;
   REQUIRE(maxUnverifiedHeaderBytes == 32 * mebibyte);

   TempDatabase db;
   auto         system = db.getSystemContext();
   WasmMemoryCache::instance().init(*system);
   {
      ForkDb                joiner{system.get()};
      LightVerifier<ForkDb> verifier{joiner};
      auto push = [&](LightHeaderState& state, const psio::shared_pssz<SignedBlock>& block)
      { return refusal([&] { joiner.push_light_header(state, block, verifier); }); };
      LightHeaderState validator{joiner.light_validate()};
      REQUIRE(push(validator, first) == taken);
      REQUIRE(validator.bytesSinceVerified == 0);
      const std::size_t one = headerBytes(next(0));
      header                = (*chain.get_block_by_num(3))->block().header().unpack();
      // a megabyte of data that is not kept counts nothing
      {
         const auto message = next(0, std::vector<char>(mebibyte, 'd'));
         REQUIRE(headerBytes(message) == one);
         CHECK(push(validator, message) == taken);
         CHECK(validator.bytesSinceVerified == one);
         CHECK(validator.records.ownRows.size() == 1);
      }
      // 31 headers that count a mebibyte each with their signature, and
      // one that fills what is left to the byte: taken
      for (int i = 0; i < 31; ++i)
      {
         INFO("header " << i);
         REQUIRE(push(validator, next(mebibyte - one)) == taken);
      }
      CHECK(validator.bytesSinceVerified == one + 31 * mebibyte);
      CHECK(push(validator, next(mebibyte - 2 * one)) == taken);
      CHECK(validator.bytesSinceVerified == maxUnverifiedHeaderBytes);
      // the next one, with nothing but its header, is over
      const auto held = validator.prevBlockNum;
      CHECK(push(validator, next(0)).starts_with(std::string(snapshotHeadersOverBudget)));
      CHECK(validator.prevBlockNum == held);
      CHECK(validator.records.ownRows.size() == 1);
      CHECK(everyOwnRow(system.get()).empty());
   }
   WasmMemoryCache::instance().cleanup(*system);
   db.sharedState->addSystemContext(std::move(system));
}

// Every header has the root of the deployment tree
// (doc/consensus/deployment-directory.md, section 2), also one that comes
// without its block, on the way to a snapshot: a header without the root
// is refused where it comes and is not the header the next one builds on.
// The same header with a root is taken.
TEST_CASE("a header that comes alone without the deployment root is refused", "[unasked-headers]")
{
   TEST_START(logger);
   using Catch::Matchers::ContainsSubstring;
   SingleNode<node_type> node({"a"});
   auto&                 a     = node.nodes[0];
   auto&                 chain = a.chain();
   runFor(node.ctx, 5s);
   REQUIRE(chain.commit_index() >= 4);
   REQUIRE(peerIs<ConnectionStateReady>(a));
   const auto  light = chain.light_validate();
   BlockHeader header;
   header.previous       = Checksum256{};
   header.blockNum       = chain.commit_index() + 1000;
   header.producer       = AccountNumber{"nobody"};
   header.consensusState = light.stateHash;
   REQUIRE(!header.deploymentRoot.has_value());
   CHECK_THROWS_WITH(node.send(headerMessage(header, {})),
                     ContainsSubstring("the header has no deploymentRoot"));
   header.deploymentRoot = Checksum256{};
   node.send(headerMessage(header, {}));
   REQUIRE(peerIs<ConnectionStateReceiveFastForward>(a));
   // (and the next one builds on it: the one that was refused left
   // nothing to build on)
   header.previous = BlockInfo{header}.blockId;
   header.blockNum += 1;
   node.send(headerMessage(header, {}));
   auto without     = header;
   without.previous = BlockInfo{header}.blockId;
   without.blockNum += 1;
   without.deploymentRoot.reset();
   CHECK_THROWS_WITH(node.send(headerMessage(without, {})),
                     ContainsSubstring("the header has no deploymentRoot"));
}

// A peer this node is receiving a snapshot from may send no header and no
// part for snapshotReceiveIdle (30 s): then the node gives the peer up
// (gofractally/psibase#2503). The time runs from when the handler of the
// peer's last header or part returned. Nothing else the peer sends starts
// it again, and the time the node spends in handlers is not the peer's.
TEST_CASE("a peer whose snapshot transfer stops is dropped", "[unasked-headers][idle]")
{
   TEST_START(logger);
   using Clock = psibase::test::mock_clock;
   SingleNode<node_type> node({"a"});
   auto&                 a         = node.nodes[0];
   auto&                 chain     = a.chain();
   auto&                 consensus = a.consensus();
   runFor(node.ctx, 5s);
   REQUIRE(chain.commit_index() >= 4);
   REQUIRE(peerIs<ConnectionStateReady>(a));
   // A peer in step: no time runs, however long nothing comes
   CHECK(!consensus.receive_idle_deadline().has_value());
   runFor(node.ctx, 40s);
   REQUIRE(consensus._peers.size() == 1);
   CHECK(a.network().dropped.empty());

   const auto  light = chain.light_validate();
   BlockHeader header;
   header.previous       = Checksum256{};
   header.blockNum       = chain.commit_index() + 1000;
   header.producer       = AccountNumber{"nobody"};
   header.consensusState = light.stateHash;
   // (every header has the root of the deployment tree: which root is not
   // looked at where a header comes without its block)
   header.deploymentRoot = Checksum256{};
   auto next = [&]
   {
      header.previous = BlockInfo{header}.blockId;
      header.blockNum += 1;
      return headerMessage(header, {});
   };
   auto deadline = [&] { return consensus.receive_idle_deadline(); };

   // --- a header: the time runs from when its handler returned ---
   node.send(headerMessage(header, {}));
   REQUIRE(peerIs<ConnectionStateReceiveFastForward>(a));
   const auto t0 = Clock::now();
   CHECK(deadline() == std::optional{t0 + snapshotReceiveIdle});
   runFor(node.ctx, 29s);
   REQUIRE(consensus._peers.size() == 1);
   // --- another header: it starts again ---
   node.send(next());
   const auto t1 = Clock::now();
   CHECK(t1 >= t0 + 29s);
   CHECK(deadline() == std::optional{t1 + snapshotReceiveIdle});
   runFor(node.ctx, 29s);
   REQUIRE(consensus._peers.size() == 1);
   CHECK(a.network().dropped.empty());
   // --- a message of the peer that is no header and no part (a block
   // the node has): it does not ---
   node.send(BlockMessage{*chain.get_block_by_num(2)});
   CHECK(deadline() == std::optional{t1 + snapshotReceiveIdle});
   // --- the time the node spent in a handler is not the peer's ---
   consensus.receiving_not_idle_for(std::chrono::seconds(10));
   CHECK(deadline() == std::optional{t1 + snapshotReceiveIdle + 10s});
   runFor(node.ctx, 10s);
   REQUIRE(consensus._peers.size() == 1);
   CHECK(a.network().dropped.empty());
   CHECK(consensus.snapshotTransfersStopped == 0);
   // --- nothing more comes: the peer is dropped, and the node goes on ---
   runFor(node.ctx, 2s);
   CHECK(consensus._peers.empty());
   REQUIRE(a.network().dropped.size() == 1);
   CHECK(a.network().dropped[0].second == snapshotTransferStopped);
   CHECK(consensus.snapshotTransfersStopped == 1);
   CHECK(!deadline().has_value());
   const auto before = chain.commit_index();
   runFor(node.ctx, 5s);
   CHECK(chain.commit_index() >= before + 4);
   CHECK(a.network().dropped.size() == 1);
}

// The parts and the verify message of a snapshot, and the time
TEST_CASE("the idle time of a snapshot transfer and its parts", "[unasked-headers][idle]")
{
   TEST_START(logger);
   using Clock = psibase::test::mock_clock;
   SingleNode<node_type> node({"a"});
   auto&                 a         = node.nodes[0];
   auto&                 chain     = a.chain();
   auto&                 consensus = a.consensus();
   auto*                 context   = node.nodes.nodes[0]->system.get();
   runFor(node.ctx, 5s);
   REQUIRE(chain.commit_index() >= 4);
   REQUIRE(peerIs<ConnectionStateReady>(a));
   const auto  parts = partsOf(context, chain.get_head_state()->revision);
   REQUIRE(!parts.empty());
   const auto  light = chain.light_validate();
   BlockHeader header;
   header.previous       = Checksum256{};
   header.blockNum       = chain.commit_index() + 1000;
   header.producer       = AccountNumber{"nobody"};
   header.consensusState = light.stateHash;
   // (every header has the root of the deployment tree: which root is not
   // looked at where a header comes without its block)
   header.deploymentRoot = Checksum256{};
   const auto id         = BlockInfo{header}.blockId;
   auto       deadline   = [&] { return consensus.receive_idle_deadline(); };

   node.send(headerMessage(header, {}));
   REQUIRE(peerIs<ConnectionStateReceiveFastForward>(a));
   CHECK(deadline() == std::optional{Clock::now() + snapshotReceiveIdle});
   runFor(node.ctx, 10s);
   // --- a verify message nothing is done with (no part came): its
   // handler returns, and the time starts again ---
   node.send(SnapshotVerifyMessage{id, {}, {}});
   REQUIRE(peerIs<ConnectionStateReceiveFastForward>(a));
   CHECK(deadline() == std::optional{Clock::now() + snapshotReceiveIdle});
   runFor(node.ctx, 10s);
   // --- a part: it starts again ---
   node.send(SnapshotPartMessage{id, parts[0].db, parts[0].low, parts[0].high, parts[0].rows});
   REQUIRE(peerIs<ConnectionStateReceiveSnapshot>(a));
   CHECK(deadline() == std::optional{Clock::now() + snapshotReceiveIdle});
   runFor(node.ctx, 29s);
   REQUIRE(consensus._peers.size() == 1);
   CHECK(a.network().dropped.empty());
   // --- a part that is refused (of the node's own database): the
   // handler returns all the same ---
   CHECK(refusal([&] {
            node.send(SnapshotPartMessage{id, DbId::nativeSubjective, {}, {}, {}});
         }).starts_with(std::string(snapshotNotBlockData)));
   CHECK(deadline() == std::optional{Clock::now() + snapshotReceiveIdle});
   runFor(node.ctx, 10s);
   // --- the verify message of a snapshot that is not whole: refused.
   // The time was stopped when its handler began and does not start
   // again (the peer is dropped for what it sent) ---
   CHECK(refusal([&] { node.send(SnapshotVerifyMessage{id, {}, {}}); }) != taken);
   CHECK(!deadline().has_value());
   CHECK(consensus.snapshotTransfersStopped == 0);
   // --- the peer goes ---
   NodeSet<node_type>::adjust_connection(node.nodes[0], node.nodes[1], false, {});
   REQUIRE(consensus._peers.empty());
   CHECK(!deadline().has_value());
   const auto before = chain.commit_index();
   runFor(node.ctx, 40s);
   CHECK(chain.commit_index() >= before + 30);
   CHECK(a.network().dropped.empty());
}

// The block of a header a peer sends before the parts of a snapshot is its
// header and nothing else (gofractally/psibase#2503): no transaction, no
// subjective data, a proof hash of zero, and no proofs, failed events or
// delta commits section (not one that is there and empty either). Packed,
// such a block is its header and 48 bytes more, which is what both nodes
// send. A header whose block is anything else is refused before anything of
// it is used, whatever its number: nothing of a body is held or written.
TEST_CASE("a header of a snapshot carries no body", "[unasked-headers][body]")
{
   TEST_START(logger);
   SingleNode<node_type> node({"a"});
   auto&                 chain = node.nodes[0].chain();
   runFor(node.ctx, 6s);
   REQUIRE(chain.get_head_state()->blockNum() >= 6);
   const std::string text{snapshotHeaderCarriesBody};

   // What the node sends: the block's bytes are its header's and
   // headerOnlyBlockBytes more
   for (BlockNum n = 2; n <= 5; ++n)
   {
      const auto                  sent  = headerAsSent(chain, n);
      const std::span<const char> whole = psio::bytes(sent);
      const auto                  block = packedSignedBlockBlockBytes(whole);
      CHECK(block.size() == packedBlockHeaderBytes(block).size() + headerOnlyBlockBytes);
   }
   // The header of block `n` of the chain as it is sent, with something
   // more in its block
   auto with = [&](BlockNum n, const std::function<void(Block&)>& change)
   {
      auto  blockptr = *chain.get_block_by_num(n);
      Block block{blockptr->block().header().unpack()};
      change(block);
      return psio::shared_pssz<SignedBlock>(SignedBlock{std::move(block),
                                                        blockptr->signature().unpack(),
                                                        blockptr->auxConsensusData().unpack()});
   };
   const std::vector<std::pair<std::string, std::function<void(Block&)>>> bodies = {
       {"a transaction",
        [](Block& block) { block.transactions.push_back(psio::shared_pssz<Transaction>{Transaction{}}); }},
       {"subjective data", [](Block& block) { block.subjectiveData.emplace_back(); }},
       // (the one that is no larger than a header's block)
       {"a proof hash", [](Block& block) { block.proofHash = sha256("proofs", 6); }},
       {"a proofs section that is empty", [](Block& block) { block.proofs.emplace(); }},
       {"failed events that are empty", [](Block& block) { block.failedEvents.emplace(); }},
       {"delta commits that are empty", [](Block& block) { block.deltaCommits.emplace(); }},
   };
   {
      const auto                  sent  = with(3, bodies[2].second);
      const std::span<const char> whole = psio::bytes(sent);
      const auto                  block = packedSignedBlockBlockBytes(whole);
      REQUIRE(block.size() == packedBlockHeaderBytes(block).size() + headerOnlyBlockBytes);
   }

   TempDatabase db;
   auto         system = db.getSystemContext();
   WasmMemoryCache::instance().init(*system);
   {
      ForkDb                joiner{system.get()};
      LightVerifier<ForkDb> verifier{joiner};
      auto                  fresh = [&]
      { return std::make_unique<LightHeaderState>(joiner.light_validate()); };
      auto push = [&](LightHeaderState& state, const psio::shared_pssz<SignedBlock>& block)
      { return refusal([&] { joiner.push_light_header(state, block, verifier); }); };
      // What the validator's own revision has of the block log
      auto logged = [&](const LightHeaderState& state, BlockNum n)
      {
         Database database{system->sharedDatabase, state.revision};
         auto     session = database.startRead();
         return database.kvGetRaw(DbId::blockLog, psio::encode(psio::key{}, n)).has_value();
      };

      for (const auto& [name, change] : bodies)
      {
         INFO("the block has " << name);
         // --- the first header ---
         {
            auto validator = fresh();
            CHECK(push(*validator, with(2, change)) == text);
            CHECK(validator->prevBlockNum == 1);
            CHECK(validator->records.ownRows.empty());
            CHECK(!validator->records.firstBlock.has_value());
            CHECK(!logged(*validator, 2));
         }
         // --- a header after others; the validator is as it was, and the
         // header as the node sends it is taken ---
         {
            auto validator = fresh();
            REQUIRE(push(*validator, headerAsSent(chain, 2)) == taken);
            REQUIRE(push(*validator, headerAsSent(chain, 3)) == taken);
            CHECK(push(*validator, with(4, change)) == text);
            CHECK(validator->prevBlockNum == 3);
            CHECK(!logged(*validator, 4));
            // --- a header of a block the validator is past ---
            CHECK(push(*validator, with(2, change)) == text);
            CHECK(push(*validator, headerAsSent(chain, 2)) == taken);
            CHECK(push(*validator, headerAsSent(chain, 4)) == taken);
            CHECK(logged(*validator, 4));
         }
      }
      // --- the block itself, as the node holds it ---
      {
         auto validator = fresh();
         CHECK(push(*validator, *chain.get_block_by_num(2)) == text);
         CHECK(validator->prevBlockNum == 1);
         CHECK(!logged(*validator, 2));
      }
      CHECK(everyOwnRow(system.get()).empty());
   }
   WasmMemoryCache::instance().cleanup(*system);
   db.sharedState->addSystemContext(std::move(system));
}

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
