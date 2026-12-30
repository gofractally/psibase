#include <catch2/catch_all.hpp>
#include <psibase/DefaultTestChain.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/AuthAny.hpp>
#include <services/system/AuthSig.hpp>
#include <services/system/Credentials.hpp>
#include <services/system/PrivateKeyInfo.hpp>
#include <services/system/Spki.hpp>
#include <services/system/VirtualServer.hpp>
#include <psibase/verifier.hpp>
#include <services/system/commonErrors.hpp>
#include <services/user/Invite.hpp>
#include <services/user/InviteErrors.hpp>
#include <tuple>
#include <variant>
#include "psibase/crypto.hpp"

using namespace UserService;
using namespace UserService::Errors;
using namespace UserService::InviteNs;
using namespace psibase;
using namespace SystemService;

namespace
{
   auto pubFromPem = [](std::string param) {  //
      return AuthSig::SubjectPublicKeyInfo{AuthSig::parseSubjectPublicKeyInfo(param)};
   };

   auto privFromPem = [](std::string param) {  //
      return AuthSig::PrivateKeyInfo{AuthSig::parsePrivateKeyInfo(param)};
   };

   auto invPub = pubFromPem(
       "-----BEGIN PUBLIC KEY-----\n"
       "MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAEWdALpn+cGuD1klsSRXTdapYlG5mu\n"
       "WgoALofZYufL838GRUo43UuoGzxu/mW5T6r9Ix4/qc4gH2B+Zc6VYw/pKQ==\n"
       "-----END PUBLIC KEY-----\n");
   auto invPriv = privFromPem(
       "-----BEGIN PRIVATE KEY-----\n"
       "MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQg9h35bFuOZyB8i+GT\n"
       "HEfwKktshavRCyzHq3X55sdfgs6hRANCAARZ0Aumf5wa4PWSWxJFdN1qliUbma5a\n"
       "CgAuh9li58vzfwZFSjjdS6gbPG7+ZblPqv0jHj+pziAfYH5lzpVjD+kp\n"
       "-----END PRIVATE KEY-----\n");

   auto userPub = pubFromPem(
       "-----BEGIN PUBLIC KEY-----\n"
       "MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAEM3slPkmtyksK3oqx2FX8gdIzTGjV\n"
       "rRo8o1cU24xxx8qven95ahpWwKSHvbtQlA54P6pY9Ixm7s+bDnniGPw1iQ==\n"
       "-----END PUBLIC KEY-----\n");
   auto userPriv = privFromPem(
       "-----BEGIN PRIVATE KEY-----\n"
       "MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQgEbcmTuUFGjyAn0zd\n"
       "7VKhIDZpswsI3m/5bMV+XoBQNTGhRANCAAQzeyU+Sa3KSwreirHYVfyB0jNMaNWt\n"
       "GjyjVxTbjHHHyq96f3lqGlbApIe9u1CUDng/qlj0jGbuz5sOeeIY/DWJ\n"
       "-----END PRIVATE KEY-----\n");

   auto thrdPub = pubFromPem(
       "-----BEGIN PUBLIC KEY-----"
       "\nMFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAEBIYTdIExsSGzMU+mShjxDeF7vpvj"
       "\nsXBpMtw4lcaB5DxXxqPNWZCAwZNzTjEhYsOYWYrHKsLWOOuExQSnXPHr6g=="
       "\n-----END PUBLIC KEY-----\n");
   auto thrdPriv = privFromPem(
       "-----BEGIN PRIVATE KEY-----\n"
       "MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQgbiTVSRup/IaLXIvH\n"
       "qgsA/4UaAk39mbIe9/5Cx3m+A4ihRANCAAQEhhN0gTGxIbMxT6ZKGPEN4Xu+m+Ox\n"
       "cGky3DiVxoHkPFfGo81ZkIDBk3NOMSFiw5hZiscqwtY464TFBKdc8evq\n"
       "-----END PRIVATE KEY-----\n");

   uint32_t inviteId = 1;

   // THE CHAIN THESE CASES RUN ON: the tester's default packages and the
   // invite service's own package. The tester's default chain has no invite
   // service (the base system has none of its own: a network names the
   // package in its own set), so each case boots a chain that names it.
   // A billing service is there, and `transact` names it: Explorer, one of
   // the default packages, names the resource service's package, whose
   // installation tells `transact` that its account bills.
   // No package of a favor service is named, and the tree has none: the
   // account `favor` holds no code unless a case puts some there.
   std::vector<std::string> invitePackages()
   {
      auto packages = DefaultTestChain::defaultPackages();
      packages.push_back("InviteService");
      return packages;
   }

   // Whether anything in a trace was sent to `service`: an action of the
   // transaction, or any action called beneath one.
   const ActionTrace* sentTo(const ActionTrace& trace, AccountNumber service)
   {
      if (trace.action.service == service)
         return &trace;
      for (const auto& inner : trace.innerTraces)
         if (auto* called = std::get_if<ActionTrace>(&inner.inner))
            if (auto* found = sentTo(*called, service))
               return found;
      return nullptr;
   }
   const ActionTrace* sentTo(const TransactionTrace& trace, AccountNumber service)
   {
      for (const auto& top : trace.actionTraces)
         if (auto* found = sentTo(top, service))
            return found;
      return nullptr;
   }
}  // namespace

// Helper functions for tests
auto createInvite = [](auto& user, const auto& pubKey)
{
   Checksum256 fingerprint     = psibase::sha256(pubKey.data.data(), pubKey.data.size());
   auto        fingerprint_vec = std::vector<uint8_t>{fingerprint.begin(), fingerprint.end()};
   auto        payload         = InvPayload{
       .fingerprint = fingerprint_vec,
       .secret      = "",
   };
   auto                 packed = psio::to_pssz(payload);
   std::vector<uint8_t> packed_payload(packed.begin(), packed.end());

   return user.createInvite(++inviteId, packed_payload, 1, false, 0);
};

// - Auth
//    - Accounts can still create new accounts
SCENARIO("Auth")
{
   GIVEN("Chain with initialized invite system")
   {
      DefaultTestChain t{invitePackages()};

      auto alice    = t.from(t.addAccount("alice"_a));
      auto a        = alice.to<Accounts>();
      auto accounts = t.from(Accounts::service).to<Accounts>();

      THEN("Accounts can still create new accounts")
      {
         auto newAcc = accounts.newAccount(AccountNumber{"bob"}, AuthAny::service, NewAccountMode::requireNew);
         CHECK(newAcc.succeeded());
      }
   }
}

