// The further code entries of an account (native table 34,
// gofractally/psibase#3374): the row, its key and the check of its
// canonical form (psibase/nativeTables.hpp: CodeEntriesRow,
// codeEntriesKey, codeEntriesRowRefusal), held to
// doc/consensus/vectors/code-entries.json, which a program wrote that
// packs and reads the row by itself (code_entries_vectors.py, beside it).
// The Rust reader of the same file is the module code_entries_tests of
// rust/psibase/src/native_tables.rs; this is the C++ twin, held to the
// same bytes and the same words, case by case.

#include <psibase/nativeTables.hpp>
#include <psibase/siteFiles.hpp>

#include <psio/key.hpp>
#include <psio/pssz.hpp>

#include <catch2/catch_all.hpp>
#include <rapidjson/document.h>

#include <charconv>
#include <cstddef>
#include <cstdint>
#include <cstring>
#include <fstream>
#include <initializer_list>
#include <iterator>
#include <map>
#include <optional>
#include <set>
#include <span>
#include <string>
#include <string_view>
#include <utility>
#include <vector>

using namespace psibase;

namespace
{
   using Json = rapidjson::Value;

   rapidjson::Document load()
   {
      const std::string path = PSIBASE_CODE_ENTRIES_VECTORS;
      INFO(path);
      std::ifstream in{path, std::ios::binary};
      REQUIRE(in.good());
      std::string text{std::istreambuf_iterator<char>{in}, std::istreambuf_iterator<char>{}};
      rapidjson::Document doc;
      doc.Parse(text.data(), text.size());
      REQUIRE(!doc.HasParseError());
      REQUIRE(doc.IsObject());
      return doc;
   }

   std::string_view text(const Json& v)
   {
      REQUIRE(v.IsString());
      return {v.GetString(), v.GetStringLength()};
   }

   // Lower-case hex, an even number of digits, and nothing else
   std::vector<char> unhex(const Json& v)
   {
      const auto s = text(v);
      REQUIRE(s.size() % 2 == 0);
      auto nibble = [](char ch) -> unsigned
      {
         const bool digit = (ch >= '0' && ch <= '9') || (ch >= 'a' && ch <= 'f');
         REQUIRE(digit);
         return ch <= '9' ? ch - '0' : ch - 'a' + 10;
      };
      std::vector<char> result;
      for (std::size_t i = 0; i + 1 < s.size(); i += 2)
         result.push_back(static_cast<char>(nibble(s[i]) * 16 + nibble(s[i + 1])));
      return result;
   }

   std::string hex(std::span<const char> bytes)
   {
      static const char digits[] = "0123456789abcdef";
      std::string       result;
      for (char ch : bytes)
      {
         const auto b = static_cast<unsigned char>(ch);
         result.push_back(digits[b >> 4]);
         result.push_back(digits[b & 15]);
      }
      return result;
   }

   // A 64-bit integer, which the file writes as decimal text
   std::uint64_t n64(const Json& v)
   {
      const auto    s     = text(v);
      std::uint64_t value = 0;
      const auto    end   = std::from_chars(s.data(), s.data() + s.size(), value);
      REQUIRE(end.ec == std::errc{});
      REQUIRE(end.ptr == s.data() + s.size());
      return value;
   }

   std::uint32_t n32(const Json& v)
   {
      REQUIRE(v.IsUint());
      return v.GetUint();
   }

   std::uint8_t n8(const Json& v)
   {
      const auto n = n32(v);
      REQUIRE(n <= 0xff);
      return static_cast<std::uint8_t>(n);
   }

   const Json& member(const Json& object, const char* name)
   {
      REQUIRE(object.IsObject());
      INFO("member `" << name << "`");
      REQUIRE(object.HasMember(name));
      return object[name];
   }

   // The list `name` of an object of the file, which is not empty
   const Json& cases(const Json& object, const char* name)
   {
      const Json& list = member(object, name);
      REQUIRE(list.IsArray());
      REQUIRE(!list.Empty());
      return list;
   }

   std::string nameOf(const Json& c)
   {
      return std::string{text(member(c, "name"))};
   }

   // The row a case states as members (`account`, `entries`)
   CodeEntriesRow rowOf(const Json& members)
   {
      CodeEntriesRow row{.account = AccountNumber{n64(member(members, "account"))}};
      const Json&    entries = member(members, "entries");
      REQUIRE(entries.IsArray());
      for (const Json& stated : entries.GetArray())
      {
         CodeEntry  entry{.kind = n8(member(stated, "kind"))};
         const auto hash = unhex(member(stated, "hash"));
         REQUIRE(hash.size() == entry.hash.size());
         std::memcpy(entry.hash.data(), hash.data(), hash.size());
         row.entries.push_back(entry);
      }
      return row;
   }

