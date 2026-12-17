// The byte forms of index requests against the vectors the Rust node writes
// from its own code (rust/node/psinode-native/INDEX-THREADS.md, "Vectors"):
// tests/data/index-bytes-vectors.txt and standard-open-vectors.txt.

#include <catch2/catch_all.hpp>

#include <psibase/KvMerkle.hpp>
#include <psibase/indexRequests.hpp>
#include <psio/key.hpp>
#include <psio/pssz.hpp>

#include <cstdint>
#include <fstream>
#include <limits>
#include <string>
#include <string_view>
#include <vector>

using namespace psibase;

namespace
{
   std::vector<char> unhex(std::string_view text)
   {
      std::vector<char> result;
      if (text == "-")
         return result;
      REQUIRE(text.size() % 2 == 0);
      auto digit = [](char c) -> unsigned
      { return c <= '9' ? c - '0' : (c | 0x20) - 'a' + 10; };
      for (std::size_t i = 0; i < text.size(); i += 2)
         result.push_back(static_cast<char>(digit(text[i]) << 4 | digit(text[i + 1])));
      return result;
   }
   // "none" is an absent value; "-" is a value of no bytes.
   std::optional<std::vector<char>> optionalBytes(std::string_view text)
   {
      if (text == "none")
         return std::nullopt;
      return unhex(text);
   }
   // A key as its bytes (to_key gives an array for a key of fixed size)
   std::vector<char> keyBytes(const auto& key)
   {
      auto packed = psio::to_key(key);
      return {packed.begin(), packed.end()};
   }
   Checksum256 checksum(std::string_view text)
   {
      auto        bytes = unhex(text);
      Checksum256 result;
      REQUIRE(bytes.size() == result.size());
      std::memcpy(result.data(), bytes.data(), result.size());
      return result;
   }
   std::vector<std::string> split(const std::string& line, char separator)
   {
      std::vector<std::string> fields;
      for (std::size_t begin = 0;;)
      {
         auto end = line.find(separator, begin);
         fields.push_back(line.substr(begin, end - begin));
         if (end == std::string::npos)
            return fields;
         begin = end + 1;
      }
   }
   // The lines of a vector file, each as its fields; `#` begins a comment.
   std::vector<std::vector<std::string>> lines(const char* file)
   {
      std::ifstream in{file};
      REQUIRE(in.good());
      std::vector<std::vector<std::string>> result;
      for (std::string line; std::getline(in, line);)
         if (!line.empty() && line[0] != '#')
            result.push_back(split(line, '\t'));
      return result;
   }
   std::vector<std::vector<std::string>> lines(std::string_view kind, std::size_t fields)
   {
      std::vector<std::vector<std::string>> result;
      for (auto& line : lines(PSIBASE_INDEX_BYTES_VECTORS))
         if (line[0] == kind)
         {
            REQUIRE(line.size() == fields);
            result.push_back(std::move(line));
         }
      return result;
   }
   std::uint64_t number(const std::string& text)
   {
      return std::stoull(text);
   }
   // A block's time as the file gives it: its count of seconds, which is
   // 32 unsigned bits. (A file written before issue 2581 has microseconds
   // here; those do not fit and stop the test, they are not cut down.)
   BlockTime blockTime(const std::string& seconds)
   {
      const auto count = number(seconds);
      REQUIRE(count <= std::numeric_limits<std::uint32_t>::max());
      return BlockTime{seconds32(static_cast<std::uint32_t>(count))};
   }

   // A set of events as the file names it: numbers and ranges first-last
   // or first-last/step, separated by commas; "-" is none.
   IndexRecord record(std::uint32_t count, const std::string& set)
   {
      IndexRecord result{count, std::vector<std::uint64_t>((count + 63) / 64)};
      if (set == "-")
         return result;
      for (const auto& part : split(set, ','))
      {
         auto          stepped = split(part, '/');
         auto          range   = split(stepped[0], '-');
         std::uint32_t first = number(range[0]), last = number(range.back());
         std::uint32_t step  = stepped.size() > 1 ? number(stepped[1]) : 1;
         for (auto event = first; event <= last; event += step)
            result.failed[event / 64] |= std::uint64_t{1} << (event % 64);
      }
      return result;
   }
}  // namespace