// - Creating an invite
//    - Alice can create an invite
//    - Alice cannot create another invite with the same key
//    - invited-sys cannot create an invite
SCENARIO("Creating an invite")
{
   GIVEN("Chain with initialized invite system")
   {
      DefaultTestChain t{invitePackages()};

      auto alice   = t.from(t.addAccount("alice"_a));
      auto bob     = t.from(t.addAccount("bob"_a));
      auto invited = t.from(Credentials::CREDENTIAL_SENDER);

      auto a = alice.to<Invite>();
      auto b = bob.to<Invite>();

      auto invitedKeys = KeyList{{invPub, invPriv}};
      auto i           = invited.with(invitedKeys).to<Invite>();

      THEN("Alice can create an invite")
      {
         CHECK(createInvite(a, invPub).succeeded());

         AND_THEN("Alice cannot create another invite with the same key")
         {
            CHECK(createInvite(a, invPub).failed("Credential already exists"));
         }
         AND_THEN("Alice can create another invite with a different key")
         {
            CHECK(createInvite(a, thrdPub).succeeded());
         }
      }
      THEN("Credential account cannot create an invite")
      {
         CHECK(createInvite(a, invPub).succeeded());
         CHECK(createInvite(i, userPub).failed("not allowed using this credential"));
      }
   }
}

// - Deleting an invite
//    - An invite can only be deleted by the creator
//    - A deleted invite no longer exists
SCENARIO("Deleting an invite")
{
   GIVEN("Chain with initialized invite system")
   {
      DefaultTestChain t{invitePackages()};

      auto alice = t.from(t.addAccount("alice"_a));
      auto bob   = t.from(t.addAccount("bob"_a));
      auto a     = alice.to<Invite>();
      auto b     = bob.to<Invite>();

      WHEN("Alice creates an invite")
      {
         auto id = createInvite(a, invPub).returnVal();

         THEN("Only alice can delete the invite")
         {
            CHECK(b.delInvite(id).failed(unauthDelete));
            CHECK(a.delInvite(id).succeeded());
         }
         AND_WHEN("Alice deletes the invite")
         {
            a.delInvite(id);

            THEN("The invite no longer exists")
            {
               CHECK(not a.getInvite(id).returnVal().has_value());
            }
         }
      }
   }
}

// - Expired invites
//    - Expired invites can no longer be accepted
//    - Expired invites can be specifically deleted by the creator
//       - In this case, only actually expired invites get deleted
SCENARIO("Expired invites")
{
   GIVEN("Chain with initialized invite system")
   {
      DefaultTestChain t{invitePackages()};
      t.setAutoBlockStart(false);

      auto alice   = t.from(t.addAccount("alice"_a));
      auto bob     = t.from(t.addAccount("bob"_a));
      auto charlie = t.from(t.addAccount("charlie"_a));

      t.setAuth<AuthSig::AuthSig>(bob.id, userPub);

      auto combinedKeyList = KeyList{{userPub, userPriv}, {invPub, invPriv}};

      auto a = alice.to<Invite>();
      auto b = bob.with(combinedKeyList).to<Invite>();

      WHEN("Alice creates an invite and it isn't expired")
      {
         auto id = createInvite(a, invPub).returnVal();

         int64_t oneWeek  = (60 * 60 * 24 * 7);
         int64_t passTime = oneWeek - 2;  // 2 seconds before expiration
         t.startBlock(passTime * 1000);

         // Add another invite that is not close to expiring
         auto id2 = createInvite(b, thrdPub).returnVal();

         AND_WHEN("It expires")
         {
            t.startBlock(1000);

            THEN("It cannot be accepted")
            {
               CHECK(b.accept(id).failed("Credential expired"));
            }
            THEN("It can be deleted by the creator")
            {
               CHECK(a.delInvite(id).succeeded());

               AND_THEN("Only the expired invite was deleted")
               {
                  CHECK(not a.getInvite(id).returnVal().has_value());
                  CHECK(b.getInvite(id2).returnVal().has_value());
               }
            }
         }
      }
   }
}

