// State deltas (psibase/stateDelta.hpp) against the vectors both nodes read
// (doc/consensus/vectors/state-deltas.json, and state-delta-merge.json when
// it is there), the worked examples of the book's "The merge", and the
// schedule's own rules.
#include <psibase/stateDelta.hpp>

#include <catch2/catch_all.hpp>
#include <rapidjson/document.h>

#include <unistd.h>
#include <filesystem>
#include <fstream>
#include <iterator>
#include <map>
#include <set>
#include <string>

using namespace psibase;
using namespace psibase::state_delta;

namespace
{
   Bytes unhex(std::string_view text)
   {
      auto digit = [](char c) -> unsigned
      { return c <= '9' ? c - '0' : (c | 0x20) - 'a' + 10; };
      Bytes out;
      for (std::size_t i = 0; i + 1 < text.size(); i += 2)
         out.push_back(static_cast<unsigned char>(digit(text[i]) << 4 | digit(text[i + 1])));
      return out;
   }
   std::string hex(View bytes)
   {
      static const char digits[] = "0123456789abcdef";
      std::string       out;
      for (auto b : bytes)
      {
         out += digits[b >> 4];
         out += digits[b & 15];
      }
      return out;
   }
   Bytes key(std::string_view text)
   {
      return Bytes(text.begin(), text.end());
   }

   // One delta of one key in the service database
   Bytes one(std::uint32_t first, std::uint32_t last, Kind kind, std::string_view valueHex = "")
   {
      Writer out{first, last};
      auto   k = key("k");
      auto   v = unhex(valueHex);
      if (kind == Kind::put)
         out.put(0, k, v);
      else if (kind == Kind::remove)
         out.remove(0, k);
      else
         out.part(0, k, v);
      return out.finish();
   }
   Bytes merged(std::vector<Bytes> inputs, bool toBase = false)
   {
      std::vector<View> views(inputs.begin(), inputs.end());
      return merge(views, toBase);
   }
   Bytes none(std::uint32_t first, std::uint32_t last)
   {
      return Writer{first, last}.finish();
   }

   // ---- the schedule, with made-up sizes ----

   FileId made(std::uint64_t size)
   {
      Checksum256 id;
      id.fill(static_cast<Checksum256::value_type>(size));
      return fileIdOf(Ref{id, size}, size);
   }

   // `%first-%last:%kind`, `*` if reserved; `b` is the base
   std::string shape(const Schedule& schedule)
   {
      std::string out;
      for (const auto& e : schedule.entries)
      {
         if (!out.empty())
            out += ' ';
         out += std::to_string(e.first) + "-" + std::to_string(e.last) + ":" +
                (e.rank.base ? std::string("b") : std::to_string(e.rank.level)) +
                (e.reserved ? "*" : "");
      }
      return out;
   }

   // The rule alone: every level-L delta is 100 bytes and a merged one
   // is the sum of its inputs
   template <typename See>
   void runRule(Parameters params, std::uint32_t checkpoints, See&& see)
   {
      Schedule schedule{params};
      for (std::uint32_t i = 0; i < checkpoints; ++i)
      {
         const auto checkpoint = static_cast<std::uint32_t>(schedule.nextCheckpoint());
         for (const auto& decided : schedule.due(checkpoint))
         {
            // a result takes its place at its checkpoint
            REQUIRE(decided.place == checkpoint);
            std::uint64_t size = 0;
            for (const auto& input : schedule.inputsOf(decided))
            {
               size += input.file.ref.size;
               REQUIRE(input.reserved);
            }
            REQUIRE(size == decided.bytes);
            schedule.place(decided, made(size));
         }
         const auto [first, last] = params.rangeAt(checkpoint);
         schedule.stand(first, last, made(100));
         const auto decided = schedule.decideAt(checkpoint);
         schedule.done(checkpoint);
         // the ranges adjoin, from the first block to the checkpoint
         REQUIRE(schedule.entries.front().first == firstBlock);
         REQUIRE(schedule.entries.back().last == checkpoint);
         for (std::size_t j = 1; j < schedule.entries.size(); ++j)
            REQUIRE(schedule.entries[j - 1].last + 1 == schedule.entries[j].first);
         // every reserved entry is the input of one decided merge
         for (const auto& entry : schedule.entries)
         {
            const auto within = std::ranges::count_if(
                schedule.decided,
                [&](const Decided& d) { return d.first <= entry.first && entry.last <= d.last; });
            REQUIRE(within == (entry.reserved ? 1 : 0));
         }
         REQUIRE(Schedule::fromText(schedule.toText()) == schedule);
         see(checkpoint, schedule, decided);
      }
   }

   // ---- the schedule with its files ----

   struct TempDir
   {
      TempDir()
      {
         static int n = 0;
         path = std::filesystem::temp_directory_path() /
                ("psibase-state-delta-tests-" + std::to_string(::getpid()) + "-" +
                 std::to_string(n++));
         std::filesystem::remove_all(path);
         std::filesystem::create_directories(path);
      }
      ~TempDir()
      {
         std::error_code ec;
         std::filesystem::remove_all(path, ec);
      }
      std::filesystem::path path;
   };

   Bytes readFile(const std::filesystem::path& path)
   {
      std::ifstream in{path, std::ios::binary};
      REQUIRE(in.good());
      return Bytes{std::istreambuf_iterator<char>{in}, std::istreambuf_iterator<char>{}};
   }
   std::string readText(const std::filesystem::path& path)
   {
      auto bytes = readFile(path);
      return std::string(bytes.begin(), bytes.end());
   }
   // The names of the files of a directory
   std::set<std::string> filesOf(const std::filesystem::path& path)
   {
      std::set<std::string> names;
      if (std::filesystem::exists(path))
         for (const auto& entry : std::filesystem::directory_iterator{path})
            names.insert(entry.path().filename().string());
      return names;
   }

