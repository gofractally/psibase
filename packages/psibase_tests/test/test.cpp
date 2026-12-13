#include <catch2/catch_all.hpp>
#include <psibase/DefaultTestChain.hpp>
#include <services/system/Transact.hpp>
#include <services/test/AskRegion.hpp>
#include <services/test/TestExport.hpp>
#include <services/test/TestImport.hpp>
#include <services/test/TestKV.hpp>
#include <services/test/TestServiceEntry.hpp>
#include <services/test/TestTable.hpp>

using namespace psibase;
using namespace SystemService;
using namespace TestService;

TEST_CASE("called entry point")
{
   DefaultTestChain t;
   t.addService(TestServiceEntry::service, "TestServiceEntry.wasm");
   CHECK(t.from(TestServiceEntry::service)
             .to<TestServiceEntry>()
             .call(3, "Counting down")
             .returnVal() == 3);

   auto counters = TestServiceEntry{}.open<CallCounterTable>();
   auto called   = counters.get(CallCounterRow::called).value_or(CallCounterRow{});
   CHECK(called.count == 4);
   auto start = counters.get(CallCounterRow::start).value_or(CallCounterRow{});
   CHECK(start.count == 1);
}

TEST_CASE("kv")
{
   DefaultTestChain t;

   t.addService(TestKV::service, "TestKV.wasm", TestKV::flags);
   CHECK(t.from(TestKV::service).to<TestKV>().test().succeeded());
}  // kv

TEST_CASE("table")
{
   DefaultTestChain t;

   t.addService(TestTable::service, "TestTable.wasm");
   auto testTable = t.from(TestTable::service).to<TestTable>();
   CHECK(testTable.getSingle().succeeded());
   CHECK(testTable.getMulti().succeeded());
   CHECK(testTable.getCompound().succeeded());
   CHECK(testTable.removeSingle().succeeded());
   CHECK(testTable.removeMulti().succeeded());
   CHECK(testTable.subindex().succeeded());
   CHECK(testTable.iterMulti().succeeded());
}  // table

TEST_CASE("import/export handles")
{
   DefaultTestChain t;

   t.addService(TestExport::service, "TestExport.wasm", TestExport::flags);
   t.addService(TestImport::service, "TestImport.wasm", TestImport::flags);
   t.http(HttpRequest{
       .host        = "x-admin.psibase.io",
       .method      = "PUT",
       .target      = "/services/" + TestExport::service.str() + "?isPrivileged=1",
       .contentType = "application/wasm",
       .body        = readWholeFile("TestExport.wasm"),
   });
   PSIBASE_SUBJECTIVE_TX
   {
      auto table = Native::subjective().open<CodeTable>();
      auto row   = table.get(TestExport::service).value();
      row.flags |= CodeRow::isReplacement;
      table.put(row);
   }

   auto exp = t.to<TestExport>();
   auto imp = t.to<TestImport>();

   CHECK(exp.testPlain().succeeded());
   CHECK(exp.testRpc().succeeded());
   CHECK(exp.testCallback().succeeded());
   CHECK(imp.testPlain().succeeded());
   CHECK(imp.testRpc().succeeded());
   CHECK(imp.testCallback().succeeded());
}

TEST_CASE("Tester socket cleanup")
{
   DefaultTestChain t;
   auto             reply  = t.asyncGet(Transact::service, "/stats");
   auto             len    = psio::key_size(socketPrefix());
   auto             minKey = socketKey(SocketRow::unreservedStart);
   auto             row1   = t.kvGreaterEqual<SocketRow>(DbId::nativeSession, minKey, len);
   REQUIRE(row1.has_value());
   reply.get();
   CHECK(!t.kvGreaterEqual<SocketRow>(DbId::nativeSession, minKey, len).has_value());

   auto reply2 = t.asyncGet(Transact::service, "/stats");
   auto row2   = t.kvGreaterEqual<SocketRow>(DbId::nativeSession, minKey, len);
   REQUIRE(row2.has_value());
   CHECK(row2->fd == row1->fd);
}

// THE ARGUMENTS REGION (libraries/psibase/service/src/arguments.cpp) keeps
// sizes in 32 bits, and what it needs for a piece is more than the size the
// node asks for: rounded up, the mark before it, what a chunk made for it
// adds. So a size within a few kilobytes of 4 GiB is refused, and does not
// come out as a small piece. No node asks for one, since no memory holds it;
// a service that asks its own export does.
TEST_CASE("psibase_alloc refuses a size that 32 bits cannot count")
{
   DefaultTestChain t;
   t.addService(AskRegion::service, "AskRegion.wasm");
   transactor<AskRegion> region{AskRegion::service, AskRegion::service};
   auto                  ask = [&](std::uint32_t size)
   { return t.pushTransaction(t.makeTransaction({region.ask(size)})); };

   // What a node asks for: a few bytes, and a piece that needs a chunk of
   // its own.
   expect(ask(1));
   expect(ask(1024 * 1024));

   for (std::uint32_t size : {0xffffffffu, 0xfffffff9u, 0xfffffff8u, 0xfffff000u})
   {
      INFO("size: " << size);
      expect(ask(size), "service exceeded its memory limit");
   }

   // The refusals left the chain usable.
   expect(ask(2));
}