   // The row of an account with these entries: each a kind and the byte
   // its hash is 32 of
   CodeEntriesRow rowWith(AccountNumber                                                account,
                          std::initializer_list<std::pair<std::uint8_t, std::uint8_t>> entries)
   {
      CodeEntriesRow result{.account = account};
      for (const auto& [kind, byte] : entries)
      {
         CodeEntry entry{.kind = kind};
         entry.hash.fill(byte);
         result.entries.push_back(entry);
      }
      return result;
   }

   struct NamedRefusal
   {
      const char*    name;
      NotCodeEntries refusal;
   };
   // Every refusal, by its name in the file's `refusals`, in the order
   // the rules are looked at
   constexpr NamedRefusal allRefusals[] = {
       {"format", NotCodeEntries::format},
       {"key", NotCodeEntries::key},
       {"noAccount", NotCodeEntries::noAccount},
       {"noEntry", NotCodeEntries::noEntry},
       {"kindZero", NotCodeEntries::kindZero},
       {"zeroHash", NotCodeEntries::zeroHash},
       {"kindsNotRising", NotCodeEntries::kindsNotRising},
   };

   // What the check says, as the one letter the file's `sweep` has for it
   char letter(const std::optional<NotCodeEntries>& said)
   {
      if (!said)
         return 'a';
      switch (*said)
      {
         case NotCodeEntries::format:
            return 'f';
         case NotCodeEntries::key:
            return 'k';
         case NotCodeEntries::noAccount:
            return 'o';
         case NotCodeEntries::noEntry:
            return 'n';
         case NotCodeEntries::kindZero:
            return 'z';
         case NotCodeEntries::zeroHash:
            return 'h';
         case NotCodeEntries::kindsNotRising:
            return 'r';
      }
      return '?';
   }

   // What the check says of `value` under `key`, in words: "accepted", or
   // the words of the refusal
   std::string said(const std::vector<char>& key, const std::vector<char>& value)
   {
      const auto refusal = codeEntriesRowRefusal(key, value);
      return refusal ? std::string{to_string(*refusal)} : std::string{"accepted"};
   }

   // What the check says of `row` packed, under its own account's key
   std::string checked(const CodeEntriesRow& row)
   {
      const auto key = psio::to_key(row.key());
      return said(std::vector<char>(key.begin(), key.end()), psio::to_pssz(row));
   }

   // Whether bytes the check took are exactly the packing of the row
   // they hold
   bool takenIsItsOwnPacking(const std::vector<char>& bytes)
   {
      const std::span<const char> view{bytes};
      if (!psio::validate_pssz<CodeEntriesRow>(view).ok())
         return false;
      return psio::to_pssz(psio::from_pssz<CodeEntriesRow>(psio::trusted{view})) == bytes;
   }

   // { account: alice, entries: [{ kind: 1, hash: 32 bytes of 0xab }] },
   // packed: 54 bytes. Each entry more is 38 bytes more: its place in the
   // list (4), the size of its fixed part (1), its kind (1) and its hash
   // (32).
   const std::string workedExample =
       // the row's fixed part is 12 bytes
       std::string{"0c000000"} +
       // account: alice, least significant byte first
       "00000000008f1709" +
       // entries: they begin 12 bytes after the start of the fixed part
       "0c000000" +
       // the list, a place for each entry: the first begins at byte 4
       "04000000" +
       // the entry's fixed part is 33 bytes
       "21" +
       // kind
       "01" +
       // hash
       "abababababababababababababababababababababababababababababababab";

   // { account: alice, entries: [{ kind: 1, hash: 32 bytes of 0xab },
   // { kind: 2, hash: 32 bytes of 0xcd }] }, packed: 92 bytes, the 54 of a
   // row of one entry and 38 for the second.
   const std::string twoEntries =
       // the row's fixed part is 12 bytes
       std::string{"0c000000"} +
       // account: alice, least significant byte first
       "00000000008f1709" +
       // entries: they begin 12 bytes after the start of the fixed part
       "0c000000" +
       // the list, a place for each entry, counted from the list's start:
       // the first begins at byte 8 (after the two places), the second at
       // byte 42 (after the first entry's 34 bytes)
       "08000000" + "2a000000" +
       // the first entry: its fixed part is 33 bytes; kind; hash
       "21" + "01" + "abababababababababababababababababababababababababababababababab" +
       // the second entry: the same
       "21" + "02" + "cdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcd";
}  // namespace

