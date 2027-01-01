#include <catch2/catch_all.hpp>
#include <psibase/DefaultTestChain.hpp>
#include <psibase/testerApi.hpp>

#include <services/local/XRun.hpp>
#include <services/system/RTransact.hpp>
#include <services/system/Transact.hpp>
#include <services/test/Nest.hpp>
#include <services/test/NotifyService.hpp>

#include <cstdlib>
#include <cstring>
#include <set>

using namespace psibase;
using namespace SystemService;
using namespace TestService;

// ─────────────────────────────────────────────────────────────────────────
// Call depth and the trace (gofractally/psibase#2409).
//
// A transaction's trace nests one ActionTrace inside another for every
// nested service call, four levels of the encoding each, and the encoding
// has psio::kMaxValidationDepth = 64 levels: a trace holds a chain of 15
// ActionTraces and no more (libraries/psibase/common/tests/trace_depth.cpp
// has the derivation and builds it). The chain makes that a rule of its
// own instead of an accident: at most ConfigRow::maxCallDepth calls may be
// open below the action the node started (14 unless the producers set it
// lower), and the call that would be one deeper fails in its caller. So a
// service that recurses until something stops it gets a failed transaction
// with a message, and the tester, like a node, goes on.
//
// The other limit the producers set is how many distinct services one
// transaction may open (ConfigRow::maxServicesPerTransaction).
// ─────────────────────────────────────────────────────────────────────────

namespace
{
   std::uint32_t envNumber(const char* name, std::uint32_t fallback)
   {
      auto text = std::getenv(name);
      return text ? static_cast<std::uint32_t>(std::strtoul(text, nullptr, 10)) : fallback;
   }

   // How many ActionTraces are nested inside one another at the deepest point.
   std::size_t actionDepth(const ActionTrace& t)
   {
      std::size_t below = 0;
      for (const auto& inner : t.innerTraces)
         if (auto* a = std::get_if<ActionTrace>(&inner.inner))
            below = std::max(below, actionDepth(*a));
      return below + 1;
   }
   std::size_t actionDepth(const TransactionTrace& t)
   {
      std::size_t result = 0;
      for (const auto& a : t.actionTraces)
         result = std::max(result, actionDepth(a));
      return result;
   }

   void addServices(const ActionTrace& t, std::set<AccountNumber>& out)
   {
      out.insert(t.action.service);
      for (const auto& inner : t.innerTraces)
         if (auto* a = std::get_if<ActionTrace>(&inner.inner))
            addServices(*a, out);
   }
   // The distinct services a transaction ran
   std::size_t services(const TransactionTrace& t)
   {
      std::set<AccountNumber> result;
      for (const auto& a : t.actionTraces)
         addServices(a, result);
      return result.size();
   }

   // The trace has an encoding wherever a trace is packed: alone, and as a
   // member of a tuple or a row.
   bool packs(const TransactionTrace& t)
   {
      std::vector<char> out;
      return psio::encode_pssz_checked(psio::pssz{}, std::tuple(Checksum256{}, t), out).ok();
   }

   // The longest chain of ActionTraces a trace may hold
   constexpr std::size_t deepest = ConfigRow::callDepthCeiling + 1;

   struct NestChain
   {
      DefaultTestChain t;
      transactor<Nest> nest{Nest::service, Nest::service};
      explicit NestChain(std::uint32_t width = 0)
      {
         t.addService(Nest::service, "Nest.wasm");
         for (std::uint32_t i = 0; i < width; ++i)
            t.addService(Nest::peer(i), "Nest.wasm");
      }
      auto push(std::uint32_t n, std::uint32_t width = 0, bool print = false, bool abort = false)
      {
         // (a new block, so that the same action is a new transaction)
         t.startBlock();
         return t.pushTransaction(t.makeTransaction({nest.nest(n, print, abort, width)}));
      }
      std::uint32_t runs()
      {
         auto row = Nest::Tables{Nest::service}.open<NestRunsTable>().get({});
         return row ? row->count : 0;
      }
      auto asTransact() { return t.from(Transact::service).to<Transact>(); }
      // The deepest nest(n) that is applied, found by trying: how deep the
      // first action of a transaction already is depends on the chain (the
      // transaction service, and what authorizes and bills). The bottom
      // opens its table and writes, and neither is a call: the library
      // answers the open of a service's own rows from the handle the
      // service starts with (gofractally/psibase#3406). Each one applied is
      // a run.
      std::uint32_t most()
      {
         std::uint32_t n = 0;
         while (n < 20 && !push(n + 1).error)
            ++n;
         REQUIRE(n >= 5);
         REQUIRE(n < 20);
         return n;
      }
   };
}  // namespace

