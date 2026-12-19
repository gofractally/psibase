// The owner of an account (gofractally/psibase#2593): an account has one
// auth service, its manager, which does everything as the account except
// change its owner where one is set. The owner is the account that holds
// the ownership; it acts as itself: it hands the ownership on, and it
// replaces the account's manager.
//
// The accounts here are on auth-any: "sent as X" is "X's manager said yes".
// So an action sent as the account is its manager's (and its own code's:
// the rule is on the sender).

#include <catch2/catch_all.hpp>
#include <psibase/DefaultTestChain.hpp>
#include <psibase/UiEvent.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/AuthAny.hpp>
#include <services/system/AuthNone.hpp>
#include <services/system/SetCode.hpp>
#include <services/system/Transact.hpp>
#include <services/user/Nop.hpp>

#include "OwnerProbe.hpp"

using namespace psibase;
using namespace SystemService;
using namespace UserService;

namespace
{
   struct Chain
   {
      DefaultTestChain t;
      AccountNumber    alice = t.addAccount("alice");
      AccountNumber    bob   = t.addAccount("bob");
      AccountNumber    carol = t.addAccount("carol");

      // (A new block each time: the same action is sent more than once.)
      auto as(AccountNumber sender)
      {
         t.startBlock();
         return t.from(sender).to<Accounts>();
      }
      std::optional<AccountNumber> ownerOf(AccountNumber account)
      {
         return t.from(carol).to<Accounts>().getOwner(account).returnVal();
      }
      std::optional<AccountNumber> offerOf(AccountNumber account)
      {
         return t.from(carol).to<Accounts>().getOwnerOffer(account).returnVal();
      }
      Account row(AccountNumber account)
      {
         return t.from(carol).to<Accounts>().getAccount(account).returnVal().value();
      }
      // bob holds alice's ownership
      void bobOwnsAlice()
      {
         REQUIRE(as(alice).offerOwner(alice, bob).succeeded());
         REQUIRE(as(bob).acceptOwner(alice).succeeded());
         REQUIRE(ownerOf(alice) == bob);
      }
   };
   const std::string onlyOwner = "only the owner of alice changes its owner";
}  // namespace

TEST_CASE("ownership: an account with no owner names its first owner, and it takes effect on "
          "accept",
          "[ownership]")
{
   Chain c;
   CHECK(!c.ownerOf(c.alice));
   // Nobody else offers it.
   CHECK(c.as(c.bob).offerOwner(c.alice, c.bob).failed(onlyOwner));
   CHECK(c.as(c.alice).offerOwner(c.alice, AccountNumber{"nobodyhere"}).failed("does not exist"));

   REQUIRE(c.as(c.alice).offerOwner(c.alice, c.bob).succeeded());
   CHECK(c.offerOf(c.alice) == c.bob);
   // An offer changes nothing.
   CHECK(!c.ownerOf(c.alice));
   CHECK(c.as(c.bob).setManagerOf(c.alice, AuthNone::service).failed("only the owner of alice"));

   SECTION("only the account it was offered to accepts")
   {
      CHECK(c.as(c.carol).acceptOwner(c.alice).failed("is not on offer to carol"));
      CHECK(c.as(c.alice).acceptOwner(c.alice).failed("is not on offer to alice"));
      REQUIRE(c.as(c.bob).acceptOwner(c.alice).succeeded());
      CHECK(c.ownerOf(c.alice) == c.bob);
      CHECK(!c.offerOf(c.alice));
      // Once, not again
      CHECK(c.as(c.bob).acceptOwner(c.alice).failed("is not on offer"));
   }
   SECTION("declined: nothing changed")
   {
      CHECK(c.as(c.carol).declineOwner(c.alice).failed("is not on offer to carol"));
      REQUIRE(c.as(c.bob).declineOwner(c.alice).succeeded());
      CHECK(!c.offerOf(c.alice));
      CHECK(c.as(c.bob).acceptOwner(c.alice).failed("is not on offer"));
      CHECK(!c.ownerOf(c.alice));
   }
   SECTION("withdrawn: nothing changed")
   {
      CHECK(c.as(c.bob).withdrawOffer(c.alice).failed(onlyOwner));
      REQUIRE(c.as(c.alice).withdrawOffer(c.alice).succeeded());
      CHECK(c.as(c.bob).acceptOwner(c.alice).failed("is not on offer"));
      CHECK(!c.ownerOf(c.alice));
   }
   SECTION("a later offer replaces the one that stood")
   {
      REQUIRE(c.as(c.alice).offerOwner(c.alice, c.carol).succeeded());
      CHECK(c.as(c.bob).acceptOwner(c.alice).failed("is not on offer to bob"));
      REQUIRE(c.as(c.carol).acceptOwner(c.alice).succeeded());
      CHECK(c.ownerOf(c.alice) == c.carol);
   }
}

