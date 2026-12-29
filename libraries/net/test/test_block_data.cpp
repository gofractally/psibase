// The consensus data a node stores under the id of a block of its own
// chain (gofractally/psibase#2503): a BlockDataRow. It is what the node
// gives a peer as that block's data, and what its record of the block's
// BlockConfirm is written from.
//
// One check for every such row (bft.hpp, verifyBlockData): exactly a
// BlockConfirm; of a block from the row's block's commitNum to the row's
// block; signed by the producers, and the next producers where a change is
// pending, of the row's block's own state. A row the node wrote in this
// run from data it verified stands; any other row is held to the check
// when its block becomes irreversible, and at start.
//
// The twins of the Rust node's tests (rust/node/psinode/tests/
// light_records.rs):
//   a_row_that_does_not_verify_is_removed_when_its_block_becomes_irreversible
//   the_row_of_a_block_that_ends_a_change_is_kept
//   verified_data_replaces_the_row_and_reports_only_a_row_that_does_not_verify
//   a_row_the_node_verified_is_not_checked_again
//   the_row_of_the_block_that_becomes_irreversible_now_is_settled_before_its_record
//   a_row_the_node_could_not_check_is_left_and_checked_again
//   data_the_node_could_not_check_as_its_block_arrives_is_not_bad_data
//   the_row_of_a_block_on_a_fork_that_dies_goes_with_the_block
// and the check at start, which has no test there; and the node's own
// count of a block's commits, which goes the way verified data goes.
//
// And the consensus data a block ARRIVES with (gofractally/psibase#2504;
// the rule and its cases E1 to H3 are in
// rust/node/psinode/SNAPSHOT-AND-BLOCKLOG.md). The block that ends a
// change of the producers is the one block that needs data: its data is
// held to the whole check as it arrives, whether or not the node holds
// the state of the block named, and the block is not taken with data that
// fails. Any other block is taken whatever its data: data that fails is
// dropped, data the node cannot check is neither used nor stored. The
// twins of
//   the_data_of_an_end_block_is_checked_when_the_block_it_names_is_let_go
//   the_data_of_an_end_block_on_a_fork_names_a_block_of_its_fork
//   the_counts_of_a_block_confirm_are_read_from_its_bytes
//   an_ordinary_block_is_taken_without_data_that_does_not_hold
//   a_one_producer_block_is_taken_without_data_that_does_not_hold
//   data_a_relay_cannot_check_is_checked_by_the_node_that_can
// The producers of those chains have no key, there as here: a confirm
// holds by the producers it names. The last case here is of producers
// that have keys, where it holds by its signatures.

#include <psibase/bft.hpp>

#include <psibase/OpenSSLProver.hpp>
#include <psibase/log.hpp>
#include <psibase/mock_routing.hpp>
#include <psibase/mock_timer.hpp>
#include <psibase/node.hpp>
#include <psibase/verifier.hpp>

#include <boost/asio/io_context.hpp>

#include <algorithm>
#include <chrono>
#include <cstdint>
#include <initializer_list>
#include <map>
#include <memory>
#include <optional>
#include <string>
#include <string_view>
#include <utility>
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

   // (the producers of these chains have no key: a confirm holds by the
   // producers it names, which is the part these cases are about)
   std::vector<ProducerConfirm> by(std::initializer_list<const char*> producers)
   {
      std::vector<ProducerConfirm> result;
      for (auto p : producers)
         result.push_back(ProducerConfirm{scriptProducer(p), {}});
      return result;
   }

   std::vector<char> confirm(BlockNum num, std::initializer_list<const char*> producers)
   {
      return psio::to_pssz(BlockConfirm{num, by(producers), std::nullopt});
   }

   // The text something is refused with; "taken" if it is not refused.
   std::string refusal(auto&& f)
   {
      try
      {
         f();
      }
      catch (std::exception& e)
      {
         return e.what();
      }
      return "taken";
   }

   std::vector<char> bytesOf(const psio::shared_pssz<SignedBlock>& block)
   {
      const auto bytes = psio::bytes(block);
      return {bytes.begin(), bytes.end()};
   }
   std::vector<char> bytesOf(const TestBlock& block)
   {
      return bytesOf(block.block.block);
   }

   // `block` with `aux` as its data and, if one is given, `signature` as
   // its signature: the same block, by its id. (The producers of the
   // chains without keys sign with no bytes, and any bytes there are
   // refused when the block is run: L4 of doc/consensus/header-v2.md. So
   // the cases without keys leave the signature empty; that a signature's
   // bytes are held as they came is in the case with keys.)
   TestBlock withData(const TestBlock&                 block,
                      std::vector<char>                aux,
                      std::optional<std::vector<char>> signature = {})
   {
      SignedBlock copy      = block.block.block->unpack();
      copy.auxConsensusData = std::move(aux);
      if (signature)
         copy.signature = std::move(*signature);
      TestBlock result{BlockMessage{copy}, block.state};
      REQUIRE(result.id() == block.id());
      return result;
   }

   // How many times the node's first peer has sent it consensus data that
   // did not verify
   std::uint32_t failures(node_type& node)
   {
      auto& peers = node.consensus()._peers;
      REQUIRE(!peers.empty());
      return peers[0]->dataFailures;
   }

   // The copy of `block` that the node holds is the block without data:
   // the record of the block's and the signature's bytes as they came.
   void heldWithoutData(ForkDb& chain, const TestBlock& block, const std::string& what)
   {
      INFO(what);
      const auto came = bytesOf(block);
      const auto held = chain.get(block.id());
      REQUIRE(held.has_value());
      CHECK(!(*held)->auxConsensusData().has_value());
      const auto packed = bytesOf(*held);
      CHECK(packed == packedSignedBlockWithoutData(came));
      CHECK(std::ranges::equal(packedSignedBlockBlockBytes(packed),
                               packedSignedBlockBlockBytes(came)));
      SignedBlock sent = block.block.block->unpack();
      CHECK(psio::from_pssz<SignedBlock>(packed).signature == sent.signature);
      sent.auxConsensusData.reset();
      CHECK(packed == psio::to_pssz(sent));
   }

   const std::string notUsedLine = " does not verify and is not used: ";
   std::string       dataOf(BlockNum num)
   {
      return "the consensus data of block " + std::to_string(num);
   }

   // A check the node could not run (a failure of its own): of the row
   // under a block, and of the data a block came with
   const std::string rowNotChecked =
       ": its stored consensus data was not checked, this node could not run the check: ";
   const std::string dataNotChecked =
       ": the consensus data it came with was not checked, this node could not run the check: ";
   std::string blockText(BlockNum num, const Checksum256& id)
   {
      return "block " + std::to_string(num) + " " + loggers::to_string(id);
   }
   const char* name(ForkDb::BlockDataFault::Kind kind)
   {
      switch (kind)
      {
         case ForkDb::BlockDataFault::engine:
            return "engine";
         case ForkDb::BlockDataFault::timeout:
            return "timeout";
         case ForkDb::BlockDataFault::deferred:
            return "deferred";
         case ForkDb::BlockDataFault::store:
            return "store";
      }
      return "?";
   }

   const std::string removedLine  = " does not verify; removed";
   const std::string replacedLine = " was not what this node verified; replaced";
   std::string       storedDataOf(BlockNum num)
   {
      return "the stored consensus data of block " + std::to_string(num);
   }

   // Four BFT producers, of which the node `a` is one; the peer `main`
   // plays the other three. Block 3 is irreversible, by the confirm that
   // block 4 came with; block 4 is the head and has no row.
   struct Block4AtTheHead
   {
      SingleNode<node_type>    node{std::vector<std::string_view>{"a", "b", "c", "d"}};
      std::optional<TestBlock> block3, block4;
      Block4AtTheHead()
      {
         auto& chain = node.nodes[0].chain();
         REQUIRE(chain.get_head_state()->blockNum() == 2);
         block3 = makeBlock(node.headState(), "b", 5);
         node.send(makeViewChange("b", 5));
         node.send(makeViewChange("c", 5));
         node.send(*block3);
         REQUIRE(chain.get_head_state()->blockId() == block3->id());
         block4 =
             makeBlock(*block3, "b", 5, BlockConfirm{3, by({"b", "c", "d"}), std::nullopt});
         node.send(*block4);
         REQUIRE(chain.get_head_state()->blockId() == block4->id());
         REQUIRE(chain.commit_index() == 3);
         REQUIRE(!chain.getBlockData(block4->id()).has_value());
         REQUIRE(chain.getBlockData(block3->id()) == confirm(3, {"b", "c", "d"}));
         REQUIRE(chain.lightRecordErrors() == 0);
      }
   };

   // Producers that have a key each. The test holds the keys: it makes
   // the blocks of a chain, each signed by its producer, and the commits
   // of a block, each signed by the producer that commits.
   struct Keyed
   {
      std::map<std::string, std::shared_ptr<OpenSSLProver>, std::less<>> keys;
      explicit Keyed(std::initializer_list<const char*> names)
      {
         for (auto name : names)
            keys.emplace(name, std::make_shared<OpenSSLProver>(verifierFor(KeyType::secp256k1)));
      }
      const OpenSSLProver& key(std::string_view name) const
      {
         auto pos = keys.find(name);
         REQUIRE(pos != keys.end());
         return *pos->second;
      }
      ConsensusData set(std::initializer_list<const char*> names) const
      {
         std::vector<Producer> result;
         for (auto name : names)
            result.push_back(Producer{AccountNumber{name}, claimOf(key(name).key())});
         return BftConsensus{std::move(result)};
      }
      // The commits of the block `id` by `names`, in the order a confirm
      // lists them
      std::vector<ProducerConfirm> commits(const Checksum256&                 id,
                                           std::initializer_list<const char*> names) const
      {
         std::vector<ProducerConfirm> result;
         for (auto name : names)
         {
            const auto claim = claimOf(key(name).key());
            const auto message =
                serializeUnsignedMessage(CommitMessage{id, AccountNumber{name}, claim});
            result.push_back(
                ProducerConfirm{AccountNumber{name}, key(name).prove(message, claim)});
         }
         std::ranges::sort(result, {}, &ProducerConfirm::producer);
         return result;
      }
      // `block` signed by its producer, with `aux` as its data if given
      TestBlock sign(const TestBlock& block, std::optional<std::vector<char>> aux = {}) const
      {
         SignedBlock copy = block.block.block->unpack();
         const auto  info = block.info();
         const auto  name = info.header.producer.str();
         copy.signature   = key(name).prove(BlockSignatureInfo(info), claimOf(key(name).key()));
         if (aux)
            copy.auxConsensusData = std::move(*aux);
         TestBlock result{BlockMessage{copy}, block.state};
         REQUIRE(result.id() == block.id());
         return result;
      }
   };

   // The node is stopped as a kill stops it, and started on its database
   void restart(SingleNode<node_type>& node)
   {
      auto& ctx = node.ctx;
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
          ctx, scriptProducer("a"), std::make_shared<CompoundProver>(), std::move(db));
   }
}  // namespace