TEST_CASE("a service that recurses until stopped fails its transaction, not the tester")
{
   NestChain c;

   // Whatever the depth asked for, what comes back is a trace: a failed
   // transaction that says which limit it reached.
   for (std::uint32_t n : {14u, 15u, 100u, 100000u})
   {
      INFO("nest(" << n << ")");
      auto trace = c.push(n);
      REQUIRE(trace.error);
      CHECK(trace.error->find("call depth exceeded: at most 14 nested calls") !=
            std::string::npos);
      // The trace is there, as deep as a trace gets and no deeper: the
      // call that was refused has no trace of its own.
      CHECK(actionDepth(trace) == deepest);
      CHECK(packs(trace));
      CHECK(!isCutTrace(trace));
      CHECK(c.runs() == 0);
   }
   // With console output at every level and an abort on the way
   {
      auto trace = c.push(100, 0, true, true);
      REQUIRE(trace.error);
      CHECK(trace.error->find("call depth exceeded") != std::string::npos);
      CHECK(actionDepth(trace) == deepest);
      CHECK(packs(trace));
   }
   // The process is alive and the chain takes transactions as before.
   auto after = c.push(1);
   CHECK(!after.error);
   CHECK(c.runs() == 1);
}

TEST_CASE("calls nest exactly as deep as the limit says")
{
   NestChain c;

   auto most = c.most();
   INFO("nest(" << most << ") is the deepest applied");
   CHECK(c.runs() == most);

   // At the limit: applied, with its whole trace, which is as deep as a
   // trace gets
   auto atLimit = c.push(most, 0, true);
   REQUIRE(!atLimit.error);
   CHECK(actionDepth(atLimit) == deepest);
   CHECK(packs(atLimit));
   CHECK(!isCutTrace(atLimit));
   CHECK(c.runs() == most + 1);

   // One deeper: failed, nothing applied
   auto over = c.push(most + 1);
   REQUIRE(over.error);
   CHECK(over.error->find("call depth exceeded: at most 14 nested calls") != std::string::npos);
   CHECK(actionDepth(over) == deepest);
   CHECK(packs(over));
   CHECK(c.runs() == most + 1);

   // The same over several services as within one
   NestChain wide{3};
   CHECK(wide.push(1, 3).error == std::nullopt);
   CHECK(!wide.push(most, 3).error);
   auto wideOver = wide.push(most + 1, 3);
   REQUIRE(wideOver.error);
   CHECK(wideOver.error->find("call depth exceeded: at most 14 nested calls") !=
         std::string::npos);
}

TEST_CASE("the producers set the call depth")
{
   NestChain c;
   auto      most = c.most();
   REQUIRE(!c.push(most).error);

   // Only within the range: below it no transaction could raise it again,
   // above it a trace has no encoding.
   CHECK(c.asTransact().setMaxCallDepth(ConfigRow::callDepthCeiling + 1).failed(
       "maxCallDepth must be at most 14"));
   CHECK(c.asTransact().setMaxCallDepth(ConfigRow::callDepthFloor - 1).failed(
       "maxCallDepth must be at least 8"));
   CHECK(c.asTransact().setMaxCallDepth(0).failed("maxCallDepth must be at least 8"));
   // Only the chain itself
   CHECK(c.t.from(Nest::service).to<Transact>().setMaxCallDepth(9).failed("Wrong sender"));
   REQUIRE(!c.push(most).error);

   // Lowered: what nested deeper fails from the next transaction on.
   REQUIRE(c.asTransact().setMaxCallDepth(9).succeeded());
   c.t.finishBlock();
   auto lowered = c.push(most);
   REQUIRE(lowered.error);
   CHECK(lowered.error->find("call depth exceeded: at most 9 nested calls") != std::string::npos);
   CHECK(actionDepth(lowered) == 10);
   CHECK(!c.push(most - 5).error);
   auto justOver = c.push(most - 4);
   REQUIRE(justOver.error);
   CHECK(justOver.error->find("call depth exceeded: at most 9 nested calls") !=
         std::string::npos);

   // At the least it may be set to, the transaction that raises it runs.
   REQUIRE(c.asTransact().setMaxCallDepth(ConfigRow::callDepthFloor).succeeded());
   REQUIRE(c.asTransact().setMaxCallDepth(ConfigRow::callDepthCeiling).succeeded());
   CHECK(!c.push(most).error);
}

