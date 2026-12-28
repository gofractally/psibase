// GET /common/checkers (doc/consensus/claims-build.md, 3.4): the checkers
// of this chain and the hash of what each holds now, as bytes: 40 for each
// entry (the account's number, then the 32 bytes of the hash) and nothing
// else, in the order of the table of verifiers, answered to anybody and
// never out of a cache.
//
// What the SERVER must answer is held to doc/consensus/vectors/checkers.json:
// each accepted case there that a server can be in (every account of it is
// in the table of verifiers) is made the chain's state, and the answer is
// compared with the case's bytes. The refused cases of the file are for
// readers. Each case below names the fault it fails for.
#include <catch2/catch_all.hpp>
#include <psibase/DefaultTestChain.hpp>
#include <psibase/claims.hpp>
#include <psibase/fileUtil.hpp>
#include <psibase/nativeTables.hpp>
#include <psibase/testerApi.hpp>
#include <psibase/verifier.hpp>
#include <services/system/CommonApi.hpp>
#include <services/system/SetCode.hpp>
#include <services/system/Transact.hpp>

#include <algorithm>
#include <charconv>
#include <optional>
#include <span>
#include <string>
#include <string_view>
#include <vector>

using namespace psibase;
using namespace SystemService;

namespace
{
   // The table of verifiers in its order (psibase/verifier.hpp, the key
   // types in order and each type's verifiers, the default first), written
   // out: the order is part of what is tested.
   const AccountNumber table[] = {verifier::k1, verifier::r1, verifier::br1, verifier::p384};

   std::string hex(std::span<const char> bytes)
   {
      static constexpr char digits[] = "0123456789abcdef";
      std::string           out;
      for (auto c : bytes)
      {
         auto byte = static_cast<unsigned char>(c);
         out.push_back(digits[byte >> 4]);
         out.push_back(digits[byte & 0xf]);
      }
      return out;
   }

   std::vector<char> unhex(std::string_view text)
   {
      auto digit = [](char c) -> int
      {
         if (c >= '0' && c <= '9')
            return c - '0';
         if (c >= 'a' && c <= 'f')
            return c - 'a' + 10;
         return -1;
      };
      REQUIRE(text.size() % 2 == 0);
      std::vector<char> out;
      for (std::size_t i = 0; i < text.size(); i += 2)
      {
         REQUIRE(digit(text[i]) >= 0);
         REQUIRE(digit(text[i + 1]) >= 0);
         out.push_back(static_cast<char>(digit(text[i]) << 4 | digit(text[i + 1])));
      }
      return out;
   }

   struct Entry
   {
      std::string account;   // the account's number, decimal
      std::string codeHash;  // 64 hex digits
   };
   PSIO_REFLECT(Entry, account, codeHash)
   struct Case
   {
      std::string                       name;
      std::string                       packed;
      std::string                       outcome;
      std::optional<std::vector<Entry>> entries;
   };
   PSIO_REFLECT(Case, name, packed, outcome, entries)
   struct Vectors
   {
      std::vector<Case> cases;
   };
   PSIO_REFLECT(Vectors, cases)

   AccountNumber accountOf(const Entry& entry)
   {
      std::uint64_t number = 0;
      auto [end, ec] =
          std::from_chars(entry.account.data(), entry.account.data() + entry.account.size(), number);
      REQUIRE(ec == std::errc{});
      REQUIRE(end == entry.account.data() + entry.account.size());
      return AccountNumber{number};
   }

   // The hash an entry of the file gives, all 32 bytes of it.
   Checksum256 hashOf(std::string_view text)
   {
      auto        bytes = unhex(text);
      Checksum256 hash;
      REQUIRE(bytes.size() == hash.size());
      for (std::size_t i = 0; i < hash.size(); ++i)
         hash[i] = static_cast<std::uint8_t>(bytes[i]);
      return hash;
   }

   // A hash for a row that must not be listed: no byte of it is zero, so
   // that nothing of it can be read as "nothing stored".
   Checksum256 anotherHash()
   {
      Checksum256 hash;
      for (std::size_t i = 0; i < hash.size(); ++i)
         hash[i] = static_cast<std::uint8_t>(0xc0 + i);
      return hash;
   }

   // The bytes of one entry
   constexpr std::size_t entryBytes = 40;

   // 40 bytes: the account's number, little-endian, and the 32 bytes of
   // the hash, in order.
   void append(std::vector<char>& out, AccountNumber account, const Checksum256& hash)
   {
      for (int i = 0; i < 8; ++i)
         out.push_back(static_cast<char>(account.value >> (8 * i)));
      for (const auto byte : hash)
         out.push_back(static_cast<char>(byte));
   }

