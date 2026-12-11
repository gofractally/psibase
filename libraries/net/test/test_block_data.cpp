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
// and the check at start, which has no test there; and the node's own
// count of a block's commits, which goes the way verified data goes.

#include <psibase/bft.hpp>

#include <psibase/log.hpp>
#include <psibase/mock_routing.hpp>
#include <psibase/mock_timer.hpp>
#include <psibase/node.hpp>

#include <boost/asio/io_context.hpp>

#include <algorithm>
#include <chrono>
#include <initializer_list>
#include <memory>
#include <optional>
#include <string>
#include <string_view>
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
         result.push_back(ProducerConfirm{AccountNumber{p}, {}});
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
          ctx, AccountNumber{"a"}, std::make_shared<CompoundProver>(), std::move(db));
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

// What the row above would have been to a node that was sent it: block 4
// with a BlockConfirm of block 4 by one producer of four as its data.
TEST_CASE("a block with consensus data that does not verify is refused", "[block-data]")
{
   TEST_START(logger);
   Block4AtTheHead f;
   auto&           node  = f.node;
   auto&           chain = node.nodes[0].chain();
   auto            good  = makeBlock(*f.block4, "b", 5);
   SignedBlock     copy  = good.block.block->unpack();
   copy.auxConsensusData = confirm(5, {"b"});
   TestBlock withTheRow{BlockMessage{copy}, good.state};
   REQUIRE(withTheRow.id() == good.id());
   const auto refused = refusal([&] { node.send(withTheRow); });
   INFO(refused);
   CHECK(refused.find("Not enough confirmations") != std::string::npos);
   CHECK(chain.get_state(good.id()) == nullptr);
   CHECK(chain.get_head_state()->blockId() == f.block4->id());
   CHECK(chain.commit_index() == 3);
   CHECK(chain.blockDataRemoved() == 0);
   CHECK(chain.blockDataReplaced() == 0);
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
         CHECK(std::ranges::find(producers, AccountNumber{p}) != producers.end());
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

// ---- the consensus data a block arrives with (gofractally/psibase#2504) ----

// A signed block without its data is the record of the block's and the
// signature's bytes as they lie in it (what a node holds, and sends on,
// of a block whose data did not hold).
TEST_CASE("a packed signed block without its data", "[block-data]")
{
   SignedBlock block;
   block.block.header.blockNum = 7;
   block.block.header.producer = AccountNumber{"b"};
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
         BlockConfirm{6, {ProducerConfirm{AccountNumber{"b"}, std::vector<char>(70, 9)}},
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
   auto five = makeSibling(block5);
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
