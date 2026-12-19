#include <psibase/bft.hpp>
#include <psibase/cft.hpp>

#include <psibase/headerValidation.hpp>
#include <psibase/log.hpp>
#include <psibase/mock_routing.hpp>
#include <psibase/mock_timer.hpp>
#include <psibase/node.hpp>

#include <boost/asio/io_context.hpp>

#include <algorithm>
#include <filesystem>
#include <random>

#include <catch2/catch_all.hpp>

#include "test_util.hpp"

using namespace psibase::net;
using namespace psibase;
using namespace psibase::test;
using namespace std::literals::chrono_literals;

using node_type = node<null_link, mock_routing, any_consensus, ForkDb>;

namespace psibase
{
   std::ostream& operator<<(std::ostream& os, const CftConsensus& consensus)
   {
      os << "CFT:";
      for (const auto& prod : consensus.producers)
      {
         os << " " << prod.name.str();
      }
      return os;
   }

   std::ostream& operator<<(std::ostream& os, const BftConsensus& consensus)
   {
      os << "BFT:";
      for (const auto& prod : consensus.producers)
      {
         os << " " << prod.name.str();
      }
      return os;
   }

   std::ostream& operator<<(std::ostream& os, const ConsensusData& consensus)
   {
      std::visit([&os](const auto& obj) { os << obj; }, consensus);
      return os;
   }
}  // namespace psibase

std::vector<std::pair<ConsensusData, ConsensusData>> transitions = {
    {cft("a"), cft("b")},
    {cft("a"), cft("a", "b", "c")},
    {cft("a"), cft("b", "c", "d")},
    {cft("a"), bft("b")},
    {cft("a"), bft("a")},
    {cft("a"), bft("a", "b", "c", "d")},
    {cft("a"), bft("b", "c", "d", "e")},
    {cft("a", "b", "c"), cft("a")},
    {cft("a", "b", "c"), cft("d")},
    {cft("a", "b", "c"), cft("a", "b", "d")},
    {cft("a", "b", "c"), cft("a", "d", "e")},
    {cft("a", "b", "c"), cft("d", "e", "f")},
    {cft("a", "b", "c"), cft("a", "b", "c", "d", "e")},
    {cft("a", "b", "c"), cft("a", "b", "d", "e", "f")},
    {cft("a", "b", "c"), cft("a", "d", "e", "f", "g")},
    {cft("a", "b", "c"), cft("d", "e", "f", "g", "h")},
    {cft("a", "b", "c"), bft("a")},
    {cft("a", "b", "c"), bft("d")},
    {cft("a", "b", "c"), bft("a", "b", "c", "d")},
    {cft("a", "b", "c"), bft("a", "b", "d", "e")},
    {cft("a", "b", "c"), bft("a", "d", "e", "f")},
    {cft("a", "b", "c"), bft("d", "e", "f", "g")},
    {cft("a", "b", "c", "d", "e"), cft("a", "b", "c")},
    {cft("a", "b", "c", "d", "e"), cft("a", "b", "f")},
    {cft("a", "b", "c", "d", "e"), cft("a", "f", "g")},
    {cft("a", "b", "c", "d", "e"), cft("f", "g", "h")},
    {cft("a", "b", "c", "d", "e"), bft("a", "b", "c", "d")},
    {cft("a", "b", "c", "d", "e"), bft("a", "b", "c", "f")},
    {cft("a", "b", "c", "d", "e"), bft("a", "b", "f", "g")},
    {cft("a", "b", "c", "d", "e"), bft("a", "f", "g", "h")},
    {cft("a", "b", "c", "d", "e"), bft("f", "g", "h", "i")},
    {cft("a", "b", "c", "d", "e", "f", "g"), bft("a", "b", "c", "d", "e", "f", "g")},
    {bft("a"), cft("a")},
    {bft("a"), cft("b")},
    {bft("a"), cft("a", "b", "c")},
    {bft("a"), cft("b", "c", "d")},
    {bft("a"), bft("b")},
    {bft("a"), bft("a", "b", "c", "d")},
    {bft("a"), bft("b", "c", "d", "e")},
    {bft("a", "b", "c", "d"), cft("a")},
    {bft("a", "b", "c", "d"), cft("b")},
    {bft("a", "b", "c", "d"), cft("a", "b", "c")},
    {bft("a", "b", "c", "d"), cft("a", "b", "e")},
    {bft("a", "b", "c", "d"), cft("a", "e", "f")},
    {bft("a", "b", "c", "d"), cft("e", "f", "g")},
    {bft("a", "b", "c", "d"), cft("a", "b", "c", "d", "e")},
    {bft("a", "b", "c", "d"), cft("a", "b", "c", "e", "f")},
    {bft("a", "b", "c", "d"), cft("a", "b", "e", "f", "g")},
    {bft("a", "b", "c", "d"), cft("a", "e", "f", "g", "h")},
    {bft("a", "b", "c", "d"), cft("e", "f", "g", "h", "i")},
    {bft("a", "b", "c", "d"), bft("a")},
    {bft("a", "b", "c", "d"), bft("e")},
    {bft("a", "b", "c", "d"), bft("a", "b", "c", "e")},
    {bft("a", "b", "c", "d"), bft("a", "b", "e", "f")},
    {bft("a", "b", "c", "d"), bft("a", "e", "f", "g")},
    {bft("a", "b", "c", "d"), bft("e", "f", "g", "h")},
    {bft("a", "b", "c", "d"), bft("a", "b", "c", "d", "e", "f", "g")},
    {bft("a", "b", "c", "d"), bft("a", "b", "c", "e", "f", "g", "h")},
    {bft("a", "b", "c", "d"), bft("a", "b", "e", "f", "g", "h", "i")},
    {bft("a", "b", "c", "d"), bft("a", "e", "f", "g", "h", "i", "j")},
    {bft("a", "b", "c", "d"), bft("e", "f", "g", "h", "i", "j", "k")},
    {bft("a", "b", "c", "d", "e", "f", "g"), cft("a", "b", "c", "d", "e", "f", "g")},
    {bft("a", "b", "c", "d", "e", "f", "g"), bft("a", "b", "c", "d")},
    {bft("a", "b", "c", "d", "e", "f", "g"), bft("a", "b", "c", "h")},
    {bft("a", "b", "c", "d", "e", "f", "g"), bft("a", "b", "h", "i")},
    {bft("a", "b", "c", "d", "e", "f", "g"), bft("a", "h", "i", "j")},
    {bft("a", "b", "c", "d", "e", "f", "g"), bft("h", "i", "j", "k")},
};