// - Accepting invites
//    - An invite can be accepted by a normal user
//    - An invite can be accepted by invited-sys in order to create a new account
//    - A normal user may not create a new account
//    - Invited-sys may not accept except by also creating a new account
//    - An accepted invite can be accepted again with a different account
//    - An accepted invite can be accepted again with a created account
//    - Accepting fails if:
//       - the invitekey doesn't exist
//       - the transaction is missing the specified invite pubkey claim
//       - the transaction is missing the specified invite pubkey proof
//       - the invite is rejected
//       - the inviteKey matches the newAccountKey
//       - it attempts to create 2 accounts from the same invite
SCENARIO("Accepting an invite")
{
   GIVEN("Chain with initialized invite system")
   {
      DefaultTestChain t{invitePackages()};

      auto alice   = t.from(t.addAccount("alice"_a));
      auto bob     = t.from(t.addAccount("bob"_a));
      auto charlie = t.from(t.addAccount("charlie"_a));
      auto invited = t.from(Credentials::CREDENTIAL_SENDER);
      auto rebecca = t.from(t.addAccount("rebecca"_a));

      t.setAuth<AuthSig::AuthSig>(bob.id, userPub);
      t.setAuth<AuthSig::AuthSig>(charlie.id, userPub);
      t.setAuth<AuthSig::AuthSig>(rebecca.id, userPub);

      auto userKeys        = KeyList{{userPub, userPriv}};
      auto combinedKeyList = KeyList{{userPub, userPriv}, {invPub, invPriv}};
      auto invitedKeys     = KeyList{{invPub, invPriv}};

      auto a = alice.to<Invite>();
      auto b = bob.with(combinedKeyList).to<Invite>();
      auto c = charlie.with(combinedKeyList).to<Invite>();
      auto i = invited.with(invitedKeys).to<Invite>();
      auto r = rebecca.with(combinedKeyList).to<Invite>();
      WHEN("Alice creates an invite")
      {
         auto id = createInvite(a, invPub).returnVal();

         THEN("The invite can be accepted by a normal user")
         {
            CHECK(b.accept(id).succeeded());
         }
         THEN("An invite can be used to create a new account")
         {
            CHECK(i.createAccount("alexandria"_a, userPub).succeeded());
            AND_THEN(
                "The invite can be accepted by the new account (tx also signed using credential)")
            {
               CHECK(r.accept(id).succeeded());
            }
            AND_THEN("The new account's inviter is the account that made the invite")
            {
               auto vserver = alice.to<VirtualServer>();
               CHECK(vserver.get_inviter("alexandria"_a).returnVal() ==
                     std::optional<AccountNumber>{alice.id});
               // The inviter was invited by nobody.
               CHECK(vserver.get_inviter(alice.id).returnVal() == std::nullopt);
               // Only `invite` says who invited whom.
               CHECK(vserver.set_inviter(bob.id, alice.id).failed("Unauthorized"));
            }
         }
         THEN("A hashed name requires the invite credential and its original recovery partner")
         {
            constexpr auto hashed = "abcdefghijklmnopqrstuvwx"_a;
            static_assert(hashed.isHashed());
            auto key     = AuthSig::KeySpec::of(userPub);
            auto invalid = AuthSig::KeySpec::of(invPub);
            CHECK(b.newNamed("abcdefghijklmnopqrstuvwx", key, key)
                      .failed("Only " + Credentials::CREDENTIAL_SENDER.str() + " can call newNamed"));
            CHECK(i.newNamed(hashed.str(), key, key).failed("expected a hashed account name"));
            CHECK(i.newNamed("abcdefghijklmnopqrstuvwx", key, invalid).failed(needUniquePubkey));
            REQUIRE(i.newNamed("abcdefghijklmnopqrstuvwx", key, key).succeeded());
            auto account = alice.to<Accounts>().getAccount(hashed).returnVal();
            REQUIRE(account.has_value());
            CHECK(account->displayName() == "abcdefghijklmnopqrstuvwx");
            auto record = alice.to<AuthSig::AuthSig>().getRecord(hashed).returnVal();
            REQUIRE(record.has_value());
            CHECK(record->partner == alice.id);
            CHECK(alice.to<VirtualServer>().get_inviter(hashed).returnVal() == alice.id);
            CHECK(i.createAccount("alexandria"_a, userPub).failed(outOfNewAccounts));
         }
         THEN("A normal user may not create a new account")
         {
            std::string error =
                "Only " + Credentials::CREDENTIAL_SENDER.str() + " can call createAccount";
            CHECK(b.createAccount("alexandria"_a, userPub).failed(error));
         }
         THEN("Credential account may not accept an invite")
         {
            CHECK(i.accept(id).failed("not allowed using this credential"));
         }
         WHEN("An invite is accepted with an existing account")
         {
            b.accept(id);

            THEN("An accepted invite can be accepted again with a different account")
            {
               CHECK(c.accept(id).succeeded());
            }
            THEN("An accepted invite can be accepted again with a created account")
            {
               CHECK(i.createAccount("alexandria"_a, userPub).succeeded());
               CHECK(r.accept(id).succeeded());
            }
         }
         THEN("Accepting fails if the transaction is missing the specified invite pubkey claim")
         {
            CHECK(bob.with(userKeys).to<Invite>().accept(id).failed(noActiveCredential));
         }
         THEN("Accepting fails if the transaction is missing the specified invite pubkey proof")
         {
            // Manually constructing the transaction to avoid adding the proper proof
            transactor<Invite> service(bob, Invite::service);
            auto               trx = t.makeTransaction({service.accept(id)});
            for (const auto& key : combinedKeyList)
            {
               // (the claim every signer forms for the key: the id of
               // the checker's code, read from the chain, and the key)
               trx.claims.push_back(t.keyClaim(key.first.data));
            }
            SignedTransaction signedTrx;
            signedTrx.transaction = psio::shared_pssz<Transaction>{trx};
            auto hash = t.hashToSign(signedTrx);
            auto key  = combinedKeyList[0];
            signedTrx.proofs.push_back(psio::to_pssz(sign(key.second, hash)));
            auto accept = t.pushTransaction(signedTrx);

            auto failed = [&](TransactionTrace& _t, std::string_view expected) -> bool
            {
               bool failed = (_t.error != std::nullopt);
               if (!failed)
               {
                  UNSCOPED_INFO("transaction succeeded, but was expected to fail");
                  return false;
               }

               bool hasException = (failed && _t.error.has_value());
               if (hasException)
               {
                  if (_t.error->find(expected.data()) != std::string::npos)
                  {
                     return true;
                  }
                  else
                  {
                     UNSCOPED_INFO("transaction was expected to fail with: \""
                                   << expected << "\", but it failed with: \"" << *_t.error
                                   << "\"\n");
                  }
               }

               return false;
            };

            CHECK(failed(accept, "proofs and claims must have same size"));
         }
         THEN("Accepting with create fails if the inviteKey matches the newAccountKey")
         {
            CHECK(i.createAccount("alexandria"_a, invPub).failed(needUniquePubkey));
         }
         THEN("Accepting fails if it would attempt to create 2 accounts from the same invite")
         {
            i.createAccount("alexandria"_a, userPub);
            CHECK(i.createAccount("christophe"_a, userPub).failed(outOfNewAccounts));
         }
      }
   }
}

