// The health record, ring, range and frames (gofractally/psibase#2396)
// against the example files of doc/node-files/vectors/health/, which the
// Rust node writes (rust/node/psinode-native/tests/health_vectors.rs). This
// is the proof that the two nodes agree: it fails if a field offset, the
// check, a rule of the record or a rule of the reduction differs.

#include <psibase/HealthRecord.hpp>
#include <psibase/HealthReduce.hpp>
#include <psibase/HealthRing.hpp>
#include <psibase/HealthSample.hpp>

#include <catch2/catch_test_macros.hpp>
#include <rapidjson/document.h>

#include <unistd.h>
#include <cerrno>
#include <cstring>
#include <fstream>
#include <map>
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
      auto                      header = Ring::header(Ring::testCapacity, base - 100, true);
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
   CHECK(Ring::headerFault(std::span{file}.first(Ring::headerSize), 16) == nullptr);
   CHECK(file[32] == 1);
   auto header = Ring::header(Ring::testCapacity, base - 100, true);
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
   CHECK(ring.enabled());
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
      CHECK(ring.enabled());
      ring.setEnabled(false);
      Record r;
      r.time = 1'800'000'123;
      r.seq  = 7;
      ring.write(r.encode());
   }
   Ring::OpenResult opened;
   Ring             ring(path, Ring::fullCapacity, 1'800'000'500, &opened);
   CHECK(opened.what == Ring::Opened::existing);
   CHECK(!ring.enabled());  // the setting is the file's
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
      auto                      h = Ring::header(capacity, 5, true);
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
       {"another capacity", headerWith(Ring::fullCapacity, [](auto&) {})},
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
      CHECK(ring.enabled());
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
   auto g                = recorder.record(111, big, false);
   CHECK(g.blocks_applied == 0xffffffffu);
   CHECK(g.peers == 0xffff);
   CHECK(g.http_connections == 0xffff);
   CHECK(g.threads == 0xffff);
}
