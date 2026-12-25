#pragma once

#include <psibase/blockStore.hpp>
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
// Nothing here calls the host either; a native test reads rows it made
// (libraries/psibase/common/tests/inclusion_proof.cpp).
namespace SystemService
{
   /// What `read` answers for a block the log does not hold
   inline constexpr std::uint32_t noBlockLogRow = 0xffff'ffffu;

   /// A header longer than this is not read
   inline constexpr std::uint32_t maxProofRowHeader = 1024 * 1024;
   /// A part that is longer than this, as it is stored or inflated, is
   /// not read: the block has no proofs from this service. The limit is
   /// what keeps the callback inside a service's memory, which is 32 MiB
   /// unless the chain says otherwise (VMOptions::max_pages) and where
   /// running out is a trap: the transactions and the subjective data are
   /// each held as bytes and again unpacked while the tree is made. A
   /// block of 1,360 transfers has 0.4 MB of transactions
   /// (doc/consensus/block-sections.md, section 11, "Measured").
   inline constexpr std::uint32_t maxProofRowPart = 2 * 1024 * 1024;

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
            if (n > maxProofRowPart || stored > maxProofRowPart)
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
         // One of the two parts after the proofs: 01 le32(n) bytes
         bool asItIs(std::vector<char>& out)
         {
            std::uint8_t  kind;
            std::uint32_t n;
            if (!byte(kind) || kind != psibase::storedPartPlain || !length(n))
               return false;
            if (n > maxProofRowPart)
            {
               over = true;
               return false;
            }
            if (left() < n)
               return false;
            out.resize(n);
            return take(out);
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
      std::vector<char>            header, transactions, subjective, none;
      psibase::Checksum256         proofHash;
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
      std::optional<std::vector<char>> failedEvents, deltaCommits;
      if (walk.left() > 0)
      {
         std::uint8_t kind;
         const auto   at = walk.pos;
         if (!walk.byte(kind))
            return std::nullopt;
         if (kind == psibase::storedPartPlain)
         {
            walk.pos = at;
            if (!walk.asItIs(failedEvents.emplace()))
               return std::nullopt;
         }
         else if (kind != psibase::storedPartAbsent || walk.left() == 0)
            return std::nullopt;
         if (walk.left() > 0)
         {
            if (!walk.asItIs(deltaCommits.emplace()) || walk.left() != 0)
               return std::nullopt;
         }
      }
      auto span = [](const std::optional<std::vector<char>>& part)
      {
         return part ? std::optional<std::span<const char>>{*part} : std::nullopt;
      };
      return BlockProofs::make(header, proofHash, transactions, subjective, span(failedEvents),
                               span(deltaCommits));
   }
}  // namespace SystemService