TEST_CASE("ownership: where an owner is set the manager does everything but change the owner",
          "[ownership]")
{
   Chain c;
   c.bobOwnsAlice();

   // The one thing it cannot do, sent as the account by its manager or by
   // its own code alike:
   CHECK(c.as(c.alice).offerOwner(c.alice, c.carol).failed(onlyOwner));
   CHECK(c.as(c.alice).offerOwner(c.alice, c.alice).failed(onlyOwner));
   CHECK(c.as(c.alice).withdrawOffer(c.alice).failed(onlyOwner));
   CHECK(c.as(c.alice).setManagerOf(c.alice, AuthAny::service).failed("only the owner of alice"));
   CHECK(c.ownerOf(c.alice) == c.bob);

   // Everything else is the manager's, as before: its code, runAs, its
   // own auth service.
   c.t.startBlock();
   CHECK(c.t.from(c.alice).to<SetCode>().setCode(c.alice, 0, 0, std::vector<char>{}).succeeded());
   c.t.startBlock();
   CHECK(c.t.from(c.alice)
             .to<Transact>()
             .runAs(transactor<Nop>{c.alice, Nop::service}.nop(), std::vector<ServiceMethod>{})
             .succeeded());
   const auto sequence = c.row(c.alice).authSequence;
   CHECK(c.as(c.alice).setAuthServ(AuthAny::service).succeeded());
   CHECK(c.row(c.alice).authSequence == sequence + 1);
   // And none of it moved the owner.
   CHECK(c.ownerOf(c.alice) == c.bob);
}

TEST_CASE("ownership: the owner replaces the manager and hands the ownership on, as itself",
          "[ownership]")
{
   Chain c;
   c.bobOwnsAlice();

   SECTION("it replaces the manager; nobody else does that for the account")
   {
      CHECK(c.as(c.carol).setManagerOf(c.alice, AuthNone::service).failed("only the owner of alice"));
      const auto sequence = c.row(c.alice).authSequence;
      REQUIRE(c.as(c.bob).setManagerOf(c.alice, AuthNone::service).succeeded());
      CHECK(c.row(c.alice).authService == AuthNone::service);
      CHECK(c.row(c.alice).authSequence == sequence + 1);
      // alice's old manager is out: nothing is sent as alice now.
      c.t.startBlock();
      CHECK(c.t.from(c.alice).to<Nop>().nop().failed("Authorization for"));
      // The owner puts a manager back and the account acts again.
      REQUIRE(c.as(c.bob).setManagerOf(c.alice, AuthAny::service).succeeded());
      c.t.startBlock();
      CHECK(c.t.from(c.alice).to<Nop>().nop().succeeded());
      // A service that does not take the account is not made its manager.
      CHECK(!c.as(c.bob).setManagerOf(c.alice, c.carol).succeeded());
      CHECK(c.row(c.alice).authService == AuthAny::service);
   }
   SECTION("it hands the ownership on; the move needs the receiver's accept")
   {
      REQUIRE(c.as(c.bob).offerOwner(c.alice, c.carol).succeeded());
      // Until carol accepts, bob is the owner and carol is not.
      CHECK(c.ownerOf(c.alice) == c.bob);
      CHECK(c.as(c.carol).setManagerOf(c.alice, AuthNone::service).failed("only the owner of alice"));
      REQUIRE(c.as(c.carol).acceptOwner(c.alice).succeeded());
      CHECK(c.ownerOf(c.alice) == c.carol);
      // bob has nothing of alice any more.
      CHECK(c.as(c.bob).setManagerOf(c.alice, AuthNone::service).failed("only the owner of alice"));
      CHECK(c.as(c.bob).offerOwner(c.alice, c.bob).failed(onlyOwner));
      CHECK(c.as(c.carol).setManagerOf(c.alice, AuthAny::service).succeeded());
   }
   SECTION("it gives the ownership back to the account, which then has no owner")
   {
      REQUIRE(c.as(c.bob).offerOwner(c.alice, c.alice).succeeded());
      CHECK(c.ownerOf(c.alice) == c.bob);
      REQUIRE(c.as(c.alice).acceptOwner(c.alice).succeeded());
      CHECK(!c.ownerOf(c.alice));
      CHECK(c.as(c.bob).setManagerOf(c.alice, AuthNone::service).failed("only the owner of alice"));
      // Its manager names an owner again.
      CHECK(c.as(c.alice).offerOwner(c.alice, c.carol).succeeded());
   }
   SECTION("a frozen account's manager is not replaced")
   {
      c.t.startBlock();
      REQUIRE(c.t.from(Accounts::service)
                  .to<Accounts>()
                  .freeze(std::vector{c.alice}, std::optional<std::string>{})
                  .succeeded());
      CHECK(c.as(c.bob).setManagerOf(c.alice, AuthAny::service).failed("is frozen"));
      CHECK(c.row(c.alice).authService == AuthNone::service);
      // The ownership itself is the owner's to hand on all the same.
      CHECK(c.as(c.bob).offerOwner(c.alice, c.carol).succeeded());
   }
}

