#pragma once
#include <psibase/block.hpp>

#include <array>
#include <cstdint>
#include <optional>
#include <span>
#include <vector>

namespace SystemService
{
   // ------------------------------------------------------------------
   // The stored block (doc/consensus/block-sections.md, section 11)
   //
   //   row  = 01  le32(n) header  proofHash(32)  part part part
   //   part = 00 | 01 le32(n) bytes | 02 le32(n) le32(m) bytes
   //
   // The three parts are the block's transactions, its subjective data and
   // its proofs; `02` is a deflated part of m bytes that is n bytes once
   // inflated. Nothing here inflates or decodes a part: the header is plain
   // and each part says how long it is.
   //
   // NOT CALLED YET. Rows of this form are not on head. blockLogHeaderBytes
   // below is what Explorer reads the block log through, and its body
   // becomes a call to storedRowHeaderBytes when they are.
   // ------------------------------------------------------------------

   struct StoredRowPart
   {
      // 0: absent, 1: as it is, 2: deflated
      std::uint8_t kind = 0;
      // The bytes the part takes in the row, its kind and lengths included
      std::uint32_t stored = 0;
      // The bytes of the part itself (once inflated, if it is deflated)
      std::uint32_t size = 0;
      friend bool operator==(const StoredRowPart&, const StoredRowPart&) = default;
   };

   struct StoredRow
   {
      // The packed BlockHeader, where it lies in the row
      std::span<const char> header;
      // transactions, subjective data, proofs
      std::array<StoredRowPart, 3> parts;
   };

   /// The layout of a stored block's row, or nothing if the bytes are not
   /// one: another form byte (a block's PSSZ, as rows were before, among
   /// them), a row that ends in the middle of anything, a part of an
   /// unknown kind, bytes after the last part. What is inside the header
   /// and the parts is not looked at.
   inline std::optional<StoredRow> readStoredRow(std::span<const char> row)
   {
      std::size_t pos  = 0;
      auto        left = [&] { return row.size() - pos; };
      auto        le32 = [&](std::uint32_t& value)
      {
         if (left() < 4)
            return false;
         value = 0;
         for (int i = 0; i < 4; ++i)
            value |= std::uint32_t{static_cast<std::uint8_t>(row[pos + i])} << (8 * i);
         pos += 4;
         return true;
      };

      if (left() < 1 || row[pos++] != 1)
         return std::nullopt;
      StoredRow     result;
      std::uint32_t headerSize;
      if (!le32(headerSize) || left() < headerSize)
         return std::nullopt;
      result.header = row.subspan(pos, headerSize);
      pos += headerSize;
      // proofHash
      if (left() < 32)
         return std::nullopt;
      pos += 32;
      for (auto& part : result.parts)
      {
         const auto start = pos;
         if (left() < 1)
            return std::nullopt;
         part.kind = static_cast<std::uint8_t>(row[pos++]);
         std::uint32_t bytes = 0;
         if (part.kind == 1)
         {
            if (!le32(part.size))
               return std::nullopt;
            bytes = part.size;
         }
         else if (part.kind == 2)
         {
            if (!le32(part.size) || !le32(bytes))
               return std::nullopt;
         }
         else if (part.kind != 0)
         {
            return std::nullopt;
         }
         if (left() < bytes)
            return std::nullopt;
         pos += bytes;
         part.stored = static_cast<std::uint32_t>(pos - start);
      }
      if (left() != 0)
         return std::nullopt;
      return result;
   }

   /// The header bytes of a stored block's row. Ends the call if the bytes
   /// are not a stored block.
   inline std::vector<char> storedRowHeaderBytes(std::span<const char> row)
   {
      auto stored = readStoredRow(row);
      psibase::check(stored.has_value(), "block log row is not a stored block");
      return {stored->header.begin(), stored->header.end()};
   }

   // ------------------------------------------------------------------

   /// The header bytes of one row of the block log: a packed
   /// `psibase::BlockHeader`.
   ///
   /// THE ONE PLACE in Explorer that knows how a row of the block log is
   /// laid out. Explorer shows headers and nothing of a block's body
   /// (gofractally/psibase#2446), so everything it reads of the block log
   /// comes through here.
   ///
   /// Today a row is a packed `psibase::Block` and the header is decoded out
   /// of it. Nothing after the header is looked at: a row whose body is not
   /// readable gives the same answer.
   ///
   /// THE SWITCH, when rows are stored blocks: the body becomes
   /// `return storedRowHeaderBytes(row);` and nothing else in Explorer
   /// changes. (The sizes of a row's three parts are then there to show as
   /// well, from readStoredRow, without reading any part.)
   inline std::vector<char> blockLogHeaderBytes(std::span<const char> row)
   {
      psio::pssz_trusted_view<psibase::Block> block{psio::trusted{row}};
      return psio::to_pssz(block.header().unpack());
   }
}  // namespace SystemService
