// The service count of a transaction (doc/consensus/service-count.md), run
// from the vectors both nodes share: doc/consensus/vectors/service-count.json.
// This test is one wasm; the C++ node's tester (psitest) and the Rust node's
// (psitestr) each run it, so each implementation's count is held to the
// same file.
#include <catch2/catch_all.hpp>
#include <psibase/DefaultTestChain.hpp>

#include <psibase/serviceEntry.hpp>
#include <psibase/storedCode.hpp>
#include <psibase/testerApi.hpp>

#include <services/system/Accounts.hpp>
#include <services/system/AuthAny.hpp>
#include <services/system/RTransact.hpp>
#include <services/system/SetCode.hpp>
#include <services/system/Transact.hpp>
#include <services/test/Calls.hpp>
#include <services/test/SetWasmConfig.hpp>
#include <services/test/VerifyWithCall.hpp>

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
   // What a chain itself calls in every transaction, pinned: both testers
   // must find these names and these numbers.
   struct Pinned
   {
      // The chain's services the trace of a transaction shows up to the
      // end of its first action, in the order of their first call, and
      // those first called after its actions
      std::vector<std::string> before;
      std::vector<std::string> after;
      // Of `before` and of `after`, those the trace shows only because a
      // chain service calls them in another run mode: not counted
      std::vector<std::string> otherModeOnly;
      // How many names are counted before and during the actions, and
      // how many more after them
      std::uint32_t pre;
      std::uint32_t post;
      // How many names the chain's own services call in another run mode
      // in every transaction: they share the other modes' bound
      std::uint32_t otherModes;
   };
   PSIO_REFLECT(Pinned, before, after, otherModeOnly, pre, post, otherModes)
   // The messages, pinned
   struct Texts
   {
      std::string limit;         // %N is the limit
      std::string otherModes;
      std::string noCode;
      std::string runMode;
      std::string memoriesTooSmall;
      std::string memoriesTooBig;
      std::string setterNeeds;   // %N the least value, %C the callbacks' services
      std::string callbackNeeds; // %C, %N
   };
   PSIO_REFLECT(Texts,
                limit,
                otherModes,
                noCode,
                runMode,
                memoriesTooSmall,
                memoriesTooBig,
                setterNeeds,
                callbackNeeds)
   struct Vectors
   {
      std::string description;
      // The default test chain, which names no billing service: the cases
      // are run on it
      Pinned chain;
      // The same chain once its transaction service names a billing
      // service
      Pinned            billed;
      Texts             texts;
      std::vector<Case> cases;
   };
   PSIO_REFLECT(Vectors, description, chain, billed, texts, cases)

   std::string fill(std::string text, std::string_view mark, std::uint64_t value)
   {
      auto at = text.find(mark);
      REQUIRE(at != std::string::npos);
      return text.replace(at, mark.size(), std::to_string(value));
   }

   Vectors readVectors()
   {
      return psio::from_ijson<Vectors>(readWholeFile("service-count.json"));
   }

   // The services the vectors name: callsa .. callsz, callsaa, callsab and
   // callsnone. (The account `calls` is the test's own: see `first` below.)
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
   // outside another run mode
   void order(const CallNode& node, std::vector<AccountNumber>& out)
   {
      if (!node.mode.empty())
         return;
      if (std::ranges::find(out, node.service) == out.end())
         out.push_back(node.service);
      for (const auto& child : node.calls)
         order(child, out);
   }
   // The default test chain with the test's services: calls, callsa ..
   // callsz, callsaa and callsab (one program) and alice, who sends.
   struct CountChain
   {
      // How many names the program has beside `calls`. 28: at the default
      // limit of 32 the chain leaves a transaction's actions 27 names
      // before those it calls after them (the vectors' `pre` is 5), and the
      // case of the vectors at that limit needs one name more than fit.
      // The cases below that say 26 name the first 26 of them.
      static constexpr std::uint32_t peerCount = 28;

      DefaultTestChain t;
      AccountNumber    alice;
      CallNode         first{.service = Calls::service, .write = true};
      CountChain()
      {
         t.addService(Calls::service, "Calls.wasm", Calls::flags);
         for (std::uint32_t i = 0; i < peerCount; ++i)
            t.addService(Calls::peer(i), "Calls.wasm", Calls::flags);
         alice = t.addAccount("alice"_a);
      }
      // The actions of a transaction: before the vector's, one that
      // writes, so that every service the chain calls for a write is
      // counted whatever the vector does.
      std::vector<Action> actions(const std::vector<CallNode>& nodes)
      {
         std::vector<Action> packed{transactor<Calls>{alice, Calls::service}.run(first, false)};
         for (const auto& node : nodes)
            packed.push_back(transactor<Calls>{alice, node.service}.run(node, false));
         return packed;
      }
      auto push(const std::vector<CallNode>& nodes)
      {
         return t.pushTransaction(t.makeTransaction(actions(nodes)));
      }
      auto asTransact() { return t.from(Transact::service).to<Transact>(); }
      void setLimit(std::uint32_t limit)
      {
         REQUIRE(asTransact().setMaxServicesPerTransaction(limit).succeeded());
         t.finishBlock();
      }
      // n of the test's services, each called by an action of its own
      static std::vector<CallNode> peers(std::uint32_t n, std::uint32_t from = 0)
      {
         std::vector<CallNode> result;
         for (std::uint32_t i = 0; i < n; ++i)
            result.push_back(CallNode{.service = Calls::peer(from + i)});
         return result;
      }
   };

   std::vector<std::string> names(const auto& services)
   {
      std::vector<std::string> result;
      for (auto s : services)
         result.push_back(s.str());
      return result;
   }

   // What a chain's own services do in every transaction, as the node
   // under test has it
   struct Measured
   {
      // before: the services called up to the end of the test's own
      // action, with it; after: those first called after it. Each as a
      // set, and in the order of their first call.
      std::set<AccountNumber>    before, after;
      std::vector<AccountNumber> beforeInOrder, afterInOrder;
      // How many names are counted before and during the actions, and how
      // many more after them
      std::uint32_t pre = 0, post = 0;
   };

   Measured measure(CountChain& c)
   {
      auto&    t = c.t;
      Measured m;
      // The services every transaction calls on this chain, whatever its
      // actions: the transaction service, and those that authorize, meter
      // and record it.
      t.startBlock();
      auto baseline = c.push({});
      REQUIRE(!baseline.error);
      auto baseSeen = read(baseline);
      REQUIRE(baseSeen.counted.empty());
      {
         auto action = std::ranges::find_if(
             baseSeen.calls, [](const auto& call) { return call.first == Calls::service; });
         REQUIRE(action != baseSeen.calls.end());
         auto end = action + 1;
         while (end != baseSeen.calls.end() && end->second > action->second)
            ++end;
         for (auto i = baseSeen.calls.begin(); i != end; ++i)
            if (m.before.insert(i->first).second)
               m.beforeInOrder.push_back(i->first);
         for (auto i = end; i != baseSeen.calls.end(); ++i)
            if (!m.before.contains(i->first) && m.after.insert(i->first).second)
               m.afterInOrder.push_back(i->first);
      }
      // How many of those are counted cannot be read from a trace: a trace
      // does not say which calls the chain's own services make in another
      // run mode (where a billing service is named `cpu-limit` is asked
      // so), and those are not counted. So the two numbers are found with
      // the rule itself: the first of sixteen services refused at a limit
      // of 16 says how many names were counted before them, and the
      // smallest limit at which eleven services are applied says how many
      // are counted after. (Eleven: a chain that counts 5 names before
      // them would with ten be asked for a limit of 15, which is under the
      // least the setter takes.)
      {
         c.setLimit(16);
         std::vector<CallNode> sixteen;
         for (std::uint32_t i = 0; i < 16; ++i)
            sixteen.push_back(CallNode{.service = Calls::peer(i)});
         t.startBlock();
         auto probe = c.push(sixteen);
         REQUIRE(probe.error);
         auto seen = read(probe);
         REQUIRE(seen.error == "service limit exceeded: at most 16 services in one transaction");
         REQUIRE(seen.failed);
         REQUIRE(isTestService(*seen.failed));
         m.pre = 16 - static_cast<std::uint32_t>(seen.counted.size());
         std::vector<CallNode> eleven(sixteen.begin(), sixteen.begin() + 11);
         for (;; ++m.post)
         {
            REQUIRE(m.post < 8);
            c.setLimit(m.pre + 11 + m.post);
            t.startBlock();
            if (!c.push(eleven).error)
               break;
         }
      }
      // No more than the trace shows
      REQUIRE(m.pre <= m.before.size());
      REQUIRE(m.post <= m.after.size());
      return m;
   }

   // Pinned: the node under test has measured these itself, so two nodes
   // that counted differently would each pass everything that follows
   // from them. The file says what the chain calls, by name, and how many
   // are counted; both testers are held to it.
   void heldTo(const Measured& m, const Pinned& pinned)
   {
      CAPTURE(psio::to_ijson(names(m.beforeInOrder)), psio::to_ijson(names(m.afterInOrder)));
      CHECK(names(m.beforeInOrder) == pinned.before);
      CHECK(names(m.afterInOrder) == pinned.after);
      CHECK(m.pre == pinned.pre);
      CHECK(m.post == pinned.post);
      // Every name the trace shows is counted, but for those a chain
      // service only calls in another run mode
      std::size_t uncountedBefore = 0, uncountedAfter = 0;
      for (const auto& name : pinned.otherModeOnly)
      {
         uncountedBefore += m.before.contains(AccountNumber{name});
         uncountedAfter += m.after.contains(AccountNumber{name});
      }
      CHECK(uncountedBefore + uncountedAfter == pinned.otherModeOnly.size());
      CHECK(m.pre == m.before.size() - uncountedBefore);
      CHECK(m.post == m.after.size() - uncountedAfter);
   }
}  // namespace