TEST_CASE("ownership: the code of an account does not change its owner", "[ownership]")
{
   Chain c;
   c.t.startBlock();
   auto probe = c.t.addService(OwnerProbe::service, "OwnerProbe.wasm");
   auto code  = [&]
   {
      c.t.startBlock();
      return c.t.from(c.carol).to<OwnerProbe>();
   };
   REQUIRE(c.as(probe).offerOwner(probe, c.bob).succeeded());
   REQUIRE(c.as(c.bob).acceptOwner(probe).succeeded());
   REQUIRE(c.as(c.bob).offerOwner(probe, c.carol).succeeded());

   CHECK(code().offer(c.carol).failed("only the owner of ownerprobe changes its owner"));
   CHECK(code().offer(probe).failed("only the owner of ownerprobe changes its owner"));
   CHECK(code().withdraw().failed("only the owner of ownerprobe changes its owner"));
   CHECK(code().replace(AuthNone::service).failed("only the owner of ownerprobe"));
   CHECK(c.ownerOf(probe) == c.bob);
   CHECK(c.offerOf(probe) == c.carol);
   // What the manager does, the code does: its own auth service.
   CHECK(code().ownAuth(AuthAny::service).succeeded());
   CHECK(c.ownerOf(probe) == c.bob);
}

TEST_CASE("ownership: an offer and a move are told to the account, the owner and the receiver",
          "[ownership]")
{
   Chain c;
   c.bobOwnsAlice();
   c.t.startBlock();
   c.t.takeEvents();

   // What Accounts told the pages, by event, with who may read each
   struct Told
   {
      std::uint64_t              bit;
      std::vector<AccountNumber> readers;
      std::vector<char>          data;
   };
   auto told = [&]
   {
      c.t.startBlock();
      std::vector<Told> result;
      for (const auto& e : c.t.takeEvents())
      {
         if (e.service != Accounts::service || static_cast<EventKind>(e.kind) != EventKind::ui)
            continue;
         auto event = psio::from_pssz<UiEvent>(e.event);
         auto body  = event.body.decode();
         auto readers = std::get_if<EventReaders>(&event.audience);
         REQUIRE(readers);
         result.push_back(Told{body.type & eventTypeBits, readers->accounts,
                               std::vector<char>(body.data.begin(), body.data.end())});
      }
      return result;
   };

   REQUIRE(c.as(c.bob).offerOwner(c.alice, c.carol).succeeded());
   auto offered = told();
   REQUIRE(offered.size() == 1);
   CHECK(offered[0].bit == OwnerOffered::eventBit);
   CHECK(offered[0].readers == std::vector{c.alice, c.bob, c.carol});
   auto offer = psio::from_pssz<OwnerOffered>(offered[0].data);
   CHECK(offer.account == c.alice);
   CHECK(offer.holder == c.bob);
   CHECK(offer.to == c.carol);

   REQUIRE(c.as(c.carol).acceptOwner(c.alice).succeeded());
   auto moved = told();
   REQUIRE(moved.size() == 1);
   CHECK(moved[0].bit == OwnerSet::eventBit);
   CHECK(moved[0].readers == std::vector{c.alice, c.bob, c.carol});
   auto set = psio::from_pssz<OwnerSet>(moved[0].data);
   CHECK(set.account == c.alice);
   CHECK(set.previous == c.bob);
   CHECK(set.holder == c.carol);

   // Given back to the account: each reader is named once.
   REQUIRE(c.as(c.carol).offerOwner(c.alice, c.alice).succeeded());
   auto back = told();
   REQUIRE(back.size() == 1);
   CHECK(back[0].readers == std::vector{c.alice, c.carol});
   // A refused offer and a declined one tell nobody.
   CHECK(c.as(c.bob).offerOwner(c.alice, c.bob).failed(onlyOwner));
   REQUIRE(c.as(c.alice).declineOwner(c.alice).succeeded());
   CHECK(told().empty());
}

