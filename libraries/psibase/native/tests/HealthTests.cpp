// The health record, ring, range and frames (gofractally/psibase#2396)
// against the example files of doc/node-files/vectors/health/, which the
// Rust node writes (rust/node/psinode-native/tests/health_vectors.rs). This
// is the proof that the two nodes agree: it fails if a field offset, the
// check, a rule of the record or a rule of the reduction differs.

#include <psibase/ActivityLog.hpp>
#include <psibase/HealthCounters.hpp>
#include <psibase/HealthRecord.hpp>
#include <psibase/HealthReduce.hpp>
#include <psibase/HealthRing.hpp>
#include <psibase/HealthSample.hpp>
#include <psibase/HealthSampler.hpp>

#include <catch2/catch_test_macros.hpp>
#include <rapidjson/document.h>

#include <unistd.h>
#include <algorithm>
#include <atomic>
#include <cerrno>
#include <chrono>
#include <cstring>
#include <fstream>
#include <map>
#include <mutex>
#include <thread>
#include <sstream>
#include <string>
#include <vector>

#include "TempDirectory.hpp"

using namespace psibase::health;

namespace
{
   // The second of slot 0 of the small ring: a multiple of 16
   constexpr std::uint64_t base = 1'800'000'000;

   std::filesystem::path vectors(const char* name)
   {
      return std::filesystem::path(PSIBASE_HEALTH_VECTORS) / name;
   }
   std::vector<std::uint8_t> readFile(const std::filesystem::path& path)
   {
      std::ifstream in(path, std::ios::binary);
      REQUIRE(in);
      std::stringstream s;
      s << in.rdbuf();
      auto text = s.str();
      return {text.begin(), text.end()};
   }
   void writeFile(const std::filesystem::path& path, std::span<const std::uint8_t> bytes)
   {
      std::ofstream out(path, std::ios::binary | std::ios::trunc);
      out.write(reinterpret_cast<const char*>(bytes.data()),
                static_cast<std::streamsize>(bytes.size()));
      REQUIRE(out);
   }
   rapidjson::Document readJson(const char* name)
   {
      auto                bytes = readFile(vectors(name));
      rapidjson::Document doc;
      doc.Parse(reinterpret_cast<const char*>(bytes.data()), bytes.size());
      REQUIRE(!doc.HasParseError());
      return doc;
   }
   std::vector<std::uint8_t> unhex(std::string_view text)
   {
      auto digit = [](char c) { return c <= '9' ? c - '0' : c - 'a' + 10; };
      std::vector<std::uint8_t> result;
      for (std::size_t i = 0; i + 1 < text.size(); i += 2)
         result.push_back(static_cast<std::uint8_t>(digit(text[i]) * 16 + digit(text[i + 1])));
      return result;
   }
   std::vector<std::uint8_t> unhex(const rapidjson::Value& v)
   {
      return unhex(std::string_view{v.GetString(), v.GetStringLength()});
   }
   std::vector<std::uint8_t> bytesOf(const std::vector<char>& v)
   {
      return {v.begin(), v.end()};
   }
   RecordBytes recordAt(std::span<const std::uint8_t> file, std::size_t slot)
   {
      RecordBytes result;
      std::memcpy(result.data(), file.data() + Ring::headerSize + slot * recordSize, recordSize);
      return result;
   }
   std::string_view ruleName(Rule rule)
   {
      switch (rule)
      {
         case Rule::time:
            return "Time";
         case Rule::check:
            return "Check";
         case Rule::stat:
            return "Stat";
         case Rule::firstLast:
            return "FirstLast";
         case Rule::flags:
            return "Flags";
         case Rule::last:
            return "Last";
         case Rule::zero:
            return "Zero";
      }
      return "";
   }
   // Each field's name and value as the struct holds it
   std::map<std::string_view, std::uint64_t> values(const Record& record)
   {
      std::map<std::string_view, std::uint64_t> result;
#define VALUE(offset, name, type, rule) result[#name] = record.name;
      PSIBASE_HEALTH_FIELDS(VALUE)
#undef VALUE
      return result;
   }

