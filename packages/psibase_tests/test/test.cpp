#include <catch2/catch_all.hpp>
#include <psibase/DefaultTestChain.hpp>
#include <services/system/Db.hpp>
#include <services/system/Transact.hpp>
#include <services/test/AskRegion.hpp>
#include <services/test/TestExport.hpp>
#include <services/test/TestImport.hpp>
#include <services/test/TestKV.hpp>
#include <services/test/TestModes.hpp>
#include <services/test/TestServiceEntry.hpp>
#include <services/test/TestTable.hpp>

#include <utility>
#include <variant>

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

namespace
{
   // The calls `sender` made to the `open` action of the db service,
   // anywhere below `trace` (as in test_modes.cpp, where the other cases
   // of the two starting handles are)
   std::size_t dbOpens(const ActionTrace& trace, AccountNumber sender)
   {
      std::size_t count = trace.action.service == Db::service && trace.action.sender == sender &&
                          trace.action.method == MethodNumber{"open"};
      for (const auto& inner : trace.innerTraces)
         if (auto* a = std::get_if<ActionTrace>(&inner.inner))
            count += dbOpens(*a, sender);
      return count;
   }
   std::size_t dbOpens(const TransactionTrace& trace, AccountNumber sender)
   {
      std::size_t count = 0;
      for (const auto& a : trace.actionTraces)
         count += dbOpens(a, sender);
      return count;
   }
}  // namespace

// The twin of `a_table_opened_outside_a_dispatch_costs_no_call`
// (rust/test_package/service/src/lib.rs; gofractally/psibase#3406). This
// service has entries of its own, `start` and `called`, and never enters
// the library's dispatch: each open of its table is an open outside a
// dispatch, one in `start` and one in each of the four calls. There the
// library keeps nothing the db service grants and asked it for every open;
// now each is answered from the handle of its own rows that the instance
// starts with.
TEST_CASE("called entry point: a table opened outside a dispatch costs no call to db")
{
   DefaultTestChain t;
   t.addService(TestServiceEntry::service, "TestServiceEntry.wasm");
   t.addService(TestModes::service, "TestModes.wasm");

   // THE COUNT COUNTS: a table in the write-only database, which neither
   // starting handle is of, is asked of the db service, once, and the call
   // is in the trace. (A tester that keeps no trace, PSITEST_TRACE=0,
   // stops here.)
   auto asked = t.from(TestModes::service).to<TestModes>().writeOther(TestModes::service, 1);
   REQUIRE(asked.succeeded());
   REQUIRE(dbOpens(asked.trace(), TestModes::service) == 1);

   auto result =
       t.from(TestServiceEntry::service).to<TestServiceEntry>().call(3, "Counting down");
   REQUIRE(result.returnVal() == 3);
   CHECK(dbOpens(result.trace(), TestServiceEntry::service) == 0);

   // The five opens were made: what was written through each
   auto counters = TestServiceEntry{}.open<CallCounterTable>();
   CHECK(counters.get(CallCounterRow::called).value_or(CallCounterRow{}).count == 4);
   CHECK(counters.get(CallCounterRow::start).value_or(CallCounterRow{}).count == 1);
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

// THE DEFAULT ALLOCATOR (libraries/psibase/service/src/simple_malloc.cpp)
// hands out the memory after the last block, and grows the memory when the
// new block ends past it. Where the block ends is counted in 64 bits: a size
// that carries the end past the last address is refused like any other that
// does not fit (gofractally/psibase#2526). In 32 bits the end wrapped to
// below the heap's top: nothing was refused, and that block and every later
// one lay over memory in use.
TEST_CASE("malloc of the default allocator refuses a size whose end is no address")
{
   DefaultTestChain t;
   t.addService(AskRegion::service, "AskRegion.wasm");
   transactor<AskRegion> heap{AskRegion::service, AskRegion::service};
   auto                  ask = [&](std::uint32_t size)
   { return t.pushTransaction(t.makeTransaction({heap.askHeap(size)})); };
   const std::string refusal = "service exceeded its memory limit";

   expect(ask(1));
   expect(ask(1024 * 1024));

   // More than a memory can be, and no wrap: refused before the count was
   // in 64 bits too.
   expect(ask(0x80000000u), refusal);

   // The end wraps.
   for (std::uint32_t size : {0xffffffffu, 0xfffffff0u, 0xfffff000u})
   {
      INFO("size: " << size);
      expect(ask(size), refusal);
   }

   // The refusals left the chain usable.
   expect(ask(2));
}

// calloc of the same allocator multiplies its two arguments. The product is
// counted in 64 bits, and one that is no size is refused with the same words
// (gofractally/psibase#2526). In 32 bits it wrapped: the caller was handed
// a block of the wrapped size as if it were count * size bytes, or a null
// pointer where the product wrapped to 0.
TEST_CASE("calloc of the default allocator refuses a product that is no size")
{
   DefaultTestChain t;
   t.addService(AskRegion::service, "AskRegion.wasm");
   transactor<AskRegion> heap{AskRegion::service, AskRegion::service};
   auto                  ask = [&](std::uint32_t count, std::uint32_t size)
   { return t.pushTransaction(t.makeTransaction({heap.askZeroed(count, size)})); };
   const std::string refusal = "service exceeded its memory limit";

   expect(ask(1, 1));
   expect(ask(1024, 1024));

   // More than a memory can be, and no wrap: refused before the product
   // was in 64 bits too.
   expect(ask(0x8000u, 0x10000u), refusal);

   // The product wraps: to 64 KiB, to 1 byte, to 0.
   const std::pair<std::uint32_t, std::uint32_t> wrapping[] = {
       {0x10000u, 0x10001u}, {0xffffffffu, 0xffffffffu}, {0x10000u, 0x10000u}};
   for (auto [count, size] : wrapping)
   {
      INFO("count: " << count << ", size: " << size);
      expect(ask(count, size), refusal);
   }

   // The refusals left the chain usable.
   expect(ask(1, 2));
}

// The same allocator knows in bytes where the memory ends. It took the
// count of pages for that address: the first block of a module then always
// grew the memory, by one page less than the pages the block ended within,
// and a module that starts with more than one page was left with pages
// beyond its heap that nothing used (gofractally/psibase#2526, the note on
// the constructor). AskRegion starts with more than one page: two of its
// pages are ballast.
TEST_CASE("the default allocator does not grow a memory that has the room")
{
   DefaultTestChain t;
   t.addService(AskRegion::service, "AskRegion.wasm");
   auto answer = t.from(AskRegion::service).to<AskRegion>().heapTop(0);
   REQUIRE(answer.succeeded());
   auto pages = static_cast<std::uint32_t>(answer.returnVal() >> 32);
   auto top   = static_cast<std::uint32_t>(answer.returnVal());
   INFO("the memory: " << pages << " pages; the heap ends at " << top);
   CHECK(pages >= 3);
   CHECK(top <= std::uint64_t{pages} * 65536);
   // No whole page lies beyond the heap's end.
   CHECK(std::uint64_t{pages} * 65536 - top < 65536);
}
