// The owner and the manager of an account (gofractally/psibase#2593): which
// of the two transact asks, in what order and with which flags, and what
// accounts stores. The auth services here are AuthProbe (answers set per
// account and role) under three names; who was asked is read from traces.

#include <catch2/catch_all.hpp>
#include <psibase/DefaultTestChain.hpp>
#include <psibase/nativeTables.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/AuthAny.hpp>
#include <services/system/AuthDelegate.hpp>
#include <services/system/AuthNone.hpp>
#include <services/system/AuthSig.hpp>
#include <services/system/Producers.hpp>
#include <services/system/SetCode.hpp>
#include <services/system/StagedTx.hpp>
#include <services/system/Transact.hpp>
#include <services/user/Nop.hpp>

#include "AuthProbe.hpp"

using namespace psibase;
using namespace SystemService;
using namespace UserService;

namespace
{
   constexpr auto probeM = AuthProbe::service;
   constexpr auto probeO = AuthProbe::second;
   // A third deployment: in nobody's slot
   constexpr auto probeX = AccountNumber{"auth-prb-x"};

   constexpr std::uint32_t ownerFlag = AuthInterface::ownerFlag;

   // One question transact put to an auth service
   struct Asked
   {
      AccountNumber service;
      bool          asOwner;
      friend bool   operator==(const Asked&, const Asked&) = default;
   };
   std::ostream& operator<<(std::ostream& os, const Asked& a)
   {
      return os << a.service.str() << (a.asOwner ? "(owner)" : "(manager)");
   }

   void collect(const ActionTrace& trace, std::vector<Asked>& out)
   {
      if (trace.action.method == MethodNumber{"checkAuthSys"} &&
          trace.action.sender == Transact::service)
      {
         auto args = psio::from_pssz<
             std::tuple<std::uint32_t, AccountNumber, ServiceMethod, std::vector<Claim>>>(
             trace.action.rawData);
         out.push_back({trace.action.service, (std::get<0>(args) & ownerFlag) != 0});
      }
      for (const auto& inner : trace.innerTraces)
         if (auto* action = std::get_if<ActionTrace>(&inner.inner))
            collect(*action, out);
   }
   void collectAll(const ActionTrace& trace, std::vector<Asked>& out)
   {
      if (trace.action.method == MethodNumber{"checkAuthSys"})
      {
         auto args = psio::from_pssz<
             std::tuple<std::uint32_t, AccountNumber, ServiceMethod, std::vector<Claim>>>(
             trace.action.rawData);
         out.push_back({trace.action.service, (std::get<0>(args) & ownerFlag) != 0});
      }
      for (const auto& inner : trace.innerTraces)
         if (auto* action = std::get_if<ActionTrace>(&inner.inner))
            collectAll(*action, out);
   }
   // Every `checkAuthSys` anyone sent while the transaction ran, in order
   std::vector<Asked> askedByAnyone(const TransactionTrace& trace)
   {
      std::vector<Asked> out;
      for (const auto& action : trace.actionTraces)
         collectAll(action, out);
      return out;
   }
   // Every `checkAuthSys` transact sent while the transaction ran, in order
   std::vector<Asked> asked(const TransactionTrace& trace)
   {
      std::vector<Asked> out;
      for (const auto& action : trace.actionTraces)
         collect(action, out);
      return out;
   }

   struct Chain
   {
      DefaultTestChain t;
      AccountNumber    alice;
      AccountNumber    bob;
      Chain()
      {
         alice = t.addAccount("alice");
         bob   = t.addAccount("bob");
         t.addService(probeM, "AuthProbe.wasm");
         t.addService(probeO, "AuthProbe.wasm");
         t.addService(probeX, "AuthProbe.wasm");
      }

      // (Each in a block of its own, so with an expiration of its own: the
      // same action is pushed more than once.)
      TransactionTrace push(Action action)
      {
         t.startBlock();
         return t.pushTransaction(t.makeTransaction({action}));
      }
      bool             ok(const TransactionTrace& trace)
      {
         UNSCOPED_INFO(trace.error.value_or(""));
         return !trace.error;
      }
      bool refused(const TransactionTrace& trace, std::string_view text)
      {
         UNSCOPED_INFO(trace.error.value_or("(no error)"));
         return trace.error && trace.error->find(text) != std::string::npos;
      }

      // What `probe` answers for `account`; sent by bob, whom nothing here
      // puts under a probe.
      void answer(AccountNumber probe,
                  AccountNumber account,
                  bool          asManager,
                  bool          asOwner,
                  bool          isAuth = false)
      {
         REQUIRE(ok(push(
             transactor<AuthProbe>{bob, probe}.setAnswer(account, asManager, asOwner, isAuth))));
      }

      // Puts `account` (on auth-any, no owner) under `owner`, then `manager`.
      // Both probes are left answering no for it.
      void slots(AccountNumber account, AccountNumber manager, AccountNumber owner)
      {
         auto accounts = transactor<Accounts>{account, Accounts::service};
         REQUIRE(ok(push(accounts.setOwner(owner))));
         answer(owner, account, false, true);
         REQUIRE(ok(push(accounts.setManager(manager))));
         answer(owner, account, false, false);
         if (manager != owner)
            answer(manager, account, false, false);
      }
      // Under `manager` alone: no owner row
      void managerOnly(AccountNumber account, AccountNumber manager)
      {
         REQUIRE(ok(push(transactor<Accounts>{account, Accounts::service}.setManager(manager))));
      }

      Action  nop(AccountNumber sender) { return transactor<Nop>{sender, Nop::service}.nop(); }
      Account row(AccountNumber account)
      {
         return t.from(bob).to<Accounts>().getAccount(account).returnVal().value();
      }
      AccountNumber ownerOf(AccountNumber account)
      {
         return t.from(bob).to<Accounts>().getOwnerOf(account).returnVal();
      }
      // The account's row in the accounts service (table 1), as stored
      std::vector<char> rawRow(AccountNumber account)
      {
         auto key = psibase::tablePrefix(Accounts::service, 1);
         key.push_back(0);
         psio::to_key(std::tuple{account}, key);
         return t.kvGetRaw(DbId::service, key).value();
      }
      // Whether the account has a row in the owner table (table 3)
      bool hasOwnerRow(AccountNumber account)
      {
         auto key = psibase::tablePrefix(Accounts::service, 3);
         key.push_back(0);
         psio::to_key(std::tuple{account}, key);
         return t.kvGetRaw(DbId::service, key).has_value();
      }
   };

   const std::string noAuth    = "Authorization for ";
   const std::string needOwner = "this action needs the authority of the owner of alice";
}  // namespace

using Order = std::vector<Asked>;

