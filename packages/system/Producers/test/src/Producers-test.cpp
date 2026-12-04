#include <catch2/catch_all.hpp>
#include <map>
#include <psibase/DefaultTestChain.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/AuthAny.hpp>
#include <services/system/AuthDelegate.hpp>
#include <psio/json_value.hpp>
#include <services/system/Producers.hpp>
#include <services/system/SetCode.hpp>
#include <services/system/StagedTx.hpp>
#include <services/system/VerifyBls.hpp>
#include <services/system/VerifyK1.hpp>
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

   auto dana_keys =
       KeyPair{pubFromPem("-----BEGIN PUBLIC KEY-----\n"
                          "MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAEWdALpn+cGuD1klsSRXTdapYlG5mu\n"
                          "WgoALofZYufL838GRUo43UuoGzxu/mW5T6r9Ix4/qc4gH2B+Zc6VYw/pKQ==\n"
                          "-----END PUBLIC KEY-----\n"),
               privFromPem("-----BEGIN PRIVATE KEY-----\n"
                           "MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQg9h35bFuOZyB8i+GT\n"
                           "HEfwKktshavRCyzHq3X55sdfgs6hRANCAARZ0Aumf5wa4PWSWxJFdN1qliUbma5a\n"
                           "CgAuh9li58vzfwZFSjjdS6gbPG7+ZblPqv0jHj+pziAfYH5lzpVjD+kp\n"
                           "-----END PRIVATE KEY-----\n")};

   auto elena_keys =
       KeyPair{pubFromPem("-----BEGIN PUBLIC KEY-----\n"
                          "MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAEM3slPkmtyksK3oqx2FX8gdIzTGjV\n"
                          "rRo8o1cU24xxx8qven95ahpWwKSHvbtQlA54P6pY9Ixm7s+bDnniGPw1iQ==\n"
                          "-----END PUBLIC KEY-----\n"),
               privFromPem("-----BEGIN PRIVATE KEY-----\n"
                           "MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQgEbcmTuUFGjyAn0zd\n"
                           "7VKhIDZpswsI3m/5bMV+XoBQNTGhRANCAAQzeyU+Sa3KSwreirHYVfyB0jNMaNWt\n"
                           "GjyjVxTbjHHHyq96f3lqGlbApIe9u1CUDng/qlj0jGbuz5sOeeIY/DWJ\n"
                           "-----END PRIVATE KEY-----\n")};

   auto frank_keys =
       KeyPair{pubFromPem("-----BEGIN PUBLIC KEY-----"
                          "\nMFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAEBIYTdIExsSGzMU+mShjxDeF7vpvj"
                          "\nsXBpMtw4lcaB5DxXxqPNWZCAwZNzTjEhYsOYWYrHKsLWOOuExQSnXPHr6g=="
                          "\n-----END PUBLIC KEY-----\n"),
               privFromPem("-----BEGIN PRIVATE KEY-----\n"
                           "MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQgbiTVSRup/IaLXIvH\n"
                           "qgsA/4UaAk39mbIe9/5Cx3m+A4ihRANCAAQEhhN0gTGxIbMxT6ZKGPEN4Xu+m+Ox\n"
                           "cGky3DiVxoHkPFfGo81ZkIDBk3NOMSFiw5hZiscqwtY464TFBKdc8evq\n"
                           "-----END PRIVATE KEY-----\n")};

   auto gary_keys =
       KeyPair{pubFromPem("-----BEGIN PUBLIC KEY-----"
                          "\nMFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAEb/vyUN9kprmmbKW7PQBsvzhKU5/o"
                          "\n8KAzO0SdPjGJ9o+NpCPgqgARIGBciczQjA2rIglzNA4RmHmukKl7L8yXlA=="
                          "\n-----END PUBLIC KEY-----\n"),

               privFromPem("-----BEGIN PRIVATE KEY-----"
                           "\nMIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQgtOdty5dQ9bOx9DSP"
                           "\nHJFR1vOkzfz35Js+RqIsL/aUKcGhRANCAARv+/JQ32SmuaZspbs9AGy/OEpTn+jw"
                           "\noDM7RJ0+MYn2j42kI+CqABEgYFyJzNCMDasiCXM0DhGYea6QqXsvzJeU"
                           "\n-----END PRIVATE KEY-----\n")};

   Producer createProducer(AccountNumber name)
   {
      return Producer{.name = name, .auth = Claim{}};
   }
}  // namespace