// The history of an invite says who made it, who accepted it and which
// account it created: it is the inviter's to read, signed in to the invite
// service's own host (gofractally/psibase#2532). A request with no session,
// another account's session, and a request made through another app's host
// (`/proxy/invite/...`), whoever is signed in there, are refused.
TEST_CASE("An invite's history is answered to its inviter alone")
{
   DefaultTestChain t{invitePackages()};

   auto alice   = t.from(t.addAccount("alice"_a));
   auto bob     = t.from(t.addAccount("bob"_a));
   auto invited = t.from(Credentials::CREDENTIAL_SENDER);
   auto i       = invited.with(KeyList{{invPub, invPriv}}).to<Invite>();

   auto a  = alice.to<Invite>();
   auto id = createInvite(a, invPub).returnVal();
   REQUIRE(i.createAccount("alexandria"_a, userPub).succeeded());
   t.finishBlock();

   auto aliceToken = t.login(alice.id, Invite::service);
   auto bobToken   = t.login(bob.id, Invite::service);

   auto query = std::format(
       R"(query {{ history(inviteId: {}) {{ edges {{ node {{ inviteId actor event }} }} }} }})", id);
   auto ask = [&](std::optional<std::string_view> token, bool throughAnotherApp)
   {
      auto reply = throughAnotherApp
                       ? t.post(AccountNumber{"tokens"}, "/proxy/invite/graphql",
                                GraphQLBody{query}, token)
                       : t.post(Invite::service, "/graphql", GraphQLBody{query}, token);
      return std::string(reply.body.begin(), reply.body.end());
   };

   // The inviter: that it made the invite, and the account the invite created.
   auto told = ask(aliceToken, false);
   INFO(told);
   CHECK(told.find(R"("actor":"alice","event":"created")") != std::string::npos);
   CHECK(told.find(R"("actor":"alexandria","event":"accountRedeemed")") != std::string::npos);

   // Anybody else: refused, and told no event.
   struct Asker
   {
      std::string_view                who;
      std::optional<std::string_view> token;
      bool                            throughAnotherApp;
   };
   for (auto asker : {Asker{"nobody", std::nullopt, false}, Asker{"another account", bobToken, false},
                      Asker{"nobody, through another app", std::nullopt, true},
                      Asker{"the inviter, through another app", aliceToken, true}})
   {
      auto reply = ask(asker.token, asker.throughAnotherApp);
      INFO(asker.who << ": " << reply);
      CHECK(reply.find("permission denied") != std::string::npos);
      CHECK(reply.find("alexandria") == std::string::npos);
      CHECK(reply.find("\"event\"") == std::string::npos);
   }

   // An id that is no invite's has no inviter: nobody is answered.
   auto none = std::string{};
   {
      auto reply = t.post(Invite::service, "/graphql",
                          GraphQLBody{std::string{
                              "query { history(inviteId: 999999) { edges { node { event } } } }"}},
                          std::optional<std::string_view>{aliceToken});
      none = std::string(reply.body.begin(), reply.body.end());
   }
   INFO(none);
   CHECK(none.find("permission denied") != std::string::npos);
}

// GIFT INVITES, AND THE FAVOR ONE RECORDS.
//
// ON A NETWORK THAT KEEPS FAVORS (the account `favor` holds code), a gift
// invite's favor is `fuel + gift` in the smallest steps of the `favor`
// service's unit `PSI`, which has the network token's own 4 decimal places
// (`Invite::favorDecimals`). `favor` records the number it is given and
// scales nothing, so the number is made right here or nowhere: in a token of
// 4 places it is the token's own number, in a token of fewer places it is
// scaled up exactly, and in a token of more places no gift invite is made
// (nothing is rounded). `Invite::favorMax` is the most `favor` records as one
// amount, counted in those steps.
//
// ON A NETWORK WITH NO FAVOR SERVICE (the base system has none) a gift
// invite gives its fuel and its gift all the same: its record holds no
// favor (0), and using it calls nothing at `favor`. The cases for that are
// the last three of this file.
namespace
{
   // One PSI in the steps of favor's unit: also one of a token of 4 places.
   constexpr std::uint64_t psi = 10'000;

   // Each test runs with the inviter under a readable name and under a hashed
   // one (which `addAccount` registers with its spelling). Accounts are
   // compared by number.
   constexpr const char* inviters[] = {"alice", "abcdefghijklmnopqrstuvwx"};

   // The payload of an invite whose key is `pubKey`, with no secret.
   std::vector<uint8_t> payloadOf(const AuthSig::SubjectPublicKeyInfo& pubKey)
   {
      Checksum256 fingerprint = psibase::sha256(pubKey.data.data(), pubKey.data.size());
      auto        payload     = InvPayload{
          .fingerprint = std::vector<uint8_t>{fingerprint.begin(), fingerprint.end()},
          .secret      = "",
      };
      auto packed = psio::to_pssz(payload);
      return std::vector<uint8_t>(packed.begin(), packed.end());
   }

   // The account a favor service answers at.
   constexpr auto favorAccount = AccountNumber{"favor"};

   // A chain whose billing token has `places` decimal places. The inviter
   // issues it and has `deposit` of it (the token's smallest unit, and all
   // there is of it) on deposit with the invite service.
   //
   // THE TOKEN IS MADE HERE: the base system has no token of its own. It is
   // made with the tokens service's own actions, and named as the billing
   // token by `vserver` (`init_billing`). Billing is NOT switched on:
   // nothing is charged for a transaction, and a gift invite takes its fuel
   // and its gift from the deposit and nothing more (`getGiftCost` is 0).
   //
   // `keepsFavors`: whether the account `favor` holds code. The invite
   // service asks no more of it when an invite is made, and calls its
   // `invite_favor` when the invite is used. No favor service is in this
   // tree, so what is put there is the service that does nothing whatever it
   // is sent (Nop.wasm): the number the invite service reckons and what it
   // sends are the invite service's own, and those are what is read here.
   struct GiftChain
   {
      DefaultTestChain t{invitePackages()};
      AccountNumber    inviter;
      std::uint32_t    token = 0;

      auto invite() { return t.from(inviter).to<Invite>(); }

      GiftChain(const char*   name,
                std::uint8_t  places,
                std::uint64_t deposit,
                bool          keepsFavors = true)
          : inviter(t.addAccount(name))
      {
         if (keepsFavors)
            t.addService(favorAccount, "Nop.wasm");
         auto tokens = t.from(inviter).to<Tokens>();
         token       = tokens.create(Precision{places}, Quantity{deposit}).returnVal();
         // What `init_billing` asks of a token: its issuer gave up taking,
         // freezing and cancelling.
         REQUIRE(tokens
                     .setTokenConf(token, Tokens::TokenSettings::unrecallable |
                                              Tokens::TokenSettings::unfreezable |
                                              Tokens::TokenSettings::uncancellable)
                     .succeeded());
         REQUIRE(tokens.mint(token, Quantity{deposit}, psibase::Memo{""}).succeeded());
         REQUIRE(t.from(VirtualServer::service)
                     .to<VirtualServer>()
                     .init_billing(inviter, token)
                     .succeeded());
         REQUIRE(invite().openDeposits().succeeded());
         REQUIRE(tokens
                     .transfer(token, TokensAddress::own(inviter),
                               TokensAddress::held(Invite::service, inviter, Invite::kindDeposit),
                               Quantity{deposit}, psibase::Memo{""}, std::vector<std::uint8_t>{},
                               Tokens::TransferFlags{}, Tokens::Terms{})
                     .succeeded());
      }