TEST_CASE("owner-manager: a routine action asks the manager, and the owner only after its no",
          "[owner-manager]")
{
   Chain c;
   c.slots(c.alice, probeM, probeO);

   SECTION("the manager says yes: accepted, and the owner is not asked")
   {
      // The owner would say yes too: only the trace tells it was not asked.
      c.answer(probeM, c.alice, true, false);
      c.answer(probeO, c.alice, false, true);
      auto trace = c.push(c.nop(c.alice));
      CHECK(c.ok(trace));
      CHECK(asked(trace) == Order{{probeM, false}});
   }
   SECTION("the manager says no, the owner yes: accepted")
   {
      c.answer(probeO, c.alice, false, true);
      auto trace = c.push(c.nop(c.alice));
      CHECK(c.ok(trace));
      CHECK(asked(trace) == Order{{probeM, false}, {probeO, true}});
   }
   SECTION("both say no: refused")
   {
      auto trace = c.push(c.nop(c.alice));
      CHECK(c.refused(trace, noAuth + "alice -> nop::nop failed"));
      CHECK(asked(trace) == Order{{probeM, false}, {probeO, true}});
   }
   SECTION("an owner that answers yes only as a manager is not an owner's yes")
   {
      c.answer(probeO, c.alice, true, false);
      CHECK(c.refused(c.push(c.nop(c.alice)), noAuth));
   }
}

TEST_CASE("owner-manager: setManager, setOwner and runAs are the owner's alone", "[owner-manager]")
{
   // (Chosen before the chain is made: a generator outlives the chain of
   // one pass.)
   auto  which = GENERATE(0, 1, 2);
   Chain c;
   c.slots(c.alice, probeM, probeO);
   auto accounts = transactor<Accounts>{c.alice, Accounts::service};
   auto transact = transactor<Transact>{c.alice, Transact::service};

   const Action actions[] = {
       accounts.setManager(AuthAny::service), accounts.setOwner(AuthAny::service),
       transact.runAs(transactor<Nop>{c.alice, Nop::service}.nop(), std::vector<ServiceMethod>{})};
   const Action action = actions[which];
   INFO(action.service.str() << "::" << action.method.str());

   SECTION("the manager's authority alone: refused, and the manager is not asked")
   {
      c.answer(probeM, c.alice, true, true);
      auto trace = c.push(action);
      CHECK(c.refused(trace, noAuth + "alice -> "));
      CHECK(asked(trace) == Order{{probeO, true}});
   }
   SECTION("the owner's authority: accepted, whatever the manager says")
   {
      c.answer(probeO, c.alice, false, true);
      auto trace = c.push(action);
      CHECK(c.ok(trace));
      CHECK(asked(trace).front() == Asked{probeO, true});
   }
}

TEST_CASE("owner-manager: an action sent to the account's manager is the owner's; the owner's "
          "service guards its own settings",
          "[owner-manager]")
{
   Chain c;
   c.slots(c.alice, probeM, probeO);
   auto touch = [&](AccountNumber probe) { return transactor<AuthProbe>{c.alice, probe}.touch(); };
   auto settings = [&](AccountNumber probe)
   { return transactor<AuthProbe>{c.alice, probe}.settings(); };

   SECTION("sent to the manager's service: the manager is not asked")
   {
      c.answer(probeM, c.alice, true, true);
      auto trace = c.push(touch(probeM));
      CHECK(c.refused(trace, noAuth + "alice -> auth-prb-m::touch failed"));
      CHECK(asked(trace) == Order{{probeO, true}});

      c.answer(probeO, c.alice, false, true);
      trace = c.push(touch(probeM));
      CHECK(c.ok(trace));
      CHECK(asked(trace) == Order{{probeO, true}});
      // Its guarded settings action: under the owner's authority.
      trace = c.push(settings(probeM));
      CHECK(c.ok(trace));
      CHECK(asked(trace) == Order{{probeO, true}});
   }
   SECTION("sent to the owner's service: transact asks the manager first")
   {
      c.answer(probeM, c.alice, true, false);
      c.answer(probeO, c.alice, false, true);
      // An action the owner's service does not guard: the manager's yes
      // is enough, and the owner is not asked.
      auto trace = c.push(touch(probeO));
      CHECK(c.ok(trace));
      CHECK(asked(trace) == Order{{probeM, false}});
   }
   SECTION("the owner's service refuses its settings to the manager's authority")
   {
      c.answer(probeM, c.alice, true, false);
      c.answer(probeO, c.alice, false, true);
      auto trace = c.push(settings(probeO));
      CHECK(c.refused(trace, needOwner));
      // (Refused by the service, not by transact: only the manager was asked.)
      CHECK(asked(trace) == Order{{probeM, false}});
   }
   SECTION("and takes them under the owner's, after the manager's no")
   {
      c.answer(probeO, c.alice, false, true);
      auto trace = c.push(settings(probeO));
      CHECK(c.ok(trace));
      CHECK(asked(trace) == Order{{probeM, false}, {probeO, true}});
   }
   SECTION("the same action sent to a service in neither slot is routine")
   {
      c.answer(probeM, c.alice, true, false);
      auto trace = c.push(touch(probeX));
      CHECK(c.ok(trace));
      CHECK(asked(trace) == Order{{probeM, false}});
      // A guarded action there asks for the owner all the same.
      CHECK(c.refused(c.push(settings(probeX)), needOwner));
      c.answer(probeM, c.alice, false, false);
      c.answer(probeO, c.alice, false, true);
      CHECK(c.ok(c.push(settings(probeX))));
   }
   SECTION("and to a service in another account's slot is routine")
   {
      // bob's manager is probeX; alice's slots do not hold it.
      c.answer(probeM, c.alice, true, false);
      c.managerOnly(c.bob, probeX);
      auto trace = c.push(touch(probeX));
      CHECK(c.ok(trace));
      CHECK(asked(trace) == Order{{probeM, false}});
   }
   SECTION("runAs sent by the account itself runs its action under the same authority")
   {
      auto transact = transactor<Transact>{c.alice, Transact::service};
      c.answer(probeM, c.alice, true, false);
      c.answer(probeO, c.alice, false, true);
      // (runAs is the owner's: the owner approved it, and the settings
      // action inside runs as the owner's.)
      auto trace = c.push(transact.runAs(settings(probeO), std::vector<ServiceMethod>{}));
      CHECK(c.ok(trace));
      CHECK(asked(trace) == Order{{probeO, true}});
   }
}