// Tx can be staged on behalf of prods-strong and prods-weak
// Set the producers, verify they can be retrieved
// Tx is executed/rejected only once the threshold is reached in both CFT and BFT
SCENARIO("Producers")
{
   GIVEN("Regular chain")
   {
      DefaultTestChain t;

      // User accounts
      auto alice   = t.from(t.addAccount("alice"_a));
      auto bob     = t.from(t.addAccount("bob"_a));
      auto charlie = t.from(t.addAccount("charlie"_a));

      // Producer accounts
      auto dana       = t.from(t.addAccount("dana"_a));
      auto prod_dana  = createProducer(dana.id);
      auto elena      = t.from(t.addAccount("elena"_a));
      auto prod_elena = createProducer(elena.id);
      auto frank      = t.from(t.addAccount("frank"_a));
      auto prod_frank = createProducer(frank.id);
      auto gary       = t.from(t.addAccount("gary"_a));
      auto prod_gary  = createProducer(gary.id);

      // Other accounts
      auto producers = t.from("producers"_a);
      auto weak      = Producers::producerAccountWeak;
      auto strong    = Producers::producerAccountStrong;
      auto rando     = t.from(t.addAccount("rando"_a));

      // Alice requires prods-str
      REQUIRE(alice.to<AuthDelegate>().setOwner(strong).succeeded());
      REQUIRE(alice.to<Accounts>().setAuthServ(AuthDelegate::service).succeeded());

      // Bob requires prods-weak
      REQUIRE(bob.to<AuthDelegate>().setOwner(weak).succeeded());
      REQUIRE(bob.to<Accounts>().setAuthServ(AuthDelegate::service).succeeded());

      // Producer accounts use keys
      t.setAuth<AuthSig::AuthSig>(dana.id, dana_keys.first);
      t.setAuth<AuthSig::AuthSig>(elena.id, elena_keys.first);
      t.setAuth<AuthSig::AuthSig>(frank.id, frank_keys.first);
      t.setAuth<AuthSig::AuthSig>(gary.id, gary_keys.first);

      auto mintAction = [](AccountNumber acc)
      {
         return Action{.sender  = acc,
                       .service = Nft::service,
                       .method  = "mint"_m,
                       .rawData = psio::to_pssz(std::tuple())

         };
      };
      auto proposed = [&](AccountNumber acc) { return std::vector<Action>{mintAction(acc)}; };

      // The nft service lists an account's NFTs for that account alone. A
      // test reads the service's table itself, by its index by owner.
      auto getNfts = [](DefaultTestChain&, AccountNumber acc)
      {
         std::size_t count = 0;
         for ([[maybe_unused]] auto nft :
              Nft::Tables{Nft::service}.open<NftTable>().getIndex<1>().subindex(acc))
            ++count;
         return count;
      };

      t.startBlock();
      t.startBlock();

      THEN("Producers can be retrieved")
      {
         auto prods = alice.to<Producers>().getProducers().returnVal();
         REQUIRE(prods == std::vector<AccountNumber>{"firstprod"_a});
      }

      THEN("CFT Producer set can be changed")
      {
         auto newProds = std::vector<Producer>{prod_dana, prod_elena, prod_frank};
         REQUIRE(producers.to<Producers>().setProducers(newProds).succeeded());
         REQUIRE(alice.to<Producers>().getThreshold(weak).returnVal() == 1);
         REQUIRE(alice.to<Producers>().getThreshold(strong).returnVal() == 2);
      }

      WHEN("CFT Producer set changed")
      {
         auto newProds = std::vector<Producer>{prod_dana, prod_elena, prod_frank};
         producers.to<Producers>().setProducers(newProds);
         t.startBlock();
         t.startBlock();
         t.startBlock();

         THEN("Alice/bob has not minted any NFTs")
         {
            CHECK(getNfts(t, alice.id) == 0);
            CHECK(getNfts(t, bob.id) == 0);
         }

         THEN("Anyone can stage a tx for alice/bob")
         {
            auto proposeBob = rando.to<StagedTxService>().propose(proposed(bob.id), true);
            REQUIRE(proposeBob.succeeded());
            REQUIRE(getNfts(t, bob.id) == 0);
            auto proposeBobId = proposeBob.returnVal();

            auto proposeAlice = rando.to<StagedTxService>().propose(proposed(alice.id), true);
            REQUIRE(proposeAlice.succeeded());
            REQUIRE(getNfts(t, alice.id) == 0);
            auto proposeAliceId = proposeAlice.returnVal();

            AND_WHEN("One producer accepts bob's transaction")
            {
               auto txid = rando.to<StagedTxService>().get_staged_tx(proposeBobId).returnVal().txid;
               auto accept =
                   dana.with({dana_keys}).to<StagedTxService>().accept(proposeBobId, txid);
               REQUIRE(accept.succeeded());

               THEN("Bob (dependent on prods-weak) threshold was reached, so has minted an NFT")
               {
                  CHECK(getNfts(t, bob.id) == 1);
                  REQUIRE(rando.to<StagedTxService>()
                              .get_staged_tx(proposeBobId)
                              .failed("Unknown staged tx"));
               }
            }

            AND_WHEN("One producer accepts alice's transaction")
            {
               auto txid =
                   rando.to<StagedTxService>().get_staged_tx(proposeAliceId).returnVal().txid;
               auto accept =
                   dana.with({dana_keys}).to<StagedTxService>().accept(proposeAliceId, txid);
               REQUIRE(accept.succeeded());

               THEN(
                   "Alice (dependent on prods-str) threshold was not reached, so has not minted "
                   "an NFT")
               {
                  REQUIRE(getNfts(t, alice.id) == 0);
               }

               AND_THEN("A second producer accepts alice's transaction")
               {
                  auto accept2 =
                      elena.with({elena_keys}).to<StagedTxService>().accept(proposeAliceId, txid);
                  REQUIRE(accept2.succeeded());
                  REQUIRE(getNfts(t, alice.id) == 1);

                  REQUIRE(rando.to<StagedTxService>()
                              .get_staged_tx(proposeAliceId)
                              .failed("Unknown staged tx"));
               }
            }
         }
      }

      WHEN("BFT is used instead of CFT")
      {
         auto setConsensus = producers.to<Producers>().setConsensus(ConsensusData{
             BftConsensus{.producers = {prod_dana, prod_elena, prod_frank, prod_gary}}});
         REQUIRE(setConsensus.succeeded());

         t.startBlock();
         t.startBlock();
         t.startBlock();

         REQUIRE(rando.to<Producers>().getThreshold(weak).returnVal() == 2);
         REQUIRE(rando.to<Producers>().getThreshold(strong).returnVal() == 3);

         THEN("Alice/bob has not minted any NFTs")
         {
            CHECK(getNfts(t, alice.id) == 0);
            CHECK(getNfts(t, bob.id) == 0);
         }

         THEN("Anyone can stage a tx for alice/bob")
         {
            auto proposeBob = rando.to<StagedTxService>().propose(proposed(bob.id), true);
            REQUIRE(proposeBob.succeeded());
            REQUIRE(getNfts(t, bob.id) == 0);
            auto proposeBobId = proposeBob.returnVal();

            auto proposeAlice = rando.to<StagedTxService>().propose(proposed(alice.id), true);
            REQUIRE(proposeAlice.succeeded());
            REQUIRE(getNfts(t, alice.id) == 0);
            auto proposeAliceId = proposeAlice.returnVal();

            AND_WHEN("Two producers accept bob's transaction")
            {
               auto txid = rando.to<StagedTxService>().get_staged_tx(proposeBobId).returnVal().txid;
               auto accept =
                   dana.with({dana_keys}).to<StagedTxService>().accept(proposeBobId, txid);
               REQUIRE(accept.succeeded());
               CHECK(getNfts(t, bob.id) == 0);

               auto accept2 =
                   elena.with({elena_keys}).to<StagedTxService>().accept(proposeBobId, txid);
               REQUIRE(accept2.succeeded());

               THEN("Bob (dependent on prods-weak) threshold was reached, so has minted an NFT")
               {
                  CHECK(getNfts(t, bob.id) == 1);
                  REQUIRE(rando.to<StagedTxService>()
                              .get_staged_tx(proposeBobId)
                              .failed("Unknown staged tx"));
               }
            }

            AND_WHEN("Two producers accepts alice's transaction")
            {
               auto txid =
                   rando.to<StagedTxService>().get_staged_tx(proposeAliceId).returnVal().txid;
               auto accept =
                   dana.with({dana_keys}).to<StagedTxService>().accept(proposeAliceId, txid);
               REQUIRE(accept.succeeded());
               auto accept2 =
                   elena.with({elena_keys}).to<StagedTxService>().accept(proposeAliceId, txid);
               REQUIRE(accept2.succeeded());

               THEN(
                   "Alice (dependent on prods-str) threshold was not reached, so has not minted "
                   "an NFT")
               {
                  CHECK(getNfts(t, alice.id) == 0);
               }

               AND_WHEN("A third producer accepts alice's transaction")
               {
                  auto accept3 =
                      frank.with({frank_keys}).to<StagedTxService>().accept(proposeAliceId, txid);
                  REQUIRE(accept3.succeeded());
                  THEN(
                      "Alice (dependent on prods-str) threshold was reached, so has minted an "
                      "NFT")
                  {
                     CHECK(getNfts(t, alice.id) == 1);
                     REQUIRE(rando.to<StagedTxService>()
                                 .get_staged_tx(proposeAliceId)
                                 .failed("Unknown staged tx"));
                  }
               }
            }
         }
      }
   }
}