// A row under the id of a block the node holds, which the node did not
// write from data it verified, is held to the check when the block becomes
// irreversible: here a BlockConfirm of block 4 by one producer of four.
// Block 4 becomes irreversible through the confirm of block 5 that block 6
// comes with. The row is removed, no record is made of it, and a node that
// has nothing is sent the chain by this node and takes it.
TEST_CASE("a row that does not verify is removed when its block becomes irreversible",
          "[block-data]")
{
   TEST_START(logger);
   Logged          log;
   Block4AtTheHead f;
   auto&           node  = f.node;
   auto&           chain = node.nodes[0].chain();
   const auto      id4   = f.block4->id();

   const auto planted = confirm(4, {"b"});
   chain.setBlockData(id4, std::vector<char>{planted});
   REQUIRE(chain.getBlockData(id4) == planted);

   auto block5 = makeBlock(*f.block4, "b", 5);
   node.send(block5);
   REQUIRE(chain.get_head_state()->blockId() == block5.id());
   REQUIRE(chain.commit_index() == 3);
   const BlockConfirm of5{5, by({"b", "c", "d"}), std::nullopt};
   auto               block6 = makeBlock(block5, "b", 5, of5);
   node.send(block6);
   REQUIRE(chain.get_head_state()->blockId() == block6.id());
   REQUIRE(chain.commit_index() == 5);

   {
      const auto row = chain.getBlockData(id4);
      INFO("the row that was put under block 4 is there: " << row.has_value());
      CHECK(!row.has_value());
   }
   CHECK(chain.blockDataRemoved() == 1);
   CHECK(chain.blockDataReplaced() == 0);
   CHECK(!chain.lightRecord(DbId::blockConfirm, 4).has_value());
   CHECK(chain.lightRecord(DbId::blockConfirm, 5) == psio::to_pssz(of5));
   CHECK(chain.lightRecordErrors() == 0);
   CHECK(log.count(storedDataOf(4) + removedLine) == 1);
   CHECK(log.count(removedLine) == 1);
   CHECK(log.count(replacedLine) == 0);

   // What the node gives for block 4 once it reads it from its log (a
   // later head block: what is irreversible is dropped from memory)
   auto block7 = makeBlock(block6, "b", 5);
   node.send(block7);
   REQUIRE(chain.get_head_state()->blockId() == block7.id());
   {
      auto sent = chain.get(id4);
      REQUIRE(sent.has_value());
      CHECK(!(*sent)->auxConsensusData().has_value());
   }
   // A node that connects now and has nothing is sent the chain, and
   // comes to this node's head.
   {
      // (the first peer goes: what it plays would otherwise be asked of it)
      NodeSet<node_type>::adjust_connection(node.nodes[0], node.nodes[1], false, {});
      const auto threw = refusal(
          [&]
          {
             node.addClient();
             runFor(node.ctx, 10s);
          });
      INFO("with the new peer connected: " << threw);
      INFO("the new peer's head is block " << node.clientHead().header.blockNum
                                           << ", the node's is block "
                                           << node.head().header.blockNum);
      CHECK(node.clientHead().blockId == node.head().blockId);
      // (the confirm of block 5 came with block 6)
      CHECK(node.nodes[2].chain().commit_index() >= 4);
   }
}

// What the row above would have been to a node that was sent it: block 5
// with a BlockConfirm of block 5 by one producer of four as its data. A
// node takes such a block without the data (gofractally/psibase#2504;
// until that rule it refused the block and dropped the peer: "Not enough
// confirmations").
TEST_CASE("a block with consensus data that does not verify is taken without it",
          "[block-data]")
{
   TEST_START(logger);
   Block4AtTheHead f;
   auto&           node       = f.node;
   auto&           chain      = node.nodes[0].chain();
   auto            good       = makeBlock(*f.block4, "b", 5);
   auto            withTheRow = withData(good, confirm(5, {"b"}));
   const auto      said       = refusal([&] { node.send(withTheRow); });
   INFO(said);
   CHECK(said == "taken");
   heldWithoutData(chain, withTheRow, "block 5");
   CHECK(chain.get_head_state()->blockId() == good.id());
   CHECK(chain.commit_index() == 3);
   CHECK(!chain.getBlockData(good.id()).has_value());
   CHECK(failures(node.nodes[0]) == 1);
   CHECK(chain.blockDataRemoved() == 0);
   CHECK(chain.blockDataReplaced() == 0);
   // What the node sends on: a node that connects now and has nothing is
   // sent block 5 without the data.
   {
      // (the first peer goes: what it plays would otherwise be asked of it)
      NodeSet<node_type>::adjust_connection(node.nodes[0], node.nodes[1], false, {});
      const auto threw = refusal(
          [&]
          {
             node.addClient();
             runFor(node.ctx, 10s);
          });
      INFO("with the new peer connected: " << threw);
      REQUIRE(node.clientHead().blockId == good.id());
      const auto sent = node.nodes[2].chain().get(good.id());
      REQUIRE(sent.has_value());
      CHECK(bytesOf(*sent) == packedSignedBlockWithoutData(bytesOf(withTheRow)));
      CHECK(failures(node.nodes[2]) == 0);
   }
}

// The row of a block that ends a change of the producers is the data the
// block came with: a confirm of an EARLIER block (from its commitNum on),
// by the producers before and after. Held to the check again when the end
// becomes irreversible (as after a restart, when the node no longer knows
// it verified the row), it passes and is kept, and the record of the
// change is made. And where the end has no row then, the data the block
// came with is stored.
TEST_CASE("the row of a block that ends a change of producers is kept", "[block-data]")
{
   TEST_START(logger);
   const bool            rowGone = GENERATE(false, true);
   Logged                log;
   SingleNode<node_type> node(std::vector<std::string_view>{"a", "b", "c", "d"});
   auto&                 chain = node.nodes[0].chain();
   REQUIRE(chain.get_head_state()->blockNum() == 2);
   // Block 3 begins the change, block 5 ends it: it says that block 4 is
   // irreversible, and comes with the confirm of block 4 by both sets.
   auto block3 = makeBlock(node.headState(), "b", 5, setProducers(bft("a", "b", "c", "e")));
   node.send(makeViewChange("b", 5));
   node.send(makeViewChange("c", 5));
   node.send(block3);
   REQUIRE(chain.get_head_state()->blockId() == block3.id());
   REQUIRE(chain.get_head_state()->nextProducers != nullptr);
   auto block4 = makeBlock(block3, "b", 5);
   node.send(block4);
   REQUIRE(chain.get_head_state()->blockId() == block4.id());
   REQUIRE(chain.commit_index() < 3);
   const BlockConfirm of4{4, by({"b", "c", "d"}), by({"b", "c", "e"})};
   const auto         data   = psio::to_pssz(of4);
   auto               block5 = makeBlock(block4, "b", 5, of4);
   node.send(block5);
   const auto id5 = block5.id();
   REQUIRE(chain.get_head_state()->blockId() == id5);
   REQUIRE(chain.get_head_state()->needsIrreversibleSignature());
   REQUIRE(chain.commit_index() == 4);
   {
      const auto row = chain.getBlockData(id5);
      INFO("the end has a row: " << row.has_value());
      CHECK(row == data);
   }
   CHECK(chain.verifiedBlockData.contains(id5));
   // (as after a restart: the node no longer knows it verified the row)
   chain.verifiedBlockData.clear();
   if (rowGone)
      chain.removeBlockData(id5);

   auto block6 = makeBlock(block5, "b", 5);
   node.send(block6);
   REQUIRE(chain.get_head_state()->blockId() == block6.id());
   REQUIRE(chain.get_head_state()->nextProducers == nullptr);
   auto block7 =
       makeBlock(block6, "b", 5, BlockConfirm{6, by({"b", "c", "e"}), std::nullopt});
   node.send(block7);
   REQUIRE(chain.get_head_state()->blockId() == block7.id());
   REQUIRE(chain.commit_index() == 6);

   INFO("the end had lost its row before it became irreversible: " << rowGone);
   CHECK(chain.getBlockData(id5) == data);
   CHECK(chain.getBlockData(block4.id()) == data);
   CHECK(chain.blockDataRemoved() == 0);
   CHECK(chain.blockDataReplaced() == 0);
   CHECK(log.count(removedLine) == 0);
   CHECK(log.count(replacedLine) == 0);
   {
      const auto bytes = chain.lightRecord(DbId::producerChange, 3);
      REQUIRE(bytes.has_value());
      const auto record = psio::from_pssz<ProducerChangeRecord>(*bytes);
      CHECK(record.start == 3);
      CHECK(record.end == 5);
      CHECK(record.proofKind == ProducerChangeRecord::blockConfirm);
      CHECK(record.proof == data);
   }
   CHECK(chain.lightRecordErrors() == 0);
}

// Data the node verified for a block replaces the row under its id. Two
// confirms of one block that both verify are rarely the same bytes (each
// holds the commits its maker counted): one replaces the other and nothing
// is reported. A row that does not pass the check is reported when it is
// replaced.
TEST_CASE("verified data replaces the row and reports only a row that does not verify",
          "[block-data]")
{
   TEST_START(logger);
   Logged          log;
   Block4AtTheHead f;
   auto&           chain = f.node.nodes[0].chain();
   const auto      id4   = f.block4->id();
   const auto      one   = confirm(4, {"a", "b", "c"});
   const auto      other = confirm(4, {"b", "c", "d"});

   chain.setVerifiedBlockData(id4, std::vector<char>{one});
   CHECK(chain.getBlockData(id4) == one);
   CHECK(chain.verifiedBlockData.contains(id4));
   // (as after a restart: the node no longer knows it verified the row)
   chain.verifiedBlockData.clear();
   chain.setVerifiedBlockData(id4, std::vector<char>{other});
   CHECK(chain.getBlockData(id4) == other);
   CHECK(chain.blockDataRemoved() == 0);
   CHECK(chain.blockDataReplaced() == 0);
   CHECK(log.count(replacedLine) == 0);

   chain.verifiedBlockData.clear();
   chain.setBlockData(id4, confirm(4, {"b"}));
   chain.setVerifiedBlockData(id4, std::vector<char>{one});
   CHECK(chain.getBlockData(id4) == one);
   CHECK(chain.blockDataRemoved() == 0);
   CHECK(chain.blockDataReplaced() == 1);
   CHECK(log.count(storedDataOf(4) + replacedLine) == 1);
   CHECK(log.count(replacedLine) == 1);
   CHECK(log.count(removedLine) == 0);

   // The same under a block that is not on the node's best chain (the
   // data of a block that ends a change of producers is kept on any
   // fork): a row there that does not pass the check is reported too.
   // Here it is another block 5 beside the node's blocks 5 and 6.
   auto block5 = makeBlock(*f.block4, "b", 5);
   auto block6 = makeBlock(block5, "b", 5);
   f.node.send(block5);
   f.node.send(block6);
   auto five = makeOtherBlock(block5);
   f.node.send(five);
   REQUIRE(chain.get_head_state()->blockId() == block6.id());
   REQUIRE(chain.get_block_id(5) == block5.id());
   REQUIRE(chain.get_state(five.id()) != nullptr);
   const auto ofFive = confirm(5, {"b", "c", "d"});
   chain.setBlockData(five.id(), confirm(5, {"b"}));
   chain.setVerifiedBlockData(five.id(), std::vector<char>{ofFive});
   CHECK(chain.getBlockData(five.id()) == ofFive);
   CHECK(chain.verifiedBlockData.contains(five.id()));
   CHECK(chain.blockDataRemoved() == 0);
   CHECK(chain.blockDataReplaced() == 2);
   CHECK(log.count(storedDataOf(5) + replacedLine) == 1);
   CHECK(log.count(replacedLine) == 2);
}