template <typename N>
void add_producers(NodeSet<N>& nodes, const ConsensusData& consensus)
{
   std::visit(
       [&nodes](auto& consensus)
       {
          for (Producer prod : consensus.producers)
          {
             if (std::find_if(nodes.nodes.begin(), nodes.nodes.end(), [prod](const auto& n)
                              { return n->node.producer_name() == prod.name; }) ==
                 nodes.nodes.end())
                nodes.add(prod.name);
          }
       },
       consensus);
}

ProducerSet removeServices(const ProducerSet& other)
{
   ProducerSet result(other);
   result.authState.reset();
   return result;
}

TEST_CASE("joint consensus", "[combined]")
{
   TEST_START(logger);

   auto dataIndex = GENERATE_INDEX(transitions);
   INFO("data-index: " << dataIndex);
   auto [start, change] = transitions.at(dataIndex);
   INFO("initial consensus: " << start);
   INFO("changed consensus: " << change);
   boost::asio::io_context ctx;
   NodeSet<node_type>      nodes(ctx);
   add_producers(nodes, start);
   nodes.connect_all();
   boot(nodes[0], start);
   runFor(ctx, 15s);

   add_producers(nodes, change);
   setProducers(nodes.getBlockContext(), change);
   nodes.connect_all();
   runFor(ctx, 15s);

   auto final_state = nodes[0].chain().get_head_state();
   for (const auto& node : nodes.nodes)
      CHECK(final_state->blockId() == node->chain().get_head_state()->blockId());
   // Verify that the final block looks sane
   mock_clock::time_point final_time{final_state->info.header.time.time_since_epoch()};
   CHECK(final_time <= mock_clock::now());
   CHECK(final_time >= mock_clock::now() - 2s);
   CHECK(final_state->info.header.commitNum >= final_state->info.header.blockNum - 2);
   CHECK(!final_state->nextProducers);
   CHECK(removeServices(*final_state->producers) == ProducerSet(change));

   // The node's records for a light client (LIGHT-RECORDS.md of the Rust
   // node): the first block, and one record for each change of the
   // producers, the first block's and this one, with this chain's own
   // headers and a proof of the kind the outgoing set gives.
   {
      auto& chain   = nodes[0].chain();
      auto  idOf    = [](const std::vector<char>& header)
      { return BlockInfo{psio::from_pssz<BlockHeader>(header)}.blockId; };
      auto first = chain.lightRecord(DbId::firstBlock, 2);
      REQUIRE(!!first);
      CHECK(idOf(*first) == chain.get_block_id(2));
      CHECK(chain.lightRecords(DbId::firstBlock).size() == 1);
      CHECK(chain.lightRecordErrors() == 0);

      auto changes = chain.lightRecords(DbId::producerChange);
      REQUIRE(changes.size() == 2);
      {
         auto record = psio::from_pssz<ProducerChangeRecord>(changes[0].second);
         CHECK(changes[0].first == 2);
         CHECK(record.start == 2);
         CHECK(record.commit == 2);
         CHECK(record.end == 2);
         CHECK(record.startHeader == *first);
         CHECK(record.commitHeader == *first);
         CHECK(record.endHeader == *first);
         CHECK(record.proofKind == ProducerChangeRecord::endSignature);
      }
      {
         auto record = psio::from_pssz<ProducerChangeRecord>(changes[1].second);
         CHECK(changes[1].first == record.start);
         CHECK(record.start > 2);
         CHECK(record.start <= record.commit);
         CHECK(record.commit <= record.end);
         CHECK(idOf(record.startHeader) == chain.get_block_id(record.start));
         CHECK(idOf(record.commitHeader) == chain.get_block_id(record.commit));
         CHECK(idOf(record.endHeader) == chain.get_block_id(record.end));
         auto startHeader = psio::from_pssz<BlockHeader>(record.startHeader);
         auto endHeader   = psio::from_pssz<BlockHeader>(record.endHeader);
         CHECK(!!startHeader.newConsensus);
         CHECK(!startHeader.authCode);
         CHECK(endHeader.commitNum >= record.start);
         if (ProducerSet(start).algorithm == ConsensusAlgorithm::bft)
         {
            CHECK(record.proofKind == ProducerChangeRecord::blockConfirm);
            CHECK(ForkDb::confirmBlockNum(record.proof) == record.commit);
            // the same bytes are the row of blockConfirm
            CHECK(chain.lightRecord(DbId::blockConfirm, record.commit) == record.proof);
         }
         else
         {
            CHECK(record.proofKind == ProducerChangeRecord::endSignature);
         }
         // The finality part: there if the new set is BFT (this node then
         // holds a confirm of a block at or after the end).
         INFO("finality: " << (record.finality ? "present" : "absent"));
         if (ProducerSet(change).algorithm == ConsensusAlgorithm::bft)
            CHECK(!!record.finality);
         if (record.finality)
         {
            const auto& finality = *record.finality;
            CHECK(finality.blockNum >= record.end);
            REQUIRE(finality.headers.size() == finality.blockNum - record.end);
            auto previous = idOf(record.endHeader);
            for (const auto& header : finality.headers)
            {
               CHECK(psio::from_pssz<BlockHeader>(header).previous == previous);
               previous = idOf(header);
            }
            CHECK(previous == chain.get_block_id(finality.blockNum));
            CHECK(ForkDb::confirmBlockNum(finality.confirm) == finality.blockNum);
            // The row of that block is kept. (Its bytes may be a later
            // confirm of the same block with more signatures.)
            auto row = chain.lightRecord(DbId::blockConfirm, finality.blockNum);
            REQUIRE(!!row);
            CHECK(ForkDb::confirmBlockNum(*row) == finality.blockNum);
         }
      }
      // a confirm is only of the block it is the row of
      for (const auto& [num, confirm] : chain.lightRecords(DbId::blockConfirm))
         CHECK(ForkDb::confirmBlockNum(confirm) == num);
   }
}

