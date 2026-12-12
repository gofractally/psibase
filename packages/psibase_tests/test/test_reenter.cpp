// A probe (mails 0282, 0283), not a rule: an abort given back to its caller
// through a service entered more than once. It PRINTS what the transaction's
// error was for each case; it asserts only that there was one, that nothing
// was stored, and that the chain goes on.
#include <services/test/Reenter.hpp>

#include <catch2/catch_all.hpp>
#include <psibase/DefaultTestChain.hpp>

#include <cstdio>
#include <string>

using namespace psibase;
using namespace TestService;

namespace
{
   // Every console line of a trace, in order, and the error of each action
   void lines(const ActionTrace& a, int depth, std::string& out)
   {
      for (const auto& inner : a.innerTraces)
      {
         if (auto* c = std::get_if<ConsoleTrace>(&inner.inner))
            out += "    console(" + a.action.service.str() + "): " + c->console;
         else
            lines(std::get<ActionTrace>(inner.inner), depth + 1, out);
      }
      if (a.error)
         out += "    error of " + a.action.service.str() + "::" + a.action.method.str() + " at depth " +
                std::to_string(depth) + ": " + *a.error + "\n";
   }
   std::string lines(const TransactionTrace& t)
   {
      std::string out;
      for (const auto& a : t.actionTraces)
         lines(a, 0, out);
      return out;
   }
}  // namespace

TEST_CASE("reenter: an abort returned through a service entered again", "[reenter]")
{
   DefaultTestChain t;
   t.addService(Reenter::service, "Reenter.wasm");
   t.addService(Reenter::other, "Reenter.wasm");
   transactor<Reenter> a{Reenter::service, Reenter::service};
   static const char*  afterName[] = {"aborts itself", "puts first", "returns", "calls again",
                                      "reads then aborts"};
   REQUIRE(t.pushTransaction(t.makeTransaction({a.put()})).error == std::nullopt);
   for (bool guarded : {false, true})
      for (std::uint8_t deepest : {1, 2, 3, 4, 6})
         for (std::uint8_t after : {0, 1, 2, 3, 4})
         {
            auto trace = t.pushTransaction(
                t.makeTransaction({a.run(Reenter::other, 0, deepest, after, guarded)}));
            std::printf("%s deepest %u, level 0 %s:\n    TRANSACTION: %s\n%s",
                        guarded ? "guarded" : "open", unsigned(deepest), afterName[after],
                        trace.error ? trace.error->c_str() : "(NO ERROR)", lines(trace).c_str());
            std::fflush(stdout);
            CHECK(trace.error);
         }
   // The chain goes on after them, and nothing of them was stored
   auto none = t.pushTransaction(t.makeTransaction({a.run(Reenter::other, 0, 0, 0, false)}));
   REQUIRE(none.error);
   std::printf("deepest 0:\n    TRANSACTION: %s\n%s", none.error->c_str(), lines(none).c_str());
   t.startBlock();  // (the same put in the same block would be a duplicate transaction)
   REQUIRE(t.pushTransaction(t.makeTransaction({a.put()})).error == std::nullopt);
   const auto puts = t.from(Reenter::service).to<Reenter>().puts().returnVal();
   std::printf("puts after all: %u\n", unsigned(puts));
   CHECK(puts == 2);
}