TEST_CASE("A block's record of failed events has one form")
{
   std::size_t count = 0;
   for (const auto& line : lines("record", 4))
   {
      INFO("record " << line[1] << " " << line[2]);
      const auto given  = record(number(line[1]), line[2]);
      const auto packed = packIndexRecord(given);
      if (line[3] == "none")
      {
         CHECK(!packed);
      }
      else
      {
         REQUIRE(packed);
         CHECK(*packed == unhex(line[3]));
         // and it expands to what was packed
         CHECK(unpackIndexRecord(*packed) == given);
      }
      ++count;
   }
   CHECK(count == 29);

   count = 0;
   for (const auto& line : lines("record-refused", 2))
   {
      INFO("record-refused " << line[1]);
      CHECK(!unpackIndexRecord(unhex(line[1])));
      ++count;
   }
   CHECK(count == 15);
}

TEST_CASE("The table of failed events: keys and rows")
{
   std::size_t count = 0;
   for (const auto& line : lines("failed-key", 4))
   {
      CHECK(keyBytes(failedIndexEventKey(number(line[1]), number(line[2]))) == unhex(line[3]));
      ++count;
   }
   CHECK(count == 4);
   // The table's prefix is where every key of it begins: account 0 (which
   // no service has), table 0, index 0.
   CHECK(keyBytes(failedIndexEventPrefix()) == std::vector<char>(11, 0));

   count = 0;
   for (const auto& line : lines("failed-row", 10))
   {
      FailedIndexEventRow row{.blockNum  = static_cast<BlockNum>(number(line[1])),
                              .blockTime = blockTime(line[2]),
                              .eventNum  = static_cast<std::uint32_t>(number(line[3])),
                              .service   = AccountNumber{number(line[4])},
                              .emitter   = AccountNumber{number(line[5])},
                              .key       = unhex(line[6]),
                              .value     = optionalBytes(line[7]),
                              .gas       = number(line[8])};
      const auto bytes = unhex(line[9]);
      CHECK(psio::to_pssz(row) == bytes);
      REQUIRE(psio::validate_strict<FailedIndexEventRow>(psio::pssz{}, bytes).ok());
      CHECK(psio::from_pssz<FailedIndexEventRow>(psio::trusted{bytes}) == row);

      // Erased strictly more than an hour of block time after its block
      CHECK(!row.isErased(row.blockTime));
      CHECK(!row.isErased(blockTimeFrom(row.blockTime + Seconds{failedIndexEventLifetime})));
      CHECK(row.isErased(blockTimeFrom(row.blockTime + Seconds{failedIndexEventLifetime + 1})));
      // A row of a block later than now (never so on a chain) is not
      // erased: the difference is signed
      CHECK(!row.isErased(BlockTime{}));
      ++count;
   }
   CHECK(count == 5);
}

