// A name gives no right to preapprove (gofractally/psibase#3441).
//
// `preapproveAcc` frees a name from the rules `newAccount` holds an ordinary
// name to (eight characters at least). FAULT: it took the call from a sender
// NAMED `namemarket` as well as from the service itself, and no package
// makes that account: it has ten characters, so `newAccount` gives it to
// whoever asks first, and its holder made any ordinary name of any length in
// two actions of one transaction (a preapproval stands until the transaction
// ends).
#include <catch2/catch_all.hpp>
#include <psibase/DefaultTestChain.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/AuthAny.hpp>

using namespace SystemService;
using namespace psibase;

TEST_CASE("accounts: no short name through an account named namemarket")
{
   DefaultTestChain        t;
   constexpr AccountNumber market{"namemarket"};
   constexpr AccountNumber shortName{"qzx"};
   // An ordinary account: no package's, and it needs no signature
   auto alice = t.addAccount(AccountNumber{"alicealice"});

   // It is refused a name of three characters
   CHECK(t.from(alice)
             .to<Accounts>()
             .newAccount(shortName, AuthAny::service, NewAccountMode::requireNew)
             .failed("account name must be at least 8 characters: qzx"));
   // and is given `namemarket`, as it is given any free name of ten
   REQUIRE(t.from(alice)
               .to<Accounts>()
               .newAccount(market, AuthAny::service, NewAccountMode::requireNew)
               .returnVal());

   // The holder of that name preapproves nothing, so the short name is not
   // made by the action after it either
   transactor<Accounts> asMarket{market, Accounts::service};
   t.startBlock();
   TraceResult made(t.pushTransaction(t.makeTransaction(
       {asMarket.preapproveAcc(shortName),
        asMarket.newAccount(shortName, AuthAny::service, NewAccountMode::requireNew)})));
   CHECK(made.failed("unauthorized"));
   CHECK(t.from(alice).to<Accounts>().exists(shortName).returnVal() == false);
}
