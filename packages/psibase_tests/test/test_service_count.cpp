// The service count of a transaction (doc/consensus/service-count.md), run
// from the vectors both nodes share: doc/consensus/vectors/service-count.json.
// This test is one wasm; the C++ node's tester (psitest) and the Rust node's
// (psitest-rs) each run it, so each implementation's count is held to the
// same file.
#include <catch2/catch_all.hpp>
#include <psibase/DefaultTestChain.hpp>

#include <services/system/Transact.hpp>
#include <services/test/Calls.hpp>

#include <algorithm>
#include <set>
#include <string>

using namespace psibase;
using namespace SystemService;
using namespace TestService;

namespace
{
   struct Fails
   {
      std::string call;
      std::string why;
   };
   PSIO_REFLECT(Fails, call, why)
   struct Expect
   {
      std::string          count;
      std::optional<Fails> fails;
   };
   PSIO_REFLECT(Expect, count, fails)
   struct VectorTransaction
   {
      std::vector<CallNode> actions;
      Expect                expect;
   };
   PSIO_REFLECT(VectorTransaction, actions, expect)
   struct Case
   {
      std::string                    name;
      std::string                    room;
      std::uint32_t                  limit;
      std::vector<VectorTransaction> transactions;
   };
   PSIO_REFLECT(Case, name, room, limit, transactions)
   struct Vectors
   {
      std::string       description;
      std::vector<Case> cases;
   };
   PSIO_REFLECT(Vectors, description, cases)

   // The services the vectors name: callsa .. callsz and callsnone. (The
   // account `calls` is the test's own: see `first` below.)
   bool isTestService(AccountNumber service)
   {
      return service != Calls::service && service.str().starts_with("calls");
   }

   // What a trace says of a transaction
   struct Seen
   {
      // The test's services that received a call outside RPC mode, the
      // one the limit refused excepted (its call is in the trace; it was
      // not counted)
      std::set<AccountNumber> counted;
      // Every service that received a call outside RPC mode
      std::set<AccountNumber> all;
      // The call that failed first: the deepest action with an error
      std::optional<AccountNumber> failed;
      std::string                  error;
      std::size_t                  kvNotify = 0;
      // Every service called outside RPC mode, in the order of the calls,
      // with how deep the call was
      std::vector<std::pair<AccountNumber, std::size_t>> calls;
   };

   void walk(const ActionTrace& t, bool rpc, Seen& seen, std::size_t depth = 0)
   {
      auto at = seen.calls.size();
      if (!rpc)
         seen.calls.push_back({t.action.service, depth});
      if (isTestService(t.action.service) && t.action.method == MethodNumber{"run"})
      {
         // run(node, rpc): the second argument says the call is in RPC
         // mode or inside one
         auto args = psio::from_pssz<std::tuple<CallNode, bool>>(t.action.rawData);
         rpc       = std::get<1>(args);
      }
      bool failedBelow = false;
      for (const auto& inner : t.innerTraces)
         if (auto* child = std::get_if<ActionTrace>(&inner.inner))
         {
            walk(*child, rpc, seen, depth + 1);
            failedBelow = failedBelow || child->error.has_value();
         }
      bool refused = false;
      if (t.error && !failedBelow && !seen.failed)
      {
         seen.failed = t.action.service;
         seen.error  = *t.error;
         refused     = t.error->find("service limit exceeded") != std::string::npos;
      }
      if (!rpc)
      {
         if (t.action.method == MethodNumber{"kvNotify"})
            ++seen.kvNotify;
         if (refused)
            seen.calls.erase(seen.calls.begin() + at);
         else
         {
            seen.all.insert(t.action.service);
            if (isTestService(t.action.service))
               seen.counted.insert(t.action.service);
         }
      }
   }

   Seen read(const TransactionTrace& trace)
   {
      Seen seen;
      for (const auto& t : trace.actionTraces)
         walk(t, false, seen);
      return seen;
   }

   // The test's services in the order a transaction first calls them
   // outside RPC mode
   void order(const CallNode& node, std::vector<AccountNumber>& out)
   {
      if (node.mode == "rpc")
         return;
      if (std::ranges::find(out, node.service) == out.end())
         out.push_back(node.service);
      for (const auto& child : node.calls)
         order(child, out);
   }
}  // namespace

