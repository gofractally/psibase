#pragma once

// The form a block has in the block log (DbId::blockLog, key the block
// number): doc/consensus/block-sections.md, section 11.
//
//   row  = 01  le32(n) header  proofHash(32)  part part part
//          [part: failedEvents [part: deltaCommits]]
//   part = 00                          absent (the proofs; the failed
//                                      events before commits)
//        | 01 le32(n) bytes            as it is, n bytes
//        | 02 le32(n) le32(m) bytes    deflate (RFC 1951): n bytes when
//                                      inflated, m bytes here
//
// The first three parts are the PSSZ of the block's transactions, of its
// subjective data and of its proofs. The fourth is the block's record of
// failed events (doc/consensus/header-v2.md, section 10), `01`, where the
// block has one; `00` where it has none and the fifth part follows. The
// fifth is the PSSZ of the block's commits to delta sets
// (doc/consensus/delta-set-attestation.md, section 3), always `01`, only
// where the block has commits.
//
// Nothing follows the last part. A row ends after the proofs, after the
// failed events (`01`), or after the commits; a row that ends with `00`
// for the failed events is refused, and so is an empty list of commits.
//
// It is not consensus (ids, hashes and signatures are over the block's
// own bytes), but both nodes write it and every reader of the block log
// reads it. rust/psibase/src/block_store.rs is the same pair of
// functions.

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
   /// The row of a block that was received, from the bytes received (those
   /// of the packed Block, held to isExactPssz): the header and every part
   /// are the bytes as they came, none is packed again (P of
   /// doc/consensus/header-v2.md). For bytes that are exactly a block's
   /// packing it is the row `toStored` gives of the block read from them:
   /// the transactions and the subjective data deflated as
   /// `toStored(block)` deflates them, or with `level` as
   /// `toStored(block, level)` does (no level: every part as it is, the
   /// Rust node's stored_from_packed). Bytes that are not those of a block
   /// are refused. Nothing is unpacked.
   std::vector<char> storedFromPacked(std::span<const char> block);
   std::vector<char> storedFromPacked(std::span<const char> block, std::optional<int> level);

   /// The PSSZ of the header of a stored block: bytes of the row, nothing
   /// inflated (S2)
   std::span<const char> storedHeaderBytes(std::span<const char> row);
   /// The header of a stored block. Nothing is inflated. Its bytes are
   /// exactly a packed header or the row is refused.
   BlockHeader storedHeader(std::span<const char> row);
   /// The id of a stored block, from the header's bytes as they lie in
   /// the row (L2 of doc/consensus/header-v2.md). Nothing is inflated,
   /// nothing is unpacked or packed again.
   Checksum256 storedBlockId(std::span<const char> row);
   /// The kinds of the parts of a row (transactions, subjective data,
   /// proofs, failed events, commits to delta sets) and the length each
   /// has when inflated. Nothing is inflated and the parts are not looked
   /// into. A row without a part of failed events or of commits has
   /// `storedPartAbsent` and 0 for it.
   std::array<StoredPart, 5> storedParts(std::span<const char> row);

   /// The same block's row with its transactions and its subjective data
   /// deflated as `toStored(block)` would have them, where they are as
   /// they are. The other parts are kept as they are. Nothing: no part
   /// gets shorter.
   std::optional<std::vector<char>> compressStored(std::span<const char> row);
   /// The same row with `00` in the place of its proofs part: the row of
   /// the block without its proofs section. The parts after it stay (a
   /// node needs them to execute the block). Nothing is inflated.
   std::vector<char> storedWithoutProofs(std::span<const char> row);

   /// The `size` bytes a deflated part of a stored block holds, from the
   /// part's own bytes (what follows its kind and its two lengths), or
   /// nothing: the stream does not end where the bytes end, or holds
   /// other than `size` bytes. Never aborts: for a reader that must not
   /// (a service in a block callback).
   std::optional<std::vector<char>> inflatedStoredPart(std::span<const char> deflated,
                                                       std::size_t           size);

   /// The block of a row of the block log. The row is all of one stored
   /// block or it is refused (S5); a block as it was stored before, its
   /// PSSZ, is refused (S1). The header's bytes and each part as it is
   /// inflated are exactly the packing of what is read from them, or the
   /// row is refused (L3 of doc/consensus/header-v2.md).
   Block fromStored(std::span<const char> row);
   /// `fromStored` for a row that came from somebody else: refused before
   /// anything is inflated if its parts say they are more than `limit`
   /// bytes together.
   Block fromStoredWithin(std::span<const char> row, std::size_t limit);
}  // namespace psibase
