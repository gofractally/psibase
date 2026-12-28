// A frozen account's auth service is not set (gofractally/psibase#2484).
//
// `freeze` keeps an account's auth service in the frozen table and gives
// the account `auth-none`; `unfreeze` gives the kept one back. Between the
// two, `setAuthServ` sent as the account is refused. FAULT: it was taken. A
// frozen account sends no transaction of its own, but the action is reached
// as it by the primary account of a numbered sub-account, which Transact
// lets run any action as it: the primary put an auth service back, and the
// sub-account sent again while the frozen table still named it.
//
// The road here is that one, whole: a test of this kind sends an action
// only by a transaction, and a frozen account's own transaction is refused
// by `auth-none` before `accounts` is asked, so the account's own call is
// not a case of its own here. (The Rust form's tests on the node have it:
// rust/node/psinode-native/tests/system_services.rs,
// `a_frozen_account_does_not_set_its_auth_service`.)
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
   const std::string refusal = "account longname1+1 is frozen: its auth service cannot be set";
   REQUIRE(t.from(primary)
               .to<Accounts>()
               .newAccount(sub, AuthAny::service, NewAccountMode::requireNew)
               .returnVal());

   // The primary account asks Transact to run `setAuthServ` as its
   // sub-account: one transaction of the primary's
   transactor<Accounts> asSub{sub, Accounts::service};
   auto                 asItsSub = [&]
   {
      return t.from(primary).to<Transact>().runAs(asSub.setAuthServ(AuthAny::service),
                                                  std::vector<ServiceMethod>{});
   };
   auto authOf  = [&] { return t.from(primary).to<Accounts>().getAuthOf(sub).returnVal(); };
   auto countOf = [&]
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

   // Frozen: refused by accounts, and nothing of the row moves
   REQUIRE(freeze());
   CHECK(authOf() == AuthNone::service);
   CHECK(countOf() == 2u);
   CHECK(asItsSub().failed(refusal));
   CHECK(authOf() == AuthNone::service);
   CHECK(countOf() == 2u);

   // Unfrozen: the auth service that was kept is back, counted for the
   // unfreeze and for nothing between, and the call that was refused is
   // taken again
   REQUIRE(unfreeze());
   CHECK(authOf() == AuthAny::service);
   CHECK(countOf() == 3u);
   CHECK(asItsSub().succeeded());
   CHECK(countOf() == 4u);
}