// The node's own count of a block's commits is data the node verified, and
// goes the way such data goes (bft.hpp, save_commit_data). Here a row that
// does not pass the check lies under the id of block 5 when the node has
// three commits of it: the row is the node's count afterwards, and the row
// it wrote over is reported, once.
TEST_CASE("the node's own count of a block's commits replaces the row and reports it",
          "[block-data]")
{
   TEST_START(logger);
   Logged          log;
   Block4AtTheHead f;
   auto&           node  = f.node;
   auto&           chain = node.nodes[0].chain();

   auto block5 = makeBlock(*f.block4, "b", 5);
   node.send(block5);
   REQUIRE(chain.get_head_state()->blockId() == block5.id());
   REQUIRE(chain.commit_index() == 3);
   REQUIRE(!chain.getBlockData(block5.id()).has_value());

   const auto planted = confirm(5, {"b"});
   chain.setBlockData(block5.id(), std::vector<char>{planted});
   REQUIRE(chain.getBlockData(block5.id()) == planted);
   REQUIRE(chain.blockDataReplaced() == 0);

   node.send(makeCommit(block5, "b"));
   node.send(makeCommit(block5, "c"));
   node.send(makeCommit(block5, "d"));
   REQUIRE(chain.commit_index() == 5);

   const auto row = chain.getBlockData(block5.id());
   REQUIRE(row.has_value());
   CHECK(*row != planted);
   {
      const auto counted = psio::from_pssz<BlockConfirm>(*row);
      CHECK(counted.blockNum == 5);
      std::vector<AccountNumber> producers;
      for (const auto& commit : counted.commits)
         producers.push_back(commit.producer);
      INFO("the commits counted: " << producers.size());
      CHECK(producers.size() >= 3);
      for (auto p : {"b", "c", "d"})
         CHECK(std::ranges::find(producers, scriptProducer(p)) != producers.end());
      CHECK(!counted.nextCommits.has_value());
   }
   CHECK(chain.blockDataReplaced() == 1);
   CHECK(chain.blockDataRemoved() == 0);
   CHECK(log.count(storedDataOf(5) + replacedLine) == 1);
   CHECK(log.count(replacedLine) == 1);
   CHECK(log.count(removedLine) == 0);
   CHECK(chain.lightRecord(DbId::blockConfirm, 5) == *row);
   CHECK(chain.lightRecordErrors() == 0);
}

// At start the blocks after the irreversible one are read with the row
// under their id as their data, and are sent from that copy. A row that
// does not pass the check is removed and the block is held without it; a
// row that passes stays, and its block is held with it.
TEST_CASE("at start a stored row that does not verify is removed", "[block-data]")
{
   TEST_START(logger);
   const bool      holds = GENERATE(false, true);
   Logged          log;
   Block4AtTheHead f;
   const auto      id3 = f.block3->id();
   const auto      id4 = f.block4->id();
   const auto      row = holds ? confirm(4, {"b", "c", "d"}) : confirm(4, {"b"});
   f.node.nodes[0].chain().setBlockData(id4, std::vector<char>{row});

   restart(f.node);

   auto& chain = f.node.nodes[0].chain();
   REQUIRE(chain.get_head_state()->blockId() == id4);
   // the test's premise: block 4 is after the irreversible block
   REQUIRE(chain.commit_index() == 3);
   auto held = chain.get(id4);
   REQUIRE(held.has_value());
   INFO("the row passes the check: " << holds);
   if (holds)
   {
      CHECK(chain.getBlockData(id4) == row);
      auto data = (*held)->auxConsensusData();
      REQUIRE(data.has_value());
      CHECK(data->unpack() == row);
      CHECK(chain.blockDataRemoved() == 0);
      CHECK(log.count(removedLine) == 0);
   }
   else
   {
      CHECK(!chain.getBlockData(id4).has_value());
      CHECK(!(*held)->auxConsensusData().has_value());
      CHECK(chain.blockDataRemoved() == 1);
      CHECK(log.count(storedDataOf(4) + removedLine) == 1);
      CHECK(log.count(removedLine) == 1);
   }
   CHECK(chain.blockDataReplaced() == 0);
   CHECK(log.count(replacedLine) == 0);
   // (the row of the irreversible block is not looked at)
   CHECK(chain.getBlockData(id3) == confirm(3, {"b", "c", "d"}));
}

// In steady state (each block comes with the confirm of the block before
// it) a row is written from data the node verified as it came, and is not
// held to the check again: not when its block becomes irreversible, and
// not at the commit after that one. The twin of
// a_row_the_node_verified_is_not_checked_again.
TEST_CASE("a row the node verified is not checked again", "[block-data]")
{
   TEST_START(logger);
   Block4AtTheHead f;
   auto&           node   = f.node;
   auto&           chain  = node.nodes[0].chain();
   const auto      before = chain.blockDataChecks();
   auto            prev   = *f.block4;
   for (BlockNum num = 5; num <= 12; ++num)
   {
      INFO("block " << num);
      auto block =
          makeBlock(prev, "b", 5, BlockConfirm{num - 1, by({"b", "c", "d"}), std::nullopt});
      node.send(block);
      REQUIRE(chain.get_head_state()->blockId() == block.id());
      REQUIRE(chain.commit_index() == num - 1);
      prev = block;
   }
   // (checks of a stored row over eight blocks)
   CHECK(chain.blockDataChecks() - before == 0);
   CHECK(chain.blockDataRemoved() == 0);
   CHECK(chain.blockDataReplaced() == 0);
   for (BlockNum num = 4; num <= 11; ++num)
   {
      INFO("block " << num);
      CHECK(chain.lightRecord(DbId::blockConfirm, num) == confirm(num, {"b", "c", "d"}));
   }
   CHECK(chain.lightRecordErrors() == 0);
}

// A block's confirm is in its light record only from a row that passed
// the check: the row under the block that becomes irreversible in THIS
// commit is settled before the record is written. Here a row the node
// did not verify (as one from before a restart) lies under block 5 when
// block 5 becomes irreversible, and nothing replaces it on the way. The
// twin of
// the_row_of_the_block_that_becomes_irreversible_now_is_settled_before_its_record.
TEST_CASE("the row of the block that becomes irreversible now is settled before its record",
          "[block-data]")
{
   TEST_START(logger);
   {
      Block4AtTheHead f;
      auto&           node   = f.node;
      auto&           chain  = node.nodes[0].chain();
      auto            block5 = makeBlock(*f.block4, "b", 5);
      node.send(block5);
      REQUIRE(chain.get_head_state()->blockId() == block5.id());
      REQUIRE(chain.commit_index() == 3);
      const auto planted = confirm(5, {"b"});
      chain.setBlockData(block5.id(), std::vector<char>{planted});
      REQUIRE(chain.commit(5));
      REQUIRE(chain.commit_index() == 5);
      // (the record of block 5 does not have the row that was planted)
      CHECK(!chain.lightRecord(DbId::blockConfirm, 5).has_value());
      CHECK(!chain.getBlockData(block5.id()).has_value());
      CHECK(chain.blockDataRemoved() == 1);
      CHECK(chain.blockDataReplaced() == 0);
      CHECK(chain.lightRecordErrors() == 0);
   }
   // And a row that passes is in the record, checked once.
   {
      Block4AtTheHead f;
      auto&           node   = f.node;
      auto&           chain  = node.nodes[0].chain();
      auto            block5 = makeBlock(*f.block4, "b", 5);
      node.send(block5);
      REQUIRE(chain.get_head_state()->blockId() == block5.id());
      const auto good = confirm(5, {"b", "c", "d"});
      chain.setBlockData(block5.id(), std::vector<char>{good});
      const auto before = chain.blockDataChecks();
      REQUIRE(chain.commit(5));
      CHECK(chain.lightRecord(DbId::blockConfirm, 5) == good);
      auto block6 = makeBlock(block5, "b", 5);
      node.send(block6);
      auto block7 =
          makeBlock(block6, "b", 5, BlockConfirm{6, by({"b", "c", "d"}), std::nullopt});
      node.send(block7);
      REQUIRE(chain.get_head_state()->blockId() == block7.id());
      CHECK(chain.commit_index() == 6);
      CHECK(chain.getBlockData(block5.id()) == good);
      // (checks of the row of block 5)
      CHECK(chain.blockDataChecks() - before == 1);
      CHECK(chain.blockDataRemoved() == 0);
      CHECK(chain.blockDataReplaced() == 0);
      CHECK(chain.lightRecordErrors() == 0);
   }
}

