#include <catch2/catch_all.hpp>
#include <psibase/DefaultTestChain.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/AuthAny.hpp>
#include <services/system/AuthSig.hpp>
#include <services/system/PrivateKeyInfo.hpp>
#include <services/system/Spki.hpp>
#include <services/system/StagedTx.hpp>
#include <services/user/Nft.hpp>

using namespace SystemService;
using namespace UserService;
using namespace psibase;

namespace
{
   auto pubFromPem = [](std::string param) {  //
      return AuthSig::SubjectPublicKeyInfo{AuthSig::parseSubjectPublicKeyInfo(param)};
   };

   auto privFromPem = [](std::string param) {  //
      return AuthSig::PrivateKeyInfo{AuthSig::parsePrivateKeyInfo(param)};
   };

   auto alice_keys =
       KeyPair{pubFromPem("-----BEGIN PUBLIC KEY-----\n"
                          "MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAEWdALpn+cGuD1klsSRXTdapYlG5mu\n"
                          "WgoALofZYufL838GRUo43UuoGzxu/mW5T6r9Ix4/qc4gH2B+Zc6VYw/pKQ==\n"
                          "-----END PUBLIC KEY-----\n"),
               privFromPem("-----BEGIN PRIVATE KEY-----\n"
                           "MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQg9h35bFuOZyB8i+GT\n"
                           "HEfwKktshavRCyzHq3X55sdfgs6hRANCAARZ0Aumf5wa4PWSWxJFdN1qliUbma5a\n"
                           "CgAuh9li58vzfwZFSjjdS6gbPG7+ZblPqv0jHj+pziAfYH5lzpVjD+kp\n"
                           "-----END PRIVATE KEY-----\n")};

   auto bob_keys =
       KeyPair{pubFromPem("-----BEGIN PUBLIC KEY-----\n"
                          "MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAEM3slPkmtyksK3oqx2FX8gdIzTGjV\n"
                          "rRo8o1cU24xxx8qven95ahpWwKSHvbtQlA54P6pY9Ixm7s+bDnniGPw1iQ==\n"
                          "-----END PUBLIC KEY-----\n"),
               privFromPem("-----BEGIN PRIVATE KEY-----\n"
                           "MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQgEbcmTuUFGjyAn0zd\n"
                           "7VKhIDZpswsI3m/5bMV+XoBQNTGhRANCAAQzeyU+Sa3KSwreirHYVfyB0jNMaNWt\n"
                           "GjyjVxTbjHHHyq96f3lqGlbApIe9u1CUDng/qlj0jGbuz5sOeeIY/DWJ\n"
                           "-----END PRIVATE KEY-----\n")};

   //{"data": {"nfts":{"edges":[{"node":{"id":2,"issuer":"alice","owner":"alice"}}]}}}
}  // namespace

