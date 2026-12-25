// The rules of doc/consensus/claims.md (gofractally/psibase#3275), held to
// the three vector files a generator wrote that imports neither node's
// code: signed-transaction.json, claim-gas.json, code-id.json
// (doc/consensus/vectors/claim_vectors.py). The Rust reader of the same
// files is rust/psibase/tests/claims_vectors.rs; this is the C++ twin
// (psibase/claims.hpp) held to the same bytes.
//
// Read here beyond what the Rust reader has today: the `header` cases of
// signed-transaction.json (the 13 packed bytes, each way) and every packed
// transaction, unpacked and packed back to the same bytes.

#include <psibase/block.hpp>
#include <psibase/claims.hpp>

#include <catch2/catch_all.hpp>
#include <rapidjson/document.h>

#include <charconv>
#include <cstdint>
#include <cstring>
#include <fstream>
#include <iterator>
#include <map>
#include <optional>
#include <set>
#include <string>
#include <string_view>
#include <vector>

using namespace psibase;

namespace
{
   using Json = rapidjson::Value;

   rapidjson::Document load(const std::string& name)
   {
      const std::string path = std::string{PSIBASE_CLAIMS_VECTORS_DIR} + "/" + name;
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

   Checksum256 hash(const Json& v)
   {
      const auto  bytes = unhex(v);
      Checksum256 result;
      REQUIRE(bytes.size() == result.size());
      std::memcpy(result.data(), bytes.data(), result.size());
      return result;
   }

   // A 64-bit integer, which the files write as decimal text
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

   std::uint16_t pattern16(const Json& v)
   {
      const auto n = n32(v);
      REQUIRE(n <= 0xffff);
      return static_cast<std::uint16_t>(n);
   }

   const Json& member(const Json& object, const char* name)
   {
      REQUIRE(object.IsObject());
      INFO("member `" << name << "`");
      REQUIRE(object.HasMember(name));
      return object[name];
   }

   // The list `name` of the file, which is not empty
   const Json& cases(const Json& file, const char* name)
   {
      const Json& list = member(file, name);
      REQUIRE(list.IsArray());
      REQUIRE(!list.Empty());
      return list;
   }

   std::string nameOf(const Json& c)
   {
      return std::string{text(member(c, "name"))};
   }

   claim_gas::Record record(const Json& c)
   {
      return claim_gas::Record{
          .current     = {.limit = n64(member(c, "limit")), .setup = n64(member(c, "setup"))},
          .previous    = {.limit = n64(member(c, "previousLimit")),
                          .setup = n64(member(c, "previousSetup"))},
          .changeBlock = n32(member(c, "changeBlock")),
      };
   }
}  // namespace

TEST_CASE("claims: what a key signs is as the vectors say")
{
   const auto file = load("signed-transaction.json");
   CHECK(text(member(file, "tag")) == transactionTag);
   CHECK(transactionTag.size() == 22);
   int                                              signIns = 0;
   std::map<Checksum256, std::vector<Checksum256>> ids;
   for (const auto& c : cases(file, "transactions").GetArray())
   {
      INFO(nameOf(c));
      const auto packed = unhex(member(c, "transaction"));
      const auto id     = sha256(packed.data(), packed.size());
      CHECK(id == hash(member(c, "id")));
      const auto blockId = hash(member(c, "blockId"));
      if (member(c, "namedBlock").IsNull())
      {
         // no block is 32 zero bytes
         CHECK(blockId == noBlockId);
         ++signIns;
      }
      else
      {
         // An id begins with its block's number, most significant byte
         // first
         const auto number = n32(member(c, "namedBlock"));
         for (int i = 0; i < 4; ++i)
            CHECK(blockId[i] == static_cast<std::uint8_t>(number >> (24 - 8 * i)));
      }
      const auto preimage = signedHashPreimage(blockId, id);
      CHECK(std::vector<char>(preimage.begin(), preimage.end()) == unhex(member(c, "preimage")));
      CHECK(preimage.size() == 86);
      CHECK(signedHash(blockId, id) == hash(member(c, "signedHash")));
      // (the hash of the file's own 86 bytes, whatever this library made)
      const auto written = unhex(member(c, "preimage"));
      CHECK(sha256(written.data(), written.size()) == hash(member(c, "signedHash")));
      ids[id].push_back(signedHash(blockId, id));
   }
   // one case names no block
   CHECK(signIns == 1);
   // The file holds one transaction on two forks: one id, two things to
   // sign
   bool twoForks = false;
   for (const auto& [id, signedHashes] : ids)
      if (signedHashes.size() == 2 && signedHashes[0] != signedHashes[1])
         twoForks = true;
   CHECK(twoForks);
}

namespace
{
   // The header a case states, member by member
   Tapos stated(const Json& c)
   {
      // A signed 64-bit number of seconds, as decimal text
      const auto   written = text(member(c, "expiration"));
      std::int64_t seconds = 0;
      const auto   end = std::from_chars(written.data(), written.data() + written.size(), seconds);
      REQUIRE(end.ec == std::errc{});
      REQUIRE(end.ptr == written.data() + written.size());
      const auto flags   = n32(member(c, "flags"));
      const auto index   = n32(member(c, "refBlockIndex"));
      REQUIRE(flags <= 0xffff);
      REQUIRE(index <= 0xff);
      return Tapos{.expiration    = TimePointSec{Seconds{seconds}},
                   .flags         = static_cast<std::uint16_t>(flags),
                   .refBlockIndex = static_cast<std::uint8_t>(index),
                   .claimBudget   = pattern16(member(c, "claimBudget"))};
   }