// A row is removed only when the check ANSWERS no. Where the node could
// not run the check (the engine, a timeout, work put off, the store: a
// failure of the node's own) the row stays as it is, not as one the node
// verified: no light record is made of it, and it is checked again at the
// next commit. The twin of
// a_row_the_node_could_not_check_is_left_and_checked_again. (There a
// failure of the store under the check stops the node; this node has no
// such stop yet, gofractally/psibase#2500, and leaves the row as for the
// other kinds.)
TEST_CASE("a row the node could not check is left and checked again", "[block-data]")
{
   TEST_START(logger);
   using Fault     = ForkDb::BlockDataFault;
   const auto kind = GENERATE(Fault::engine, Fault::timeout, Fault::deferred, Fault::store);
   INFO("the failure: " << name(kind));
   Logged          log;
   Block4AtTheHead f;
   auto&           node   = f.node;
   auto&           chain  = node.nodes[0].chain();
   auto            block5 = makeBlock(*f.block4, "b", 5);
   node.send(block5);
   REQUIRE(chain.get_head_state()->blockId() == block5.id());
   REQUIRE(chain.commit_index() == 3);
   const auto id4 = f.block4->id();
   const auto row = confirm(4, {"b", "c", "d"});
   // (not data the node verified in this run: as a row from before a
   // restart)
   chain.setBlockData(id4, std::vector<char>{row});
   const auto before = chain.blockDataChecks();
   chain.blockDataFault = Fault{kind, 1};
   REQUIRE(chain.commit(5));
   {
      const auto left = chain.getBlockData(id4);
      INFO("the row is there: " << left.has_value());
      CHECK(left == row);
   }
   CHECK(chain.blockDataRemoved() == 0);
   CHECK(chain.blockDataReplaced() == 0);
   CHECK(chain.blockDataChecksPutOff() == 1);
   // (no record from a row that was not checked)
   CHECK(!chain.lightRecord(DbId::blockConfirm, 4).has_value());
   CHECK(!chain.verifiedBlockData.contains(id4));
   CHECK(log.count(blockText(4, id4) + rowNotChecked) == 1);
   CHECK(log.count(removedLine) == 0);

   // The next commit: the row is checked, passes, and its record is made.
   auto block6 =
       makeBlock(block5, "b", 5, BlockConfirm{5, by({"b", "c", "d"}), std::nullopt});
   node.send(block6);
   auto block7 =
       makeBlock(block6, "b", 5, BlockConfirm{6, by({"b", "c", "d"}), std::nullopt});
   node.send(block7);
   REQUIRE(chain.get_head_state()->blockId() == block7.id());
   CHECK(chain.commit_index() == 6);
   CHECK(chain.getBlockData(id4) == row);
   CHECK(chain.lightRecord(DbId::blockConfirm, 4) == row);
   // (checks of the row of block 4)
   CHECK(chain.blockDataChecks() - before == 2);
   CHECK(chain.blockDataChecksPutOff() == 1);
   CHECK(chain.blockDataRemoved() == 0);
   CHECK(chain.blockDataReplaced() == 0);
   CHECK(chain.lightRecordErrors() == 0);
   CHECK(log.count(rowNotChecked) == 1);
}

// The same where a block arrives: data the node could not check is not
// data that does not hold. The block is taken as it came, nothing is
// stored or used from its data, the peer is not counted against and
// stays; for the block that ends a change too. The twin of
// data_the_node_could_not_check_as_its_block_arrives_is_not_bad_data.
TEST_CASE("data the node could not check as its block arrives is not bad data",
          "[block-data]")
{
   TEST_START(logger);
   using Fault     = ForkDb::BlockDataFault;
   const auto kind = GENERATE(Fault::engine, Fault::timeout, Fault::deferred, Fault::store);
   INFO("the failure: " << name(kind));
   // a block that does not end a change
   {
      Logged          log;
      Block4AtTheHead f;
      auto&           node  = f.node;
      auto&           chain = node.nodes[0].chain();
      const auto      id4   = f.block4->id();
      auto            block5 =
          makeBlock(*f.block4, "b", 5, BlockConfirm{4, by({"b", "c", "d"}), std::nullopt});
      chain.blockDataFault = Fault{kind, 1};
      CHECK_NOTHROW(node.send(block5));
      REQUIRE(chain.get_head_state()->blockId() == block5.id());
      {
         // the block as the node holds it: as it came, with its data
         const auto held = chain.get(block5.id());
         REQUIRE(held.has_value());
         CHECK(bytesOf(*held) == bytesOf(block5));
      }
      CHECK(failures(node.nodes[0]) == 0);
      // (no row from data that was not checked)
      CHECK(!chain.getBlockData(id4).has_value());
      CHECK(chain.commit_index() == 3);
      CHECK(chain.blockDataChecksPutOff() == 1);
      CHECK(log.count(blockText(5, block5.id()) + dataNotChecked) == 1);
      CHECK(log.count(notUsedLine) == 0);
   }
   // the block that ends a change
   {
      Logged                log;
      SingleNode<node_type> node(std::vector<std::string_view>{"a", "b", "c", "d"});
      auto&                 chain = node.nodes[0].chain();
      REQUIRE(chain.get_head_state()->blockNum() == 2);
      auto block3 =
          makeBlock(node.headState(), "b", 5, setProducers(bft("a", "b", "c", "e")));
      node.send(makeViewChange("b", 5));
      node.send(makeViewChange("c", 5));
      node.send(block3);
      REQUIRE(chain.get_head_state()->blockId() == block3.id());
      auto block4 = makeBlock(block3, "b", 5);
      node.send(block4);
      REQUIRE(chain.get_head_state()->blockId() == block4.id());
      const BlockConfirm of4{4, by({"b", "c", "d"}), by({"b", "c", "e"})};
      auto               end = makeBlock(block4, "b", 5, of4);
      const auto         id5 = end.id();
      chain.blockDataFault   = Fault{kind, 1};
      {
         const auto threw = refusal([&] { node.send(end); });
         INFO("the end of a change, sent: " << threw);
         CHECK(threw == "taken");
      }
      {
         const auto state = chain.get_state(id5);
         INFO("the end of a change is held: " << (state != nullptr));
         REQUIRE(state != nullptr);
         CHECK(state->needsIrreversibleSignature());
      }
      CHECK(failures(node.nodes[0]) == 0);
      // (no row from data that was not checked)
      CHECK(!chain.getBlockData(id5).has_value());
      CHECK(!chain.getBlockData(block4.id()).has_value());
      CHECK(!chain.verifiedBlockData.contains(id5));
      CHECK(chain.blockDataChecksPutOff() == 1);
      CHECK(log.count(blockText(5, id5) + dataNotChecked) == 1);
      CHECK(log.count(notUsedLine) == 0);
   }
}

// Only "the check answered no" removes or replaces a row, at every place
// a stored row is held to the check. The case above is the commit; these
// are the other three: where verified data meets a row
// (setVerifiedBlockData), where the data an end of a change came with
// meets a row (keepProof), and at start (checkBlockDataAtStart). A row
// the node could not check is left, or written over without a report:
// nothing is known of it. (No twins: the Rust tests are of the commit and
// of a block's arrival.)
TEST_CASE("a row the node could not check is not reported and not removed", "[block-data]")
{
   TEST_START(logger);
   using Fault = ForkDb::BlockDataFault;
   // Verified data meets a row that would not pass: with the check not
   // run, the row is written over (the data is verified) and nothing is
   // reported of the row.
   {
      Logged          log;
      Block4AtTheHead f;
      auto&           chain = f.node.nodes[0].chain();
      const auto      id4   = f.block4->id();
      const auto      one   = confirm(4, {"a", "b", "c"});
      chain.setBlockData(id4, confirm(4, {"b"}));
      chain.blockDataFault = Fault{Fault::engine, 1};
      chain.setVerifiedBlockData(id4, std::vector<char>{one});
      CHECK(chain.getBlockData(id4) == one);
      CHECK(chain.verifiedBlockData.contains(id4));
      CHECK(chain.blockDataReplaced() == 0);
      CHECK(chain.blockDataRemoved() == 0);
      CHECK(chain.blockDataChecksPutOff() == 1);
      CHECK(log.count(replacedLine) == 0);
      CHECK(log.count(blockText(4, id4) + rowNotChecked) == 1);
   }
   // The end of a change arrives with data that holds, and another row
   // lies under its id (one that would pass). The check of that row
   // cannot be run: the row is left as it is, not as a row the node
   // verified.
   {
      Logged                log;
      SingleNode<node_type> node(std::vector<std::string_view>{"a", "b", "c", "d"});
      auto&                 chain = node.nodes[0].chain();
      auto block3 =
          makeBlock(node.headState(), "b", 5, setProducers(bft("a", "b", "c", "e")));
      node.send(makeViewChange("b", 5));
      node.send(makeViewChange("c", 5));
      node.send(block3);
      auto block4 = makeBlock(block3, "b", 5);
      node.send(block4);
      REQUIRE(chain.get_head_state()->blockId() == block4.id());
      const BlockConfirm of4{4, by({"b", "c", "d"}), by({"b", "c", "e"})};
      auto               end = makeBlock(block4, "b", 5, of4);
      const auto         id5 = end.id();
      // (another confirm of block 4 by both sets: it would pass)
      const auto other =
          psio::to_pssz(BlockConfirm{4, by({"a", "b", "c"}), by({"a", "b", "c"})});
      REQUIRE(other != psio::to_pssz(of4));
      chain.setBlockData(id5, std::vector<char>{other});
      // (the first check is of the data as the block arrives; the second
      // is of the row under the block)
      chain.blockDataFault = Fault{Fault::timeout, 2};
      node.send(end);
      REQUIRE(chain.get_head_state()->blockId() == id5);
      REQUIRE(chain.commit_index() == 4);
      REQUIRE(!chain.blockDataFault.has_value());
      {
         const auto row = chain.getBlockData(id5);
         INFO("the row under the end is the one that lay there: " << (row == other));
         CHECK(row == other);
      }
      CHECK(!chain.verifiedBlockData.contains(id5));
      CHECK(chain.blockDataReplaced() == 0);
      CHECK(chain.blockDataRemoved() == 0);
      CHECK(chain.blockDataChecksPutOff() == 1);
      CHECK(log.count(replacedLine) == 0);
      CHECK(log.count(blockText(5, id5) + rowNotChecked) == 1);
   }
   // At start: a row above the irreversible block that would not pass
   // stays while the check cannot be run, and is removed when it can.
   {
      Logged          log;
      Block4AtTheHead f;
      auto&           chain = f.node.nodes[0].chain();
      const auto      id4   = f.block4->id();
      const auto      row   = confirm(4, {"b"});
      chain.setBlockData(id4, std::vector<char>{row});
      chain.blockDataFault = Fault{Fault::deferred, 1};
      chain.checkBlockDataAtStart();
      CHECK(chain.getBlockData(id4) == row);
      CHECK(chain.blockDataRemoved() == 0);
      CHECK(chain.blockDataChecksPutOff() == 1);
      CHECK(log.count(removedLine) == 0);
      CHECK(log.count(blockText(4, id4) + rowNotChecked) == 1);
      chain.checkBlockDataAtStart();
      CHECK(!chain.getBlockData(id4).has_value());
      CHECK(chain.blockDataRemoved() == 1);
      CHECK(log.count(storedDataOf(4) + removedLine) == 1);
   }
}