TEST_CASE("joint consensus crash", "[combined]")
{
   TEST_START(logger);

   auto dataIndex = GENERATE_INDEX(transitions);
   INFO("data-index: " << dataIndex);
   auto [start, change] = transitions.at(dataIndex);
   INFO("initial consensus: " << start);
   INFO("changed consensus: " << change);
   boost::asio::io_context ctx;
   NodeSet<node_type>      nodes(ctx);
   add_producers(nodes, start);
   nodes.connect_all();
   boot(nodes[0], start);
   runFor(ctx, 15s);

   timer_type    timer(ctx);
   global_random rng;
   setProducers(nodes.getBlockContext(), change);
   add_producers(nodes, change);
   nodes.partition(NetworkPartition::subset(rng));
   loop(timer, 10s, [&]() { nodes.partition(NetworkPartition::subset(rng)); });

   runFor(ctx, 2min);
   timer.cancel();
   ctx.poll();
   ctx.restart();

   nodes.connect_all();
   runFor(ctx, 30s);

   auto final_state = nodes[0].chain().get_head_state();
   for (const auto& node : nodes.nodes)
      CHECK(final_state->blockId() == node->chain().get_head_state()->blockId());
   // Verify that the final block looks sane
   mock_clock::time_point final_time{final_state->info.header.time.time_since_epoch()};
   CHECK(final_time <= mock_clock::now());
   CHECK(final_time >= mock_clock::now() - 2s);
   CHECK(final_state->info.header.commitNum >= final_state->info.header.blockNum - 2);
   CHECK(!final_state->nextProducers);
   // Whether the change actually happens depends on how the network is partitioned
   // TODO: Once we have better transaction handling, the change should always
   // take effect.
   CHECK_THAT((std::vector{ProducerSet(start), ProducerSet(change)}),
              Catch::Matchers::VectorContains(removeServices(*final_state->producers)));
}