TEST_CASE("a transaction opens no more services than the producers allow")
{
   // 12 copies, one fewer than this shape can use: nest(13) is the deepest
   // the call depth allows (the case below holds that number). The first
   // refused under the least limit and the first under one more must both
   // be among them, and which they are follows from how many names the
   // chain's own services take: on the default test chain 5 with the
   // first action's own service, and 1 more after the actions
   // (doc/consensus/service-count.md, "The usable number"). So nest(11)
   // is the first refused at 16 and nest(12) the first at 17: there is
   // room for both among 12 copies and none to spare.
   constexpr std::uint32_t width = 12;
   NestChain               c{width};
   auto                    limit = ConfigRow::servicesPerTransactionFloor;

   CHECK(c.asTransact().setMaxServicesPerTransaction(limit - 1).failed(
       "maxServicesPerTransaction must be at least 16"));
   CHECK(c.asTransact()
             .setMaxServicesPerTransaction(ConfigRow::servicesPerTransactionCeiling + 1)
             .failed("maxServicesPerTransaction must be at most 64"));
   CHECK(c.t.from(Nest::service).to<Transact>().setMaxServicesPerTransaction(20).failed(
       "Wrong sender"));

   // By default all of these fit.
   auto all = c.push(width, width);
   REQUIRE(!all.error);
   INFO("a transaction over " << width << " services opens " << services(all));
   REQUIRE(services(all) > limit);

   REQUIRE(c.asTransact().setMaxServicesPerTransaction(limit).succeeded());
   c.t.finishBlock();

   // nest(n, width) opens one service more than nest(n - 1, width): the
   // first that does not fit is refused the one service more than the
   // widest that does. (A trace also shows the services that calls in
   // another run mode opened, which are counted on their own, so it may
   // show a few more than the limit.)
   auto firstRefused = [&](std::uint32_t limit)
   {
      std::optional<std::uint32_t> first;
      std::size_t                  before = 0;
      for (std::uint32_t n = 0; n <= width && !first; ++n)
      {
         auto trace = c.push(n, width);
         if (trace.error)
         {
            first = n;
            CHECK(trace.error->find("service limit exceeded: at most " + std::to_string(limit) +
                                    " services in one transaction") != std::string::npos);
            CHECK(services(trace) == before + 1);
            CHECK(packs(trace));
         }
         else
         {
            if (n > 0)
               CHECK(services(trace) == before + 1);
            before = services(trace);
         }
      }
      REQUIRE(first);
      REQUIRE(*first > 0);
      CHECK(before >= limit);
      return *first;
   };
   auto first = firstRefused(limit);
   // One more allowed is one more service opened.
   REQUIRE(c.asTransact().setMaxServicesPerTransaction(limit + 1).succeeded());
   c.t.finishBlock();
   CHECK(firstRefused(limit + 1) == first + 1);

   // Raised again, by a transaction that runs within the least
   REQUIRE(c.asTransact()
               .setMaxServicesPerTransaction(ConfigRow::defaultServicesPerTransaction)
               .succeeded());
   c.t.finishBlock();
   CHECK(!c.push(width, width).error);
}