   // The delta of block n of a made-up chain: it puts one row under its
   // own key, removes the row of the block four before it and changes a
   // row every block changes
   Bytes rowKey(std::uint32_t n)
   {
      return Bytes{'r', static_cast<unsigned char>(n >> 8), static_cast<unsigned char>(n)};
   }
   Bytes rowValue(std::uint32_t n, std::size_t first)
   {
      return Bytes(n == 2 ? first : 100, static_cast<unsigned char>(n));
   }
   Bytes counter(std::uint32_t n)
   {
      Bytes value(64, 0);
      for (int i = 0; i < 4; ++i)
         value[60 + i] = static_cast<unsigned char>(n >> (8 * i));
      return value;
   }
   Bytes chainDelta(std::uint32_t n, std::size_t first = 100)
   {
      std::vector<Change> changes;
      // (database 1, then keys in order: "c" before "r...")
      Change count;
      count.database = 1;
      count.key      = key("c");
      if (n > 2)
         count.before = counter(n - 1);
      count.after = counter(n);
      changes.push_back(count);
      if (n >= 6)
      {
         Change gone;
         gone.database = 1;
         gone.key      = rowKey(n - 4);
         gone.before   = rowValue(n - 4, first);
         changes.push_back(gone);
      }
      Change row;
      row.database = 1;
      row.key      = rowKey(n);
      row.after    = rowValue(n, first);
      changes.push_back(row);
      return blockDelta(n, changes);
   }
   // The delta of blocks first to last of that chain, by the merge of
   // every block's
   Bytes rangeDelta(std::uint32_t first, std::uint32_t last, bool toBase, std::size_t firstSize = 100)
   {
      std::vector<Bytes> deltas;
      for (std::uint32_t n = first; n <= last; ++n)
         deltas.push_back(chainDelta(n, firstSize));
      if (deltas.size() == 1 && !toBase)
         return deltas.front();
      return merged(deltas, toBase);
   }

   struct MergedChain
   {
      std::vector<std::string> lines;   // `<checkpoint>: <first>-<last> ...`
      std::vector<SetAt>       sets;
      std::vector<std::string> states;  // the state text after each checkpoint
   };
   // Runs `merger` over the made-up chain to block `blocks`, a step of
   // work between checkpoints if `workBetween`
   MergedChain runChain(Merger&       merger,
                        std::uint32_t blocks,
                        std::size_t   firstSize   = 100,
                        bool          workBetween = false)
   {
      MergedChain result;
      for (;;)
      {
         const auto next = merger.schedule.nextCheckpoint();
         if (next > blocks)
            break;
         if (workBetween)
            while (merger.work(1))
            {
            }
         auto set = merger.checkpoint(static_cast<std::uint32_t>(next),
                                      [&](std::uint32_t n) { return chainDelta(n, firstSize); });
         std::string line = std::to_string(set.checkpoint) + ":";
         for (const auto& entry : set.entries)
            line += " " + std::to_string(entry.first) + "-" + std::to_string(entry.last);
         result.lines.push_back(line);
         // What a set names is the delta of its range: its file has the
         // bytes of the merge of every block's delta, into the base for
         // the base, and the id, size and Tsize of those bytes
         for (const auto& entry : set.entries)
         {
            const auto bytes = readFile(fileOf(merger.mergedDirectory(), entry.file.ref.id));
            CHECK(bytes == rangeDelta(entry.first, entry.last, entry.rank.base, firstSize));
            CHECK(fileId(bytes) == entry.file);
         }
         CHECK(set.directory == setDirectory(set.entries));
         CHECK(set.id == sha256(set.directory.data(), set.directory.size()));
         CHECK(merger.set() == std::optional{set});
         result.sets.push_back(set);
         result.states.push_back(merger.stateText());
      }
      return result;
   }
}  // namespace

TEST_CASE("a block's delta: the canonical bytes and the id", "[state-delta]")
{
   std::ifstream in{PSIBASE_STATE_DELTA_VECTORS, std::ios::binary};
   REQUIRE(in.good());
   std::string text{std::istreambuf_iterator<char>{in}, std::istreambuf_iterator<char>{}};
   rapidjson::Document doc;
   doc.Parse(text.data(), text.size());
   REQUIRE(!doc.HasParseError());
   std::size_t count = 0;
   for (const auto& v : doc["vectors"].GetArray())
   {
      INFO(v["name"].GetString());
      std::vector<Change> changes;
      for (const auto& c : v["changes"].GetArray())
      {
         Change change{c["database"].GetUint(), unhex(c["key"].GetString()), {}, {}};
         if (c["before"].IsString())
            change.before = unhex(c["before"].GetString());
         if (c["after"].IsString())
            change.after = unhex(c["after"].GetString());
         changes.push_back(std::move(change));
      }
      auto delta = blockDelta(v["block"].GetUint(), changes);
      CHECK(hex(delta) == v["delta"].GetString());
      CHECK(delta.size() == v["size"].GetUint64());
      auto id = fileId(delta);
      CHECK(hex(id.ref.id) == v["id"].GetString());
      CHECK(site_files::cidToString(id.cid) == v["cid"].GetString());

      // Read back: the kinds, and the same bytes when written again
      Reader      reader{delta};
      Writer      again{reader.first(), reader.last()};
      std::size_t i = 0;
      while (auto r = reader.next())
      {
         REQUIRE(i < v["records"].Size());
         std::string kind = v["records"][i++].GetString();
         CHECK(kind == (r->kind == Kind::put ? "put" : r->kind == Kind::remove ? "remove" : "part"));
         if (r->kind == Kind::put)
            again.put(r->database, r->key, r->body);
         else if (r->kind == Kind::remove)
            again.remove(r->database, r->key);
         else
            again.part(r->database, r->key, decodeRuns(r->body, r->valueLength));
      }
      CHECK(i == v["records"].Size());
      CHECK(again.finish() == delta);
      ++count;
   }
   CHECK(count == 12);

   // `refusedWhenApplied`: deltas a node refuses to apply
   // (doc/consensus/state-deltas.md, section 14, rule 10). Each is applied
   // to a store in PsitriDatabaseTests ("a delta with events0 is refused
   // when it is applied"). Here, as in the Rust node's the_vectors
   // (rust/node/psinode-native/src/state_delta.rs): the bytes are those
   // of the changes, with their size and id; a reader reads them to the
   // end; every record is of a database the form defines; and one at
   // least is of the database that is no part of the chain's state.
   REQUIRE(doc.HasMember("refusedWhenApplied"));
   const auto& refused = doc["refusedWhenApplied"];
   REQUIRE(refused.Size() >= 4);
   for (const auto& v : refused.GetArray())
   {
      INFO(v["name"].GetString());
      CHECK(std::string{v["applied"].GetString()} == "refused");
      std::vector<Change> changes;
      for (const auto& c : v["changes"].GetArray())
      {
         Change change{c["database"].GetUint(), unhex(c["key"].GetString()), {}, {}};
         if (c["before"].IsString())
            change.before = unhex(c["before"].GetString());
         if (c["after"].IsString())
            change.after = unhex(c["after"].GetString());
         changes.push_back(std::move(change));
      }
      const auto delta = blockDelta(v["block"].GetUint(), changes);
      CHECK(hex(delta) == v["delta"].GetString());
      CHECK(delta.size() == v["size"].GetUint64());
      CHECK(hex(fileId(delta).ref.id) == v["id"].GetString());
      const auto  file = unhex(v["delta"].GetString());
      Reader      reader{file};
      std::size_t records = 0, notCovered = 0;
      while (auto r = reader.next())
      {
         ++records;
         const auto database = databaseOf(r->database);
         REQUIRE(database.has_value());
         if (!isCovered(*database))
         {
            CHECK(r->database == dbEvents0);
            ++notCovered;
         }
      }
      CHECK(records == v["changes"].Size());
      CHECK(notCovered > 0);
   }
   // No case of the other list has such a record
   for (const auto& v : doc["vectors"].GetArray())
      for (const auto& c : v["changes"].GetArray())
         CHECK(c["database"].GetUint() != dbEvents0);
}

