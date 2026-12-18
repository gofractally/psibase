// The UI events of `accounts` and the queries that read what they report
// (gofractally/psibase#2593): what is emitted, to whom, in which order, and
// that an action that fails or makes nothing emits nothing.
#include <catch2/catch_all.hpp>
#include <psibase/DefaultTestChain.hpp>
#include <psibase/uiEventsSeen.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/AccountsUi.hpp>
#include <services/system/AuthAny.hpp>
#include <services/system/AuthDelegate.hpp>
#include <services/system/AuthNone.hpp>

#include <algorithm>

using namespace SystemService;
using namespace psibase;

namespace
{
   using Events = std::vector<SeenUiEvent>;

   struct Chain
   {
      DefaultTestChain t;
      AccountNumber    alice = t.addAccount("alice"_a);
      AccountNumber    carol = "carolina"_a;

      // What `accounts` emitted since this was last asked
      Events seen()
      {
         t.startBlock();
         return uiEventsOf(Accounts::service, t.takeEvents());
      }

      auto accounts(AccountNumber sender) { return t.from(sender).to<Accounts>(); }

      std::string graphql(std::string query)
      {
         auto res  = t.post(Accounts::service, "/graphql", GraphQLBody{query});
         auto body = std::string(res.body.begin(), res.body.end());
         std::erase_if(body, [](char c) { return c == ' ' || c == '\n'; });
         return body;
      }
   };
}  // namespace

// The same vectors as rust/psibase/tests/account_ui_events.rs: the Rust
// service emits these bytes under these numbers.
TEST_CASE("accounts UI events: their numbers and bytes", "[account-events]")
{
   auto alice = "alice"_a;
   auto sig   = "auth-sig"_a;
   CHECK(uiEvent(AccountsUi::Created{alice, sig}, {}) ==
         SeenUiEvent{0, {}, "1000b82a1b83aedf04001f46a47b44fd04"});
   CHECK(uiEvent(AccountsUi::ManagerSet{alice, sig}, {}) ==
         SeenUiEvent{1, {}, "1000b82a1b83aedf04001f46a47b44fd04"});
   CHECK(uiEvent(AccountsUi::OwnerSet{alice, sig}, {}) ==
         SeenUiEvent{2, {}, "0900b82a1b83aedf0409001f46a47b44fd04"});
   CHECK(uiEvent(AccountsUi::OwnerSet{alice, std::nullopt}, {}) ==
         SeenUiEvent{2, {}, "0800b82a1b83aedf04"});
}

TEST_CASE("accounts UI events: a new account is told to it and to who made it, once",
          "[account-events]")
{
   Chain c;
   c.seen();

   REQUIRE(c.accounts(c.alice)
               .newAccount(c.carol, AuthAny::service, NewAccountMode::requireNew)
               .succeeded());
   CHECK(c.seen() ==
         Events{uiEvent(AccountsUi::Created{c.carol, AuthAny::service}, {c.carol, c.alice})});

   // It exists: nothing was made, nobody is told
   REQUIRE(c.accounts(c.alice)
               .newAccount(c.carol, AuthAny::service, NewAccountMode::keepExisting)
               .succeeded());
   CHECK(c.seen() == Events{});
   // Refused: nobody is told
   REQUIRE(c.accounts(c.alice)
               .newAccount(c.carol, AuthAny::service, NewAccountMode::requireNew)
               .failed("account already exists"));
   CHECK(c.seen() == Events{});
}

TEST_CASE("accounts UI events: a manager and an owner that were set are told to the account",
          "[account-events]")
{
   Chain c;
   auto  bob = c.t.addAccount("bob"_a);
   c.seen();

   // THE MANAGER IT HAS ALREADY: the action succeeds, nobody is told
   REQUIRE(c.accounts(c.alice).setManager(AuthAny::service).succeeded());
   CHECK(c.seen() == Events{});

   REQUIRE(c.accounts(c.alice).setOwner(AuthAny::service).succeeded());
   CHECK(c.seen() == Events{uiEvent(AccountsUi::OwnerSet{c.alice, AuthAny::service}, {c.alice})});
   // THE OWNER IT HAS ALREADY: the action succeeds, nobody is told
   REQUIRE(c.accounts(c.alice).setOwner(AuthAny::service).succeeded());
   CHECK(c.seen() == Events{});

   // The auth service does not take the account: neither slot changes,
   // nobody is told
   REQUIRE(c.accounts(c.alice)
               .setManager(AuthDelegate::service)
               .failed("account does not have an owning account"));
   REQUIRE(c.accounts(c.alice)
               .setOwner(AuthDelegate::service)
               .failed("account does not have an owning account"));
   CHECK(c.seen() == Events{});

   // Another manager, and the same again. (bob, who set no owner: what his
   // manager approves is approved as his owner.)
   REQUIRE(c.t.from(bob).to<AuthDelegate>().setOwner(c.alice).succeeded());
   REQUIRE(c.accounts(bob).setManager(AuthDelegate::service).succeeded());
   CHECK(c.seen() == Events{uiEvent(AccountsUi::ManagerSet{bob, AuthDelegate::service}, {bob})});
   REQUIRE(c.accounts(bob).setManager(AuthDelegate::service).succeeded());
   CHECK(c.seen() == Events{});
}