TEST_CASE("the service count of a transaction, from the shared vectors", "[service-count]")
{
   auto vectors = readVectors();
   REQUIRE(vectors.cases.size() >= 23);

   CountChain c;
   auto&      t        = c.t;
   auto       push     = [&](const std::vector<CallNode>& actions) { return c.push(actions); };
   auto       setLimit = [&](std::uint32_t limit) { c.setLimit(limit); };

   // What the chain's own services do in every transaction: measured with
   // the node under test and held to the file's `chain` (the default test
   // chain, which names no billing service). Every expectation below then
   // follows from the file.
   const auto  measured = measure(c);
   const auto& before   = measured.before;
   const auto& after    = measured.after;
   const auto  pre      = measured.pre;
   const auto  post     = measured.post;
   INFO("every transaction counts " << pre << " services of the chain's before and during "
                                    << "its actions and " << post << " more after them");
   heldTo(measured, vectors.chain);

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
            auto limitMessage = fill(vectors.texts.limit, "%N", limit);
            CHECK(limitMessage == "service limit exceeded: at most " + std::to_string(limit) +
                                      " services in one transaction");
            if (tx.expect.fails->why == "limit")
            {
               CHECK(seen.error == limitMessage);
               CHECK(trace.error->find(limitMessage) != std::string::npos);
            }
            else
            {
               CHECK(seen.error.find("service limit exceeded") == std::string::npos);
               if (tx.expect.fails->why != "other modes")
                  CHECK(seen.error.find("running services") == std::string::npos);
               if (tx.expect.fails->why == "abort")
                  CHECK(seen.error.find("stop") != std::string::npos);
               else if (tx.expect.fails->why == "no code")
                  CHECK(seen.error == vectors.texts.noCode);
               else if (tx.expect.fails->why == "run mode")
                  CHECK(seen.error == vectors.texts.runMode);
               else if (tx.expect.fails->why == "other modes")
                  CHECK(seen.error == vectors.texts.otherModes);
               else
                  FAIL("unknown reason " << tx.expect.fails->why);
            }
         }
      }
   }
   // The limit as it was, by a transaction that runs within the last one
   setLimit(ConfigRow::defaultServicesPerTransaction);
}

