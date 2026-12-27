// The zip reader (psibase/zip.hpp) on archives made here byte by byte, so that each case names
// exactly which records its archive ends with:
//
//    [entries] [central directory] [zip64 end record] [zip64 locator] [end record]
//
// The two zip64 records are there when a value does not fit the end record: more than 65535
// files, or a central directory whose size or offset needs more than 32 bits. The end record
// then holds 0xffff or 0xffffffff in that field, which says "read it from the zip64 record".
//
// Built for wasm too (psibase-common-tests under the build's tester). There a refusal ends the
// program instead of throwing, so the lines that expect one are the native build's alone
// (#ifndef COMPILING_WASM).

#include <psibase/zip.hpp>

#include <catch2/catch_all.hpp>

#include <cstdint>
#include <span>
#include <string>
#include <string_view>
#include <utility>
#include <vector>

namespace
{
   void put(std::string& out, std::uint64_t value, int bytes)
   {
      for (int i = 0; i < bytes; ++i)
         out.push_back(static_cast<char>(value >> (8 * i)));
   }

   std::uint32_t crc32(std::string_view data)
   {
      std::uint32_t crc = 0xffffffffu;
      for (unsigned char c : data)
      {
         crc ^= c;
         for (int i = 0; i < 8; ++i)
            crc = (crc >> 1) ^ (0xedb88320u & (0u - (crc & 1u)));
      }
      return ~crc;
   }

   // The entries and the central directory of an archive, and what its end has to say of them
   struct Body
   {
      std::string   bytes;
      std::uint64_t count    = 0;
      std::uint64_t cdOffset = 0;
      std::uint64_t cdSize   = 0;
   };

   using Files = std::vector<std::pair<std::string, std::string>>;

   Body body(const Files& files)
   {
      Body        result;
      std::string cd;
      for (const auto& [name, data] : files)
      {
         auto offset = result.bytes.size();
         auto crc    = crc32(data);
         put(result.bytes, 0x04034b50, 4);  // local file header
         put(result.bytes, 20, 2);          // version needed to extract
         put(result.bytes, 0, 2);           // flags
         put(result.bytes, 0, 2);           // method: stored
         put(result.bytes, 0, 2);           // time
         put(result.bytes, 0x21, 2);        // date: 1980-01-01
         put(result.bytes, crc, 4);
         put(result.bytes, data.size(), 4);  // compressed size
         put(result.bytes, data.size(), 4);  // uncompressed size
         put(result.bytes, name.size(), 2);
         put(result.bytes, 0, 2);  // extra field length
         result.bytes += name;
         result.bytes += data;

         put(cd, 0x02014b50, 4);  // central directory file header
         put(cd, 45, 2);          // version made by
         put(cd, 20, 2);          // version needed to extract
         put(cd, 0, 2);           // flags
         put(cd, 0, 2);           // method: stored
         put(cd, 0, 2);           // time
         put(cd, 0x21, 2);        // date
         put(cd, crc, 4);
         put(cd, data.size(), 4);  // compressed size
         put(cd, data.size(), 4);  // uncompressed size
         put(cd, name.size(), 2);
         put(cd, 0, 2);       // extra field length
         put(cd, 0, 2);       // comment length
         put(cd, 0, 2);       // disk number start
         put(cd, 0, 2);       // internal attributes
         put(cd, 0, 4);       // external attributes
         put(cd, offset, 4);  // offset of the local header
         cd += name;
      }
      result.count    = files.size();
      result.cdOffset = result.bytes.size();
      result.cdSize   = cd.size();
      result.bytes += cd;
      return result;
   }

   // sector: a zip64 extensible data sector, which the size of the record counts
   std::string zip64EndRecord(const Body& b, std::string_view sector = {})
   {
      std::string out;
      put(out, 0x06064b50, 4);
      put(out, 44 + sector.size(), 8);  // size of the rest of the record
      put(out, 45, 2);                  // version made by
      put(out, 45, 2);                  // version needed to extract
      put(out, 0, 4);                   // number of this disk
      put(out, 0, 4);                   // disk where the central directory starts
      put(out, b.count, 8);             // entries on this disk
      put(out, b.count, 8);             // entries in all
      put(out, b.cdSize, 8);
      put(out, b.cdOffset, 8);
      out += sector;
      return out;
   }

   std::string zip64Locator(std::uint64_t zip64EndRecordOffset)
   {
      std::string out;
      put(out, 0x07064b50, 4);
      put(out, 0, 4);  // disk of the zip64 end record
      put(out, zip64EndRecordOffset, 8);
      put(out, 1, 4);  // number of disks
      return out;
   }

   std::string endRecord(std::uint16_t count, std::uint32_t cdSize, std::uint32_t cdOffset)
   {
      std::string out;
      put(out, 0x06054b50, 4);
      put(out, 0, 2);      // number of this disk
      put(out, 0, 2);      // disk where the central directory starts
      put(out, count, 2);  // entries on this disk
      put(out, count, 2);  // entries in all
      put(out, cdSize, 4);
      put(out, cdOffset, 4);
      put(out, 0, 2);  // comment length
      return out;
   }

   constexpr std::uint16_t inZip64Record16 = 0xffff;
   constexpr std::uint32_t inZip64Record32 = 0xffffffffu;