TEST_CASE("ownership: the account's row is as it was", "[ownership]")
{
   Chain c;
   auto raw = [&](AccountNumber account)
   {
      auto key = psibase::tablePrefix(Accounts::service, 1);
      key.push_back(0);
      psio::to_key(std::tuple{account}, key);
      return c.t.kvGetRaw(DbId::service, key).value();
   };
   const auto before = raw(c.alice);
   c.bobOwnsAlice();
   // Two names, authSequence, the transaction sequence, and the one byte a
   // packed record of this shape begins with: the owner is not in it.
   CHECK(raw(c.alice).size() == 1 + 8 + 8 + 8 + 4);
   CHECK(raw(c.alice) == before);
}

// ---- Found reading 5cdfc99bc9 as an attacker (PR 2695). By reading: the
// two cases below are compiled and NOT run. Each check marked RED is
// expected to fail at 5cdfc99bc9. What "should" happen in them is the
// reader's expectation: nobody has ruled on it.

// An offer has no end of its own: only accept, decline, withdraw and a
// later offer remove it. So whoever could send offerOwner as the account
// ONCE (a key that was replaced since, a manager that was replaced since)
// leaves an offer its receiver takes later; and the ownership is the
// account, for good: the owner replaces the manager and the manager never
// changes the owner. (What a staged acceptance does when the keys that
// gave it are replaced, gofractally/psibase#2671: it ends; staged-tx keeps
// the account's authSequence with the response.)
TEST_CASE("ownership: an offer the account made ends when its manager is replaced", "[ownership]")
{
   Chain c;
   // alice's manager of the day offers her ownership to carol...
   REQUIRE(c.as(c.alice).offerOwner(c.alice, c.carol).succeeded());
   // ...and is replaced: her auth service is set anew (a change of her
   // keys under one auth service raises the same sequence).
   const auto sequence = c.row(c.alice).authSequence;
   REQUIRE(c.as(c.alice).setAuthServ(AuthAny::service).succeeded());
   REQUIRE(c.row(c.alice).authSequence == sequence + 1);

   // The offer of the manager that is gone is not taken.
   CHECK(!c.as(c.carol).acceptOwner(c.alice).succeeded());  // RED
   CHECK(!c.ownerOf(c.alice));                              // RED
}