   // What the rule says of the chain's own rows: an entry for each account
   // of the table whose code row is there, carries `isVerify`, names code
   // and has `vmType` 0.
   std::vector<char> fromRows(TestChain& t)
   {
      std::vector<char> out;
      for (auto account : table)
      {
         auto row = t.kvGet<CodeRow>(CodeRow::db, codeKey(account));
         if (row && (row->flags & CodeRow::isVerify) != 0 && row->codeHash != Checksum256{} &&
             row->vmType == 0)
            append(out, account, row->codeHash);
      }
      return out;
   }

   HttpReply ask(TestChain& t, AccountNumber host = CommonApi::service)
   {
      // No token: nobody is signed in.
      return t.get(host, "/common/checkers");
   }

   std::string header(const HttpReply& reply, std::string_view name)
   {
      auto value = reply.getHeader(name);
      return value ? std::string{*value} : std::string{"<no header>"};
   }

   void requireAnswer(const HttpReply& reply)
   {
      REQUIRE(reply.status == HttpStatus::ok);
      CHECK(reply.contentType == "application/octet-stream");
      CHECK(header(reply, "Cache-Control") == "no-store");
      CHECK(header(reply, "Access-Control-Allow-Origin") == "*");
   }

   // Starts blocks until no change of consensus is pending. A change of
   // the verify services (the flag `isVerify` given or taken, code of an
   // account that carries it replaced) is a change of the chain's
   // consensus, and `setcode` takes no further one in a LATER block until
   // the first has become the chain's own: "Cannot update verify services
   // while a consensus update is pending". A request to a server ends the
   // block a test is in (`ask` below), so a case that changes the verify
   // services, asks, and changes them again waits here in between.
   void settle(TestChain& t)
   {
      for (int i = 0; i < 20; ++i)
      {
         t.startBlock();
         auto status = t.kvGet<StatusRow>(StatusRow::db, statusKey());
         REQUIRE(status.has_value());
         if (!status->consensus.next)
            return;
      }
      FAIL("a change of consensus did not end in 20 blocks");
   }
}  // namespace

// Fails when the path is not answered, is answered to a signed-in reader
// only, may be kept by a cache, cannot be read by a page of another origin,
// lists an account in another place than the table's, lists an account of the
// table this chain does not have (verify-384 here), or writes an entry in
// another form than 40 bytes (a count in front, a hash cut short).
TEST_CASE("common-api answers the chain's checkers to anybody, in the table's order")
{
   DefaultTestChain t;

   // The default chain: the three checkers the auth-sig package depends on,
   // and no verify-384.
   auto expected = fromRows(t);
   REQUIRE(expected.size() == 3 * entryBytes);
   REQUIRE(!t.kvGet<CodeRow>(CodeRow::db, codeKey(verifier::p384)).has_value());

   auto reply = ask(t);
   requireAnswer(reply);
   CHECK(hex(reply.body) == hex(expected));
   // The accounts, in the table's order (the hashes are whatever was
   // built).
   REQUIRE(reply.body.size() == 3 * entryBytes);
   for (std::size_t i = 0; i < 3; ++i)
   {
      std::uint64_t account = 0;
      for (int b = 7; b >= 0; --b)
         account = account << 8 | static_cast<unsigned char>(reply.body[entryBytes * i + b]);
      CHECK(AccountNumber{account} == table[i]);
   }

   SECTION("every host answers it, as it answers the head")
   {
      auto elsewhere = ask(t, Transact::service);
      requireAnswer(elsewhere);
      CHECK(hex(elsewhere.body) == hex(expected));
   }

   // Fails when the flag is not asked: the account keeps its code.
   SECTION("an account that loses the flag isVerify has no entry")
   {
      REQUIRE(t.from(SetCode::service).to<SetCode>().setFlags(verifier::br1, 0).succeeded());
      auto row = t.kvGet<CodeRow>(CodeRow::db, codeKey(verifier::br1));
      REQUIRE(row.has_value());
      REQUIRE(row->codeHash != Checksum256{});
      auto after = ask(t);
      requireAnswer(after);
      CHECK(after.body.size() == 2 * entryBytes);
      CHECK(hex(after.body) == hex(fromRows(t)));
      CHECK(hex(after.body) == hex(std::span<const char>{expected}.first(2 * entryBytes)));
   }

   // Fails when a name of the table is taken for a checker: anybody can
   // make an account this chain does not have and give it code.
   SECTION("an account somebody made under a checker's name has no entry")
   {
      t.addService(verifier::p384, "Nop.wasm");
      auto row = t.kvGet<CodeRow>(CodeRow::db, codeKey(verifier::p384));
      REQUIRE(row.has_value());
      REQUIRE(row->codeHash != Checksum256{});
      REQUIRE((row->flags & CodeRow::isVerify) == 0);
      auto after = ask(t);
      requireAnswer(after);
      CHECK(hex(after.body) == hex(expected));
   }

   // Fails when a new entry is put at the end instead of in the table's
   // order, or when the chain's own authority giving the flag does not
   // make the account a checker.
   SECTION("an account of the table given verify code by the chain gains its entry, in its place")
   {
      REQUIRE(t.from(SetCode::service).to<SetCode>().setFlags(verifier::br1, 0).succeeded());
      t.addService(verifier::p384, "Nop.wasm", CodeRow::isVerify);
      auto after = ask(t);
      requireAnswer(after);
      // k1, r1, 384: br1 lost its flag above
      REQUIRE(after.body.size() == 3 * entryBytes);
      CHECK(hex(after.body) == hex(fromRows(t)));
      // (the two changes above were of one block, which asking ended)
      settle(t);
      REQUIRE(t.from(SetCode::service)
                  .to<SetCode>()
                  .setFlags(verifier::br1, CodeRow::isVerify)
                  .succeeded());
      auto all = ask(t);
      requireAnswer(all);
      REQUIRE(all.body.size() == 4 * entryBytes);
      CHECK(hex(all.body) == hex(fromRows(t)));
      // br1 is third, before 384, though it became a checker after it
      CHECK(hex(std::span<const char>{all.body}.subspan(2 * entryBytes, 8)) ==
            hex(std::span<const char>{expected}.subspan(2 * entryBytes, 8)));
   }
}