TEST_CASE("fork at commit consensus change", "[combined]")
{
   TEST_START(logger);
   ScriptedProducers roles;

   boost::asio::io_context ctx;
   NodeSet<node_type>      nodes(ctx);
   auto                    producers = makeAccounts({"a", "b", "c", "d"});
   nodes.add(makeAccounts({"a", "h"}));
   nodes.partition(NetworkPartition::all());
   boot<BftConsensus>(nodes[0], producers);
   runFor(ctx, 1s);

   auto send = [&](auto&& message)
   {
      nodes[1].sendto(scriptProducer("a"), message);
      ctx.poll();
      ctx.restart();
   };
   auto boot_block = nodes.nodes[0]->head();

   auto transition = makeBlock(boot_block, "d", 3, setProducers(cft("e", "f", "g")));
   auto block1     = makeBlock(transition, "b", 5);
   auto block2 =
       makeBlock(transition, "c", 6, makeBlockConfirm(transition, {"b", "c", "d"}, {"e", "f"}));
   auto block3 = makeBlock(block2, "e", 7, block2);
   send(transition.block);
   send(block1.block);

   send(makePrepare(block1, "b"));
   send(makePrepare(block1, "c"));
   send(makePrepare(block1, "d"));

   send(block2.block);
   send(block3.block);
   CHECK(nodes[0].chain().get_head_state()->blockId() == block3.id());
}

// confirm-retention: a row of blockConfirm is dropped once its block's time
// is more than the retention behind the newest irreversible block, except
// the confirms a producer change record names. A pruning mistake would
// delete proofs for good.
TEST_CASE("confirms are dropped after the retention, except those a change rests on",
          "[combined]")
{
   TEST_START(logger);
   boost::asio::io_context ctx;
   NodeSet<node_type>      nodes(ctx);
   auto                    start  = bft("a", "b", "c", "d");
   auto                    change = bft("a", "b", "c", "e");
   add_producers(nodes, start);
   nodes.connect_all();
   boot(nodes[0], start);
   const std::chrono::seconds retention{5};
   nodes[0].chain().setConfirmRetention(retention);
   nodes[1].chain().setConfirmRetention(std::nullopt);
   runFor(ctx, 15s);
   add_producers(nodes, change);
   setProducers(nodes.getBlockContext(), change);
   nodes.connect_all();
   runFor(ctx, 60s);

   auto& pruned = nodes[0].chain();
   auto& whole  = nodes[1].chain();
   auto  timeOf = [](auto& chain, BlockNum num)
   {
      auto block = chain.get_block_by_num(num);
      REQUIRE(!!block);
      return (*block)->block().header().time().unpack();
   };

   auto changes = pruned.lightRecords(DbId::producerChange);
   REQUIRE(changes.size() == 2);
   auto record = psio::from_pssz<ProducerChangeRecord>(changes[1].second);
   REQUIRE(record.proofKind == ProducerChangeRecord::blockConfirm);
   // What is never dropped: the confirm each record names as its proof
   // and the one of its finality part (the first block's record has one
   // too: the first confirm the node held).
   std::set<BlockNum> kept;
   for (const auto& [start, bytes] : changes)
   {
      auto r = psio::from_pssz<ProducerChangeRecord>(bytes);
      if (r.proofKind == ProducerChangeRecord::blockConfirm)
         kept.insert(r.commit);
      if (r.finality)
         kept.insert(r.finality->blockNum);
   }
   CHECK(kept.contains(record.commit));

   auto limit = timeOf(pruned, pruned.commit_index()) - retention;
   // the change is older than the retention, so sparing its confirm matters
   CHECK(timeOf(pruned, record.commit) < limit);
   for (auto num : kept)
   {
      INFO("kept: " << num);
      auto row = pruned.lightRecord(DbId::blockConfirm, num);
      REQUIRE(!!row);
      CHECK(ForkDb::confirmBlockNum(*row) == num);
   }
   auto        rows = pruned.lightRecords(DbId::blockConfirm);
   std::size_t recent = 0;
   for (const auto& [num, confirm] : rows)
   {
      INFO("row: " << num);
      if (kept.contains(num))
         continue;
      CHECK(timeOf(pruned, num) >= limit);
      ++recent;
   }
   // something newer than the retention is there
   CHECK(recent > 0);
   // A node that keeps everything has the old ones too
   auto all = whole.lightRecords(DbId::blockConfirm);
   CHECK(all.size() > rows.size());
   REQUIRE(!all.empty());
   CHECK(timeOf(whole, all.front().first) < limit);
   CHECK(pruned.lightRecordErrors() == 0);
}