// WHERE THE TRANSACTION SERVICE NAMES A BILLING SERVICE (the file's
// `billed`): the chain then counts one name more before a transaction's
// actions, the billing service, and the transaction service asks
// `cpu-limit` for the time the run took, in another run mode, which is not
// counted. The default test chain names none, so this case names one.
namespace
{
   // A billing service that answers every call and calls no service, as
   // its bytes. Mirrored: the stand-in `storesInItsEnd` of
   // packages/system/Transact/test/Transact-test.cpp, byte for byte (its
   // text is beside the bytes there): 212 bytes, sha256
   // ebf61d1176bedb1cc39698bdda36a55f51f5e13888f3730c5423005b0dfd4561.
   // clang-format off
   const unsigned char storesInItsEnd[] = {
       0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00, 0x01, 0x1d, 0x04, 0x60,
       0x06, 0x7f, 0x7f, 0x7f, 0x7f, 0x7f, 0x7f, 0x01, 0x7e, 0x60, 0x02, 0x7f,
       0x7f, 0x00, 0x60, 0x01, 0x7f, 0x01, 0x7f, 0x60, 0x05, 0x7e, 0x7e, 0x7e,
       0x7f, 0x7f, 0x00, 0x02, 0x1d, 0x02, 0x03, 0x65, 0x6e, 0x76, 0x05, 0x6b,
       0x76, 0x50, 0x75, 0x74, 0x00, 0x00, 0x03, 0x65, 0x6e, 0x76, 0x09, 0x73,
       0x65, 0x74, 0x52, 0x65, 0x74, 0x76, 0x61, 0x6c, 0x00, 0x01, 0x03, 0x03,
       0x02, 0x02, 0x03, 0x05, 0x03, 0x01, 0x00, 0x01, 0x07, 0x23, 0x03, 0x06,
       0x6d, 0x65, 0x6d, 0x6f, 0x72, 0x79, 0x02, 0x00, 0x0d, 0x70, 0x73, 0x69,
       0x62, 0x61, 0x73, 0x65, 0x5f, 0x61, 0x6c, 0x6c, 0x6f, 0x63, 0x00, 0x02,
       0x06, 0x63, 0x61, 0x6c, 0x6c, 0x65, 0x64, 0x00, 0x03, 0x0a, 0x49, 0x02,
       0x05, 0x00, 0x41, 0x80, 0x08, 0x0b, 0x41, 0x00, 0x20, 0x02, 0x42, 0x80,
       0x80, 0x80, 0x80, 0x80, 0xd8, 0xb1, 0xb6, 0x0a, 0x51, 0x04, 0x40, 0x41,
       0x00, 0x41, 0x10, 0x41, 0x06, 0x41, 0x80, 0x02, 0x41, 0xe4, 0x00, 0x41,
       0x00, 0x10, 0x00, 0x1a, 0x0b, 0x20, 0x02, 0x42, 0x80, 0x80, 0xf0, 0x9b,
       0xe3, 0x84, 0xc6, 0xc4, 0x04, 0x51, 0x04, 0x40, 0x41, 0x20, 0x41, 0x01,
       0x10, 0x01, 0x05, 0x41, 0x84, 0x07, 0x41, 0x01, 0x10, 0x01, 0x0b, 0x0b,
       0x0b, 0x12, 0x02, 0x00, 0x41, 0x10, 0x0b, 0x06, 0x73, 0x74, 0x6f, 0x72,
       0x65, 0x64, 0x00, 0x41, 0x20, 0x0b, 0x01, 0x01};
   // clang-format on
   static_assert(sizeof(storesInItsEnd) == 212);

   void nameBillingService(CountChain& c)
   {
      auto&      t      = c.t;
      auto       biller = t.addAccount("biller"_a);
      const auto stated = notCompressed(storesInItsEnd);
      REQUIRE(t.from(biller)
                  .to<SetCode>()
                  .setCode(biller, 0, 0, stated.inflatedSize, stated.code)
                  .succeeded());
      REQUIRE(c.asTransact().setBillingService(biller).succeeded());
      t.finishBlock();
   }
}  // namespace