      // The inviter makes a gift invite of `fuel` and `gift`, in the token's
      // smallest unit, with the key `pubKey`.
      auto gift(const AuthSig::SubjectPublicKeyInfo& pubKey,
                std::uint64_t                        fuel,
                std::uint64_t                        given)
      {
         return invite().giftInvite(++inviteId, payloadOf(pubKey), Quantity{fuel}, Quantity{given});
      }

      // The same as a host's sign-up makes it: no favor comes of it.
      auto host(const AuthSig::SubjectPublicKeyInfo& pubKey,
                std::uint64_t                        fuel,
                std::uint64_t                        given)
      {
         return invite().hostInvite(++inviteId, payloadOf(pubKey), Quantity{fuel}, Quantity{given});
      }

      // The record of the invite `id`, as its inviter is told it.
      std::optional<GiftRecord> record(std::uint32_t id)
      {
         return invite().getGift(id).returnVal();
      }

      // Whoever holds the invite's key makes the account `name` with it:
      // the one action, sent as the credentials' account and signed with
      // that key. The account's own key is `userPub`.
      auto use(AccountNumber name)
      {
         return t.from(Credentials::CREDENTIAL_SENDER)
             .with(KeyList{{invPub, invPriv}})
             .to<Invite>()
             .createAccount(name, userPub);
      }
   };
}  // namespace

// (The faults: the favor scaled up to 8 places, 10,000 times the token's
// number, as it was while `favorDecimals` was 8; the fuel or the gift alone;
// a record that names another account than its maker.)
TEST_CASE("A gift invite's favor is its fuel and its gift in the token's own 4 places")
{
   for (auto name : inviters)
   {
      INFO("the inviter is " << name);
      GiftChain c{name, 4, 1000 * psi};

      // 100.0001 of fuel and 50 as a gift.
      auto made = c.gift(invPub, 100 * psi + 1, 50 * psi);
      REQUIRE(made.succeeded());
      auto record = c.record(made.returnVal());
      REQUIRE(record.has_value());
      CHECK(record->inviter == c.inviter);
      // 150.0001 PSI: the token's own number, to the last step.
      CHECK(record->favor == 150 * psi + 1);
   }
}