TEST_CASE("bytes that are not a delta are refused", "[state-delta]")
{
   auto good = one(5, 5, Kind::put, "aa");
   CHECK_NOTHROW(Reader{good}.next());
   auto read = [](Bytes bytes)
   {
      Reader reader{bytes};
      while (reader.next())
      {
      }
   };
   auto bad = good;
   bad[0]   = 'Q';
   CHECK_THROWS_AS(read(bad), Fault);
   bad = good;
   bad.push_back(0);  // after the end
   CHECK_THROWS_AS(read(bad), Fault);
   bad = good;
   bad.pop_back();  // no end
   CHECK_THROWS_AS(read(bad), Fault);
   // database 6 is not one a delta covers (0 native, 1 service, 2..5 the index databases)
   CHECK_THROWS_AS(read(unhex("5053534401050000000500000001060000000201" "6b" "00" "00")), Fault);
   CHECK_NOTHROW(read(unhex("5053534401050000000500000001050000000201" "6b" "00" "00")));
   // keys out of order
   CHECK_THROWS_AS(read(unhex("505353440105000000050000000100000000" "03016b" "03016a" "00")), Fault);
   // a length not in its shortest form
   CHECK_THROWS_AS(read(unhex("505353440105000000050000000100000000" "0381006b" "00")), Fault);
   // runs that are not the run rule's: a literal run that begins with a zero byte
   CHECK_THROWS_AS(decodeRuns(unhex("00020001"), 2, true), Fault);
   CHECK(decodeRuns(unhex("00020001"), 2) == unhex("0001"));
   // ... and two runs where one literal run goes over the gap
   CHECK_THROWS_AS(decodeRuns(unhex("0001ff" "0101ff"), 3, true), Fault);
   CHECK_THROWS_AS(decodeRuns(unhex("0001ff" "0101ff"), 4), Fault);
   CHECK(decodeRuns(unhex("0003ff00ff"), 3) == unhex("ff00ff"));
}

TEST_CASE("the merge: the worked examples", "[state-delta][merge]")
{
   // Hidden: put aaaa, part, remove, put bb -> put bb
   CHECK(merged({one(2, 2, Kind::put, "aaaa"), one(3, 3, Kind::part, "00ff"),
                 one(4, 4, Kind::remove), one(5, 5, Kind::put, "bb")}) ==
         one(2, 5, Kind::put, "bb"));
   // Applied
   CHECK(merged({one(2, 2, Kind::put, "01020304"), one(3, 3, Kind::part, "0000ff00"),
                 one(4, 4, Kind::part, "0f000000")}) == one(2, 4, Kind::put, "0e02fc04"));
   // Joined
   CHECK(merged({one(2, 2, Kind::part, "0000ff00"), one(3, 3, Kind::part, "0f000000")}) ==
         one(2, 3, Kind::part, "0f00ff00"));
   // Cancelled: a record with no literal bytes
   auto cancelled = merged({one(2, 2, Kind::part, "0000ff00"), one(3, 3, Kind::part, "0000ff00")});
   CHECK(cancelled == one(2, 3, Kind::part, "00000000"));
   CHECK(hex(cancelled) == "50535344010200000003000000" "0100000000" "04016b04" "0400" "00");
   // Into the base: a put in the base, then a remove: no record
   CHECK(merged({one(2, 2, Kind::put, "aaaa"), one(3, 3, Kind::remove)}, true) == none(2, 3));
   CHECK(merged({one(2, 2, Kind::put, "aaaa"), one(3, 3, Kind::remove)}, false) ==
         one(2, 3, Kind::remove));
   // Refused: remove, part
   CHECK_THROWS_AS(merged({one(2, 2, Kind::remove), one(3, 3, Kind::part, "00ff")}), Fault);
   // Refused: lengths differ
   CHECK_THROWS_AS(merged({one(2, 2, Kind::put, "aaaa"), one(3, 3, Kind::part, "0000ff")}), Fault);
   // One input: refused, but for the base
   CHECK_THROWS_AS(merged({none(2, 2)}), Fault);
   CHECK(merged({one(2, 3, Kind::remove)}, true) == none(2, 3));
   CHECK_THROWS_AS(merged({one(2, 2, Kind::part, "00ff"), one(3, 3, Kind::part, "0000ff")}), Fault);
   // Refused: into the base, a part with no put beneath it
   CHECK_THROWS_AS(merged({none(2, 2), one(3, 3, Kind::part, "00ff")}, true), Fault);
   // Refused: ranges that do not adjoin
   CHECK_THROWS_AS(merged({none(2, 2), none(4, 4)}), Fault);
   CHECK_THROWS_AS(merged({none(3, 3), none(2, 2)}), Fault);
   // A part of no bytes over a put of no bytes
   CHECK(merged({one(2, 2, Kind::put, ""), one(3, 3, Kind::part, "")}) == one(2, 3, Kind::put, ""));
}

TEST_CASE("the merge: the vectors both nodes read", "[state-delta][merge]")
{
   std::ifstream in{PSIBASE_STATE_DELTA_MERGE_VECTORS, std::ios::binary};
   REQUIRE(in.good());
   std::string text{std::istreambuf_iterator<char>{in}, std::istreambuf_iterator<char>{}};
   rapidjson::Document doc;
   doc.Parse(text.data(), text.size());
   REQUIRE(!doc.HasParseError());
   std::size_t count = 0;
   for (const auto& v : doc["vectors"].GetArray())
   {
      INFO(v["name"].GetString());
      std::vector<Bytes> inputs;
      for (const auto& input : v["inputs"].GetArray())
         inputs.push_back(unhex(input.GetString()));
      std::vector<View> views(inputs.begin(), inputs.end());
      if (v["refused"].GetBool())
         CHECK_THROWS_AS(merge(views, v["toBase"].GetBool()), Fault);
      else
      {
         auto output = merge(views, v["toBase"].GetBool());
         CHECK(hex(output) == v["output"].GetString());
         CHECK(output.size() == v["size"].GetUint64());
         CHECK(hex(fileId(output).ref.id) == v["id"].GetString());
      }
      ++count;
   }
   CHECK(count == 49);
}

