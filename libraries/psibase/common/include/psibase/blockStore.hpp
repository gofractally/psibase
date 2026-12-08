#pragma once

// The form a block has in the block log (DbId::blockLog, key the block
// number): doc/consensus/block-sections.md, section 11.
//
//   row  = 01  le32(n) header  proofHash(32)  part part part
//   part = 00                          absent (the proofs only)
//        | 01 le32(n) bytes            as it is, n bytes
//        | 02 le32(n) le32(m) bytes    deflate (RFC 1951): n bytes when
//                                      inflated, m bytes here
//
// The parts are the PSSZ of the block's transactions, of its subjective
// data and of its proofs. It is not consensus (ids, hashes and signatures
// are over the block's own bytes), but both nodes write it and every
// reader of the block log reads it. rust/psibase/src/block_store.rs is
// the same pair of functions.

#include <psibase/block.hpp>

#include <array>
#include <cstdint>
#include <optional>
#include <span>
#include <string_view>
#include <vector>

namespace psibase
{
   /// The first byte of a stored block
   inline constexpr std::uint8_t storedBlockForm = 1;
   inline constexpr std::uint8_t storedPartAbsent  = 0;
   inline constexpr std::uint8_t storedPartPlain   = 1;
   inline constexpr std::uint8_t storedPartDeflate = 2;
   /// The deflate level this library writes with. It is not in the row.
   inline constexpr int storedBlockLevel = 3;
   /// A part longer than this is stored as it is by `toStored(block)`:
   /// megabytes cost tens of milliseconds to deflate, and the thread that
   /// writes a block is the one that executes it.
   inline constexpr std::size_t storedBlockPlainAbove = 1024 * 1024;

   /// What is said of a row of the block log that is not a stored block,
   /// followed by ": " and which way it is wrong (S5)
   inline constexpr std::string_view notAStoredBlock = "block log row is not a stored block";

   /// The kind of a part and the length it has when inflated
   struct StoredPart
   {
      std::uint8_t kind = storedPartAbsent;
      std::size_t  size = 0;
      friend bool  operator==(const StoredPart&, const StoredPart&) = default;
   };

   /// The block as it is stored, as this library chooses to write it: the
   /// transactions and the subjective data deflated at `storedBlockLevel`
   /// where that is shorter and the part is not longer than
   /// `storedBlockPlainAbove`; the proofs as they are.
   std::vector<char> toStored(const Block& block);
   /// The block as it is stored, the transactions and the subjective data
   /// deflated at `level` (1 to 9) where that is shorter; no level: every
   /// part as it is.
   std::vector<char> toStored(const Block& block, std::optional<int> level);

   /// The PSSZ of the header of a stored block: bytes of the row, nothing
   /// inflated (S2)
   std::span<const char> storedHeaderBytes(std::span<const char> row);
   /// The header of a stored block. Nothing is inflated.
   BlockHeader storedHeader(std::span<const char> row);
   /// The kinds of the three parts (transactions, subjective data, proofs)
   /// and the length each has when inflated. Nothing is inflated and the
   /// parts are not looked into.
   std::array<StoredPart, 3> storedParts(std::span<const char> row);

   /// The same block's row with the parts that are as they are deflated
   /// as `toStored(block)` would have them. Nothing: no part gets
   /// shorter.
   std::optional<std::vector<char>> compressStored(std::span<const char> row);
   /// The same row with `00` in the place of its proofs part: the row of
   /// the block without its proofs section. Nothing is inflated.
   std::vector<char> storedWithoutProofs(std::span<const char> row);

   /// The block of a row of the block log. The row is all of one stored
   /// block or it is refused (S5); a block as it was stored before, its
   /// PSSZ, is refused (S1).
   Block fromStored(std::span<const char> row);
   /// `fromStored` for a row that came from somebody else: refused before
   /// anything is inflated if its parts say they are more than `limit`
   /// bytes together.
   Block fromStoredWithin(std::span<const char> row, std::size_t limit);
}  // namespace psibase
