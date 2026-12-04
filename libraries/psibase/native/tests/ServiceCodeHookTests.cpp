// A write of the code tables that falls between an open's look at the code
// epoch and its reads (gofractally/psibase#2402, ServiceCode.hpp): what the
// open then read must not be remembered under the epoch it looked at.
//
// The node's code has no place to make that happen, so this test is built
// with a copy of ServiceCode.cpp that has one (PSIBASE_SERVICE_CODE_TEST_HOOK:
// a function called between the look and the reads). Nothing else differs.
//
// The Rust node's twin is the test module of
// rust/node/psinode-native/src/execution_context.rs.

#include <catch2/catch_all.hpp>
#include <functional>
#include <psibase/ExecutionContext.hpp>
#include <psibase/ServiceCode.hpp>
#include <psibase/Socket.hpp>
#include <psibase/db.hpp>
#include <psibase/nativeTables.hpp>
#include "TempDirectory.hpp"

namespace psibase
{
   extern thread_local std::function<void(DbId)> serviceCodeTestHook;
}

namespace
{
   using namespace psibase;

   const AccountNumber account{"vm-a"};
   // Two code rows that can be told apart, and their records (the open
   // only asks whether a record exists)
   CodeRow row(unsigned char which)
   {
      CodeRow result{.codeNum = account};
      result.codeHash[0] = which;
      return result;
   }
   void put(Database& db, DbId where, unsigned char which)
   {
      auto code = row(which);
      db.kvPut(where, code.key(), code);
      CodeByHashRow record{.codeHash = code.codeHash};
      db.kvPutRaw(where, psio::encode(psio::key{}, record.key()), psio::to_pssz(record));
   }
   unsigned char opened(Database& db, bool subjective)
   {
      return openServiceCode(db, account, subjective).first.codeHash[0];
   }
   struct Hook
   {
      explicit Hook(std::function<void(DbId)> f) { serviceCodeTestHook = std::move(f); }
      ~Hook() { serviceCodeTestHook = nullptr; }
   };
}  // namespace

TEST_CASE("A publication between the look at the epoch and the reads leaves nothing remembered")
{
   TempDirectory      directory;
   SharedDatabase     shared{directory.path, {64ull << 20, 64ull << 20, 64ull << 20, 64ull << 20}};
   Sockets            sockets(shared);
   SocketAutoCloseSet closing;
   auto               writer = shared.createWriter();
   const auto         local  = DbId::nativeSubjective;
   Database           db(shared, shared.emptyRevision());
   auto               session = db.startWrite(writer);
   auto publish = [&](unsigned char which)
   {
      db.checkoutSubjective();
      put(db, local, which);
      REQUIRE(db.commitSubjective(sockets, closing));
   };
   publish(1);
   // A context that holds what is published now: a section of a database
   // that cannot publish (no write session, so no lock) is a snapshot.
   Database held(shared, shared.emptyRevision());
   auto     read = held.startRead();
   held.checkoutSubjective();
   const auto before = held.codeEpoch(local);
   REQUIRE(before != 0);
   REQUIRE(db.codeEpoch(local) == before);

   unsigned calls = 0;
   {
      Hook hook{[&](DbId which)
                {
                   if (which == local && calls++ == 0)
                      publish(2);
                }};
      // The open looked at the epoch of row 1 and read row 2
      CHECK(opened(db, true) == 2);
   }
   CHECK(calls == 1);
   CHECK(db.codeEpoch(local) != before);
   // The snapshot reads at the epoch the open looked at, and its row is 1.
   // Had the open remembered what it read under that epoch, this would be 2.
   CHECK(held.codeEpoch(local) == before);
   CHECK(opened(held, true) == 1);
   CHECK(opened(db, true) == 2);
   CHECK(opened(held, true) == 1);
   held.abortSubjective();
   CHECK(opened(held, true) == 2);
}

TEST_CASE("A write of the chain's code between the look at the epoch and the reads leaves nothing remembered")
{
   TempDirectory  directory;
   SharedDatabase shared{directory.path, {64ull << 20, 64ull << 20, 64ull << 20, 64ull << 20}};
   auto           writer = shared.createWriter();
   const auto     chain  = DbId::native;
   ConstRevisionPtr base;
   {
      Database db(shared, shared.emptyRevision());
      auto     session = db.startWrite(writer);
      put(db, chain, 1);
      base = session.writeRevision(Checksum256{});
   }
   Database db(shared, base);
   auto     session = db.startWrite(writer);
   const auto before = db.codeEpoch(chain);
   REQUIRE(before != 0);
   unsigned calls = 0;
   {
      Hook hook{[&](DbId which)
                {
                   if (which == chain && calls++ == 0)
                      put(db, chain, 2);
                }};
      CHECK(opened(db, false) == 2);
   }
   CHECK(calls == 1);
   CHECK(db.codeEpoch(chain) == 0);
   // Another context on the same state reads at the epoch the open looked
   // at, and its row is 1.
   Database other(shared, base);
   auto     read = other.startRead();
   CHECK(other.codeEpoch(chain) == before);
   CHECK(opened(other, false) == 1);
   CHECK(opened(db, false) == 2);
   CHECK(opened(other, true) == 1);
}
