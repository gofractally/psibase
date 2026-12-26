// What the proofs of a block take from the allocator, for blocks at the
// limits of services/system/BlockProofRow.hpp. RTransact makes the proofs
// in its block callback, in a service's 32 MiB, where running out is a
// trap at every block: the limits are right only while the sum written
// there holds. This program counts every byte asked of operator new (it
// replaces it, which is why it is a program of its own) and fails when
// more is held at once than that sum.
//
// The count is of this build's sizes. They are those of a service where
// it matters: the parts are bytes, and what is kept for each transaction
// (an id with its place, a leaf, a node) has no pointer in it.

#include "tree_by_hand.hpp"

#include <psibase/block.hpp>
#include <psibase/blockStore.hpp>
#include <services/system/BlockProofRow.hpp>
#include <services/system/InclusionProof.hpp>

#include <catch2/catch_all.hpp>

#include <cstdlib>
#include <new>
#if defined(__APPLE__)
#include <malloc/malloc.h>
#else
#include <malloc.h>
#endif

namespace
{
   std::size_t held = 0;  // bytes allocated now
   std::size_t most = 0;  // the most there were at once

   std::size_t sizeOf(void* p)
   {
#if defined(__APPLE__)
      return malloc_size(p);
#else
      return malloc_usable_size(p);
#endif
   }
   void* counted(std::size_t n, std::size_t align)
   {
      void* p = nullptr;
      if (align <= alignof(std::max_align_t))
         p = std::malloc(n ? n : 1);
      else if (posix_memalign(&p, align, n ? n : 1) != 0)
         p = nullptr;
      if (p)
      {
         held += sizeOf(p);
         if (held > most)
            most = held;
      }
      return p;
   }
   void* countedOrThrow(std::size_t n, std::size_t align)
   {
      if (void* p = counted(n, align))
         return p;
      throw std::bad_alloc{};
   }
   void uncounted(void* p) noexcept
   {
      if (p)
      {
         held -= sizeOf(p);
         std::free(p);
      }
   }
}  // namespace

void* operator new(std::size_t n)
{
   return countedOrThrow(n, 0);
}
void* operator new[](std::size_t n)
{
   return countedOrThrow(n, 0);
}
void* operator new(std::size_t n, std::align_val_t a)
{
   return countedOrThrow(n, static_cast<std::size_t>(a));
}
void* operator new[](std::size_t n, std::align_val_t a)
{
   return countedOrThrow(n, static_cast<std::size_t>(a));
}
void* operator new(std::size_t n, const std::nothrow_t&) noexcept
{
   return counted(n, 0);
}
void* operator new[](std::size_t n, const std::nothrow_t&) noexcept
{
   return counted(n, 0);
}
void* operator new(std::size_t n, std::align_val_t a, const std::nothrow_t&) noexcept
{
   return counted(n, static_cast<std::size_t>(a));
}
void* operator new[](std::size_t n, std::align_val_t a, const std::nothrow_t&) noexcept
{
   return counted(n, static_cast<std::size_t>(a));
}
void operator delete(void* p) noexcept
{
   uncounted(p);
}
void operator delete[](void* p) noexcept
{
   uncounted(p);
}
void operator delete(void* p, std::size_t) noexcept
{
   uncounted(p);
}
void operator delete[](void* p, std::size_t) noexcept
{
   uncounted(p);
}
void operator delete(void* p, std::align_val_t) noexcept
{
   uncounted(p);
}
void operator delete[](void* p, std::align_val_t) noexcept
{
   uncounted(p);
}
void operator delete(void* p, std::size_t, std::align_val_t) noexcept
{
   uncounted(p);
}
void operator delete[](void* p, std::size_t, std::align_val_t) noexcept
{
   uncounted(p);
}
void operator delete(void* p, const std::nothrow_t&) noexcept
{
   uncounted(p);
}
void operator delete[](void* p, const std::nothrow_t&) noexcept
{
   uncounted(p);
}
void operator delete(void* p, std::align_val_t, const std::nothrow_t&) noexcept
{
   uncounted(p);
}
void operator delete[](void* p, std::align_val_t, const std::nothrow_t&) noexcept
{
   uncounted(p);
}