// The row under a block that never becomes irreversible goes with the
// block (gofractally/psibase#2469): a row is of a block the node holds or
// of a block of its chain. Here the end of a change on the node's own
// block 6, stored with the data it came with (which the node verified),
// when another block 6 becomes irreversible: the node's own blocks 6 and
// 7 are a fork that died. The twin of
// the_row_of_a_block_on_a_fork_that_dies_goes_with_the_block. And a block
// that is erased (one refused after it was held) takes its row with it.
TEST_CASE("the row of a block on a fork that dies goes with the block", "[block-data]")
{
   TEST_START(logger);
   {
      SingleNode<node_type> node(std::vector<std::string_view>{"a", "b", "c", "d"});
      auto&                 chain  = node.nodes[0].chain();
      auto                  block3 = makeBlock(node.headState(), "b", 5);
      node.send(makeViewChange("b", 5));
      node.send(makeViewChange("c", 5));
      node.send(block3);
      auto block4 =
          makeBlock(block3, "b", 5, BlockConfirm{3, by({"b", "c", "d"}), std::nullopt});
      node.send(block4);
      REQUIRE(chain.commit_index() == 3);
      // Block 5 announces {a, b, c, e}
      auto block5 = makeBlock(block4, "b", 5, setProducers(bft("a", "b", "c", "e")));
      node.send(block5);
      REQUIRE(chain.get_head_state()->blockId() == block5.id());
      REQUIRE(chain.get_head_state()->nextProducers != nullptr);
      auto block6 = makeBlock(block5, "b", 5);
      node.send(block6);
      // The node has the end of the change on its own block 6, with the
      // data that end came with (a confirm of block 5, which both chains
      // have).
      const BlockConfirm of5{5, by({"b", "c", "d"}), by({"b", "c", "e"})};
      auto               ownEnd = makeBlock(block6, "b", 5, of5);
      node.send(ownEnd);
      const auto id6 = block6.id();
      const auto id7 = ownEnd.id();
      REQUIRE(chain.get_head_state()->blockId() == id7);
      REQUIRE(chain.get_head_state()->needsIrreversibleSignature());
      REQUIRE(chain.commit_index() == 5);
      // (the data the end came with)
      REQUIRE(chain.getBlockData(id7) == psio::to_pssz(of5));
      REQUIRE(chain.verifiedBlockData.contains(id7));

      // The other block 6 is the one that becomes irreversible: the
      // node's own blocks 6 and 7 are a fork that died.
      auto six = makeOtherBlock(block6);
      REQUIRE(six.id() != id6);
      const BlockConfirm of6{6, by({"b", "c", "d"}), by({"b", "c", "e"})};
      auto               end = makeBlock(six, "b", 5, of6);
      node.send(six);
      {
         const auto said = refusal([&] { node.send(end); });
         INFO("the end of the change on the other block 6, sent: " << said);
         CHECK(said == "taken");
      }
      REQUIRE(chain.commit_index() == 6);
      REQUIRE(chain.get_block_id(6) == six.id());
      {
         const bool held = chain.get_state(id7) != nullptr || chain.get_state(id6) != nullptr;
         INFO("the fork that died is still held: " << held);
         REQUIRE(!held);
      }
      {
         // the row under the end of the fork that died
         const auto row = chain.getBlockData(id7);
         INFO("the row under the end of the fork that died is there: " << row.has_value());
         CHECK(!row.has_value());
      }
      CHECK(!chain.verifiedBlockData.contains(id7));
      // (the row of the end that lives stays)
      CHECK(chain.getBlockData(end.id()) == psio::to_pssz(of6));
      CHECK(chain.lightRecordErrors() == 0);
   }
   // A block that is erased: one the node held and then refused. A row
   // under its id, whether the node marked it verified or not, goes with
   // it. (Here the block is another block 5 beside the node's chain.)
   for (const bool marked : {false, true})
   {
      INFO("the row was marked verified in this run: " << marked);
      Block4AtTheHead f;
      auto&           node   = f.node;
      auto&           chain  = node.nodes[0].chain();
      auto            block5 = makeBlock(*f.block4, "b", 5);
      auto            block6 = makeBlock(block5, "b", 5);
      node.send(block5);
      node.send(block6);
      REQUIRE(chain.get_head_state()->blockId() == block6.id());
      auto five = makeOtherBlock(block5);
      node.send(five);
      REQUIRE(chain.get_head_state()->blockId() == block6.id());
      REQUIRE(chain.get_block_id(5) == block5.id());
      const auto* state = chain.get_state(five.id());
      REQUIRE(state != nullptr);
      const auto row = confirm(5, {"b", "c", "d"});
      if (marked)
         chain.setVerifiedBlockData(five.id(), std::vector<char>{row});
      else
         chain.setBlockData(five.id(), std::vector<char>{row});
      REQUIRE(chain.getBlockData(five.id()) == row);
      REQUIRE(chain.verifiedBlockData.contains(five.id()) == marked);
      chain.erase(state);
      CHECK(chain.get_state(five.id()) == nullptr);
      CHECK(!chain.getBlockData(five.id()).has_value());
      CHECK(!chain.verifiedBlockData.contains(five.id()));
      // (the rows of the node's chain are as they were)
      CHECK(chain.getBlockData(f.block3->id()) == confirm(3, {"b", "c", "d"}));
   }
}

// The same for a block of a fork that died which is BELOW the irreversible
// block when the node lets go of it: it is not the chain's block at its
// number, and the row under its id goes with it. Here the node's own
// block 6 has a row, and the other chain's block 7 becomes irreversible
// in one step from block 5. (No twin: the Rust test is of a fork at and
// above the irreversible block.)
TEST_CASE("the row of a block of a dead fork below the irreversible block goes with it",
          "[block-data]")
{
   TEST_START(logger);
   Block4AtTheHead f;
   auto&           node  = f.node;
   auto&           chain = node.nodes[0].chain();
   auto            block5 =
       makeBlock(*f.block4, "b", 5, BlockConfirm{4, by({"b", "c", "d"}), std::nullopt});
   node.send(block5);
   REQUIRE(chain.commit_index() == 4);
   auto block6 = makeBlock(block5, "b", 5);
   node.send(block6);
   REQUIRE(chain.get_head_state()->blockId() == block6.id());
   const auto id6 = block6.id();
   const auto row = confirm(6, {"b", "c", "d"});
   chain.setBlockData(id6, std::vector<char>{row});
   // The other chain: another block 6, block 7 on it, and block 8, which
   // comes with the confirm of that block 7. (Which of the two blocks 6
   // has the greater id does not matter here: the confirm decides.)
   auto six = makeOtherBlock(block6);
   REQUIRE(six.id() != id6);
   auto seven = makeBlock(six, "b", 5);
   auto eight =
       makeBlock(seven, "b", 5, BlockConfirm{7, by({"b", "c", "d"}), std::nullopt});
   node.send(six);
   node.send(seven);
   REQUIRE(chain.commit_index() == 4);
   REQUIRE(chain.getBlockData(id6) == row);
   node.send(eight);
   REQUIRE(chain.get_head_state()->blockId() == eight.id());
   REQUIRE(chain.commit_index() == 7);
   REQUIRE(chain.get_block_id(6) == six.id());
   REQUIRE(chain.get_state(id6) == nullptr);
   {
      const auto left = chain.getBlockData(id6);
      INFO("the row under the node's own block 6 is there: " << left.has_value());
      CHECK(!left.has_value());
   }
   // (the rows of the chain's own blocks stay)
   CHECK(chain.getBlockData(block5.id()).has_value() ==
         chain.lightRecord(DbId::blockConfirm, 5).has_value());
   CHECK(chain.getBlockData(f.block4->id()) == confirm(4, {"b", "c", "d"}));
   CHECK(chain.getBlockData(seven.id()) == confirm(7, {"b", "c", "d"}));
   CHECK(chain.lightRecordErrors() == 0);
}

// ---- the consensus data a block arrives with (gofractally/psibase#2504) ----

// A signed block without its data is the record of the block's and the
// signature's bytes as they lie in it (what a node holds, and sends on,
// of a block whose data did not hold).
TEST_CASE("a packed signed block without its data", "[block-data]")
{
   SignedBlock block;
   block.block.header.blockNum = 7;
   block.block.header.producer = scriptProducer("b");
   for (const auto& signature : {std::vector<char>{}, std::vector<char>{1, 2, 3}})
   {
      block.signature = signature;
      block.auxConsensusData.reset();
      const auto without = psio::to_pssz(block);
      CHECK(packedSignedBlockWithoutData(without) == without);
      for (const auto& aux : {std::vector<char>{}, confirm(6, {"b", "c", "d"})})
      {
         block.auxConsensusData = aux;
         const auto with        = psio::to_pssz(block);
         REQUIRE(with != without);
         CHECK(packedSignedBlockWithoutData(with) == without);
      }
   }
   for (std::size_t size : {0, 3, 4, 11})
   {
      const std::vector<char> few(size, 0);
      CHECK_THROWS_WITH(packedSignedBlockWithoutData(few),
                        Catch::Matchers::ContainsSubstring(
                            "the bytes are not those of a signed block"));
   }
}

// What a BlockConfirm names and how many signatures it lists is read from
// its bytes before anything is unpacked. The reader takes what the Rust
// node's takes (psio's checked accessors there) and no more: a list whose
// first offset is no table, a selector of an optional that is neither 0
// nor 1.
TEST_CASE("the counts of a block confirm are read from its bytes", "[block-data]")
{
   auto counts = [](const std::vector<char>& bytes) -> std::string
   {
      try
      {
         const auto c = confirmCounts(bytes);
         return std::to_string(c.blockNum) + " " + std::to_string(c.commits) + " " +
                (c.nextCommits ? std::to_string(*c.nextCommits) : std::string{"-"});
      }
      catch (std::exception& e)
      {
         return std::string{"refused: "} + e.what();
      }
   };
   auto refused = [&](const std::vector<char>& bytes)
   { return counts(bytes).starts_with("refused: BlockConfirm: "); };
   CHECK(counts(confirm(4, {"a", "b", "c"})) == "4 3 -");
   CHECK(counts(psio::to_pssz(BlockConfirm{9, by({"a"}), by({"a", "b", "c", "d", "e"})})) ==
         "9 1 5");
   CHECK(counts(psio::to_pssz(BlockConfirm{7, {}, std::vector<ProducerConfirm>{}})) == "7 0 0");
   CHECK(refused(std::vector<char>(3, 1)));
   // (bytes: the size of the fixed part; the block's number and an offset
   // for each member that is there, from the start of the fixed part; the
   // members)
   auto record = [](std::initializer_list<std::uint32_t> words, std::vector<char> rest)
   {
      std::vector<char> result;
      for (std::uint32_t word : words)
         for (int i = 0; i < 4; ++i)
            result.push_back(static_cast<char>(word >> (8 * i)));
      result.insert(result.end(), rest.begin(), rest.end());
      return result;
   };
   // no commits, and no place for nextCommits
   CHECK(counts(record({8, 5, 8}, {})) == "5 0 -");
   // nextCommits: absent by its selector, there and empty
   CHECK(counts(record({12, 5, 12, 12}, {0})) == "5 0 -");
   CHECK(counts(record({12, 5, 12, 12}, {1})) == "5 0 0");
   // a selector that is neither, an absent one with bytes after it, none
   CHECK(refused(record({12, 5, 12, 12}, {2})));
   CHECK(refused(record({12, 5, 12, 12}, {0, 0})));
   CHECK(refused(record({12, 5, 12, 12}, {})));
   // a list whose first offset is 0, is not of whole offsets, is past its end
   CHECK(refused(record({8, 5, 8}, {0, 0, 0, 0})));
   CHECK(refused(record({8, 5, 8}, {6, 0, 0, 0, 0, 0, 0, 0})));
   CHECK(refused(record({8, 5, 8}, {8, 0, 0, 0})));
   CHECK(refused(record({12, 5, 12, 12}, {1, 0, 0, 0, 0})));
   // a fixed part without the block's number, without commits, with half
   // an offset, longer than the bytes
   CHECK(refused(record({0}, {})));
   CHECK(refused(record({4, 5}, {})));
   CHECK(refused(record({10, 5, 10}, {0, 0})));
   CHECK(refused(record({16, 5, 12, 12}, {})));
   // an offset into the fixed part, past the end, after the next member's
   CHECK(refused(record({8, 5, 4}, {})));
   CHECK(refused(record({8, 5, 9}, {})));
   CHECK(refused(record({12, 5, 13, 12}, {0})));
   // What the reader says of bytes a node makes is what unpacking them says
   for (const auto& made :
        {BlockConfirm{3, by({"b", "c", "d"}), std::nullopt},
         BlockConfirm{4, by({"b", "c", "d"}), by({"b", "c", "e"})},
         BlockConfirm{0xfffffffe, {}, std::nullopt},
         BlockConfirm{6, {ProducerConfirm{scriptProducer("b"), std::vector<char>(70, 9)}},
                      std::vector<ProducerConfirm>{}}})
   {
      const auto bytes = psio::to_pssz(made);
      const auto c     = confirmCounts(bytes);
      CHECK(c.blockNum == made.blockNum);
      CHECK(c.commits == made.commits.size());
      CHECK(c.nextCommits.has_value() == made.nextCommits.has_value());
      if (made.nextCommits && c.nextCommits)
         CHECK(*c.nextCommits == made.nextCommits->size());
   }
}