TEST_CASE("owner-manager: an account with no owner set has one authority", "[owner-manager]")
{
   Chain c;
   // carol answers for her own probe rows (bob is put under a probe here)
   auto carol = c.t.addAccount("carol");
   auto set   = [&](bool asManager, bool asOwner)
   {
      REQUIRE(c.ok(c.push(
          transactor<AuthProbe>{carol, probeM}.setAnswer(c.alice, asManager, asOwner, false))));
   };
   c.managerOnly(c.alice, probeM);
   REQUIRE(!c.hasOwnerRow(c.alice));
   CHECK(c.ownerOf(c.alice) == probeM);
   auto accounts = transactor<Accounts>{c.alice, Accounts::service};

   SECTION("a routine action: asked once, as the manager")
   {
      set(true, false);
      auto trace = c.push(c.nop(c.alice));
      CHECK(c.ok(trace));
      CHECK(asked(trace) == Order{{probeM, false}});
   }
   SECTION("a routine action it refuses: asked once, and refused")
   {
      // (It would say yes as an owner: it is not asked again.)
      set(false, true);
      auto trace = c.push(c.nop(c.alice));
      CHECK(c.refused(trace, noAuth + "alice -> nop::nop failed"));
      CHECK(asked(trace) == Order{{probeM, false}});
   }
   SECTION("setOwner: asked once, as the owner")
   {
      set(false, true);
      auto trace = c.push(accounts.setOwner(AuthAny::service));
      CHECK(c.ok(trace));
      CHECK(asked(trace) == Order{{probeM, true}});
   }
   SECTION("setManager: asked once, as the owner")
   {
      set(false, true);
      auto trace = c.push(accounts.setManager(AuthAny::service));
      CHECK(c.ok(trace));
      CHECK(asked(trace) == Order{{probeM, true}});
   }
   SECTION("its manager is its owner for a guarded action of any service")
   {
      // Of the manager's service: asked as the owner.
      set(false, true);
      auto trace = c.push(transactor<AuthProbe>{c.alice, probeM}.settings());
      CHECK(c.ok(trace));
      CHECK(asked(trace) == Order{{probeM, true}});
      // Of a service it is about to move to: the manager's yes is the
      // owner's, there being no other.
      set(true, false);
      trace = c.push(transactor<AuthProbe>{c.alice, probeX}.settings());
      CHECK(c.ok(trace));
      CHECK(asked(trace) == Order{{probeM, false}});
   }
   SECTION("an owner-level action it refuses as the owner: refused")
   {
      set(true, false);
      auto trace = c.push(accounts.setOwner(AuthAny::service));
      CHECK(c.refused(trace, noAuth + "alice -> accounts::setowner failed"));
      CHECK(asked(trace) == Order{{probeM, true}});
      trace = c.push(transactor<AuthProbe>{c.alice, probeM}.touch());
      CHECK(c.refused(trace, noAuth));
      CHECK(asked(trace) == Order{{probeM, true}});
   }
}

TEST_CASE("owner-manager: one service in both slots is told which it is asked as",
          "[owner-manager]")
{
   Chain c;
   c.slots(c.alice, probeM, probeM);
   REQUIRE(c.hasOwnerRow(c.alice));
   auto accounts = transactor<Accounts>{c.alice, Accounts::service};

   SECTION("routine, yes as the manager: asked as the manager only")
   {
      c.answer(probeM, c.alice, true, false);
      auto trace = c.push(c.nop(c.alice));
      CHECK(c.ok(trace));
      CHECK(asked(trace) == Order{{probeM, false}});
   }
   SECTION("routine, no as the manager: asked again as the owner")
   {
      c.answer(probeM, c.alice, false, true);
      auto trace = c.push(c.nop(c.alice));
      CHECK(c.ok(trace));
      CHECK(asked(trace) == Order{{probeM, false}, {probeM, true}});
   }
   SECTION("owner-level: asked as the owner only")
   {
      c.answer(probeM, c.alice, true, false);
      auto trace = c.push(accounts.setManager(AuthAny::service));
      CHECK(c.refused(trace, noAuth + "alice -> accounts::setmanager failed"));
      CHECK(asked(trace) == Order{{probeM, true}});

      c.answer(probeM, c.alice, false, true);
      trace = c.push(accounts.setManager(AuthAny::service));
      CHECK(c.ok(trace));
      CHECK(asked(trace) == Order{{probeM, true}});
   }
}

TEST_CASE("owner-manager: each change of a slot adds one to authSequence and leaves the "
          "account's row as it is",
          "[owner-manager]")
{
   Chain c;
   const auto before = c.row(c.alice);
   const auto size   = c.rawRow(c.alice).size();
   // Two names, authSequence, the transaction sequence, and the one byte a
   // packed record of this shape begins with.
   CHECK(size == 1 + 8 + 8 + 8 + 4);
   auto accounts = transactor<Accounts>{c.alice, Accounts::service};

   REQUIRE(c.ok(c.push(accounts.setOwner(probeO))));
   auto after = c.row(c.alice);
   CHECK(after.authSequence == before.authSequence + 1);
   // The owner is not in the account's row: the manager is where it was.
   CHECK(after.authService == AuthAny::service);
   CHECK(c.rawRow(c.alice).size() == size);
   CHECK(c.hasOwnerRow(c.alice));
   CHECK(c.ownerOf(c.alice) == probeO);
   CHECK(c.t.from(c.bob).to<Accounts>().getAuthOf(c.alice).returnVal() == AuthAny::service);

   c.answer(probeO, c.alice, false, true);
   REQUIRE(c.ok(c.push(accounts.setManager(probeM))));
   after = c.row(c.alice);
   CHECK(after.authSequence == before.authSequence + 2);
   CHECK(after.authService == probeM);
   CHECK(c.rawRow(c.alice).size() == size);
   CHECK(c.ownerOf(c.alice) == probeO);

   // An account that never set an owner has no owner row.
   CHECK(!c.hasOwnerRow(c.bob));
   CHECK(c.ownerOf(c.bob) == AuthAny::service);

   SECTION("a service that does not accept the account is not put in a slot")
   {
      // (bob is no service: nothing answers canAuthUserSys.)
      CHECK(c.push(accounts.setOwner(c.bob)).error.has_value());
      CHECK(c.push(accounts.setManager(c.bob)).error.has_value());
      CHECK(c.ownerOf(c.alice) == probeO);
      CHECK(c.row(c.alice).authSequence == before.authSequence + 2);
   }
   SECTION("incAuthSeq: the manager's and the owner's service, and no other")
   {
      auto bump = [&](AccountNumber probe)
      { REQUIRE(c.ok(c.push(transactor<AuthProbe>{c.bob, probe}.bump(c.alice)))); };
      bump(probeX);
      CHECK(c.row(c.alice).authSequence == before.authSequence + 2);
      bump(probeM);
      CHECK(c.row(c.alice).authSequence == before.authSequence + 3);
      bump(probeO);
      CHECK(c.row(c.alice).authSequence == before.authSequence + 4);
   }
}

TEST_CASE("owner-manager: runAs by a service asks the same authorities", "[owner-manager]")
{
   Chain c;
   c.slots(c.alice, probeM, probeO);
   auto setOwner =
       transactor<Accounts>{c.alice, Accounts::service}.setOwner(AuthAny::service);
   auto runAs = [&](AccountNumber requester, Action action)
   { return c.push(transactor<AuthProbe>{c.bob, requester}.runAsUser(action)); };
   const std::string notAuthorized = "runAs: caller is not authorized";

   SECTION("the manager's service: free for a routine action")
   {
      CHECK(c.ok(runAs(probeM, c.nop(c.alice))));
   }
   SECTION("the manager's service: an owner-level action is the owner's to authorize")
   {
      // (The manager's own isAuthSys would say yes: it is not what is asked.)
      c.answer(probeM, c.alice, false, false, true);
      CHECK(c.refused(runAs(probeM, setOwner), notAuthorized));
      CHECK(c.ownerOf(c.alice) == probeO);
      // An action sent to the manager's service is owner-level too.
      CHECK(c.refused(runAs(probeM, transactor<AuthProbe>{c.alice, probeM}.touch()),
                      notAuthorized));

      c.answer(probeO, c.alice, false, false, true);
      CHECK(c.ok(runAs(probeM, setOwner)));
      CHECK(c.ownerOf(c.alice) == AuthAny::service);
   }
   SECTION("the manager's service: the owner's guarded settings are refused by the owner's "
           "service")
   {
      auto settings = transactor<AuthProbe>{c.alice, probeO}.settings();
      // Free for transact (not owner-level), and not the owner's authority.
      CHECK(c.refused(runAs(probeM, settings), needOwner));
      // The owner's service itself: the owner's authority.
      CHECK(c.ok(runAs(probeO, settings)));
   }
   SECTION("another service: the owner's guarded settings need the owner's isAuthSys")
   {
      auto settings = transactor<AuthProbe>{c.alice, probeO}.settings();
      c.answer(probeM, c.alice, false, false, true);
      CHECK(c.refused(runAs(probeX, settings), needOwner));
      c.answer(probeM, c.alice, false, false, false);
      c.answer(probeO, c.alice, false, false, true);
      CHECK(c.ok(runAs(probeX, settings)));
   }
   SECTION("the owner's service: free for an owner-level action")
   {
      CHECK(c.ok(runAs(probeO, setOwner)));
      CHECK(c.ownerOf(c.alice) == AuthAny::service);
   }
   SECTION("another service, routine: the manager's isAuthSys, then the owner's")
   {
      CHECK(c.refused(runAs(probeX, c.nop(c.alice)), notAuthorized));
      c.answer(probeO, c.alice, false, false, true);
      CHECK(c.ok(runAs(probeX, c.nop(c.alice))));
      c.answer(probeO, c.alice, false, false, false);
      c.answer(probeM, c.alice, false, false, true);
      CHECK(c.ok(runAs(probeX, c.nop(c.alice))));
   }
   SECTION("another service, owner-level: the owner's isAuthSys only")
   {
      c.answer(probeM, c.alice, false, false, true);
      CHECK(c.refused(runAs(probeX, setOwner), notAuthorized));
      c.answer(probeO, c.alice, false, false, true);
      CHECK(c.ok(runAs(probeX, setOwner)));
   }
}

