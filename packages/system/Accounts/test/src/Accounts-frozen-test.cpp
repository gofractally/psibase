// A frozen account's auth service is not set (gofractally/psibase#2484).
//
// `freeze` keeps an account's auth service in the frozen table and gives
// the account `auth-none`; `unfreeze` gives the kept one back. Between the
// two, `setAuthServ` sent as the account is refused. FAULT: it was taken. A
// frozen account sends no transaction of its own, but the action is reached
// as it by three other roads: its own code, the primary account of a
// numbered sub-account, and the account of its auth service, which for a
// frozen account is `auth-none`. Transact lets the last two run any action
// as it. Each put an auth service back, and the account sent again while
// the frozen table still named it.
//
// The roads here are the last two, whole: a test of this kind sends an
// action only by a transaction, and a frozen account's own transaction is
// refused by `auth-none` before `accounts` is asked, so the account's own
// call is not a case of its own here. (The Rust form's tests on the node
// have it: rust/node/psinode-native/tests/system_services.rs,
// `a_frozen_account_does_not_set_its_auth_service`.)
//
// THE WORDS OF THE REFUSAL ARE HELD WHOLE. `failed(text)` is a search, so
// a text with bytes before or after it would pass; each refusal is also
// compared as it is. The Rust form's tests compare the same words whole,
// and a node that runs one form is compared with a node that runs the
// other.
#include <catch2/catch_all.hpp>
#include <psibase/DefaultTestChain.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/AuthAny.hpp>
#include <services/system/AuthNone.hpp>
#include <services/system/Transact.hpp>

#include <optional>
#include <string>
#include <vector>

using namespace SystemService;
using namespace psibase;

TEST_CASE("accounts: a frozen account's auth service is not set")
{
   DefaultTestChain  t;
   auto              primary = t.addAccount(AccountNumber{"longname1"});
   auto              sub     = AccountNumber("longname1+1");
   auto              nobody  = AccountNumber("longname9");
   const std::string refusal = "account longname1+1 is frozen: its auth service cannot be set";
   REQUIRE(t.from(primary)
               .to<Accounts>()
               .newAccount(sub, AuthAny::service, NewAccountMode::requireNew)
               .returnVal());

   // `requester` asks Transact to run `setAuthServ(auth)` as the
   // sub-account: one transaction of the requester's
   transactor<Accounts> asSub{sub, Accounts::service};
   auto                 setAs = [&](AccountNumber requester, AccountNumber auth)
   {
      return t.from(requester).to<Transact>().runAs(asSub.setAuthServ(auth),
                                                    std::vector<ServiceMethod>{});
   };
   // The primary account asks for the auth service the sub-account had
   auto asItsSub = [&] { return setAs(primary, AuthAny::service); };
   auto authOf   = [&] { return t.from(primary).to<Accounts>().getAuthOf(sub).returnVal(); };
   auto countOf  = [&]
   {
      auto row = t.from(primary).to<Accounts>().getAccount(sub).returnVal();
      REQUIRE(row.has_value());
      return row->authSequence;
   };
   // (as the service itself, which alone may)
   auto freeze = [&]
   {
      return t.from(Accounts::service)
          .to<Accounts>()
          .freeze(std::vector{sub}, std::optional<std::string>{})
          .succeeded();
   };
   auto unfreeze = [&]
   {
      return t.from(Accounts::service)
          .to<Accounts>()
          .unfreeze(std::vector{sub}, std::optional<std::string>{})
          .succeeded();
   };

   // The road is there: before the freeze the call is taken, and counted
   REQUIRE(asItsSub().succeeded());
   CHECK(authOf() == AuthAny::service);
   CHECK(countOf() == 1u);

   // An argument that is refused by itself: no account has the name, so
   // there is no service to ask. (With what, the node says; here only that
   // it is refused, and not as frozen.)
   {
      auto alone = setAs(primary, nobody);
      REQUIRE(alone.trace().error.has_value());
      CHECK(*alone.trace().error != refusal);
      CHECK(countOf() == 1u);
   }

   // Frozen: refused by accounts in its words and no others, whatever is
   // asked for (the auth service that was kept, the one the account has
   // now, and one that would be refused by itself: the sender is asked
   // about first), and nothing of the row moves
   REQUIRE(freeze());
   CHECK(authOf() == AuthNone::service);
   CHECK(countOf() == 2u);
   for (auto auth : {AuthAny::service, AuthNone::service, nobody})
   {
      INFO("asked for " << auth.str());
      auto refused = setAs(primary, auth);
      CHECK(refused.failed(refusal));
      CHECK(refused.trace().error.value_or("") == refusal);
      CHECK(authOf() == AuthNone::service);
      CHECK(countOf() == 2u);
   }

   // The account of its auth service has the same road to a frozen
   // account, and is refused in the same words
   {
      auto refused = setAs(AuthNone::service, AuthAny::service);
      CHECK(refused.failed(refusal));
      CHECK(refused.trace().error.value_or("") == refusal);
      CHECK(authOf() == AuthNone::service);
      CHECK(countOf() == 2u);
   }

   // Unfrozen: the auth service that was kept is back, counted for the
   // unfreeze and for nothing between, and the call that was refused is
   // taken again
   REQUIRE(unfreeze());
   CHECK(authOf() == AuthAny::service);
   CHECK(countOf() == 3u);
   CHECK(asItsSub().succeeded());
   CHECK(countOf() == 4u);
}

// THE FROZEN MARK IS ONE ACCOUNT'S. `freeze` writes a row for each account
// it is given and for no other, and `setAuthServ` asks about its exact
// sender, not about the sender's primary. So a numbered sub-account of a
// frozen primary, itself not frozen, keeps its auth service, sends its own
// transactions and sets its auth service as before: a freeze that is to
// hold it names it.
TEST_CASE("accounts: a sub-account of a frozen primary sets its own auth service")
{
   DefaultTestChain t;
   auto             primary = t.addAccount(AccountNumber{"longname1"});
   auto             reader  = t.addAccount(AccountNumber{"longname2"});
   auto             sub     = AccountNumber("longname1+1");
   REQUIRE(t.from(primary)
               .to<Accounts>()
               .newAccount(sub, AuthAny::service, NewAccountMode::requireNew)
               .returnVal());
   auto authOf = [&](AccountNumber name)
   { return t.from(reader).to<Accounts>().getAuthOf(name).returnVal(); };
   auto countOf = [&](AccountNumber name)
   {
      auto row = t.from(reader).to<Accounts>().getAccount(name).returnVal();
      REQUIRE(row.has_value());
      return row->authSequence;
   };

   REQUIRE(t.from(Accounts::service)
               .to<Accounts>()
               .freeze(std::vector{primary}, std::optional<std::string>{})
               .succeeded());
   CHECK(authOf(primary) == AuthNone::service);
   CHECK(countOf(primary) == 1u);
   CHECK(authOf(sub) == AuthAny::service);
   CHECK(countOf(sub) == 0u);

   // A transaction of the sub-account's own
   CHECK(t.from(sub).to<Accounts>().setAuthServ(AuthAny::service).succeeded());
   CHECK(authOf(sub) == AuthAny::service);
   CHECK(countOf(sub) == 1u);
   CHECK(authOf(primary) == AuthNone::service);
   CHECK(countOf(primary) == 1u);
}