TEST_CASE("what a chain that names a billing service calls in every transaction, from the "
          "shared vectors",
          "[service-count]")
{
   auto       vectors = readVectors();
   CountChain c;
   // (The fault this holds off: a node that counts the billing service's
   // name, or the name asked in another run mode, otherwise than the
   // other node does. Both are measured on the default chain only while
   // nothing is named there.)
   nameBillingService(c);

   const auto measured = measure(c);
   INFO("every transaction counts " << measured.pre << " services of the chain's before and "
                                    << "during its actions and " << measured.post
                                    << " more after them");
   heldTo(measured, vectors.billed);
   // One name more than where nothing bills, and one asked in another run
   // mode
   CHECK(vectors.billed.pre == vectors.chain.pre + 1);
   CHECK(vectors.billed.post == vectors.chain.post);
   CHECK(vectors.billed.otherModes == vectors.chain.otherModes + 1);
}

// ─────────────────────────────────────────────────────────────────────────
// What the vectors cannot say with a tree of calls: the limits being set,
// the other executions with a count of their own, and the transaction
// service's rule for objective callbacks. The numbers the chain itself
// uses (pre, post) and every message are the file's.
// ─────────────────────────────────────────────────────────────────────────

TEST_CASE("the setter is held to the limit before it, and the next transaction to the new one",
          "[service-count]")
{
   auto       vectors = readVectors();
   auto       pre = vectors.chain.pre, post = vectors.chain.post;
   CountChain c;
   auto&      t      = c.t;
   auto       setter = [&](std::uint32_t limit)
   { return transactor<Transact>{Transact::service, Transact::service}.setMaxServicesPerTransaction(limit); };
   auto with = [&](std::uint32_t limit, std::uint32_t services)
   {
      auto actions = c.actions(CountChain::peers(services));
      actions.push_back(setter(limit));
      return t.pushTransaction(t.makeTransaction(std::move(actions)));
   };
   auto message = [&](std::uint32_t limit) { return fill(vectors.texts.limit, "%N", limit); };
   const std::uint32_t low = pre + post + 10, high = pre + post + 14;
   REQUIRE(low >= ConfigRow::servicesPerTransactionFloor);
   c.setLimit(low);

   t.startBlock();
   // The transaction that raises the limit is itself held to the limit
   // before it: with more services than that it fails, and names the old
   // number.
   // (Its second sender, the transaction service's own account, is
   // authorized by a service no other transaction here calls: `extra`
   // names more than a transaction of the same actions without the setter.)
   std::set<AccountNumber> own;
   {
      auto probe = with(low, 1);
      REQUIRE(!probe.error);
      auto seen = read(probe);
      for (auto s : seen.all)
         if (!isTestService(s))
            own.insert(s);
      t.finishBlock();
      t.startBlock();
   }
   CAPTURE(psio::to_ijson(names(own)));
   const std::uint32_t extra = 1;
   auto over = with(high, 11 - extra);
   REQUIRE(over.error);
   CHECK(over.error->find(message(low)) != std::string::npos);
   // Exactly at the old limit it is applied
   auto raise = with(high, 10 - extra);
   INFO(raise.error.value_or("applied"));
   REQUIRE(!raise.error);
   // and the next transaction, in the same block, is held to the new one
   CHECK(!c.push(CountChain::peers(14, 8)).error);
   auto nine = c.push(CountChain::peers(15, 8));
   REQUIRE(nine.error);
   CHECK(nine.error->find(message(high)) != std::string::npos);
   // The transaction that lowers it may still use the old limit
   auto lower = with(low, 14 - extra);
   REQUIRE(!lower.error);
   // and the next, in the same block, may not
   auto five = c.push(CountChain::peers(11, 12));
   REQUIRE(five.error);
   CHECK(five.error->find(message(low)) != std::string::npos);
   CHECK(!c.push(CountChain::peers(10, 12)).error);
   t.finishBlock();
}

TEST_CASE("a transaction's trial run and its run in a block have the same outcome",
          "[service-count]")
{
   auto       vectors = readVectors();
   auto       pre = vectors.chain.pre, post = vectors.chain.post;
   CountChain c;
   auto&      t = c.t;
   // The trial run is the transaction service's own entry (execTrx),
   // which the node runs before it puts a transaction in a block; it is
   // one name more than the run in a block has. A limit with room for it.
   const std::uint32_t limit = pre + post + 10;
   c.setLimit(limit);
   // Over HTTP: the node-local transaction service runs the trial, then
   // the transaction is applied in a block. The answer is the trace.
   auto overHttp = [&](std::uint32_t services, std::uint32_t from)
   {
      t.startBlock();
      auto reply = t.asyncHttp(HttpRequestBuilder{}.post(
          Transact::service, "/push_transaction?wait_for=block",
          PsszBody{t.signTransaction(
              t.makeTransaction(c.actions(CountChain::peers(services, from))))}));
      // A failure is answered at once; an applied transaction when the
      // block it is in has ended.
      auto got = reply.poll();
      if (!got)
      {
         t.startBlock();
         got = reply.poll();
      }
      REQUIRE(!!got);
      REQUIRE(got->status == HttpStatus::ok);
      auto answer = unpackReply<SystemService::PushReply>(std::move(*got));
      if (answer.trace)
         return std::move(*answer.trace);
      return TransactionTrace{.error = std::move(answer.error)};
   };
   auto inBlock = [&](std::uint32_t services, std::uint32_t from)
   {
      t.startBlock();
      return c.push(CountChain::peers(services, from));
   };
   // The most of the test's services a transaction may call when it comes
   // each way
   auto most = [&](auto&& run)
   {
      std::uint32_t n = 0;
      while (n < 20 && !run(n + 1, 0).error)
         ++n;
      return n;
   };
   auto block = most(inBlock);
   auto trial = most(overHttp);
   INFO("in a block " << block << " of the test's services fit, over HTTP " << trial);
   CHECK(block == 10);
   // The same transaction has the same outcome either way: what is
   // refused in a block is refused by the trial with the same message,
   // and what the trial lets through is applied.
   CHECK(trial == block);
   auto refusedInBlock = inBlock(block + 1, 13);
   auto refusedByTrial = overHttp(block + 1, 13);
   REQUIRE(refusedInBlock.error);
   REQUIRE(refusedByTrial.error);
   auto message = fill(vectors.texts.limit, "%N", limit);
   CHECK(refusedInBlock.error->find(message) != std::string::npos);
   CHECK(refusedByTrial.error->find(message) != std::string::npos);
}