using namespace psibase;
using namespace SystemService;

namespace
{
   constexpr std::size_t MiB = 1024 * 1024;

   // The sum in BlockProofRow.hpp, from its own numbers. 84: an id and
   // its place (36), a leaf (32), the nodes above it (under 16).
   constexpr std::size_t perTransaction = 36 + 32 + 16;
   constexpr std::size_t theSum = 2 * std::size_t{maxProofRowHeader} + 2 * std::size_t{maxProofRowPart} +
                                  perTransaction * maxProofRowTransactions + proofRowPiece;
   // "about 17.6 MiB" of 32 (18,426,252 bytes with 68,759 transactions)
   static_assert(maxProofRowTransactions == 68'759);
   static_assert(theSum == 18'426'252);
   static_assert(theSum <= 71 * MiB / 4);

   // The shortest transaction a block can hold: one action, no data
   Transaction shortest(std::uint64_t sender)
   {
      Transaction trx;
      trx.actions.push_back(Action{.sender = AccountNumber{sender}});
      return trx;
   }

   // The header's trxHash, by the rule written out (tree_by_hand.hpp)
   void seal(Block& block)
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
      block.proofHash      = Block::proofHashOf(*block.proofs);
      block.header.trxHash = tree_by_hand::trxHash(
          tree_by_hand::rootBytes(block.header.previous, leaves), block.proofHash);
   }

   Block emptyBlock()
   {
      Block block;
      block.header.previous.fill(0x31);
      block.header.blockNum = 77;
      block.header.producer = AccountNumber{"prod"};
      block.proofs.emplace();
      return block;
   }

   // A block of ONE transaction whose packed list of transactions is
   // `listBytes` long
   Block blockOfOne(std::size_t listBytes)
   {
      auto block = emptyBlock();
      auto trx   = shortest(1);
      // (the list is 4 bytes and the transaction; the data adds its length)
      const auto bare = psio::to_pssz(trx).size() + 4;
      REQUIRE(listBytes >= bare);
      trx.actions[0].rawData.assign(listBytes - bare, '\0');
      block.transactions.push_back(psio::shared_pssz<Transaction>{trx});
      block.subjectiveData.push_back({{'s'}});
      block.proofs->push_back({std::vector<char>(64, 'p')});
      REQUIRE(psio::to_pssz(block.transactions).size() == listBytes);
      seal(block);
      return block;
   }

   // A block of `count` of the shortest transactions, whose packed
   // subjective data is `subjectiveBytes` long, with a record of failed
   // events of `failedBytes` and one commit
   Block blockOfMany(std::uint32_t count, std::size_t subjectiveBytes, std::size_t failedBytes)
   {
      auto block = emptyBlock();
      for (std::uint32_t i = 0; i < count; ++i)
      {
         block.transactions.push_back(psio::shared_pssz<Transaction>{shortest(i + 1)});
         block.subjectiveData.push_back({{}});
         block.proofs->push_back({});
      }
      // every transaction one item of subjective data, all of one length,
      // and the last as much longer as makes the whole `subjectiveBytes`
      const auto bare = psio::to_pssz(block.subjectiveData).size();
      REQUIRE(subjectiveBytes >= bare);
      const auto each = (subjectiveBytes - bare) / count;
      for (auto& data : block.subjectiveData)
         data[0].assign(each, 'd');
      block.subjectiveData.back()[0].resize(each + (subjectiveBytes - bare) % count, 'd');
      REQUIRE(psio::to_pssz(block.subjectiveData).size() == subjectiveBytes);
      block.failedEvents = std::vector<char>(failedBytes, 'f');
      block.deltaCommits.emplace().emplace_back();
      seal(block);
      return block;
   }

