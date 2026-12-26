// setcode's query `code(account)` (the query service `setcode+1`), as a host
// reads it to name a checker by the id of its code (doc/consensus/
// claims-build.md, 3.4, "the reading of row 3"): the members `codeHash` and
// `vmType`, with `vmVersion`, and `flags` for a reader that asks whether an
// account is one of the chain's own checkers. The id is the first 8 bytes of
// `codeHash`; the test a host makes is "the row is there, `codeHash` is not
// zero, `vmType` is 0".
//
// What is expected is the chain's own code row of the account. Each case
// names the fault it fails for.
#include <catch2/catch_all.hpp>
#include <psibase/DefaultTestChain.hpp>
#include <psibase/claims.hpp>
#include <psibase/nativeTables.hpp>
#include <psibase/verifier.hpp>
#include <services/system/RSetCode.hpp>
#include <services/system/SetCode.hpp>

#include <algorithm>
#include <format>
#include <optional>
#include <string>
#include <vector>

using namespace psibase;
using namespace SystemService;

namespace
{
   struct Code
   {
      Checksum256              codeHash;
      std::uint8_t             vmType;
      std::uint8_t             vmVersion;
      std::vector<std::string> flags;
   };
   PSIO_REFLECT(Code, codeHash, vmType, vmVersion, flags)
   struct Data
   {
      std::optional<Code> code;
   };
   PSIO_REFLECT(Data, code)
   struct Reply
   {
      Data data;
   };
   PSIO_REFLECT(Reply, data)

   // The four members a host asks, at setcode's own host.
   std::optional<Code> ask(TestChain& t, AccountNumber account)
   {
      auto query = std::format(
          R"(query {{ code(account: "{}") {{ codeHash vmType vmVersion flags }} }})", account.str());
      auto reply = t.post(SetCode::service, "/graphql", GraphQLBody{query});
      auto body  = std::string(reply.body.begin(), reply.body.end());
      INFO(query << " -> " << body);
      REQUIRE(reply.status == HttpStatus::ok);
      return psio::from_ijson<Reply>(body).data.code;
   }

   CodeRow rowOf(TestChain& t, AccountNumber account)
   {
      auto row = t.kvGet<CodeRow>(CodeRow::db, codeKey(account));
      REQUIRE(row.has_value());
      return *row;
   }

   bool has(const Code& code, std::string_view flag)
   {
      return std::ranges::find(code.flags, flag) != code.flags.end();
   }
}  // namespace

// Fails when `code` leaves out one of the four members, answers the hash,
// the kind of machine or the version of another row or in another member's
// place, or does not say `isVerify` of an account the chain made a checker
// (a host that reads a standard checker's id here asks the flag: without it
// an account anybody made under a checker's name would be read as one).
TEST_CASE("setcode answers the hash, the machine and the flags of a checker's code")
{
   DefaultTestChain t;
   for (auto account : {verifier::k1, verifier::r1})
   {
      INFO(account.str());
      auto row  = rowOf(t, account);
      auto code = ask(t, account);
      REQUIRE(code.has_value());
      REQUIRE(row.codeHash != Checksum256{});
      CHECK(code->codeHash == row.codeHash);
      CHECK(code->vmType == row.vmType);
      CHECK(code->vmVersion == row.vmVersion);
      CHECK(code->flags == std::vector<std::string>{"isVerify"});
      // What a host takes from it: the id a claim carries.
      CHECK(codeId(code->codeHash) == codeId(row.codeHash));
      CHECK(code->vmType == 0);
   }
   // Two checkers, two modules: an answer that is always the same row's
   // would pass a test of one account.
   CHECK(ask(t, verifier::k1)->codeHash != ask(t, verifier::r1)->codeHash);
}

// Fails when a flag is reported for an account that has none (an app's own
// checker is such an account: rule 3 of 3.4 asks no flag of it, and what a
// host reads is the hash and the kind of machine), when `isPrivileged` is
// reported as `isVerify` or the other way round, or when an account without
// a code row is answered as if it had one.
TEST_CASE("setcode answers no flag for plain code, each flag by its own name, and null for no row")
{
   DefaultTestChain t;

   SECTION("an account with code and no flag")
   {
      auto plain = t.addService(AccountNumber{"plain"}, "Nop.wasm");
      auto row   = rowOf(t, plain);
      REQUIRE(row.flags == 0);
      auto code = ask(t, plain);
      REQUIRE(code.has_value());
      CHECK(code->codeHash == row.codeHash);
      CHECK(code->vmType == row.vmType);
      CHECK(code->vmVersion == row.vmVersion);
      CHECK(code->flags.empty());
   }
   SECTION("an account somebody made under a checker's name")
   {
      // verify-384 is not on this chain: anybody can make it.
      REQUIRE(!t.kvGet<CodeRow>(CodeRow::db, codeKey(verifier::p384)).has_value());
      t.addService(verifier::p384, "Nop.wasm");
      auto code = ask(t, verifier::p384);
      REQUIRE(code.has_value());
      CHECK(code->codeHash != Checksum256{});
      CHECK(!has(*code, "isVerify"));
   }
   SECTION("a privileged service is not a checker")
   {
      auto row = rowOf(t, SetCode::service);
      REQUIRE((row.flags & CodeRow::isPrivileged) != 0);
      REQUIRE((row.flags & CodeRow::isVerify) == 0);
      auto code = ask(t, SetCode::service);
      REQUIRE(code.has_value());
      CHECK(has(*code, "isPrivileged"));
      CHECK(!has(*code, "isVerify"));
   }
   SECTION("an account that loses its code keeps a row, and its hash is zero")
   {
      auto plain = t.addService(AccountNumber{"plain"}, "Nop.wasm");
      REQUIRE(t.from(plain)
                  .to<SetCode>()
                  .setCode(plain, 0, 0, 0, std::vector<char>{})
                  .succeeded());
      auto row = t.kvGet<CodeRow>(CodeRow::db, codeKey(plain));
      // Whichever the chain does with the row, the query says the same: no
      // row is null, and a row without code has the hash of zero bytes that
      // a host refuses.
      auto code = ask(t, plain);
      CHECK(code.has_value() == row.has_value());
      if (code && row)
      {
         CHECK(row->codeHash == Checksum256{});
         CHECK(code->codeHash == Checksum256{});
      }
   }
   SECTION("an account with no code row")
   {
      auto nobody = AccountNumber{"nobody"};
      REQUIRE(!t.kvGet<CodeRow>(CodeRow::db, codeKey(nobody)).has_value());
      CHECK(!ask(t, nobody).has_value());
   }
}