// The id of block `num` on the chain of a block is taken from that
// block's own ancestry: for a block on a fork that is not the best chain
// it is the fork's block, where the node's chain has another block at
// that number.
TEST_CASE("the id of an ancestor is taken from the block's own chain", "[block-data]")
{
   TEST_START(logger);
   Block4AtTheHead f;
   auto&           node  = f.node;
   auto&           chain = node.nodes[0].chain();
   const auto      id2   = chain.get_block_id(2);
   auto            block5 = makeBlock(*f.block4, "b", 5);
   auto            block6 = makeBlock(block5, "b", 5);
   auto            block7 = makeBlock(block6, "b", 5);
   node.send(block5);
   node.send(block6);
   node.send(block7);
   REQUIRE(chain.get_head_state()->blockId() == block7.id());
   // The fork, one block shorter: another block 5, and a block 6 on it
   auto five = makeOtherBlock(block5);
   auto six  = makeBlock(five, "b", 5);
   node.send(five);
   node.send(six);
   REQUIRE(chain.get_head_state()->blockId() == block7.id());
   REQUIRE(chain.get_block_id(5) == block5.id());
   REQUIRE(chain.get_block_id(6) == block6.id());
   const auto* state = chain.get_state(six.id());
   REQUIRE(state != nullptr);
   CHECK(ancestorId(chain, state, 6) == six.id());
   CHECK(ancestorId(chain, state, 5) == five.id());
   CHECK(ancestorId(chain, state, 4) == f.block4->id());
   CHECK(ancestorId(chain, state, 3) == f.block3->id());
   // (below the irreversible block the chain is one)
   CHECK(ancestorId(chain, state, 2) == id2);
   CHECK_THROWS_WITH(ancestorId(chain, state, 7), "blockNum out of range");
   // and of a block of the best chain
   const auto* best = chain.get_state(block7.id());
   REQUIRE(best != nullptr);
   CHECK(ancestorId(chain, best, 6) == block6.id());
   CHECK(ancestorId(chain, best, 5) == block5.id());
}

// O2, O4, H2, the size refusals and the count (the list of cases in
// SNAPSHOT-AND-BLOCKLOG.md): a block that does not end a change is taken
// whatever its data is. Data that does not hold is dropped: the copy the
// node holds and sends on has none, and the block's and the signature's
// bytes are as they came. The peer is not dropped, until it has sent such
// data more than 16 times.
TEST_CASE("an ordinary block is taken without data that does not hold", "[block-data]")
{
   TEST_START(logger);
   Logged          log;
   Block4AtTheHead f;
   auto&           node  = f.node;
   auto&           chain = node.nodes[0].chain();
   const auto      id4   = f.block4->id();
   REQUIRE(failures(node.nodes[0]) == 0);
   const std::vector<std::pair<std::string, std::vector<char>>> cases = {
       {"O2: a confirm of block 4 by one producer", confirm(4, {"b"})},
       {"O4: bytes that are no BlockConfirm", std::vector<char>(64, 1)},
       {"O4: a confirm of a block before the block's commitNum", confirm(2, {"b", "c", "d"})},
       {"more signatures than the set has producers", confirm(4, {"a", "b", "c", "d", "e"})},
       {"data larger than a node sends on", std::vector<char>((1 << 20) + 1, 0)},
   };
   std::vector<TestBlock> sent;
   TestBlock              prev  = *f.block4;
   std::uint32_t          count = 0;
   for (const auto& [what, aux] : cases)
   {
      INFO(what);
      // (blocks 5 to 9: each says that block 3 is irreversible)
      auto block = withData(makeBlock(prev, "b", 5), aux);
      REQUIRE(block.info().header.commitNum == 3);
      const auto said = refusal([&] { node.send(block); });
      CHECK(said == "taken");
      REQUIRE(chain.get_head_state()->blockId() == block.id());
      heldWithoutData(chain, block, what);
      CHECK(!chain.getBlockData(id4).has_value());
      CHECK(!chain.getBlockData(block.id()).has_value());
      CHECK(chain.commit_index() == 3);
      CHECK(failures(node.nodes[0]) == ++count);
      sent.push_back(block);
      prev = block;
   }
   CHECK(log.count(dataOf(5) + notUsedLine + "Not enough confirmations") == 1);
   CHECK(log.count(dataOf(6) + notUsedLine + "BlockConfirm: ") == 1);
   CHECK(log.count(dataOf(7) + notUsedLine + "blockNum out of range") == 1);
   CHECK(log.count(dataOf(8) + notUsedLine + dataOf(8) +
                   " has more signatures than the producers it is checked against") == 1);
   CHECK(log.count(dataOf(9) + notUsedLine + dataOf(9) + " is larger than a node sends on") ==
         1);
   CHECK(log.count(notUsedLine) == 5);
   // H2: a block the node holds without data comes again with data that
   // does not hold: the held copy stays, and the peer.
   for (std::uint32_t again = 6; again <= 16; ++again)
   {
      INFO("time " << again);
      const auto said = refusal([&] { node.send(sent[0]); });
      CHECK(said == "taken");
      CHECK(failures(node.nodes[0]) == again);
      heldWithoutData(chain, sent[0], "H2");
   }
   // the seventeenth time
   {
      const auto said = refusal([&] { node.send(sent[0]); });
      CHECK(said == "this peer sent consensus data that does not verify too many times");
   }
   CHECK(chain.get_head_state()->blockNum() == 9);
   CHECK(chain.commit_index() == 3);
   CHECK(chain.lightRecordErrors() == 0);
}

// S2: on a chain of one BFT producer a block with made-up data is taken
// without it, and what is irreversible still moves by the header.
//
// (Here a one-producer block says of ITSELF that it is irreversible: the
// node's execution sets commitNum to the block's own number, so the data
// that can be made up for block 5 is a confirm of block 5. A node that
// follows commits no further than its head as it accepts a block, so it
// has block N irreversible when block N + 1 is accepted.)
TEST_CASE("a one-producer block is taken without data that does not hold", "[block-data]")
{
   TEST_START(logger);
   // (the node `a` is not the producer: the peer plays `b`)
   SingleNode<node_type> node(std::vector<std::string_view>{"b"});
   auto&                 chain = node.nodes[0].chain();
   REQUIRE(chain.get_head_state()->blockNum() == 2);
   node.send(makeViewChange("b", 5));
   auto next = [&](const BlockArg& prev, const std::optional<BlockConfirm>& aux = {})
   { return makeBlock(prev.info, prev.state, "b", 5, {}, prev.info.header.blockNum + 1, aux); };
   // block 2 (the boot) announced {b}; block 3 is the first under it
   auto block3 = next(node.headState());
   node.send(block3);
   REQUIRE(chain.get_head_state()->blockId() == block3.id());
   REQUIRE(chain.get_head_state()->producers->algorithm == ConsensusAlgorithm::bft);
   REQUIRE(chain.get_head_state()->singleProducer());
   auto block4 = next(block3);
   node.send(block4);
   REQUIRE(chain.get_head_state()->blockId() == block4.id());
   REQUIRE(chain.commit_index() == 3);
   // (`c` is no producer)
   auto block5 = next(block4, BlockConfirm{5, by({"c"}), std::nullopt});
   REQUIRE(block5.info().header.commitNum == 5);
   const auto said = refusal([&] { node.send(block5); });
   CHECK(said == "taken");
   REQUIRE(chain.get_head_state()->blockId() == block5.id());
   heldWithoutData(chain, block5, "S2");
   CHECK(chain.commit_index() == 4);
   CHECK(!chain.getBlockData(block4.id()).has_value());
   CHECK(!chain.getBlockData(block5.id()).has_value());
   CHECK(failures(node.nodes[0]) == 1);
}