   struct Measured
   {
      std::optional<BlockProofs> proofs;
      bool                       over = false;
      // The most that was held at once while the proofs were made, over
      // what was held before
      std::size_t most = 0;
   };
   Measured proofsOf(const std::vector<char>& row)
   {
      auto read = [&](std::uint32_t offset, std::span<char> dest)
      {
         if (offset < row.size())
            std::memcpy(dest.data(), row.data() + offset,
                        std::min<std::size_t>(dest.size(), row.size() - offset));
         return static_cast<std::uint32_t>(row.size());
      };
      Measured   result;
      const auto before = held;
      most              = held;
      result.proofs     = blockLogRowProofs(read, &result.over);
      result.most       = most - before;
      return result;
   }

   // Where a row's transactions part begins: 01, le32, the header, the
   // hash of the signatures
   std::size_t transactionsAt(const Block& block)
   {
      return 5 + psio::to_pssz(block.header).size() + 32;
   }

   void provesEach(const Block& block, const BlockProofs& proofs, std::uint32_t step)
   {
      const auto blockId = BlockInfo{block.header}.blockId;
      CHECK(proofs.blockId() == blockId);
      for (std::uint32_t i = 0; i < block.transactions.size(); i += step)
      {
         const auto& trx = block.transactions[i];
         const auto  id  = sha256(trx.data(), trx.size());
         REQUIRE(proofs.placeOf(id) == i);
         const auto proof = proofs.proof(i);
         CHECK(proof.subjective == block.subjectiveData[i]);
         CHECK(checkInclusionProof(id, proof, blockId));
      }
   }
}  // namespace

TEST_CASE("The shortest transaction a block can hold is as long as the limits count it",
          "[proof-memory]")
{
   // (a transaction with no action is refused by Transact, so it is in
   // no block; Transact.cpp, "transaction has no actions")
   CHECK(psio::to_pssz(shortest(1)).size() == minTransactionBytes);
   CHECK(psio::to_pssz(shortest(~std::uint64_t{0})).size() == minTransactionBytes);
   // and in the packed list each takes 4 bytes more
   std::vector<psio::shared_pssz<Transaction>> list(3, psio::shared_pssz<Transaction>{shortest(1)});
   CHECK(psio::to_pssz(list).size() == 3 * (minTransactionBytes + 4));
   // the chain's rule, as the limits were made from it
   CHECK(maxProofRowTransactions == ConfigRow{}.maxBlockSize / minTransactionBytes);
   CHECK(std::size_t{maxProofRowTransactions} * (minTransactionBytes + 4) <= maxProofRowPart);
}

TEST_CASE("One transaction as long as can be pushed: its proof, inside the sum", "[proof-memory]")
{
   std::vector<char> row;
   {
      const auto block = blockOfOne(maxProofRowPart);
      row              = toStored(block, std::nullopt);
      const auto made  = proofsOf(row);
      REQUIRE(made.proofs.has_value());
      CHECK(!made.over);
      provesEach(block, *made.proofs, 1);
      INFO("held at once: " << made.most << " bytes");
      // the transactions once, and little else
      CHECK(made.most >= maxProofRowPart);
      CHECK(made.most <= maxProofRowPart + MiB / 4);
      CHECK(made.most <= theSum);
   }
   // One byte more is over the limit, and nothing of it is read
   {
      const auto block = blockOfOne(std::size_t{maxProofRowPart} + 1);
      const auto made  = proofsOf(toStored(block, std::nullopt));
      CHECK(!made.proofs.has_value());
      CHECK(made.over);
      CHECK(made.most < MiB / 4);
   }
}

