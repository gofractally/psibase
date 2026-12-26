#include <psibase/blockStore.hpp>

#include <psibase/check.hpp>
#include <psio/pssz.hpp>

#include <zlib.h>

#include <algorithm>
#include <cstring>
#include <string>

namespace psibase
{
   namespace
   {
      [[noreturn]] void refuse(std::string_view why)
      {
         std::string text{notAStoredBlock};
         text += ": ";
         text += why;
         abortMessage(text);
      }

      // A raw deflate stream (no zlib or gzip wrapper)
      std::vector<char> deflated(std::span<const char> bytes, int level)
      {
         z_stream stream{};
         check(deflateInit2(&stream, level, Z_DEFLATED, -15, 8, Z_DEFAULT_STRATEGY) == Z_OK,
               "deflate does not start");
         std::vector<char> out(deflateBound(&stream, bytes.size()));
         stream.next_in   = reinterpret_cast<Bytef*>(const_cast<char*>(bytes.data()));
         stream.avail_in  = static_cast<uInt>(bytes.size());
         stream.next_out  = reinterpret_cast<Bytef*>(out.data());
         stream.avail_out = static_cast<uInt>(out.size());
         auto result      = deflate(&stream, Z_FINISH);
         out.resize(stream.total_out);
         deflateEnd(&stream);
         check(result == Z_STREAM_END, "deflate does not finish");
         return out;
      }

      // Exactly n bytes, or nothing: the stream must end where the part
      // ends and must not hold more than it said.
      std::optional<std::vector<char>> inflated(std::span<const char> bytes, std::size_t n)
      {
         z_stream stream{};
         if (inflateInit2(&stream, -15) != Z_OK)
            return std::nullopt;
         // What the row says is not believed before the bytes are there
         std::vector<char> out(std::min<std::size_t>(n, bytes.size() * 8 + 64));
         stream.next_in   = reinterpret_cast<Bytef*>(const_cast<char*>(bytes.data()));
         stream.avail_in  = static_cast<uInt>(bytes.size());
         std::size_t have = 0;
         int         result;
         bool        more = false;
         while (true)
         {
            if (have == out.size())
            {
               if (out.size() < n)
               {
                  out.resize(std::min(n, out.size() * 2));
               }
               else
               {
                  // All it said is here. The stream may still have its end
                  // to give; one byte more would show that it holds more.
                  char extra;
                  stream.next_out  = reinterpret_cast<Bytef*>(&extra);
                  stream.avail_out = 1;
                  result           = inflate(&stream, Z_NO_FLUSH);
                  more             = stream.avail_out == 0;
                  break;
               }
            }
            stream.next_out  = reinterpret_cast<Bytef*>(out.data() + have);
            stream.avail_out = static_cast<uInt>(out.size() - have);
            result           = inflate(&stream, Z_NO_FLUSH);
            have             = out.size() - stream.avail_out;
            // The end, or an error (no progress is one)
            if (result != Z_OK)
               break;
         }
         bool good = result == Z_STREAM_END && !more && have == n && stream.avail_in == 0;
         inflateEnd(&stream);
         if (!good)
            return std::nullopt;
         return out;
      }

      void putLe32(std::vector<char>& out, std::size_t n)
      {
         check(n <= 0xffffffffu, "a part of a block is shorter than 4 GiB");
         for (int i = 0; i < 4; ++i)
            out.push_back(static_cast<char>(n >> (8 * i)));
      }

      void putPlain(std::vector<char>& out, std::span<const char> bytes)
      {
         out.push_back(static_cast<char>(storedPartPlain));
         putLe32(out, bytes.size());
         out.insert(out.end(), bytes.begin(), bytes.end());
      }

      void putPart(std::vector<char>& out, std::span<const char> bytes, std::optional<int> level)
      {
         // Nothing of so few bytes gets shorter
         if (level && bytes.size() > 64)
         {
            auto compressed = deflated(bytes, *level);
            // Deflated only if that is shorter, the lengths counted
            if (compressed.size() + 4 < bytes.size())
            {
               out.push_back(static_cast<char>(storedPartDeflate));
               putLe32(out, bytes.size());
               putLe32(out, compressed.size());
               out.insert(out.end(), compressed.begin(), compressed.end());
               return;
            }
         }
         putPlain(out, bytes);
      }