// Tx can be staged on behalf of an account using auth-sig
// Tx is executed once the staged tx sender accepts it
// Tx is deleted without execution once tx sender rejects it
SCENARIO("AuthSig")
{
   GIVEN("Regular chain")
   {
      DefaultTestChain t;

      auto charlie = t.from(t.addAccount("charlie"_a));
      auto alice   = t.from(t.addAccount("alice"_a)).with({alice_keys});
      t.setAuth<AuthSig::AuthSig>(alice.id, alice_keys.first);
      auto bob = t.from(t.addAccount("bob"_a)).with({bob_keys});
      t.setAuth<AuthSig::AuthSig>(bob.id, bob_keys.first);

      auto mint         = Action{.sender  = alice.id,
                                 .service = Nft::service,
                                 .method  = "mint"_m,
                                 .rawData = psio::to_pssz(std::tuple())

      };
      auto proposedMint = std::vector<Action>{mint};

      auto creditNft = [](auto sender, auto receiver, auto nftId)
      {
         return Action{
             .sender  = sender,
             .service = Nft::service,
             .method  = "credit"_m,
             .rawData = psio::to_pssz(std::tuple(nftId, receiver, psibase::Memo{"Memo"}))};
      };

      // The nft service lists an account's NFTs for that account alone. A
      // test reads the service's table itself, by its index by owner.
      auto getNfts = [](DefaultTestChain&, AccountNumber acc) -> std::vector<uint32_t>
      {
         std::vector<uint32_t> ids;
         for (auto nft : Nft::Tables{Nft::service}.open<NftTable>().getIndex<1>().subindex(acc))
            ids.push_back(nft.id);
         return ids;
      };

      THEN("Alice has not minted any NFTs")
      {
         CHECK(getNfts(t, alice.id).size() == 0);
      }
      THEN("Alice can self-stage a tx, which auto-executes")
      {
         auto propose = alice.to<StagedTxService>().propose(proposedMint, true);
         REQUIRE(propose.succeeded());
         REQUIRE(getNfts(t, alice.id).size() == 1);
      }
      THEN("Bob can stage a tx for alice, which does not auto-execute")
      {
         auto propose = bob.to<StagedTxService>().propose(proposedMint, true);
         REQUIRE(propose.succeeded());
         REQUIRE(getNfts(t, alice.id).size() == 0);
      }
      WHEN("Bob stages a tx for alice")
      {
         auto id   = bob.to<StagedTxService>().propose(proposedMint, true).returnVal();
         auto txid = bob.to<StagedTxService>().get_staged_tx(id).returnVal().txid;

         THEN("Alice can accept it, executing it")
         {
            auto accept = alice.to<StagedTxService>().accept(id, txid);
            REQUIRE(accept.succeeded());
            REQUIRE(getNfts(t, alice.id).size() == 1);
         }
         THEN("Alice can reject it, deleting it")
         {
            auto reject = alice.to<StagedTxService>().reject(id, txid);
            REQUIRE(reject.succeeded());
            REQUIRE(getNfts(t, alice.id).size() == 0);
            REQUIRE(alice.to<StagedTxService>().get_staged_tx(id).failed("Unknown staged tx"));
         }
      }

      // Test atomic swaps
      WHEN("Alice and Bob have NFTs")
      {
         auto aliceMint = alice.to<Nft>().mint(std::nullopt);
         auto bobMint   = bob.to<Nft>().mint(std::nullopt);
         REQUIRE(aliceMint.succeeded());
         REQUIRE(bobMint.succeeded());
         auto aliceNfts = getNfts(t, alice.id);
         REQUIRE(aliceNfts.size() == 1);
         auto bobNfts = getNfts(t, bob.id);
         REQUIRE(bobNfts.size() == 1);

         auto aliceNftId = aliceMint.returnVal();
         auto bobNftId   = bobMint.returnVal();
         REQUIRE(aliceNfts[0] == aliceNftId);
         REQUIRE(bobNfts[0] == bobNftId);

         AND_WHEN("Alice proposes a swap")
         {
            auto proposed = alice.to<StagedTxService>().propose(
                std::vector<Action>{
                    creditNft(alice.id, bob.id, aliceNftId),  //
                    creditNft(bob.id, alice.id, bobNftId)     //
                },
                true);
            REQUIRE(proposed.succeeded());
            auto id = proposed.returnVal();

            THEN("The swap does not immediately execute")
            {
               REQUIRE(getNfts(t, alice.id) == std::vector{aliceNftId});
            }

            THEN("Bob can accept the swap")
            {
               auto txid   = bob.to<StagedTxService>().get_staged_tx(id).returnVal().txid;
               auto accept = bob.to<StagedTxService>().accept(id, txid);
               REQUIRE(accept.succeeded());

               REQUIRE(alice.to<Nft>().debit(bobNftId, Memo{""}).succeeded());
               REQUIRE(bob.to<Nft>().debit(aliceNftId, Memo{""}).succeeded());

               AND_THEN("The atomic swap is complete")
               {
                  REQUIRE(getNfts(t, alice.id) == std::vector{bobNftId});
                  REQUIRE(getNfts(t, bob.id) == std::vector{aliceNftId});
               }
            }
         }
      }
   }
}

