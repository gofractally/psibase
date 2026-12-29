// The rules of doc/consensus/claims.md (gofractally/psibase#3275), held to
// the three vector files a generator wrote that imports neither node's
// code: signed-transaction.json, claim-gas.json, code-hash.json
// (doc/consensus/vectors/claim_vectors.py). The Rust reader of the same
// files is rust/psibase/tests/claims_vectors.rs; this is the C++ twin
// (psibase/claims.hpp) held to the same bytes.
//
// Read here beyond what the Rust reader has today: the `header` cases of
// signed-transaction.json (the 13 packed bytes, each way) and every packed
// transaction, unpacked and packed back to the same bytes.
//
// And a fourth file, signing-head.json, which no generator wrote: the Rust
// test rust/psibase/tests/signing_head_cases.rs makes its bytes with the
// format's packer (the head a signer reads, as a record that gains a
// member).

#include <psibase/block.hpp>
#include <psibase/claims.hpp>
#include <psibase/nativeTables.hpp>
#include <psibase/serviceEntry.hpp>

#include <psio/key.hpp>

#include <catch2/catch_all.hpp>
#include <rapidjson/document.h>

#include <algorithm>
#include <charconv>
#include <cstdint>
#include <cstring>
#include <fstream>
#include <iterator>
#include <map>
#include <optional>
#include <set>
#include <span>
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

TEST_CASE("claims: the head a signer reads packs to the 67 bytes of the vectors, each way")
{
   const auto     file = load("signed-transaction.json");
   std::set<bool> finals;
   for (const auto& c : cases(file, "signingHead").GetArray())
   {
      INFO(nameOf(c));
      const auto   written = text(member(c, "headTime"));
      std::int64_t seconds = 0;
      const auto   end = std::from_chars(written.data(), written.data() + written.size(), seconds);
      REQUIRE(end.ec == std::errc{});
      REQUIRE(end.ptr == written.data() + written.size());
      const auto index = n32(member(c, "refBlockIndex"));
      REQUIRE(index <= 0xff);
      REQUIRE(member(c, "isFinal").IsBool());
      const SigningHead head{.headNum       = n32(member(c, "headNum")),
                             .headTime      = TimePointSec{Seconds{seconds}},
                             .refBlockIndex = static_cast<std::uint8_t>(index),
                             .refBlockNum   = n32(member(c, "refBlockNum")),
                             .refBlockId    = hash(member(c, "refBlockId")),
                             .isFinal       = member(c, "isFinal").GetBool(),
                             .claimGasLimit = n64(member(c, "claimGasLimit")),
                             .claimGasSetup = n64(member(c, "claimGasSetup"))};
      const auto packed = unhex(member(c, "packed"));
      CHECK(packed.size() == 67);
      CHECK(psio::to_pssz(head) == packed);
      REQUIRE(psio::validate_pssz<SigningHead>(packed).ok());
      CHECK(psio::from_pssz<SigningHead>(packed) == head);
      // The index it gives names the block it gives
      CHECK(namedBlock(head.headNum, head.refBlockIndex) == std::optional{head.refBlockNum});
      for (int i = 0; i < 4; ++i)
         CHECK(head.refBlockId[i] == static_cast<std::uint8_t>(head.refBlockNum >> (24 - 8 * i)));
      // It holds together, and with its index, its number or one of the
      // id's first four bytes changed it does not
      CHECK(head.namesItsBlock());
      {
         auto other = head;
         other.refBlockIndex ^= 1;
         CHECK(!other.namesItsBlock());
         other = head;
         other.refBlockNum ^= 1;
         CHECK(!other.namesItsBlock());
         for (int i = 0; i < 4; ++i)
         {
            other = head;
            other.refBlockId[i] ^= 1;
            CHECK(!other.namesItsBlock());
         }
         // (the rest of the id is not the signer's to judge)
         other = head;
         other.refBlockId[4] ^= 1;
         CHECK(other.namesItsBlock());
      }
      finals.insert(head.isFinal);
   }
   // one head names a final block, one does not
   CHECK(finals.size() == 2);
}

