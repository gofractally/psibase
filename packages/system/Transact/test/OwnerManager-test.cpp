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