SCENARIO("AuthSig::newAccount does not overwrite an existing account key")
{
   DefaultTestChain t;

   auto victim = t.from(t.addAccount("victim00"_a)).with({alice_keys});
   t.setAuth<AuthSig::AuthSig>(victim.id, alice_keys.first);

   auto attacker = t.from(t.addAccount("attacker"_a)).with({bob_keys});
   t.setAuth<AuthSig::AuthSig>(attacker.id, bob_keys.first);

   THEN("an attacker cannot take over the victim via newAccount")
   {
      using AuthSig::KeySpec;
      REQUIRE(attacker.to<AuthSig::AuthSig>()
                  .newAccount(victim.id, KeySpec::of(bob_keys.first), KeySpec::of(bob_keys.first),
                              std::nullopt)
                  .failed("account already exists"));

      REQUIRE(victim.to<AuthSig::AuthSig>().setActive(KeySpec::of(alice_keys.first)).succeeded());

      auto stolen = t.from(victim.id).with({bob_keys});
      REQUIRE(stolen.to<AuthSig::AuthSig>().setActive(KeySpec::of(bob_keys.first)).failed(""));
   }

   THEN("newNamed requires a canonical hashed primary name and never replaces its keys")
   {
      using AuthSig::KeySpec;
      constexpr auto hashed = "abcdefghijklmnopqrstuvwx"_a;
      static_assert(hashed.isHashed());
      auto key    = KeySpec::of(alice_keys.first);
      auto other  = KeySpec::of(bob_keys.first);
      auto create = attacker.to<AuthSig::AuthSig>();
      for (auto bad : {"newuser00", "abcdefghijklmnopqrstuvwx+1", "#ozfpdizuzqoya"})
         REQUIRE(create.newNamed(bad, key, key, std::nullopt).failed("expected a hashed account name"));
      REQUIRE(create.newAccount(hashed, key, key, std::nullopt).failed("invalid account name"));
      REQUIRE(create.newNamed("abcdefghijklmnopqrstuvwx", key, key, victim.id).succeeded());
      auto account = victim.to<Accounts>().getAccount(hashed).returnVal();
      REQUIRE(account.has_value());
      CHECK(numberedName(*account, *account) == "abcdefghijklmnopqrstuvwx");
      CHECK(account->authService == AuthSig::AuthSig::service);
      REQUIRE(create.newNamed("abcdefghijklmnopqrstuvwx", other, other, attacker.id)
                  .failed("account already exists"));
      auto record = create.getRecord(hashed).returnVal();
      REQUIRE(record.has_value());
      CHECK(record->partner == victim.id);
      CHECK(t.from(hashed).with({bob_keys}).to<AuthSig::AuthSig>().setActive(other).failed(""));
      CHECK(t.from(hashed).with({alice_keys}).to<AuthSig::AuthSig>().setActive(key).succeeded());
   }

   THEN("newAccount still creates a genuinely new account")
   {
      using AuthSig::KeySpec;
      REQUIRE(attacker.to<AuthSig::AuthSig>()
                  .newAccount("newuser00"_a, KeySpec::of(bob_keys.first),
                              KeySpec::of(bob_keys.first), std::nullopt)
                  .succeeded());
      auto fresh = t.from("newuser00"_a).with({bob_keys});
      REQUIRE(fresh.to<AuthSig::AuthSig>().setActive(KeySpec::of(bob_keys.first)).succeeded());
   }
}

// A NUMBERED NAME OF `auth-sig` IS NOBODY'S TO MAKE THERE. Accounts holds a
// numbered name to one rule: who asks for it is the name's base, or the
// base approved the name before in the same transaction. auth-sig makes an
// account by asking Accounts as itself, so for a numbered name of ITS OWN
// the first half of that rule would hold for whoever asked. It refuses
// such a name itself, before anything is kept, in the words Accounts has
// for a numbered name. (Its query service, `auth-sig+1`, is an account of
// auth-delg, made with the service's package: not through this action.)
// FAULT: any account has auth-sig make a numbered name of `auth-sig` on
// keys of the asker's choice.
TEST_CASE("auth-sig: no numbered name of its own is made")
{
   using AuthSig::KeySpec;
   DefaultTestChain t;
   auto             alice  = t.from(t.addAccount("alice"_a));
   auto             bob    = t.from(t.addAccount("bob"_a));
   const char*      words  = "Subaccounts can only be created by the primary account";
   const auto       key    = KeySpec::of(bob_keys.first);
   auto             keysOf = [&](AccountNumber account)
   { return bob.to<AuthSig::AuthSig>().getRecord(account).returnVal(); };
   auto asked = [&](auto& sender, AccountNumber name)
   { return sender.template to<AuthSig::AuthSig>().newAccount(name, key, key, std::nullopt); };

   // (numbers that are no account on any chain: `+1` is the query service
   // where the chain holds it)
   for (int sub : {2, 3, 255})
   {
      const AccountNumber name{AuthSig::AuthSig::service,
                               static_cast<AccountNumber::Subaccount>(sub)};
      REQUIRE(name.base() == AuthSig::AuthSig::service);
      REQUIRE(name.subaccount() == sub);
      REQUIRE(!bob.to<Accounts>().exists(name).returnVal());
      // THE FAULT
      CHECK(asked(alice, name).failed(words));
      CHECK(asked(bob, name).failed(words));
      CHECK(!bob.to<Accounts>().exists(name).returnVal());
      CHECK(!keysOf(name));
   }
   // (`+1` in the same words, whether or not it is an account)
   const AccountNumber first{AuthSig::AuthSig::service, AccountNumber::Subaccount{1}};
   CHECK(asked(alice, first).failed(words));
   CHECK(!keysOf(first));

   // A numbered name of ANOTHER account: refused by Accounts in the same
   // words, whoever asks, the base itself included (who asks Accounts
   // here is auth-sig, not the base). No keys stay.
   const AccountNumber ofAlice{alice.id, AccountNumber::Subaccount{1}};
   CHECK(asked(bob, ofAlice).failed(words));
   CHECK(asked(alice, ofAlice).failed(words));
   CHECK(!bob.to<Accounts>().exists(ofAlice).returnVal());
   CHECK(!keysOf(ofAlice));

   // (and a name that is no numbered name is made as before: one that is
   // its own number, as `newAccount` takes it)
   constexpr auto made = "holderone"_a;
   static_assert(!made.isHashed());
   REQUIRE(asked(alice, made).succeeded());
   CHECK(keysOf(made).has_value());
}