// E3, E4 (and E5, E6): the block that ends a change, when the node no
// longer holds the state of the block its data names. The data is checked all the same,
// against the end block's own two sets. Made up: the block is not taken
// from that peer (not kept, not marked invalid). True: taken, and the data
// kept under the end block.
//
// Block 3 announces {a, b, c, e} for {a, b, c, d}; blocks 3 and 4 are made
// irreversible by commits of both sets; block 5 is the head, so the node
// has let go of the state of block 3. Block 6 says that block 3 is
// irreversible, which ends the change, and comes with a BlockConfirm of
// block 3.
TEST_CASE("the data of an end block is checked when the block it names is let go",
          "[block-data]")
{
   TEST_START(logger);
   SingleNode<node_type> node(std::vector<std::string_view>{"a", "b", "c", "d"});
   auto&                 chain = node.nodes[0].chain();
   auto block3 = makeBlock(node.headState(), "b", 5, setProducers(bft("a", "b", "c", "e")));
   node.send(makeViewChange("b", 5));
   node.send(makeViewChange("c", 5));
   node.send(block3);
   REQUIRE(chain.get_head_state()->blockId() == block3.id());
   REQUIRE(chain.get_head_state()->nextProducers != nullptr);
   for (auto p : {"b", "c", "d", "e"})
      node.send(makeCommit(block3, p));
   REQUIRE(chain.commit_index() == 3);
   auto block4 = makeBlock(block3, "b", 5);
   auto block5 = makeBlock(block4, "b", 5);
   node.send(block4);
   for (auto p : {"b", "c", "d", "e"})
      node.send(makeCommit(block4, p));
   REQUIRE(chain.commit_index() == 4);
   node.send(block5);
   REQUIRE(chain.get_head_state()->blockId() == block5.id());
   REQUIRE(chain.get_head_state()->nextProducers != nullptr);
   REQUIRE(!chain.get_head_state()->needsIrreversibleSignature());
   // the test's premise: the state of block 3 is no longer held
   REQUIRE(chain.get_state(block3.id()) == nullptr);

   const BlockConfirm of3{3, by({"b", "c", "d"}), by({"b", "c", "e"})};
   const auto         data = psio::to_pssz(of3);
   auto       end  = makeBlock(block5, "b", 5, of3);
   const auto id6  = end.id();
   REQUIRE(end.info().header.commitNum == 3);
   // one producer of the set before, the set after
   auto madeUp = withData(end, psio::to_pssz(BlockConfirm{3, by({"b"}), by({"b", "c", "e"})}));
   {
      const auto refused = refusal([&] { node.send(madeUp); });
      INFO(refused);
      CHECK(refused.find("Not enough confirmations") != std::string::npos);
   }
   CHECK(chain.get_state(id6) == nullptr);
   CHECK(!chain.get(id6).has_value());
   CHECK(!chain.getBlockData(id6).has_value());
   CHECK(chain.get_head_state()->blockId() == block5.id());
   // one producer of the set after
   {
      auto other = withData(end, psio::to_pssz(BlockConfirm{3, by({"b", "c", "d"}), by({"e"})}));
      const auto refused = refusal([&] { node.send(other); });
      INFO(refused);
      CHECK(refused.find("Not enough confirmations") != std::string::npos);
      CHECK(chain.get_state(id6) == nullptr);
   }
   // more signatures than the set before has producers: nothing of it is
   // unpacked
   {
      auto other = withData(
          end,
          psio::to_pssz(BlockConfirm{3, by({"a", "b", "c", "d", "e"}), by({"b", "c", "e"})}));
      const auto refused = refusal([&] { node.send(other); });
      INFO(refused);
      CHECK(refused == dataOf(6) + " has more signatures than the producers it is checked against");
      CHECK(chain.get_state(id6) == nullptr);
   }
   // E5: a confirm by both sets of a block before the one the end commits
   {
      auto other =
          withData(end, psio::to_pssz(BlockConfirm{2, by({"b", "c", "d"}), by({"b", "c", "e"})}));
      const auto refused = refusal([&] { node.send(other); });
      INFO(refused);
      CHECK(refused.find("blockNum out of range") != std::string::npos);
      CHECK(chain.get_state(id6) == nullptr);
   }
   // E6: without data
   {
      SignedBlock copy = end.block.block->unpack();
      copy.auxConsensusData.reset();
      TestBlock  bare{BlockMessage{copy}, end.state};
      const auto refused = refusal([&] { node.send(bare); });
      CHECK(refused == "Missing irreversibility proof");
      CHECK(chain.get_state(id6) == nullptr);
   }
   // (nothing of this is counted: the count is of blocks that were taken)
   CHECK(failures(node.nodes[0]) == 0);

   {
      const auto said = refusal([&] { node.send(end); });
      CHECK(said == "taken");
   }
   {
      const auto held = chain.get(id6);
      REQUIRE(held.has_value());
      // held as it came
      CHECK(bytesOf(*held) == bytesOf(end));
   }
   CHECK(chain.get_head_state()->blockId() == id6);
   CHECK(chain.get_head_state()->needsIrreversibleSignature());
   CHECK(chain.getBlockData(id6) == data);
   CHECK(failures(node.nodes[0]) == 0);
   CHECK(chain.lightRecordErrors() == 0);
}

// An end block on a fork that is not the best chain, whose data is a true
// confirm of its own ancestor at a number where the best chain has another
// block: the id the confirm is checked over is taken from the end block's
// own ancestry, and the block is taken. (The producers of this chain have
// no key, so a confirm holds by the producers it names whatever id it is
// checked over: the id is looked at directly here.)
TEST_CASE("the data of an end block on a fork names a block of its fork", "[block-data]")
{
   TEST_START(logger);
   SingleNode<node_type> node(std::vector<std::string_view>{"a", "b", "c", "d"});
   auto&                 chain = node.nodes[0].chain();
   const auto            id2   = chain.get_head_state()->blockId();
   auto                  block3 = makeBlock(node.headState(), "b", 5);
   node.send(makeViewChange("b", 5));
   node.send(makeViewChange("c", 5));
   node.send(block3);
   auto block4 = makeBlock(block3, "b", 5, BlockConfirm{3, by({"b", "c", "d"}), std::nullopt});
   node.send(block4);
   REQUIRE(chain.commit_index() == 3);
   // Block 5 announces {a, b, c, e}
   auto block5 = makeBlock(block4, "b", 5, setProducers(bft("a", "b", "c", "e")));
   node.send(block5);
   REQUIRE(chain.get_head_state()->blockId() == block5.id());
   REQUIRE(chain.get_head_state()->nextProducers != nullptr);
   // The node's chain is one block longer than the fork when the fork comes
   auto block6 = makeBlock(block5, "b", 5);
   auto block7 = makeBlock(block6, "b", 5);
   node.send(block6);
   node.send(block7);
   REQUIRE(chain.get_head_state()->blockId() == block7.id());
   // The fork: another block 6, and block 7 on it, which says that its
   // block 6 is irreversible and comes with the confirm of it
   auto six = makeOtherBlock(block6);
   REQUIRE(six.id() != block6.id());
   const BlockConfirm of6{6, by({"b", "c", "d"}), by({"b", "c", "e"})};
   const auto         data = psio::to_pssz(of6);
   auto               end  = makeBlock(six, "b", 5, of6);
   node.send(six);
   // (the fork did not become the best chain before its end came)
   REQUIRE(chain.get_head_state()->blockId() == block7.id());
   REQUIRE(chain.get_block_id(6) == block6.id());
   REQUIRE(chain.get_state(six.id()) != nullptr);
   {
      const auto said = refusal([&] { node.send(end); });
      CHECK(said == "taken");
   }
   {
      const auto held = chain.get(end.id());
      REQUIRE(held.has_value());
      CHECK(bytesOf(*held) == bytesOf(end));
   }
   CHECK(chain.getBlockData(end.id()) == data);
   const auto* state = chain.get_state(end.id());
   REQUIRE(state != nullptr);
   CHECK(ancestorId(chain, state, 7) == end.id());
   CHECK(ancestorId(chain, state, 6) == six.id());
   CHECK(ancestorId(chain, state, 5) == block5.id());
   CHECK(ancestorId(chain, state, 2) == id2);
   CHECK_THROWS_WITH(ancestorId(chain, state, 8), "blockNum out of range");
}

// F1, F2: a block passes through a node that has let go of the block its
// data names (it cannot check the data: it uses none of it, keeps none,
// and sends the block on as it came) to a node that holds that block. True
// data moves that node's irreversible block; made-up data is dropped
// there, and the node that passed it on is not.
//
// The second node connects when block 3 is irreversible and follows the
// first: it is no producer, and the commits the first counts later are not
// sent to it. So it stays at block 3 irreversible and keeps the state of
// block 4, which the first lets go of.
TEST_CASE("data a relay cannot check is checked by the node that can", "[block-data]")
{
   TEST_START(logger);
   const bool trueData = GENERATE(true, false);
   INFO((trueData ? "F1: a true confirm of block 4" : "F2: a confirm of block 4 by one producer"));
   SingleNode<node_type> node(std::vector<std::string_view>{"a", "b", "c", "d"});
   auto&                 relay = node.nodes[0];
   auto&                 chain = relay.chain();
   auto                  block3 = makeBlock(node.headState(), "b", 5);
   node.send(makeViewChange("b", 5));
   node.send(makeViewChange("c", 5));
   node.send(block3);
   for (auto p : {"b", "c", "d"})
      node.send(makeCommit(block3, p));
   REQUIRE(chain.commit_index() == 3);
   node.addClient();
   node.poll();
   auto& follower = node.nodes[2];
   auto& other    = follower.chain();
   REQUIRE(other.get_head_state()->blockId() == block3.id());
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
   // the test's premise: the relay does not hold the state of block 4,
   // and the follower does
   REQUIRE(chain.get_state(block4.id()) == nullptr);
   REQUIRE(other.get_head_state()->blockId() == block6.id());
   REQUIRE(other.commit_index() == 3);
   REQUIRE(other.get_state(block4.id()) != nullptr);
   const auto before = chain.getBlockData(block4.id());
   REQUIRE(!other.getBlockData(block4.id()).has_value());

   const BlockConfirm of4{4, trueData ? by({"b", "c", "d"}) : by({"b"}), std::nullopt};
   const auto         aux = psio::to_pssz(of4);
   auto block7 = makeBlock(block6, "b", 5, of4);
   REQUIRE(block7.info().header.commitNum == 4);
   const auto came = bytesOf(block7);
   {
      // (what the follower throws is thrown here too: one context)
      const auto said = refusal([&] { node.send(block7); });
      CHECK(said == "taken");
   }
   // The relay: its copy is as the block came, it stored nothing and
   // counted nothing
   {
      const auto held = chain.get(block7.id());
      REQUIRE(held.has_value());
      CHECK(bytesOf(*held) == came);
   }
   CHECK(chain.get_head_state()->blockId() == block7.id());
   CHECK(chain.getBlockData(block4.id()) == before);
   CHECK(!chain.getBlockData(block7.id()).has_value());
   CHECK(chain.commit_index() == 5);
   CHECK(failures(relay) == 0);
   // The follower
   CHECK(other.get_head_state()->blockId() == block7.id());
   if (trueData)
   {
      CHECK(other.commit_index() == 4);
      CHECK(other.getBlockData(block4.id()) == aux);
      const auto held = other.get(block7.id());
      REQUIRE(held.has_value());
      CHECK(bytesOf(*held) == came);
      CHECK(failures(follower) == 0);
   }
   else
   {
      CHECK(other.commit_index() == 3);
      CHECK(!other.getBlockData(block4.id()).has_value());
      heldWithoutData(other, block7, "F2");
      CHECK(failures(follower) == 1);
   }
   CHECK(!other.getBlockData(block7.id()).has_value());
}