// Finality keys and the proof by one aggregated signature
// (gofractally/psibase#2399). The keys and their proofs of possession are
// those of the shared vectors, doc/consensus/vectors/bls.json.
namespace
{
   std::vector<char> fromHex(std::string_view hex)
   {
      auto digit = [](char c) { return c <= '9' ? c - '0' : c - 'a' + 10; };
      std::vector<char> result;
      for (std::size_t i = 0; i + 1 < hex.size(); i += 2)
         result.push_back(static_cast<char>(digit(hex[i]) * 16 + digit(hex[i + 1])));
      return result;
   }

   struct BlsKey
   {
      Claim claim;
      // The key's proof of possession for each account the file has one for
      std::map<AccountNumber, std::vector<char>> possession;

      const std::vector<char>& proofFor(AccountNumber account) const
      {
         return possession.at(account);
      }
   };

   // The keys "a", "b", ... of the vectors
   std::vector<BlsKey> blsKeys()
   {
      auto contents = readWholeFile("bls.json");
      auto document =
          psio::from_ijson<psio::json_value>(std::string{contents.data(), contents.size()});
      std::vector<BlsKey> result;
      for (const auto& key : *document.find("keys")->as_array())
      {
         BlsKey k{Claim{VerifyBls::service, fromHex(*key.find("public")->as_string())}, {}};
         for (const auto& p : *key.find("possessions")->as_array())
            k.possession[AccountNumber{*p.find("account")->as_string()}] =
                fromHex(*p.find("proof")->as_string());
         result.push_back(std::move(k));
      }
      return result;
   }