TEST_CASE("As many transactions as a block can hold, subjective data at the limit: inside the sum",
          "[proof-memory]")
{
   // (a record of failed events of 3 MiB: it is hashed and never held)
   const std::size_t failedBytes = 3 * MiB;
   {
      const auto block = blockOfMany(maxProofRowTransactions, maxProofRowPart, failedBytes);
      REQUIRE(psio::to_pssz(block.transactions).size() ==
              std::size_t{maxProofRowTransactions} * (minTransactionBytes + 4));
      const auto row  = toStored(block, std::nullopt);
      const auto made = proofsOf(row);
      REQUIRE(made.proofs.has_value());
      CHECK(!made.over);
      provesEach(block, *made.proofs, 997);
      INFO("held at once: " << made.most << " bytes; the sum " << theSum);
      // what is counted for this block: its two parts, and 84 bytes a
      // transaction, the piece, and a quarter MiB for all the rest
      const auto counted = psio::to_pssz(block.transactions).size() + maxProofRowPart +
                           perTransaction * maxProofRowTransactions + proofRowPiece + MiB / 4;
      CHECK(made.most <= counted);
      CHECK(made.most <= theSum);
      // (and it is the parts and the tree that are held, not less)
      CHECK(made.most >= psio::to_pssz(block.transactions).size() + maxProofRowPart);
   }
   // A section is hashed a piece at a time and never held: a record of
   // failed events much longer than everything else of its block
   {
      const auto block = blockOfMany(1000, MiB, 8 * MiB);
      const auto made  = proofsOf(toStored(block, std::nullopt));
      REQUIRE(made.proofs.has_value());
      provesEach(block, *made.proofs, 97);
      INFO("held at once: " << made.most << " bytes");
      CHECK(made.most <= psio::to_pssz(block.transactions).size() + MiB + perTransaction * 1000 +
                             proofRowPiece + MiB / 4);
   }
   // One transaction more is over the limit
   {
      const auto block = blockOfMany(maxProofRowTransactions + 1, MiB, 16);
      const auto made  = proofsOf(toStored(block, std::nullopt));
      CHECK(!made.proofs.has_value());
      CHECK(made.over);
   }
   // One byte more of subjective data is over the limit
   {
      const auto block = blockOfMany(1000, std::size_t{maxProofRowPart} + 1, 16);
      const auto made  = proofsOf(toStored(block, std::nullopt));
      CHECK(!made.proofs.has_value());
      CHECK(made.over);
   }
}

TEST_CASE("A deflated part as long as a node deflates: its proof, held twice only while inflated",
          "[proof-memory]")
{
   {
      // As this library stores it: the transactions are deflated
      const auto block = blockOfOne(storedBlockPlainAbove);
      const auto row   = toStored(block);
      REQUIRE(static_cast<std::uint8_t>(row[transactionsAt(block)]) == storedPartDeflate);
      const auto made = proofsOf(row);
      REQUIRE(made.proofs.has_value());
      CHECK(!made.over);
      provesEach(block, *made.proofs, 1);
      INFO("held at once: " << made.most << " bytes");
      CHECK(made.most <= 2 * storedBlockPlainAbove + MiB / 4);
      CHECK(made.most <= theSum);
   }
   {
      // One byte longer is stored plain, and proved
      const auto block = blockOfOne(storedBlockPlainAbove + 1);
      const auto row   = toStored(block);
      REQUIRE(static_cast<std::uint8_t>(row[transactionsAt(block)]) == storedPartPlain);
      const auto made = proofsOf(row);
      REQUIRE(made.proofs.has_value());
      provesEach(block, *made.proofs, 1);
   }
   {
      // A row no node writes: that part deflated. Over the limit.
      const auto block = blockOfOne(storedBlockPlainAbove + 1);
      const auto row   = toStored(block, 3);
      REQUIRE(static_cast<std::uint8_t>(row[transactionsAt(block)]) == storedPartDeflate);
      const auto made = proofsOf(row);
      CHECK(!made.proofs.has_value());
      CHECK(made.over);
      CHECK(made.most < MiB / 4);
   }
}
