#pragma once

#include <psibase/blockStore.hpp>
#include <psibase/nativeTables.hpp>
#include <services/system/InclusionProof.hpp>

#include <algorithm>
#include <array>
#include <cstdint>
#include <optional>
#include <span>
#include <vector>

// The proofs of a block from its row of the block log
// (doc/consensus/block-sections.md, section 11; the layout is spelled out
// in services/system/BlockLogRow.hpp):
//
//   row  = 01  le32(n) header  proofHash(32)  part part part
//              [ failedEvents  [ deltaCommits ] ]
//   part = 00 | 01 le32(n) bytes | 02 le32(n) le32(m) bytes
//
// The row is megabytes for a large block and a third of it is signatures,
// which no proof needs. So the row is never taken whole: `read` copies the
// bytes asked for, from an offset (the node's kvGet with an offset), and
// the proofs part is stepped over by its length.
//
// NOTHING HERE ABORTS, whatever the row holds: this runs in RTransact's
// block callback, where a trap would repeat at every block. A row that is
// not a stored block, a part longer than the limit, a part that does not
// inflate, lists that are not lists, a tree that is not under the header's
// trxHash: each gives nothing, and the caller answers without a proof.
//
// THE LIMITS COVER EVERY BLOCK THE CHAIN'S RULES ALLOW (below), and what
// is held at once stays inside a service's memory, which is 32 MiB unless
// the chain says otherwise (VMOptions::max_pages) and where running out
// is a trap. The most that is held, in a service (32-bit sizes):
//
//    the header, as the row has it and as it is hashed    2 x 1 MiB
//    the transactions, packed (never unpacked)                5 MiB
//    the subjective data, packed (never unpacked)             5 MiB
//    for each transaction: its id and place (36 bytes),
//      its leaf (32), the nodes above it (under 16):
//      84 bytes x 68,759 transactions                       5.5 MiB
//    the piece a section is hashed through                 0.06 MiB
//                                                    about 17.6 MiB
//
// A part that is deflated is at most 1 MiB and is held twice, deflated
// and inflated, only until it is inflated: 2 MiB where the plain form
// allows 5, so it is not the most. The two sections after the proofs are
// hashed a piece at a time and never held. One transaction's subjective
// data is unpacked while its leaf is made, and freed.
// libraries/psibase/common/tests/proof_memory.cpp counts what is asked of
// the allocator for blocks at these limits and fails above this sum.
//
// Nothing here calls the host either; a native test reads rows it made
// (libraries/psibase/common/tests/inclusion_proof.cpp).
namespace SystemService
{
   /// What `read` answers for a block the log does not hold
   inline constexpr std::uint32_t noBlockLogRow = 0xffff'ffffu;

   /// A header longer than this is not read
   inline constexpr std::uint32_t maxProofRowHeader = 1024 * 1024;

   /// The fewest bytes a transaction in a block has: one action without
   /// data (Transact refuses a transaction with no action, and a refused
   /// transaction is in no block). proof_memory.cpp packs that
   /// transaction and fails if it is shorter.
   inline constexpr std::uint32_t minTransactionBytes = 61;
   /// The most one pushed transaction is, with its proofs: RTransact's
   /// maxPushedTransactionSize, which RTransact.cpp holds to this.
   inline constexpr std::uint32_t maxProofRowPushed = 5 * 1024 * 1024;
   /// The most transactions a block has by the chain's rule: those of
   /// maxBlockSize bytes (psibase::ConfigRow), each as short as one can
   /// be. A block of more has no proofs from this service.
   inline constexpr std::uint32_t maxProofRowTransactions =
       psibase::ConfigRow{}.maxBlockSize / minTransactionBytes;
   /// The room left, in a part, for what a block of one pushed transaction
   /// holds beside it: the block's own first transaction, which the node
   /// puts at the head of every block (`startBlock`: one action without
   /// data, 64 bytes), and the two places of the list. Without it the
   /// block of the longest transaction that can be pushed was 60 bytes
   /// over the limit and had no proof (Transact-test.cpp makes that block).
   inline constexpr std::uint32_t proofRowBlockStartRoom = 1024;
   /// The longest a part (the transactions, the subjective data) may be,
   /// plain. A block's transactions are at most maxBlockSize bytes, and 4
   /// more for each in their packed list; or the block is of ONE
   /// pushed transaction, which the rule exempts, and that one is at most
   /// what can be pushed, with the block's own first transaction before
   /// it (proofRowBlockStartRoom). A part that is longer is not read: the block has no
   /// proofs from this service (a chain whose maxBlockSize was raised
   /// past this, the genesis block, a block made by other means than
   /// pushes). The chain has no rule for the length of the subjective
   /// data: the same limit is this service's own for it.
   inline constexpr std::uint32_t maxProofRowPart = maxProofRowPushed + proofRowBlockStartRoom;
   static_assert(psibase::ConfigRow{}.maxBlockSize + 4 * maxProofRowTransactions <= maxProofRowPart,
                 "a block the chain allows has a transactions part over the limit");
   /// The longest a part may be that is stored deflated, as it is
   /// inflated: no node deflates a longer one (blockStore.hpp)
   inline constexpr std::uint32_t maxProofRowDeflated =
       static_cast<std::uint32_t>(psibase::storedBlockPlainAbove);
   static_assert(maxProofRowDeflated <= 1024 * 1024,
                 "a deflated part is held twice: count the memory again (above)");
   /// A section after the proofs is hashed through pieces of this length
   inline constexpr std::uint32_t proofRowPiece = 64 * 1024;