namespace
{
   // The privileged test service that writes a wasm configuration row
   void addSetWasmConfig(CountChain& c)
   {
      c.t.addService(SetWasmConfig::service, "SetWasmConfig.wasm", SetWasmConfig::flags);
   }
   WasmConfigRow wasmConfig(CountChain& c, NativeTableNum table)
   {
      return c.t.kvGet<WasmConfigRow>(WasmConfigRow::db, WasmConfigRow::key(table))
          .value_or(WasmConfigRow{});
   }
   auto setMemories(CountChain& c, NativeTableNum table, std::uint32_t n)
   {
      auto row                 = wasmConfig(c, table);
      row.numExecutionMemories = n;
      return c.t.from(SetWasmConfig::service).to<SetWasmConfig>().setWasmCfg(table, row);
   }
}  // namespace

TEST_CASE("numExecutionMemories has a range the node keeps", "[service-count]")
{
   auto       vectors = readVectors();
   CountChain c;
   addSetWasmConfig(c);
   // The default chain is inside it
   for (auto table : {transactionWasmConfigTable, proofWasmConfigTable})
   {
      auto n = wasmConfig(c, table).numExecutionMemories;
      CHECK(n >= WasmConfigRow::minExecutionMemories);
      CHECK(n <= WasmConfigRow::maxExecutionMemories);
   }
   CHECK(WasmConfigRow::minExecutionMemories == 1);
   CHECK(WasmConfigRow::maxExecutionMemories == 64);
   for (auto table : {proofWasmConfigTable, transactionWasmConfigTable})
   {
      CHECK(setMemories(c, table, 0).failed(vectors.texts.memoriesTooSmall));
      CHECK(setMemories(c, table, 65).failed(vectors.texts.memoriesTooBig));
      CHECK(setMemories(c, table, 0xffffffffu).failed(vectors.texts.memoriesTooBig));
      CHECK(setMemories(c, table, 64).succeeded());
      c.t.finishBlock();
      CHECK(wasmConfig(c, table).numExecutionMemories == 64);
      // With either at its largest a transaction is still applied
      c.t.startBlock();
      CHECK(!c.push(CountChain::peers(4)).error);
   }
   // The least: one service in another run mode inside a transaction,
   // and not two
   CHECK(setMemories(c, transactionWasmConfigTable, 1).succeeded());
   c.t.finishBlock();
   c.t.startBlock();
   // (on this chain none of the chain's own services calls a name in
   // another run mode, so the one there is room for is a transaction's
   // own)
   REQUIRE(vectors.chain.otherModes == 0);
   CHECK(!c.push({}).error);
   c.t.startBlock();
   CallNode one{.service = Calls::peer(0), .calls = {CallNode{.service = Calls::peer(1), .mode = "rpc"}}};
   CHECK(!c.push({one}).error);
   c.t.startBlock();
   one.calls[0].calls.push_back(CallNode{.service = Calls::peer(2)});
   auto two = c.push({one});
   REQUIRE(two.error);
   CHECK(two.error->find(vectors.texts.otherModes) != std::string::npos);
}