      // The writer's own choice, not in the format
      void putPartAsThisNodeDoes(std::vector<char>& out, std::span<const char> bytes)
      {
         if (bytes.size() > storedBlockPlainAbove)
            putPlain(out, bytes);
         else
            putPart(out, bytes, storedBlockLevel);
      }

      void putHead(std::vector<char>& out, const Block& block)
      {
         auto header = psio::to_pssz(block.header);
         out.push_back(static_cast<char>(storedBlockForm));
         putLe32(out, header.size());
         out.insert(out.end(), header.begin(), header.end());
         out.insert(out.end(), block.proofHash.begin(), block.proofHash.end());
      }

      void putProofs(std::vector<char>& out, const Block& block)
      {
         // Signatures do not deflate: the proofs are stored as they are
         if (block.proofs)
            putPlain(out, psio::to_pssz(*block.proofs));
         else
            out.push_back(static_cast<char>(storedPartAbsent));
         // The record of failed events: a fourth part, as it is, where the
         // block has one. The commits to delta sets: a fifth, as it is,
         // where the block has them, after 00 for a record that is not
         // there. A row with neither ends with the proofs.
         if (block.failedEvents)
            putPlain(out, *block.failedEvents);
         else if (block.deltaCommits)
            out.push_back(static_cast<char>(storedPartAbsent));
         if (block.deltaCommits)
            putPlain(out, psio::to_pssz(*block.deltaCommits));
      }

      struct RawPart
      {
         std::uint8_t          kind = storedPartAbsent;
         std::size_t           size = 0;  // when inflated
         std::span<const char> bytes;     // as they are in the row
      };

      struct Reader
      {
         std::span<const char> rest;

         std::span<const char> take(std::size_t n, std::string_view what)
         {
            if (rest.size() < n)
               refuse(what);
            auto head = rest.first(n);
            rest      = rest.subspan(n);
            return head;
         }
         std::size_t le32(std::string_view what)
         {
            auto          bytes = take(4, what);
            std::uint32_t value = 0;
            for (int i = 0; i < 4; ++i)
               value |= std::uint32_t{static_cast<std::uint8_t>(bytes[i])} << (8 * i);
            return value;
         }
         // A part as it is in the row. Nothing is inflated.
         RawPart rawPart()
         {
            RawPart part;
            part.kind = static_cast<std::uint8_t>(take(1, "it ends before a part")[0]);
            switch (part.kind)
            {
               case storedPartAbsent:
                  break;
               case storedPartPlain:
                  part.size  = le32("it ends in a part's length");
                  part.bytes = take(part.size, "it ends in a part");
                  break;
               case storedPartDeflate:
               {
                  part.size  = le32("it ends in a part's length");
                  auto m     = le32("it ends in a part's length");
                  part.bytes = take(m, "it ends in a part");
                  break;
               }
               default:
                  refuse("a part of an unknown kind");
            }
            return part;
         }
         std::span<const char> header()
         {
            if (static_cast<std::uint8_t>(take(1, "it is empty")[0]) != storedBlockForm)
               refuse("its first byte is not 01");
            auto n = le32("it ends in the header's length");
            return take(n, "it ends in the header");
         }
         void end()
         {
            if (!rest.empty())
               refuse("it has bytes after its last part");
         }
         // What follows the proofs part: nothing; or the record of failed
         // events as it is (01); or that record (or 00 for none) and the
         // commits to delta sets as they are (01). Nothing after.
         struct Tail
         {
            std::optional<std::span<const char>> failedEvents;
            std::optional<std::span<const char>> deltaCommits;
         };
         Tail tail()
         {
            Tail result;
            if (rest.empty())
               return result;
            switch (static_cast<std::uint8_t>(rest[0]))
            {
               case storedPartPlain:
                  result.failedEvents = rawPart().bytes;
                  break;
               case storedPartAbsent:
                  rest = rest.subspan(1);
                  // (00 there says that a part follows)
                  if (rest.empty())
                     refuse("it has bytes after its last part");
                  break;
               default:
                  // (anything else there is not a part of the row)
                  refuse("it has bytes after its last part");
            }
            if (rest.empty())
               return result;
            if (static_cast<std::uint8_t>(rest[0]) != storedPartPlain)
               refuse("it has bytes after its last part");
            result.deltaCommits = rawPart().bytes;
            end();
            return result;
         }
      };