TEST_CASE("owner-manager: a frozen account has neither authority until it is unfrozen",
          "[owner-manager]")
{
   Chain c;
   c.slots(c.alice, probeM, probeO);
   c.answer(probeM, c.alice, true, false);
   c.answer(probeO, c.alice, false, true);
   const auto sequence = c.row(c.alice).authSequence;

   REQUIRE(c.t.from(Accounts::service)
               .to<Accounts>()
               .freeze(std::vector{c.alice}, std::optional<std::string>{})
               .succeeded());
   CHECK(c.row(c.alice).authService == AuthNone::service);
   CHECK(!c.hasOwnerRow(c.alice));
   CHECK(c.refused(c.push(c.nop(c.alice)), noAuth));
   CHECK(c.refused(c.push(transactor<Accounts>{c.alice, Accounts::service}.setOwner(
                       AuthAny::service)),
                   noAuth));

   REQUIRE(c.t.from(Accounts::service)
               .to<Accounts>()
               .unfreeze(std::vector{c.alice}, std::optional<std::string>{})
               .succeeded());
   CHECK(c.row(c.alice).authService == probeM);
   CHECK(c.ownerOf(c.alice) == probeO);
   CHECK(c.row(c.alice).authSequence == sequence + 2);
   // The owner answers again: an owner-level action is accepted.
   auto trace = c.push(transactor<AuthProbe>{c.alice, probeM}.touch());
   CHECK(c.ok(trace));
   CHECK(asked(trace) == Order{{probeO, true}});
}

TEST_CASE("owner-manager: auth-delg forwards a question at the level it was asked",
          "[owner-manager]")
{
   Chain c;
   // shop is alice's: its manager is auth-delg and it set no owner.
   auto shop = c.t.addAccount("shop");
   REQUIRE(c.ok(c.push(transactor<AuthDelegate>{shop, AuthDelegate::service}.setOwner(c.alice))));
   c.managerOnly(shop, AuthDelegate::service);
   c.slots(c.alice, probeM, probeO);
   const auto delg = AuthDelegate::service;
   auto leave      = transactor<Accounts>{shop, Accounts::service}.setManager(AuthAny::service);

   SECTION("an owner-level action of the delegated account: the owning account's owner alone")
   {
      c.answer(probeM, c.alice, true, true);
      auto trace = c.push(leave);
      CHECK(c.refused(trace, noAuth + "shop -> accounts::setmanager failed"));
      CHECK(askedByAnyone(trace) == Order{{delg, true}, {probeO, true}});

      c.answer(probeM, c.alice, false, false);
      c.answer(probeO, c.alice, false, true);
      trace = c.push(leave);
      CHECK(c.ok(trace));
      CHECK(askedByAnyone(trace) == Order{{delg, true}, {probeO, true}});
   }
   SECTION("a routine action: the owning account's manager")
   {
      c.answer(probeM, c.alice, true, false);
      auto trace = c.push(c.nop(shop));
      CHECK(c.ok(trace));
      CHECK(askedByAnyone(trace) == Order{{delg, false}, {probeM, false}});
   }
   SECTION("a routine action: the owning account's owner after its manager's no")
   {
      c.answer(probeO, c.alice, false, true);
      auto trace = c.push(c.nop(shop));
      CHECK(c.ok(trace));
      CHECK(askedByAnyone(trace) == Order{{delg, false}, {probeM, false}, {probeO, true}});
   }
   SECTION("a routine action neither stands behind: refused")
   {
      auto trace = c.push(c.nop(shop));
      CHECK(c.refused(trace, noAuth + "shop -> nop::nop failed"));
      CHECK(askedByAnyone(trace) == Order{{delg, false}, {probeM, false}, {probeO, true}});
   }
   SECTION("an owning account that set no owner is asked once")
   {
      auto stall = c.t.addAccount("stall");
      REQUIRE(c.ok(c.push(transactor<AuthDelegate>{stall, AuthDelegate::service}.setOwner(c.bob))));
      c.managerOnly(stall, AuthDelegate::service);
      c.managerOnly(c.bob, probeX);
      auto trace = c.push(c.nop(stall));
      CHECK(c.refused(trace, noAuth + "stall -> nop::nop failed"));
      CHECK(askedByAnyone(trace) == Order{{delg, false}, {probeX, false}});
   }
}

// ---------------------------------------------------------------------------
// THE MANAGER DOES NOT REACH AN OWNER-LEVEL ACTION BY ANOTHER ROAD
// (review of gofractally/psibase#2613). In each case alice's manager says
// yes to everything and her owner says no to everything: nothing that is
// the owner's to decide may happen.

namespace
{
   // alice (on auth-any, no owner) under probeM, which says yes to
   // everything, isAuthSys too; then under `owner`, any auth service that
   // accepts her.
   void managerSaysYes(Chain& c, AccountNumber owner, AccountNumber account)
   {
      c.managerOnly(account, probeM);
      c.answer(probeM, account, true, true, true);
      REQUIRE(c.ok(c.push(transactor<Accounts>{account, Accounts::service}.setOwner(owner))));
      REQUIRE(c.ownerOf(account) == owner);
   }
   void managerSaysYes(Chain& c, AccountNumber owner)
   {
      managerSaysYes(c, owner, c.alice);
   }
   // A fourth deployment of the probe: an account with code of its own
   constexpr auto probeY = AccountNumber{"auth-prb-y"};
   const std::string notAuthorized = "runAs: caller is not authorized";