TEST_CASE("accounts UI events: freeze and unfreeze tell each slot they change, in order",
          "[account-events]")
{
   Chain c;
   auto  bob = c.t.addAccount("bob"_a);
   REQUIRE(c.accounts(c.alice).setOwner(AuthAny::service).succeeded());
   c.seen();
   auto freeze = [&](std::vector<AccountNumber> who)
   { return c.accounts(Accounts::service).freeze(who, std::optional<std::string>{}); };
   auto unfreeze = [&](std::vector<AccountNumber> who)
   { return c.accounts(Accounts::service).unfreeze(who, std::optional<std::string>{}); };

   // alice has an owner row, bob has none: bob is told of no owner
   REQUIRE(freeze({c.alice, bob}).succeeded());
   CHECK(c.seen() == Events{
                         uiEvent(AccountsUi::OwnerSet{c.alice, std::nullopt}, {c.alice}),
                         uiEvent(AccountsUi::ManagerSet{c.alice, AuthNone::service}, {c.alice}),
                         uiEvent(AccountsUi::ManagerSet{bob, AuthNone::service}, {bob}),
                     });
   // Frozen already: nothing changes, nobody is told
   REQUIRE(freeze({c.alice}).succeeded());
   CHECK(c.seen() == Events{});

   REQUIRE(unfreeze({c.alice, bob}).succeeded());
   CHECK(c.seen() == Events{
                         uiEvent(AccountsUi::ManagerSet{c.alice, AuthAny::service}, {c.alice}),
                         uiEvent(AccountsUi::OwnerSet{c.alice, AuthAny::service}, {c.alice}),
                         uiEvent(AccountsUi::ManagerSet{bob, AuthAny::service}, {bob}),
                     });
   // Not frozen: nothing changes, nobody is told
   REQUIRE(unfreeze({c.alice}).succeeded());
   CHECK(c.seen() == Events{});
}

TEST_CASE("accounts queries: the owner row by key and for a list, a miss none at its place",
          "[account-events]")
{
   Chain c;
   auto  bob = c.t.addAccount("bob"_a);
   REQUIRE(c.accounts(c.alice).setOwner(AuthAny::service).succeeded());
   REQUIRE(c.accounts(bob).setOwner(AuthNone::service).succeeded());
   c.t.startBlock();

   // ANSWERED TO ANYBODY: these are asked with no session. An account's
   // manager and owner are public.
   CHECK(c.graphql(R"(query { getAccount(accountName: "bob") { accountNum authService } })") ==
         R"({"data":{"getAccount":{"accountNum":"bob","authService":"auth-any"}}})");
   CHECK(c.graphql(R"(query { getOwner(accountName: "alice") })") ==
         R"({"data":{"getOwner":"auth-any"}})");
   // No owner row, and no such account
   CHECK(c.graphql(R"(query { getOwner(accountName: "accounts") })") ==
         R"({"data":{"getOwner":null}})");
   CHECK(c.graphql(R"(query { getOwner(accountName: "nobodyhere") })") ==
         R"({"data":{"getOwner":null}})");
   // In the order asked, an account asked twice answered twice
   CHECK(c.graphql(
             R"(query { getOwners(accountNames: ["bob", "accounts", "alice", "nobodyhere", "bob"]) })") ==
         R"({"data":{"getOwners":["auth-none",null,"auth-any",null,"auth-none"]}})");
   CHECK(c.graphql(R"(query { getOwners(accountNames: []) })") == R"({"data":{"getOwners":[]}})");

   // 64 are answered, 65 are refused
   auto list = [](std::size_t count)
   {
      std::string names;
      for (std::size_t i = 0; i < count; ++i)
         names += R"("alice",)";
      return "query { getOwners(accountNames: [" + names + "]) }";
   };
   auto full = c.graphql(list(64));
   CHECK(std::ranges::count(full, ',') == 63);
   CHECK(full.find("errors") == std::string::npos);
   // (the helper takes the spaces out of an answer)
   CHECK(c.graphql(list(65)).find("atmost64accountsinonequery") != std::string::npos);
}