      // The bytes of a part: the row's own, or `storage` once inflated
      std::span<const char> partBytes(const RawPart& part, std::vector<char>& storage)
      {
         if (part.kind != storedPartDeflate)
            return part.bytes;
         auto out = inflated(part.bytes, part.size);
         if (!out)
            refuse("a part does not decompress to the length it says");
         storage = std::move(*out);
         return storage;
      }

      // A part is taken only if its bytes are exactly its packing
      // (isExactPssz, L3 of doc/consensus/header-v2.md): the header, and
      // each list as it is inflated
      template <typename T>
      T unpackPart(std::span<const char> bytes, std::string_view what)
      {
         if (!isExactPssz<T>(bytes))
            refuse(what);
         return psio::from_pssz<T>(psio::trusted{bytes});
      }
   }  // namespace

   std::optional<std::vector<char>> inflatedStoredPart(std::span<const char> deflated,
                                                       std::size_t           size)
   {
      return inflated(deflated, size);
   }

   std::vector<char> toStored(const Block& block)
   {
      std::vector<char> out;
      putHead(out, block);
      putPartAsThisNodeDoes(out, psio::to_pssz(block.transactions));
      putPartAsThisNodeDoes(out, psio::to_pssz(block.subjectiveData));
      putProofs(out, block);
      return out;
   }

   std::vector<char> toStored(const Block& block, std::optional<int> level)
   {
      std::vector<char> out;
      putHead(out, block);
      putPart(out, psio::to_pssz(block.transactions), level);
      putPart(out, psio::to_pssz(block.subjectiveData), level);
      putProofs(out, block);
      return out;
   }

   namespace
   {
      void putHead(std::vector<char>& out, const PackedBlockParts& parts)
      {
         // `out` is empty. assign, not push_back: GCC 15 warns there (-Wfree-nonheap-object)
         out.assign(1, static_cast<char>(storedBlockForm));
         putLe32(out, parts.header.size());
         out.insert(out.end(), parts.header.begin(), parts.header.end());
         out.insert(out.end(), parts.proofHash.begin(), parts.proofHash.end());
      }

      // (as putProofs: the proofs, the record of failed events and the
      // commits as they are)
      void putProofs(std::vector<char>& out, const PackedBlockParts& parts)
      {
         if (parts.proofs)
            putPlain(out, *parts.proofs);
         else
            out.push_back(static_cast<char>(storedPartAbsent));
         if (parts.failedEvents)
            putPlain(out, *parts.failedEvents);
         else if (parts.deltaCommits)
            out.push_back(static_cast<char>(storedPartAbsent));
         if (parts.deltaCommits)
            putPlain(out, *parts.deltaCommits);
      }
   }  // namespace

   std::vector<char> storedFromPacked(std::span<const char> block)
   {
      const auto        parts = packedBlockParts(block);
      std::vector<char> out;
      putHead(out, parts);
      putPartAsThisNodeDoes(out, parts.transactions);
      putPartAsThisNodeDoes(out, parts.subjectiveData);
      putProofs(out, parts);
      return out;
   }

   std::vector<char> storedFromPacked(std::span<const char> block, std::optional<int> level)
   {
      const auto        parts = packedBlockParts(block);
      std::vector<char> out;
      if (!level)
         out.reserve(block.size() + 32);
      putHead(out, parts);
      putPart(out, parts.transactions, level);
      putPart(out, parts.subjectiveData, level);
      putProofs(out, parts);
      return out;
   }

   std::span<const char> storedHeaderBytes(std::span<const char> row)
   {
      return Reader{row}.header();
   }

   BlockHeader storedHeader(std::span<const char> row)
   {
      return unpackPart<BlockHeader>(storedHeaderBytes(row), "its header is not a header");
   }

   Checksum256 storedBlockId(std::span<const char> row)
   {
      auto header = storedHeaderBytes(row);
      if (!isExactPssz<BlockHeader>(header))
         refuse("its header is not a header");
      return packedHeaderBlockId(header);
   }