// accounts::freeze stops an account from sending. It does not stop an
// ownership on its way: acceptOwner looks at the offer and at nothing
// else. The offer cannot be taken back either (whoever made it sends
// nothing now), and when the account is unfrozen its saved manager is put
// back under an owner that was not there before.
TEST_CASE("ownership: an offer is not taken while its account or its giver is frozen",
          "[ownership]")
{
   Chain c;
   auto  freeze = [&](AccountNumber account)
   {
      c.t.startBlock();
      REQUIRE(c.t.from(Accounts::service)
                  .to<Accounts>()
                  .freeze(std::vector{account}, std::optional<std::string>{})
                  .succeeded());
   };

   SECTION("the account, with no owner, made the offer and was frozen")
   {
      REQUIRE(c.as(c.alice).offerOwner(c.alice, c.carol).succeeded());
      freeze(c.alice);
      CHECK(!c.as(c.carol).acceptOwner(c.alice).succeeded());  // RED
      CHECK(!c.ownerOf(c.alice));                              // RED
   }
   SECTION("the owner made the offer and was frozen")
   {
      c.bobOwnsAlice();
      REQUIRE(c.as(c.bob).offerOwner(c.alice, c.carol).succeeded());
      freeze(c.bob);
      CHECK(!c.as(c.carol).acceptOwner(c.alice).succeeded());  // RED
      CHECK(c.ownerOf(c.alice) == c.bob);                      // RED
   }
}

// The same for an offer its owner made: it is the owner's of the day it
// was made. The owner's auth service is set anew (its keys were replaced):
// the offer is void, whoever it was to, until the owner makes it again.
TEST_CASE("ownership: an offer the owner made ends when the owner's manager is replaced",
          "[ownership]")
{
   Chain c;
   c.bobOwnsAlice();
   REQUIRE(c.as(c.bob).offerOwner(c.alice, c.carol).succeeded());
   REQUIRE(c.as(c.bob).setAuthServ(AuthAny::service).succeeded());

   CHECK(c.as(c.carol).acceptOwner(c.alice).failed("is void"));
   CHECK(c.ownerOf(c.alice) == c.bob);
   // A void offer is still there to be declined, withdrawn or replaced.
   CHECK(c.offerOf(c.alice) == c.carol);
   // Made again by the owner as it is now, it is taken.
   REQUIRE(c.as(c.bob).offerOwner(c.alice, c.carol).succeeded());
   CHECK(c.as(c.carol).acceptOwner(c.alice).succeeded());
   CHECK(c.ownerOf(c.alice) == c.carol);
}

// An offer made for an account whose ownership has moved since is nobody's.
// (One offer stands per account and a move removes it, so this is a guard
// and not a road: the offer's giver is compared with the owner at accept.)

// A frozen account's ownership does not move, whoever gave the offer: its
// live owner may offer it, and the offer is taken once the account is
// unfrozen. So an unfrozen account's manager comes back under the owner it
// had.
TEST_CASE("ownership: the ownership of a frozen account moves when it is unfrozen",
          "[ownership]")
{
   Chain c;
   c.bobOwnsAlice();
   auto frozen = [&](bool on)
   {
      c.t.startBlock();
      auto accounts = c.t.from(Accounts::service).to<Accounts>();
      if (on)
         REQUIRE(accounts.freeze(std::vector{c.alice}, std::optional<std::string>{}).succeeded());
      else
         REQUIRE(accounts.unfreeze(std::vector{c.alice}, std::optional<std::string>{}).succeeded());
   };
   SECTION("offered before the freeze")
   {
      REQUIRE(c.as(c.bob).offerOwner(c.alice, c.carol).succeeded());
      frozen(true);
   }
   SECTION("offered during the freeze")
   {
      frozen(true);
      REQUIRE(c.as(c.bob).offerOwner(c.alice, c.carol).succeeded());
   }
   CHECK(c.as(c.carol).acceptOwner(c.alice).failed("account alice is frozen"));
   CHECK(c.ownerOf(c.alice) == c.bob);
   frozen(false);
   CHECK(c.row(c.alice).authService == AuthAny::service);
   CHECK(c.ownerOf(c.alice) == c.bob);
   CHECK(c.as(c.carol).acceptOwner(c.alice).succeeded());
   CHECK(c.ownerOf(c.alice) == c.carol);
}