// Held to the vector file. Each accepted case a server can be in is made the
// chain's state by writing the code rows of the table's accounts as they
// are (a test's own write between blocks: the hashes of the file are of
// bytes this build does not have), and the answer is the case's bytes.
//
// An account of the table that the case does not list is given a row that
// fails the test in ONE way, a different one from case to case and account
// to account: no flag isVerify, a hash of zero bytes, or a vmType that is
// not 0. Fails when the server takes any of the three for a checker, writes
// an entry in another form than the file's, or orders the entries otherwise.
TEST_CASE("common-api answers the bytes of doc/consensus/vectors/checkers.json")
{
   auto vectors = psio::from_ijson<Vectors>(readWholeFile("checkers.json"));

   DefaultTestChain t;
   // The tester refuses a write to the chain's state while a block is
   // being built.
   t.finishBlock();

   std::size_t served = 0;
   std::size_t which  = 0;
   for (const auto& c : vectors.cases)
   {
      ++which;
      if (c.outcome != "accepted")
         continue;
      REQUIRE(c.entries.has_value());
      // A server lists accounts of the table only: a case with another
      // account is one a reader is given, never one a server is in.
      bool ofTable = std::ranges::all_of(
          *c.entries, [](const Entry& e)
          { return std::ranges::find(table, accountOf(e)) != std::end(table); });
      if (!ofTable)
         continue;
      INFO(c.name);

      std::size_t place = 0;
      for (auto account : table)
      {
         ++place;
         auto listed = std::ranges::find_if(
             *c.entries, [&](const Entry& e) { return accountOf(e) == account; });
         CodeRow row{.codeNum = account};
         if (listed != c.entries->end())
         {
            row.flags    = CodeRow::isVerify;
            row.codeHash = hashOf(listed->codeHash);
         }
         else
         {
            switch ((which + place) % 3)
            {
               case 0:  // code, and no flag
                  row.codeHash = anotherHash();
                  break;
               case 1:  // the flag, and no code
                  row.flags = CodeRow::isVerify;
                  break;
               default:  // the flag and code, of another kind of machine
                  row.flags    = CodeRow::isVerify;
                  row.codeHash = anotherHash();
                  row.vmType   = 1;
                  break;
            }
         }
         t.kvPut(CodeRow::db, codeKey(account), row);
      }
      tester::raw::commitState(t.nativeHandle());
      // The rows are the chain's now
      for (auto account : table)
         REQUIRE(t.kvGet<CodeRow>(CodeRow::db, codeKey(account)).has_value());

      auto reply = ask(t);
      requireAnswer(reply);
      CHECK(hex(reply.body) == c.packed);
      ++served;
   }
   // The empty list, one entry, the three defaults, all four with two
   // accounts holding one hash, and the three with a hash whose first
   // eight bytes are zero (a row a server lists as any other: no part of a
   // hash is read by itself). A file that lost them tests nothing.
   CHECK(served == 5);
}