   void findAction(const ActionTrace& trace, const Action& wanted, bool& found)
   {
      if (trace.action.sender == wanted.sender && trace.action.service == wanted.service &&
          trace.action.method == wanted.method && !trace.error)
         found = true;
      for (const auto& inner : trace.innerTraces)
         if (auto* action = std::get_if<ActionTrace>(&inner.inner))
            findAction(*action, wanted, found);
   }
   // Whether the action ran, anywhere in the transaction, without failing
   bool ran(const TransactionTrace& trace, const Action& wanted)
   {
      bool found = false;
      for (const auto& action : trace.actionTraces)
         findAction(action, wanted, found);
      return found;
   }
}  // namespace

TEST_CASE("owner-manager: a wildcard among a runAs's allowed actions does not carry the "
          "manager's authority to an owner-level action",
          "[owner-manager][escalation]")
{
   // (Chosen before the chain is made.)
   auto  which = GENERATE(0, 1, 2, 3, 4);
   Chain c;
   managerSaysYes(c, probeO);
   auto setOwner = transactor<Accounts>{c.alice, Accounts::service}.setOwner(AuthAny::service);
   auto toManager = transactor<AuthProbe>{c.alice, probeM}.touch();
   // The pattern, and an owner-level action of alice it covers
   struct Case
   {
      ServiceMethod pattern;
      Action        covered;
   };
   const Case cases[] = {
       {ServiceMethod{AccountNumber{}, MethodNumber{}}, setOwner},
       {ServiceMethod{Accounts::service, MethodNumber{}}, setOwner},
       {ServiceMethod{AccountNumber{}, MethodNumber{"setOwner"}}, setOwner},
       {ServiceMethod{Transact::service, MethodNumber{}},
        transactor<Transact>{c.alice, Transact::service}.runAs(setOwner,
                                                               std::vector<ServiceMethod>{})},
       {ServiceMethod{probeM, MethodNumber{}}, toManager},
   };
   const auto wildcard = cases[which].pattern;
   const auto covered  = cases[which].covered;
   INFO(wildcard.service.str() << "::" << wildcard.method.str());
   // probeX, running as alice's action, asks to run the covered action as alice.
   auto inner = transactor<AuthProbe>{c.alice, probeX}.runAsUser(covered);

   SECTION("granted by the manager's service")
   {
      auto trace = c.push(transactor<AuthProbe>{c.bob, probeM}.runAsAllowing(
          inner, std::vector<ServiceMethod>{wildcard}));
      CHECK(c.refused(trace, notAuthorized));
      CHECK(!ran(trace, covered));
      CHECK(c.ownerOf(c.alice) == probeO);
   }
   SECTION("granted by another service the manager's isAuthSys stands behind")
   {
      c.t.addService(probeY, "AuthProbe.wasm");
      auto trace = c.push(transactor<AuthProbe>{c.bob, probeY}.runAsAllowing(
          inner, std::vector<ServiceMethod>{wildcard}));
      CHECK(c.refused(trace, notAuthorized));
      CHECK(!ran(trace, covered));
      CHECK(c.ownerOf(c.alice) == probeO);
   }
   SECTION("granted with the owner's authority, it does")
   {
      auto trace = c.push(transactor<AuthProbe>{c.bob, probeO}.runAsAllowing(
          inner, std::vector<ServiceMethod>{wildcard}));
      CHECK(c.ok(trace));
      CHECK(ran(trace, covered));
   }
}

TEST_CASE("owner-manager: a consent of the manager covers no owner-level action when it is "
          "matched; the owner's and the manager's are counted apart",
          "[owner-manager][escalation]")
{
   Chain c;
   managerSaysYes(c, probeO);
   c.t.addService(probeY, "AuthProbe.wasm");
   // The holder of the consents is probeX; the pattern is any action of
   // probeY, which is no slot of alice when the manager consents to it.
   const auto holder  = probeX;
   const auto pattern = std::vector<ServiceMethod>{ServiceMethod{probeY, MethodNumber{}}};
   auto asHolder      = transactor<AuthProbe>{holder, probeO};
   auto script        = [&](std::vector<Action> actions)
   { return transactor<AuthProbe>{c.alice, holder}.script(std::move(actions)); };
   // The owner's service makes probeY alice's manager: from then on an
   // action alice sends to probeY is owner-level.
   auto makeManager = asHolder.runAsUser(
       transactor<Accounts>{c.alice, Accounts::service}.setManager(probeY));
   auto toNewManager = transactor<AuthProbe>{c.alice, probeY}.touch();
   auto runIt        = transactor<Transact>{holder, Transact::service}.runAs(
       toNewManager, std::vector<ServiceMethod>{});
   // Inside the manager's consent, the OWNER consents to the same pattern
   // for the same holder; under it the manager is changed and the action
   // run.
   auto underOwner = asHolder.runAsAllowing(script({makeManager, runIt}), pattern);

   SECTION("while the owner's consent is in force the action runs")
   {
      auto trace = c.push(transactor<AuthProbe>{c.bob, probeM}.runAsAllowing(
          script({underOwner}), pattern));
      CHECK(c.ok(trace));
      CHECK(ran(trace, toNewManager));
   }
   SECTION("once it has ended, the manager's consent alone does not cover it")
   {
      auto trace = c.push(transactor<AuthProbe>{c.bob, probeM}.runAsAllowing(
          script({underOwner, runIt}), pattern));
      CHECK(c.refused(trace, notAuthorized));
   }
}

TEST_CASE("owner-manager: an owner-level action is not authorized through the manager of an "
          "account further along the chain",
          "[owner-manager][escalation]")
{
   Chain c;
   const auto delg = AuthDelegate::service;
   auto       dave = c.t.addAccount("dave");
   // alice's OWNER is auth-delg, and there dave owns her. dave has a
   // manager that stands behind anything and an owner that does not.
   REQUIRE(c.ok(c.push(transactor<AuthDelegate>{c.alice, delg}.setOwner(dave))));
   REQUIRE(c.ok(c.push(transactor<Accounts>{c.alice, Accounts::service}.setOwner(delg))));
   c.managerOnly(c.alice, probeM);
   c.slots(dave, probeX, probeO);
   c.answer(probeX, dave, true, true, true);
   auto setManager = transactor<Accounts>{c.alice, Accounts::service}.setManager(AuthAny::service);
   auto third      = probeY;
   c.t.addService(third, "AuthProbe.wasm");

   SECTION("isAuth says the same of an authorizer, and of a chain two deep")
   {
      // erin owns dave through auth-delg in dave's MANAGER slot; dave's
      // owner is probeO. erin stands behind dave as a manager only.
      auto erin = c.t.addAccount("erin");
      auto isAuth = [&](Action action, AccountNumber authorizer)
      {
         return c.t.from(c.bob)
             .to<Transact>()
             .isAuth(std::vector<AuthTarget>{AuthTarget{
                         action.sender, ServiceMethod{action.service, action.method}}},
                     std::vector<AccountNumber>{authorizer})
             .returnVal();
      };
      // dave himself, as an authorizer, is a manager's word: he set an owner.
      CHECK(!isAuth(setManager, dave));
      c.answer(probeO, dave, false, false, true);
      CHECK(isAuth(setManager, c.bob));
      c.answer(probeO, dave, false, false, false);
      // Two deep: alice's owner names dave; dave's manager names erin.
      // (Both changes of dave are his owner's to make.)
      c.answer(probeX, dave, false, false, false);
      c.answer(probeO, dave, false, true, false);
      REQUIRE(c.ok(c.push(transactor<AuthDelegate>{dave, delg}.setOwner(erin))));
      REQUIRE(c.ok(c.push(transactor<Accounts>{dave, Accounts::service}.setManager(delg))));
      c.answer(probeO, dave, false, false, false);
      CHECK(!isAuth(setManager, erin));
      // A routine action of dave is erin's to stand behind.
      CHECK(isAuth(c.nop(dave), erin));
   }
   SECTION("runAs by another service: dave's manager's isAuthSys is not dave's owner's")
   {
      auto trace = c.push(transactor<AuthProbe>{c.bob, third}.runAsUser(setManager));
      CHECK(c.refused(trace, "runAs: caller is not authorized"));
      CHECK(c.row(c.alice).authService == probeM);
   }
   SECTION("with dave's owner behind it, it is authorized")
   {
      c.answer(probeO, dave, false, false, true);
      CHECK(c.ok(c.push(transactor<AuthProbe>{c.bob, third}.runAsUser(setManager))));
      CHECK(c.row(c.alice).authService == AuthAny::service);
   }
   SECTION("a routine action of alice: her manager, or her owner's chain at the owner's level")
   {
      // alice's manager says no; her owner, auth-delg, names dave; the
      // question keeps the owner's level there: dave's owner decides.
      CHECK(c.refused(c.push(transactor<AuthProbe>{c.bob, third}.runAsUser(c.nop(c.alice))),
                      "runAs: caller is not authorized"));
      c.answer(probeM, c.alice, false, false, true);
      CHECK(c.ok(c.push(transactor<AuthProbe>{c.bob, third}.runAsUser(c.nop(c.alice)))));
   }
}