TEST_CASE("calls in another run mode are bounded by numExecutionMemories, not by the limit",
          "[service-count]")
{
   auto       vectors = readVectors();
   auto       pre = vectors.chain.pre, post = vectors.chain.post;
   CountChain c;
   addSetWasmConfig(c);
   constexpr std::uint32_t bound = 8;
   REQUIRE(setMemories(c, transactionWasmConfigTable, bound).succeeded());
   c.t.finishBlock();
   // The transaction itself is exactly at its limit
   const std::uint32_t limit = pre + post + 10;
   c.setLimit(limit);
   // callsa, in the given mode, calls n - 1 others: n names in that mode
   auto inMode = [&](std::string mode, std::uint32_t n)
   {
      CallNode root{.service = Calls::peer(10), .mode = mode};
      for (std::uint32_t i = 1; i < n; ++i)
         root.calls.push_back(CallNode{.service = Calls::peer(10 + i)});
      auto nodes = CountChain::peers(9);
      nodes[0].calls.push_back(root);
      nodes.push_back(CallNode{.service = Calls::peer(9)});
      c.t.startBlock();
      return c.push(nodes);
   };
   for (std::string mode : {"rpc", "callback"})
   {
      INFO(mode);
      // Names the chain's own services call in another run mode share
      // the bound (where a billing service is named `cpu-limit` is asked
      // so; this chain names none)
      const auto room = bound - vectors.chain.otherModes;
      // At the bound, with the transaction at its limit: applied
      auto at = inMode(mode, room);
      CHECK(!at.error);
      // One over the bound: refused, with the node's message, not the
      // chain's
      auto over = inMode(mode, room + 1);
      REQUIRE(over.error);
      CHECK(over.error->find(vectors.texts.otherModes) != std::string::npos);
      CHECK(over.error->find("service limit exceeded") == std::string::npos);
   }
   // Both modes in one transaction share the bound
   {
      CallNode rpc{.service = Calls::peer(10), .mode = "rpc"};
      CallNode callback{.service = Calls::peer(14), .mode = "callback"};
      for (std::uint32_t i = 1; i < 4; ++i)
         rpc.calls.push_back(CallNode{.service = Calls::peer(10 + i)});
      for (std::uint32_t i = 1; i < 4 - vectors.chain.otherModes; ++i)
         callback.calls.push_back(CallNode{.service = Calls::peer(14 + i)});
      CallNode root{.service = Calls::peer(0), .calls = {rpc, callback}};
      c.t.startBlock();
      CHECK(!c.push({root}).error);
      root.calls[1].calls.push_back(CallNode{.service = Calls::peer(20)});
      c.t.startBlock();
      auto over = c.push({root});
      REQUIRE(over.error);
      CHECK(over.error->find(vectors.texts.otherModes) != std::string::npos);
   }
}

TEST_CASE("where a billing service is named, the name the chain asks in another run mode is "
          "counted against numExecutionMemories",
          "[service-count]")
{
   auto       vectors = readVectors();
   auto       pre = vectors.billed.pre, post = vectors.billed.post;
   CountChain c;
   addSetWasmConfig(c);
   // (The fault this holds off: a node that does not count against the
   // bound the name the transaction service asks in another run mode, or
   // counts it twice. The default chain asks none.)
   nameBillingService(c);
   constexpr std::uint32_t bound = 8;
   REQUIRE(setMemories(c, transactionWasmConfigTable, bound).succeeded());
   c.t.finishBlock();
   // The transaction itself is exactly at its limit
   const std::uint32_t limit = pre + post + 10;
   c.setLimit(limit);
   // callsa calls callsk in the given mode, which calls n - 1 others: n
   // names in that mode
   auto inMode = [&](std::string mode, std::uint32_t n)
   {
      CallNode root{.service = Calls::peer(10), .mode = mode};
      for (std::uint32_t i = 1; i < n; ++i)
         root.calls.push_back(CallNode{.service = Calls::peer(10 + i)});
      auto nodes = CountChain::peers(9);
      nodes[0].calls.push_back(root);
      nodes.push_back(CallNode{.service = Calls::peer(9)});
      c.t.startBlock();
      return c.push(nodes);
   };
   // (The fault this holds off: a node whose bound is one short for another
   // reason. Every name of the transaction's own is counted; the call
   // refused is the one the transaction service makes after the actions.)
   auto refusedAtTheChainsOwn = [&](const TransactionTrace& trace)
   {
      auto seen = read(trace);
      REQUIRE(seen.failed);
      CHECK(names(std::vector<AccountNumber>{*seen.failed}) == vectors.billed.otherModeOnly);
      CHECK(seen.error == vectors.texts.otherModes);
   };
   const auto room = bound - vectors.billed.otherModes;
   for (std::string mode : {"rpc", "callback"})
   {
      INFO(mode);
      // With the name the chain asks, at the bound, and the transaction at
      // its limit: applied
      auto at = inMode(mode, room);
      INFO("at the bound: " << at.error.value_or("applied"));
      CHECK(!at.error);
      // One more of its own: refused, with the node's message, not the
      // chain's
      auto over = inMode(mode, room + 1);
      REQUIRE(over.error);
      CHECK(over.error->find(vectors.texts.otherModes) != std::string::npos);
      CHECK(over.error->find("service limit exceeded") == std::string::npos);
      refusedAtTheChainsOwn(over);
   }
   // The least: the name the chain asks is all there is room for. A
   // transaction that calls no name in another run mode is applied, and
   // one that calls a single name so is refused.
   // (The fault this holds off: a node that applies no transaction at all
   // where a chain bills at the least bound.)
   REQUIRE(vectors.billed.otherModes == WasmConfigRow::minExecutionMemories);
   REQUIRE(setMemories(c, transactionWasmConfigTable, WasmConfigRow::minExecutionMemories)
               .succeeded());
   c.t.finishBlock();
   c.t.startBlock();
   auto plain = c.push({});
   INFO("no name in another run mode: " << plain.error.value_or("applied"));
   CHECK(!plain.error);
   c.t.startBlock();
   CallNode one{.service = Calls::peer(0),
                .calls   = {CallNode{.service = Calls::peer(1), .mode = "rpc"}}};
   auto     refused = c.push({one});
   REQUIRE(refused.error);
   CHECK(refused.error->find(vectors.texts.otherModes) != std::string::npos);
   CHECK(refused.error->find("service limit exceeded") == std::string::npos);
   refusedAtTheChainsOwn(refused);
}