// The head as a record that gains a member (gofractally/psibase#3481):
// doc/consensus/vectors/signing-head.json, whose bytes the format's packer
// made (rust/psibase/tests/signing_head_cases.rs writes the file; its
// second test is the Rust twin of this one). A member the head gains is an
// optional with one slot in the fixed part and its value after the fixed
// part (the pSSZ specification, sections 7.2 and 7.3). The format's reader
// reads the eight members of today from a head that has such a member,
// present or absent, and refuses bytes whose slots are not offsets. A
// reader by place does neither, and the 67 bytes of today do not tell the
// two apart: these three cases do.
TEST_CASE("claims: a head that gained a member is read, and slots that are not offsets are refused")
{
   const auto               file = load("signing-head.json");
   std::vector<std::string> names;
   for (const auto& c : cases(file, "cases").GetArray())
   {
      INFO(nameOf(c));
      names.push_back(nameOf(c));
      const auto packed  = unhex(member(c, "packed"));
      const auto outcome = text(member(c, "outcome"));
      if (outcome == "refused")
      {
         CHECK(!psio::validate_pssz<SigningHead>(packed).ok());
#ifndef COMPILING_WASM
         CHECK_THROWS(psio::from_pssz<SigningHead>(packed));
#endif
         continue;
      }
      REQUIRE(outcome == "accepted");
      const auto   written = text(member(c, "headTime"));
      std::int64_t seconds = 0;
      const auto   end = std::from_chars(written.data(), written.data() + written.size(), seconds);
      REQUIRE(end.ec == std::errc{});
      REQUIRE(end.ptr == written.data() + written.size());
      const auto index = n32(member(c, "refBlockIndex"));
      REQUIRE(index <= 0xff);
      REQUIRE(member(c, "isFinal").IsBool());
      const SigningHead head{.headNum       = n32(member(c, "headNum")),
                             .headTime      = TimePointSec{Seconds{seconds}},
                             .refBlockIndex = static_cast<std::uint8_t>(index),
                             .refBlockNum   = n32(member(c, "refBlockNum")),
                             .refBlockId    = hash(member(c, "refBlockId")),
                             .isFinal       = member(c, "isFinal").GetBool(),
                             .claimGasLimit = n64(member(c, "claimGasLimit")),
                             .claimGasSetup = n64(member(c, "claimGasSetup"))};
      // The eight members the case gives, whatever the head gained
      REQUIRE(psio::validate_pssz<SigningHead>(packed).ok());
      CHECK(psio::from_pssz<SigningHead>(packed) == head);
      CHECK(head.namesItsBlock());
   }
   // The three cases, by name: a case the file gains is given its place here
   const std::vector<std::string> expected{
       "an added member is present",
       "an added member is absent",
       "four bytes more in the fixed part that are not offsets",
   };
   CHECK(names == expected);
}

// What a sign-in's one action carries (LoginData) and the action's name
TEST_CASE("claims: a sign-in's own data packs to the bytes of the vectors, each way")
{
   const auto  file = load("signed-transaction.json");
   const auto& list = cases(file, "loginData");
   REQUIRE(list.Size() >= 4);
   std::set<std::vector<char>> distinct;
   for (const auto& c : list.GetArray())
   {
      const std::string host{text(member(c, "rootHost"))};
      INFO(host << " " << n32(member(c, "nonce")));
      const LoginData data{.rootHost = host, .nonce = n32(member(c, "nonce"))};
      const auto      packed = unhex(member(c, "packed"));
      CHECK(psio::to_pssz(data) == packed);
      REQUIRE(psio::validate_pssz<LoginData>(packed).ok());
      const auto read = psio::from_pssz<LoginData>(packed);
      CHECK(read.rootHost == data.rootHost);
      CHECK(read.nonce == data.nonce);
      CHECK(psio::to_pssz(MethodNumber{"loginSys"}) == unhex(member(c, "method")));
      distinct.insert(packed);
   }
   CHECK(distinct.size() == list.Size());
   // The sign-in among the transactions is that action whole, with the
   // first case's data, and its header names no block
   bool found = false;
   for (const auto& c : cases(file, "transactions").GetArray())
   {
      if (!member(c, "namedBlock").IsNull())
         continue;
      const auto packed = unhex(member(c, "transaction"));
      const auto trx    = psio::from_pssz<Transaction>(packed);
      REQUIRE(trx.actions.size() == 1);
      CHECK(trx.actions[0].method == MethodNumber{"loginSys"});
      CHECK(trx.actions[0].rawData == unhex(member(list[0], "packed")));
      CHECK(trx.tapos.refBlockIndex == 0);
      CHECK((trx.tapos.flags & Tapos::do_not_broadcast_flag) != 0);
      found = true;
   }
   CHECK(found);
}

// A transaction with its proofs, as it is sent: no subjectiveData
TEST_CASE("claims: a signed transaction packs to the bytes of the vectors, each way")
{
   const auto  file = load("signed-transaction.json");
   const auto& list = cases(file, "signedTransaction");
   REQUIRE(list.Size() >= 5);
   std::set<std::size_t> counts;
   bool                  emptyProof = false;
   for (const auto& c : list.GetArray())
   {
      INFO(nameOf(c));
      const auto transaction = unhex(member(c, "transaction"));
      REQUIRE(psio::validate_pssz<Transaction>(transaction).ok());
      SignedTransaction trx;
      trx.transaction = psio::shared_pssz<Transaction>{psio::from_pssz<Transaction>(transaction)};
      REQUIRE(std::vector<char>(trx.transaction.data(),
                                trx.transaction.data() + trx.transaction.size()) == transaction);
      REQUIRE(member(c, "proofs").IsArray());
      for (const auto& proof : member(c, "proofs").GetArray())
      {
         trx.proofs.push_back(unhex(proof));
         emptyProof = emptyProof || trx.proofs.back().empty();
      }
      const auto packed = unhex(member(c, "packed"));
      CHECK(psio::to_pssz(trx) == packed);
      REQUIRE(psio::validate_pssz<SignedTransaction>(packed).ok());
      const auto read = psio::from_pssz<SignedTransaction>(packed);
      CHECK(std::vector<char>(read.transaction.data(),
                              read.transaction.data() + read.transaction.size()) == transaction);
      CHECK(read.proofs == trx.proofs);
      CHECK(!read.subjectiveData.has_value());
      counts.insert(trx.proofs.size());
   }
   // none, one and two proofs, and an empty one among them
   CHECK(counts == std::set<std::size_t>{0, 1, 2});
   CHECK(emptyProof);
}