TEST_CASE("the merge: grouping does not matter, keys interleave", "[state-delta][merge]")
{
   auto make = [](std::uint32_t block, std::uint32_t seed)
   {
      // Rows over two databases; which rows, and how, depend on the seed
      Writer out{block, block};
      for (std::uint32_t database : {0u, 2u})
         for (unsigned char k = 0; k < 40; ++k)
         {
            auto  h = (seed * 2654435761u + k * 40503u + database * 97u) >> 7;
            Bytes rowKey{static_cast<unsigned char>(k / 5), k};
            if (k % 5 == 0)
               rowKey.pop_back();  // a key that begins longer ones
            switch (h % 5)
            {
               case 0:
                  out.put(database, rowKey, Bytes(8, static_cast<unsigned char>(h >> 3)));
                  break;
               case 1:
                  out.remove(database, rowKey);
                  break;
               case 2:
               {
                  Bytes x(8, 0);
                  x[(h >> 3) % 8] = static_cast<unsigned char>(h | 1);
                  out.part(database, rowKey, x);
                  break;
               }
               default:
                  break;  // not written in this block
            }
         }
      return out.finish();
   };
   // A put under everything, so that no part meets a remove or nothing
   Writer base{2, 2};
   for (std::uint32_t database : {0u, 2u})
      for (unsigned char k = 0; k < 40; ++k)
      {
         Bytes rowKey{static_cast<unsigned char>(k / 5), k};
         if (k % 5 == 0)
            rowKey.pop_back();
         base.put(database, rowKey, Bytes(8, k));
      }
   // Blocks whose parts never follow a remove: a remove is followed by a put first
   std::vector<Bytes> deltas{base.finish()};
   for (std::uint32_t b = 3; deltas.size() < 9; ++b)
   {
      auto candidate = make(static_cast<std::uint32_t>(deltas.size() + 2), b);
      auto all       = deltas;
      all.push_back(candidate);
      try
      {
         merged(all);
         deltas.push_back(candidate);
      }
      catch (const Fault&)
      {
      }
      REQUIRE(b < 2000);
   }
   auto all = merged(deltas);
   CHECK(Reader{all}.first() == 2);
   CHECK(Reader{all}.last() == 10);
   // Two at a time from the left, from the right, and in threes
   auto left = deltas[0];
   for (std::size_t i = 1; i < deltas.size(); ++i)
      left = merged({left, deltas[i]});
   CHECK(left == all);
   auto right = deltas.back();
   for (std::size_t i = deltas.size() - 1; i-- > 0;)
      right = merged({deltas[i], right});
   CHECK(right == all);
   CHECK(merged({merged({deltas[0], deltas[1], deltas[2]}),
                 merged({deltas[3], deltas[4], deltas[5]}),
                 merged({deltas[6], deltas[7], deltas[8]})}) == all);
   // Into the base: no remove, no part
   auto   asBase = merged(deltas, true);
   Reader reader{asBase};
   while (auto r = reader.next())
      CHECK(r->kind == Kind::put);
}

TEST_CASE("the delta set: names, order, the id", "[state-delta][set]")
{
   CHECK(entryName(2, 255) == "00000002-000000ff");
   auto a = fileId(none(2, 255));
   auto b = fileId(none(256, 511));
   std::vector<SetEntry> set{{2, 255, a}, {256, 511, b}};
   auto                  block = setBlock(set);
   // Two links of a raw id, a name of 17 bytes and a Tsize of 14, then the directory's data
   std::string link = "12" "3b" "0a24" "01551220";
   CHECK(hex(block) == link + hex(a.ref.id) + "1211" + hex(key("00000002-000000ff")) + "180e" +
                           link + hex(b.ref.id) + "1211" + hex(key("00000100-000001ff")) + "180e" +
                           "0a020801");
   CHECK(setId(set) == sha256(block.data(), block.size()));
   std::vector<SetEntry> reversed{set[1], set[0]};
   CHECK(setBlock(reversed) == block);
}

// The twins of the tests of rust/node/psinode-native/src/state_delta_set.rs.
TEST_CASE("which ranges are merged: the schedule with a fan-out of four",
          "[state-delta][schedule]")
{
   std::vector<std::string> seen;
   runRule({.fanOut = 4, .lowestLevel = 1, .rate = 100000000}, 13,
           [&](std::uint32_t checkpoint, const Schedule& schedule, const std::vector<Decided>&)
           { seen.push_back(std::to_string(checkpoint) + ": " + shape(schedule)); });
   CHECK(seen == std::vector<std::string>{
                     // no base: the rule for it holds at once, over the one delta
                     "3: 2-3:1*",
                     "7: 2-3:b* 4-7:1*",
                     "11: 2-7:b* 8-11:1*",
                     "15: 2-11:b 12-15:1",
                     "19: 2-11:b* 12-15:1* 16-19:1*",
                     "23: 2-19:b 20-23:1",
                     "27: 2-19:b 20-23:1 24-27:1",
                     "31: 2-19:b* 20-23:1* 24-27:1* 28-31:1*",
                     "35: 2-31:b 32-35:1",
                     "39: 2-31:b 32-35:1 36-39:1",
                     "43: 2-31:b 32-35:1 36-39:1 40-43:1",
                     // four of level 1 stand: level 2 is decided; the base's run is empty
                     "47: 2-31:b 32-35:1* 36-39:1* 40-43:1* 44-47:1*",
                     "51: 2-31:b* 32-47:2* 48-51:1*",
                 });
}