TEST_CASE("the service count of a transaction, from the shared vectors", "[service-count]")
{
   auto vectors = psio::from_ijson<Vectors>(readWholeFile("service-count.json"));
   REQUIRE(vectors.cases.size() >= 20);

   DefaultTestChain t;
   t.addService(Calls::service, "Calls.wasm");
   for (std::uint32_t i = 0; i < 26; ++i)
      t.addService(Calls::peer(i), "Calls.wasm");
   auto alice = t.addAccount("alice"_a);

   CallNode first{.service = Calls::service, .write = true};
   auto     push = [&](const std::vector<CallNode>& actions)
   {
      // Before the vector's actions, one that writes: every service the
      // chain calls for a write is then counted whatever the vector does.
      std::vector<Action> packed{
          transactor<Calls>{alice, Calls::service}.run(first, false)};
      for (const auto& node : actions)
         packed.push_back(transactor<Calls>{alice, node.service}.run(node, false));
      return t.pushTransaction(t.makeTransaction(std::move(packed)));
   };
   auto setLimit = [&](std::uint32_t limit)
   {
      REQUIRE(t.from(Transact::service)
                  .to<Transact>()
                  .setMaxServicesPerTransaction(limit)
                  .succeeded());
      t.finishBlock();
   };

   // The services every transaction calls on this chain, whatever its
   // actions: the transaction service, and those that authorize, meter and
   // record it. A write is in the baseline so that what the node calls for
   // one is too.
   t.startBlock();
   auto baseline = push({});
   REQUIRE(!baseline.error);
   auto baseSeen = read(baseline);
   REQUIRE(baseSeen.counted.empty());
   REQUIRE(baseSeen.kvNotify >= 1);
   // before: those called up to the end of the test's own action, with it;
   // after: those first called after it.
   std::set<AccountNumber> before, after;
   {
      auto action = std::ranges::find_if(
          baseSeen.calls, [](const auto& c) { return c.first == Calls::service; });
      REQUIRE(action != baseSeen.calls.end());
      auto end = action + 1;
      while (end != baseSeen.calls.end() && end->second > action->second)
         ++end;
      for (auto i = baseSeen.calls.begin(); i != end; ++i)
         before.insert(i->first);
      for (auto i = end; i != baseSeen.calls.end(); ++i)
         if (!before.contains(i->first))
            after.insert(i->first);
   }
   // How many of those are counted cannot be read from a trace: a trace
   // does not say which calls the chain's own services make in another run
   // mode (opening a table is one), and those are not counted. So the two
   // numbers are found with the rule itself: the first of sixteen services
   // refused at a limit of 16 says how many names were counted before
   // them, and the smallest limit at which ten services are applied says
   // how many are counted after. Every expectation below then follows from
   // the file.
   std::uint32_t pre = 0, post = 0;
   {
      setLimit(16);
      std::vector<CallNode> sixteen;
      for (std::uint32_t i = 0; i < 16; ++i)
         sixteen.push_back(CallNode{.service = Calls::peer(i)});
      t.startBlock();
      auto probe = push(sixteen);
      REQUIRE(probe.error);
      auto seen = read(probe);
      REQUIRE(seen.error == "service limit exceeded: at most 16 services in one transaction");
      REQUIRE(seen.failed);
      REQUIRE(isTestService(*seen.failed));
      pre = 16 - static_cast<std::uint32_t>(seen.counted.size());
      std::vector<CallNode> ten(sixteen.begin(), sixteen.begin() + 10);
      for (;; ++post)
      {
         REQUIRE(post < 8);
         setLimit(pre + 10 + post);
         t.startBlock();
         if (!push(ten).error)
            break;
      }
   }
   // No more than the trace shows
   REQUIRE(pre <= before.size());
   REQUIRE(post <= after.size());
   INFO("every transaction counts " << pre << " services of the chain's before and during "
                                    << "its actions and " << post << " more after them");

   for (const auto& c : vectors.cases)
   {
      INFO(c.name);
      // What the chain's limit is, and how many of the test's services
      // that leaves room for
      REQUIRE((c.room == "actions" || c.room == "transaction" || c.room == "absolute"));
      auto limit = c.room == "actions"       ? pre + c.limit
                   : c.room == "transaction" ? pre + post + c.limit
                                             : c.limit;
      REQUIRE(limit > pre);
      auto k = limit - pre;
      REQUIRE(limit >= ConfigRow::servicesPerTransactionFloor);
      setLimit(limit);
      // Its transactions in one block
      t.startBlock();
      for (std::size_t i = 0; i < c.transactions.size(); ++i)
      {
         const auto& tx = c.transactions[i];
         INFO("transaction " << i);
         auto trace = push(tx.actions);
         INFO(trace.error.value_or("applied"));
         auto seen = read(trace);

         auto count = tx.expect.count == "k" ? k : std::stoul(tx.expect.count);
         CHECK(seen.counted.size() == count);
         // Nothing but the chain's own services and the test's was
         // called, and (but for those of the chain's that are only called
         // in another run mode) never more than the limit.
         CHECK(seen.all.size() <= before.size() + after.size() + count);
         CHECK(seen.all.size() + pre + post <= limit + before.size() + after.size());

         CHECK(trace.error.has_value() == tx.expect.fails.has_value());
         if (tx.expect.fails && trace.error)
         {
            std::vector<AccountNumber> firstCalled;
            for (const auto& node : tx.actions)
               order(node, firstCalled);
            REQUIRE(seen.failed);
            if (tx.expect.fails->call == "#post")
            {
               // One of the chain's own, first called after the actions
               CHECK(after.contains(*seen.failed));
            }
            else
            {
               AccountNumber expected;
               if (tx.expect.fails->call == "#k+1")
               {
                  REQUIRE(firstCalled.size() > k);
                  expected = firstCalled[k];
               }
               else
                  expected = AccountNumber{tx.expect.fails->call};
               CHECK(seen.failed->str() == expected.str());
            }
            auto limitMessage = "service limit exceeded: at most " + std::to_string(limit) +
                                " services in one transaction";
            if (tx.expect.fails->why == "limit")
            {
               CHECK(seen.error == limitMessage);
               CHECK(trace.error->find(limitMessage) != std::string::npos);
            }
            else
            {
               CHECK(seen.error.find("service limit exceeded") == std::string::npos);
               CHECK(seen.error.find("running services") == std::string::npos);
               if (tx.expect.fails->why == "abort")
                  CHECK(seen.error.find("stop") != std::string::npos);
            }
         }
      }
   }
   // The limit as it was, by a transaction that runs within the last one
   setLimit(ConfigRow::defaultServicesPerTransaction);
}