TEST_CASE("owner-manager: auth-delg has no action that runs an owned account's actions on its "
          "owning account's manager",
          "[owner-manager][escalation]")
{
   Chain c;
   const auto delg = AuthDelegate::service;
   // shop is alice's (manager auth-delg, no owner set). alice's manager
   // says yes to everything, her owner no.
   auto shop = c.t.addAccount("shop");
   REQUIRE(c.ok(c.push(transactor<AuthDelegate>{shop, delg}.setOwner(c.alice))));
   c.managerOnly(shop, delg);
   managerSaysYes(c, probeO);
   auto leave = transactor<Accounts>{shop, Accounts::service}.setManager(AuthAny::service);

   // The same action sent as shop is refused: alice's owner is asked.
   CHECK(c.refused(c.push(leave), noAuth + "shop -> accounts::setmanager failed"));
   // Through actAs, sent by alice with her manager's authority: not done.
   auto trace = c.push(Action{.sender  = c.alice,
                              .service = delg,
                              .method  = MethodNumber{"actAs"},
                              .rawData = psio::to_pssz(std::tuple{shop, std::vector<Action>{leave}})});
   CHECK(trace.error.has_value());
   CHECK(c.row(shop).authService == delg);
}

TEST_CASE("owner-manager: the settings an account has with its owner's service are not the "
          "manager's to change",
          "[owner-manager][escalation]")
{
   Chain c;
   SECTION("auth-delg as the owner: setOwner")
   {
      const auto delg = AuthDelegate::service;
      auto       dave = c.t.addAccount("dave");
      REQUIRE(c.ok(c.push(transactor<AuthDelegate>{c.alice, delg}.setOwner(dave))));
      managerSaysYes(c, delg);
      auto trace = c.push(transactor<AuthDelegate>{c.alice, delg}.setOwner(c.bob));
      CHECK(c.refused(trace, needOwner));
      CHECK(c.t.from(c.bob).to<AuthDelegate>().getOwner(c.alice).returnVal() == dave);
   }
   SECTION("auth-sig as the owner: setKeys and setActive")
   {
      using AuthSig::KeySpec;
      const auto sig = AuthSig::AuthSig::service;
      auto       pem = [](const char* text)
      { return AuthSig::SubjectPublicKeyInfo{AuthSig::parseSubjectPublicKeyInfo(text)}; };
      auto first  = pem("-----BEGIN PUBLIC KEY-----\n"
                        "MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAEWdALpn+cGuD1klsSRXTdapYlG5mu\n"
                        "WgoALofZYufL838GRUo43UuoGzxu/mW5T6r9Ix4/qc4gH2B+Zc6VYw/pKQ==\n"
                        "-----END PUBLIC KEY-----\n");
      auto second = pem("-----BEGIN PUBLIC KEY-----\n"
                        "MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAExtVsZWuId7SuB39cMGoVAWOkjico\n"
                        "t6ne34IipvVoU332AKIgAa7X25uavFet/GJiOu+3jgTufoZwfyDwSs7LNg==\n"
                        "-----END PUBLIC KEY-----\n");
      REQUIRE(c.ok(c.push(transactor<AuthSig::AuthSig>{c.alice, sig}.setKeys(
          KeySpec::of(first), KeySpec::of(first)))));
      const auto before = c.t.from(c.bob).to<AuthSig::AuthSig>().getRecord(c.alice).returnVal();
      managerSaysYes(c, sig);
      CHECK(c.refused(c.push(transactor<AuthSig::AuthSig>{c.alice, sig}.setKeys(
                          KeySpec::of(second), KeySpec::of(second))),
                      needOwner));
      CHECK(c.refused(
          c.push(transactor<AuthSig::AuthSig>{c.alice, sig}.setActive(KeySpec::of(second))),
          needOwner));
      // Every other action that changes the record
      auto as = transactor<AuthSig::AuthSig>{c.alice, sig};
      for (auto action :
           {as.requestOwnerChange(KeySpec::of(second), KeySpec::of(second)),
            as.requestPartnerChange(std::optional<AccountNumber>{c.bob}),
            as.requestDelays(2 * 86400, 14 * 86400), as.pause(), as.freeze(),
            as.proposeRecovery(KeySpec::of(second), KeySpec::of(second))})
      {
         INFO(action.method.str());
         CHECK(c.refused(c.push(action), needOwner));
      }
      const auto after = c.t.from(c.bob).to<AuthSig::AuthSig>().getRecord(c.alice).returnVal();
      CHECK(psio::to_pssz(after) == psio::to_pssz(before));
   }
}

namespace
{
   // A frozen account's row as it was written before the owner was kept:
   // two names.
   struct FrozenBefore
   {
      AccountNumber account;
      AccountNumber authService;
   };
   PSIO_REFLECT(FrozenBefore, account, authService)
}  // namespace