TEST_CASE("which ranges are merged: a result takes its place at the first checkpoint the rate allows",
          "[state-delta][schedule]")
{
   // 100 bytes a level-1 delta, 30 bytes a block: a merge of 400 bytes is
   // 14 blocks, so the first checkpoint at 47 + 14 or after: 63.
   struct Placed
   {
      std::uint32_t checkpoint, first, last;
      Rank          rank;
      std::uint32_t place;
      bool          operator==(const Placed&) const = default;
   };
   std::vector<Placed> places;
   runRule({.fanOut = 4, .lowestLevel = 1, .rate = 30}, 40,
           [&](std::uint32_t checkpoint, const Schedule&, const std::vector<Decided>& decided)
           {
              for (const auto& d : decided)
              {
                 CHECK(d.place > checkpoint);
                 const auto least = std::uint64_t(checkpoint) + (d.bytes + 29) / 30;
                 CHECK(d.place >= least);
                 CHECK(d.place < least + 4);
                 CHECK((d.place + 1) % 4 == 0);
                 places.push_back({checkpoint, d.first, d.last, d.rank, d.place});
              }
           });
   // the first base: 100 bytes, 4 blocks: decided at 3, in place at 7
   REQUIRE(!places.empty());
   CHECK(places[0] == Placed{3, 2, 3, Rank::theBase(), 7});
   CHECK(std::ranges::any_of(places, [](const Placed& p) { return p.rank == Rank::of(2); }));
   // a level and a move of the base decided at one checkpoint
   CHECK(std::ranges::find(places, Placed{47, 32, 47, Rank::of(2), 63}) != places.end());
   CHECK(std::ranges::find(places, Placed{47, 2, 31, Rank::theBase(), 75}) != places.end());
}

TEST_CASE("which ranges are merged: checkpoints and ranges", "[state-delta][schedule]")
{
   Parameters params;
   CHECK(params.checkpointAtOrAfter(2) == 255);
   CHECK(params.checkpointAtOrAfter(255) == 255);
   CHECK(params.checkpointAtOrAfter(256) == 511);
   CHECK(params.rangeAt(255) == std::pair<std::uint32_t, std::uint32_t>{2, 255});
   CHECK(params.rangeAt(511) == std::pair<std::uint32_t, std::uint32_t>{256, 511});
   Parameters small{.fanOut = 2, .lowestLevel = 2, .rate = 1};
   CHECK(small.checkpointAtOrAfter(2) == 3);
   CHECK(small.rangeAt(3) == std::pair<std::uint32_t, std::uint32_t>{2, 3});
   CHECK_THROWS_AS((Parameters{.fanOut = 2, .lowestLevel = 1, .rate = 1}.check()), Fault);
   CHECK_NOTHROW((Parameters{.fanOut = 3, .lowestLevel = 1, .rate = 1}.check()));
   CHECK((Parameters{.fanOut = 3, .lowestLevel = 1, .rate = 1}.rangeAt(2)) ==
         std::pair<std::uint32_t, std::uint32_t>{2, 2});
   // (the bounds of the parameters)
   CHECK_THROWS_AS((Parameters{.fanOut = 1}.check()), Fault);
   CHECK_THROWS_AS((Parameters{.fanOut = 16, .lowestLevel = 0}.check()), Fault);
   CHECK_THROWS_AS((Parameters{.fanOut = 16, .lowestLevel = 2, .rate = 0}.check()), Fault);
   CHECK_NOTHROW((Parameters{.fanOut = 2, .lowestLevel = 30, .rate = 1}.check()));
   CHECK_THROWS_AS((Parameters{.fanOut = 2, .lowestLevel = 31, .rate = 1}.check()), Fault);
   CHECK_THROWS_AS((Parameters{.fanOut = 0xffffffffu, .lowestLevel = 9, .rate = 1}.check()), Fault);
   CHECK(params.span(2) == std::optional<std::uint64_t>{256});
   CHECK(params.span(8) == std::optional<std::uint64_t>{std::uint64_t(1) << 32});
   CHECK(!params.span(9).has_value());
   CHECK(!params.span(1000).has_value());
}

TEST_CASE("the delta set is a directory of the ipfs profile", "[state-delta][set]")
{
   // Two entries: one of one chunk (a raw link), one of more
   const Bytes small{'P', 'S', 'S', 'D', 1, 2, 0, 0, 0, 3, 0, 0, 0, 0};
   const auto  a = fileId(small);
   CHECK(a.tsize == 14);
   const Bytes large(site_files::chunkSize + 5, 7);
   const auto  b = fileId(large);
   CHECK(b.tsize > b.ref.size);
   CHECK(b.cid == cidOf(b.ref));
   CHECK(a.cid == cidOf(a.ref));
   CHECK(b.cid.codec == site_files::codecDagPb);
   CHECK(fileIdOf(b.ref, b.tsize) == b);
   const std::vector<Standing> entries{
       {2, 3, Rank::theBase(), a, false},
       {4, 0x1ff, Rank::of(1), b, true},
   };
   const auto directory = setDirectory(entries);
   // link: 0x12 len { 0x0a 36 cid, 0x12 17 name, 0x18 tsize }
   Bytes expected{0x12, 2 + 36 + 2 + 17 + 2, 0x0a, 36, 0x01, 0x55, 0x12, 0x20};
   expected.insert(expected.end(), a.ref.id.begin(), a.ref.id.end());
   expected.insert(expected.end(), {0x12, 17});
   for (char ch : std::string_view{"00000002-00000003"})
      expected.push_back(static_cast<unsigned char>(ch));
   expected.insert(expected.end(), {0x18, 14});
   REQUIRE(directory.size() > expected.size() + 59);
   CHECK(Bytes(directory.begin(), directory.begin() + expected.size()) == expected);
   const View rest = View{directory}.subspan(expected.size());
   CHECK(Bytes(rest.begin() + 2, rest.begin() + 8) == Bytes{0x0a, 36, 0x01, 0x70, 0x12, 0x20});
   CHECK(std::string(rest.begin() + 42, rest.begin() + 59) == "00000004-000001ff");
   CHECK(Bytes(directory.end() - 4, directory.end()) == Bytes{0x0a, 0x02, 0x08, 0x01});
   // (the same block as the set of the same deltas given as entries)
   const std::vector<SetEntry> set{{2, 3, a}, {4, 0x1ff, b}};
   CHECK(setBlock(set) == directory);
   SetAt at{.checkpoint = 0x1ff,
            .id         = sha256(directory.data(), directory.size()),
            .directory  = directory,
            .entries    = entries};
   CHECK(at.line() == "checkpoint 511 set " + hex(at.id) + " : 00000002-00000003 " +
                          hex(a.ref.id) + " 14 00000004-000001ff " + hex(b.ref.id) + " " +
                          std::to_string(site_files::chunkSize + 5));
}