// The block a node names for a signer (doc/consensus/claims.md, section
// 8): the newest final block while the record still holds it (the head is
// less than 128 blocks past it), otherwise the head, not final.
TEST_CASE("claims: a node names the newest final block while its record holds it")
{
   auto idOf = [](std::uint32_t num)
   {
      Checksum256 id;
      id.fill(0xc3);
      for (int i = 0; i < 4; ++i)
         id[i] = static_cast<std::uint8_t>(num >> (24 - 8 * i));
      return id;
   };
   const TimePointSec    time{Seconds{1'800'000'000}};
   const claim_gas::Pair pair{.limit = 77, .setup = 5};
   // A record that holds every block from `from` to the head, as a node's
   // does, and says which slot it was asked for
   std::optional<std::uint8_t> asked;
   auto headFor = [&](std::uint32_t head, std::uint32_t final, std::uint32_t from = 2)
   {
      asked.reset();
      return signingHead(head, idOf(head), time, final, pair,
                         [&](std::uint8_t slot) -> std::optional<Checksum256>
                         {
                            asked = slot;
                            const auto named = namedBlock(head, slot);
                            if (!named || *named < from)
                               return std::nullopt;
                            return idOf(*named);
                         });
   };
   // The cases are the vectors' (one list for both languages)
   const auto  file = load("signed-transaction.json");
   const auto& list = cases(file, "headNamed");
   REQUIRE(list.Size() >= 14);
   std::set<bool> finals;
   for (const auto& c : list.GetArray())
   {
      INFO(nameOf(c));
      const auto head  = n32(member(c, "headNum"));
      const auto final = n32(member(c, "finalNum"));
      const auto from  = n32(member(c, "heldFrom"));
      const auto index = n32(member(c, "refBlockIndex"));
      const auto names = n32(member(c, "refBlockNum"));
      REQUIRE(index <= 0xff);
      REQUIRE(member(c, "isFinal").IsBool());
      const auto got = headFor(head, final, from);
      CHECK(got == SigningHead{.headNum       = head,
                               .headTime      = time,
                               .refBlockIndex = static_cast<std::uint8_t>(index),
                               .refBlockNum   = names,
                               .refBlockId    = idOf(names),
                               .isFinal       = member(c, "isFinal").GetBool(),
                               .claimGasLimit = 77,
                               .claimGasSetup = 5});
      CHECK(got.pair() == pair);
      // The record is asked for one slot at most: the final block's
      if (asked)
         CHECK(*asked == (final & 0x7f));
      // What it names is what its index names on that chain
      CHECK(namedBlock(head, got.refBlockIndex) == std::optional{got.refBlockNum});
      finals.insert(got.isFinal);
   }
   CHECK(finals.size() == 2);
   // What a key signs for it is the hash with the named block's id
   const auto  head = headFor(390, 387);
   Checksum256 id;
   id.fill(7);
   CHECK(head.signedHash(id) == signedHash(idOf(387), id));

   // THE DEFAULT PAIR IS THE RULE'S (doc/consensus/claims.md, section 7),
   // held to the file the Rust library's tests read too: `table.default`
   // of claim-gas.json, the record of a chain that has not written a pair
   // of its own. (The fault, gofractally/psibase#3416: a setup of 100,000
   // here, a tenth of the rule's, which no file was asked about.) Then the
   // one figure by count, and the pattern for one, two and 84 signatures
   // under them: the smallest whose gas covers the setups and the checks
   {
      const auto gasFile = load("claim-gas.json");
      const auto first   = record(member(member(gasFile, "table"), "default"));
      CHECK(first.current == claim_gas::defaultPair);
      CHECK(first.previous == claim_gas::defaultPair);
      CHECK(first.changeBlock == 0);
   }
   CHECK(claim_gas::defaultPair == claim_gas::Pair{.limit = 4'294'967'296, .setup = 1'000'000});
   CHECK(claim_gas::signatureCheck == 50'000'000);
   for (std::uint64_t signatures : {1u, 2u, 84u})
   {
      const std::vector<std::uint64_t> needs(signatures, claim_gas::signatureCheck);
      const auto pattern = claim_gas::budget(claim_gas::defaultPair, needs);
      REQUIRE(pattern.has_value());
      const std::uint64_t needed = signatures * (1'000'000 + 50'000'000);
      CHECK(claim_gas::gas(4'294'967'296, *pattern) >= needed);
      CHECK(claim_gas::gas(4'294'967'296, static_cast<std::uint16_t>(*pattern - 1)) < needed);
      // (and the transaction is then within its budget when each check
      // uses all it may)
      CHECK(claim_gas::settle(claim_gas::defaultPair, *pattern, needs));
   }
   // (85 signatures need more than the whole limit)
   CHECK(claim_gas::budget(claim_gas::defaultPair,
                           std::vector<std::uint64_t>(85, claim_gas::signatureCheck)) ==
         std::nullopt);
   CHECK(claim_gas::budget(claim_gas::defaultPair, {}) == std::optional{std::uint16_t{0}});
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

// THE CLAIM GAS RECORD'S ROW (native table 32, psibase/nativeTables.hpp)
// is the bytes the file says: its number, its key, the record of a chain
// with no row, and a row whose two pairs differ. The Rust library's row is
// held to the same members of the same file
// (`the_claim_gas_row_is_the_bytes_the_vectors_say`,
// rust/psibase/tests/claims_vectors.rs), so the two rows are one form.
TEST_CASE("claims: the claim gas row is the bytes the vectors say")
{
   const auto  file  = load("claim-gas.json");
   const auto& table = member(file, "table");
   CHECK(n32(member(table, "number")) == claimGasTable);
   const auto key = psio::to_key(ClaimGasRow::key());
   CHECK(std::vector<char>(key.begin(), key.end()) == unhex(member(table, "key")));

   // No row: the default pair as both pairs, never changed
   const auto& first = member(table, "default");
   CHECK(ClaimGasRow{}.record() == record(first));
   CHECK(psio::to_pssz(ClaimGasRow{}) == unhex(member(first, "value")));

   // A row: its members one after the other, 36 bytes, and back
   const auto& example = member(table, "row");
   const auto  held    = record(example);
   CHECK(!(held.current == held.previous));
   const ClaimGasRow row{.limit         = held.current.limit,
                         .setup         = held.current.setup,
                         .previousLimit = held.previous.limit,
                         .previousSetup = held.previous.setup,
                         .changeBlock   = held.changeBlock};
   CHECK(std::vector<char>(key.begin(), key.end()) == unhex(member(example, "key")));
   const auto value = unhex(member(example, "value"));
   CHECK(value.size() == 36);
   CHECK(psio::to_pssz(row) == value);
   REQUIRE(psio::validate_pssz<ClaimGasRow>(value).ok());
   CHECK(psio::from_pssz<ClaimGasRow>(value) == row);
   CHECK(row.record() == held);
}

namespace
{
   // The row that holds a record
   ClaimGasRow rowOf(const claim_gas::Record& record)
   {
      return ClaimGasRow{.limit         = record.current.limit,
                         .setup         = record.current.setup,
                         .previousLimit = record.previous.limit,
                         .previousSetup = record.previous.setup,
                         .changeBlock   = record.changeBlock};
   }

   // The record a row of 36 bytes holds
   claim_gas::Record unpackRecord(const Json& v)
   {
      const auto bytes = unhex(v);
      REQUIRE(bytes.size() == 36);
      REQUIRE(psio::validate_pssz<ClaimGasRow>(bytes).ok());
      return psio::from_pssz<ClaimGasRow>(bytes).record();
   }

   // What a case of the file says of its put, in the words the checks
   // below make of the library's answer
   std::string statedOutcome(const Json& c)
   {
      const auto outcome = text(member(c, "outcome"));
      REQUIRE((outcome == "accepted" || outcome == "refused"));
      if (outcome == "accepted")
         return "accepted";
      return "refused: " + std::string{text(member(c, "why"))};
   }

   std::string outcomeOf(const std::optional<claim_gas::NotWritten>& refusal)
   {
      return refusal ? "refused: " + to_string(*refusal) : std::string{"accepted"};
   }
}  // namespace

// EVERY VALUE THE TABLE'S CASES PUT THAT IS 36 BYTES IS A ROW and packs
// back to its bytes (`table.puts` and `table.rows` of claim-gas.json); a
// value of another length is a case of the row's form. The Rust library's
// test of the row reads the same two lists
// (`the_claim_gas_row_is_the_bytes_the_vectors_say`).
TEST_CASE("claims: every 36-byte value of the claim gas table's cases is a row")
{
   const auto  file  = load("claim-gas.json");
   const auto& table = member(file, "table");
   int         rows  = 0;
   for (const char* list : {"puts", "rows"})
   {
      for (const auto& c : cases(table, list).GetArray())
      {
         INFO(list << ": " << nameOf(c));
         const auto value = unhex(member(c, "value"));
         if (value.size() == 36)
         {
            REQUIRE(psio::validate_pssz<ClaimGasRow>(value).ok());
            const auto row = psio::from_pssz<ClaimGasRow>(value);
            CHECK(psio::to_pssz(row) == value);
            CHECK(rowOf(row.record()) == row);
            ++rows;
         }
         else
            CHECK(text(member(c, "why")) == "ClaimGasRow has invalid format");
      }
   }
   CHECK(rows >= 30);
}

// WHAT A PUT OF THE RECORD IS HELD TO ONCE ITS FORM AND ITS KEY ARE RIGHT
// (doc/consensus/claims-build.md, 4.2: G3 to G5), case by case as the file
// says (`table.puts`), and every `change` case of the file as a put. The
// Rust library's `written` is held to the same cases
// (`a_put_of_the_claim_gas_record_is_as_the_vectors_say`), so the two
// functions are one rule.
TEST_CASE("claims: a put of the claim gas record is as the vectors say")
{
   const auto                 file  = load("claim-gas.json");
   const auto&                table = member(file, "table");
   const auto                 key   = unhex(member(table, "key"));
   std::map<std::string, int> outcomes;
   for (const auto& c : cases(table, "puts").GetArray())
   {
      INFO(nameOf(c));
      // (the form and the key are the node's to look at, before this)
      if (unhex(member(c, "value")).size() != 36 || unhex(member(c, "key")) != key)
         continue;
      const auto before  = member(c, "before").IsNull() ? claim_gas::defaultRecord
                                                        : unpackRecord(member(c, "before"));
      const auto outcome = outcomeOf(
          claim_gas::written(before, unpackRecord(member(c, "value")), n32(member(c, "block"))));
      CHECK(outcome == statedOutcome(c));
      ++outcomes[outcome];
   }
   // accepted and each of the three refusals
   CHECK(outcomes.size() == 4);
   CHECK(outcomes["accepted"] >= 10);

   // `change`: a record and a block in which its pair may change or may
   // not. As a put: the record changed in that block to another pair.
   const std::optional tooSoon{claim_gas::NotWritten{.kind = claim_gas::NotWritten::tooSoon}};
   int                 accepted = 0;
   int                 refused  = 0;
   for (const auto& c : cases(file, "change").GetArray())
   {
      INFO(nameOf(c));
      const auto            before = record(c);
      const auto            block  = n32(member(c, "block"));
      const claim_gas::Pair other{.limit = before.current.limit + 1, .setup = before.current.setup};
      const auto            result =
          claim_gas::written(before, claim_gas::changed(before, block, other), block);
      const auto outcome = text(member(c, "outcome"));
      REQUIRE((outcome == "accepted" || outcome == "refused"));
      if (outcome == "accepted")
      {
         CHECK((result == std::nullopt));
         ++accepted;
      }
      else
      {
         CHECK((result == tooSoon));
         ++refused;
      }
      // The record itself, put again, is taken in any block.
      CHECK((claim_gas::written(before, before, block) == std::nullopt));
   }
   CHECK(accepted > 0);
   CHECK(refused > 0);
}

// G6 (doc/consensus/claims-build.md, 4.2) AS THE LIBRARY HAS IT: what
// `claim_gas::changedBy` answers for a put that changes the pair, case by
// case as the file says (`table.changedBy`): yes where the transaction
// that makes the put has a claim and its own proofs are accepted under the
// pair it writes. Every case is a transaction the pair in force accepts.
// THIS SHOWS THE FUNCTION AND NOTHING OF A CHAIN. The Rust library's
// `changed_by` is held to the same cases
// (`what_the_library_answers_for_a_change_of_the_claim_gas_pair`).
TEST_CASE("claims: what the library answers for a change of the claim gas pair")
{
   const auto file = load("claim-gas.json");
   const auto pair = [](const Json& v)
   { return claim_gas::Pair{.limit = n64(member(v, "limit")), .setup = n64(member(v, "setup"))}; };
   // numbers the file writes as decimal text
   const auto numbers = [](const Json& v)
   {
      REQUIRE(v.IsArray());
      std::vector<std::uint64_t> result;
      for (const auto& n : v.GetArray())
         result.push_back(n64(n));
      return result;
   };
   // numbers the file writes as numbers
   const auto plain = [](const Json& v)
   {
      REQUIRE(v.IsArray());
      std::vector<std::uint64_t> result;
      for (const auto& n : v.GetArray())
      {
         REQUIRE(n.IsUint64());
         result.push_back(n.GetUint64());
      }
      return result;
   };
   std::map<std::string, int> outcomes;
   for (const auto& c : cases(member(file, "table"), "changedBy").GetArray())
   {
      INFO(nameOf(c));
      const auto inForce = pair(member(c, "inForce"));
      const auto written = pair(member(c, "written"));
      CHECK(!(inForce == written));
      const auto pattern = pattern16(member(c, "claimBudget"));
      const auto counted = numbers(member(c, "counted"));
      const auto called  = plain(member(c, "called"));
      const auto pages   = plain(member(c, "pages"));
      REQUIRE(counted.size() == called.size());
      REQUIRE(counted.size() == pages.size());
      std::vector<claim_gas::Run> runs;
      for (std::size_t i = 0; i < counted.size(); ++i)
         runs.push_back({.counted = counted[i], .called = called[i], .pages = pages[i]});
      // What each run used under either pair: what it counted, the setup
      // of each code it called, and for each page its instances held a
      // quarter of the setup, rounded down. BY HAND here, with the divisor
      // written out and not asked of the library: the library's
      // `Run::used` has to give the same, and so have the file's numbers,
      // which the generator made with its own divisor.
      const auto used = [&](claim_gas::Pair under)
      {
         std::vector<std::uint64_t> result;
         for (const auto& run : runs)
            result.push_back(run.counted + run.called * under.setup +
                             run.pages * (under.setup / 4));
         return result;
      };
      for (const auto under : {inForce, written})
      {
         const auto byHand = used(under);
         for (std::size_t i = 0; i < runs.size(); ++i)
            CHECK((runs[i].used(under) == static_cast<unsigned __int128>(byHand[i])));
      }
      CHECK(used(inForce) == numbers(member(c, "usedInForce")));
      CHECK(used(written) == numbers(member(c, "usedWritten")));
      CHECK(claim_gas::gas(written.limit, pattern) == n64(member(c, "gasWritten")));
      const auto usedInForce = used(inForce);
      CHECK(static_cast<bool>(claim_gas::settle(inForce, pattern, usedInForce)));
      const auto outcome = outcomeOf(claim_gas::changedBy(written, pattern, runs));
      CHECK(outcome == statedOutcome(c));
      // Accepted under the pair written is exactly: the budget rules take
      // what the runs used under it.
      const auto usedWritten = used(written);
      CHECK((outcome == "accepted") ==
            (!runs.empty() && static_cast<bool>(claim_gas::settle(written, pattern, usedWritten))));
      ++outcomes[outcome];
   }
   // accepted, no claim, and the three refusals of a budget
   CHECK(outcomes.size() == 5);
   CHECK(outcomes["accepted"] >= 4);

   // Beside the file: what a run used under the pair written is counted
   // in more than 64 bits. (The largest numbers: the budget is the whole
   // limit, one setup is all of it, and the run called a code.)
   const std::uint64_t most64 = ~std::uint64_t{0};
   const auto          one    = [](claim_gas::Pair under, claim_gas::Run run)
   {
      const claim_gas::Run runs[] = {run};
      return claim_gas::changedBy(under, 0xffff, runs);
   };
   const std::optional over{claim_gas::NotWritten{.kind    = claim_gas::NotWritten::notAccepted,
                                                  .refusal = claim_gas::Refusal::runOver}};
   // (the one claim's own setup is the whole budget: a run of nothing is
   // within what is left, and a unit, a page or a called code is over)
   const claim_gas::Pair most{.limit = most64, .setup = most64};
   CHECK((one(most, {0, 0, 0}) == std::nullopt));
   for (const claim_gas::Run run :
        {claim_gas::Run{1, 0, 0}, claim_gas::Run{0, 1, 0}, claim_gas::Run{0, 0, 1},
         claim_gas::Run{most64, most64, most64}})
   {
      INFO(run.counted << ", " << run.called << ", " << run.pages);
      CHECK((one(most, run) == over));
   }
   // Half of it as the setup: 2^63 - 1, so that 2^63 is left for the run,
   // and a page is 2^61 - 1 (the quarter, rounded down). A called code
   // and one unit are exactly what is left; four pages are within it by
   // four units, and five are over.
   const claim_gas::Pair half{.limit = most64, .setup = most64 / 2};
   CHECK(claim_gas::page(half.setup) == (std::uint64_t{1} << 61) - 1);
   struct Half
   {
      claim_gas::Run run;
      bool           accepted;
   };
   for (const Half& h : {Half{{0, 1, 0}, true}, Half{{1, 1, 0}, true}, Half{{2, 1, 0}, false},
                         Half{{0, 0, 4}, true}, Half{{4, 0, 4}, true}, Half{{5, 0, 4}, false},
                         Half{{0, 0, 5}, false}, Half{{0, 1, 1}, false}})
   {
      INFO(h.run.counted << ", " << h.run.called << ", " << h.run.pages);
      CHECK((one(half, h.run) == (h.accepted ? std::nullopt : over)));
   }
   // A SUM THAT DOES NOT FIT ITS 128 BITS IS HELD AT THE LARGEST NUMBER,
   // NOT WRAPPED. With a setup of 2^64 - 2^61 a page is 7 * 2^59, and
   // what this run counted, its calls and its pages come to 2^128
   // exactly: wrapped, that is a run that used nothing, which the budget
   // would take (2^61 - 1 is left for the run). It is over.
   const claim_gas::Pair wide{.limit = most64, .setup = most64 - (std::uint64_t{1} << 61) + 1};
   const claim_gas::Run  wraps{
       .counted = std::uint64_t{1} << 59, .called = most64, .pages = 10'540'996'613'548'315'213ULL};
   CHECK(claim_gas::page(wide.setup) == 7 * (std::uint64_t{1} << 59));
   CHECK(claim_gas::runLimit(wide, 0xffff, 1).gas == (std::uint64_t{1} << 61) - 1);
   CHECK((wraps.used(wide) == ~static_cast<unsigned __int128>(0)));
   CHECK((one(wide, wraps) == over));
   CHECK((one(wide, {0, 0, 0}) == std::nullopt));

   // WHAT A PAGE COSTS: the setup divided by 4, rounded down, case by case
   // as the file says.
   const auto& pageCases = cases(file, "page");
   CHECK(pageCases.Size() >= 10);
   for (const auto& c : pageCases.GetArray())
   {
      INFO("a setup of " << text(member(c, "setup")));
      CHECK(claim_gas::page(n64(member(c, "setup"))) == n64(member(c, "page")));
   }
   CHECK(claim_gas::page(claim_gas::defaultSetup) == 250'000);
}

// THE DIVISOR OF A PAGE IS ONE NUMBER KEPT IN MORE PLACES THAN ONE: this
// library's `claim_gas::pagesASetup`, the Rust library's `PAGES_A_SETUP`,
// and the engine's, which it writes into its cost file
// (claim-gas-costs.json, `node.pagesASetup`). Both libraries are held to
// the cost file's, so none moves alone (the Rust test:
// `a_page_is_charged_by_the_divisor_the_cost_file_states`).
TEST_CASE("claims: a page is charged by the divisor the cost file states")
{
   const auto  file   = load("claim-gas-costs.json");
   const auto& stated = member(member(file, "node"), "pagesASetup");
   REQUIRE(stated.IsUint64());
   const std::uint64_t divisor = stated.GetUint64();
   CHECK(claim_gas::pagesASetup == divisor);
   REQUIRE(divisor > 0);
   // (and `page` is the setup divided by it, rounded down)
   for (const std::uint64_t setup : {std::uint64_t{0}, divisor - 1, divisor, divisor + 1,
                                     claim_gas::defaultSetup, ~std::uint64_t{0}})
   {
      INFO("a setup of " << setup);
      CHECK(claim_gas::page(setup) == setup / divisor);
   }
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

// The hash that names code is of the bytes as they are given, whatever
// they are (`codes` of code-hash.json).
TEST_CASE("claims: the hash of code is as the vectors say")
{
   const auto  file  = load("code-hash.json");
   const auto& codes = cases(file, "codes");
   for (const auto& c : codes.GetArray())
   {
      INFO(nameOf(c));
      const auto code = unhex(member(c, "code"));
      CHECK(sha256(code.data(), code.size()) == hash(member(c, "codeHash")));
   }
   CHECK(codes.Size() == 3);
}

// HOW A NODE ENTERS THE CODE A CLAIM NAMES (doc/consensus/claims-build.md,
// H.5; `entry` of code-hash.json): ONE action, which the file gives as two
// values. AS IT IS ENTERED (`action`, what a trace shows): sender 0,
// service 0, `verifySys`, and the 32 bytes of the claim's hash in front of
// the arguments. WHAT THE CODE IS HANDED (`handed`): the same action
// without the 32 bytes. The action is the library's (`makeVerify`, formed
// by `actionByHash`), and so is what takes the hash off it
// (`verifyRunNames`, `codeNamed`).
//
// THE CODE IS HANDED THE CLAIM IN ITS PLAIN FORM, WHATEVER THE TRANSACTION
// CARRIED. One case is made from a transaction whose claim has a longer
// fixed part (`transaction`, and `carried`, the claim's bytes in it): the
// action the library makes for that transaction's claim
// (`makeVerifyByHash`) is the file's, and its arguments hold the claim
// packed from what was read, not the bytes that were carried.
//
// The twin of `the_entry_to_a_claims_code_is_the_files_bytes`
// (rust/psibase/tests/claims_vectors.rs).
TEST_CASE("claims: the entry to a claim's code is the bytes of the vectors")
{
   const auto  file   = load("code-hash.json");
   const auto& entry  = member(file, "entry");
   const auto  verify = MethodNumber{"verifySys"};
   {
      // (the method's number, least significant byte first)
      const auto bytes = unhex(member(entry, "method"));
      REQUIRE(bytes.size() == 8);
      std::uint64_t number = 0;
      for (std::size_t i = 0; i < bytes.size(); ++i)
         number |= std::uint64_t{static_cast<unsigned char>(bytes[i])} << (8 * i);
      CHECK(verify.value == number);
   }
   const auto holds = [](std::span<const char> all, std::span<const char> part)
   { return std::search(all.begin(), all.end(), part.begin(), part.end()) != all.end(); };
   const auto bytesOf = [](std::span<const char> bytes)
   { return std::vector<char>(bytes.begin(), bytes.end()); };
   std::size_t seen = 0, beginsWithZero = 0, fromATransaction = 0;
   for (const auto& c : cases(entry, "cases").GetArray())
   {
      INFO(nameOf(c));
      const auto  code    = hash(member(c, "codeHash"));
      const auto  signed_ = hash(member(c, "signedHash"));
      const auto  proof   = unhex(member(c, "proof"));
      const auto  args    = unhex(member(c, "args"));
      const auto  entered = unhex(member(c, "action"));
      const Claim claim{code, unhex(member(c, "rawData"))};
      CHECK(!claim.namesNoCode());

      // As it is entered
      const Action action = makeVerify(signed_, claim, proof);
      CHECK(action.sender == AccountNumber{});
      CHECK(action.service == AccountNumber{});
      CHECK(action.method == verify);
      // (the hash, then the arguments)
      std::vector<char> data;
      for (const auto byte : code)
         data.push_back(static_cast<char>(byte));
      data.insert(data.end(), args.begin(), args.end());
      CHECK(action.rawData == data);
      CHECK(psio::to_pssz(action) == entered);
      // (the one former of such an action gives it from the three parts)
      CHECK(psio::to_pssz(actionByHash(code, verify, args)) == entered);

      // What the code is handed: the library takes the hash off, and the
      // rest is the arguments alone. The root of a verify run and a call
      // read the same action alike.
      const auto named = verifyRunNames(action);
      REQUIRE(named);
      CHECK(named.codeHash == code);
      CHECK(bytesOf(named.arguments) == args);
      const auto called = codeNamed(action);
      REQUIRE(called);
      CHECK(called.codeHash == code);
      CHECK(bytesOf(called.arguments) == args);
      const Action handed{.sender  = action.sender,
                          .service = action.service,
                          .method  = action.method,
                          .rawData = bytesOf(named.arguments)};
      CHECK(psio::to_pssz(handed) == unhex(member(c, "handed")));

      // What the code unpacks is what the node packed, and packed again
      // it is the file's bytes.
      REQUIRE(psio::validate_pssz<VerifyArgs>(args).ok());
      const auto read = psio::from_pssz<VerifyArgs>(args);
      CHECK(read.transactionHash == signed_);
      CHECK(read.claim == claim);
      CHECK(read.proof == proof);
      CHECK(psio::to_pssz(read) == args);

      // A case made from a transaction: the action for its claim is the
      // file's, in whatever form the transaction carries the claim.
      if (c.HasMember("transaction"))
      {
         auto       transaction = unhex(member(c, "transaction"));
         const auto carried     = unhex(member(c, "carried"));
         const auto plain       = psio::to_pssz(claim);
         CHECK(carried != plain);
         CHECK(holds(transaction, carried));
         REQUIRE(psio::validate_pssz<Transaction>(transaction).ok());
         SignedTransaction trx;
         // (the bytes as they are, not packed again from what is read)
         trx.transaction = psio::shared_pssz<Transaction>{std::move(transaction)};
         trx.proofs.push_back(proof);
         const Action of = makeVerifyByHash(trx, signed_, 0);
         CHECK(psio::to_pssz(of) == entered);
         CHECK(holds(of.rawData, plain));
         CHECK(!holds(of.rawData, carried));
         ++fromATransaction;
      }
      ++seen;
      if (std::all_of(code.begin(), code.begin() + 8, [](auto byte) { return byte == 0; }))
         ++beginsWithZero;
   }
   CHECK(seen == 5);
   // (a hash whose first eight bytes are zero names code as any other)
   CHECK(beginsWithZero >= 1);
   // (and one case is a claim that a transaction carries in a longer form)
   CHECK(fromATransaction == 1);
}

// AN ACTION BY HASH IS READ BACK to the hash and the arguments it was
// formed from; what is no action by hash is refused in the words of its
// fault, the service's before the sender's before the data's
// (doc/consensus/claims-build.md, H.5). The twin of
// `an_action_by_hash_gives_its_hash_and_its_arguments_back`
// (rust/psibase/src/service_entry.rs).
TEST_CASE("claims: an action by hash gives its hash and its arguments back")
{
   const auto bytesOf = [](std::span<const char> bytes)
   { return std::vector<char>(bytes.begin(), bytes.end()); };
   const auto  method = MethodNumber{"verifyPop"};
   Checksum256 three;
   three.fill(3);
   for (const auto& arguments :
        {std::vector<char>{}, std::vector<char>{1}, std::vector<char>(40, '\xab')})
   {
      const Action action = actionByHash(three, method, arguments);
      CHECK(action.sender == AccountNumber{});
      CHECK(action.service == AccountNumber{});
      CHECK(action.method == method);
      CHECK(action.rawData.size() == 32 + arguments.size());
      for (const auto& named : {codeNamed(action), verifyRunNames(action)})
      {
         REQUIRE(named);
         CHECK(named.codeHash == three);
         CHECK(bytesOf(named.arguments) == arguments);
      }
   }
   const std::vector<char> abc{'a', 'b', 'c'};
   const Action            good = actionByHash(three, method, abc);
   // 31 bytes of data hold no hash; 32 hold one and no argument
   Action brief = good;
   brief.rawData.resize(31);
   CHECK(codeNamed(brief).refusal == byHashHasTheHash);
   CHECK(verifyRunNames(brief).refusal == byHashHasTheHash);
   CHECK(!codeNamed(brief));
   brief.rawData.push_back(0);
   CHECK(codeNamed(brief));
   CHECK(codeNamed(brief).arguments.empty());
   // A service that is not 0
   Action account  = good;
   account.service = AccountNumber{7};
   CHECK(codeNamed(account).refusal == byHashHasService0);
   CHECK(verifyRunNames(account).refusal == byHashHasService0);
   // A sender that is not 0: the root's rule alone asks it
   Action sent = good;
   sent.sender = AccountNumber{7};
   REQUIRE(codeNamed(sent));
   CHECK(codeNamed(sent).codeHash == three);
   CHECK(bytesOf(codeNamed(sent).arguments) == abc);
   CHECK(verifyRunNames(sent).refusal == verifyRunHasSender0);
   // Each fault is named before the next: the service's, the sender's,
   // the data's
   Action all  = sent;
   all.service = AccountNumber{7};
   all.rawData.resize(31);
   CHECK(verifyRunNames(all).refusal == byHashHasService0);
   all.service = AccountNumber{};
   CHECK(verifyRunNames(all).refusal == verifyRunHasSender0);
   // The three texts, to the byte
   CHECK(byHashHasService0 == "an action that names code by its hash has service 0");
   CHECK(verifyRunHasSender0 == "a verify run has sender 0");
   CHECK(byHashHasTheHash ==
         "an action that names code has the code's 32-byte hash before its arguments");
}