   std::array<StoredPart, 5> storedParts(std::span<const char> row)
   {
      Reader reader{row};
      reader.header();
      reader.take(32, "it ends in proofHash");
      std::array<StoredPart, 5> parts;
      for (int i = 0; i < 3; ++i)
      {
         auto raw = reader.rawPart();
         parts[i] = {raw.kind, raw.size};
      }
      auto tail = reader.tail();
      if (tail.failedEvents)
         parts[3] = {storedPartPlain, tail.failedEvents->size()};
      if (tail.deltaCommits)
         parts[4] = {storedPartPlain, tail.deltaCommits->size()};
      return parts;
   }

   std::optional<std::vector<char>> compressStored(std::span<const char> row)
   {
      Reader reader{row};
      reader.header();
      reader.take(32, "it ends in proofHash");
      std::vector<char> out(row.begin(), row.begin() + (row.size() - reader.rest.size()));
      for (int i = 0; i < 2; ++i)
      {
         auto before = reader.rest;
         auto part   = reader.rawPart();
         if (part.kind == storedPartPlain)
            putPartAsThisNodeDoes(out, part.bytes);
         else
            out.insert(out.end(), before.begin(),
                       before.begin() + (before.size() - reader.rest.size()));
      }
      // The proofs, the failed events and the commits, as they are, and
      // nothing after them
      auto before = reader.rest;
      reader.rawPart();
      reader.tail();
      out.insert(out.end(), before.begin(), before.end());
      if (out.size() < row.size())
         return out;
      return std::nullopt;
   }

   std::vector<char> storedWithoutProofs(std::span<const char> row)
   {
      Reader reader{row};
      reader.header();
      reader.take(32, "it ends in proofHash");
      reader.rawPart();
      reader.rawPart();
      auto kept = row.size() - reader.rest.size();
      reader.rawPart();
      // (the failed events and the commits stay: a node needs them to
      // execute the block)
      auto after = reader.rest;
      reader.tail();
      std::vector<char> out(row.begin(), row.begin() + kept);
      out.push_back(static_cast<char>(storedPartAbsent));
      out.insert(out.end(), after.begin(), after.end());
      return out;
   }

   Block fromStored(std::span<const char> row)
   {
      Reader reader{row};
      Block  block;
      block.header   = unpackPart<BlockHeader>(reader.header(), "its header is not a header");
      auto proofHash = reader.take(32, "it ends in proofHash");
      std::memcpy(block.proofHash.data(), proofHash.data(), 32);
      auto transactions = reader.rawPart();
      if (transactions.kind == storedPartAbsent)
         refuse("it has no transactions part");
      auto subjective = reader.rawPart();
      if (subjective.kind == storedPartAbsent)
         refuse("it has no subjective data part");
      auto proofs = reader.rawPart();
      auto tail   = reader.tail();
      if (tail.failedEvents)
         block.failedEvents.emplace(tail.failedEvents->begin(), tail.failedEvents->end());
      if (tail.deltaCommits)
      {
         block.deltaCommits = unpackPart<std::vector<DeltaCommit>>(
             *tail.deltaCommits, "its part of commits to delta sets is not a list of commits");
         if (block.deltaCommits->empty())
            refuse("its part of commits to delta sets is an empty list");
      }

      std::vector<char> storage;
      block.transactions = unpackPart<decltype(block.transactions)>(
          partBytes(transactions, storage), "its transactions part is not a list of transactions");
      block.subjectiveData = unpackPart<decltype(block.subjectiveData)>(
          partBytes(subjective, storage), "its subjective data part is not a list of lists");
      if (proofs.kind != storedPartAbsent)
         block.proofs = unpackPart<std::vector<std::vector<std::vector<char>>>>(
             partBytes(proofs, storage), "its proofs part is not a list of lists");
      if (block.subjectiveData.size() != block.transactions.size() ||
          (block.proofs && block.proofs->size() != block.transactions.size()))
         refuse("its parts differ in length");
      return block;
   }

   Block fromStoredWithin(std::span<const char> row, std::size_t limit)
   {
      std::size_t said = 0;
      for (const auto& part : storedParts(row))
         said += part.size;  // five numbers below 2^32 each
      if (said > limit)
         refuse("its parts say they are longer than a block may be");
      return fromStored(row);
   }
}  // namespace psibase