// The text a node keeps and a joiner is given: byte for byte the Rust
// node's (Schedule::to_text), and what is not such a text is refused.
TEST_CASE("the schedule as text", "[state-delta][schedule]")
{
   Schedule schedule{{.fanOut = 4, .lowestLevel = 1, .rate = 30}};
   CHECK(schedule.toText() == "state-delta-merge 1\nparams 4 1 30\ncheckpoint none\n");
   CHECK(Schedule::fromText(schedule.toText()) == schedule);
   Checksum256 one, two;
   one.fill(static_cast<Checksum256::value_type>(0xab));
   two.fill(static_cast<Checksum256::value_type>(0x01));
   schedule.entries.push_back({2, 31, Rank::theBase(), fileIdOf(Ref{one, 2000000}, 2000123), true});
   schedule.entries.push_back({32, 47, Rank::of(2), fileIdOf(Ref{two, 400}, 400), false});
   schedule.decided.push_back({2, 31, Rank::theBase(), 75, 2000000});
   schedule.decided.push_back({32, 47, Rank::of(3), 4294967295u, 18446744073709551615ull});
   schedule.checkpoint = 47;
   const std::string text =
       "state-delta-merge 1\n"
       "params 4 1 30\n"
       "checkpoint 47\n"
       "entry 2 31 base abababababababababababababababababababababababababababababababab 2000000 "
       "2000123 1\n"
       "entry 32 47 2 0101010101010101010101010101010101010101010101010101010101010101 400 400 "
       "0\n"
       "decided 2 31 base 75 2000000\n"
       "decided 32 47 3 4294967295 18446744073709551615\n";
   CHECK(schedule.toText() == text);
   const auto back = Schedule::fromText(text);
   CHECK(back == schedule);
   // (the content id is of a node for a delta of more than one chunk)
   CHECK(back.entries[0].file.cid.codec == site_files::codecDagPb);
   CHECK(back.entries[1].file.cid.codec == site_files::codecRaw);
   // Lines of other kinds go to the caller
   std::vector<std::string> others;
   auto                     take = [&](std::span<const std::string_view> words)
   {
      others.emplace_back(words[0]);
      return words[0] == "ready";
   };
   CHECK(Schedule::fromText(text + "ready 1 2 3\n", take) == schedule);
   CHECK(others == std::vector<std::string>{"ready"});
   CHECK_THROWS_AS(Schedule::fromText(text + "other 1\n", take), Fault);
   // Not such a text
   auto refused = [](std::string_view text)
   {
      INFO(text);
      CHECK_THROWS_WITH(Schedule::fromText(text), "not the state of a state delta merge");
   };
   refused("");
   refused("state-delta-merge 2\n");
   refused(" state-delta-merge 1\n");
   refused("state-delta-merge 1\n\n");
   refused("state-delta-merge 1\nready 1 2 3\n");
   refused("state-delta-merge 1\nparams 4 1\n");
   refused("state-delta-merge 1\nparams 4 1 30 \n");
   refused("state-delta-merge 1\nparams 4 1 x\n");
   refused("state-delta-merge 1\nparams 4 1 -3\n");
   refused("state-delta-merge 1\ncheckpoint 4294967296\n");
   refused("state-delta-merge 1\ncheckpoint\n");
   refused("state-delta-merge 1\nentry 2 3 1 ab 100 100 0\n");
   refused("state-delta-merge 1\nentry 2 3 top " + std::string(64, 'a') + " 100 100 0\n");
   refused("state-delta-merge 1\nentry 2 3 1 " + std::string(63, 'a') + "g 100 100 0\n");
   refused("state-delta-merge 1\ndecided 2 3 1 7\n");
   // (parameters that are not allowed are refused with their own words)
   CHECK_THROWS_AS(Schedule::fromText("state-delta-merge 1\nparams 2 1 30\n"), Fault);
   // A text that ends without a line feed, and one with carriage returns
   CHECK(Schedule::fromText("state-delta-merge 1\nparams 4 1 30\ncheckpoint 47") ==
         Schedule::fromText("state-delta-merge 1\r\nparams 4 1 30\r\ncheckpoint 47\r\n"));
   // A reserved word that is not 1 is 0
   const auto lower = Schedule::fromText("state-delta-merge 1\nentry 2 3 1 " +
                                         std::string(64, 'a') + " 100 100 yes\n");
   REQUIRE(lower.entries.size() == 1);
   CHECK(hex(View{reinterpret_cast<const unsigned char*>(lower.entries[0].file.ref.id.data()), 32}) ==
         std::string(64, 'a'));
   CHECK(!lower.entries[0].reserved);
   // An id is exactly the hex this node writes: in the other letter case
   // the text is not one it wrote (idOfHex). (This read both cases once.)
   refused("state-delta-merge 1\nentry 2 3 1 " + std::string(64, 'A') + " 100 100 yes\n");
}