TEST_CASE("owner-manager: a frozen account's row is the two names it always was; its owner is "
          "kept in a row of its own",
          "[owner-manager][escalation]")
{
   auto old = psio::to_pssz(FrozenBefore{AccountNumber{"alice"}, AuthAny::service});
   // As a table reads its own rows (the trusted decode)
   auto row = psio::from_pssz<FrozenAccount>(psio::trusted{old});
   CHECK(row.account == AccountNumber{"alice"});
   CHECK(row.authService == AuthAny::service);
   CHECK(psio::to_pssz(row) == old);

   // The owner of a frozen account is in a row of its own, only where the
   // account had one; unfreeze puts it back and removes that row.
   Chain c;
   auto  frozenOwner = [&](AccountNumber account)
   {
      auto key = psibase::tablePrefix(Accounts::service, 4);
      key.push_back(0);
      psio::to_key(std::tuple{account}, key);
      return c.t.kvGetRaw(DbId::service, key).has_value();
   };
   c.slots(c.alice, probeM, probeO);
   auto carol  = c.t.addAccount("carol");
   auto freeze = [&](bool on)
   {
      auto accounts = c.t.from(Accounts::service).to<Accounts>();
      auto both     = std::vector{c.alice, carol};
      if (on)
         REQUIRE(accounts.freeze(both, std::optional<std::string>{}).succeeded());
      else
         REQUIRE(accounts.unfreeze(both, std::optional<std::string>{}).succeeded());
   };
   freeze(true);
   CHECK(frozenOwner(c.alice));
   CHECK(!frozenOwner(carol));
   CHECK(!c.hasOwnerRow(c.alice));
   freeze(false);
   CHECK(!frozenOwner(c.alice));
   CHECK(c.ownerOf(c.alice) == probeO);
   CHECK(!c.hasOwnerRow(carol));
   CHECK(c.row(carol).authService == AuthAny::service);
}

TEST_CASE("owner-manager: a staged transaction its sender's manager stands behind does not run "
          "an owner-level action",
          "[owner-manager][escalation]")
{
   Chain c;
   managerSaysYes(c, probeO);
   auto setOwner = transactor<Accounts>{c.alice, Accounts::service}.setOwner(AuthAny::service);

   SECTION("an owner-level action")
   {
      // Proposed by alice herself, with her manager's authority: she is
      // its first accepter, and her manager's isAuthSys says yes.
      auto trace = c.push(transactor<StagedTxService>{c.alice, StagedTxService::service}.propose(
          std::vector<Action>{setOwner}, true));
      CHECK(!ran(trace, setOwner));
      CHECK(c.ownerOf(c.alice) == probeO);
   }
   SECTION("a guarded settings action runs under the authority the accepters reached")
   {
      auto stage = [&](AccountNumber account)
      {
         return c.push(transactor<StagedTxService>{account, StagedTxService::service}.propose(
             std::vector<Action>{transactor<AuthProbe>{account, probeX}.settings()}, true));
      };
      // alice set an owner: her manager's word is not her owner's.
      CHECK(c.refused(stage(c.alice), needOwner));
      // carol set none: her manager is her owner.
      auto carol = c.t.addAccount("carol");
      c.managerOnly(carol, probeM);
      c.answer(probeM, carol, true, true, true);
      auto trace = stage(carol);
      CHECK(c.ok(trace));
      CHECK(ran(trace, transactor<AuthProbe>{carol, probeX}.settings()));
   }
   SECTION("a routine action runs")
   {
      auto touch = transactor<AuthProbe>{c.alice, probeX}.touch();
      auto trace = c.push(transactor<StagedTxService>{c.alice, StagedTxService::service}.propose(
          std::vector<Action>{touch}, true));
      CHECK(c.ok(trace));
      CHECK(ran(trace, touch));
   }
}

TEST_CASE("owner-manager: the producers stand behind an owner-level action as owners",
          "[owner-manager][escalation]")
{
   Chain c;
   // The account the producers' quorum speaks for: its auth service is
   // the producers service, which asks each producer.
   const auto prods = Producers::producerAccountWeak;
   const auto prod  = AccountNumber{"firstprod"};
   REQUIRE(c.row(prods).authService == Producers::service);
   // The one producer's manager says yes to anything (auth-any, as the
   // test chain boots it); its owner says no.
   REQUIRE(c.row(prod).authService == AuthAny::service);
   REQUIRE(c.ok(c.push(transactor<Accounts>{prod, Accounts::service}.setOwner(probeO))));
   auto setOwner = transactor<Accounts>{prods, Accounts::service}.setOwner(AuthAny::service);

   // A routine action of the quorum's account: the producer's manager is
   // enough.
   auto trace = c.push(c.nop(prods));
   CHECK(c.ok(trace));
   CHECK(askedByAnyone(trace) == Order{{Producers::service, false}, {AuthAny::service, false}});
   // An owner-level action of it: the producer's owner is asked.
   trace = c.push(setOwner);
   CHECK(c.refused(trace, noAuth));
   CHECK(askedByAnyone(trace) == Order{{Producers::service, true}, {probeO, true}});
   CHECK(!c.hasOwnerRow(prods));
   c.answer(probeO, prod, false, true);
   CHECK(c.ok(c.push(setOwner)));
   CHECK(c.ownerOf(prods) == AuthAny::service);
}

// ---------------------------------------------------------------------------
// THE ACCOUNT'S OWN CODE (second read of gofractally/psibase#2613). "The
// sender is X" is X's word, and X's code speaks it: the code is the
// owner's to set, and the code's word alone changes no slot.

TEST_CASE("owner-manager: an account's code is its owner's to set", "[owner-manager][escalation]")
{
   Chain c;
   managerSaysYes(c, probeO);
   auto setcode = transactor<SetCode>{c.alice, SetCode::service};
   for (auto action :
        {setcode.setCode(c.alice, 0, 0, std::vector<char>{}),
         setcode.authCode(c.alice, Checksum256{1}, 0, 0),
         setcode.stageCode(c.alice, 1, 0, 0, std::vector<char>{}),
         setcode.setCodeStaged(c.bob, 1, 0, 0, Checksum256{})})
   {
      INFO(action.method.str());
      auto trace = c.push(action);
      CHECK(c.refused(trace, noAuth + "alice -> setcode::"));
      CHECK(asked(trace) == Order{{probeO, true}});
   }
   // With her owner's authority the code is set.
   c.answer(probeO, c.alice, false, true);
   auto trace = c.push(setcode.setCode(c.alice, 0, 0, std::vector<char>{}));
   CHECK(c.ok(trace));
   CHECK(asked(trace) == Order{{probeO, true}});
}

TEST_CASE("owner-manager: what an account's code sends as the account changes neither slot",
          "[owner-manager][escalation]")
{
   Chain c;
   c.t.addService(probeY, "AuthProbe.wasm");
   // probeY is an account with code, under a manager and another owner.
   managerSaysYes(c, probeO, probeY);
   const std::string needOwnerOfY =
       "this action needs the authority of the owner of " + probeY.str();
   auto accounts = transactor<Accounts>{probeY, Accounts::service};
   auto script   = [&](std::vector<Action> actions)
   { return c.push(transactor<AuthProbe>{c.bob, probeY}.script(std::move(actions))); };
   auto viaRunAs = [&](Action action)
   {
      return transactor<Transact>{probeY, Transact::service}.runAs(action,
                                                                   std::vector<ServiceMethod>{});
   };

   SECTION("accounts::setOwner and setManager, called by the code")
   {
      CHECK(c.refused(script({accounts.setOwner(AuthAny::service)}), needOwnerOfY));
      CHECK(c.refused(script({accounts.setManager(AuthAny::service)}), needOwnerOfY));
      CHECK(c.ownerOf(probeY) == probeO);
      CHECK(c.row(probeY).authService == probeM);
   }
   SECTION("the same through runAs, requested by the code for its own account")
   {
      CHECK(c.refused(script({viaRunAs(accounts.setOwner(AuthAny::service))}), needOwnerOfY));
      CHECK(c.refused(script({viaRunAs(accounts.setManager(AuthAny::service))}), needOwnerOfY));
      CHECK(c.ownerOf(probeY) == probeO);
      CHECK(c.row(probeY).authService == probeM);
   }
   SECTION("a frozen account's code does not unfreeze it")
   {
      REQUIRE(c.t.from(Accounts::service)
                  .to<Accounts>()
                  .freeze(std::vector{probeY}, std::optional<std::string>{})
                  .succeeded());
      CHECK(c.refused(script({accounts.setManager(AuthAny::service)}), needOwnerOfY));
      CHECK(c.refused(script({viaRunAs(accounts.setManager(AuthAny::service))}), needOwnerOfY));
      CHECK(c.row(probeY).authService == AuthNone::service);
      CHECK(!c.hasOwnerRow(probeY));
   }
   SECTION("under its owner's authority the account changes them")
   {
      c.answer(probeM, probeY, false, false);
      c.answer(probeO, probeY, false, true);
      CHECK(c.ok(c.push(accounts.setManager(AuthAny::service))));
      CHECK(c.row(probeY).authService == AuthAny::service);
   }
}

