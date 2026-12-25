// A block's body under its header (doc/consensus/block-sections.md,
// section 2), for blocks made here: the tree's nodes carry the header's
// `previous`, so a body of two leaves or more matches its header only
// under the `previous` it was made on. What is expected is made by hand
// in tree_by_hand.hpp, from the rule's text.

#include "tree_by_hand.hpp"

#include <psibase/block.hpp>
#include <psio/pssz.hpp>
#include <psio/pssz_view.hpp>

#include <catch2/catch_all.hpp>

using namespace psibase;

namespace
{
   Checksum256 filled(unsigned char byte)
   {
      Checksum256 result;
      result.fill(byte);
      return result;
   }

   // A block of `count` transactions on `previous`, with the sections
   // asked for; the header's trxHash is left to the caller
   Block makeBlock(const Checksum256& previous, int count, bool failed, bool commits)
   {
      Block block;
      block.header.previous = previous;
      block.header.blockNum = 9;
      block.header.producer = AccountNumber{"prod"};
      block.proofs.emplace();
      for (int n = 0; n < count; ++n)
      {
         Transaction trx;
         trx.actions.push_back(Action{.sender  = AccountNumber{"alice"},
                                      .service = AccountNumber{"tokens"},
                                      .method  = MethodNumber{"credit"},
                                      .rawData = std::vector<char>(9, static_cast<char>(n))});
         block.transactions.push_back(psio::shared_pssz<Transaction>{trx});
         block.subjectiveData.push_back({std::vector<char>(n, 7), {}});
         block.proofs->push_back({std::vector<char>(4, static_cast<char>(n))});
      }
      block.proofHash = Block::proofHashOf(*block.proofs);
      if (failed)
         block.failedEvents = std::vector<char>{1, 2, 3, 4, 5};
      if (commits)
         block.deltaCommits.emplace();
      return block;
   }

   // The block's leaves by the rule: one a transaction, then the record
   // of failed events, then the commits
   std::vector<Checksum256> leavesOf(const Block& block)
   {
      std::vector<Checksum256> leaves;
      for (std::size_t i = 0; i < block.transactions.size(); ++i)
         leaves.push_back(tree_by_hand::transactionLeaf(
             sha256(block.transactions[i].data(), block.transactions[i].size()),
             block.subjectiveData[i]));
      if (block.failedEvents)
         leaves.push_back(tree_by_hand::failedEventsLeaf(*block.failedEvents));
      if (block.deltaCommits)
         leaves.push_back(tree_by_hand::deltaCommitsLeaf(psio::to_pssz(*block.deltaCommits)));
      return leaves;
   }

   bool viewed(const Block& block)
   {
      const auto packed = psio::to_pssz(block);
      return Block::bodyMatchesHeader(psio::pssz_view<Block>{std::span<const char>{packed}});
   }
}  // namespace

TEST_CASE("block tree: a body matches its header under the header's previous only",
          "[block][transaction-tree]")
{
   const auto  made  = filled(0x11);
   const auto  other = filled(0x12);
   std::size_t held = 0, free = 0;
   for (int count = 0; count <= 9; ++count)
      for (int sections = 0; sections < 4; ++sections)
      {
         INFO("transactions " << count << " sections " << sections);
         auto       block  = makeBlock(made, count, sections & 1, sections & 2);
         const auto leaves = leavesOf(block);
         const auto root   = tree_by_hand::rootBytes(made, leaves);
         REQUIRE(root.size() == (leaves.empty() ? 0u : leaves.size() == 1 ? 32u : 16u));

         // the root and the header's hash are the rule's
         CHECK(block.executionRoot() == tree_by_hand::treeHash(root));
         block.header.trxHash = tree_by_hand::trxHash(root, block.proofHash);
         CHECK(BlockHashes::trxHashOf(block.executionRoot(), block.proofHash) ==
               block.header.trxHash);
         CHECK(block.bodyMatchesHeader());
         CHECK(viewed(block));

         // the same body and the same trxHash in a header on another block
         auto moved            = block;
         moved.header.previous = other;
         if (leaves.size() >= 2)
         {
            // a node carries `previous`: the body is refused
            CHECK(!moved.bodyMatchesHeader());
            CHECK(!viewed(moved));
            CHECK(!(moved.executionRoot() == block.executionRoot()));
            // and it matches the header made for it there
            moved.header.trxHash =
                tree_by_hand::trxHash(tree_by_hand::rootBytes(other, leaves), moved.proofHash);
            CHECK(moved.header.trxHash != block.header.trxHash);
            CHECK(moved.bodyMatchesHeader());
            CHECK(viewed(moved));
            ++held;
         }
         else
         {
            // no leaf, or one: no node, so nothing of `previous` in the
            // root (the header's own `previous` is in the block's id)
            CHECK(moved.bodyMatchesHeader());
            CHECK(viewed(moved));
            ++free;
         }
      }
   CHECK(held == 36);  // 40 blocks, less the four below
   CHECK(free == 4);   // no leaf; one section alone (twice); one transaction alone
}

TEST_CASE("block tree: the hashes fed a part at a time are the rule's at every step",
          "[block][transaction-tree]")
{
   const auto               previous = filled(0x21);
   const auto               block    = makeBlock(previous, 9, true, true);
   BlockHashes              hashes{previous};
   std::vector<Checksum256> leaves;
   auto                     agree = [&]
   {
      const auto root = tree_by_hand::rootBytes(previous, leaves);
      CHECK(hashes.executionRoot() == tree_by_hand::treeHash(root));
      CHECK(hashes.trxHash() == tree_by_hand::trxHash(root, hashes.proofHash()));
   };
   agree();
   for (std::size_t i = 0; i < block.transactions.size(); ++i)
   {
      hashes.pushTransaction({block.transactions[i].data(), block.transactions[i].size()},
                             block.subjectiveData[i]);
      hashes.pushProofs((*block.proofs)[i]);
      leaves.push_back(tree_by_hand::transactionLeaf(
          sha256(block.transactions[i].data(), block.transactions[i].size()),
          block.subjectiveData[i]));
      agree();
   }
   hashes.pushFailedEvents(*block.failedEvents);
   leaves.push_back(tree_by_hand::failedEventsLeaf(*block.failedEvents));
   agree();
   const auto commits = psio::to_pssz(*block.deltaCommits);
   hashes.pushDeltaCommits(commits);
   leaves.push_back(tree_by_hand::deltaCommitsLeaf(commits));
   agree();
   CHECK(hashes.proofHash() == block.proofHash);
   CHECK(hashes.executionRoot() == block.executionRoot());
}
