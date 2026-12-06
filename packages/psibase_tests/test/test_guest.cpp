// The `guest` account (gofractally/psibase#2307): the account a visitor who
// is not signed in is presented as. It is an ordinary account whose auth
// service is auth-none, created by the postinstall of AccountsService, so
// every chain has it. Nothing treats the name specially: these cases are
// about what the ordinary rules give for an account that uses auth-none.
#include <catch2/catch_all.hpp>
#include <psibase/DefaultTestChain.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/AuthAny.hpp>
#include <services/system/AuthNone.hpp>
#include <services/system/AuthSig.hpp>
#include <services/system/PrivateKeyInfo.hpp>
#include <services/system/Spki.hpp>
#include <services/user/Tokens2.hpp>
#include <services/user/tokenTypes.hpp>

using namespace SystemService;
using namespace psibase;
using UserService::Precision;
using UserService::Quantity;
using UserService::Tokens2;
using UserService::Tokens2Address;

namespace
{
   const char* const denied = "Authorization for";

   constexpr AccountNumber guest{"guest"};

   struct Fixture
   {
      DefaultTestChain t;
      // An account that needs no signature
      AccountNumber alice = t.addAccount(AccountNumber{"alicealice"});

      TraceResult push(std::vector<Action> actions, const KeyList& keys = {})
      {
         t.startBlock();
         return TraceResult(t.pushTransaction(t.makeTransaction(std::move(actions)), keys));
      }

      AccountNumber authOf(AccountNumber account)
      {
         return t.from(alice).to<Accounts>().getAuthOf(account).returnVal();
      }
   };
}  // namespace

TEST_CASE("guest: it exists after boot and uses auth-none")
{
   Fixture f;
   auto    account = f.t.from(f.alice).to<Accounts>().getAccount(guest).returnVal();
   REQUIRE(account.has_value());
   CHECK(account->authService == AuthNone::service);

   // What the package's postinstall sends, sent again (an upgrade does):
   // nothing changes.
   CHECK(f.t.from(Accounts::service)
             .to<Accounts>()
             .newAccount(guest, AuthNone::service, NewAccountMode::matchExisting)
             .returnVal() == false);
   CHECK(f.authOf(guest) == AuthNone::service);
}

TEST_CASE("guest: nothing authorizes a transaction from it")
{
   Fixture f;
   Action  nop{.sender = guest, .service = AccountNumber{"nop"}};
   // No signature, and a good signature of some key
   CHECK(f.push({nop}).failed(denied));
   auto priv = AuthSig::PrivateKeyInfo::create();
   CHECK(f.push({nop}, {{getSubjectPublicKeyInfo(priv), priv}}).failed(denied));

   // The same transaction from an account that needs no signature runs.
   CHECK(f.push({Action{.sender = f.alice, .service = AccountNumber{"nop"}}}).succeeded());
}

TEST_CASE("guest: its auth service cannot be changed")
{
   Fixture f;
   // By the account: nothing authorizes it
   for (auto auth : {AuthAny::service, AuthSig::AuthSig::service})
      CHECK(f.push({transactor<Accounts>{guest, Accounts::service}.setAuthServ(auth)})
                .failed(denied));
   CHECK(f.authOf(guest) == AuthNone::service);
}

TEST_CASE("guest: the name cannot be created again")
{
   Fixture f;
   // By an ordinary account: the name is too short for it, before it is
   // found to be taken.
   CHECK(f.t.from(f.alice)
             .to<Accounts>()
             .newAccount(guest, AuthAny::service, NewAccountMode::requireNew)
             .failed("account name must be at least"));
   // And by the one account that may create short names
   for (auto mode : {NewAccountMode::requireNew, NewAccountMode::matchExisting})
      CHECK(f.t.from(Accounts::service)
                .to<Accounts>()
                .newAccount(guest, AuthAny::service, mode)
                .failed("account already exists"));
   // Nor with the length rule waived for it
   CHECK(f.push({transactor<Accounts>{Accounts::service, Accounts::service}.preapproveAcc(guest),
                 transactor<Accounts>{f.alice, Accounts::service}.newAccount(
                     guest, AuthAny::service, NewAccountMode::requireNew)})
             .failed("account already exists"));
   CHECK(f.authOf(guest) == AuthNone::service);
}

TEST_CASE("guest: it is sent tokens like any account, and cannot take or spend them")
{
   Fixture f;
   auto    alice = f.t.from(f.alice);
   auto    a     = alice.to<Tokens2>();
   auto    token = a.create(Precision{4}, Quantity{std::uint64_t{1'000'000'0000u}}).returnVal();
   REQUIRE(a.mint(token, Quantity{std::uint64_t{1'000'0000u}}, psibase::Memo{""}).succeeded());

   const auto transfer = [&](auto&& from, AccountNumber sender, AccountNumber receiver,
                             std::uint64_t amount)
   {
      return from.transfer(token, Tokens2Address::own(sender), Tokens2Address::own(receiver),
                           Quantity{amount}, psibase::Memo{""}, std::vector<std::uint8_t>{},
                           std::uint8_t{0}, std::uint8_t{0});
   };

   // An account that has not accepted a token does not hold what it is
   // sent: the payment waits until it accepts. That is every new account,
   // and this one can never accept.
   // (It has left the sender's balance; a balance is read by its own
   // account, and this one can read nothing.)
   REQUIRE(transfer(a, f.alice, guest, 100'0000u).succeeded());
   CHECK(a.getBalance(token, f.alice).returnVal().value == 900'0000u);

   transactor<Tokens2> g{guest, Tokens2::service};
   for (auto action : {g.accept(token), g.setState(token, std::uint8_t{1}),
                       transfer(g, guest, f.alice, 1'0000u)})
      CHECK(f.push({action}).failed(denied));
   CHECK(a.getBalance(token, f.alice).returnVal().value == 900'0000u);
}