// THE VECTOR FILE, row by row: what the check says of each is what the
// file says, in the file's words; the members a case states pack to the
// case's bytes; and the cases with a member this node does not know are
// rows that a reader which skips such members takes.
TEST_CASE("code entries: every row of the vectors is judged as the file says")
{
   const auto file = load();
   CHECK(n32(member(file, "table")) == codeEntryTable);
   CHECK(n32(member(file, "siteKind")) == site_files::siteKind);
   CHECK(n32(member(file, "maxPacked")) == CodeEntriesRow::maxPacked);
   CHECK(n32(member(file, "maxEntries")) == 255);
   // The cap the type states is the file's
   REQUIRE(psio::max_dynamic_data_v<CodeEntry>.has_value());
   CHECK(*psio::max_dynamic_data_v<CodeEntry> == n32(member(file, "entryCap")));
   const Json& words = member(file, "refusals");
   REQUIRE(words.IsObject());
   CHECK(words.MemberCount() == std::size(allRefusals));
   for (const auto& [name, refusal] : allRefusals)
   {
      INFO(name);
      CHECK(std::string{text(member(words, name))} == std::string{to_string(refusal)});
   }
   CHECK(n64(member(member(file, "accounts"), "alice")) == AccountNumber{"alice"}.value);

   std::map<std::string, std::size_t> met;
   std::size_t                        skipped = 0;
   for (const Json& c : cases(file, "rows").GetArray())
   {
      const auto name = nameOf(c);
      INFO(name);
      const auto key     = unhex(member(c, "key"));
      const auto value   = unhex(member(c, "value"));
      const auto outcome = text(member(c, "outcome"));
      REQUIRE((outcome == "accepted" || outcome == "refused"));
      const bool        taken    = outcome == "accepted";
      const std::string expected =
          taken ? std::string{"accepted"} : std::string{text(member(c, "why"))};
      CHECK(said(key, value) == expected);
      if (c.HasMember("entries"))
      {
         // Its members pack to its bytes, and what is taken is that row
         const auto stated = rowOf(c);
         CHECK(psio::to_pssz(stated) == value);
         if (taken)
         {
            REQUIRE(psio::validate_pssz<CodeEntriesRow>(std::span<const char>{value}).ok());
            CHECK(psio::from_pssz<CodeEntriesRow>(psio::trusted{std::span<const char>{value}}) ==
                  stated);
         }
      }
      else
      {
         // (an accepted case states its members)
         CHECK(!taken);
      }
      if (c.HasMember("skipping"))
      {
         // A reader that skips what it does not know reads a row from
         // these bytes: the check must not be such a reader
         ++skipped;
         const std::span<const char> view{value};
         const bool                  reads = psio::validate_pssz<CodeEntriesRow>(view).ok();
         CHECK(reads);
         if (reads)
            CHECK(psio::from_pssz<CodeEntriesRow>(psio::trusted{view}) ==
                  rowOf(member(c, "skipping")));
         // (a member more is a matter of the format)
         CHECK(expected == std::string{to_string(NotCodeEntries::format)});
      }
      ++met[expected];
   }
   // Every refusal and a row that is taken
   CHECK(met.size() == 8);
   CHECK(met["accepted"] >= 9);
   CHECK(skipped >= 4);
}