// The same with producers that have keys: what a confirm is held to is its
// signatures, and the id they are checked over. The node `a` follows a
// chain of the four producers b, c, d and e; the test holds their keys.
//
// An ordinary block: with a confirm in which one signature is not the
// producer's, and with one signed over another block's id, it is taken
// without the data; the same block with the true confirm then gives the
// node the data, and what it proves.
//
// The end of a change on a fork that is not the best chain: its data is a
// confirm of the fork's own block 6, signed over that block's id. It is
// taken. The same confirm signed over the id the BEST chain has at number
// 6, or with a signature of either set that is not the producer's, is
// refused.
TEST_CASE("the consensus data a block arrives with is held to its signatures",
          "[block-data][keys]")
{
   TEST_START(logger);
   Logged                  log;
   const Keyed             keyed{"b", "c", "d", "e", "g"};
   boost::asio::io_context ctx;
   NodeSet<node_type>      nodes{ctx};
   nodes.add(makeAccounts({"a", "main"}));
   nodes.partition(NetworkPartition::all());
   boot(nodes[0], keyed.set({"b", "c", "d", "e"}), true);
   runFor(ctx, 1s);
   auto& node  = nodes[0];
   auto& chain = node.chain();
   REQUIRE(chain.get_head_state()->blockNum() == 2);
   // (the boot's block announces the set: block 3 is the first under it)
   REQUIRE(chain.get_head_state()->nextProducers != nullptr);
   REQUIRE(chain.get_head_state()->nextProducers->size() == 4);
   const TermNum view = chain.get_head_state()->info.header.term;
   // (the leader of the view, by the order of the set)
   // (by account number, which is not the order of the letters: e < d < c < b)
   const char* const order[] = {"e", "d", "c", "b"};
   const std::string leader  = order[view % 4];
   auto              send    = [&](const TestBlock& block)
   {
      return refusal(
          [&]
          {
             nodes[1].sendto(node.producer_name(), block.block);
             ctx.restart();
             ctx.poll();
          });
   };
   auto flipped = [](std::vector<ProducerConfirm> commits)
   {
      REQUIRE(!commits.empty());
      REQUIRE(!commits.back().signature.empty());
      commits.back().signature.back() ^= 1;
      return commits;
   };

   auto block3 = keyed.sign(makeBlock(nodes.nodes[0]->head(), leader, view));
   REQUIRE(send(block3) == "taken");
   REQUIRE(chain.get_head_state()->blockId() == block3.id());
   const auto before = chain.commit_index();
   REQUIRE(before < 3);

   // ---- an ordinary block ----
   const BlockConfirm of3{3, keyed.commits(block3.id(), {"b", "c", "d"}), std::nullopt};
   const auto         data3  = psio::to_pssz(of3);
   const auto         block4 = keyed.sign(makeBlock(block3, leader, view, of3));
   REQUIRE(block4.info().header.commitNum == 3);
   REQUIRE(bytesOf(block4) == bytesOf(withData(block4, data3)));
   {
      // one signature is not the producer's
      const auto aux  = psio::to_pssz(BlockConfirm{3, flipped(of3.commits), std::nullopt});
      const auto sent = withData(block4, aux);
      const auto said = send(sent);
      CHECK(said == "taken");
      REQUIRE(chain.get_head_state()->blockId() == block4.id());
      heldWithoutData(chain, sent, "a signature that is not the producer's");
      CHECK(chain.commit_index() == before);
      CHECK(!chain.getBlockData(block3.id()).has_value());
      CHECK(failures(node) == 1);
      CHECK(log.count(dataOf(4) + notUsedLine) == 1);
      CHECK(log.count(dataOf(4) + notUsedLine + "Not enough confirmations") == 0);
   }
   {
      // the three sign, but another block's id
      const auto aux = psio::to_pssz(BlockConfirm{
          3, keyed.commits(chain.get_block_id(2), {"b", "c", "d"}), std::nullopt});
      const auto sent = withData(block4, aux);
      const auto said = send(sent);
      CHECK(said == "taken");
      heldWithoutData(chain, sent, "signatures over another block's id");
      CHECK(chain.commit_index() == before);
      CHECK(!chain.getBlockData(block3.id()).has_value());
      CHECK(failures(node) == 2);
      CHECK(log.count(dataOf(4) + notUsedLine) == 2);
   }
   {
      // the true confirm
      const auto said = send(block4);
      CHECK(said == "taken");
      const auto held = chain.get(block4.id());
      REQUIRE(held.has_value());
      CHECK(bytesOf(*held) == bytesOf(block4));
      CHECK(chain.commit_index() == 3);
      CHECK(chain.getBlockData(block3.id()) == data3);
      CHECK(failures(node) == 2);
      CHECK(log.count(dataOf(4) + notUsedLine) == 2);
   }

   // ---- the end of a change, on a fork ----
   // Block 5 announces {b, c, d, g}
   auto block5 =
       keyed.sign(makeBlock(block4, leader, view, setProducers(keyed.set({"b", "c", "d", "g"}))));
   REQUIRE(send(block5) == "taken");
   REQUIRE(chain.get_head_state()->blockId() == block5.id());
   REQUIRE(chain.get_head_state()->nextProducers != nullptr);
   // The node's chain is one block longer than the fork when the fork comes
   auto block6 = keyed.sign(makeBlock(block5, leader, view));
   auto block7 = keyed.sign(makeBlock(block6, leader, view));
   REQUIRE(send(block6) == "taken");
   REQUIRE(send(block7) == "taken");
   REQUIRE(chain.get_head_state()->blockId() == block7.id());
   // The fork: another block 6, and block 7 on it, which says that its
   // block 6 is irreversible
   auto six = keyed.sign(makeOtherBlock(block6));
   REQUIRE(six.id() != block6.id());
   REQUIRE(send(six) == "taken");
   REQUIRE(chain.get_head_state()->blockId() == block7.id());
   REQUIRE(chain.get_block_id(6) == block6.id());
   REQUIRE(chain.get_state(six.id()) != nullptr);
   const BlockConfirm of6{6, keyed.commits(six.id(), {"b", "c", "d"}),
                          keyed.commits(six.id(), {"b", "c", "g"})};
   const auto         data6 = psio::to_pssz(of6);
   const auto         end   = keyed.sign(makeBlock(six, leader, view, of6));
   REQUIRE(end.info().header.commitNum == 6);
   auto refusedWith = [&](const std::string& what, const BlockConfirm& confirm)
   {
      INFO(what);
      const auto said = send(withData(end, psio::to_pssz(confirm)));
      INFO(said);
      CHECK(said != "taken");
      CHECK(said.find("Not enough confirmations") == std::string::npos);
      CHECK(chain.get_state(end.id()) == nullptr);
      CHECK(!chain.getBlockData(end.id()).has_value());
      CHECK(chain.get_head_state()->blockId() == block7.id());
   };
   refusedWith("signed over the id the best chain has at number 6",
               BlockConfirm{6, keyed.commits(block6.id(), {"b", "c", "d"}),
                            keyed.commits(block6.id(), {"b", "c", "g"})});
   refusedWith("a signature of the set before that is not the producer's",
               BlockConfirm{6, flipped(of6.commits), of6.nextCommits});
   refusedWith("a signature of the set after that is not the producer's",
               BlockConfirm{6, of6.commits, flipped(*of6.nextCommits)});
   CHECK(failures(node) == 2);
   {
      const auto said = send(end);
      CHECK(said == "taken");
   }
   {
      const auto held = chain.get(end.id());
      REQUIRE(held.has_value());
      CHECK(bytesOf(*held) == bytesOf(end));
   }
   CHECK(chain.getBlockData(end.id()) == data6);
   CHECK(chain.get_head_state()->blockId() == end.id());
   CHECK(chain.commit_index() == 6);
   CHECK(chain.get_block_id(6) == six.id());
   CHECK(failures(node) == 2);
   CHECK(chain.lightRecordErrors() == 0);
}

// The failure where it happens on a node: under the verify service that a
// signature of the confirm is given to. The engine fails under the call,
// or the store fails under a row the call reads. ForkDb::verify hands
// either on as what it is, a failure of the node's own, and the data is
// not bad data: the block is taken as it came, nothing is stored or used
// from its data, and nothing is counted against the peer. (No twin: the
// Rust node's calls of a verify service return the kind of a failure.)
TEST_CASE("a verify service the node could not run says nothing of the data",
          "[block-data][keys]")
{
   TEST_START(logger);
   const auto fault = GENERATE(ForkDb::VerifyFault::engine, ForkDb::VerifyFault::store);
   const std::string reason = fault == ForkDb::VerifyFault::engine
                                  ? "the engine failed (as a test asked)"
                                  : "the store failed (as a test asked)";
   INFO(reason);
   Logged                  log;
   const Keyed             keyed{"b", "c", "d", "e"};
   boost::asio::io_context ctx;
   NodeSet<node_type>      nodes{ctx};
   nodes.add(makeAccounts({"a", "main"}));
   nodes.partition(NetworkPartition::all());
   boot(nodes[0], keyed.set({"b", "c", "d", "e"}), true);
   runFor(ctx, 1s);
   auto& node  = nodes[0];
   auto& chain = node.chain();
   REQUIRE(chain.get_head_state()->blockNum() == 2);
   const TermNum     view    = chain.get_head_state()->info.header.term;
   // (by account number, which is not the order of the letters: e < d < c < b)
   const char* const order[] = {"e", "d", "c", "b"};
   const std::string leader  = order[view % 4];
   auto              send    = [&](const TestBlock& block)
   {
      return refusal(
          [&]
          {
             nodes[1].sendto(node.producer_name(), block.block);
             ctx.restart();
             ctx.poll();
          });
   };
   auto block3 = keyed.sign(makeBlock(nodes.nodes[0]->head(), leader, view));
   REQUIRE(send(block3) == "taken");
   REQUIRE(chain.get_head_state()->blockId() == block3.id());
   const auto before = chain.commit_index();
   REQUIRE(before < 3);

   const BlockConfirm of3{3, keyed.commits(block3.id(), {"b", "c", "d"}), std::nullopt};
   const auto         block4 = keyed.sign(makeBlock(block3, leader, view, of3));
   chain.verifyFault         = fault;
   {
      const auto said = send(block4);
      CHECK(said == "taken");
   }
   // (the fault was under a signature of the confirm)
   CHECK(chain.verifyFault == ForkDb::VerifyFault::none);
   REQUIRE(chain.get_head_state()->blockId() == block4.id());
   {
      const auto held = chain.get(block4.id());
      REQUIRE(held.has_value());
      CHECK(bytesOf(*held) == bytesOf(block4));
   }
   CHECK(chain.commit_index() == before);
   CHECK(!chain.getBlockData(block3.id()).has_value());
   CHECK(failures(node) == 0);
   CHECK(chain.blockDataChecksPutOff() == 1);
   CHECK(log.count(blockText(4, block4.id()) + dataNotChecked) == 1);
   CHECK(log.count(blockText(4, block4.id()) + dataNotChecked + reason) == 1);
   CHECK(log.count(notUsedLine) == 0);

   // The node goes on: the next block's confirm is checked and used.
   const BlockConfirm of4{4, keyed.commits(block4.id(), {"b", "c", "d"}), std::nullopt};
   const auto         block5 = keyed.sign(makeBlock(block4, leader, view, of4));
   {
      const auto said = send(block5);
      CHECK(said == "taken");
   }
   CHECK(chain.get_head_state()->blockId() == block5.id());
   CHECK(chain.commit_index() == 4);
   CHECK(chain.getBlockData(block4.id()) == psio::to_pssz(of4));
   CHECK(failures(node) == 0);
   CHECK(chain.blockDataChecksPutOff() == 1);
   CHECK(chain.lightRecordErrors() == 0);
}