// The numbers, held: on the tester's default chain the service's first
// action runs at call depth 1 (the transaction service calls it), so
// nest(n)'s bottom runs at depth n + 1. The bottom opens its table, which
// is no call: the library answers the open of a service's own rows from
// the handle the service starts with (gofractally/psibase#3406). So the
// bottom runs down to depth 14, the limit itself, and nest(13) is the
// deepest applied. (While the library asked the database service for that
// open, a call one level below the bottom, it ran down to depth 13 and
// nest(12) was the deepest.) A write is not a call either: the node
// counts what it stores (gofractally/psibase#2437) and calls no service
// for it, so a write that makes a row is applied wherever the bottom
// runs. (When the node billed a write by calling the transaction service,
// such a write went three levels below the service that wrote and was
// applied at depth 11 and not at 12.) If these change, a transaction that
// was applied may no longer be, which is a consensus change to announce,
// not to absorb.
TEST_CASE("how deep a service's own calls go is a number")
{
   // The service's deepest action, as a call depth: where nest(0) ran, if
   // it did
   auto bottom = [](const TransactionTrace& t)
   {
      std::size_t result = 0;
      auto        walk   = [&](this auto&& self, const ActionTrace& a, std::size_t at) -> void
      {
         if (a.action.service == Nest::service)
            result = std::max(result, at);
         for (const auto& inner : a.innerTraces)
            if (auto* child = std::get_if<ActionTrace>(&inner.inner))
               self(*child, at + 1);
      };
      for (const auto& a : t.actionTraces)
         walk(a, 0);
      return result;
   };
   {
      // A write that makes a row, at depths 12 to 14. And nest(14), whose
      // bottom would run at depth 15: the call that would enter it is
      // refused in its caller, which runs at depth 14 and is then the
      // deepest of the service in the trace.
      for (auto [n, depth, applied] :
           {std::tuple{11u, 12u, true}, std::tuple{12u, 13u, true}, std::tuple{13u, 14u, true},
            std::tuple{14u, 14u, false}})
      {
         INFO("nest(" << n << "): the service's deepest action at call depth " << depth);
         NestChain c;
         auto      trace = c.push(n);
         CHECK(bottom(trace) == depth);
         CHECK(!trace.error == applied);
         if (!applied)
            CHECK(trace.error->find("call depth exceeded: at most 14 nested calls") !=
                  std::string::npos);
         CHECK(c.runs() == (applied ? 1 : 0));
      }
   }
   NestChain c;
   CHECK(c.most() == 13);
   auto atLimit = c.push(13);
   REQUIRE(!atLimit.error);
   CHECK(bottom(atLimit) == 14);
   CHECK(actionDepth(atLimit) == deepest);
   CHECK(c.runs() == 14);

   // Calls that have returned do not count: two actions in one
   // transaction, each as deep as the limit, and the second is not
   // refused for what the first did.
   c.t.startBlock();
   auto both = c.t.pushTransaction(c.t.makeTransaction(
       {c.nest.nest(13, false, false, 0), c.nest.nest(13, true, false, 0)}));
   REQUIRE(!both.error);
   CHECK(actionDepth(both) == deepest);
   CHECK(c.runs() == 16);
   // And a transaction after one that was refused starts from nothing.
   REQUIRE(c.push(14).error);
   CHECK(!c.push(13).error);
   // (A caller cannot catch the refusal and go on: it is the node's
   // failure, like running out of stack, not a service's abort, and ends
   // the transaction whatever the callers above would do.)
}

// At the defaults a transaction may call 32 services, and that is the
// limit it reaches: the node's pool of memories is sized from the limit and
// is never what a transaction within it meets first
// (doc/consensus/service-count.md; test_service_count.cpp runs the shared
// vectors). Before, the pool, which calls in another run mode share, was
// reached at 30 or 31 with the producer's own message.
//
// THE TRANSACTION ASKS FOR 33 NAMES, ONE MORE THAN THE DEFAULT ALLOWS: the
// 28 services of the test (`nest` and its 27 copies), the 4 the default
// test chain counts before a transaction's actions (transact, db,
// accounts, auth-any) and the 1 it first calls after them (events).
// service-count.json pins those names (`chain`: its `pre` of 5 has the
// first action's own service in it). So the actions fit to the last, and
// the refusal is at the chain's own call after them. With 26 copies the
// transaction needs exactly 32 and is applied. (The default test chain
// names no billing service. A chain that names one counts that service
// too, one name more before the actions: the file's `billed`.)
TEST_CASE("which limit on services is reached")
{
   // 27 copies: nesta .. nestz (Nest::peer) and one more, nestaa. The
   // service spreads its own levels over at most 26 names; here each copy
   // is called by an action of its own, so the one more needs only a name.
   constexpr std::uint32_t width = 27;
   NestChain               c{26};
   const AccountNumber     last{"nestaa"};
   c.t.addService(last, "Nest.wasm");
   auto copy = [&](std::uint32_t i) { return i < 26 ? Nest::peer(i) : last; };
   // One action for the service and one for each copy: each calls one
   // service more.
   auto wide = [&]
   {
      std::vector<Action> actions;
      actions.push_back(c.nest.nest(0, false, false, 0));
      for (std::uint32_t i = 0; i < width; ++i)
         actions.push_back(transactor<Nest>{Nest::service, copy(i)}.nest(0, false, false, 0));
      c.t.startBlock();
      return c.t.pushTransaction(c.t.makeTransaction(std::move(actions)));
   };
   for (std::uint32_t limit : {32u, 24u})
   {
      if (limit != 32)
      {
         REQUIRE(c.asTransact().setMaxServicesPerTransaction(limit).succeeded());
         c.t.finishBlock();
      }
      auto trace = wide();
      REQUIRE(trace.error);
      INFO(*trace.error);
      CHECK(trace.error->find("service limit exceeded: at most " + std::to_string(limit) +
                              " services in one transaction") != std::string::npos);
      CHECK(trace.error->find("running services") == std::string::npos);
      CHECK(packs(trace));
   }
}