   namespace proof_row_detail
   {
      inline std::uint32_t le32(const char* at)
      {
         std::uint32_t value = 0;
         for (int i = 0; i < 4; ++i)
            value |= std::uint32_t{static_cast<std::uint8_t>(at[i])} << (8 * i);
         return value;
      }

      // `read(offset, dest)`: copies the row's bytes from `offset` into
      // `dest`, as many as the row has there and `dest` holds; answers the
      // row's size, or noBlockLogRow.
      template <typename Read>
      struct Walk
      {
         Read&         read;
         std::uint32_t size = 0;  // of the row
         std::uint32_t pos  = 0;
         // A part that is wanted is longer than the limit
         bool over = false;

         std::uint32_t left() const { return size - pos; }

         // Exactly `n` bytes from `pos` on, which are then behind
         bool take(std::span<char> dest)
         {
            if (left() < dest.size())
               return false;
            if (!dest.empty() && read(pos, dest) != size)
               return false;
            pos += static_cast<std::uint32_t>(dest.size());
            return true;
         }
         bool skip(std::uint32_t n)
         {
            if (left() < n)
               return false;
            pos += n;
            return true;
         }
         bool byte(std::uint8_t& value)
         {
            char c;
            if (!take(std::span{&c, 1}))
               return false;
            value = static_cast<std::uint8_t>(c);
            return true;
         }
         bool length(std::uint32_t& value)
         {
            std::array<char, 4> bytes;
            if (!take(bytes))
               return false;
            value = le32(bytes.data());
            return true;
         }
         // A part's bytes, inflated if it is deflated; `wanted` false: the
         // part is stepped over and `out` stays empty. A part that is
         // absent is refused: `mayBeAbsent` is for the proofs.
         bool part(bool wanted, bool mayBeAbsent, std::vector<char>& out)
         {
            std::uint8_t kind;
            if (!byte(kind))
               return false;
            if (kind == psibase::storedPartAbsent)
               return mayBeAbsent;
            std::uint32_t n = 0, stored = 0;
            if (kind == psibase::storedPartPlain)
            {
               if (!length(n))
                  return false;
               stored = n;
            }
            else if (kind == psibase::storedPartDeflate)
            {
               if (!length(n) || !length(stored))
                  return false;
            }
            else
               return false;
            if (!wanted)
               return skip(stored);
            const bool deflated = kind == psibase::storedPartDeflate;
            if (deflated ? (n > maxProofRowDeflated || stored > maxProofRowDeflated)
                         : n > maxProofRowPart)
            {
               over = true;
               return false;
            }
            if (left() < stored)
               return false;
            out.resize(stored);
            if (!take(out))
               return false;
            if (kind == psibase::storedPartDeflate)
            {
               auto inflated = psibase::inflatedStoredPart(out, n);
               if (!inflated)
                  return false;
               out = std::move(*inflated);
            }
            return true;
         }
         // One of the two sections after the proofs: 01 le32(n) bytes.
         // Its bytes go through `leaf` a piece at a time and are not held,
         // so its length has no limit here.
         bool section(psibase::Sha256Stream leaf, psibase::Checksum256& out)
         {
            std::uint8_t  kind;
            std::uint32_t n;
            if (!byte(kind) || kind != psibase::storedPartPlain || !length(n))
               return false;
            if (left() < n)
               return false;
            std::vector<char> piece(std::min(n, proofRowPiece));
            while (n > 0)
            {
               const auto now = std::min<std::uint32_t>(n, static_cast<std::uint32_t>(piece.size()));
               if (!take(std::span{piece.data(), now}))
                  return false;
               leaf.update(std::span<const char>{piece.data(), now});
               n -= now;
            }
            out = leaf.digest();
            return true;
         }
         // 01, le32(n), the header
         bool header(std::vector<char>& out)
         {
            std::array<char, 5> prefix;
            size = read(0, prefix);
            if (size == noBlockLogRow || size < prefix.size())
               return false;
            pos = static_cast<std::uint32_t>(prefix.size());
            if (static_cast<std::uint8_t>(prefix[0]) != psibase::storedBlockForm)
               return false;
            const auto n = le32(prefix.data() + 1);
            if (n > maxProofRowHeader || left() < n)
               return false;
            out.resize(n);
            return take(out);
         }
      };
      template <typename Read>
      std::optional<BlockProofs> proofsOf(Walk<Read>& walk);
   }  // namespace proof_row_detail

