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

#include <map>
#include <optional>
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
      INFO("the row under the key of the header's id: "
           << (chain.getBlockData(id) ? std::string{chain.getBlockData(id)->begin(),
                                                    chain.getBlockData(id)->end()}
                                      : std::string{"(none)"}));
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

// The TRUE header of a block the node holds and has not made irreversible,
// sent as a header nobody asked for, with other bytes as its consensus
// data: the node must not take those bytes as the data of that block.
TEST_CASE("an unasked header of a block the node holds does not become that block's data",
          "[unasked-headers]")
{
   TEST_START(logger);
   // Four producers, of which the node is one: nothing becomes
   // irreversible by the node alone.
   SingleNode<node_type> node({"a", "b", "c", "d"});
   auto&                 a       = node.nodes[0];
   auto&                 chain   = a.chain();
   auto*                 context = node.nodes.nodes[0]->system.get();
   REQUIRE(chain.get_head_state()->blockNum() == 2);
   // A block by b, which the node takes as its head
   auto block1 = makeBlock(node.headState(), "b", 5);
   node.send(makeViewChange("b", 5));
   node.send(makeViewChange("c", 5));
   node.send(block1);
   REQUIRE(chain.get_head_state()->blockId() == block1.id());
   REQUIRE(chain.commit_index() < block1.info().header.blockNum);
   REQUIRE(!chain.getBlockData(block1.id()).has_value());
   const auto dataBefore = blockDataRows(context);
   INFO("the connection is in step before: " << peerIs<ConnectionStateReady>(a));

   // (what the node's check of a header's consensus state will see)
   {
      const auto  light  = chain.light_validate();
      const auto* commit = chain.get_state(chain.get_block_id(chain.commit_index()));
      INFO("commit index " << chain.commit_index() << ", its header's commitNum "
                           << commit->info.header.commitNum << ", a change is pending there: "
                           << commit->readState(context).next.has_value()
                           << ", and for the validator: " << light.state.next.has_value());
      INFO("the validator's hash is the commit block's consensusState: "
           << (light.stateHash == commit->info.header.consensusState)
           << ", is the block's: " << (light.stateHash == block1.info().header.consensusState)
           << "; the two headers' are equal: "
           << (commit->info.header.consensusState == block1.info().header.consensusState));
      CHECK(light.stateHash == block1.info().header.consensusState);
   }

   const auto  data = chars("not what was committed");
   std::string threw;
   try
   {
      node.send(headerMessage(block1.info().header, data));
   }
   catch (std::exception& e)
   {
      threw = e.what();
   }
   INFO("the receive handler threw: " << (threw.empty() ? "(nothing)" : threw));
   INFO("the node is receiving a snapshot: " << peerIs<ConnectionStateReceiveFastForward>(a));
   const auto row = chain.getBlockData(block1.id());
   INFO("the data the node now has for the block: "
        << (row ? std::string{row->begin(), row->end()} : std::string{"(none)"}));
   CHECK(!row.has_value());
   CHECK(blockDataRows(context) == dataBefore);
}
