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
#include <services/user/Nft.hpp>
#include <services/user/Tokens.hpp>
#include <services/user/tokenTypes.hpp>

using namespace SystemService;
using namespace psibase;
using UserService::Nft;
using UserService::Precision;
using UserService::Tokens;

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

TEST_CASE("guest: it is credited tokens like any account, and cannot spend them")
{
   Fixture f;
   auto    alice = f.t.from(f.alice);
   auto    a     = alice.to<Tokens>();
   auto    token = a.create(Precision{4}, 1'000'000e4).returnVal();
   REQUIRE(alice.to<Nft>().debit(a.getToken(token).returnVal().nft_id, "").succeeded());
   REQUIRE(a.mint(token, 1'000e4, "").succeeded());

   // An account that has not asked for credits to be taken at once holds
   // them as a pending balance until it debits them. That is every new
   // account, and this one can never ask or debit.
   REQUIRE(a.credit(token, guest, 100e4, "").succeeded());
   CHECK(a.getSharedBal(token, f.alice, guest).returnVal().value == 100e4);
   CHECK(a.getBalance(token, guest).returnVal().value == 0);
   CHECK(a.getBalance(token, f.alice).returnVal().value == 900e4);

   transactor<Tokens> g{guest, Tokens::service};
   for (auto action : {g.debit(token, f.alice, 100e4, ""), g.credit(token, f.alice, 1e4, ""),
                       g.setUserConf(Tokens::autoDebit, true)})
      CHECK(f.push({action}).failed(denied));
   CHECK(a.getSharedBal(token, f.alice, guest).returnVal().value == 100e4);
}