// A TRANSACTION'S CLAIM NAMES CODE BY ITS WHOLE HASH, and the code it names
// calls code by hash too: an action by hash, `sender` 0, `service` 0 and
// the 32 bytes of the callee's hash before the arguments
// (doc/consensus/claims-build.md, H.5; 3.2, "What it may call" and "The
// count"). What is counted is DIFFERENT CODES, the claim's own included; a
// call to a code already counted is free, and a hash is counted before the
// code is looked for or entered. One module under several accounts is one
// code: so the codes called here are three different modules, each stored
// under an account that is no verify service (no flag is asked of the code
// a claim names, nor of code that one calls). While a claim named an
// account this case called one module under four verify services' accounts.
TEST_CASE("the verification of a proof is held to the proof configuration's numExecutionMemories",
          "[service-count]")
{
   auto       vectors = readVectors();
   CountChain c;
   auto&      t = c.t;
   addSetWasmConfig(c);
   // Stores a module under an account; gives the hash of the code the
   // account then holds, which is what a claim or a call names it by
   auto stored = [&](AccountNumber account, const char* file)
   {
      auto hash = t.codeHashOf(t.addService(account, file));
      REQUIRE(hash.has_value());
      return *hash;
   };
   const Checksum256 verifier = stored(VerifyWithCall::service, "VerifyWithCall.wasm");
   // What the claim's code is told to call. The first two return when they
   // are called with no method. The third would abort (`Unknown action`):
   // it is the one over the bound, which the count refuses before any code
   // of it is looked for.
   const std::vector<Checksum256> callees = {
       stored(AccountNumber{"called1"}, "Nop.wasm"),
       stored(AccountNumber{"called2"}, "VerifyMirror.wasm"),
       stored(AccountNumber{"called3"}, "CheckerStub.wasm"),
   };
   {
      std::set<Checksum256> different{verifier};
      for (const auto& callee : callees)
         different.insert(callee);
      REQUIRE(different.size() == 4);
   }
   // The claim's own code and two others
   constexpr std::uint32_t bound = 3;
   std::vector<Action>     calls;
   // (each an action by hash with no method and no arguments, formed in
   // the library's one place)
   for (const auto& callee : callees)
      calls.push_back(actionByHash(callee, MethodNumber{}, {}));
   REQUIRE(setMemories(c, proofWasmConfigTable, bound).succeeded());
   t.finishBlock();
   // A transaction with one claim, which names VerifyWithCall's code: that
   // code checks it by making the first n of the calls, which its proof
   // lists
   auto withProof = [&](std::uint32_t n)
   {
      t.startBlock();
      auto trx = t.makeTransaction(c.actions({}));
      trx.claims.push_back(Claim{verifier, {}});
      // The budget for the claim's check, as the tester states it for a
      // claim that is there (no key: it adds no claim): a transaction
      // that states none is refused for its budget, before any count
      auto signedTrx   = t.signTransaction(std::move(trx));
      signedTrx.proofs = {psio::to_pssz(std::vector<Action>(calls.begin(), calls.begin() + n))};
      return t.pushTransaction(signedTrx);
   };
   // The claim's code and bound - 1 others: at the bound
   CHECK(!withProof(bound - 1).error);
   // A code called twice is counted once: still at the bound
   {
      t.startBlock();
      auto trx = t.makeTransaction(c.actions({}));
      trx.claims.push_back(Claim{verifier, {}});
      auto signedTrx   = t.signTransaction(std::move(trx));
      signedTrx.proofs = {
          psio::to_pssz(std::vector<Action>{calls[0], calls[1], calls[0], calls[1]})};
      CHECK(!t.pushTransaction(signedTrx).error);
   }
   // One over
   auto over = withProof(bound);
   REQUIRE(over.error);
   CHECK(over.error->find(vectors.texts.otherModes) != std::string::npos);
   // The transaction's own limit has nothing to do with it: with room
   // for none of its own it is the same
   c.setLimit(ConfigRow::servicesPerTransactionFloor);
   CHECK(!withProof(bound - 1).error);
   CHECK(withProof(bound).error.has_value());
}