// EVERY NEAR NEIGHBOUR OF A ROW (the vector file's `sweep`): the row, each
// byte of it changed four ways, each beginning of it and the row with four
// tails, and the row under each neighbour of its key. What the check says
// of each is the letter the file has for it, and whatever the check takes
// is exactly its own packing. The last of the file's rows is one the check
// refuses, of account 0: no near neighbour of an account's row is such a
// row under its own key.
TEST_CASE("code entries: every near neighbour of a row is judged as the vectors say")
{
   const auto  file  = load();
   const Json& sweep = member(file, "sweep");
   // The letters are the file's
   const Json& letters = member(sweep, "letters");
   REQUIRE(letters.IsObject());
   CHECK(letters.MemberCount() == 8);
   CHECK(text(member(letters, "a")) == "accepted");
   for (const auto& [name, refusal] : allRefusals)
   {
      INFO(name);
      const std::string one(1, letter(refusal));
      CHECK(std::string{text(member(letters, one.c_str()))} == std::string{to_string(refusal)});
   }
   std::vector<std::uint8_t> changes;
   for (const Json& change : cases(sweep, "changes").GetArray())
      changes.push_back(n8(change));
   std::vector<std::vector<char>> tails;
   for (const Json& tail : cases(sweep, "tails").GetArray())
      tails.push_back(unhex(tail));
   CHECK(changes.size() == 4);
   CHECK(tails.size() == 4);
   // Each byte of `bytes` with each change in it, byte by byte
   const auto changed = [&](const std::vector<char>& bytes)
   {
      std::vector<std::vector<char>> all;
      for (std::size_t at = 0; at < bytes.size(); ++at)
         for (const auto change : changes)
         {
            auto other = bytes;
            other[at]  = static_cast<char>(static_cast<std::uint8_t>(other[at]) ^ change);
            all.push_back(std::move(other));
         }
      return all;
   };
   std::set<char> met;
   const Json&    of = cases(sweep, "of");
   CHECK(of.Size() >= 4);
   for (const Json& c : of.GetArray())
   {
      const auto name = nameOf(c);
      INFO(name);
      const auto key   = unhex(member(c, "key"));
      const auto value = unhex(member(c, "value"));
      // The row; each byte of it changed; each beginning of it; the row
      // with each tail
      std::vector<std::vector<char>> inputs;
      inputs.push_back(value);
      for (auto& other : changed(value))
         inputs.push_back(std::move(other));
      for (std::size_t cut = 0; cut < value.size(); ++cut)
         inputs.emplace_back(value.begin(), value.begin() + static_cast<std::ptrdiff_t>(cut));
      for (const auto& tail : tails)
      {
         auto longer = value;
         longer.insert(longer.end(), tail.begin(), tail.end());
         inputs.push_back(std::move(longer));
      }
      std::string verdicts;
      std::size_t notItsPacking = 0;
      for (const auto& bytes : inputs)
      {
         const auto refusal = codeEntriesRowRefusal(key, bytes);
         if (!refusal && !takenIsItsOwnPacking(bytes))
            ++notItsPacking;
         verdicts.push_back(letter(refusal));
      }
      CHECK(notItsPacking == 0);
      const std::string expected{text(member(c, "verdicts"))};
      REQUIRE(verdicts.size() == expected.size());
      // The inputs that are judged otherwise, by their number
      std::string differ;
      for (std::size_t at = 0; at < expected.size(); ++at)
         if (verdicts[at] != expected[at])
            differ += std::to_string(at) + " ";
      INFO("judged otherwise: " << differ);
      CHECK(verdicts == expected);
      std::string keys;
      for (const auto& other : changed(key))
         keys.push_back(letter(codeEntriesRowRefusal(other, value)));
      CHECK(keys == std::string{text(member(c, "keys"))});
      met.insert(verdicts.begin(), verdicts.end());
   }
   // Every answer the check has is met
   CHECK(met.size() == 8);
}

