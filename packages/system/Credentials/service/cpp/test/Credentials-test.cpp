#include <services/system/Credentials.hpp>

#include <catch2/catch_test_macros.hpp>
#include <psibase/DefaultTestChain.hpp>
#include <psibase/checkSchema.hpp>
#include <services/system/AuthSig.hpp>
#include <services/system/Credentials.hpp>
#include <services/test/CredResThief.hpp>
#include <services/user/Invite.hpp>
#include <services/system/VirtualServer.hpp>
#include <services/user/Tokens.hpp>
#include <services/user/Tokens2.hpp>

using namespace SystemService;
using namespace TestService;
using namespace UserService;
using namespace InviteNs;
using namespace psibase;
using SystemService::AuthSig::PrivateKeyInfo;
using SystemService::AuthSig::SubjectPublicKeyInfo;

TEST_CASE("schema")
{
   CHECK_SCHEMA(Credentials);
}

TEST_CASE("Steal resources")
{
   DefaultTestChain t{{"TestDefault", "TokenUsers", "Invite"}};
   t.addService<CredResThief>("CredResThief.wasm");

   auto alice  = AccountNumber{"alice"};
   auto bob    = AccountNumber{"bob"};
   auto sys    = t.from(alice).to<Tokens>().getSysToken().returnVal().value().id;
   auto faucet = AccountNumber{"faucet-tok"};

   auto alicePriv = PrivateKeyInfo::create();
   auto alicePub  = getSubjectPublicKeyInfo(alicePriv);
   auto aliceKeys = KeyList{{alicePub, alicePriv}};

   auto bobPriv = PrivateKeyInfo::create();
   auto bobPub  = getSubjectPublicKeyInfo(bobPriv);

   t.from(alice).to<Tokens>().debit(sys, faucet, 100'000'0000, "");
   t.setAuth<AuthSig::AuthSig>(alice, alicePub);

   t.from(bob).to<Tokens>().debit(sys, faucet, 100'000'0000, "");

   // Resources are billed in a token of tokens2: alice issues one here. Fuel is
   // bought with a transfer into the account's fuel, or into a named reserve of it.
   // (The most that may be issued sets the price of storage: it is the budget
   // of the storage curve.)
   auto fuelToken = t.from(alice)
                        .with(aliceKeys)
                        .to<Tokens2>()
                        .create(Precision{4}, Quantity{std::uint64_t{1'000'000'000'0000}})
                        .returnVal();
   REQUIRE(t.from(alice)
               .with(aliceKeys)
               .to<Tokens2>()
               .mint(fuelToken, Quantity{std::uint64_t{1'000'000'0000}}, psibase::Memo{""})
               .succeeded());
   auto buyFuel = [&](Tokens2Address to, std::uint64_t amount)
   {
      return t.from(alice)
          .with(aliceKeys)
          .to<Tokens2>()
          .transfer(fuelToken, Tokens2Address::own(alice), to, Quantity{amount}, psibase::Memo{""},
                    std::vector<std::uint8_t>{}, false)
          .succeeded();
   };

   // The fee receiver accepts the token
   REQUIRE(t.from(bob).to<Tokens2>().setState(fuelToken, Tokens2::State::accept).succeeded());
   REQUIRE(t.to<VirtualServer>().init_billing(bob, fuelToken).succeeded());
   REQUIRE(buyFuel(VirtualServer::fuelAddress(alice), 100'0000));
   REQUIRE(buyFuel(VirtualServer::fuelAddress(bob), 100'0000));
   REQUIRE(buyFuel(VirtualServer::fuelAddress(VirtualServer::service), 10'0000));
   REQUIRE(buyFuel(VirtualServer::fuelAddress(Credentials::CREDENTIAL_SENDER), 10'0000));

   // alice's helper credential is the first: its reserve is `cred-sys.0`
   REQUIRE(t.from(alice).with(aliceKeys).to<CredResThief>().create().succeeded());
   REQUIRE(buyFuel(VirtualServer::fuelAddress(Credentials::CREDENTIAL_SENDER, "0"), 1'0000));

   // Create an invite using bobPub. Its credential is the second, and well
   // funded: that is what the thief is after.
   //
   // The invite is made before billing is enabled, and its credential's reserve
   // is paid into directly: Invite and Credentials still take their payment in
   // the old token service, so with billing enabled an invite cannot fund it.
   auto invRes      = std::uint64_t{10'000'0000};
   auto fingerprint = bobPub.fingerprint();
   auto payload     = InvPayload{.fingerprint{fingerprint.begin(), fingerprint.end()}};
   auto payloadData = psio::to_pssz(payload);
   REQUIRE(t.from(bob)
               .to<Invite>()
               .createInvite(42, std::vector<std::uint8_t>{payloadData.begin(), payloadData.end()},
                             1, false, 0)
               .succeeded());
   REQUIRE(buyFuel(VirtualServer::fuelAddress(Credentials::CREDENTIAL_SENDER, "1"), invRes));

   REQUIRE(t.to<VirtualServer>().enable_billing().succeeded());

   auto expensiveAction = transactor<CredResThief>().from(alice).useDisk(100'000);

   expect(t.pushTransaction(t.makeTransaction({expensiveAction}), aliceKeys),
          "alice has insufficient resource balance");

   auto tx = t.makeTransaction(
       {transactor<CredResThief>()
            .from(Credentials::CREDENTIAL_SENDER)
            .bill(bobPub, ServiceMethod{Invite::service, MethodNumber{"createAccount"}}),
        expensiveAction});
   expect(t.pushTransaction(std::move(tx), aliceKeys),
          "cred-sys.0 has insufficient resource balance");
}