// The transaction service takes a trace apart and packs it again for the
// reply, on its own stack, and keeps it in a row for whoever waits for
// the block to be final: its block callback reads the row and packs it
// again. The deepest trace a transaction can have goes through all of it,
// as JSON and packed; one that asks for more is answered with its failure;
// and the service goes on answering afterwards.
TEST_CASE("the transaction service answers for the deepest transaction and for one too deep")
{
   NestChain c;
   auto      post = [&](std::uint32_t n, std::string_view waitFor, bool binary)
   {
      // (a new block, so that the same action is a new transaction)
      c.t.startBlock();
      HttpRequestBuilder request;
      if (binary)
         request.header(HttpHeader{"Accept", "application/octet-stream"});
      return c.t.asyncHttp(std::move(request).post(
          Transact::service, "/push_transaction?wait_for=" + std::string{waitFor},
          PsszBody{c.t.signTransaction(c.t.makeTransaction({c.nest.nest(n, true, false, 0)}))}));
   };
   auto traceOf = [](HttpReply reply, bool binary)
   {
      REQUIRE(reply.status == HttpStatus::ok);
      CHECK(reply.contentType ==
            (binary ? "application/octet-stream" : "application/json"));
      auto answer = binary ? psio::from_pssz<PushReply>(reply.body)
                           : unpackReply<PushReply>(std::move(reply));
      if (answer.trace)
         return std::move(*answer.trace);
      return TransactionTrace{.error = std::move(answer.error)};
   };
   // Answered when the block the transaction is in has ended; a failure at once
   auto applied = [&](std::uint32_t n, bool binary)
   {
      auto reply = post(n, "block", binary);
      auto got   = reply.poll();
      if (!got)
      {
         c.t.startBlock();
         got = reply.poll();
      }
      REQUIRE(!!got);
      return traceOf(std::move(*got), binary);
   };
   // Blocks until the reply comes: the transaction is final, or expired
   auto final_ = [&](std::uint32_t n, bool binary)
   {
      auto reply = post(n, "final", binary);
      for (int i = 0; i < 120; ++i)
      {
         if (auto got = reply.poll())
            return traceOf(std::move(*got), binary);
         c.t.startBlock();
         c.t.finishBlock();
      }
      FAIL("no reply for nest(" << n << ") within 120 blocks");
      return TransactionTrace{};
   };

   // The deepest that is applied when it comes this way
   std::uint32_t most = 0;
   while (most < 20 && !applied(most + 1, false).error)
      ++most;
   INFO("over HTTP nest(" << most << ") is the deepest applied");
   REQUIRE(most >= 1);
   REQUIRE(most < 20);
   std::uint32_t expectedRuns = most;
   CHECK(c.runs() == expectedRuns);

   for (bool binary : {false, true})
   {
      INFO((binary ? "packed reply" : "JSON reply"));
      auto trace = applied(most, binary);
      REQUIRE(!trace.error);
      CHECK(actionDepth(trace) == deepest);
      CHECK(trace.actionTraces.at(0).action.service != RTransact::service);
      CHECK(c.runs() == ++expectedRuns);

      auto kept = final_(most, binary);
      REQUIRE(!kept.error);
      CHECK(actionDepth(kept) == deepest);
      CHECK(c.runs() == ++expectedRuns);

      for (std::uint32_t n : {most + 1, 100u})
      {
         auto refused = applied(n, binary);
         REQUIRE(refused.error);
         CHECK(refused.error->find("call depth exceeded: at most 14 nested calls") !=
               std::string::npos);
         CHECK(actionDepth(refused) <= deepest);
         CHECK(c.runs() == expectedRuns);
      }
      auto refusedLate = final_(most + 1, binary);
      REQUIRE(refusedLate.error);
      CHECK(refusedLate.error->find("call depth exceeded") != std::string::npos);
      CHECK(c.runs() == expectedRuns);
   }

   // The block callback has not been left with anything it faults on:
   // blocks go on, and so do replies of both kinds.
   for (int i = 0; i < 5; ++i)
      c.t.startBlock();
   CHECK(!applied(1, false).error);
   CHECK(!final_(1, true).error);
   CHECK(c.runs() == expectedRuns + 2);
}