// (The faults: a token of fewer places passed unscaled, or scaled to another
// number of places than 4; the size limit compared with the token's number
// and not with favor's steps, or off by one step.)
TEST_CASE("A token of fewer places is scaled up to the 4 places of favor's PSI, exactly")
{
   for (auto name : inviters)
   {
      INFO("the inviter is " << name);
      {
         // 2 places: one step of the token is 100 of PSI's. On deposit: the
         // most favor records as one amount, and the first invite's 1.75.
         const std::uint64_t most = Invite::favorMax / 100;
         GiftChain           c{name, 2, most + 175};

         auto made = c.gift(invPub, 125, 50);
         REQUIRE(made.succeeded());
         auto record = c.record(made.returnVal());
         REQUIRE(record.has_value());
         CHECK(record->favor == 17'500);

         // THE LIMIT IS COUNTED IN FAVOR'S STEPS: one step of the token past
         // it is refused, and the most is made and is favor's most.
         CHECK(c.gift(thrdPub, most, 1).failed(giftTooLarge));
         auto largest = c.gift(thrdPub, most - 1, 1);
         REQUIRE(largest.succeeded());
         auto top = c.record(largest.returnVal());
         REQUIRE(top.has_value());
         CHECK(top->favor == Invite::favorMax);
      }
      {
         // No places: one step of the token is a whole PSI.
         GiftChain c{name, 0, 1000};

         auto made = c.gift(invPub, 3, 4);
         REQUIRE(made.succeeded());
         auto record = c.record(made.returnVal());
         REQUIRE(record.has_value());
         CHECK(record->favor == 7 * psi);
      }
   }
}

// (The faults: a token of more places rounded or cut to 4; refused in the
// words of an amount that is too large; refused only where the amount is no
// whole number of PSI's steps; a host's invite, which records no favor,
// refused with it.)
TEST_CASE("In a token of more places than favor's PSI no gift invite is made: nothing is rounded")
{
   for (auto name : inviters)
   {
      for (std::uint8_t places : {5, 8})
      {
         INFO("the inviter is " << name << ", the token has " << int{places} << " places");
         GiftChain c{name, places, 1'000'000'000};
         // One step of PSI, in the token's steps.
         std::uint64_t step = 1;
         for (auto i = Invite::favorDecimals; i < places; ++i)
            step *= 10;

         // Less than one step of PSI.
         CHECK(c.gift(invPub, 1, 0).failed(giftFinerThanFavor));
         // It is the token's places that are refused, whatever the amount:
         // a whole number of PSI's steps too.
         CHECK(c.gift(invPub, 3 * step, 2 * step).failed(giftFinerThanFavor));
         // A host's invite records no favor: it is made in any token.
         CHECK(c.host(invPub, 3 * step, 2 * step).succeeded());
      }
   }
}

// (The faults: the limit counted in steps of 8 places, a ten-thousandth of
// this; the last step refused; no limit on the sum, so that the invite is
// refused for its deposit or not at all.)
TEST_CASE("The most a gift invite gives is the most favor records, in the 4 places of PSI")
{
   for (auto name : inviters)
   {
      INFO("the inviter is " << name);
      GiftChain c{name, 4, Invite::favorMax};

      // One step more than favor records as one amount.
      CHECK(c.gift(invPub, Invite::favorMax, 1).failed(giftTooLarge));
      // The most: 900,000,000,000 PSI.
      auto made = c.gift(invPub, Invite::favorMax - 1, 1);
      REQUIRE(made.succeeded());
      auto record = c.record(made.returnVal());
      REQUIRE(record.has_value());
      CHECK(record->favor == Invite::favorMax);
   }
}

// THE BOUND ON EACH OF THE TWO AMOUNTS, before they are added (`makeGift`):
// it is what keeps their sum from wrapping, and for a host's invite, which
// records no favor and so is never scaled, it is the only bound there is.
//
// (The faults: only the gift held to the bound, so that the largest fuel and
// a gift of 2 add up to 1 and an invite of one step is made; no bound.)
TEST_CASE("A fuel and a gift whose sum would wrap make no gift invite")
{
   for (auto name : inviters)
   {
      INFO("the inviter is " << name);
      GiftChain c{name, 4, 1000 * psi};

      // The largest 64-bit amount and 2 more: the sum wraps to 1.
      CHECK(c.gift(invPub, ~std::uint64_t{0}, 2).failed(giftTooLarge));
   }
}

// (The faults: the bound one step too wide; no bound: the invite is made,
// since the deposit holds it.)
TEST_CASE("A host's invite of one step more than favor records is refused")
{
   for (auto name : inviters)
   {
      INFO("the inviter is " << name);
      GiftChain c{name, 4, Invite::favorMax + 1};

      CHECK(c.host(invPub, Invite::favorMax + 1, 0).failed(giftTooLarge));
   }
}

// WHERE A NETWORK KEEPS FAVORS, the use of a person's gift invite tells
// `favor` once: the account made, its inviter, and the number the invite's
// record holds.
//
// (The faults: nothing sent; the number reckoned again when the invite is
// used, at another token's places; the two accounts the other way round.)
TEST_CASE("The use of a gift invite tells favor the newcomer, the inviter and the record's number")
{
   GiftChain c{"alice", 4, 1000 * psi};
   auto      made = c.gift(invPub, 100 * psi + 1, 50 * psi);
   REQUIRE(made.succeeded());
   auto newcomer = AccountNumber{"alexandria"};

   auto used = c.use(newcomer);
   INFO(used.trace().error.value_or(""));
   REQUIRE(used.succeeded());
   auto told = sentTo(used.trace(), favorAccount);
   REQUIRE(told != nullptr);
   CHECK(told->action.sender == Invite::service);
   CHECK(told->action.method == MethodNumber{"invite_favor"});
   // (its arguments, in the order the invite service declares them)
   auto sent = psio::from_pssz<std::tuple<AccountNumber, AccountNumber, std::uint64_t>>(
       told->action.rawData);
   CHECK(std::get<0>(sent) == newcomer);
   CHECK(std::get<1>(sent) == c.inviter);
   CHECK(std::get<2>(sent) == 150 * psi + 1);

   auto record = c.record(made.returnVal());
   REQUIRE(record.has_value());
   CHECK(record->state == GiftState::used);
   CHECK(record->favor == 150 * psi + 1);
}

// A NETWORK WITH NO FAVOR SERVICE: the account `favor` holds no code. A
// person's gift invite is made all the same, with what it gives and no
// favor on its record.
//
// (The faults: the invite refused for want of a favor service, as it was
// until this case; a favor reckoned and put on the record though nothing
// will ever keep it, which a page then shows as a favor on record.)
TEST_CASE("On a network with no favor service a gift invite is made, and its record holds no favor")
{
   for (auto name : inviters)
   {
      INFO("the inviter is " << name);
      GiftChain c{name, 4, 1000 * psi, false};

      auto made = c.gift(invPub, 100 * psi + 1, 50 * psi);
      REQUIRE(made.succeeded());
      auto record = c.record(made.returnVal());
      REQUIRE(record.has_value());
      CHECK(record->inviter == c.inviter);
      // A person's invite, not a host's: it is the network that keeps no favors.
      CHECK(!record->fromHost);
      CHECK(record->fuel.value == 100 * psi + 1);
      CHECK(record->gift.value == 50 * psi);
      CHECK(record->favor == 0);
      CHECK(record->state == GiftState::open);
   }
}

// With no favor to record there is nothing to round: the invite is made in
// a token of any number of places. Each of the two amounts is still held
// to the bound (`makeGift`), and an invite still gives something.
//
// (The faults: a token of more places than favor's unit refused where no
// favor is recorded; the bound on each amount dropped with the favor.)
TEST_CASE("With no favor service a gift invite is made in a token of any number of places")
{
   for (std::uint8_t places : {0, 5, 8})
   {
      INFO("the token has " << int{places} << " places");
      GiftChain c{"alice", places, 1'000'000'000, false};

      auto made = c.gift(invPub, 3, 2);
      REQUIRE(made.succeeded());
      auto record = c.record(made.returnVal());
      REQUIRE(record.has_value());
      CHECK(record->favor == 0);

      CHECK(c.gift(thrdPub, Invite::favorMax + 1, 0).failed(giftTooLarge));
      CHECK(c.gift(thrdPub, 0, Invite::favorMax + 1).failed(giftTooLarge));
      CHECK(c.gift(thrdPub, 0, 0).failed(giftEmpty));
   }
}

// THE USE OF SUCH AN INVITE makes the account and sends nothing to `favor`.
// An action sent to an account that holds no code fails its transaction: an
// invite whose use called `favor` could make no account on this network.
//
// (The faults: `favor` called whenever the invite is a person's, as it was;
// the account made but the record left open, or the account not told to
// the invite's own maker.)
TEST_CASE("The use of a gift invite of a network with no favor service makes the account and calls nothing at favor")
{
   for (auto name : inviters)
   {
      INFO("the inviter is " << name);
      GiftChain c{name, 4, 1000 * psi, false};
      auto      made = c.gift(invPub, 100 * psi, 50 * psi);
      REQUIRE(made.succeeded());
      auto newcomer = AccountNumber{"alexandria"};

      auto used = c.use(newcomer);
      INFO(used.trace().error.value_or(""));
      REQUIRE(used.succeeded());
      CHECK(sentTo(used.trace(), favorAccount) == nullptr);

      // The account is there, and stands by its inviter as any invited account does.
      auto account = c.t.from(c.inviter).to<AuthSig::AuthSig>().getRecord(newcomer).returnVal();
      REQUIRE(account.has_value());
      CHECK(account->partner == c.inviter);
      CHECK(c.t.from(c.inviter).to<VirtualServer>().get_inviter(newcomer).returnVal() ==
            std::optional<AccountNumber>{c.inviter});

      // The invite's record: used, the account told to its maker, no favor.
      auto record = c.record(made.returnVal());
      REQUIRE(record.has_value());
      CHECK(record->state == GiftState::used);
      CHECK(record->account == newcomer);
      CHECK(record->favor == 0);

      // It makes one account and no second.
      CHECK(c.use(AccountNumber{"alexander"}).failed(outOfNewAccounts));
   }
}

// WHO BILLS IS `transact`'S TO SAY, AND IT MAY SAY NOBODY.
//
// The invite service names no billing account. It asks `transact`
// (`getBillingService`) and calls the account that names, by the list in
// Invite.cpp ("what an invite service asks of the service that bills").
// Where `transact` names the null account NOBODY BILLS: an invite is made
// and used with no fuel and no reserve, an account is made, and nothing is
// asked of any billing account. That is a default chain of the base system:
// one with no billing service at all.
//
// THE CASES ABOVE are the ones where an account is named: on their chain
// the resource service's package is installed, its account `vserver` is the
// one `transact` names, and every fuel, reserve and inviter they read is
// read there.
//
// NO CASE NAMES A SECOND BILLING ACCOUNT, and this is what stops one. The
// only billing service of this tree is the resource service, and its code
// answers at one account: its `startBilling` (the call `transact` makes
// from inside `setBillingService`) refuses unless `transact` names the
// account `vserver`, and where it holds fuel it holds it as `vserver`. The
// same code put at another account cannot be named, and a service written
// here to stand for one would test itself. What does run for another
// account is the address a transfer of fuel is sent to: the last case.
namespace
{
   // The account the resource service's package installs it at. These
   // cases name it to ask whether it holds code and what it was told; the
   // invite service does not name it.
   constexpr auto resourceAccount = VirtualServer::service;

   // The tester's default packages without the one that names the resource
   // service's package (Explorer), and the invite service's own: a chain of
   // these has NO billing service.
   std::vector<std::string> nobodyBillsPackages()
   {
      auto packages = DefaultTestChain::defaultPackages();
      std::erase(packages, std::string{"Explorer"});
      packages.push_back("InviteService");
      return packages;
   }

   bool holdsCode(DefaultTestChain& t, AccountNumber account)
   {
      return t.kvGet<CodeRow>(CodeRow::db, codeKey(account)).has_value();
   }

   AccountNumber whoBills(DefaultTestChain& t, AccountNumber asker)
   {
      return t.from(asker).to<Transact>().getBillingService().returnVal();
   }

   // Whoever holds the invite's key makes the account `name` with it.
   auto useInvite(DefaultTestChain& t, AccountNumber name)
   {
      return t.from(Credentials::CREDENTIAL_SENDER)
          .with(KeyList{{invPub, invPriv}})
          .to<Invite>()
          .createAccount(name, userPub);
   }

   // The inviter on the new account's own record (`auth-sig`).
   std::optional<AccountNumber> partnerOf(DefaultTestChain& t, AccountNumber asker,
                                          AccountNumber account)
   {
      auto record = t.from(asker).to<AuthSig::AuthSig>().getRecord(account).returnVal();
      if (!record)
         return std::nullopt;
      return record->partner;
   }
}  // namespace

// A chain with no billing service: no code at `vserver`, so an action sent
// there fails its transaction. Every step below is therefore also the
// proof that nothing was sent there.
//
// (The faults: the invite service asking `vserver` whether billing is on,
// what an invite costs or which token it is paid in, as it did while it
// named that account: no invite could be made on such a chain; the new
// account's inviter told to `vserver`: no invite could be used.)
TEST_CASE("Where nobody bills an invite is made and used, and nothing is asked of a billing account")
{
   DefaultTestChain t{nobodyBillsPackages()};
   auto             alice = t.addAccount("alice"_a);
   auto             a     = t.from(alice).to<Invite>();

   REQUIRE(!holdsCode(t, resourceAccount));
   REQUIRE(whoBills(t, alice) == AccountNumber{});

   // An invite costs nothing
   auto cost = a.getInvCost(1);
   REQUIRE(cost.succeeded());
   CHECK(cost.returnVal().value == 0);
   auto giftCost = a.getGiftCost();
   REQUIRE(giftCost.succeeded());
   CHECK(giftCost.returnVal().value == 0);

   // It is made
   auto made = createInvite(a, invPub);
   INFO(made.trace().error.value_or(""));
   REQUIRE(made.succeeded());
   CHECK(sentTo(made.trace(), resourceAccount) == nullptr);

   // and used: the account is there, and stands by its inviter
   auto newcomer = AccountNumber{"alexandria"};
   auto used     = useInvite(t, newcomer);
   INFO(used.trace().error.value_or(""));
   REQUIRE(used.succeeded());
   CHECK(sentTo(used.trace(), resourceAccount) == nullptr);
   CHECK(partnerOf(t, alice, newcomer) == std::optional<AccountNumber>{alice});

   // It makes one account and no second
   CHECK(useInvite(t, AccountNumber{"alexander"}).failed(outOfNewAccounts));

   // An invite nobody used is taken back by its maker, and gives back nothing
   auto second = createInvite(a, thrdPub);
   REQUIRE(second.succeeded());
   auto taken = a.delInvite(second.returnVal());
   INFO(taken.trace().error.value_or(""));
   REQUIRE(taken.succeeded());
   CHECK(taken.returnVal().value == 0);
   CHECK(sentTo(taken.trace(), resourceAccount) == nullptr);

   // There is no token to put on deposit, and that is said in words
   CHECK(a.openDeposits().failed(billingTokenDNE));
}

// A gift invite where nobody bills GIVES NOTHING, and is made: there is no
// fuel on such a network and no token to give in. An amount above 0 is
// refused in words that say why, when the invite is made and not later.
//
// (The faults: the invite refused because it gives nothing, as it is where
// somebody bills: a host's sign-up could bring nobody in; an amount above 0
// taken, with no token it could be in; a favor reckoned of nothing.)
TEST_CASE("Where nobody bills a gift invite gives nothing: made with no amounts, used, and an amount refused")
{
   for (bool fromHost : {false, true})
   {
      INFO((fromHost ? "a host's invite" : "a person's invite"));
      DefaultTestChain t{nobodyBillsPackages()};
      auto             alice = t.addAccount("alice"_a);
      auto             a     = t.from(alice).to<Invite>();
      // A favor service is there: nothing is reckoned of nothing all the same
      t.addService(favorAccount, "Nop.wasm");

      REQUIRE(!holdsCode(t, resourceAccount));
      REQUIRE(whoBills(t, alice) == AccountNumber{});

      auto make = [&](const AuthSig::SubjectPublicKeyInfo& pubKey, std::uint64_t fuel,
                      std::uint64_t given)
      {
         if (fromHost)
            return a.hostInvite(++inviteId, payloadOf(pubKey), Quantity{fuel}, Quantity{given});
         return a.giftInvite(++inviteId, payloadOf(pubKey), Quantity{fuel}, Quantity{given});
      };

      CHECK(make(thrdPub, 1, 0).failed(nothingToGiveIn));
      CHECK(make(thrdPub, 0, 1).failed(nothingToGiveIn));

      auto made = make(invPub, 0, 0);
      INFO(made.trace().error.value_or(""));
      REQUIRE(made.succeeded());
      CHECK(sentTo(made.trace(), resourceAccount) == nullptr);
      auto record = a.getGift(made.returnVal()).returnVal();
      REQUIRE(record.has_value());
      CHECK(record->inviter == alice);
      CHECK(record->token == 0);
      CHECK(record->fuel.value == 0);
      CHECK(record->gift.value == 0);
      CHECK(record->favor == 0);
      CHECK(record->fromHost == fromHost);
      CHECK(record->state == GiftState::open);

      auto newcomer = AccountNumber{"alexandria"};
      auto used     = useInvite(t, newcomer);
      INFO(used.trace().error.value_or(""));
      REQUIRE(used.succeeded());
      CHECK(sentTo(used.trace(), resourceAccount) == nullptr);
      CHECK(sentTo(used.trace(), favorAccount) == nullptr);
      CHECK(partnerOf(t, alice, newcomer) == std::optional<AccountNumber>{alice});

      record = a.getGift(made.returnVal()).returnVal();
      REQUIRE(record.has_value());
      CHECK(record->state == GiftState::used);
      CHECK(record->account == newcomer);
   }
}

// THE CODE OF A BILLING SERVICE BEING THERE IS NOT ITS BILLING. On this
// chain the resource service is installed, and `transact` is then told
// that nobody bills (the null account). The invite service goes by what
// `transact` says: it asks the resource service nothing, though an action
// sent there would be answered.
//
// (The faults: the account `vserver` named in the invite service, as it
// was: it was asked whether billing is on and told the new account's
// inviter whoever `transact` named; "does `vserver` hold code" taken for
// who bills.)
TEST_CASE("Where transact names nobody the resource service is asked nothing, though its code is there")
{
   DefaultTestChain t{invitePackages()};
   auto             alice = t.addAccount("alice"_a);
   auto             a     = t.from(alice).to<Invite>();

   REQUIRE(holdsCode(t, resourceAccount));
   REQUIRE(whoBills(t, alice) == resourceAccount);
   REQUIRE(t.from(Transact::service).to<Transact>().setBillingService(AccountNumber{}).succeeded());
   REQUIRE(whoBills(t, alice) == AccountNumber{});

   auto made = createInvite(a, invPub);
   INFO(made.trace().error.value_or(""));
   REQUIRE(made.succeeded());
   CHECK(sentTo(made.trace(), resourceAccount) == nullptr);

   auto newcomer = AccountNumber{"alexandria"};
   auto used     = useInvite(t, newcomer);
   INFO(used.trace().error.value_or(""));
   REQUIRE(used.succeeded());
   CHECK(sentTo(used.trace(), resourceAccount) == nullptr);
   CHECK(partnerOf(t, alice, newcomer) == std::optional<AccountNumber>{alice});
   // Nobody was told who invited whom: there are no fees to share
   CHECK(t.from(alice).to<VirtualServer>().get_inviter(newcomer).returnVal() ==
         std::optional<AccountNumber>{});

   // A gift invite gives nothing here either
   auto gift = a.giftInvite(++inviteId, payloadOf(thrdPub), Quantity{0}, Quantity{0});
   INFO(gift.trace().error.value_or(""));
   REQUIRE(gift.succeeded());
   CHECK(sentTo(gift.trace(), resourceAccount) == nullptr);
   CHECK(a.giftInvite(++inviteId, payloadOf(userPub), Quantity{1}, Quantity{0})
             .failed(nothingToGiveIn));
}

// WHERE FUEL IS SENT, for whichever account bills: the fuel of an account
// and a named reserve of it are held BY THE ACCOUNT THAT BILLS (the trustee
// of the address), under the same two kinds and the same tag whoever that
// is. This is the widest seam that runs for an account of another name (see
// the note above the three cases).
//
// (The faults: the trustee left as `vserver` whatever account is given; a
// kind or a tag that changes with the account that bills.)
TEST_CASE("Fuel and a reserve are addressed to whichever account bills, by the same kinds and tag")
{
   auto other = AccountNumber{"fuel"};
   auto alice = AccountNumber{"alice"};
   REQUIRE(other != resourceAccount);

   auto ownThere = VirtualServer::fuelAddress(other, alice, {});
   auto ownHere  = VirtualServer::fuelAddress(alice);
   CHECK(ownThere.trustee == other);
   CHECK(ownHere.trustee == resourceAccount);
   CHECK(ownThere.beneficiary == alice);
   CHECK(ownThere.kind == ownHere.kind);
   CHECK(ownThere.tag == ownHere.tag);

   auto reserveThere = VirtualServer::fuelAddress(other, Credentials::CREDENTIAL_SENDER, "7");
   auto reserveHere  = VirtualServer::fuelAddress(Credentials::CREDENTIAL_SENDER, "7");
   CHECK(reserveThere.trustee == other);
   CHECK(reserveHere.trustee == resourceAccount);
   CHECK(reserveThere.beneficiary == Credentials::CREDENTIAL_SENDER);
   CHECK(reserveThere.kind == reserveHere.kind);
   CHECK(reserveThere.tag == reserveHere.tag);
   CHECK(reserveThere.kind != ownThere.kind);
}