   /// Whether the log holds a row for the block `read` reads
   template <typename Read>
   bool blockLogRowHeld(Read&& read)
   {
      char first;
      return read(0, std::span{&first, 1}) != noBlockLogRow;
   }

   /// The packed header of a stored block, as its row has it. Nothing if
   /// there is no row or it does not begin as a stored block does. The
   /// header's bytes are not looked at.
   template <typename Read>
   std::optional<std::vector<char>> blockLogRowHeader(Read&& read)
   {
      proof_row_detail::Walk<Read> walk{read};
      std::vector<char>            header;
      if (!walk.header(header))
         return std::nullopt;
      return header;
   }

   /// What the proofs of a stored block are made from. Nothing if there
   /// is no row, or it is not all of one stored block, or it is not a
   /// block this service can prove a transaction of (the limits above).
   /// `overLimit`, where given, is set to whether a part over the limit
   /// is why: such a block is whole and held, and has no proofs here.
   template <typename Read>
   std::optional<BlockProofs> blockLogRowProofs(Read&& read, bool* overLimit = nullptr)
   {
      proof_row_detail::Walk<Read> walk{read};
      auto                         result = proof_row_detail::proofsOf(walk);
      if (overLimit)
         *overLimit = walk.over;
      return result;
   }

   template <typename Read>
   std::optional<BlockProofs> proof_row_detail::proofsOf(Walk<Read>& walk)
   {
      std::vector<char>    header, transactions, subjective, none;
      psibase::Checksum256 proofHash;
      if (!walk.header(header))
         return std::nullopt;
      if (!walk.take(std::span{reinterpret_cast<char*>(proofHash.data()), proofHash.size()}))
         return std::nullopt;
      if (!walk.part(true, false, transactions) || !walk.part(true, false, subjective) ||
          !walk.part(false, true, none))
         return std::nullopt;
      // After the proofs: nothing; the record of failed events (01); or
      // that record (or 00 for none) and then the commits (01). Nothing
      // after.
      std::optional<psibase::Checksum256> failedEvents, deltaCommits;
      if (walk.left() > 0)
      {
         std::uint8_t kind;
         const auto   at = walk.pos;
         if (!walk.byte(kind))
            return std::nullopt;
         if (kind == psibase::storedPartPlain)
         {
            walk.pos = at;
            if (!walk.section(psibase::failedEventsLeafOfPieces(), failedEvents.emplace()))
               return std::nullopt;
         }
         else if (kind != psibase::storedPartAbsent || walk.left() == 0)
            return std::nullopt;
         if (walk.left() > 0)
         {
            if (!walk.section(psibase::deltaCommitsLeafOfPieces(), deltaCommits.emplace()) ||
                walk.left() != 0)
               return std::nullopt;
         }
      }
      return BlockProofs::make(header, proofHash, std::move(transactions), std::move(subjective),
                               failedEvents, deltaCommits, maxProofRowTransactions, &walk.over);
   }
}  // namespace SystemService