// A run whose continuation fails for good is removed by the node (its row
// is otherwise the continuation's to remove). Whoever posted it finds no
// row when it cancels: that is "cancelled", not an error, and no row is put
// back to run a continuation after all. (A transaction that expires cancels
// its trial run from the transaction service's block callback: an error
// there would be an error at every block.)
TEST_CASE("cancelling a run that the node removed is not an error")
{
   DefaultTestChain t;
   auto             cancel = [&](AccountNumber sender, std::uint64_t id)
   {
      return psibase::tester::runAction(
          t.nativeHandle(), RunMode::rpc, true,
          transactor<LocalService::XRun>{sender, LocalService::XRun::service}.cancel(
              id, MethodNumber{"onSpecTrx"}));
   };
   auto rows = [&]
   {
      return t.kvGreaterEqual<RunRow>(RunRow::db, runPrefix(), psio::key_size(runPrefix()))
          .has_value();
   };
   REQUIRE(!rows());
   auto gone = cancel(RTransact::service, 123456);
   INFO(gone.error.value_or(""));
   CHECK(!gone.error);
   CHECK(!rows());
   // Still only for those who may post
   auto other = cancel(Nest::service, 123456);
   REQUIRE(other.error);
   CHECK(other.error->find("not allowed to post async actions") != std::string::npos);
}

// Probe: one transaction, chosen by the environment. NOT run by default
// (hidden tag): it prints what one transaction did, for measuring.
//
//   NEST_N=10 psitest psibase-tests.wasm "[.nestprobe]"              (the deepest that is applied)
//   NEST_N=11 psitest psibase-tests.wasm "[.nestprobe]"              (call depth exceeded)
//   NEST_N=8 NEST_WIDTH=8 psitest psibase-tests.wasm "[.nestprobe]"  (services opened)
//
// NEST_WIDTH=w spreads the calls over w copies of the service (nesta..);
// width 0 re-enters the one service.
TEST_CASE("nest probe", "[.nestprobe]")
{
   DefaultTestChain t;
   t.addService(Nest::service, "Nest.wasm");
   if (envNumber("NEST_NOTIFY", 0))
   {
      t.addService(NotifyService::service, "NotifyService.wasm");
      t.setAutoBlockStart(false);
      t.from(Transact::service)
          .to<Transact>()
          .addCallback(CallbackType::onTransaction, false,
                       Action{.service = NotifyService::service, .method = MethodNumber{"onTrx"}});
   }
   auto width = envNumber("NEST_WIDTH", 0);
   for (std::uint32_t i = 0; i < width; ++i)
      t.addService(Nest::peer(i), "Nest.wasm");
   transactor<Nest> nest{Nest::service, Nest::service};
   auto             n     = envNumber("NEST_N", 1);
   auto             trace = t.pushTransaction(t.makeTransaction(
       {nest.nest(n, envNumber("NEST_PRINT", 0) != 0, envNumber("NEST_ABORT", 0) != 0, width)}));
   std::printf("NESTPROBE n=%u actionDepth=%zu services=%zu packed=%zu error=%s\n", n,
               actionDepth(trace), services(trace), psio::to_pssz(trace).size(),
               trace.error ? trace.error->c_str() : "(none)");
   auto runs = Nest::Tables{Nest::service}.open<NestRunsTable>().get({});
   std::printf("NESTPROBE runs=%u\n", runs ? runs->count : 0);
}