namespace
{
   BlockHeader headerOf(node_type& from, BlockNum num)
   {
      auto block = from.chain().get_block_by_num(num);
      REQUIRE(block.has_value());
      return (*block)->block().header().unpack();
   }
   std::vector<AccountNumber> announcedServices(const BlockHeader& header)
   {
      std::vector<AccountNumber> result;
      if (header.newConsensus)
         for (const auto& service : header.newConsensus->services)
            result.push_back(service.codeNum);
      return result;
   }
}  // namespace

// The verify services change again while a change of them is pending: the
// second change is announced when the first has ended
// (doc/consensus/header-v2.md, L5), by the first block after it.
TEST_CASE("a change of the verify services while one is pending waits", "[combined]")
{
   TEST_START(logger);
   // true: the second verify service is installed in the block after the
   // first, while that change is pending. false (the control): after the
   // first change has ended.
   bool waited = GENERATE(true, false);
   INFO("waited: " << waited);

   boost::asio::io_context ctx;
   NodeSet<node_type>      nodes(ctx);
   nodes.add(makeAccounts({"a"}));
   nodes.add(AccountNumber{"client"});
   nodes.connect_all();
   boot<CftConsensus>(nodes[0], makeAccounts({"a"}));
   runFor(ctx, 3s);

   setVerify(nodes.getBlockContext(), "verify-x", "VerifyK1.wasm");
   auto first = nodes[0].chain().get_head_state()->blockNum() + 1;
   runFor(ctx, waited ? 1s : 4s);
   setVerify(nodes.getBlockContext(), "verify-y", "VerifyR1.wasm");
   auto second = nodes[0].chain().get_head_state()->blockNum() + 1;
   if (waited)
      CHECK(second == first + 1);
   runFor(ctx, 6s);

   auto final_state = nodes[0].chain().get_head_state();
   // each change has its own header; the second is not in the block that
   // installed its service where the first was pending then
   std::vector<std::pair<BlockNum, std::vector<AccountNumber>>> announced;
   for (BlockNum num = first; num <= final_state->blockNum(); ++num)
      if (auto header = headerOf(nodes[0], num); header.newConsensus)
         announced.push_back({num, announcedServices(header)});
   REQUIRE(announced.size() == 2);
   CHECK(announced[0] == std::pair{first, std::vector{AccountNumber{"verify-x"}}});
   // The service list is sorted by ID, independent of spelling.
   auto both = std::vector{AccountNumber{"verify-x"}, AccountNumber{"verify-y"}};
   std::sort(both.begin(), both.end());
   CHECK(announced[1].second == both);
   if (waited)
   {
      CHECK(announced[1].first > second);
      // the block before the one that announces it ended the first change
      CHECK(headerOf(nodes[0], announced[1].first - 1).commitNum >= first);
      CHECK(headerOf(nodes[0], announced[1].first - 2).commitNum < first);
      // and the block that installed it announced nothing
      CHECK(!headerOf(nodes[0], second).newConsensus);
      CHECK(!headerOf(nodes[0], second).authCode);
   }
   else
      CHECK(announced[1].first == second);

   // the producer went on from its own block
   CHECK(final_state->blockNum() >= second + 3);
   // and the node that follows it has the same chain
   for (const auto& node : nodes.nodes)
      CHECK(final_state->blockId() == node->chain().get_head_state()->blockId());
   CHECK(!final_state->nextProducers);
   // both services are the chain's verify services
   REQUIRE(!!final_state->producers->authState);
   std::vector<AccountNumber> names;
   for (const auto& service : final_state->producers->authState->services)
      names.push_back(service.codeNum);
   CHECK(names == both);
}