   bool same(const Tapos& a, const Tapos& b)
   {
      return a.expiration == b.expiration && a.flags == b.flags &&
             a.refBlockIndex == b.refBlockIndex && a.claimBudget == b.claimBudget;
   }
}  // namespace

TEST_CASE("claims: the header packs to the 13 bytes of the vectors, each way")
{
   const auto file = load("signed-transaction.json");
   for (const auto& c : cases(file, "header").GetArray())
   {
      const auto packed = unhex(member(c, "packed"));
      INFO(text(member(c, "packed")));
      CHECK(packed.size() == 13);
      const Tapos tapos = stated(c);
      CHECK(psio::to_pssz(tapos) == packed);
      REQUIRE(psio::validate_pssz<Tapos>(packed).ok());
      CHECK(same(psio::from_pssz<Tapos>(packed), tapos));
   }
   // 13 bytes and no other number: one byte less or more is not a header.
   const auto        one = unhex(member(cases(file, "header")[0], "packed"));
   std::vector<char> shorter(one.begin(), one.end() - 1);
   std::vector<char> longer = one;
   longer.push_back(0);
   CHECK(!psio::validate_pssz<Tapos>(shorter).ok());
   CHECK(!psio::validate_pssz<Tapos>(longer).ok());
}

TEST_CASE("claims: each transaction of the vectors unpacks and packs back to its bytes")
{
   const auto file = load("signed-transaction.json");
   for (const auto& c : cases(file, "transactions").GetArray())
   {
      INFO(nameOf(c));
      const auto packed = unhex(member(c, "transaction"));
      REQUIRE(psio::validate_pssz<Transaction>(packed).ok());
      const auto trx = psio::from_pssz<Transaction>(packed);
      CHECK(psio::to_pssz(trx) == packed);
      // Its header is the one the case states.
      CHECK(same(trx.tapos, stated(member(c, "tapos"))));
   }
}

TEST_CASE("claims: the block an index names is as the vectors say")
{
   const auto file    = load("signed-transaction.json");
   int        named   = 0;
   int        nothing = 0;
   for (const auto& c : cases(file, "namedBlock").GetArray())
   {
      const auto head  = n32(member(c, "head"));
      const auto index = n32(member(c, "refBlockIndex"));
      REQUIRE(index <= 0xff);
      std::optional<std::uint32_t> expected;
      if (!member(c, "names").IsNull())
         expected = n32(member(c, "names"));
      INFO("head " << head << ", index " << index);
      CHECK(namedBlock(head, static_cast<std::uint8_t>(index)) == expected);
      ++(expected ? named : nothing);
   }
   CHECK(named > 0);
   CHECK(nothing > 0);
}

// The rule against a record kept slot by slot, as a node keeps it: after
// each block becomes the head, every index names what its slot holds.
TEST_CASE("claims: the block an index names is what the record holds")
{
   std::array<std::optional<std::uint32_t>, 256> held{};
   const std::uint32_t                          last = 3 * 8192 + 300;
   for (std::uint32_t head = firstBlock; head <= last; ++head)
   {
      const auto slots  = recentBlockSlots(head);
      held[slots.recent] = head;
      if (slots.old)
         held[*slots.old] = head;
      if (head < 400 || head % 8192 < 3 || head % 8192 > 8189 || head == last)
      {
         bool same = true;
         for (std::uint32_t index = 0; index < 256; ++index)
            if (namedBlock(head, static_cast<std::uint8_t>(index)) != held[index])
            {
               same = false;
               INFO("head " << head << ", index " << index);
               CHECK(namedBlock(head, static_cast<std::uint8_t>(index)) == held[index]);
            }
         CHECK(same);
      }
   }
   // The slots a block writes
   CHECK(recentBlockSlots(firstBlock) == RecentBlockSlots{2, std::uint8_t{0x80}});
   CHECK(recentBlockSlots(3) == RecentBlockSlots{3, std::nullopt});
   CHECK(recentBlockSlots(8192) == RecentBlockSlots{0, std::uint8_t{0x81}});
   CHECK(recentBlockSlots(8193) == RecentBlockSlots{1, std::nullopt});
   CHECK(recentBlockSlots(128 * 8192) == RecentBlockSlots{0, std::uint8_t{0x80}});
   // A young chain has an old block to name: its first.
   CHECK(namedBlock(firstBlock, 0x80) == std::optional<std::uint32_t>{firstBlock});
   CHECK(namedBlock(8191, 0x80) == std::optional<std::uint32_t>{firstBlock});
   CHECK(namedBlock((1u << 20) - 1, 0x80) == std::optional<std::uint32_t>{firstBlock});
   CHECK(namedBlock(8191, 0x81) == std::nullopt);
   CHECK(namedBlock(1, 0x80) == std::nullopt);
   CHECK(namedBlock(1, 1) == std::nullopt);
   // And far along, where the slots of old blocks have come round: the
   // newest multiple of 8,192 whose quotient has the index's low 7 bits.
   const std::uint32_t head = (1u << 20) + 5 * 8192 + 17;
   CHECK(namedBlock(head, 0x80) == std::optional<std::uint32_t>{1u << 20});
   CHECK(namedBlock(head, 0x85) == std::optional<std::uint32_t>{(1u << 20) + 5 * 8192});
   CHECK(namedBlock(head, 0x86) == std::optional<std::uint32_t>{6 * 8192});
   CHECK(namedBlock(head, 17) == std::optional<std::uint32_t>{head});
   CHECK(namedBlock(head, 18) == std::optional<std::uint32_t>{head - 127});
}

TEST_CASE("claims: the budget pattern is as the vectors say")
{
   const auto file = load("claim-gas.json");
   CHECK(member(file, "top").GetUint64() == claim_gas::top);
   CHECK(n32(member(file, "reach")) == claim_gas::reach);
   CHECK(claim_gas::value(0xffff) == claim_gas::top);
   for (const auto& c : cases(file, "value").GetArray())
   {
      const auto pattern = pattern16(member(c, "pattern"));
      INFO("pattern " << pattern);
      REQUIRE(member(c, "value").IsUint64());
      CHECK(claim_gas::value(pattern) == member(c, "value").GetUint64());
   }
   for (const auto& c : cases(file, "gas").GetArray())
   {
      const auto pattern = pattern16(member(c, "pattern"));
      const auto limit   = n64(member(c, "limit"));
      INFO("limit " << limit << ", pattern " << pattern);
      CHECK(claim_gas::gas(limit, pattern) == n64(member(c, "gas")));
   }
   for (const auto& c : cases(file, "smallest").GetArray())
   {
      const auto limit  = n64(member(c, "limit"));
      const auto needed = n64(member(c, "needed"));
      std::optional<std::uint16_t> expected;
      if (!member(c, "pattern").IsNull())
         expected = pattern16(member(c, "pattern"));
      INFO("limit " << limit << ", needed " << needed);
      CHECK(claim_gas::smallest(limit, needed) == expected);
   }
}

// Every pattern is a larger value than the one before it, and `smallest`
// gives the one pattern that is enough while the one before it is not.
TEST_CASE("claims: a larger pattern is never less gas and the smallest is the smallest")
{
   bool rising = true;
   for (std::uint32_t pattern = 0; pattern < 0xffff; ++pattern)
      if (!(claim_gas::value(static_cast<std::uint16_t>(pattern)) <
            claim_gas::value(static_cast<std::uint16_t>(pattern + 1))))
      {
         rising = false;
         INFO("pattern " << pattern);
         CHECK(false);
      }
   CHECK(rising);
   const std::uint64_t most = ~std::uint64_t{0};
   for (const std::uint64_t limit :
        {std::uint64_t{1}, std::uint64_t{953}, claim_gas::top, std::uint64_t{1'000'000'000}, most})
   {
      CHECK(claim_gas::gas(limit, 0xffff) == limit);
      CHECK(claim_gas::gas(limit, 0) == 0);
      for (const std::uint64_t needed : {std::uint64_t{0}, std::uint64_t{1}, limit / 3, limit - 1, limit})
      {
         INFO("limit " << limit << ", needed " << needed);
         const auto pattern = claim_gas::smallest(limit, needed);
         REQUIRE(pattern.has_value());
         CHECK(claim_gas::gas(limit, *pattern) >= needed);
         if (*pattern > 0)
            CHECK(claim_gas::gas(limit, static_cast<std::uint16_t>(*pattern - 1)) < needed);
      }
      if (limit < most)
         CHECK(claim_gas::smallest(limit, limit + 1) == std::nullopt);
   }
}

TEST_CASE("claims: the limit in force and when it may change are as the vectors say")
{
   const auto file     = load("claim-gas.json");
   int        current  = 0;
   int        previous = 0;
   for (const auto& c : cases(file, "inForce").GetArray())
   {
      const auto rec = record(c);
      std::optional<std::uint32_t> named;
      if (!member(c, "namedBlock").IsNull())
         named = n32(member(c, "namedBlock"));
      const auto            pair = claim_gas::inForce(rec, named);
      const claim_gas::Pair expected{.limit = n64(member(c, "limitInForce")),
                                     .setup = n64(member(c, "setupInForce"))};
      INFO(text(member(c, "record")));
      CHECK(pair == expected);
      if (rec.current != rec.previous)
         ++(pair == rec.current ? current : previous);
   }
   // both pairs are in force in some case
   CHECK(current > 0);
   CHECK(previous > 0);
   int accepted = 0;
   int refused  = 0;
   for (const auto& c : cases(file, "change").GetArray())
   {
      INFO(nameOf(c));
      const bool may     = claim_gas::mayChange(record(c), n32(member(c, "block")));
      const auto outcome = text(member(c, "outcome"));
      REQUIRE((outcome == "accepted" || outcome == "refused"));
      CHECK(may == (outcome == "accepted"));
      ++(outcome == "accepted" ? accepted : refused);
   }
   CHECK(accepted > 0);
   CHECK(refused > 0);
   // A change keeps what was in force as the previous pair.
   const claim_gas::Record first{.current = {10, 1}, .previous = {10, 1}, .changeBlock = 0};
   const auto              second = claim_gas::changed(first, 700, {20, 2});
   CHECK(claim_gas::inForce(second, 699) == first.current);
   CHECK(claim_gas::inForce(second, 700) == claim_gas::Pair{20, 2});
   CHECK(claim_gas::inForce(second, std::nullopt) == claim_gas::Pair{20, 2});
   // (a block before the last change is no time for another)
   CHECK(!claim_gas::mayChange(second, 699));
}

TEST_CASE("claims: the sum over a transaction's claims is as the vectors say")
{
   const auto            file = load("claim-gas.json");
   std::set<std::string> outcomes;
   for (const auto& c : cases(file, "budget").GetArray())
   {
      INFO(nameOf(c));
      const claim_gas::Pair pair{.limit = n64(member(c, "limit")), .setup = n64(member(c, "setup"))};
      const auto            pattern = pattern16(member(c, "claimBudget"));
      std::vector<std::uint64_t> used;
      REQUIRE(member(c, "used").IsArray());
      for (const auto& u : member(c, "used").GetArray())
         used.push_back(n64(u));
      CHECK(claim_gas::gas(pair.limit, pattern) == n64(member(c, "gas")));
      const auto  settled = claim_gas::settle(pair, pattern, used);
      std::string outcome;
      if (settled)
      {
         CHECK(settled.gas == n64(member(c, "billed")));
         outcome = "accepted";
      }
      else
      {
         CHECK(member(c, "billed").IsNull());
         outcome = "refused: " + std::string{to_string(*settled.refusal)};
      }
      CHECK(outcome == text(member(c, "outcome")));
      outcomes.insert(outcome);
   }
   // accepted and each of the four refusals
   CHECK(outcomes.size() == 5);
   // A budget that is exactly the setup of its claims is enough, and leaves
   // the runs nothing. (The file has no such case.) Under the limit `top`
   // the pattern 100 states 100.
   const claim_gas::Pair     exact{.limit = claim_gas::top, .setup = 50};
   const std::uint64_t       none[]  = {0, 0};
   const std::uint64_t       one[]   = {1, 0};
   const std::uint64_t       three[] = {0, 0, 0};
   CHECK(claim_gas::runLimit(exact, 100, 2) == claim_gas::Outcome{.gas = 0});
   CHECK(claim_gas::settle(exact, 100, none) == claim_gas::Outcome{.gas = 100});
   CHECK(claim_gas::settle(exact, 100, one).refusal ==
         std::optional{claim_gas::Refusal::runOver});
   CHECK(claim_gas::settle(exact, 100, three).refusal ==
         std::optional{claim_gas::Refusal::underSetup});
}

TEST_CASE("claims: the id of code and its binding are as the vectors say")
{
   const auto file = load("code-id.json");
   for (const auto& c : cases(file, "ids").GetArray())
   {
      INFO(nameOf(c));
      const auto code     = unhex(member(c, "code"));
      const auto codeHash = sha256(code.data(), code.size());
      CHECK(codeHash == hash(member(c, "codeHash")));
      const auto id      = codeId(codeHash);
      const auto written = unhex(member(c, "codeId"));
      REQUIRE(written.size() == id.size());
      CHECK(std::memcmp(written.data(), id.data(), id.size()) == 0);
   }
   std::set<std::string> outcomes;
   for (const auto& c : cases(file, "binding").GetArray())
   {
      INFO(nameOf(c));
      const auto                 put = hash(member(c, "put"));
      std::optional<Checksum256> bound;
      if (!member(c, "bound").IsNull())
      {
         // The case is about ONE id: what is bound has the id of what is
         // put.
         const auto id      = codeId(put);
         const auto written = unhex(member(member(c, "bound"), "codeId"));
         REQUIRE(written.size() == id.size());
         CHECK(std::memcmp(written.data(), id.data(), id.size()) == 0);
         bound = hash(member(member(c, "bound"), "codeHash"));
      }
      const auto refusal = bindCodeId(bound ? &*bound : nullptr, put);
      CHECK(std::string_view{refusal ? "refused" : "accepted"} == text(member(c, "outcome")));
      // What the id is bound to afterwards: the code put where it was
      // accepted, what it was before where it was refused.
      const auto after = refusal ? bound : std::optional<Checksum256>{put};
      if (after)
         CHECK(hash(member(member(c, "after"), "codeHash")) == *after);
      else
         CHECK(member(c, "after").IsNull());
      outcomes.insert(refusal ? std::string{to_string(*refusal)} : std::string{"accepted"});
   }
   // accepted, taken and zero
   CHECK(outcomes.size() == 3);
}