   // The node's totals after `step` seconds of a made-up run, as the Rust
   // test makes them (health_vectors.rs, `sample`)
   Sample sample(std::uint64_t step)
   {
      Sample s;
      auto   step32 = static_cast<std::uint32_t>(step);
      s.node        = NodeTotals{
                 .hasChain            = step != 0,
                 .headBlock           = step == 0 ? 0 : 4000 + step32,
                 .headBlockTime       = step == 0 ? 0 : static_cast<std::uint32_t>(base + step - 1),
                 .irreversibleBlock   = step == 0 ? 0 : 3998 + step32,
                 .blocksApplied       = 4000 + step,
                 .transactionsApplied = 9000 + step * 5 + step % 3,
                 .worstBlockUs        = 800 + (step32 * 137) % 500,
                 .worstBlockNumber    = 4000 + step32,
                 .largestBlockBytes   = 2000 + (step32 * 911) % 3000,
                 .peers               = 2 + (step32 / 6),
                 .websockets          = 1 + (step32 % 3),
      };
      s.http = HttpTotals{
          .connections   = 10 + step % 4,
          .requests      = 50'000 + step * 120 + (step * 7) % 11,
          .requestTimeUs = 9'000'000 + step * 43'000 + (step * 13) % 17,
      };
      s.process.memory          = std::array<std::uint64_t, 6>{(std::uint64_t{300} << 20) + step * 4096,
                                                               std::uint64_t{10} << 20,
                                                               (std::uint64_t{2} << 20) + step * 16384,
                                                               (std::uint64_t{64} << 20) + (step % 2) * 65536,
                                                               (std::uint64_t{48} << 20) + step * 1024,
                                                               (std::uint64_t{350} << 20) - step * 8192};
      s.process.cpuUserUs       = 70'000'000 + step * 310'000 + step % 5;
      s.process.cpuSystemUs     = 8'000'000 + step * 41'000;
      s.process.threads         = 35;
      s.process.majorPageFaults = 500 + step / 4;
      s.process.io              = std::pair{(std::uint64_t{7} << 30) + step * 8192,
                                            (std::uint64_t{9} << 30) + step * 262'144};
      s.machine.volume    = std::pair{std::uint64_t{1} << 40, (std::uint64_t{600} << 30) - step * 262'144};
      s.machine.memoryMib = std::pair{std::uint32_t{131'072}, 62'000 - step32 * 3};
      s.machine.loadX100  = static_cast<std::uint16_t>(310 + step * 2);
      s.machine.cpus      = 18;
      StoreTotals store;
      store.storeSize               = std::uint64_t{9 * 32} << 20;
      store.storeLimit              = std::uint64_t{64} << 30;
      store.limitKind               = 1;
      store.cannotGrow              = false;
      store.compactor               = step % 8 != 6;
      store.priorShutdown           = 1;
      store.sessions                = 7 + (step32 % 2);
      store.recycledQueue           = step32 % 3;
      store.segments                = 9;
      store.segmentsFree            = 2;
      store.segmentsActive          = 2;
      store.segmentsReadOnly        = 4 - (step32 % 2);
      store.segmentsPending         = step32 % 2;
      store.segmentsQueued          = 0;
      store.segmentsPinned          = 0;
      store.segmentsCompactable     = 1 + (step32 % 2);
      store.reclaimable             = (std::uint64_t{40} << 20) + step * 100'000;
      store.oldestReaderLag         = step32 % 4;
      store.compactorHeartbeatAgeMs = 3 + step * 2;
      store.controlBlockZones       = 1;
      store.cacheDifficulty         = 0xffc0'0000'0000'0000u;
      store.bytesWritten            = (std::uint64_t{5} << 30) + step * 300'000;
      // the compactor copies in every other second, and between steps 11
      // and 12 more than a u32 holds (that record saturates)
      store.compactorBytesCopied = (std::uint64_t{3} << 30) + (step / 2) * 1'500'000 +
                                   (step / 12) * (std::uint64_t{5} << 32);
      store.mlockFailures           = 0;
      for (std::uint64_t kind = 0; kind < operations; ++kind)
         store.operationCounts[kind] = 1'000'000 + step * (kind * 3 + 1) + (step * step) % (kind + 2);
      s.store = store;
      return s;
   }

   // The small ring as this node's recorder writes it from those samples
   // (health_vectors.rs, `slots` and `ring_bytes`)
   std::vector<std::uint8_t> ringBytes()
   {
      std::vector<std::optional<RecordBytes>> slots(16);
      // An earlier run wrote second base - 2, which is slot 14
      Recorder earlier;
      for (std::uint64_t step = 0; step < 3; ++step)
      {
         auto record = earlier.record(base - 4 + step, sample(900 + step), false);
         if (step == 2)
            slots[14] = record.encode();
      }
      // This run: seconds base + 1 to base + 13
      Recorder recorder;
      for (std::uint64_t step = 1; step <= 13; ++step)
      {
         // step 1 is taken before the chain has a head block
         auto totals = sample(step == 1 ? 0 : step);
         // the sampler missed second 5
         if (step == 5)
            continue;
         // off during second 9; on again for second 10
         if (step == 9)
         {
            recorder.turnedOff();
            continue;
         }
         auto bytes = recorder.record(base + step, totals, step == 11).encode();
         // one byte changed after the check was computed
         if (step == 7)
            bytes[100] ^= 0x10;
         slots[(base + step) % 16] = bytes;
      }
      auto                      header = Ring::header(Ring::testCapacity, base - 100);
      std::vector<std::uint8_t> file(header.begin(), header.end());
      for (const auto& slot : slots)
      {
         RecordBytes bytes = slot ? *slot : RecordBytes{};
         file.insert(file.end(), bytes.begin(), bytes.end());
      }
      return file;
   }
}  // namespace

TEST_CASE("health: the table covers the record without gaps or overlaps")
{
   std::size_t at = 0;
   for (const auto& field : fields)
   {
      INFO(field.name);
      CHECK(field.offset == at);
      CHECK((field.size == 1 || field.size == 2 || field.size == 4 || field.size == 8));
      CHECK(field.offset % field.size == 0);
      at += field.size;
   }
   CHECK(at == 356);
   std::size_t ops = 0;
   for (const auto& field : fields)
      ops += field.offset >= operationsOffset;
   CHECK(ops == operations);
   Record r;
   for (std::size_t kind = 0; kind < operations; ++kind)
      operation(r, kind) = static_cast<std::uint32_t>(1000 + kind);
   auto bytes = r.encode();
   for (std::size_t kind = 0; kind < operations; ++kind)
      CHECK(readLe(bytes, operationsOffset + 4 * kind, 4) == 1000 + kind);
}

TEST_CASE("health: a record round trips and every field lands at its offset")
{
   Record        record;
   std::uint64_t i = 0;
   auto          valueOf = [](std::uint64_t i, std::size_t size)
   {
      // a value with a different byte in every position of the field
      return (0x0807'0605'0403'0201u * (i + 1)) & (~std::uint64_t{0} >> (64 - 8 * size));
   };
#define SET(offset, name, type, rule) record.name = static_cast<type>(valueOf(i++, sizeof(type)));
   PSIBASE_HEALTH_FIELDS(SET)
#undef SET
   auto bytes = record.encode();
   for (i = 0; i < fieldCount; ++i)
   {
      const auto& field    = fields[i];
      auto        expected = field.rule == Rule::zero    ? 0
                             : field.rule == Rule::check ? checkOf(bytes)
                                                         : valueOf(i, field.size);
      INFO(field.name);
      CHECK(readLe(bytes, field.offset, field.size) == expected);
   }
   for (std::size_t at = 356; at < recordSize; ++at)
      CHECK(bytes[at] == 0);
   CHECK(isValid(bytes));
   auto back = Record::decode(bytes);
   CHECK(back.encode() == bytes);
   CHECK(back.time == record.time);
   CHECK(back.op_tree_remove_range_counted == record.op_tree_remove_range_counted);
}

TEST_CASE("health: the check is the byte sum modulo 65536")
{
   RecordBytes bytes = {};
   CHECK(checkOf(bytes) == 0);
   CHECK(!isValid(bytes));  // time 0 is an empty slot
   bytes.fill(0xff);
   // 382 bytes of 255 = 97410 = 65536 + 31874; the check's own bytes do not count
   CHECK(checkOf(bytes) == 31874);
   bytes[checkOffset]     = 0;
   bytes[checkOffset + 1] = 0;
   CHECK(checkOf(bytes) == 31874);
   CHECK(!isValid(bytes));
   writeLe(bytes, checkOffset, 2, 31874);
   CHECK(isValid(bytes));
   // one changed byte anywhere else is seen
   bytes[200] ^= 1;
   CHECK(!isValid(bytes));
}

TEST_CASE("health vectors: records.json and ring-small.bin")
{
   auto file = readFile(vectors("ring-small.bin"));
   REQUIRE(file.size() == Ring::headerSize + 16 * recordSize);
   std::uint32_t headerCapacity = 0;
   CHECK(Ring::headerFault(std::span{file}.first(Ring::headerSize), headerCapacity) == nullptr);
   CHECK(headerCapacity == 16);
   CHECK(file[32] == 1);
   auto header = Ring::header(Ring::testCapacity, base - 100);
   CHECK(std::equal(header.begin(), header.end(), file.begin()));

   auto records = readJson("records.json");
   CHECK(records["capacity"].GetUint() == Ring::testCapacity);
   CHECK(unhex(records["headerHex"]) ==
         std::vector<std::uint8_t>(file.begin(), file.begin() + 40));

   // The layout the file gives is this node's table
   const auto& layout = records["layout"];
   REQUIRE(layout.Size() == fieldCount);
   for (std::size_t i = 0; i < fieldCount; ++i)
   {
      INFO(fields[i].name);
      CHECK(std::string_view(layout[i]["name"].GetString()) == fields[i].name);
      CHECK(layout[i]["offset"].GetUint() == fields[i].offset);
      CHECK(layout[i]["size"].GetUint() == fields[i].size);
      CHECK(std::string_view(layout[i]["reduce"].GetString()) == ruleName(fields[i].rule));
   }

   // The file as a node opens it
   TempDirectory dir;
   auto                   path = dir.path / "ring-small.bin";
   writeFile(path, file);
   Ring::OpenResult opened;
   Ring             ring(path, Ring::testCapacity, 0, &opened);
   CHECK(opened.what == Ring::Opened::existing);
   CHECK(ring.created() == base - 100);

   const auto& slots = records["slots"];
   REQUIRE(slots.Size() == 16);
   bool seenEmpty = false, seenWrongCheck = false, seenFirst = false, seenClockBack = false;
   for (std::uint32_t slot = 0; slot < 16; ++slot)
   {
      INFO("slot " << slot);
      const auto& entry = slots[slot];
      auto        bytes = recordAt(file, slot);
      CHECK(unhex(entry["hex"]) == std::vector<std::uint8_t>(bytes.begin(), bytes.end()));
      CHECK(ring.readSlot(slot) == bytes);
      // the check
      CHECK(entry["checkComputed"].GetUint() == checkOf(bytes));
      CHECK(entry["checkStored"].GetUint() == readLe(bytes, checkOffset, 2));
      // decode: every field, through the struct and through the table
      auto decoded = Record::decode(bytes);
      auto byName  = values(decoded);
      CHECK(byName.size() == fieldCount);
      for (const auto& field : fields)
      {
         INFO(field.name);
         auto expected = entry["fields"][std::string(field.name).c_str()].GetUint64();
         CHECK(byName.at(field.name) == expected);
         CHECK(readLe(bytes, field.offset, field.size) == expected);
      }
      // re-encode: the same bytes, the check being the right one
      auto again = decoded.encode();
      auto fixed = bytes;
      writeLe(fixed, checkOffset, 2, checkOf(bytes));
      CHECK(again == fixed);
      bool checkOk = entry["checkStored"].GetUint() == entry["checkComputed"].GetUint();
      CHECK((again == bytes) == checkOk);
      // whether the slot holds the record of its second
      auto second   = base + slot;
      bool isRecord = entry["isRecordOfSecond"].GetBool();
      CHECK(entry["second"].GetUint64() == second);
      CHECK((timeOf(bytes) == second && isValid(bytes)) == isRecord);
      CHECK(ring.read(second).has_value() == isRecord);
      seenEmpty |= decoded.time == 0;
      seenWrongCheck |= decoded.time != 0 && !checkOk;
      seenFirst |= isRecord && (decoded.flags & flags::first);
      seenClockBack |= isRecord && (decoded.flags & flags::clockBack);
   }
   CHECK(seenEmpty);
   CHECK(seenWrongCheck);
   CHECK(seenFirst);
   CHECK(seenClockBack);
}

TEST_CASE("health vectors: this node's recorder writes ring-small.bin from the same samples")
{
   auto file = readFile(vectors("ring-small.bin"));
   auto mine = ringBytes();
   REQUIRE(mine.size() == file.size());
   for (std::size_t slot = 0; slot < 16; ++slot)
   {
      INFO("slot " << slot);
      auto theirs = recordAt(file, slot);
      auto ours   = recordAt(mine, slot);
      if (theirs != ours)
      {
         auto a = Record::decode(theirs), b = Record::decode(ours);
         auto va = values(a), vb = values(b);
         for (const auto& field : fields)
         {
            INFO(field.name);
            CHECK(va.at(field.name) == vb.at(field.name));
         }
      }
      CHECK(theirs == ours);
   }
   CHECK(mine == file);
}

TEST_CASE("health vectors: range.json")
{
   auto                   file = readFile(vectors("ring-small.bin"));
   TempDirectory dir;
   auto                   path = dir.path / "ring-small.bin";
   writeFile(path, file);
   Ring ring(path, Ring::testCapacity, 0);

   auto        range = readJson("range.json");
   const auto& cases = range["cases"];
   REQUIRE(cases.Size() >= 6);
   for (const auto& c : cases.GetArray())
   {
      INFO(c["note"].GetString());
      RangePlan plan;
      REQUIRE(planRange(c["from"].GetUint64(), c["to"].GetUint64(), c["points"].GetUint64(),
                        ring.capacity(), plan) == nullptr);
      CHECK(plan.start == c["start"].GetUint64());
      CHECK(plan.length == c["bucketSeconds"].GetUint());
      CHECK(plan.buckets == c["buckets"].GetUint());
      // the same through the query, as the route reads it
      RangePlan fromQuery;
      auto      query = "from=" + std::to_string(c["from"].GetUint64()) +
                   "&to=" + std::to_string(c["to"].GetUint64()) +
                   "&points=" + std::to_string(c["points"].GetUint64());
      CHECK(parseRangeQuery(query, ring.capacity(), fromQuery) == "");
      CHECK(fromQuery == plan);

      auto answer   = bytesOf(psibase::health::range(ring, plan));
      auto expected = unhex(c["answerHex"]);
      REQUIRE(answer.size() == rangeHeaderSize + plan.buckets * bucketSize);
      CHECK(answer == expected);
      for (std::uint32_t i = 0; i < plan.buckets; ++i)
      {
         auto at = rangeHeaderSize + i * bucketSize;
         CHECK(readLe(answer, at, 4) == c["recordsPerBucket"][i].GetUint());
      }
   }
   for (const auto& refused : range["refused"].GetArray())
   {
      RangePlan plan;
      auto      why = planRange(refused["from"].GetUint64(), refused["to"].GetUint64(),
                                refused["points"].GetUint64(), 16, plan);
      REQUIRE(why != nullptr);
      CHECK(std::string_view(why) == refused["reason"].GetString());
      CHECK(refused["status"].GetUint() == 400);
   }
}

TEST_CASE("health: range requests are checked and laid out")
{
   auto plan = [](std::uint64_t from, std::uint64_t to, std::uint64_t points,
                  std::uint32_t capacity)
   {
      RangePlan p;
      REQUIRE(planRange(from, to, points, capacity, p) == nullptr);
      return p;
   };
   CHECK(plan(100, 160, 1, 1000) == RangePlan{100, 60, 1});
   CHECK(plan(100, 110, 2000, 1000) == RangePlan{100, 1, 10});
   CHECK(plan(0, 100, 7, 1000) == RangePlan{0, 15, 7});
   CHECK(plan(0, 10, 4, 1000) == RangePlan{0, 3, 4});
   CHECK(plan(0, 10, 6, 1000) == RangePlan{0, 2, 5});
   CHECK(plan(0, 5000, 10, 1000) == RangePlan{4000, 100, 10});
   CHECK(plan(1'000'000, 1'604'800, 2000, 604'800) == RangePlan{1'000'000, 303, 1997});

   RangePlan p;
   CHECK(parseRangeQuery("from=1&to=10&points=2", 100, p) == "");
   CHECK(p == RangePlan{1, 5, 2});
   CHECK(parseRangeQuery("&points=2&&to=10&from=1&", 100, p) == "");
   CHECK(parseRangeQuery("", 100, p) == "from, to and points are required");
   CHECK(parseRangeQuery("from=1&to=10", 100, p) == "from, to and points are required");
   CHECK(parseRangeQuery("from=1&to=10&points=2&x=1", 100, p) == "Unknown parameter x");
   CHECK(parseRangeQuery("from=1&to=10&points=", 100, p) == "points must be a whole number");
   CHECK(parseRangeQuery("from=1&to=10&points", 100, p) == "points must be a whole number");
   CHECK(parseRangeQuery("from=-1&to=10&points=2", 100, p) == "from must be a whole number");
   CHECK(parseRangeQuery("from=+1&to=10&points=2", 100, p) == "from must be a whole number");
   CHECK(parseRangeQuery("from=1.0&to=10&points=2", 100, p) == "from must be a whole number");
   CHECK(parseRangeQuery("from=1&to=99999999999999999999&points=2", 100, p) ==
         "to must be a whole number");
   CHECK(parseRangeQuery("from=1&from=1&to=10&points=2", 100, p) == "from is given twice");
   CHECK(parseRangeQuery("from=10&to=10&points=2", 100, p) == "from must be less than to");
   CHECK(parseRangeQuery("from=1&to=10&points=0", 100, p) == "points must be 1 to 2000");
   CHECK(parseRangeQuery("from=1&to=10&points=2001", 100, p) == "points must be 1 to 2000");
}

TEST_CASE("health: sums of a bucket do not overflow and the mean rounds down")
{
   std::vector<Record> list;
   for (std::uint64_t i = 0; i < 3; ++i)
   {
      Record r;
      r.time            = 1001 + i;
      r.memory_database = ~std::uint64_t{0} - i;
      r.requests        = i == 0 ? 1 : 2;
      list.push_back(r);
   }
   RangePlan plan;
   REQUIRE(planRange(1000, 1010, 2, 1000, plan) == nullptr);
   auto answer = bytesOf(reduce(plan,
                                [&](std::uint64_t first, std::uint64_t last, const EachRecord& each)
                                {
                                   for (const auto& r : list)
                                      if (r.time >= first && r.time < last)
                                         each(r.encode());
                                }));
   REQUIRE(answer.size() == rangeHeaderSize + 2 * bucketSize);
   auto record = [&](std::size_t bucket, std::size_t n)
   {
      RecordBytes b;
      std::memcpy(b.data(), answer.data() + rangeHeaderSize + bucket * bucketSize + 8 + n * recordSize,
                  recordSize);
      return Record::decode(b);
   };
   CHECK(readLe(answer, rangeHeaderSize, 4) == 3);
   CHECK(record(0, 0).memory_database == ~std::uint64_t{0} - 2);
   CHECK(record(0, 1).memory_database == ~std::uint64_t{0});
   CHECK(record(0, 2).memory_database == ~std::uint64_t{0} - 1);
   CHECK(record(0, 2).requests == 1);  // 5 / 3
   CHECK(record(0, 2).time == 1000);
   // the second bucket has no record: count 0 and zeros
   for (std::size_t at = rangeHeaderSize + bucketSize; at < answer.size(); ++at)
      REQUIRE(answer[at] == 0);
}

TEST_CASE("health vectors: frames.json")
{
   auto file   = readFile(vectors("ring-small.bin"));
   auto frames = readJson("frames.json");
   bool seen[5] = {};
   for (const auto& entry : frames["frames"].GetArray())
   {
      INFO(entry["meaning"].GetString());
      auto expected = unhex(entry["hex"]);
      auto type     = entry["type"].GetUint();
      REQUIRE((type >= 1 && type <= 4));
      CHECK(expected[0] == type);
      seen[type] = true;
      switch (type)
      {
         case 1:
            // the record of slot 2
            CHECK(bytesOf(frame::makeRecord(recordAt(file, 2))) == expected);
            CHECK(expected.size() == 385);
            break;
         case 2:
         {
            std::vector<std::uint8_t> records;
            for (std::uint32_t i = 0; i < entry["count"].GetUint(); ++i)
            {
               auto r = recordAt(file, 2 + i);
               records.insert(records.end(), r.begin(), r.end());
            }
            CHECK(bytesOf(frame::makeBackfill(records)) == expected);
            break;
         }
         case 3:
         {
            std::vector<frame::Segment> segments;
            auto                        nowMs = entry["storeClockMs"].GetUint64();
            for (const auto& s : entry["segments"].GetArray())
            {
               frame::Segment segment{.flags  = s["flags"].GetUint(),
                                      .freed  = s["freedBytes"].GetUint(),
                                      .vageMs = s["ageStampMs"].GetUint64()};
               CHECK(frame::segmentWord(segment) == s["word"].GetUint());
               CHECK(frame::segmentAge(segment, nowMs) == s["ageSeconds"].GetUint());
               segments.push_back(segment);
            }
            CHECK(bytesOf(frame::makeSegments(entry["unixSeconds"].GetUint64(), nowMs, segments)) ==
                  expected);
            break;
         }
         case 4:
            CHECK(bytesOf(frame::makeNotice(entry["text"].GetString())) == expected);
            break;
      }
   }
   for (int type = 1; type <= 4; ++type)
      CHECK(seen[type]);
   // The notices' texts
   CHECK(bytesOf(frame::makeNotice(frame::noticeOff)) == unhex("047265636f72646572206f6666"));
   // "the system's words" are the Rust node's: the text of the error and its number
   CHECK(std::string(frame::noticeWriteError) + frame::systemError(ENOSPC) ==
         "write error: No space left on device (os error 28)");
   // every flag bit above the six is dropped; a stamp ahead of the clock; older than the field
   CHECK(frame::segmentWord({.flags = 0xffff'ffc4, .freed = 63}) == 4);
   CHECK(frame::segmentWord({.flags = 16, .freed = 32u << 20}) == (16u | (524'288u << 6)));
   CHECK(frame::segmentAge({.vageMs = 1'000'001}, 1'000'000) == 0);
   CHECK(frame::segmentAge({.vageMs = 1}, ~std::uint64_t{0}) == 0xffffffffu);
   CHECK(frame::segmentAge({.vageMs = 1'000'000 - 90'900}, 1'000'000) == 90);
}

TEST_CASE("health vectors: info.json")
{
   auto info = readJson("info.json");
   REQUIRE(info["cases"].Size() >= 6);
   for (const auto& entry : info["cases"].GetArray())
   {
      INFO(entry["note"].GetString());
      psibase::storage::store_sizes sizes{
          .segment_size             = entry["segmentSize"].GetUint64(),
          .compact_threshold        = entry["compactThreshold"].GetUint64(),
          .compact_threshold_pinned = entry["compactThresholdPinned"].GetUint64()};
      auto body = infoBody(entry["capacity"].GetUint(), sizes, entry["enabled"].GetBool(),
                           entry["span"].GetUint());
      CHECK(std::string(body.begin(), body.end()) == entry["body"].GetString());
      // and the body is JSON whose members are those numbers
      rapidjson::Document parsed;
      parsed.Parse(body.data(), body.size());
      REQUIRE((!parsed.HasParseError() && parsed.IsObject()));
      // (`span` is a member only when it is not the capacity)
      bool withSpan = entry["span"].GetUint() != entry["capacity"].GetUint();
      CHECK(parsed.MemberCount() == (withSpan ? 8 : 7));
      if (withSpan)
      {
         CHECK(parsed["span"].GetUint() == entry["span"].GetUint());
         CHECK(std::string_view((parsed.MemberEnd() - 1)->name.GetString()) == "span");
      }
      CHECK(parsed["version"].GetUint() == Ring::version);
      CHECK(parsed["recordSize"].GetUint() == recordSize);
      CHECK(parsed["capacity"].GetUint() == entry["capacity"].GetUint());
      CHECK(parsed["segmentSize"].GetUint64() == sizes.segment_size);
      CHECK(parsed["compactThreshold"].GetUint64() == sizes.compact_threshold);
      CHECK(parsed["compactThresholdPinned"].GetUint64() == sizes.compact_threshold_pinned);
      CHECK(parsed["enabled"].GetBool() == entry["enabled"].GetBool());
   }
}

TEST_CASE("health vectors: resize.json")
{
   auto old    = readFile(vectors("ring-small.bin"));
   auto resize = readJson("resize.json");
   REQUIRE(resize["cases"].Size() >= 2);
   for (const auto& entry : resize["cases"].GetArray())
   {
      INFO(entry["note"].GetString());
      CHECK(std::string_view(entry["from"].GetString()) == "ring-small.bin");
      auto capacity = entry["capacity"].GetUint();
      auto expected = readFile(vectors(entry["file"].GetString()));
      REQUIRE(expected.size() == Ring::fileSize(capacity));
      // the bytes
      std::uint32_t kept = 0;
      CHECK(Ring::resized(old, capacity, &kept) == expected);
      CHECK(kept == entry["kept"].GetUint());
      // and the file, as a node whose span is not the ring's opens it
      TempDirectory dir;
      auto          path = dir.path / std::string(Ring::fileName);
      writeFile(path, old);
      {
         Ring::OpenResult opened;
         Ring             ring(path, capacity, 5, &opened);
         CHECK(opened.what == Ring::Opened::resized);
         CHECK(opened.from == Ring::testCapacity);
         CHECK(opened.kept == entry["kept"].GetUint());
         CHECK(ring.capacity() == capacity);
         CHECK(ring.created() == base - 100);
         for (const auto& slot : entry["slots"].GetArray())
         {
            auto record = ring.read(slot[1].GetUint64());
            REQUIRE(record);
            CHECK(ring.slot(timeOf(*record)) == slot[0].GetUint());
         }
      }
      CHECK(readFile(path) == expected);
      CHECK(!std::filesystem::exists(Ring::resizePath(path)));
   }
}

TEST_CASE("health ring: a new file has the header and the full length and opens again")
{
   TempDirectory dir;
   auto                   path = dir.path / std::string(Ring::fileName);
   {
      Ring::OpenResult opened;
      Ring             ring(path, Ring::fullCapacity, 1'800'000'000, &opened);
      CHECK(opened.what == Ring::Opened::created);
      CHECK(std::filesystem::file_size(path) == 232'247'296);
      auto h = readFile(path);
      h.resize(Ring::headerSize);
      CHECK(std::memcmp(h.data(), "psihlth1", 8) == 0);
      const std::uint8_t fixed[16] = {1, 0, 0x80, 1, 0, 0x10, 0, 0, 0x80, 0x3a, 9, 0, 0xe8, 3, 0, 0};
      CHECK(std::memcmp(h.data() + 8, fixed, 16) == 0);
      CHECK(readLe(h, 24, 8) == 1'800'000'000);
      CHECK(h[32] == 1);
      for (std::size_t at = 33; at < h.size(); ++at)
         REQUIRE(h[at] == 0);
      Record r;
      r.time = 1'800'000'123;
      r.seq  = 7;
      ring.write(r.encode());
   }
   Ring::OpenResult opened;
   Ring             ring(path, Ring::fullCapacity, 1'800'000'500, &opened);
   CHECK(opened.what == Ring::Opened::existing);
   CHECK(ring.created() == 1'800'000'000);
   auto back = ring.read(1'800'000'123);
   REQUIRE(back);
   CHECK(Record::decode(*back).seq == 7);
}

TEST_CASE("health ring: a foreign file is put aside and a new one made")
{
   TempDirectory dir;
   auto                   path = dir.path / std::string(Ring::fileName);
   auto headerWith = [](std::uint32_t capacity, auto&& change)
   {
      auto                      h = Ring::header(capacity, 5);
      std::vector<std::uint8_t> v(h.begin(), h.end());
      change(v);
      return v;
   };
   std::vector<std::pair<std::string, std::vector<std::uint8_t>>> cases = {
       {"shorter than a header", {'s', 'o', 'm', 'e'}},
       {"not the magic", std::vector<std::uint8_t>(Ring::fileSize(Ring::testCapacity), 7)},
       {"another version", headerWith(Ring::testCapacity, [](auto& h) { h[8] = 2; })},
       {"another record size",
        headerWith(Ring::testCapacity, [](auto& h) { writeLe(h, 10, 2, 256); })},
       {"another header size",
        headerWith(Ring::testCapacity, [](auto& h) { writeLe(h, 12, 4, 8192); })},
       // (a whole ring of another capacity is not foreign: it is made
       // anew, see below; this one says 604800 and holds no record)
       {"another length", headerWith(Ring::fullCapacity, [](auto&) {})},
       {"no capacity", headerWith(0, [](auto&) {})},
       {"another interval",
        headerWith(Ring::testCapacity, [](auto& h) { writeLe(h, 20, 4, 500); })},
       {"another length", headerWith(Ring::testCapacity, [](auto&) {})},
   };
   std::uint64_t now = 1'800'000'000;
   for (const auto& [why, bytes] : cases)
   {
      INFO(why);
      writeFile(path, bytes);
      ++now;
      Ring::OpenResult opened;
      Ring             ring(path, Ring::testCapacity, now, &opened);
      auto             aside = dir.path / ("health.ring.bad-" + std::to_string(now));
      CHECK(opened.what == Ring::Opened::replaced);
      CHECK(std::string(opened.why) == why);
      CHECK(opened.aside == aside);
      CHECK(readFile(aside) == bytes);  // the old file is kept as it was
      CHECK(std::filesystem::file_size(path) == Ring::fileSize(Ring::testCapacity));
      CHECK(ring.created() == now);
   }
}

TEST_CASE("health ring: a record lies in the slot of its second and the ring wraps")
{
   TempDirectory dir;
   auto                   path = dir.path / std::string(Ring::fileName);
   Ring                   ring(path, Ring::testCapacity, 1);
   auto                   record = [](std::uint64_t time, std::uint32_t seq)
   {
      Record r;
      r.time = time;
      r.seq  = seq;
      return r.encode();
   };
   // seconds 1000..1020 into 16 slots: 1000..1004 are overwritten by 1016..1020
   for (std::uint64_t second = 1000; second < 1020; ++second)
      ring.write(record(second, static_cast<std::uint32_t>(second)));
   auto file = readFile(path);
   for (std::uint64_t second = 1004; second < 1020; ++second)
   {
      CHECK(readLe(file, Ring::headerSize + (second % 16) * recordSize, 8) == second);
      auto r = ring.read(second);
      REQUIRE(r);
      CHECK(Record::decode(*r).seq == second);
   }
   for (std::uint64_t second = 1000; second < 1004; ++second)
      CHECK(!ring.read(second));  // its slot holds a later second
   CHECK(!ring.read(1020));       // the slot holds 1004
   // a run over the wrap, oldest first
   std::vector<std::uint64_t> seen;
   ring.forEach(1004, 1020, [&](auto r) { seen.push_back(timeOf(r)); });
   std::vector<std::uint64_t> all;
   for (std::uint64_t second = 1004; second < 1020; ++second)
      all.push_back(second);
   CHECK(seen == all);
   // a record whose check is wrong is no record
   auto bad = record(1010, 1);
   bad[100] ^= 0x40;
   ring.write(bad);
   CHECK(!ring.read(1010));
   seen.clear();
   ring.forEach(1008, 1013, [&](auto r) { seen.push_back(timeOf(r)); });
   CHECK(seen == std::vector<std::uint64_t>{1008, 1009, 1011, 1012});
}

namespace
{
   RecordBytes plainRecord(std::uint64_t time, std::uint32_t seq)
   {
      Record r;
      r.time = time;
      r.seq  = seq;
      return r.encode();
   }
   // Every record of `ring`, by slot: (slot, time, seq)
   std::vector<std::array<std::uint64_t, 3>> held(const Ring& ring)
   {
      std::vector<std::array<std::uint64_t, 3>> result;
      for (std::uint32_t slot = 0; slot < ring.capacity(); ++slot)
      {
         auto b = ring.readSlot(slot);
         if (timeOf(b) != 0)
            result.push_back({slot, timeOf(b), Record::decode(b).seq});
      }
      return result;
   }
   void pwriteRecord(const std::filesystem::path& path, std::uint32_t slot, const RecordBytes& b)
   {
      std::fstream file(path, std::ios::binary | std::ios::in | std::ios::out);
      file.seekp(static_cast<std::streamoff>(Ring::headerSize + std::uint64_t{slot} * recordSize));
      file.write(reinterpret_cast<const char*>(b.data()), static_cast<std::streamsize>(b.size()));
      REQUIRE(file);
   }
}  // namespace

TEST_CASE("health ring: a shorter span keeps the newest records and a longer one keeps all")
{
   TempDirectory dir;
   auto          path = dir.path / std::string(Ring::fileName);
   {
      Ring ring(path, 600, 1'800'000'000);
      // 400 seconds, of which two are missing
      for (std::uint64_t second = 1'800'000'001; second <= 1'800'000'400; ++second)
         if (second % 1000 != 250 && second % 1000 != 251)
            ring.write(plainRecord(second, static_cast<std::uint32_t>(second)));
   }
   // shorter: the last 120 seconds up to the newest record
   {
      Ring::OpenResult opened;
      Ring             ring(path, 120, 1'800'000'500, &opened);
      CHECK(opened.what == Ring::Opened::resized);
      CHECK(opened.from == 600);
      CHECK(opened.kept == 120);
      CHECK(std::filesystem::file_size(path) == 4096 + 120 * 384);
      CHECK(ring.capacity() == 120);
      CHECK(ring.created() == 1'800'000'000);  // the ring's, not the resize's
      CHECK(!std::filesystem::exists(Ring::resizePath(path)));
      std::vector<std::array<std::uint64_t, 3>> expected;
      for (std::uint64_t t = 1'800'000'281; t <= 1'800'000'400; ++t)
         expected.push_back({t % 120, t, static_cast<std::uint32_t>(t)});
      std::sort(expected.begin(), expected.end());
      CHECK(held(ring) == expected);
      CHECK(!ring.read(1'800'000'280));  // older than the span
      // the ring goes on
      ring.write(plainRecord(1'800'000'401, 9));
      CHECK(!ring.read(1'800'000'281));  // its slot holds 401 now
   }
   // opened again with the same span: as it is
   {
      Ring::OpenResult opened;
      Ring             ring(path, 120, 1'800'000'600, &opened);
      CHECK(opened.what == Ring::Opened::existing);
   }
   // longer: everything is kept, each record in its new slot
   Ring::OpenResult opened;
   Ring             ring(path, 3600, 1'800'000'700, &opened);
   CHECK(opened.what == Ring::Opened::resized);
   CHECK(opened.from == 120);
   CHECK(opened.kept == 120);
   CHECK(std::filesystem::file_size(path) == 4096 + 3600 * 384);
   std::vector<std::array<std::uint64_t, 3>> expected;
   for (std::uint64_t t = 1'800'000'282; t <= 1'800'000'400; ++t)
      expected.push_back({t % 3600, t, static_cast<std::uint32_t>(t)});
   expected.push_back({1'800'000'401 % 3600, 1'800'000'401, 9});
   std::sort(expected.begin(), expected.end());
   CHECK(held(ring) == expected);
}

TEST_CASE("health ring: a resize skips what is not a record and what is older than the new span")
{
   TempDirectory dir;
   auto          path = dir.path / std::string(Ring::fileName);
   {
      Ring ring(path, 60, 7);
      for (std::uint64_t second = 6000; second < 6010; ++second)
         ring.write(plainRecord(second, static_cast<std::uint32_t>(second)));
      // a wrong check
      auto bad = plainRecord(6003, 1);
      bad[200] ^= 4;
      ring.write(bad);
      // a record of long before, never overwritten (slot 30)
      ring.write(plainRecord(1230, 3));
   }
   // a right check in the wrong slot (second 6100 lies in slot 40)
   pwriteRecord(path, 5, plainRecord(6100, 2));
   auto times = [](const Ring& ring)
   {
      std::vector<std::uint64_t> result;
      for (const auto& entry : held(ring))
         result.push_back(entry[1]);
      return result;
   };
   // longer: the old record is within no span of the newest (6009)
   {
      Ring::OpenResult opened;
      Ring             ring(path, 600, 8, &opened);
      CHECK(opened.what == Ring::Opened::resized);
      CHECK(opened.kept == 8);
      CHECK(times(ring) == std::vector<std::uint64_t>{6000, 6001, 6002, 6004, 6006, 6007, 6008, 6009});
      CHECK(ring.created() == 7);
   }
   // long enough for it: kept
   std::filesystem::remove(path);
   {
      Ring ring(path, 60, 7);
      ring.write(plainRecord(1230, 3));
      ring.write(plainRecord(6009, 4));
   }
   {
      Ring::OpenResult opened;
      Ring             ring(path, 6000, 8, &opened);
      CHECK(opened.kept == 2);
      CHECK(held(ring) == std::vector<std::array<std::uint64_t, 3>>{{9, 6009, 4}, {1230, 1230, 3}});
   }
   // a ring without a record
   std::filesystem::remove(path);
   {
      Ring ring(path, 60, 7);
   }
   Ring::OpenResult opened;
   Ring             ring(path, 61, 8, &opened);
   CHECK(opened.what == Ring::Opened::resized);
   CHECK(opened.from == 60);
   CHECK(opened.kept == 0);
   CHECK(held(ring).empty());
   auto file = readFile(path);
   auto h    = Ring::header(61, 7);
   CHECK(std::equal(h.begin(), h.end(), file.begin()));
}

TEST_CASE("health ring: the file and the bytes are resized alike")
{
   TempDirectory dir;
   auto          path = dir.path / std::string(Ring::fileName);
   {
      Ring ring(path, 2500, 11);
      // more than one run of slots, over the wrap
      for (std::uint64_t second = 50'000; second < 53'000; ++second)
         if (second % 7 != 0)
            ring.write(plainRecord(second, static_cast<std::uint32_t>(second)));
   }
   auto old = readFile(path);
   for (std::uint32_t capacity : {60u, 1024u, 2499u, 5000u})
   {
      INFO("capacity " << capacity);
      writeFile(path, old);
      std::uint32_t kept     = 0;
      auto          expected = Ring::resized(old, capacity, &kept);
      {
         Ring::OpenResult opened;
         Ring             ring(path, capacity, 12, &opened);
         CHECK(opened.what == Ring::Opened::resized);
         CHECK(opened.from == 2500);
         CHECK(opened.kept == kept);
      }
      CHECK(readFile(path) == expected);
   }
}

TEST_CASE("health ring: a file left by a resize that did not finish is removed")
{
   TempDirectory             dir;
   auto                      path      = dir.path / std::string(Ring::fileName);
   auto                      temporary = dir.path / "health.ring.resize";
   std::vector<std::uint8_t> half      = {'h', 'a', 'l', 'f'};
   CHECK(Ring::resizePath(path) == temporary);
   // the stop came before the rename: the old ring is whole
   {
      Ring ring(path, 600, 1);
      ring.write(plainRecord(5000, 1));
   }
   writeFile(temporary, half);
   {
      Ring::OpenResult opened;
      Ring             ring(path, 600, 2, &opened);
      CHECK(opened.what == Ring::Opened::existing);
      CHECK(!std::filesystem::exists(temporary));
      CHECK(ring.read(5000));
   }
   // the same, and the span is still another: the resize is done again
   writeFile(temporary, half);
   {
      Ring::OpenResult opened;
      Ring             ring(path, 120, 3, &opened);
      CHECK(opened.what == Ring::Opened::resized);
      CHECK(opened.from == 600);
      CHECK(opened.kept == 1);
      CHECK(!std::filesystem::exists(temporary));
      CHECK(ring.read(5000));
   }
   // no ring at all, only what was left
   std::filesystem::remove(path);
   writeFile(temporary, half);
   Ring::OpenResult opened;
   Ring             ring(path, 120, 4, &opened);
   CHECK(opened.what == Ring::Opened::created);
   CHECK(!std::filesystem::exists(temporary));
}

TEST_CASE("health ring: removing takes the ring and what a resize left, and nothing else")
{
   TempDirectory             dir;
   auto                      path = dir.path / std::string(Ring::fileName);
   std::vector<std::uint8_t> kept = {'k', 'e', 'p', 't'};
   CHECK(!Ring::remove(path));  // nothing there
   {
      Ring ring(path, 60, 1);
   }
   writeFile(dir.path / "health.ring.resize", kept);
   writeFile(dir.path / "health.ring.bad-5", kept);
   writeFile(dir.path / "config", kept);
   CHECK(Ring::remove(path));
   std::vector<std::string> left;
   for (const auto& entry : std::filesystem::directory_iterator(dir.path))
      left.push_back(entry.path().filename().string());
   std::sort(left.begin(), left.end());
   CHECK(left == std::vector<std::string>{"config", "health.ring.bad-5"});
}

TEST_CASE("health options: the span is 0 or 60 to 604800 seconds, digits only")
{
   CHECK(parseSpan("0") == 0);
   CHECK(parseSpan("60") == 60);
   CHECK(parseSpan("120") == 120);
   CHECK(parseSpan(" 86400 ") == 86400);
   CHECK(parseSpan("604800") == 604800);
   for (std::string text : {"1", "59", "604801", "4294967296", "-5", "1h", "120s", "12.5", "x", ""})
   {
      INFO(text);
      try
      {
         parseSpan(text);
         FAIL("accepted");
      }
      catch (std::runtime_error& e)
      {
         CHECK(std::string(e.what()) ==
               "health-span is " + text +
                   ": it is a number of seconds, 60 to 604800 (a week), or 0 for no health "
                   "record. The node does not start");
      }
   }
}

TEST_CASE("health recorder: the first record, the clock, the recorder off, groups that appear")
{
   Recorder recorder;
   auto     a = recorder.record(100, sample(3), true);
   CHECK(a.flags == flags::first);  // never clock-back together with a first record
   CHECK(a.seq == 0);
   CHECK(a.blocks_applied == 0);
   CHECK(a.worst_block_us == 0);
   CHECK(a.largest_block_bytes == 0);
   CHECK(a.op_cursor_get == 0);
   CHECK(a.read_bytes == 0);
   auto b = recorder.record(101, sample(4), false);
   CHECK(b.flags == 0);
   CHECK(b.seq == 1);
   CHECK(b.blocks_applied == 1);
   // the store's totals: their differences, the compactor's at offset 252
   CHECK(b.store_written == 300'000);
   CHECK(b.store_compacted == 1'500'000);
   CHECK(readLe(b.encode(), 240, 4) == 300'000);
   CHECK(readLe(b.encode(), 252, 4) == 1'500'000);
   CHECK(b.worst_block_us == sample(4).node.worstBlockUs);
   // the same second again: the clock did not move forward
   auto c = recorder.record(101, sample(5), false);
   CHECK(c.flags == flags::clockBack);
   // a group without figures: its flag, and no difference when it comes back
   auto without = sample(6);
   without.store.reset();
   without.process.io.reset();
   without.process.memory.reset();
   without.machine.loadX100.reset();
   auto d = recorder.record(102, without, false);
   CHECK(d.flags == (flags::noStore | flags::noIo | flags::noMemory | flags::noMachine));
   CHECK(d.store_size == 0);
   CHECK(d.volume_size != 0);  // the machine figures that could be read are there
   auto e = recorder.record(103, sample(7), false);
   CHECK(e.flags == 0);
   CHECK(e.store_written == 0);
   CHECK(e.store_compacted == 0);
   CHECK(e.op_cursor_get == 0);
   CHECK(e.read_bytes == 0);
   CHECK(e.store_size != 0);
   CHECK(e.blocks_applied == 1);
   // off and on again
   recorder.turnedOff();
   auto f = recorder.record(110, sample(20), false);
   CHECK(f.flags == flags::wasOff);
   CHECK(f.blocks_applied == 0);
   CHECK(f.seq == 5);
   // figures that do not fit their fields saturate
   auto big = sample(21);
   big.node.blocksApplied += std::uint64_t{1} << 40;
   big.node.peers        = 70'000;
   big.http.connections  = 70'000;
   big.process.threads   = 70'000;
   big.store->bytesWritten += std::uint64_t{1} << 32;
   big.store->compactorBytesCopied += std::uint64_t{1} << 32;
   auto g                = recorder.record(111, big, false);
   CHECK(g.blocks_applied == 0xffffffffu);
   CHECK(g.store_written == 0xffffffffu);
   CHECK(g.store_compacted == 0xffffffffu);
   CHECK(readLe(g.encode(), 252, 4) == 0xffffffffu);
   CHECK(g.peers == 0xffff);
   CHECK(g.http_connections == 0xffff);
   CHECK(g.threads == 0xffff);
}

// ---- the per-thread counters ----

TEST_CASE("health counters: no two writers share a line")
{
   Counters counters;
   auto*    a = counters.attach();
   auto*    b = counters.attach();
   auto     address = [](const void* p) { return reinterpret_cast<std::uintptr_t>(p); };
   for (auto p : {address(a), address(b), address(counters.chainAddress()),
                  address(counters.samplerAddress())})
      CHECK(p % 128 == 0);
   auto apart = [&](const void* x, const void* y)
   {
      auto d = address(x) > address(y) ? address(x) - address(y) : address(y) - address(x);
      return d >= 128;
   };
   CHECK(apart(a, b));
   CHECK(apart(a, counters.chainAddress()));
   CHECK(apart(a, counters.samplerAddress()));
   CHECK(apart(counters.chainAddress(), counters.samplerAddress()));
   CHECK(sizeof(ThreadSlot) == 128);
   CHECK(sizeof(ChainGauges) == 128);
   CHECK(sizeof(SamplerLine) == 128);
   counters.detach(a);
   counters.detach(b);
}

TEST_CASE("health counters: totals are exact and the worst block belongs to its window")
{
   Counters counters;
   auto&    slot = *counters.attach();
   // before the first sample: counted, but no window's worst
   counters.blockApplied(slot, 5, 900, 100, 2);
   auto t = counters.sample().node;
   CHECK(t.blocksApplied == 1);
   CHECK(t.transactionsApplied == 2);
   CHECK(t.worstBlockUs == 0);
   CHECK(t.worstBlockNumber == 0);
   CHECK(t.largestBlockBytes == 0);
   // a window with three blocks
   counters.blockApplied(slot, 6, 300, 4000, 1);
   counters.blockApplied(slot, 7, 700, 200, 0);
   counters.blockApplied(slot, 8, 100, 300, 5);
   counters.setHead(true, 8, 1'800'000'000, 6);
   counters.setPeers(3);
   ThreadSlot::add(slot.websocketsOpened, 5);
   ThreadSlot::add(slot.websocketsClosed, 3);
   ThreadSlot::add(slot.connectionsOpened, 9);
   ThreadSlot::add(slot.connectionsClosed, 2);
   ThreadSlot::add(slot.requests, 11);
   ThreadSlot::add(slot.requestTimeUs, 1234);
   auto all = counters.sample();
   t        = all.node;
   CHECK(t.hasChain);
   CHECK(t.headBlock == 8);
   CHECK(t.headBlockTime == 1'800'000'000);
   CHECK(t.irreversibleBlock == 6);
   CHECK(t.blocksApplied == 4);
   CHECK(t.transactionsApplied == 8);
   CHECK(t.worstBlockUs == 700);
   CHECK(t.worstBlockNumber == 7);
   CHECK(t.largestBlockBytes == 4000);
   CHECK(t.peers == 3);
   CHECK(t.websockets == 2);
   CHECK(all.http.connections == 7);
   CHECK(all.http.requests == 11);
   CHECK(all.http.requestTimeUs == 1234);
   // a window without a block
   t = counters.sample().node;
   CHECK(t.blocksApplied == 4);
   CHECK(t.worstBlockUs == 0);
   CHECK(t.worstBlockNumber == 0);
   CHECK(t.largestBlockBytes == 0);
   // sizes and times past 32 bits saturate
   counters.blockApplied(slot, 9, ~std::uint64_t{0}, ~std::uint64_t{0}, 0);
   t = counters.sample().node;
   CHECK(t.worstBlockUs == 0xffffffffu);
   CHECK(t.worstBlockNumber == 9);
   CHECK(t.largestBlockBytes == 0xffffffffu);
   // the irreversible block alone
   counters.setIrreversible(7);
   CHECK(counters.sample().node.irreversibleBlock == 7);
   counters.detach(&slot);
}

// ---- the activity line of the log (gofractally/psibase#2401) ----

TEST_CASE("activity: the totals are every thread's and the slowest block belongs to its interval")
{
   using namespace std::chrono_literals;
   Counters counters;
   auto&    a = *counters.attach();
   auto*    b = counters.attach();
   auto     address = [](const void* p) { return reinterpret_cast<std::uintptr_t>(p); };
   // the activity line's window is on a line of its own
   CHECK(address(counters.activityAddress()) % 128 == 0);
   for (const void* other : {static_cast<const void*>(&a), static_cast<const void*>(b),
                             static_cast<const void*>(counters.chainAddress()),
                             static_cast<const void*>(counters.samplerAddress())})
   {
      auto x = address(counters.activityAddress()), y = address(other);
      CHECK((x > y ? x - y : y - x) >= 128);
   }
   auto start = counters.activity();
   CHECK(start.blocks == 0);
   CHECK(start.slowestBlockNumber == 0);
   // nothing happened: no line
   CHECK(!activityLine(start, counters.activity(), 60s));

   // blocks before the first read of an interval are that interval's
   counters.blockApplied(a, 6, 300, 4000, 1);
   counters.blockApplied(a, 7, 700, 200, 0);
   counters.blockApplied(*b, 8, 100, 300, 5);
   ThreadSlot::add(a.transactionsFailed, 2);
   ThreadSlot::add(b->transactionsFailed, 1);
   ThreadSlot::add(a.requests, 11);
   ThreadSlot::add(b->requests, 4);
   ThreadSlot::add(b->requestsFailed, 1);
   // (the health sampler's window is its own: its read changes nothing here)
   counters.sample();
   auto first = counters.activity();
   CHECK(first.blocks == 3);
   CHECK(first.transactions == 6);
   CHECK(first.transactionsFailed == 3);
   CHECK(first.requests == 15);
   CHECK(first.requestsFailed == 1);
   CHECK(first.slowestBlockUs == 700);
   CHECK(first.slowestBlockNumber == 7);
   CHECK(activityLine(start, first, 60s) ==
         std::optional<std::string>{
             "Chain activity: 3 blocks, 6 transactions, 3 failed transactions, 15 requests, "
             "1 failed requests, slowest block 700 µs, in 60 s"});

   // requests only: a line, without a slowest block
   ThreadSlot::add(a.requests, 2);
   auto second = counters.activity();
   CHECK(second.blocks == 3);
   CHECK(second.slowestBlockNumber == 0);
   CHECK(activityLine(first, second, 59'600ms) ==
         std::optional<std::string>{
             "Chain activity: 0 blocks, 0 transactions, 0 failed transactions, 2 requests, "
             "0 failed requests, in 60 s"});
   // nothing since: no line
   CHECK(!activityLine(second, counters.activity(), 60s));

   // a thread that ends keeps its totals; the next interval has its own slowest block
   counters.detach(b);
   counters.blockApplied(a, 9, 50, 100, 1);
   auto third = counters.activity();
   CHECK(third.blocks == 4);
   CHECK(third.transactions == 7);
   CHECK(third.transactionsFailed == 3);
   CHECK(third.requests == 17);
   CHECK(third.requestsFailed == 1);
   CHECK(third.slowestBlockUs == 50);
   CHECK(third.slowestBlockNumber == 9);
   CHECK(activityLine(second, third, 200ms) ==
         std::optional<std::string>{
             "Chain activity: 1 blocks, 1 transactions, 0 failed transactions, 0 requests, "
             "0 failed requests, slowest block 50 µs, in 1 s"});
   counters.detach(&a);
}

TEST_CASE("activity: the interval is a minute unless the environment says otherwise")
{
   using namespace std::chrono_literals;
   CHECK(activityInterval(nullptr) == 60s);
   CHECK(activityInterval("") == 60s);
   CHECK(activityInterval("2") == 2s);
   CHECK(activityInterval("0.5") == 500ms);
   CHECK(activityInterval("0") == 0s);
   CHECK(activityInterval("soon") == 60s);
   CHECK(activityInterval("5 s") == 60s);
   CHECK(activityInterval("-1") == 60s);
}

TEST_CASE("activity: the thread reads the counters each interval and stops at once")
{
   using namespace std::chrono_literals;
   Counters counters;
   auto&    slot = *counters.attach();
   {
      ActivityLog off{counters, 0ms};
   }
   auto started = std::chrono::steady_clock::now();
   {
      ActivityLog log{counters, 20ms};
      counters.blockApplied(slot, 1, 10, 100, 1);
      std::this_thread::sleep_for(100ms);
   }
   {
      // an interval far longer than the test: stopping does not wait for it
      ActivityLog log{counters, 3600s};
   }
   CHECK(std::chrono::steady_clock::now() - started < 5s);
   // The thread ended the window the block was applied in
   CHECK(counters.activity().slowestBlockNumber == 0);
   counters.detach(&slot);
}

TEST_CASE("health counters: every thread has its own block and a thread that ends keeps its totals")
{
   Counters                 counters;
   std::vector<std::thread> threads;
   std::atomic<int>         ready{0};
   std::atomic<bool>        go{false};
   // two threads apply blocks in the same window; four answer requests
   for (int i = 0; i < 6; ++i)
      threads.emplace_back(
          [&, i]
          {
             auto* slot = counters.attach();
             ++ready;
             while (!go)
                std::this_thread::yield();
             for (std::uint32_t n = 1; n <= 50'000; ++n)
             {
                if (i < 2)
                   counters.blockApplied(*slot, n, n % 1000 + i, 100 + i, 3);
                else
                {
                   ThreadSlot::add(slot->requests, 1);
                   ThreadSlot::add(slot->requestTimeUs, 7);
                   ThreadSlot::add(slot->connectionsOpened, 1);
                   ThreadSlot::add(slot->connectionsClosed, 1);
                }
             }
             counters.detach(slot);
          });
   while (ready != 6)
      std::this_thread::yield();
   CHECK(counters.threads() == 6);
   (void)counters.sample();  // window 1 begins
   go = true;
   // a sampler reading while the threads write: totals never go back, and
   // the connections open never wrap below zero
   std::uint64_t lastBlocks = 0, lastRequests = 0;
   for (int i = 0; i < 2000; ++i)
   {
      auto t = counters.sample();
      REQUIRE(t.node.blocksApplied >= lastBlocks);
      REQUIRE(t.http.requests >= lastRequests);
      // (what began after the ends were read is counted, so it can be
      // more than the four that are open at once; it is never below none)
      REQUIRE(t.http.connections <= 200'000);
      REQUIRE(t.node.worstBlockUs <= 1000);
      lastBlocks   = t.node.blocksApplied;
      lastRequests = t.http.requests;
   }
   for (auto& thread : threads)
      thread.join();
   CHECK(counters.threads() == 0);
   auto t = counters.sample();
   CHECK(t.node.blocksApplied == 100'000);
   CHECK(t.node.transactionsApplied == 300'000);
   CHECK(t.http.requests == 200'000);
   CHECK(t.http.requestTimeUs == 1'400'000);
   CHECK(t.http.connections == 0);
}

TEST_CASE("health counters: the process's counters give each thread a block once")
{
   auto&       global = Counters::global();
   ThreadSlot* mine   = &threadSlot();
   CHECK(mine == &threadSlot());
   auto        before = global.sample();
   ThreadSlot* other  = nullptr;
   std::thread(
       [&]
       {
          other = &threadSlot();
          psibase::health::requestAnswered(40);
          psibase::health::connectionOpened();
          psibase::health::blockApplied(3, 10, 20, 2);
       })
       .join();
   CHECK(other != mine);
   psibase::health::requestAnswered(2);
   psibase::health::connectionClosed();
   auto after = global.sample();
   CHECK(after.http.requests - before.http.requests == 2);
   CHECK(after.http.requestTimeUs - before.http.requestTimeUs == 42);
   CHECK(after.http.connections == before.http.connections);
   CHECK(after.node.blocksApplied - before.node.blocksApplied == 1);
   CHECK(after.node.transactionsApplied - before.node.transactionsApplied == 2);
}

// ---- the stream's queue ----

TEST_CASE("health stream: a client that does not keep up is refused")
{
   auto frameOf = [](std::size_t size)
   { return std::make_shared<const std::vector<char>>(size, 'x'); };
   {
      // nothing written for 5 seconds while frames wait
      StreamQueue queue;
      CHECK(queue.offer(frameOf(385), 1000));
      CHECK(queue.offer(frameOf(385), 2000));
      CHECK(queue.offer(frameOf(385), 5999));
      CHECK(!queue.offer(frameOf(385), 6000));
      CHECK(queue.size() == 3);
      queue.clear();
      CHECK(queue.bytes() == 0);
      CHECK(queue.front() == nullptr);
   }
   {
      // a client that reads: however long, as long as each write is recent
      StreamQueue queue;
      for (std::uint64_t now = 0; now < 100'000; now += 1000)
      {
         REQUIRE(queue.offer(frameOf(385), now));
         REQUIRE(queue.front());
         queue.written(now + 1);
         REQUIRE(queue.bytes() == 0);
      }
      // an empty queue takes a frame whatever the time since the last write
      CHECK(queue.offer(frameOf(385), 1'000'000));
      // a write that completes moves the time: frames may wait as long as
      // something is written every 5 seconds
      CHECK(queue.offer(frameOf(385), 1'004'000));
      queue.written(1'004'500);
      CHECK(queue.offer(frameOf(385), 1'009'000));
      CHECK(!queue.offer(frameOf(385), 1'009'500));
   }
   {
      // more than 4 MiB waiting
      StreamQueue queue;
      CHECK(queue.offer(frameOf(5 << 20), 0));  // the first frame is taken whatever its size
      CHECK(!queue.offer(frameOf(1), 1));
      StreamQueue other;
      CHECK(other.offer(frameOf(2 << 20), 0));
      CHECK(other.offer(frameOf(2 << 20), 1));  // exactly 4 MiB
      CHECK(!other.offer(frameOf(1), 2));
      other.written(3);
      CHECK(other.offer(frameOf(1), 4));
   }
}

// ---- the sampler thread, with its sources and its clock given by the test ----

namespace
{
   Sample fullSample()
   {
      Sample s;
      s.node = NodeTotals{.hasChain            = true,
                          .headBlock           = 500,
                          .headBlockTime       = 1'800'000'000,
                          .irreversibleBlock   = 498,
                          .blocksApplied       = 10'000,
                          .transactionsApplied = 20'000,
                          .worstBlockUs        = 1500,
                          .worstBlockNumber    = 500,
                          .largestBlockBytes   = 4096,
                          .peers               = 3,
                          .websockets          = 4};
      s.http = HttpTotals{.connections = 12, .requests = 1'000'000, .requestTimeUs = 5'000'000};
      s.process.memory = std::array<std::uint64_t, 6>{1 << 30, 2 << 20, 3 << 20,
                                                      4 << 20, 5 << 20, 6 << 20};
      s.process.cpuUserUs       = 60'000'000;
      s.process.cpuSystemUs     = 10'000'000;
      s.process.threads         = 14;
      s.process.majorPageFaults = 77;
      s.process.io        = std::pair{std::uint64_t{1} << 40, std::uint64_t{2} << 40};
      s.machine.volume    = std::pair{std::uint64_t{1} << 40, std::uint64_t{1} << 39};
      s.machine.memoryMib = std::pair{std::uint32_t{65536}, std::uint32_t{20000}};
      s.machine.loadX100  = 250;
      s.machine.cpus      = 12;
      StoreTotals store;
      store.storeSize    = 64 << 20;
      store.storeLimit   = 1 << 30;
      store.limitKind    = 1;
      store.compactor    = true;
      store.segments     = 2;
      store.bytesWritten = std::uint64_t{1} << 33;
      store.compactorBytesCopied = std::uint64_t{1} << 34;
      s.store            = store;
      return s;
   }

   struct TestClock : Clock
   {
      std::atomic<std::uint64_t> ms;
      explicit TestClock(std::uint64_t start) : ms(start) {}
      std::uint64_t unixMs() const override { return ms.load(); }
      // The test moves the clock: look again soon
      std::chrono::microseconds waitFor(std::uint64_t) const override
      {
         return std::chrono::microseconds(0);
      }
   };

   struct TestState
   {
      std::mutex                                 mutex;
      Sample                                     sample = fullSample();
      std::optional<std::vector<frame::Segment>> segments =
          std::vector<frame::Segment>{{.flags = 1, .freed = 640, .vageMs = 940'000},
                                      {.flags = 4, .freed = 0, .vageMs = 999'000}};
      std::atomic<std::uint64_t> samplesTaken{0};
   };
   struct TestSources : Sources
   {
      std::shared_ptr<TestState> state;
      explicit TestSources(std::shared_ptr<TestState> state) : state(std::move(state)) {}
      Sample sample() override
      {
         ++state->samplesTaken;
         std::lock_guard l{state->mutex};
         return state->sample;
      }
      std::optional<std::uint64_t> segments(std::vector<frame::Segment>& out) override
      {
         out.clear();
         std::lock_guard l{state->mutex};
         if (!state->segments)
            return std::nullopt;
         out = *state->segments;
         return 1'000'000;
      }
   };

   struct TestSink : Sink
   {
      mutable std::mutex             mutex;
      std::vector<std::vector<char>> frames;
      std::atomic<bool>              refuse{false};
      std::optional<std::string>     closed;
      std::atomic<bool>              gone{false};
      bool frame(const Frame& data) override
      {
         if (refuse)
            return false;
         std::lock_guard l{mutex};
         frames.push_back(*data);
         return true;
      }
      void close(const char* reason) override
      {
         std::lock_guard l{mutex};
         closed = reason;
      }
      bool alive() const override { return !gone; }
      std::vector<std::uint8_t> types() const
      {
         std::lock_guard           l{mutex};
         std::vector<std::uint8_t> result;
         for (const auto& f : frames)
            result.push_back(static_cast<std::uint8_t>(f[0]));
         return result;
      }
      std::vector<std::uint8_t> frameAt(std::size_t i) const
      {
         std::lock_guard l{mutex};
         return {frames[i].begin(), frames[i].end()};
      }
      std::size_t count() const
      {
         std::lock_guard l{mutex};
         return frames.size();
      }
      std::optional<std::string> closedWith() const
      {
         std::lock_guard l{mutex};
         return closed;
      }
   };

   void until(const char* what, auto&& done)
   {
      auto deadline = std::chrono::steady_clock::now() + std::chrono::seconds(10);
      while (!done())
      {
         INFO("timed out waiting for " << what);
         REQUIRE(std::chrono::steady_clock::now() < deadline);
         std::this_thread::sleep_for(std::chrono::microseconds(100));
      }
   }

   struct Harness
   {
      TempDirectory              dir;
      std::shared_ptr<TestClock> clock;
      std::shared_ptr<TestState> state = std::make_shared<TestState>();
      std::unique_ptr<Service>   service;
      // What the next start is given: health-span, health-recorder
      std::uint32_t    span    = 600;
      bool             enabled = true;
      Ring::OpenResult opened;

      explicit Harness(std::uint64_t startMs) : clock(std::make_shared<TestClock>(startMs))
      {
         start();
      }
      std::filesystem::path path() const { return dir.path / std::string(Ring::fileName); }
      void                  start()
      {
         opened  = {};
         service = std::make_unique<Service>(path(), span, enabled,
                                             std::make_unique<TestSources>(state), clock, &opened);
      }
      void stop() { service.reset(); }
      // Moves the clock to `ms` and waits for the record that makes due
      void tick(std::uint64_t ms)
      {
         auto before = service->stats().records;
         clock->ms   = ms;
         until("a record", [&] { return service->stats().records > before; });
      }
      // Gives the sampler time to do something it must not do
      void settle() { std::this_thread::sleep_for(std::chrono::milliseconds(30)); }
      // Gives the sampler time to look at the clock where the test depends
      // on it having seen a time before the next one is set (it looks every
      // 200 microseconds; the wait is long for a machine that is busy)
      void seen() { std::this_thread::sleep_for(std::chrono::milliseconds(300)); }
      std::optional<Record> record(std::uint64_t second)
      {
         auto ring = service->ring();
         if (!ring)
            return std::nullopt;
         auto bytes = ring->read(second);
         if (!bytes)
            return std::nullopt;
         return Record::decode(*bytes);
      }
      std::shared_ptr<TestSink> subscribe()
      {
         auto sink = std::make_shared<TestSink>();
         service->subscribe(sink);
         until("the backfill", [&] { return sink->count() != 0 || sink->closedWith(); });
         return sink;
      }
   };
   std::vector<std::uint8_t> le32(std::uint32_t v)
   {
      return {static_cast<std::uint8_t>(v), static_cast<std::uint8_t>(v >> 8),
              static_cast<std::uint8_t>(v >> 16), static_cast<std::uint8_t>(v >> 24)};
   }
   std::vector<std::uint8_t> slice(const std::vector<std::uint8_t>& v, std::size_t from,
                                   std::size_t to)
   {
      return {v.begin() + from, v.begin() + to};
   }
}  // namespace

TEST_CASE("health sampler: a record on each second, into the slot of that second")
{
   // started 300 ms into second 1'800'000'000
   Harness h(1'800'000'000'300);
   CHECK(h.opened.what == Ring::Opened::created);
   CHECK(h.service->enabled());
   h.settle();
   CHECK(h.service->stats().records == 0);  // nothing before the first whole second
   h.clock->ms = 1'800'000'000'999;
   h.settle();
   CHECK(h.service->stats().records == 0);
   h.tick(1'800'000'001'000);
   auto first = h.record(1'800'000'001);
   REQUIRE(first);
   CHECK(first->seq == 0);
   CHECK(first->flags == flags::first);
   CHECK(first->time == 1'800'000'001);
   CHECK(first->websockets == 4);

   // within the same second nothing more
   h.clock->ms = 1'800'000'001'900;
   h.settle();
   CHECK(h.service->stats().records == 1);

   {
      std::lock_guard l{h.state->mutex};
      h.state->sample.http.requests += 42;
   }
   h.tick(1'800'000'002'004);
   auto second = h.record(1'800'000'002);
   REQUIRE(second);
   CHECK(second->seq == 1);
   CHECK(second->flags == 0);
   CHECK(second->requests == 42);

   // the sampler was held up for three seconds: one record, at the second
   // it woke in, with the whole gap's differences
   {
      std::lock_guard l{h.state->mutex};
      h.state->sample.http.requests += 300;
   }
   h.tick(1'800'000'005'250);
   CHECK(!h.record(1'800'000'003));
   CHECK(!h.record(1'800'000'004));
   auto late = h.record(1'800'000'005);
   REQUIRE(late);
   CHECK(late->seq == 2);
   CHECK(late->flags == 0);
   CHECK(late->requests == 300);

   // the bytes in the file are where the format says
   auto file = readFile(h.path());
   REQUIRE(file.size() == 4096 + 600 * recordSize);
   auto at      = 4096 + (1'800'000'005ull % 600) * recordSize;
   auto encoded = late->encode();
   CHECK(std::equal(encoded.begin(), encoded.end(), file.begin() + at));

   // the clock steps back 100 seconds: the next record is at the next
   // whole second of the new time and says so
   h.clock->ms = 1'799'999'905'500;
   h.seen();
   CHECK(h.service->stats().records == 3);
   h.tick(1'799'999'906'000);
   auto back = h.record(1'799'999'906);
   REQUIRE(back);
   CHECK(back->seq == 3);
   CHECK(back->flags == flags::clockBack);
   // a step back of less than a second is seen too: the second comes
   // twice, and its slot has the later record
   h.clock->ms = 1'799'999'905'700;
   h.seen();
   h.tick(1'799'999'906'000);
   auto again = h.record(1'799'999'906);
   REQUIRE(again);
   CHECK(again->seq == 4);
   CHECK(again->flags == flags::clockBack);
   h.tick(1'799'999'907'000);
   CHECK(h.record(1'799'999'907)->flags == 0);
   CHECK(h.state->samplesTaken == 6);  // one sample per record
   auto stats = h.service->stats();
   CHECK(stats.records == 6);
   CHECK(stats.busyNs >= stats.worstNs);
   CHECK(stats.worstNs > 0);
}

TEST_CASE("health sampler: a subscriber gets the backfill, the segments, then a record each second")
{
   Harness h(1'800'000'000'000);
   // 400 seconds of history
   for (std::uint64_t second = 1; second <= 400; ++second)
      h.tick((1'800'000'000 + second) * 1000);
   // seconds 150 and 151 are spoiled in the file: one zeroed, one with a wrong check
   {
      Ring ring(h.path(), 600, 0);
      auto bad = *ring.read(1'800'000'151);
      bad[300] ^= 1;
      ring.write(bad);
      std::fstream file(h.path(), std::ios::in | std::ios::out | std::ios::binary);
      file.seekp(static_cast<std::streamoff>(4096 + (1'800'000'150ull % 600) * recordSize));
      std::vector<char> zeros(recordSize, 0);
      file.write(zeros.data(), static_cast<std::streamsize>(zeros.size()));
      REQUIRE(file);
   }
   auto sink = h.subscribe();
   until("backfill and segments", [&] { return sink->count() == 2; });
   CHECK(sink->types() == std::vector<std::uint8_t>{frame::backfill, frame::segments});
   auto backfill = sink->frameAt(0);
   auto count    = readLe(backfill, 1, 4);
   // the last 300 seconds are 101..=400, less the two spoiled ones
   CHECK(count == 298);
   REQUIRE(backfill.size() == 5 + count * recordSize);
   std::vector<std::uint64_t> times, expected;
   for (std::size_t i = 0; i < count; ++i)
      times.push_back(readLe(backfill, 5 + i * recordSize, 8) - 1'800'000'000);
   for (std::uint64_t s = 101; s <= 400; ++s)
      if (s != 150 && s != 151)
         expected.push_back(s);
   CHECK(times == expected);  // oldest first, the spoiled slots skipped
   // the segments, as the format packs them
   auto segments = sink->frameAt(1);
   CHECK(slice(segments, 1, 5) == le32(1'800'000'400));
   CHECK(slice(segments, 5, 9) == le32(2));
   CHECK(slice(segments, 9, 13) == le32(1u | 10 << 6));
   CHECK(slice(segments, 13, 17) == le32(60));
   CHECK(slice(segments, 17, 25) == std::vector<std::uint8_t>{4, 0, 0, 0, 1, 0, 0, 0});
   CHECK(h.service->stats().subscribers == 1);

   // each second: a record; the subscriber is counted among the WebSockets
   h.tick(1'800'000'401'000);
   until("the record", [&] { return sink->count() >= 3; });
   auto record = sink->frameAt(2);
   CHECK(record[0] == frame::record);
   REQUIRE(record.size() == 1 + recordSize);
   RecordBytes bytes;
   std::copy(record.begin() + 1, record.end(), bytes.begin());
   auto decoded = Record::decode(bytes);
   CHECK(decoded.time == 1'800'000'401);
   CHECK(decoded.websockets == 5);
   CHECK(h.record(1'800'000'401) == decoded);  // what is sent is what is written
   // the first sample after a subscriber came sends the segments to everyone once
   until("the segments", [&] { return sink->count() == 4; });
   CHECK(sink->types()[3] == frame::segments);

   // unchanged segments are not sent again, however long
   for (std::uint64_t second = 402; second <= 425; ++second)
      h.tick((1'800'000'000 + second) * 1000);
   until("the records", [&] { return sink->count() == 4 + 24; });
   auto types = sink->types();
   CHECK(std::all_of(types.begin() + 4, types.end(), [](auto t) { return t == frame::record; }));
   // a change is sent, but not before 10 seconds have passed since the last frame
   {
      std::lock_guard l{h.state->mutex};
      (*h.state->segments)[1].freed = 6400;
   }
   h.tick(1'800'000'426'000);
   until("record and segments", [&] { return sink->count() == 4 + 24 + 2; });
   CHECK(slice(sink->types(), 28, 30) == std::vector<std::uint8_t>{frame::record, frame::segments});
   {
      std::lock_guard l{h.state->mutex};
      (*h.state->segments)[1].freed = 12800;
   }
   for (std::uint64_t second = 427; second <= 435; ++second)
      h.tick((1'800'000'000 + second) * 1000);
   until("nine records", [&] { return sink->count() == 30 + 9; });
   types = sink->types();
   CHECK(std::all_of(types.begin() + 30, types.end(), [](auto t) { return t == frame::record; }));
   h.tick(1'800'000'436'000);
   until("record and segments", [&] { return sink->count() == 39 + 2; });
   CHECK(slice(sink->types(), 39, 41) == std::vector<std::uint8_t>{frame::record, frame::segments});
   CHECK(slice(sink->frameAt(40), 17, 21) == le32(4u | 200 << 6));

   // a second subscriber, and one that is gone
   auto other = h.subscribe();
   until("its segments", [&] { return other->count() == 2; });
   CHECK(h.service->stats().subscribers == 2);
   sink->gone = true;
   h.tick(1'800'000'437'000);
   until("its record", [&] { return other->count() == 3; });
   CHECK(h.service->stats().subscribers == 1);
   CHECK(sink->count() == 41);  // nothing is sent to a connection that ended

   // the store's figures are not available: no segments for one who connects
   {
      std::lock_guard l{h.state->mutex};
      h.state->segments.reset();
   }
   auto third = h.subscribe();
   h.tick(1'800'000'438'000);
   until("its record", [&] { return third->count() == 2; });
   CHECK(third->types() == std::vector<std::uint8_t>{frame::backfill, frame::record});
}

TEST_CASE("health sampler: a subscriber that does not keep up is closed and the sampler goes on")
{
   Harness h(1'800'000'000'000);
   h.tick(1'800'000'001'000);
   auto slow    = h.subscribe();
   auto fine    = h.subscribe();
   slow->refuse = true;
   auto started = std::chrono::steady_clock::now();
   h.tick(1'800'000'002'000);
   until("the close", [&] { return slow->closedWith().has_value(); });
   CHECK(slow->closedWith() == "too slow");
   CHECK(std::chrono::steady_clock::now() - started < std::chrono::seconds(2));  // nobody waited
   h.tick(1'800'000'003'000);
   until("the other's records",
         [&]
         {
            auto types = fine->types();
            return std::count(types.begin(), types.end(), frame::record) == 2;
         });
   CHECK(h.service->stats().subscribers == 1);
   CHECK(!fine->closedWith());
   // one that cannot even take the backfill is closed at once
   auto never    = std::make_shared<TestSink>();
   never->refuse = true;
   h.service->subscribe(never);
   until("the close", [&] { return never->closedWith().has_value(); });
   CHECK(h.service->stats().subscribers == 1);
}

TEST_CASE("health sampler: turning the recorder off removes the file and the stream goes on from memory")
{
   Harness h(1'800'000'000'000);
   CHECK(h.opened.what == Ring::Opened::created);
   CHECK(h.service->span() == 600);
   CHECK(h.service->capacity() == 600);
   h.tick(1'800'000'001'000);
   h.tick(1'800'000'002'000);
   auto sink = h.subscribe();
   until("backfill and segments", [&] { return sink->count() == 2; });
   auto exists     = [&] { return std::filesystem::exists(h.path()); };
   auto recordOf   = [](const std::vector<std::uint8_t>& frame)
   {
      RecordBytes b;
      std::copy(frame.begin() + 1, frame.end(), b.begin());
      return Record::decode(b);
   };

   CHECK(h.service->setEnabled(false) == std::optional<bool>{true});  // it was on
   until("the notice", [&] { return sink->count() == 3; });
   CHECK(sink->frameAt(2) == unhex("047265636f72646572206f6666"));
   CHECK(!h.service->enabled());
   until("the file to go", [&] { return !exists(); });
   CHECK(h.service->span() == 600);
   CHECK(h.service->capacity() == 0);
   CHECK(!h.service->ring());
   CHECK(h.service->setEnabled(false) == std::optional<bool>{false});  // it was off already

   // the stream goes on: a record each second, written nowhere
   h.tick(1'800'000'003'000);
   until("the record and the segments", [&] { return sink->count() == 5; });
   CHECK(slice(sink->types(), 3, 5) == std::vector<std::uint8_t>{frame::record, frame::segments});
   auto live = recordOf(sink->frameAt(3));
   CHECK(live.time == 1'800'000'003);
   CHECK(live.seq == 2);
   CHECK(live.flags == flags::wasOff);
   {
      std::lock_guard l{h.state->mutex};
      h.state->sample.http.requests += 7;
   }
   h.tick(1'800'000'004'000);
   until("the record", [&] { return sink->count() == 6; });
   live = recordOf(sink->frameAt(5));
   CHECK(live.time == 1'800'000'004);
   CHECK(live.flags == 0);
   CHECK(live.requests == 7);
   CHECK(!exists());  // off means no file

   // a client that connects while it is off: no history, the segments, the notice
   auto late = h.subscribe();
   until("backfill, segments and notice", [&] { return late->count() == 3; });
   CHECK(late->types() ==
         std::vector<std::uint8_t>{frame::backfill, frame::segments, frame::notice});
   CHECK(late->frameAt(0) == std::vector<std::uint8_t>{frame::backfill, 0, 0, 0, 0});
   // a range: every bucket is empty
   RangePlan plan;
   REQUIRE(planRange(1'800'000'000, 1'800'000'004, 4, 600, plan) == nullptr);
   auto answer = bytesOf(h.service->range(plan));
   REQUIRE(answer.size() == 16 + 4 * bucketSize);
   CHECK(readLe(answer, 0, 8) == 1'800'000'000);
   CHECK(std::all_of(answer.begin() + 16, answer.end(), [](auto b) { return b == 0; }));

   // nobody listens any more: after the sample that finds it out, the sampler rests
   sink->gone = true;
   late->gone = true;
   h.tick(1'800'000'005'000);
   until("the subscribers to be forgotten", [&] { return h.service->stats().subscribers == 0; });
   auto taken  = h.state->samplesTaken.load();
   h.clock->ms = 1'800'000'010'000;
   h.settle();
   CHECK(h.state->samplesTaken == taken);  // off and nobody listens: nothing is sampled
   // one comes: the first record says that there was a pause
   auto again = h.subscribe();
   until("backfill, segments and notice", [&] { return again->count() == 3; });
   h.tick(1'800'000'011'000);
   until("the record", [&] { return again->count() >= 4; });
   live = recordOf(again->frameAt(3));
   CHECK(live.time == 1'800'000'011);
   CHECK(live.flags == flags::wasOff);

   // a node started with the recorder off (as its config file says after
   // the route): no file, and nothing is sampled
   h.stop();
   h.enabled = false;
   h.start();
   CHECK(!h.service->enabled());
   CHECK(!exists());
   h.clock->ms = 1'800'000'020'000;
   h.settle();
   CHECK(h.service->stats().records == 0);

   // on again, without a restart: a new, empty ring of the span
   CHECK(h.service->setEnabled(true) == std::optional<bool>{false});
   CHECK(h.service->capacity() == 600);
   until("the file",
         [&]
         {
            std::error_code ec;
            return std::filesystem::file_size(h.path(), ec) == 4096 + 600 * 384 && h.service->ring();
         });
   CHECK(h.service->enabled());
   h.tick(1'800'000'021'000);
   auto first = h.record(1'800'000'021);
   REQUIRE(first);
   CHECK(first->seq == 0);
   CHECK(first->flags == (flags::first | flags::wasOff));
   CHECK(!h.record(1'800'000'002));  // what was recorded before went with the file
   // off and on at once: still a ring removed and a new one made
   CHECK(h.service->setEnabled(false) == std::optional<bool>{true});
   CHECK(h.service->setEnabled(true) == std::optional<bool>{false});
   until("the new ring",
         [&]
         {
            auto ring = h.service->ring();
            return ring && ring->created() == 1'800'000'021;
         });
   h.tick(1'800'000'022'000);
   CHECK(h.record(1'800'000'022)->flags == flags::wasOff);
   CHECK(!h.record(1'800'000'021));  // gone with the ring that was removed
   h.tick(1'800'000'023'000);
   CHECK(h.record(1'800'000'023)->flags == 0);
   // and on after a restart
   h.stop();
   h.enabled = true;
   h.start();
   CHECK(h.opened.what == Ring::Opened::existing);
   CHECK(h.service->enabled());
   h.tick(1'800'000'024'000);
   CHECK(h.record(1'800'000'024)->flags == flags::first);

   // a node that starts with the recorder off removes the file it finds
   h.stop();
   h.enabled = false;
   writeFile(h.dir.path / "health.ring.resize", std::vector<std::uint8_t>{'x'});
   h.start();
   CHECK(!exists());
   CHECK(!std::filesystem::exists(h.dir.path / "health.ring.resize"));
}

TEST_CASE("health sampler: a span of zero is no record and cannot be turned on")
{
   Harness h(1'800'000'000'000);
   h.tick(1'800'000'001'000);
   h.stop();
   h.span = 0;
   h.start();
   CHECK(!std::filesystem::exists(h.path()));  // the file of the run before is removed
   CHECK(!h.service->enabled());
   CHECK(h.service->span() == 0);
   CHECK(h.service->capacity() == 0);
   CHECK(h.service->rangeSpan() == 604800);
   CHECK(!h.service->setEnabled(true));
   CHECK(!h.service->setRecorder(true));
   CHECK(h.service->setEnabled(false) == std::optional<bool>{false});
   h.settle();
   CHECK(!h.service->enabled());
   CHECK(!std::filesystem::exists(h.path()));
   // the stream works all the same
   auto sink = h.subscribe();
   until("backfill, segments and notice", [&] { return sink->count() == 3; });
   CHECK(sink->types() ==
         std::vector<std::uint8_t>{frame::backfill, frame::segments, frame::notice});
   h.tick(1'800'000'002'000);
   until("the record", [&] { return sink->count() >= 4; });
   CHECK(sink->types()[3] == frame::record);
   CHECK(!std::filesystem::exists(h.path()));
}

TEST_CASE("health sampler: a node started with another span keeps the records that fit")
{
   Harness h(1'800'000'000'000);
   for (std::uint64_t second = 1; second <= 300; ++second)
      h.tick((1'800'000'000 + second) * 1000);
   h.stop();
   // shorter
   h.span      = 120;
   h.clock->ms = 1'800'000'300'500;
   h.start();
   CHECK(h.opened.what == Ring::Opened::resized);
   CHECK(h.opened.from == 600);
   CHECK(h.opened.kept == 120);
   CHECK(std::filesystem::file_size(h.path()) == 4096 + 120 * 384);
   CHECK(h.service->capacity() == 120);
   h.tick(1'800'000'301'000);
   auto sink     = h.subscribe();
   auto backfill = sink->frameAt(0);
   REQUIRE(backfill.size() == 5 + 120 * recordSize);
   for (std::size_t i = 0; i < 120; ++i)
      REQUIRE(readLe(backfill, 5 + i * recordSize, 8) == 1'800'000'182 + i);
   CHECK(h.record(1'800'000'301)->flags == flags::first);
   h.stop();
   // longer
   h.span = 3600;
   h.start();
   CHECK(h.opened.what == Ring::Opened::resized);
   CHECK(h.opened.from == 120);
   CHECK(h.opened.kept == 120);
   CHECK(std::filesystem::file_size(h.path()) == 4096 + 3600 * 384);
   for (std::uint64_t second = 182; second <= 301; ++second)
      REQUIRE(h.record(1'800'000'000 + second));
   CHECK(!h.record(1'800'000'181));
}

TEST_CASE("health sampler: the recorder's setting is written where the node reads it, or the change says not")
{
   Harness           h(1'800'000'000'000);
   std::vector<bool> written;
   bool              fail = false;
   h.service->setPersist(
       [&](bool enabled)
       {
          if (fail)
             throw std::runtime_error("read-only");
          written.push_back(enabled);
       });
   auto change = h.service->setRecorder(true);  // on when it is on
   REQUIRE(change);
   CHECK((!change->removed && change->persisted));
   change = h.service->setRecorder(false);
   REQUIRE(change);
   CHECK((change->removed && change->persisted));
   change = h.service->setRecorder(false);  // off when it is off: nothing was removed
   REQUIRE(change);
   CHECK((!change->removed && change->persisted));
   CHECK(written == std::vector<bool>{true, false, false});
   until("the file to go", [&] { return !std::filesystem::exists(h.path()); });
   // the config file cannot be written: the setting holds until the node stops
   fail   = true;
   change = h.service->setRecorder(true);
   REQUIRE(change);
   CHECK((!change->removed && !change->persisted));
   CHECK(h.service->enabled());
   change = h.service->setRecorder(false);
   REQUIRE(change);
   CHECK((change->removed && !change->persisted));
   CHECK(!h.service->enabled());
   CHECK(written.size() == 3);
}

TEST_CASE("health sampler: info is there once the store's sizes are set, with the setting")
{
   Harness h(1'800'000'000'000);
   CHECK(!h.service->info());
   h.service->setStoreSizes({.segment_size             = 32u << 20,
                             .compact_threshold        = 16u << 20,
                             .compact_threshold_pinned = 4u << 20});
   auto text = [&]
   {
      auto body = h.service->info();
      REQUIRE(body);
      return std::string(body->begin(), body->end());
   };
   CHECK(text() == R"({"version":1,"recordSize":384,"capacity":600,"segmentSize":33554432,)"
                   R"("compactThreshold":16777216,"compactThresholdPinned":4194304,"enabled":true})");
   // off: the node holds no ring, and `span` is what turning it on would make
   h.service->setEnabled(false);
   CHECK(text() == R"({"version":1,"recordSize":384,"capacity":0,"segmentSize":33554432,)"
                   R"("compactThreshold":16777216,"compactThresholdPinned":4194304,"enabled":false,)"
                   R"("span":600})");
   h.service->setEnabled(true);
   CHECK(text().ends_with(R"("capacity":600,"segmentSize":33554432,"compactThreshold":16777216,)"
                          R"("compactThresholdPinned":4194304,"enabled":true})"));
}

TEST_CASE("health sampler: a file that is not a ring is put aside when the service starts")
{
   Harness h(1'800'000'000'000);
   h.stop();
   std::vector<std::uint8_t> other = {'n', 'o', 't', ' ', 'a', ' ', 'r', 'i', 'n', 'g'};
   writeFile(h.path(), other);
   h.start();
   auto aside = h.dir.path / "health.ring.bad-1800000000";
   CHECK(h.opened.what == Ring::Opened::replaced);
   CHECK(std::string(h.opened.why) == "shorter than a header");
   CHECK(h.opened.aside == aside);
   CHECK(readFile(aside) == other);
   h.tick(1'800'000'001'000);
   CHECK(h.record(1'800'000'001));
}

TEST_CASE("health sampler: a range is answered from the ring while the sampler runs")
{
   Harness h(1'800'000'000'000);
   for (std::uint64_t second = 1; second <= 20; ++second)
   {
      {
         std::lock_guard l{h.state->mutex};
         h.state->sample.http.requests += second;
      }
      h.tick((1'800'000'000 + second) * 1000);
   }
   RangePlan plan;
   REQUIRE(planRange(1'800'000'001, 1'800'000'021, 4, 600, plan) == nullptr);
   auto answer = bytesOf(h.service->range(plan));
   REQUIRE(answer.size() == 16 + 4 * bucketSize);
   // the second bucket: seconds 6..=10, whose requests were 6, 7, 8, 9, 10
   auto at = 16 + bucketSize;
   CHECK(readLe(answer, at, 4) == 5);
   RecordBytes mean;
   std::copy(answer.begin() + at + 8 + 2 * recordSize, answer.begin() + at + 8 + 3 * recordSize,
             mean.begin());
   CHECK(Record::decode(mean).time == 1'800'000'006);
   CHECK(Record::decode(mean).requests == 8);
}

TEST_CASE("health sources: the system's figures are there on this platform")
{
   auto process = sys::process();
   CHECK(process.cpuUserUs + process.cpuSystemUs > 0);
   CHECK(process.threads >= 1);
   CHECK(process.io.has_value());
   auto machine = sys::machine();
   REQUIRE(machine.memoryMib);
   CHECK(machine.memoryMib->first >= machine.memoryMib->second);
   CHECK(machine.memoryMib->first > 0);
   CHECK(machine.loadX100.has_value());
   auto volume = sys::volume(std::filesystem::temp_directory_path());
   REQUIRE(volume);
   CHECK(volume->first >= volume->second);
   CHECK(volume->first > 0);
   CHECK(!sys::volume("/nonexistent-health-test-directory"));
   CHECK(sys::cpus() >= 1);
   CHECK(sys::storeClockMs() > 0);

   // The memory measurement is reused for 100 times what it cost
   int           measured = 0;
   SystemSources sources(std::nullopt, std::filesystem::temp_directory_path(),
                         [&]() -> std::optional<std::array<std::uint64_t, 6>>
                         {
                            ++measured;
                            std::this_thread::sleep_for(std::chrono::milliseconds(2));
                            return std::array<std::uint64_t, 6>{1, 2, 3, 4, 5, 6};
                         });
   auto          a = sources.sample();
   auto          b = sources.sample();
   REQUIRE(a.process.memory);
   CHECK((*a.process.memory)[5] == 6);
   CHECK(b.process.memory == a.process.memory);
   CHECK(measured == 1);
   CHECK(!a.store);  // no store: the record says so
   // (the measurement slept 2 ms, and longer on a busy machine: it is due
   // again 100 times that later, whatever that was)
   auto deadline = std::chrono::steady_clock::now() + std::chrono::seconds(20);
   while (measured == 1 && std::chrono::steady_clock::now() < deadline)
   {
      std::this_thread::sleep_for(std::chrono::milliseconds(20));
      (void)sources.sample();
   }
   CHECK(measured == 2);
   std::vector<frame::Segment> segments;
   CHECK(!sources.segments(segments));
}

// Not run by default: what one sample of the system's figures costs on this
// machine without the memory measurement and without a store
// (HealthTests "[.cost]").
TEST_CASE("health sources: the cost of a sample", "[.cost]")
{
   SystemSources sources(std::nullopt, std::filesystem::temp_directory_path(), {});
   (void)sources.sample();
   const int n     = 2000;
   auto      start = std::chrono::steady_clock::now();
   for (int i = 0; i < n; ++i)
      (void)sources.sample();
   auto ns = std::chrono::duration_cast<std::chrono::nanoseconds>(
                 std::chrono::steady_clock::now() - start)
                 .count();
   WARN("one sample without memory and store: " << ns / n << " ns");
   Record r;
   start = std::chrono::steady_clock::now();
   std::uint64_t sum = 0;
   for (int i = 0; i < n; ++i)
   {
      r.time = static_cast<std::uint64_t>(i) + 1;
      sum += r.encode()[14];
   }
   ns = std::chrono::duration_cast<std::chrono::nanoseconds>(std::chrono::steady_clock::now() -
                                                              start)
            .count();
   WARN("one record encoded: " << ns / n << " ns (" << sum << ")");
}