TEST_CASE("code entries: the key is the table, the index and the account, as the code row's")
{
   // alice is 0x0917'8f00'0000'0000 as a number; a key has it most
   // significant byte first, after the table (34 = 0x0022) and the index
   // (0).
   const AccountNumber alice{"alice"};
   CHECK(alice.value == 0x0917'8f00'0000'0000u);
   const std::string key = hex(psio::to_key(codeEntriesKey(alice)));
   CHECK(key == "00220009178f0000000000");
   CHECK(hex(psio::to_key(rowWith(alice, {{1, 0xab}}).key())) == key);
   // The code row's key of the same account differs in the table only
   const std::string code = hex(psio::to_key(codeKey(alice)));
   CHECK(code == "00020009178f0000000000");
   CHECK(key.substr(4) == code.substr(4));
}

// THESE LITERALS ARE WHAT HOLD THE ENTRY'S HEADER AT ONE BYTE (the "21"
// before each entry: the size of its fixed part). CodeEntry states that an
// entry packs to at most 255 bytes, and the first checks below hold that
// statement itself: without it the header would rest on what the members
// happen to add up to. A member more does not widen the header (an entry
// it takes past 255 bytes is refused). A change of the stated cap to more
// than 255 does: it changes every stored row and is a hard fork, and
// these bytes then no longer come out.
TEST_CASE("code entries: a row in canonical form is taken and its bytes are these")
{
   REQUIRE(psio::max_dynamic_data_v<CodeEntry>.has_value());
   CHECK(*psio::max_dynamic_data_v<CodeEntry> == 255);
   CHECK(psio::auto_pssz_width_v<CodeEntry> == 1);
   const AccountNumber alice{"alice"};
   const auto          one = rowWith(alice, {{site_files::siteKind, 0xab}});
   CHECK(hex(psio::to_pssz(one)) == workedExample);
   CHECK(psio::to_pssz(one).size() == 54);
   CHECK(checked(one) == "accepted");
   // Two entries, written out from the rules as the one is
   const auto two = rowWith(alice, {{site_files::siteKind, 0xab}, {2, 0xcd}});
   CHECK(hex(psio::to_pssz(two)) == twoEntries);
   CHECK(psio::to_pssz(two).size() == 92);
   CHECK(checked(two) == "accepted");
   // Every kind there is, in rising order: the most a row holds
   CodeEntriesRow full{.account = alice};
   for (unsigned kind = 1; kind <= 255; ++kind)
   {
      CodeEntry entry{.kind = static_cast<std::uint8_t>(kind)};
      entry.hash.fill(static_cast<std::uint8_t>(kind));
      full.entries.push_back(entry);
   }
   CHECK(full.entries.size() == 255);
   CHECK(psio::to_pssz(full).size() == 16 + 38 * 255);
   CHECK(psio::to_pssz(full).size() == CodeEntriesRow::maxPacked);
   CHECK(checked(full) == "accepted");
   // Kinds need not be next to each other
   CHECK(checked(rowWith(alice, {{1, 9}, {7, 9}, {255, 1}})) == "accepted");
}

// Each rule in words of its own, and bytes that are not exactly a packed
// row: no bytes, one byte too many, one too few.
TEST_CASE("code entries: a row that breaks a rule is refused in the rule's own words")
{
   const AccountNumber alice{"alice"};
   const auto          keyChars = psio::to_key(codeEntriesKey(alice));
   const std::vector<char> key(keyChars.begin(), keyChars.end());
   const auto              packed = psio::to_pssz(rowWith(alice, {{1, 0xab}, {2, 0xcd}}));
   const std::string       format = "CodeEntriesRow has invalid format";
   CHECK(said(key, packed) == "accepted");
   CHECK(said(key, {}) == format);
   auto longer = packed;
   longer.push_back(0);
   CHECK(said(key, longer) == format);
   auto shorter = packed;
   shorter.pop_back();
   CHECK(said(key, shorter) == format);
   // (bytes longer than the longest row are refused before they are
   // looked into: 256 entries, which pack well)
   CodeEntriesRow wide{.account = alice};
   for (unsigned kind = 0; kind <= 255; ++kind)
   {
      CodeEntry entry{.kind = static_cast<std::uint8_t>(kind)};
      entry.hash.fill(1);
      wide.entries.push_back(entry);
   }
   CHECK(psio::to_pssz(wide).size() == CodeEntriesRow::maxPacked + 38);
   CHECK(checked(wide) == format);

   auto longerKey = key;
   longerKey.push_back(0);
   CHECK(said(longerKey, packed) == "CodeEntriesRow has incorrect key");
   CHECK(checked(rowWith(AccountNumber{}, {{1, 0xab}})) ==
         "CodeEntriesRow is of an account whose primary is 0, which is no account");
   CHECK(checked(rowWith(AccountNumber{255}, {{1, 0xab}})) ==
         "CodeEntriesRow is of an account whose primary is 0, which is no account");
   CHECK(checked(rowWith(AccountNumber{256}, {{1, 0xab}})) == "accepted");
   CHECK(checked(rowWith(alice, {})) ==
         "CodeEntriesRow has no entry: an account with no entry has no row");
   CHECK(checked(rowWith(alice, {{0, 0xab}, {1, 0xcd}})) ==
         "CodeEntriesRow has an entry of kind 0: an account's own program is in its code row");
   CHECK(checked(rowWith(alice, {{1, 0xab}, {2, 0}})) ==
         "CodeEntriesRow has an entry whose hash is all zeros");
   CHECK(checked(rowWith(alice, {{1, 0xab}, {1, 0xcd}})) ==
         "CodeEntriesRow's kinds do not strictly rise");
   CHECK(checked(rowWith(alice, {{2, 0xab}, {1, 0xcd}})) ==
         "CodeEntriesRow's kinds do not strictly rise");
   // The first entry that breaks a rule gives the answer, by the first
   // rule it breaks: the kinds 2, 1, 0 are the second entry's
   CHECK(checked(rowWith(alice, {{2, 0xab}, {1, 0xab}, {0, 0xab}})) ==
         "CodeEntriesRow's kinds do not strictly rise");
}
