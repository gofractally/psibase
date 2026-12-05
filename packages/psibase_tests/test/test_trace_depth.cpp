#include <catch2/catch_all.hpp>
#include <psibase/DefaultTestChain.hpp>

#include <services/system/Transact.hpp>
#include <services/test/Nest.hpp>
#include <services/test/NotifyService.hpp>

#include <cstdlib>
#include <cstring>

using namespace psibase;
using namespace SystemService;
using namespace TestService;

// ─────────────────────────────────────────────────────────────────────────
// What this documents (gofractally/psibase trace-depth investigation).
//
// A transaction's trace nests one ActionTrace inside another for every
// nested service call: TransactionTrace → actionTraces (vector) → ActionTrace
// → innerTraces (vector) → InnerTrace (record) → variant → ActionTrace → …
// That is FOUR PSSZ node levels per nested call. The PSSZ serializer caps
// nesting at psio::kMaxValidationDepth = 64, so a trace holds at most
// 64 / 4 = 16 levels of ActionTrace. A transaction wrapper already spends
// several of those (transact's execTrx and the resource/auth services it
// calls), so a service that calls itself more than ~10 deep produces a
// trace that CANNOT be packed:
//
//   psio::to_pssz(trace)  throws  codec_exception "pssz: max depth exceeded"
//                                 in C++ (this tester), and PANICS in the
//                                 Rust tester (psio::to_pssz unwrap).
//
// Every node packs the trace on its own path (BlockContext::callOnTransaction
// packs (id, trace); BlockContext::callRun's continuation packs (id, trace,
// token); RTransact serves the packed/JSON trace). The throw there is NOT a
// clean transaction failure — see the investigation notes. These tests pin
// today's numbers so a fix (an objective call-depth limit, or a trace that
// degrades past a depth) can be checked against them. They do not assert the
// *behaviour is correct*; they assert what it is today.
//
// The call-depth backstops that SHOULD be what ends a run — the per-
// transaction stack budget (max_stack_bytes / 16, ~230 levels here) and the
// running-services cap (numExecutionMemories) — are exercised by
// test_stack.cpp and by [.nestprobe] below; they sit far above the trace
// limit, so the trace limit is reached first by a wide margin.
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

   bool packThrew(const TransactionTrace& t)
   {
      try
      {
         (void)psio::to_pssz(t);
         return false;
      }
      catch (const std::exception&)
      {
         return true;
      }
   }
}  // namespace

// Four PSSZ levels per nested call, so the deepest ActionTrace nesting that
// still packs is 16, and the first depth that fails to pack is 16 + 1. The
// transaction wrapper (execTrx → resource/auth services → the service) is
// five ActionTrace levels for a call that runs to a normal end, two for one
// that aborts at the bottom; the user's own nesting is what is left.
//
// Pushing a trace that is one level too deep makes the tester pack it and
// THROW, so these cases are the boundary read from the trace the tester
// returns for the deepest value that still packs. (A value one deeper is in
// the throwing test below.)
// A trace that stays under the limit packs and is well-formed; the depth
// grows with the nesting. The exact numbers (five wrapper levels for a run
// that reaches a normal bottom, two for an abort; a limit of
// kMaxValidationDepth / 4 = 16) are documented at the top of this file and
// read out by the hidden [.nestprobe] case, because measuring them by
// comparing separate pushes is unreliable: the wrapper the transaction
// service adds (billing, auth, resource services) varies in depth with block
// state, and a value one level over the limit cannot be asserted at all — it
// makes native to_pssz throw, which unwinds through psitest and kills the
// process (see [.toodeep]).
TEST_CASE("an under-limit nested trace packs and nests")
{
   DefaultTestChain t;
   t.addService(Nest::service, "Nest.wasm");
   transactor<Nest> nest{Nest::service, Nest::service};

   auto push = [&](std::uint32_t n)
   { return t.pushTransaction(t.makeTransaction({nest.nest(n, false, false, 0)})); };

   auto shallow = push(1);
   CHECK(!shallow.error);
   CHECK_FALSE(packThrew(shallow));

   auto deeper = push(8);
   CHECK(!deeper.error);
   CHECK_FALSE(packThrew(deeper));

   // More nested calls, more ActionTrace levels; and still within the cap.
   CHECK(actionDepth(deeper) > actionDepth(shallow));
   CHECK(actionDepth(deeper) <= psio::kMaxValidationDepth / 4);  // 16
}

// DOCUMENTS TODAY'S BUG. A transaction whose trace is one level past the
// serializer's limit cannot be packed; psibase::TestChain::pushTransaction
// packs the trace in native (tester.cpp: psio::to_pssz(trace)) and the
// codec_exception escapes. In the C++ tester it is an exception; in the Rust
// tester the twin call panics and the test PROCESS exits. The whole point is
// that this is a value a service produced by ordinary nested calls — not
// attacker-crafted bytes.
//
// The throw comes from native (to_pssz inside TestChain::pushTransaction),
// so Catch2 cannot catch it: it unwinds through psitest and KILLS THE
// PROCESS ("std::exception: pssz: max depth exceeded"). The Rust tester
// panics the same way. So this case is HIDDEN ([.]) and must be run on its
// own; it documents, by crashing, that a trace one level too deep has no
// clean handling today:
//   psitest psibase-tests.wasm "[.toodeep]"      (exits non-zero, crashes)
TEST_CASE("a too-deep trace crashes the tester when packed", "[.toodeep]")
{
   DefaultTestChain t;
   t.addService(Nest::service, "Nest.wasm");
   transactor<Nest> nest{Nest::service, Nest::service};
   // nest(11) run to the bottom is actionDepth 16 → to_pssz throws
   // "pssz: max depth exceeded" inside pushTransaction.
   auto trace = t.pushTransaction(t.makeTransaction({nest.nest(11, false, false, 0)}));
   (void)trace;
}

// Probe: one transaction, chosen by the environment. NOT run by default
// (hidden tag). Some values abort the Rust tester process and can wedge a
// node's reply path; see the investigation notes. Run one at a time, e.g.:
//
//   NEST_N=11 psitest psibase-tests.wasm "[.nestprobe]"              (success, over limit)
//   NEST_N=13 NEST_ABORT=1 psitest psibase-tests.wasm "[.nestprobe]" (abort, under limit)
//   NEST_N=231 NEST_WIDTH=20 psitest psibase-tests.wasm "[.nestprobe]" (stack budget)
//   NEST_N=30 NEST_WIDTH=24 psitest psibase-tests.wasm "[.nestprobe]"  (running-services cap)
//
// NEST_WIDTH=w spreads the calls over w copies of the service (nesta..),
// so the per-instance 8 KiB linear-memory stack is not what ends it; width 0
// re-enters the one service and its own stack ends it near n=18.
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
   std::printf("NESTPROBE n=%u actionDepth=%zu packed=%zu error=%s\n", n, actionDepth(trace),
               psio::to_pssz(trace).size(), trace.error ? trace.error->c_str() : "(none)");
   auto runs = Nest::Tables{Nest::service}.open<NestRunsTable>().get({});
   std::printf("NESTPROBE runs=%u\n", runs ? runs->count : 0);
}