   StatusRow statusOf(TestChain& t)
   {
      return t.kvGet<StatusRow>(StatusRow::db, statusKey()).value();
   }

   const std::vector<Producer>& producersOf(const Consensus& c)
   {
      return std::visit([](const auto& c) -> const std::vector<Producer>& { return c.producers; },
                        c.data);
   }
}  // namespace

TEST_CASE("Producers: finality keys and the aggregated proof")
{
   DefaultTestChain t;
   auto             keys = blsKeys();
   REQUIRE(keys.size() >= 4);

   t.addService(VerifyBls::service, "VerifyBls.wasm");
   REQUIRE(t.from(SetCode::service)
               .to<SetCode>()
               .setFlags(VerifyBls::service, VerifyBls::serviceFlags)
               .succeeded());

   auto dana      = t.from(t.addAccount("dana"_a));
   auto elena     = t.from(t.addAccount("elena"_a));
   auto frank     = t.from(t.addAccount("frank"_a));
   auto gary      = t.from(t.addAccount("gary"_a));
   auto producers = t.from(Producers::service);
   auto none      = std::vector<char>{};
   auto bls       = std::optional{VerifyBls::service};
   auto noKey     = std::optional<Claim>{};

   auto prod = [&](AccountNumber name, std::optional<Claim> finality)
   { return Producer{.name = name, .auth = Claim{}, .finality = std::move(finality)}; };
   // `who` registers key `i` with its own proof for it
   auto reg = [&](auto& who, std::size_t i)
   { return who.template to<Producers>().regFinality(std::optional{keys[i].claim}, keys[i].proofFor(who.id)); };
   auto unreg = [&](auto& who)
   { return who.template to<Producers>().regFinality(std::optional<Claim>{}, none); };
   auto registered = [&](auto& who)
   { return who.template to<Producers>().getCandidate(who.id).returnVal()->finality; };

   // ---- Registering
   CHECK(reg(dana, 0).failed("Not a registered candidate"));
   REQUIRE(dana.to<Producers>().regCandidate(std::string{"https://dana"}, Claim{}).succeeded());
   REQUIRE(elena.to<Producers>().regCandidate(std::string{"https://elena"}, Claim{}).succeeded());
   REQUIRE(frank.to<Producers>().regCandidate(std::string{"https://frank"}, Claim{}).succeeded());
   REQUIRE(gary.to<Producers>().regCandidate(std::string{"https://gary"}, Claim{}).succeeded());

   // Another key's proof, no proof
   CHECK(dana.to<Producers>()
             .regFinality(std::optional{keys[0].claim}, keys[1].proofFor(dana.id))
             .failed("signature invalid"));
   CHECK(dana.to<Producers>().regFinality(std::optional{keys[0].claim}, none).failed(
       "signature invalid"));
   // A service that verifies nothing
   CHECK(dana.to<Producers>()
             .regFinality(std::optional{Claim{"nop"_a, keys[0].claim.rawData}},
                          keys[0].proofFor(dana.id))
             .failed("cannot be used for block production"));
   CHECK(!registered(dana));

   REQUIRE(reg(dana, 0).succeeded());
   REQUIRE(reg(elena, 1).succeeded());
   CHECK(registered(dana) == keys[0].claim);
   // Registering as a candidate again keeps it
   REQUIRE(dana.to<Producers>().regCandidate(std::string{"https://dana.example"}, Claim{}).succeeded());
   CHECK(registered(dana) == keys[0].claim);

   // ---- A proof is for one account, and a key has one holder
   // A proof is made for one account. Frank presents a key nobody holds
   // with the proof its holder made for dana: it is not a proof for frank.
   CHECK(frank.to<Producers>()
             .regFinality(std::optional{keys[2].claim}, keys[2].proofFor(dana.id))
             .failed("signature invalid"));
   // Dana's own key, with dana's proof (public since she used it): the key
   // is dana's.
   CHECK(frank.to<Producers>()
             .regFinality(std::optional{keys[0].claim}, keys[0].proofFor(dana.id))
             .failed("Finality key already registered by dana"));
   // With a proof of his own for it (the key's holder made one): the key
   // is dana's, whatever the proof.
   CHECK(reg(frank, 0).failed("Finality key already registered by dana"));
   CHECK(!registered(frank));
   // Registering one's own key again is nothing, with or without the proof
   REQUIRE(reg(dana, 0).succeeded());
   REQUIRE(dana.to<Producers>().regFinality(std::optional{keys[0].claim}, none).succeeded());
   // Dana takes another key: the old one is free, and frank may hold it
   REQUIRE(reg(dana, 3).succeeded());
   REQUIRE(reg(frank, 0).succeeded());
   CHECK(reg(dana, 0).failed("Finality key already registered by frank"));
   // Frank removes it, and dana takes it back
   REQUIRE(unreg(frank).succeeded());
   CHECK(!registered(frank));
   REQUIRE(reg(dana, 0).succeeded());
   // (dana's other key, the fourth, is free again)
   REQUIRE(reg(gary, 3).succeeded());
   CHECK(reg(frank, 3).failed("Finality key already registered by gary"));
   // A candidate that leaves frees its key
   REQUIRE(gary.to<Producers>().unregCand().succeeded());
   REQUIRE(reg(frank, 3).succeeded());
   REQUIRE(reg(frank, 2).succeeded());

   t.startBlock();

   // ---- Producers with finality keys
   // A key that was not registered, and one registered by another account
   REQUIRE(unreg(frank).succeeded());
   CHECK(producers.to<Producers>()
             .setProducers(std::vector<Producer>{prod(dana.id, keys[0].claim),
                                                 prod(frank.id, keys[2].claim)})
             .failed("is not the one it registered"));
   CHECK(producers.to<Producers>()
             .setProducers(std::vector<Producer>{prod(dana.id, keys[1].claim),
                                                 prod(elena.id, keys[1].claim)})
             .failed("is not the one it registered"));
   REQUIRE(reg(frank, 2).succeeded());

   auto withKeys = std::vector<Producer>{prod(dana.id, keys[0].claim), prod(elena.id, keys[1].claim),
                                         prod(frank.id, keys[2].claim)};
   // Without the aggregated proof a producer may have a key or not
   REQUIRE(producers.to<Producers>()
               .setProducers(std::vector<Producer>{prod(dana.id, keys[0].claim),
                                                   prod(elena.id, noKey)})
               .succeeded());
   t.startBlock();
   t.startBlock();
   t.startBlock();
   CHECK(!statusOf(t).consensus.next);
   CHECK(!statusOf(t).consensus.current.aggregateFinality);
   CHECK(producersOf(statusOf(t).consensus.current)[0].finality == keys[0].claim);
   CHECK(!producersOf(statusOf(t).consensus.current)[1].finality);

   // A producer may register another key: the consensus keeps the one it
   // was set with, and the producers can then only be set with the new one.
   REQUIRE(reg(dana, 3).succeeded());
   CHECK(producersOf(statusOf(t).consensus.current)[0].finality == keys[0].claim);
   CHECK(producers.to<Producers>().setProducers(withKeys).failed("is not the one it registered"));
   // The key she left is still hers in the consensus: nobody else takes it
   // (gary has a proof of his own for it), until the producers are set
   // again without it.
   REQUIRE(gary.to<Producers>().regCandidate(std::string{"https://gary"}, Claim{}).succeeded());
   CHECK(reg(gary, 0).failed("Finality key is still the key of producer dana"));
   REQUIRE(producers.to<Producers>()
               .setProducers(std::vector<Producer>{prod(dana.id, keys[3].claim),
                                                   prod(elena.id, noKey)})
               .succeeded());
   // (pending: the current consensus still names it)
   CHECK(reg(gary, 0).failed("Finality key is still the key of producer dana"));
   t.startBlock();
   t.startBlock();
   t.startBlock();
   REQUIRE(reg(gary, 0).succeeded());
   // and back, for what follows
   REQUIRE(unreg(gary).succeeded());
   REQUIRE(gary.to<Producers>().unregCand().succeeded());
   REQUIRE(reg(dana, 0).succeeded());
   REQUIRE(producers.to<Producers>()
               .setProducers(std::vector<Producer>{prod(dana.id, keys[0].claim),
                                                   prod(elena.id, noKey)})
               .succeeded());
   t.startBlock();
   t.startBlock();
   t.startBlock();

   // BFT, with a key for every producer
   REQUIRE(producers.to<Producers>().setConsensus(ConsensusData{BftConsensus{withKeys}}).succeeded());
   t.startBlock();
   t.startBlock();
   t.startBlock();
   CHECK(producersOf(statusOf(t).consensus.current) == withKeys);
   CHECK(!statusOf(t).consensus.current.aggregateFinality);

   // ---- The form of the proof
   CHECK(producers.to<Producers>().setFinality(std::optional{"nop"_a}).failed(
       Producers::aggregateFinalityEnabled ? "cannot be used for block production"
                                           : "cannot be chosen yet"));
   // One signature of each producer is what there is; saying so is fine.
   REQUIRE(producers.to<Producers>().setFinality(std::optional<AccountNumber>{}).succeeded());
   t.startBlock();
   t.startBlock();
   t.startBlock();
   CHECK(!statusOf(t).consensus.current.aggregateFinality);
   CHECK(producersOf(statusOf(t).consensus.current) == withKeys);

   if (!Producers::aggregateFinalityEnabled)
   {
      // No node proves or checks finality by one aggregated signature yet
      // (stage 4 of gofractally/psibase#2399): the service does not let a
      // consensus say that it is proved so. What follows, in the other
      // branch, is what holds once it does.
      CHECK(producers.to<Producers>().setFinality(bls).failed("cannot be chosen yet"));
      CHECK(!statusOf(t).consensus.next);
      return;
   }

   // The aggregated proof needs a key of every producer, and BFT
   REQUIRE(producers.to<Producers>()
               .setProducers(std::vector<Producer>{prod(dana.id, keys[0].claim),
                                                   prod(elena.id, noKey)})
               .succeeded());
   t.startBlock();
   t.startBlock();
   t.startBlock();
   CHECK(producers.to<Producers>().setFinality(bls).failed("has no finality key"));
   REQUIRE(producers.to<Producers>().setConsensus(ConsensusData{CftConsensus{withKeys}}).succeeded());
   t.startBlock();
   t.startBlock();
   t.startBlock();
   CHECK(producers.to<Producers>().setFinality(bls).failed("needs BFT consensus"));

   // The algorithm and the form of the proof, changed in one block: the
   // second change starts from the first.
   {
      transactor<Producers> p{Producers::service, Producers::service};
      REQUIRE(!t.pushTransaction(
                    t.makeTransaction({p.setConsensus(ConsensusData{BftConsensus{withKeys}}),
                                       p.setFinality(bls)}))
                   .error);
   }
   {
      auto next = statusOf(t).consensus.next;
      REQUIRE(!!next);
      CHECK(next->consensus.aggregateFinality == bls);
      CHECK(producersOf(next->consensus) == withKeys);
   }
   t.startBlock();
   t.startBlock();
   t.startBlock();
   CHECK(!statusOf(t).consensus.next);
   CHECK(statusOf(t).consensus.current.aggregateFinality == bls);
   CHECK(producersOf(statusOf(t).consensus.current) == withKeys);

   // ---- With the aggregated proof in force
   // Every producer of a new set has a key
   CHECK(producers.to<Producers>()
             .setProducers(std::vector<Producer>{prod(dana.id, keys[0].claim),
                                                 prod(elena.id, noKey)})
             .failed("has no finality key"));
   // Not under CFT
   auto two = std::vector<Producer>{prod(dana.id, keys[0].claim), prod(elena.id, keys[1].claim)};
   CHECK(producers.to<Producers>()
             .setConsensus(ConsensusData{CftConsensus{two}})
             .failed("needs BFT consensus"));
   // A new set keeps the form of the proof
   REQUIRE(producers.to<Producers>().setProducers(two).succeeded());
   CHECK(statusOf(t).consensus.next->consensus.aggregateFinality == bls);
   t.startBlock();
   t.startBlock();
   t.startBlock();
   CHECK(statusOf(t).consensus.current.aggregateFinality == bls);
   CHECK(producersOf(statusOf(t).consensus.current) == two);

   // And so does the node, when it is the node that changes the consensus:
   // a verify service is installed, which is part of it.
   t.addService("verify2"_a, "VerifyK1.wasm");
   REQUIRE(t.from(SetCode::service)
               .to<SetCode>()
               .setFlags("verify2"_a, VerifyK1::serviceFlags)
               .succeeded());
   t.startBlock();
   t.startBlock();
   t.startBlock();
   CHECK(statusOf(t).consensus.current.services.size() >= 2);
   CHECK(statusOf(t).consensus.current.aggregateFinality == bls);
   CHECK(producersOf(statusOf(t).consensus.current) == two);

   // Back to one signature of each producer
   REQUIRE(producers.to<Producers>().setFinality(std::optional<AccountNumber>{}).succeeded());
   t.startBlock();
   t.startBlock();
   t.startBlock();
   CHECK(!statusOf(t).consensus.current.aggregateFinality);
   CHECK(producersOf(statusOf(t).consensus.current) == two);
}