TEST_CASE("owner-manager: a sub-account is its primary account's owner's",
          "[owner-manager][escalation]")
{
   Chain c;
   auto sub = AccountNumber{"alice+1"};
   REQUIRE(c.ok(c.push(transactor<Accounts>{c.alice, Accounts::service}.newAccount(
       sub, AuthNone::service, NewAccountMode::requireNew))));
   managerSaysYes(c, probeO);
   auto take = transactor<Transact>{c.alice, Transact::service}.runAs(
       transactor<Accounts>{sub, Accounts::service}.setManager(AuthAny::service),
       std::vector<ServiceMethod>{});

   // With the primary account's manager's authority: refused.
   auto trace = c.push(take);
   CHECK(c.refused(trace, noAuth + "alice -> transact::runas failed"));
   CHECK(asked(trace) == Order{{probeO, true}});
   CHECK(c.row(sub).authService == AuthNone::service);
   // With its owner's: the sub-account's manager is set.
   c.answer(probeO, c.alice, false, true);
   CHECK(c.ok(c.push(take)));
   CHECK(c.row(sub).authService == AuthAny::service);
}

TEST_CASE("owner-manager: while an action's authority is being checked nobody is its owner",
          "[owner-manager][escalation]")
{
   Chain c;
   // probeM is alice's one authority and says yes to everything; asked
   // about its own `settings` it answers instead what the transaction
   // service says to authorizedAsOwner(alice) at that moment.
   c.managerOnly(c.alice, probeM);
   c.answer(probeM, c.alice, true, true, true);
   REQUIRE(c.ok(c.push(transactor<AuthProbe>{c.bob, probeM}.setEcho(c.alice))));
   auto touch    = transactor<AuthProbe>{c.alice, probeM}.touch();
   auto settings = transactor<AuthProbe>{c.alice, probeM}.settings();
   const auto refusal = noAuth + "alice -> auth-prb-m::settings failed";

   // (Another action of the same service is approved: the probe answers.)
   REQUIRE(c.ok(c.push(touch)));

   SECTION("the first action of a transaction")
   {
      CHECK(c.refused(c.push(settings), refusal));
   }
   SECTION("an action after one that ran under the owner's authority")
   {
      // `touch`, sent to the manager, is approved and runs as the owner's.
      // The authority it ran under is over when `settings` is asked about.
      c.t.startBlock();
      auto trace = c.t.pushTransaction(c.t.makeTransaction({touch, settings}));
      CHECK(c.refused(trace, refusal));
      CHECK(ran(trace, touch));
   }
}

TEST_CASE("owner-manager: an account's code, whoever sent the running action, is not the "
          "account's owner",
          "[owner-manager][escalation]")
{
   Chain c;
   c.t.addService(probeY, "AuthProbe.wasm");
   // probeY has code and ONE authority, which says yes to everything: its
   // manager is its owner.
   c.managerOnly(probeY, probeM);
   c.answer(probeM, probeY, true, true, true);
   const std::string needOwnerOfY =
       "this action needs the authority of the owner of " + probeY.str();
   auto setOwner = transactor<Accounts>{probeY, Accounts::service}.setOwner(AuthAny::service);
   auto viaRunAs = transactor<Transact>{probeY, Transact::service}.runAs(
       setOwner, std::vector<ServiceMethod>{});
   // The running action is one probeY SENT, to itself, approved by its
   // manager as a routine action; its code then sends setOwner.
   auto bySelf = [&](Action inner)
   { return c.push(transactor<AuthProbe>{probeY, probeY}.script(std::vector<Action>{inner})); };

   SECTION("directly")
   {
      CHECK(c.refused(bySelf(setOwner), needOwnerOfY));
      CHECK(!c.hasOwnerRow(probeY));
   }
   SECTION("through a runAs it requests for itself")
   {
      CHECK(c.refused(bySelf(viaRunAs), needOwnerOfY));
      CHECK(!c.hasOwnerRow(probeY));
   }
   SECTION("the account's own runAs, sent as a transaction's action, is its owner's")
   {
      auto trace = c.push(viaRunAs);
      CHECK(c.ok(trace));
      CHECK(asked(trace) == Order{{probeM, true}});
      CHECK(c.ownerOf(probeY) == AuthAny::service);
   }
}

TEST_CASE("owner-manager: a primary account's code stands as the owner of its sub-accounts; "
          "nobody else's does",
          "[owner-manager][escalation]")
{
   Chain c;
   // A probe with a short name, so that it has a sub-account.
   auto primary = AccountNumber{"prb-p"};
   auto sub     = AccountNumber{"prb-p+1"};
   c.t.addService(primary, "AuthProbe.wasm");
   REQUIRE(c.ok(c.push(transactor<Accounts>{primary, Accounts::service}.newAccount(
       sub, AuthNone::service, NewAccountMode::requireNew))));
   auto take = [&](AccountNumber requester)
   {
      return transactor<Transact>{requester, Transact::service}.runAs(
          transactor<Accounts>{sub, Accounts::service}.setManager(AuthAny::service),
          std::vector<ServiceMethod>{});
   };
   // Another service's code: refused.
   CHECK(c.refused(c.push(transactor<AuthProbe>{c.bob, probeX}.script(
                       std::vector<Action>{take(probeX)})),
                   notAuthorized));
   CHECK(c.row(sub).authService == AuthNone::service);
   // The primary's code, in an action anybody sent: the sub-account is its.
   CHECK(c.ok(c.push(
       transactor<AuthProbe>{c.bob, primary}.script(std::vector<Action>{take(primary)}))));
   CHECK(c.row(sub).authService == AuthAny::service);
}

TEST_CASE("owner-manager: runAsAuthorized is a privileged service's to call",
          "[owner-manager][escalation]")
{
   Chain c;
   auto call = transactor<Transact>{probeX, Transact::service}.runAsAuthorized(
       c.nop(c.alice), std::vector<AccountNumber>{c.alice});
   auto trace = c.push(transactor<AuthProbe>{c.bob, probeX}.script(std::vector<Action>{call}));
   CHECK(c.refused(trace, "operation requires a privileged service"));
   CHECK(!ran(trace, c.nop(c.alice)));
}
