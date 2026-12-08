#pragma once
#include <psibase/block.hpp>

#include <algorithm>
#include <array>
#include <cstring>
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
   // NOT CALLED YET. Rows of this form are not on head. blockLogHeaderSlice
   // below is what the block log's headers are read through, and its body
   // becomes a call to storedRowHeaderSlice when they are.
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

   // A part of a row: where it begins and how long it is
   struct RowSlice
   {
      std::uint32_t offset = 0;
      std::uint32_t size   = 0;
      friend bool   operator==(const RowSlice&, const RowSlice&) = default;
   };

   namespace detail
   {
      inline std::uint32_t le32(std::span<const char> bytes, std::size_t pos)
      {
         std::uint32_t value = 0;
         for (int i = 0; i < 4; ++i)
            value |= std::uint32_t{static_cast<std::uint8_t>(bytes[pos + i])} << (8 * i);
         return value;
      }
   }  // namespace detail

   /// Where the header lies in a stored block's row, from the row's first
   /// `storedRowHeaderPrefix` bytes and its length: bytes 5 to 5 + n, n in
   /// bytes 1 to 5. Nothing if the row does not begin as a stored block or
   /// is too short to hold its header and what must follow it.
   inline constexpr std::uint32_t storedRowHeaderPrefix = 5;
   inline std::optional<RowSlice> storedRowHeaderSlice(std::span<const char> prefix,
                                                       std::uint64_t         rowSize)
   {
      if (prefix.size() < storedRowHeaderPrefix || prefix[0] != 1)
         return std::nullopt;
      std::uint64_t size = detail::le32(prefix, 1);
      // the header, the proof hash and at least one byte for each part
      if (storedRowHeaderPrefix + size + 32 + 3 > rowSize)
         return std::nullopt;
      return RowSlice{storedRowHeaderPrefix, static_cast<std::uint32_t>(size)};
   }

   // ------------------------------------------------------------------

   /// Where the header lies in one row of the block log, from the row's
   /// first `blockLogHeaderPrefix` bytes and its length. The bytes there are
   /// a packed `psibase::BlockHeader`.
   ///
   /// THE ONE PLACE that knows how a row of the block log is laid out for
   /// whoever wants a header. The `db` service reads headers through it
   /// (Db::blockHeader, Db::blockHeaders): it asks the node for a row, takes
   /// these few bytes of it, and then the header's bytes and no others. The
   /// rest of the row never enters a service's memory, and no service is
   /// given rows at all (gofractally/psibase#2446).
   ///
   /// Today a row is a packed `psibase::Block`: four bytes that say how long
   /// its fixed part is, then in that part where the header begins and
   /// where the transactions begin, both counted from the fixed part's
   /// first byte. The header is what lies between the two.
   ///
   /// THE SWITCH, when rows are stored blocks: the body becomes
   /// `return storedRowHeaderSlice(prefix, rowSize);`, blockLogHeaderPrefix
   /// becomes storedRowHeaderPrefix, and nothing else changes. (The sizes
   /// of a row's three parts are then there to hand out as well, from
   /// readStoredRow's rules, without reading any part.)
   inline constexpr std::uint32_t blockLogHeaderPrefix = 12;
   inline std::optional<RowSlice> blockLogHeaderSlice(std::span<const char> prefix,
                                                      std::uint64_t         rowSize)
   {
      if (prefix.size() < blockLogHeaderPrefix)
         return std::nullopt;
      std::uint64_t fixed        = detail::le32(prefix, 0);
      std::uint64_t header       = detail::le32(prefix, 4);
      std::uint64_t transactions = detail::le32(prefix, 8);
      if (fixed < 8 || header < fixed)
         return std::nullopt;
      std::uint64_t begin = 4 + header;
      // A block without transactions has nothing after its header
      std::uint64_t end = transactions > header ? 4 + transactions : rowSize;
      if (begin > end || end > rowSize)
         return std::nullopt;
      return RowSlice{static_cast<std::uint32_t>(begin), static_cast<std::uint32_t>(end - begin)};
   }

   /// The header bytes of a row that is in memory (a test's; a service is
   /// never given a row).
   inline std::vector<char> blockLogHeaderBytes(std::span<const char> row)
   {
      auto slice = blockLogHeaderSlice(row.first(std::min<std::size_t>(row.size(), blockLogHeaderPrefix)),
                                       row.size());
      psibase::check(slice.has_value(), "block log row is not a block");
      auto bytes = row.subspan(slice->offset, slice->size);
      return {bytes.begin(), bytes.end()};
   }

   /// The same for a stored block's row.
   inline std::vector<char> storedRowHeaderBytes(std::span<const char> row)
   {
      auto slice = storedRowHeaderSlice(
          row.first(std::min<std::size_t>(row.size(), storedRowHeaderPrefix)), row.size());
      psibase::check(slice.has_value(), "block log row is not a stored block");
      auto bytes = row.subspan(slice->offset, slice->size);
      return {bytes.begin(), bytes.end()};
   }

   /// A packed BlockHeader begins with four bytes that say how long its
   /// fixed part is, and that part begins with `previous`: the id of the
   /// block before.
   inline constexpr std::uint32_t packedHeaderPreviousEnd = 4 + 32;
   inline psibase::Checksum256 packedHeaderPrevious(std::span<const char> header)
   {
      psibase::check(header.size() >= packedHeaderPreviousEnd, "not a block header");
      psibase::Checksum256 result;
      std::memcpy(result.data(), header.data() + 4, result.size());
      return result;
   }
}  // namespace SystemService