// The schedule with its files (Merger), on a made-up chain whose blocks
// put, remove and change rows. F = 4, L = 1: a checkpoint every 4th
// block (3, 7, 11, ...).
TEST_CASE("the merger: the sets of a chain, their files, and its state", "[state-delta][merger]")
{
   TempDir          dir;
   const Parameters params{.fanOut = 4, .lowestLevel = 1, .rate = 1000000};
   const auto       merged = dir.path / "merged";
   const auto       sets   = dir.path / "sets";
   const auto       state  = dir.path / "merge-state.txt";
   Merger           merger{params, merged, sets, state};
   CHECK(!merger.set().has_value());
   const auto chain = runChain(merger, 53);
   // The same ranges as the rule alone gives while the base is at least
   // half moved each time (the rows are removed again, so the base stays
   // small and moves often)
   REQUIRE(chain.lines.size() == 13);
   CHECK(chain.lines[0] == "3: 2-3");
   CHECK(chain.lines[1] == "7: 2-3 4-7");
   CHECK(chain.lines[2] == "11: 2-7 8-11");
   for (const auto& line : chain.lines)
      INFO(line);
   // Every set's block and schedule are kept beside each other, and the
   // state is the last schedule with the merges made ahead
   for (std::size_t i = 0; i < chain.sets.size(); ++i)
   {
      const auto& set = chain.sets[i];
      char        name[16];
      std::snprintf(name, sizeof(name), "%08x", set.checkpoint);
      CHECK(readFile(sets / (std::string(name) + ".set")) == set.directory);
      const auto kept = Schedule::fromText(readText(sets / (std::string(name) + ".state")));
      CHECK(kept.checkpoint == std::optional{set.checkpoint});
      CHECK(kept.entries == set.entries);
      CHECK(scheduleFile(sets, set.checkpoint) == sets / (std::string(name) + ".state"));
      // (what the state held then is that schedule, and nothing made ahead:
      // no work is done between the checkpoints here)
      CHECK(chain.states[i] == kept.toText());
   }
   CHECK(readText(state) == merger.stateText());
   CHECK(readText(state) == chain.states.back());
   // The newest kept schedule below a block
   CHECK(!scheduleBefore(sets, 3).has_value());
   CHECK(scheduleBefore(sets, 4).value().checkpoint == std::optional<std::uint32_t>{3});
   CHECK(scheduleBefore(sets, 51).value().checkpoint == std::optional<std::uint32_t>{47});
   CHECK(scheduleBefore(sets, 1000).value().checkpoint == std::optional<std::uint32_t>{51});
   CHECK(!scheduleBefore(dir.path / "none", 1000).has_value());
   // No file is left half written, and every delta the state names is there
   for (const auto& name : filesOf(merged))
      CHECK(name.ends_with(".delta"));
   CHECK(merger.writing().empty());
   for (const auto& id : merger.names())
      CHECK(std::filesystem::exists(fileOf(merged, id)));

   // The same chain with the merges made ahead, a byte of output at a
   // step, between the checkpoints: the same sets
   {
      TempDir ahead;
      Merger  other{params, ahead.path / "merged", ahead.path / "sets", ahead.path / "state.txt"};
      const auto again = runChain(other, 53, 100, true);
      CHECK(again.sets == chain.sets);
      CHECK(again.lines == chain.lines);
   }
   // With neither sets nor state kept: the same sets, and only merged deltas
   {
      TempDir bare;
      Merger  other{params, bare.path / "merged"};
      CHECK(runChain(other, 53).sets == chain.sets);
      CHECK(filesOf(bare.path) == std::set<std::string>{"merged"});
   }
}

TEST_CASE("the merger: levels, a slow rate, and a first range of one block",
          "[state-delta][merger]")
{
   // A first block so large that nothing after it comes to half the
   // base: the level 1 deltas stand, and four of one level 2 range are
   // merged. (The range that holds the first block lost it to the base
   // and is never whole.)
   {
      TempDir    dir;
      Merger     merger{{.fanOut = 4, .lowestLevel = 1, .rate = 1000000}, dir.path / "merged"};
      const auto levels = runChain(merger, 40, 100000).lines;
      REQUIRE(levels.size() == 10);
      CHECK(levels[7] == "31: 2-3 4-7 8-11 12-15 16-19 20-23 24-27 28-31");
      CHECK(levels[8] == "35: 2-3 4-7 8-11 12-15 16-31 32-35");
      CHECK(levels[9] == "39: 2-3 4-7 8-11 12-15 16-31 32-35 36-39");
   }
   // A small R: a merge of n bytes takes its place ceil(n / R) blocks
   // later, at a checkpoint
   {
      TempDir    dir;
      Merger     merger{{.fanOut = 4, .lowestLevel = 1, .rate = 60}, dir.path / "merged"};
      const auto slow = runChain(merger, 24).lines;
      REQUIRE(slow.size() == 6);
      CHECK(slow[0] == "3: 2-3");
      CHECK(slow[1] == "7: 2-3 4-7");
      CHECK(slow[2].starts_with("11: 2-3 "));
   }
   // F = 3, L = 1: the first range holds block 2 alone, whose delta is
   // the range's, the same bytes under the same id
   {
      TempDir    dir;
      Merger     merger{{.fanOut = 3, .lowestLevel = 1, .rate = 1000000}, dir.path / "merged"};
      const auto three = runChain(merger, 9);
      REQUIRE(three.lines.size() == 3);
      CHECK(three.lines[0] == "2: 2-2");
      CHECK(three.lines[1] == "5: 2-2 3-5");
      CHECK(three.sets[0].entries[0].file == fileId(chainDelta(2)));
   }
   // Checkpoints are done in order, and a block delta that cannot be had
   // stops the checkpoint with the merger as it was
   {
      TempDir dir;
      Merger  merger{{.fanOut = 4, .lowestLevel = 1, .rate = 1000000}, dir.path / "merged"};
      CHECK_THROWS_AS(merger.checkpoint(7, [](std::uint32_t n) { return chainDelta(n); }), Fault);
      const auto before = merger.stateText();
      CHECK_THROWS_WITH(merger.checkpoint(3,
                                          [](std::uint32_t n) -> Bytes
                                          {
                                             if (n == 3)
                                                throw std::runtime_error("no delta of block 3");
                                             return chainDelta(n);
                                          }),
                        "no delta of block 3");
      CHECK(merger.stateText() == before);
      // (bytes that are not the delta of the block: refused by the merge,
      // nothing left half written)
      CHECK_THROWS_WITH(merger.checkpoint(3, [](std::uint32_t) { return chainDelta(2); }),
                        Catch::Matchers::StartsWith("blocks 2 to 3: "));
      CHECK(merger.stateText() == before);
      CHECK(filesOf(dir.path / "merged").empty());
      CHECK(runChain(merger, 12).lines.size() == 3);
   }
}