TEST_CASE("an objective callback is counted in every transaction, and the start of a block is not held to the producers' limit",
          "[service-count]")
{
   auto       vectors = readVectors();
   CountChain c;
   auto&      t = c.t;
   // An objective callback: the transaction service calls it in every
   // transaction, after the actions. Only the transaction service may
   // register one (the sender of addCallback and of the callback's action
   // is `transact`).
   CallNode tree{.service = Calls::peer(0)};
   for (std::uint32_t i = 1; i < 26; ++i)
      tree.calls.push_back(CallNode{.service = Calls::peer(i)});
   Action callback{.sender  = Transact::service,
                   .service = Calls::peer(0),
                   .method  = MethodNumber{"run"},
                   .rawData = psio::to_pssz(std::tuple(tree, false))};
   CHECK(t.from(c.alice)
             .to<Transact>()
             .addCallback(CallbackType::onTransaction, true, callback)
             .failed("Wrong sender"));
   // The transaction that adds it runs it already: where the limit has
   // no room for the 26 services it calls, adding it fails.
   const auto limit = ConfigRow::servicesPerTransactionFloor + 1;
   c.setLimit(limit);
   CHECK(c.asTransact()
             .addCallback(CallbackType::onTransaction, true, callback)
             .failed(fill(vectors.texts.limit, "%N", limit)));
   c.setLimit(ConfigRow::servicesPerTransactionCeiling);
   REQUIRE(c.asTransact().addCallback(CallbackType::onTransaction, true, callback).succeeded());
   t.finishBlock();
   // With room for it every transaction is applied, and counts them
   t.startBlock();
   CHECK(!c.push({}).error);
   REQUIRE(26 + vectors.chain.pre + vectors.chain.post <=
           ConfigRow::servicesPerTransactionCeiling);
   // The limit as low as the transaction service lets it be with one
   // callback: the floor and one. (The setter is held to the limit
   // before it.) The callback calls more services than that.
   c.setLimit(limit);
   REQUIRE(26 > limit);
   // Blocks still start: the transaction at the start of a block (one
   // action, from no account, to transact::startBlock) runs the callback
   // and is held to the constant, not to the producers' limit.
   auto head = [&] { return t.kvGet<StatusRow>(StatusRow::db, statusKey()).value().current.blockNum; };
   auto from = head();
   for (int i = 0; i < 3; ++i)
   {
      t.startBlock();
      t.finishBlock();
   }
   CHECK(head() >= from + 3);
   // An ordinary transaction runs the same callback and is held to the
   // limit
   t.startBlock();
   auto ordinary = c.push({});
   REQUIRE(ordinary.error);
   CHECK(ordinary.error->find(fill(vectors.texts.limit, "%N", limit)) != std::string::npos);
   // No account can send a transaction of that form to use the constant:
   // the transaction service runs one in a block
   auto second = t.pushTransaction(t.makeTransaction(
       {Action{.sender = {}, .service = Transact::service, .method = MethodNumber{"startBlock"}}}));
   REQUIRE(second.error);
   // (A node that applies a block executes the same transaction and must
   // know it the same way: the phase service-count of
   // rust/node/psinode/live/sync_live.py has a node of each kind execute
   // the other's blocks with this callback.)
}

TEST_CASE("objective callbacks cannot lock the producers out of the limit", "[service-count]")
{
   auto       vectors = readVectors();
   CountChain c;
   auto&      t     = c.t;
   const auto floor = ConfigRow::servicesPerTransactionFloor;
   auto callback = [&](std::uint32_t i)
   {
      return Action{.sender  = Transact::service,
                    .service = Calls::peer(i),
                    .method  = MethodNumber{"run"},
                    .rawData = psio::to_pssz(std::tuple(CallNode{.service = Calls::peer(i)}, false))};
   };
   auto add = [&](std::uint32_t i)
   { return c.asTransact().addCallback(CallbackType::onTransaction, true, callback(i)); };
   auto remove = [&](std::uint32_t i)
   { return c.asTransact().removeCallback(CallbackType::onTransaction, true, callback(i)); };
   auto setterNeeds = [&](std::uint32_t services)
   { return fill(fill(vectors.texts.setterNeeds, "%N", floor + services), "%C", services); };
   auto callbackNeeds = [&](std::uint32_t services)
   { return fill(fill(vectors.texts.callbackNeeds, "%C", services), "%N", floor + services); };

   // At the floor there is room for no callback
   c.setLimit(floor);
   CHECK(add(0).failed(callbackNeeds(1)));
   // Each service a callback names needs one more
   c.setLimit(floor + 3);
   for (std::uint32_t i = 0; i < 3; ++i)
      REQUIRE(add(i).succeeded());
   // (a second callback to a service already named needs nothing)
   {
      auto again    = callback(0);
      again.rawData = psio::to_pssz(std::tuple(CallNode{.service = Calls::peer(0), .write = true}, false));
      CHECK(c.asTransact().addCallback(CallbackType::onTransaction, true, again).succeeded());
      CHECK(c.asTransact().removeCallback(CallbackType::onTransaction, true, again).succeeded());
   }
   CHECK(add(3).failed(callbackNeeds(4)));
   // and the limit cannot be lowered under them
   CHECK(c.asTransact().setMaxServicesPerTransaction(floor + 2).failed(setterNeeds(3)));
   CHECK(c.asTransact().setMaxServicesPerTransaction(floor).failed(setterNeeds(3)));
   t.finishBlock();
   // At that least value, with every callback running in every
   // transaction, the transactions that change it again are applied:
   // raising the limit, removing a callback, lowering the limit.
   t.startBlock();
   CHECK(!c.push({}).error);
   REQUIRE(c.asTransact().setMaxServicesPerTransaction(floor + 4).succeeded());
   REQUIRE(c.asTransact().setMaxServicesPerTransaction(floor + 3).succeeded());
   REQUIRE(remove(2).succeeded());
   REQUIRE(c.asTransact().setMaxServicesPerTransaction(floor + 2).succeeded());
   REQUIRE(remove(1).succeeded());
   REQUIRE(remove(0).succeeded());
   REQUIRE(c.asTransact().setMaxServicesPerTransaction(floor).succeeded());
   t.finishBlock();
   // The most a chain can have: the ceiling less the floor
   c.setLimit(ConfigRow::servicesPerTransactionCeiling);
   CHECK(ConfigRow::servicesPerTransactionCeiling - floor >= 26);
   for (std::uint32_t i = 0; i < 26; ++i)
      REQUIRE(add(i).succeeded());
   t.finishBlock();
   t.startBlock();
   CHECK(!c.push({}).error);
   CHECK(c.asTransact()
             .setMaxServicesPerTransaction(floor + 25)
             .failed(setterNeeds(26)));
}
