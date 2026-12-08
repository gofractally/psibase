// State deltas (psibase/stateDelta.hpp) against the vectors both nodes read
// (doc/consensus/vectors/state-deltas.json, and state-delta-merge.json when
// it is there), the worked examples of the book's "The merge", and the
// schedule's own rules.
#include <psibase/stateDelta.hpp>

#include <catch2/catch_all.hpp>
#include <rapidjson/document.h>

#include <fstream>
#include <iterator>
#include <map>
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

TEST_CASE("which ranges are merged, and when", "[state-delta][schedule]")
{
   // F = 4, L = 1: a checkpoint every 4th block (3, 7, 11, ...). Every
   // block puts one row of 100 bytes under its own key, and R is large:
   // every decided merge takes its place at the next checkpoint.
   std::map<Checksum256, Bytes> files;
   auto                         load  = [&](const Checksum256& id) { return files.at(id); };
   auto                         store = [&](const Checksum256& id, const Bytes& delta) { files[id] = delta; };
   auto                         run   = [&](Parameters p, std::uint32_t blocks, std::size_t first = 100)
   {
      auto value = [&](std::uint32_t n)
      { return Bytes(n == 2 ? first : 100, static_cast<unsigned char>(n)); };
      Schedule                 schedule{p, load, store};
      std::vector<std::string> lines;
      for (std::uint32_t n = 2; n <= blocks; ++n)
      {
         Writer out{n, n};
         out.put(0, Bytes{static_cast<unsigned char>(n >> 8), static_cast<unsigned char>(n)},
                 value(n));
         auto delta = out.finish();
         auto id    = fileId(delta);
         files[id.ref.id] = delta;
         if (auto set = schedule.block(n, id))
         {
            std::string line = std::to_string(n) + ":";
            for (const auto& entry : *set)
               line += " " + std::to_string(entry.first) + "-" + std::to_string(entry.last);
            lines.push_back(line);
            // What a set names is the merge of the block deltas of its range
            for (const auto& entry : *set)
            {
               Writer whole{entry.first, entry.last};
               for (std::uint32_t b = entry.first; b <= entry.last; ++b)
                  whole.put(0, Bytes{static_cast<unsigned char>(b >> 8), static_cast<unsigned char>(b)},
                            value(b));
               CHECK(files.at(entry.file.ref.id) == whole.finish());
            }
         }
      }
      return lines;
   };
   auto lines = run({.fanOut = 4, .lowestLevel = 1, .rate = 1000000}, 40);
   // 3: the first level 1 delta; there is no base, so its move is decided.
   // 7: the base 2-3 stands; 4-7 is at least half of it: decided.
   // 11: base 2-7; 8-11 is 4 rows against 6: decided. 15: base 2-11; 12-15 is 4 against 10:
   //     not half. 19: 12-19 is 8 against 10: decided. 23: base 2-19, ...
   CHECK(lines == std::vector<std::string>{
                      "3: 2-3",
                      "7: 2-3 4-7",
                      "11: 2-7 8-11",
                      "15: 2-11 12-15",
                      "19: 2-11 12-15 16-19",
                      "23: 2-19 20-23",
                      "27: 2-19 20-23 24-27",
                      "31: 2-19 20-23 24-27 28-31",
                      "35: 2-31 32-35",
                      "39: 2-31 32-35 36-39",
                  });
   // A first block so large that nothing after it comes to half the base:
   // the level 1 deltas stand, and four of one level 2 range are merged.
   // (The range 0-15 lost 2-3 to the base and is never whole.)
   auto levels = run({.fanOut = 4, .lowestLevel = 1, .rate = 1000000}, 40, 100000);
   CHECK(levels[7] == "31: 2-3 4-7 8-11 12-15 16-19 20-23 24-27 28-31");
   CHECK(levels[8] == "35: 2-3 4-7 8-11 12-15 16-31 32-35");
   CHECK(levels[9] == "39: 2-3 4-7 8-11 12-15 16-31 32-35 36-39");
   // A small R: a merge of n bytes takes its place ceil(n / R) blocks later, at a checkpoint
   auto slow = run({.fanOut = 4, .lowestLevel = 1, .rate = 60}, 24);
   // At 3: 2-3 is 2 rows, 228 + 14 = 242 bytes -> 5 blocks -> the first checkpoint >= 8: 11
   CHECK(slow[0] == "3: 2-3");
   CHECK(slow[1] == "7: 2-3 4-7");
   CHECK(slow[2].starts_with("11: 2-3 "));
   CHECK_THROWS_AS(Schedule({.fanOut = 1}, load, store), Fault);
   CHECK_THROWS_AS(Schedule({.fanOut = 2, .lowestLevel = 1}, load, store), Fault);  // F^L = 2
   CHECK_NOTHROW(Schedule({.fanOut = 3, .lowestLevel = 1}, load, store));
   // F = 3, L = 1: the first range holds block 2 alone, whose delta is the range's
   auto three = run({.fanOut = 3, .lowestLevel = 1, .rate = 1000000}, 9);
   CHECK(three[0] == "2: 2-2");
   CHECK(three[1] == "5: 2-2 3-5");
}