   std::string plainArchive(const Files& files)
   {
      auto b = body(files);
      return b.bytes + endRecord(b.count, b.cdSize, b.cdOffset);
   }

   // An archive with the two zip64 records. count, cdSize and cdOffset are what the end record
   // holds: the true value, or "read it from the zip64 record".
   std::string zip64Archive(const Body&      b,
                            std::uint16_t    count,
                            std::uint32_t    cdSize,
                            std::uint32_t    cdOffset,
                            std::string_view sector        = {},
                            std::string_view beforeLocator = {})
   {
      auto out = b.bytes;
      auto at  = out.size();
      out += zip64EndRecord(b, sector);
      out += beforeLocator;
      out += zip64Locator(at);
      out += endRecord(count, cdSize, cdOffset);
      return out;
   }

   // "name=contents;" of every entry, in the order of the central directory
   std::string listing(const std::string& archive)
   {
      psibase::zip::ZipReader reader{std::span<const char>{archive.data(), archive.size()}};
      auto                    iter = reader.centralDirectory();
      std::string             out;
      while (iter.hasNext())
      {
         auto header = iter.next();
         auto data   = reader.getEntry(header).read();
         out += std::string(header.filename) + "=" + std::string(data.begin(), data.end()) + ";";
      }
      return out;
   }

   const Files       twoFiles        = {{"a.txt", "hello"}, {"dir/b.txt", "zip64\n"}};
   const std::string twoFilesListing = "a.txt=hello;dir/b.txt=zip64\n;";
}  // namespace

TEST_CASE("zip: an archive without zip64 records", "[zip]")
{
   CHECK(listing(plainArchive(twoFiles)) == twoFilesListing);
   CHECK(listing(plainArchive({})) == "");
}

TEST_CASE("zip: the zip64 end record is read where the end record says so", "[zip][zip64]")
{
   auto b = body(twoFiles);
   SECTION("the count, the size and the offset of the central directory")
   {
      CHECK(listing(zip64Archive(b, inZip64Record16, inZip64Record32, inZip64Record32)) ==
            twoFilesListing);
   }
   SECTION("the count alone")
   {
      CHECK(listing(zip64Archive(b, inZip64Record16, b.cdSize, b.cdOffset)) == twoFilesListing);
   }
   SECTION("the offset alone")
   {
      CHECK(listing(zip64Archive(b, b.count, b.cdSize, inZip64Record32)) == twoFilesListing);
   }
   SECTION("nothing: the end record holds every value itself")
   {
      CHECK(listing(zip64Archive(b, b.count, b.cdSize, b.cdOffset)) == twoFilesListing);
   }
   SECTION("a zip64 record with an extensible data sector")
   {
      CHECK(listing(zip64Archive(b, inZip64Record16, inZip64Record32, inZip64Record32,
                                 std::string(12, '\x5a'))) == twoFilesListing);
   }
}

TEST_CASE("zip: an archive of more than 65535 files", "[zip][zip64]")
{
   // The end record cannot hold this count, and holds 0xffff. A reader that goes by the end
   // record alone lists 65535 files and says nothing of the rest.
   const std::size_t count = 65537;
   Files             files;
   for (std::size_t i = 0; i < count; ++i)
      files.push_back({"f/" + std::to_string(i), i % 1000 == 0 ? std::to_string(i) : ""});
   auto b       = body(files);
   auto archive = zip64Archive(b, inZip64Record16, b.cdSize, b.cdOffset);

   psibase::zip::ZipReader reader{std::span<const char>{archive.data(), archive.size()}};
   auto                    iter = reader.centralDirectory();
   std::size_t             seen = 0;
   bool                    same = true;
   while (iter.hasNext())
   {
      auto header = iter.next();
      auto data   = reader.getEntry(header).read();
      same        = same && seen < count && header.filename == files[seen].first &&
             std::string_view(data.data(), data.size()) == files[seen].second;
      ++seen;
   }
   CHECK(seen == count);
   CHECK(same);
}

TEST_CASE("zip: a zip64 end record that is not where its locator says is refused", "[zip][zip64]")
{
   auto b = body(twoFiles);
#ifndef COMPILING_WASM
   SECTION("bytes between the zip64 record and its locator")
   {
      // The record is not taken, and the end record alone does not say where the central
      // directory is.
      CHECK_THROWS(listing(zip64Archive(b, inZip64Record16, inZip64Record32, inZip64Record32, {},
                                        std::string(4, '\0'))));
   }
#endif
   SECTION("a locator that points behind itself")
   {
      auto        at      = b.bytes.size();
      std::string archive = b.bytes + zip64EndRecord(b);
      archive += zip64Locator(archive.size() + 1);
      archive += endRecord(inZip64Record16, inZip64Record32, inZip64Record32);
#ifndef COMPILING_WASM
      CHECK_THROWS(listing(archive));
#endif
      // and the same bytes with the locator pointing at the record are an archive
      archive = b.bytes + zip64EndRecord(b) + zip64Locator(at) +
                endRecord(inZip64Record16, inZip64Record32, inZip64Record32);
      CHECK(listing(archive) == twoFilesListing);
   }
}