// One block is asked for new producers and then for a verify service: it
// announces the producers alone. The service is announced by the first
// block after that change has ended, and that block takes no change of
// the producers (doc/consensus/header-v2.md, L5).
TEST_CASE("a verify service installed in the block that changes the producers waits", "[combined]")
{
   using Catch::Matchers::ContainsSubstring;
   TEST_START(logger);
   boost::asio::io_context ctx;
   NodeSet<node_type>      nodes(ctx);
   setup<CftConsensus>(nodes, {"a", "b", "c"});
   runFor(ctx, 5s);

   // The producer that goes is one that is not building the blocks. Were
   // the leader to go, the next leader's first block, the one that
   // announces the service, could be as short as what is left of its
   // second, and the test could not look at it while it is being built.
   BlockNum      changedAt = 0;
   ConsensusData kept;
   {
      // (with some seeds no node is building a block at this moment)
      BlockContext* block  = nullptr;
      std::size_t   leader = 0;
      for (int i = 0; i < 500 && !block; ++i)
      {
         for (leader = 0; leader < nodes.nodes.size(); ++leader)
            if ((block = nodes[leader].chain().getBlockContext()))
               break;
         if (!block)
            runFor(ctx, 20ms);
      }
      REQUIRE(block != nullptr);
      kept      = leader == 2 ? cft("a", "c") : cft("a", "b");
      changedAt = block->current.header.blockNum;
      setProducers(block, kept);
      setVerify(block, "verify-x", "VerifyK1.wasm");
   }
   // The block that announces the service is being built: it takes no
   // change of the producers
   BlockNum announcedAt = 0;
   for (int i = 0; i < 3000 && !announcedAt; ++i)
   {
      runFor(ctx, 20ms);
      if (auto* block = nodes.getBlockContext(); block && block->servicesChangeDue)
      {
         announcedAt = block->current.header.blockNum;
         CHECK_THROWS_WITH(setProducers(block, cft("a", "b", "c")),
                           ContainsSubstring(consensusChange::changesBoth));
      }
   }
   REQUIRE(announcedAt != 0);
   const auto hasService = [](const BlockHeaderState* state)
   {
      return std::ranges::any_of(state->producers->consensus.services, [](const auto& service)
                                 { return service.codeNum == AccountNumber{"verify-x"}; });
   };
   bool ended = false;
   for (int i = 0; i < 60 && !ended; ++i)
   {
      runFor(ctx, 1s);
      ended = std::ranges::all_of(nodes.nodes,
                                  [&](auto& node)
                                  {
                                     const auto* state = node->chain().get_head_state();
                                     return state->blockNum() > announcedAt &&
                                            !state->nextProducers && hasService(state);
                                  });
   }
   REQUIRE(ended);
   const auto first = headerOf(nodes[0], changedAt).newConsensus;
   REQUIRE(first.has_value());
   CHECK(first->data == kept);
   CHECK(first->services.empty());
   CHECK(!headerOf(nodes[0], changedAt).authCode);
   CHECK(announcedAt > changedAt);
   const auto second = headerOf(nodes[0], announcedAt).newConsensus;
   REQUIRE(second.has_value());
   CHECK(second->data == kept);
   CHECK(announcedServices(headerOf(nodes[0], announcedAt)) ==
         std::vector{AccountNumber{"verify-x"}});
   for (BlockNum num = changedAt + 1; num < announcedAt; ++num)
   {
      INFO("block " << num);
      CHECK(!headerOf(nodes[0], num).newConsensus);
   }
   // The chain goes on, and the nodes have one chain
   const auto before = nodes[0].chain().commit_index();
   runFor(ctx, 10s);
   const auto after = nodes[0].chain().commit_index();
   CHECK(after >= before + 3);
   for (const auto& node : nodes.nodes)
      CHECK(node->chain().get_block_id(before) == nodes[0].chain().get_block_id(before));
}
