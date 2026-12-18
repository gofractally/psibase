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
   DefaultTestChain t{{"TestDefault", "TestUsers", "Invite"}};
   t.addService<CredResThief>("CredResThief.wasm");

   auto alice  = AccountNumber{"alice"};
   auto bob    = AccountNumber{"bob"};

   auto alicePriv = PrivateKeyInfo::create();
   auto alicePub  = getSubjectPublicKeyInfo(alicePriv);
   auto aliceKeys = KeyList{{alicePub, alicePriv}};

   auto bobPriv = PrivateKeyInfo::create();
   auto bobPub  = getSubjectPublicKeyInfo(bobPriv);

   t.setAuth<AuthSig::AuthSig>(alice, alicePub);

   // Resources are billed in a token of tokens: alice issues one here. Fuel is
   // bought with a transfer into the account's fuel, or into a named reserve of it.
   // (The most that may be issued sets the price of storage: it is the budget
   // of the storage curve.)
   auto fuelToken = t.from(alice)
                        .with(aliceKeys)
                        .to<Tokens>()
                        .create(Precision{4}, Quantity{std::uint64_t{1'000'000'000'0000}})
                        .returnVal();
   REQUIRE(t.from(alice)
               .with(aliceKeys)
               .to<Tokens>()
               .mint(fuelToken, Quantity{std::uint64_t{1'000'000'0000}}, psibase::Memo{""})
               .succeeded());
   // Billing takes only a token whose issuer has given up, for good,
   // transferring from any address, freezing and cancelling.
   REQUIRE(t.from(alice)
               .with(aliceKeys)
               .to<Tokens>()
               .setTokenConf(fuelToken, Tokens::TokenSettings::unrecallable |
                                            Tokens::TokenSettings::unfreezable |
                                            Tokens::TokenSettings::uncancellable)
               .succeeded());
   auto buyFuel = [&](TokensAddress to, std::uint64_t amount)
   {
      return t.from(alice)
          .with(aliceKeys)
          .to<Tokens>()
          .transfer(fuelToken, TokensAddress::own(alice), to, Quantity{amount}, psibase::Memo{""},
                    std::vector<std::uint8_t>{}, Tokens::TransferFlags{}, Tokens::Terms{})
          .succeeded();
   };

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
   // The invite is made before billing is enabled, when an invite takes no
   // payment, and its credential's reserve is paid into directly, as anybody may.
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

   // AN ACTION ALICE CANNOT PAY FOR, and that the invite's credential could:
   // one row of 4 MB. Its size follows the price of disk, so it is checked
   // against the service's own quote and not assumed. (It was 100,000 bytes
   // while the default disk was 20 GB, where that cost 312 tokens; on the 1 TB
   // default, gofractally/psibase#2445, 100,000 bytes cost 12.5 tokens, which
   // alice's 100 tokens of fuel pay for, as they should.)
   const std::uint32_t expensiveBytes = 4'000'000;
   const std::uint64_t aliceFuel      = 100'0000;
   auto expensiveCost = t.from(alice)
                            .with(aliceKeys)
                            .to<VirtualServer>()
                            .get_disk_cost(expensiveBytes)
                            .returnVal()
                            .value;
   INFO("storing " << expensiveBytes << " bytes costs " << expensiveCost);
   REQUIRE(expensiveCost > aliceFuel);  // more than alice's fuel
   REQUIRE(expensiveCost < invRes);     // and less than the invite's reserve holds

   REQUIRE(t.to<VirtualServer>().enable_billing().succeeded());

   auto expensiveAction = transactor<CredResThief>().from(alice).useDisk(expensiveBytes);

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