// Through a stop at any point: a node that starts again goes on from its
// state file; a merge that was under way is made again from its inputs.
TEST_CASE("the merger: a node that starts again goes on from its state", "[state-delta][merger]")
{
   const Parameters params{.fanOut = 4, .lowestLevel = 1, .rate = 60};
   TempDir          whole;
   Merger           reference{params, whole.path / "merged", whole.path / "sets",
                              whole.path / "merge-state.txt"};
   const auto       expected = runChain(reference, 80, 100, true);
   REQUIRE(expected.sets.size() == 20);

   TempDir    dir;
   const auto merged = dir.path / "merged";
   const auto sets   = dir.path / "sets";
   const auto state  = dir.path / "merge-state.txt";
   auto       block  = [](std::uint32_t n) { return chainDelta(n); };
   std::vector<SetAt> got;
   bool               sawReady = false, sawPartial = false;
   // A new merger for every checkpoint, stopped in a different way each
   // time
   for (std::size_t i = 0; i < expected.sets.size(); ++i)
   {
      Merger merger{params, merged, sets, state};
      CHECK(merger.schedule.checkpoint ==
            (i == 0 ? std::optional<std::uint32_t>{} : std::optional{expected.sets[i - 1].checkpoint}));
      got.push_back(
          merger.checkpoint(static_cast<std::uint32_t>(merger.schedule.nextCheckpoint()), block));
      switch (i % 3)
      {
         case 0:
            // stopped at once
            break;
         case 1:
            // stopped with every decided merge made ahead: the state
            // names them and the next merger has them
            while (merger.work(1))
            {
            }
            if (!merger.schedule.decided.empty())
            {
               sawReady = true;
               CHECK(merger.stateText().find("\nready ") != std::string::npos);
               CHECK(readText(state) == merger.stateText());
               Merger next{params, merged, sets, state};
               CHECK(next.stateText() == merger.stateText());
               CHECK(next.names() == merger.names());
               CHECK(!next.work(1));
            }
            break;
         case 2:
            // stopped in the middle of a merge: its file is half written
            // under another name, which the next merger removes
            if (merger.work(1))
            {
               if (!merger.writing().empty())
               {
                  sawPartial = true;
                  for (const auto& path : merger.writing())
                  {
                     CHECK(path.extension() == ".partial");
                     CHECK(std::filesystem::exists(path));
                  }
               }
            }
            break;
      }
      const auto writing = merger.writing();
      // (the merger goes without finishing; a file it was writing stays)
      if (!writing.empty())
      {
         Merger next{params, merged, sets, state};
         for (const auto& path : writing)
            CHECK(!std::filesystem::exists(path));
      }
   }
   CHECK(got == expected.sets);
   CHECK(sawReady);
   CHECK(sawPartial);
   // A result named in the state whose file is gone is made again
   {
      Merger merger{params, merged, sets, state};
      while (merger.work(1))
      {
      }
      const auto text = merger.stateText();
      const auto at   = text.find("\nready ");
      REQUIRE(at != std::string::npos);
      const auto words = text.substr(at + 1, text.find('\n', at + 1) - at - 1);
      // `ready <first> <last> <id> <size> <tsize>`
      const auto id   = words.substr(words.find(' ', words.find(' ', 6) + 1) + 1, 64);
      const auto file = merged / (id + ".delta");
      REQUIRE(std::filesystem::exists(file));
      const auto bytes = readFile(file);
      std::filesystem::remove(file);
      Merger next{params, merged, sets, state};
      CHECK(next.stateText().find(id) == std::string::npos);
      CHECK(next.work(std::numeric_limits<std::size_t>::max()));
      CHECK(readFile(file) == bytes);
      CHECK(next.stateText().find(id) != std::string::npos);
   }
   // Started with other parameters than its files were made with: refused
   CHECK_THROWS_WITH((Merger{{.fanOut = 4, .lowestLevel = 1, .rate = 61}, merged, sets, state}),
                     "state delta merge: this node's merged deltas were made with fan-out 4, "
                     "lowest level 1 and rate 60, and it is started with 4, 1 and 61");
   // A state file that is not one: refused
   {
      std::ofstream{state} << "something else\n";
      CHECK_THROWS_WITH((Merger{params, merged, sets, state}),
                        "not the state of a state delta merge");
   }
}

// An id in the text of the merge state, or of a kept schedule, is exactly
// the hex this node writes: the same id in the other letter case names
// nothing, and a text that has it is refused as one this node did not
// write. (The twin of an_id_in_the_other_letter_case_names_nothing.)
TEST_CASE("the merger: an id in the other letter case names nothing",
          "[state-delta][merger][ids]")
{
   const std::string_view seed    = "a merged delta";
   const auto             id      = sha256(seed.data(), seed.size());
   const auto             written = hexOf(id);
   auto                   other   = written;
   for (auto& ch : other)
      if (ch >= 'a' && ch <= 'f')
         ch = static_cast<char>(ch - 'a' + 'A');
   REQUIRE(other != written);
   CHECK(idOfHex(written) == std::optional{id});
   for (const std::string& word : {other, "+" + written.substr(1), written.substr(1),
                                   written + "0", std::string{}})
   {
      INFO(word);
      CHECK(!idOfHex(word));
   }
   Schedule schedule{Parameters{}};
   schedule.entries.push_back(
       Standing{firstBlock, firstBlock + 3, Rank::of(0), fileIdOf(Ref{id, 1000}, 1000), false});
   const auto text = schedule.toText();
   REQUIRE(text.find(written) != std::string::npos);
   CHECK(Schedule::fromText(text) == schedule);
   auto replaced = text;
   replaced.replace(replaced.find(written), written.size(), other);
   CHECK_THROWS_WITH(Schedule::fromText(replaced), "not the state of a state delta merge");
   // A "ready" line of the merge state, as a merger that starts takes it
   // up
   TempDir    dir;
   const auto state   = dir.path / "merge-state.txt";
   const auto started = [&](const std::string& word)
   {
      {
         std::ofstream out{state, std::ios::trunc};
         out << text << "ready 4 7 " << word << " 1000 1000\n";
      }
      Merger merger{Parameters{}, dir.path / "merged", dir.path / "sets", state};
      return merger.schedule;
   };
   CHECK(started(written) == schedule);
   CHECK_THROWS_WITH(started(other), "not the state of a state delta merge");
}

// Not a test: writes the block deltas of the made-up chain, one file a
// block, for the two nodes' tools to be run on the same directory and
// compared (psibase-delta-merge and psinode-rs-delta-merge print the
// same lines and write the same files):
//
//   PSIBASE_DELTA_CHAIN_DIR=DIR PSIBASE_DELTA_CHAIN_BLOCKS=200 \
//   PSIBASE_DELTA_CHAIN_FIRST=3000000 StateDeltaTests "[.write-chain]"
TEST_CASE("the made-up chain as files", "[.write-chain]")
{
   const char* dir = std::getenv("PSIBASE_DELTA_CHAIN_DIR");
   REQUIRE(dir != nullptr);
   const char*         blocks = std::getenv("PSIBASE_DELTA_CHAIN_BLOCKS");
   const char*         first  = std::getenv("PSIBASE_DELTA_CHAIN_FIRST");
   const std::uint32_t last   = blocks ? static_cast<std::uint32_t>(std::stoul(blocks)) : 200;
   const std::size_t   size   = first ? std::stoull(first) : 100;
   std::filesystem::create_directories(dir);
   for (std::uint32_t n = 2; n <= last; ++n)
   {
      const auto    delta = chainDelta(n, size);
      char          name[32];
      std::snprintf(name, sizeof(name), "block-%08x.delta", n);
      std::ofstream file{std::filesystem::path{dir} / name, std::ios::binary | std::ios::trunc};
      file.write(reinterpret_cast<const char*>(delta.data()),
                 static_cast<std::streamsize>(delta.size()));
      REQUIRE(file.good());
   }
}