TEST_CASE("The settings of index requests are a native row of their own")
{
   const auto keys = lines("index-config-key", 2);
   REQUIRE(keys.size() == 1);
   const auto key = unhex(keys[0][1]);
   CHECK(keyBytes(indexConfigKey()) == key);
   CHECK(indexConfigTable == 24);

   std::size_t count = 0;
   for (const auto& line : lines("index-config", 5))
   {
      IndexConfigRow row{
          .maxCannotFailEventsPerTransaction = static_cast<std::uint32_t>(number(line[1])),
          .maxCannotFailEventsPerBlock       = static_cast<std::uint32_t>(number(line[2])),
          .eventRootService                  = AccountNumber{number(line[3])}};
      const auto bytes = unhex(line[4]);
      CHECK(psio::to_pssz(row) == bytes);
      CHECK(bytes.size() == 16);
      CHECK(!indexConfigRowRefusal(key, bytes));
      // The first line is the row a chain without one is taken to have.
      if (count == 0)
         CHECK(row == IndexConfigRow{});
      ++count;
   }
   CHECK(count == 4);

   // What a write is refused for, whoever writes
   const auto row = psio::to_pssz(IndexConfigRow{});
   CHECK(indexConfigRowRefusal(key, std::span{row}.first(12)) ==
         "IndexConfigRow has invalid format");
   auto longer = row;
   longer.push_back(0);
   CHECK(indexConfigRowRefusal(key, longer) == "IndexConfigRow has invalid format");
   CHECK(indexConfigRowRefusal(std::vector<char>{0, 24, 0, 0}, row) ==
         "IndexConfigRow has incorrect key");
   CHECK(!indexConfigRowRefusal(
       key, psio::to_pssz(IndexConfigRow{.maxCannotFailEventsPerBlock = maxBlockIndexEvents})));
   CHECK(indexConfigRowRefusal(
             key,
             psio::to_pssz(IndexConfigRow{.maxCannotFailEventsPerBlock = maxBlockIndexEvents + 1})) ==
         "maxCannotFailEventsPerBlock is more than the index requests a block may hold");

   // The flag of an index service that cannot fail. What the node does
   // with it is in IndexRefusalTests.cpp.
   CHECK(CodeRow::indexCannotFail == 1 << 4);
}

TEST_CASE("The root of an events database")
{
   std::size_t count = 0;
   for (const auto& line : lines("events-root", 3))
   {
      KvMerkle merkle;
      if (line[1] != "-")
         for (const auto& row : split(line[1], ','))
         {
            auto       parts = split(row, '=');
            const auto key = unhex(parts.at(0)), value = unhex(parts.at(1));
            merkle.push(KvMerkle::Item{key, value});
         }
      CHECK(std::move(merkle).root() == checksum(line[2]));
      ++count;
   }
   CHECK(count == 4);

   // The checksum's member eventsRoots (state-checksum lines) is tested
   // where the member is computed.
}

TEST_CASE("The actions the node gives an index service")
{
   std::size_t count = 0;
   for (const auto& line : lines("method", 3))
   {
      CHECK(MethodNumber{line[1]}.value == number(line[2]));
      ++count;
   }
   CHECK(count == 2);
   CHECK(indexMethod == MethodNumber{"index"});
   CHECK(endBlockMethod == MethodNumber{"endBlock"});

   count = 0;
   for (const auto& line : lines("index-action", 11))
   {
      IndexArgs args{.emitter   = AccountNumber{number(line[2])},
                     .key       = unhex(line[3]),
                     .value     = optionalBytes(line[4]),
                     .eventNum  = static_cast<std::uint32_t>(number(line[5])),
                     .gas       = number(line[6]),
                     .blockNum  = static_cast<BlockNum>(number(line[7])),
                     .blockTime = blockTime(line[8])};
      const auto action = indexAction(AccountNumber{number(line[1])}, args);
      CHECK(action.sender == AccountNumber{});
      CHECK(action.rawData == unhex(line[10]));
      CHECK(psio::to_pssz(action) == unhex(line[9]));
      ++count;
   }
   CHECK(count == 4);

   count = 0;
   for (const auto& line : lines("end-block-action", 6))
   {
      const auto action = endBlockAction(
          AccountNumber{number(line[1])},
          EndBlockArgs{static_cast<BlockNum>(number(line[2])), blockTime(line[3])});
      CHECK(action.rawData == unhex(line[5]));
      CHECK(psio::to_pssz(action) == unhex(line[4]));
      ++count;
   }
   CHECK(count == 2);
}

TEST_CASE("The standard open of an index service follows the rule of db::open")
{
   std::size_t count = 0;
   for (const auto& line : lines(PSIBASE_STANDARD_OPEN_VECTORS))
   {
      REQUIRE(line.size() == 4);
      INFO(line[0] << " " << line[1] << " " << line[2]);
      const auto refusal = standardOpenRefusal(AccountNumber{number(line[0])}, unhex(line[1]),
                                               static_cast<std::uint32_t>(number(line[2])));
      REQUIRE((line[3] == "allowed" || line[3] == "refused"));
      CHECK(!refusal == (line[3] == "allowed"));
      ++count;
   }
   CHECK(count == 25);
}
