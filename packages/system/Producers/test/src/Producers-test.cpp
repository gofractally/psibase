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
#include <services/system/VerifyBr1.hpp>
#include <services/system/VerifyK1.hpp>
#include <services/system/VerifyR1.hpp>
#include <services/test/CheckerStub.hpp>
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
         REQUIRE(rando.to<Producers>().getThreshold(weak).returnVal() == 1);
         REQUIRE(rando.to<Producers>().getThreshold(strong).returnVal() == 2);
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
   REQUIRE(dana.to<Producers>().regCandidate(std::string{"https://dana"}, Claim{}, none).succeeded());
   REQUIRE(elena.to<Producers>().regCandidate(std::string{"https://elena"}, Claim{}, none).succeeded());
   REQUIRE(frank.to<Producers>().regCandidate(std::string{"https://frank"}, Claim{}, none).succeeded());
   REQUIRE(gary.to<Producers>().regCandidate(std::string{"https://gary"}, Claim{}, none).succeeded());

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
   REQUIRE(dana.to<Producers>().regCandidate(std::string{"https://dana.example"}, Claim{}, none).succeeded());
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
   REQUIRE(gary.to<Producers>().regCandidate(std::string{"https://gary"}, Claim{}, none).succeeded());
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

// A candidate's key is proven, and producers are voted in and out one at a
// time (gofractally/psibase#2484).
namespace
{
   std::vector<char> hexOf(const psio::json_value& document, std::string_view member)
   {
      return fromHex(*document.find(member)->as_string());
   }

   // The claim of a key pair, under the default verify service for the key
   Claim claimOf(const KeyPair& keys)
   {
      const auto& spki = keys.first.data;
      return Claim{*verifierFor(std::span<const unsigned char>{spki}),
                   std::vector<char>(spki.begin(), spki.end())};
   }

   // What a node that holds the key answers to `psibase prove-key`: the
   // key's signature of the digest made for the account and the claim.
   std::vector<char> proofFor(AccountNumber account, const Claim& claim, const KeyPair& keys)
   {
      auto signature = AuthSig::sign(keys.second, Producers::candidateKeyDigest(account, claim));
      return std::vector<char>(signature.begin(), signature.end());
   }

   bool isVerifyService(TestChain& t, AccountNumber service)
   {
      auto row = t.kvGet<CodeRow>(CodeRow::db, codeKey(service));
      return row && (row->flags & CodeRow::isVerify);
   }

   std::vector<AccountNumber> names(const std::vector<Producer>& producers)
   {
      return producers | std::views::transform(&Producer::name) | std::ranges::to<std::vector>();
   }

   void settle(TestChain& t)
   {
      t.startBlock();
      t.startBlock();
      t.startBlock();
      REQUIRE(!statusOf(t).consensus.next);
   }
}  // namespace

TEST_CASE("Producers: a candidate's key is proven when it is registered")
{
   DefaultTestChain t;
   auto             none  = std::vector<char>{};
   auto             alice = t.from(t.addAccount("alice"_a));
   auto             bob   = t.from(t.addAccount("bob"_a));
   auto             dana  = t.from(t.addAccount("dana"_a));
   auto             elena = t.from(t.addAccount("elena"_a));
   auto registered        = [&](auto& who)
   { return who.template to<Producers>().getCandidate(who.id).returnVal(); };

   // The bytes signed by the Rust node for POST /native/admin/keys/prove.
   // Refresh with PSIBASE_WRITE_VECTORS=1 on the consensus_sim candidate_key
   // proof test, then copy doc/consensus/vectors/candidate-key.json here.
   auto contents = readWholeFile("candidate-key.json");
   auto vector = psio::from_ijson<psio::json_value>(std::string{contents.data(), contents.size()});
   Claim claim{AccountNumber{*vector.find("claim")->find("service")->as_string()},
               fromHex(*vector.find("claim")->find("rawData")->as_string())};
   auto  account = AccountNumber{*vector.find("account")->as_string()};
   auto  proof   = hexOf(vector, "proof");
   REQUIRE(account == alice.id);
   REQUIRE(claim.service == VerifyK1::service);
   CHECK(Producers::candidateKeyTag == *vector.find("tag")->as_string());
   CHECK(psio::to_pssz(claim) == hexOf(vector, "claimPacked"));
   {
      auto digest   = Producers::candidateKeyDigest(account, claim);
      auto expected = hexOf(vector, "digest");
      CHECK(std::vector<char>(digest.begin(), digest.end()) == expected);
   }
   REQUIRE(isVerifyService(t, VerifyK1::service));

   // ---- Registering
   // No proof; another signature; a proof made for another account
   CHECK(alice.to<Producers>()
             .regCandidate(std::string{"https://alice"}, claim, none)
             .failed("signature invalid"));
   {
      auto other = proof;
      other[5] ^= 1;
      CHECK(alice.to<Producers>()
                .regCandidate(std::string{"https://alice"}, claim, other)
                .failed("signature invalid"));
   }
   CHECK(bob.to<Producers>()
             .regCandidate(std::string{"https://bob"}, claim, proof)
             .failed("signature invalid"));
   // A service that verifies nothing, and one that does not exist
   CHECK(alice.to<Producers>()
             .regCandidate(std::string{"https://alice"}, Claim{Nft::service, claim.rawData}, proof)
             .failed("cannot be used for block production"));
   CHECK(alice.to<Producers>()
             .regCandidate(std::string{"https://alice"}, Claim{"nosuch"_a, claim.rawData}, proof)
             .failed("cannot be used for block production"));
   CHECK(!registered(alice));
   CHECK(!registered(bob));

   // The proof of the vector, for the account of the vector
   REQUIRE(alice.to<Producers>()
               .regCandidate(std::string{"https://alice"}, claim, proof)
               .succeeded());
   REQUIRE(!!registered(alice));
   CHECK(registered(alice)->claim == claim);
   CHECK(registered(alice)->proven);

   // The same key again, at another endpoint: nothing more to prove
   REQUIRE(alice.to<Producers>()
               .regCandidate(std::string{"https://alice.example"}, claim, none)
               .succeeded());
   CHECK(registered(alice)->endpoint == "https://alice.example");
   CHECK(registered(alice)->proven);

   // ---- No key
   CHECK(bob.to<Producers>()
             .regCandidate(std::string{"https://bob"}, Claim{}, proof)
             .failed("has nothing to prove"));
   REQUIRE(bob.to<Producers>().regCandidate(std::string{"https://bob"}, Claim{}, none).succeeded());
   CHECK(!registered(bob)->proven);
   // Giving the key up leaves nothing proven; taking it back needs the proof
   REQUIRE(alice.to<Producers>()
               .regCandidate(std::string{"https://alice"}, Claim{}, none)
               .succeeded());
   CHECK(!registered(alice)->proven);
   CHECK(alice.to<Producers>()
             .regCandidate(std::string{"https://alice"}, claim, none)
             .failed("signature invalid"));
   REQUIRE(alice.to<Producers>()
               .regCandidate(std::string{"https://alice"}, claim, proof)
               .succeeded());
   CHECK(registered(alice)->proven);

   // ---- The other verify services take the same digest: any 32 bytes,
   // not only the hash of a transaction.
   // secp256r1, by verify-r1
   {
      auto r1 = claimOf(dana_keys);
      REQUIRE(r1.service == VerifyR1::service);
      REQUIRE(isVerifyService(t, VerifyR1::service));
      CHECK(dana.to<Producers>()
                .regCandidate(std::string{"https://dana"}, r1, proofFor(elena.id, r1, dana_keys))
                .failed("signature invalid"));
      CHECK(dana.to<Producers>()
                .regCandidate(std::string{"https://dana"}, r1, proofFor(dana.id, r1, elena_keys))
                .failed("signature invalid"));
      REQUIRE(dana.to<Producers>()
                  .regCandidate(std::string{"https://dana"}, r1, proofFor(dana.id, r1, dana_keys))
                  .succeeded());
      CHECK(registered(dana)->proven);
   }
   // secp256r1, by verify-br1. The claim names the service, so its proof
   // is another than the one for verify-r1.
   {
      auto br1    = claimOf(elena_keys);
      br1.service = VerifyBr1::service;
      if (!isVerifyService(t, VerifyBr1::service))
      {
         t.addService(VerifyBr1::service, "VerifyBr1.wasm");
         REQUIRE(t.from(SetCode::service)
                     .to<SetCode>()
                     .setFlags(VerifyBr1::service, VerifyBr1::serviceFlags)
                     .succeeded());
      }
      CHECK(elena.to<Producers>()
                .regCandidate(std::string{"https://elena"}, br1,
                              proofFor(elena.id, claimOf(elena_keys), elena_keys))
                .failed("signature invalid"));
      REQUIRE(elena.to<Producers>()
                  .regCandidate(std::string{"https://elena"}, br1,
                                proofFor(elena.id, br1, elena_keys))
                  .succeeded());
      CHECK(registered(elena)->proven);
   }
}

// THE C++ BUILD TAKES A CHECKER'S `true` AND NOTHING ELSE
// (doc/consensus/claims-build.md, 3.3, "A caller by account takes `true`
// and nothing else"). The chain runs the Rust build of `producers`, which
// the case above holds to its checkers. Here the C++ build (Producers.wasm)
// runs under an account of its own: it keeps its candidates in that
// account's tables and sets nothing of the chain's consensus. The checker a
// claim names is code that answers what the proof asks for (CheckerStub).
// The faults this fails on: a build that takes "the checker did not abort"
// for "the checker accepted" proves the key for `false`, `02`, `01 00` and
// for no answer; one that reads the answer and does not look at its value
// proves it for `false`.
TEST_CASE("Producers, the C++ build: a key is proven only where its checker answers true")
{
   DefaultTestChain t;
   constexpr auto   cpp = AccountNumber{"producers2"};
   t.addService(cpp, "Producers.wasm");
   t.addService(TestService::CheckerStub::service, "CheckerStub.wasm",
                TestService::CheckerStub::flags);
   using Answer = TestService::CheckerStub::Answer;
   using TestService::CheckerStub;

   const auto alice = t.addAccount("alice"_a);
   auto       to    = [&] { return TestChain::ServiceUser<Producers>(t, alice, cpp, KeyList{}); };
   auto       proof = [](Answer answer) { return std::vector<char>{static_cast<char>(answer)}; };
   auto       row   = [&] { return to().getCandidate(alice).returnVal(); };

   // A CANDIDATE'S KEY (`regCandidate`, the checker's `verifySys`)
   const Claim claim{CheckerStub::service, {'a', ' ', 'k', 'e', 'y'}};
   auto        reg = [&](Answer answer)
   { return to().regCandidate(std::string{"https://alice"}, claim, proof(answer)); };
   const std::string_view noBool = "value returned from verifySys was not serialized as expected";

   CHECK(reg(CheckerStub::answersFalse).failed("the claim's code did not accept the proof"));
   CHECK(reg(CheckerStub::answersNothing).failed(noBool));
   CHECK(reg(CheckerStub::answersTwo).failed(noBool));
   CHECK(reg(CheckerStub::answersTrueAndMore).failed(noBool));
   // The checker's own abort is the refusal, as before.
   CHECK(reg(CheckerStub::abortsWithText).failed(CheckerStub::refusal));
   // An abort whose message is the one byte 01. What this line holds is the
   // NODE's telling an abort from an answer: a callee's abort ends the
   // action of a caller by account, whatever the message's bytes are. No
   // fault of `producers` can fail it (the caller never sees those bytes);
   // it is here so that the stand-in's every answer is seen at this door.
   CHECK(reg(CheckerStub::abortsWithTrue).failed(""));
   CHECK(!row().has_value());
   // `true`, the one byte 01: registered, and proven
   REQUIRE(reg(CheckerStub::answersTrue).succeeded());
   REQUIRE(row().has_value());
   CHECK(row()->proven);
   CHECK(row()->claim == claim);

   // A FINALITY KEY (`regFinality`, the checker's `verifyPop`)
   const Claim finality{CheckerStub::service, {'i', 't', 's', ' ', 'k', 'e', 'y'}};
   auto        regFinality = [&](Answer answer)
   { return to().regFinality(std::optional{finality}, proof(answer)); };
   const std::string_view noBoolPop =
       "value returned from verifyPop was not serialized as expected";

   CHECK(regFinality(CheckerStub::answersFalse)
             .failed("the claim's code did not accept the proof"));
   CHECK(regFinality(CheckerStub::answersNothing).failed(noBoolPop));
   CHECK(regFinality(CheckerStub::answersTwo).failed(noBoolPop));
   CHECK(regFinality(CheckerStub::answersTrueAndMore).failed(noBoolPop));
   CHECK(regFinality(CheckerStub::abortsWithText).failed(CheckerStub::refusal));
   CHECK(!row()->finality.has_value());
   REQUIRE(regFinality(CheckerStub::answersTrue).succeeded());
   CHECK(row()->finality == std::optional{finality});
}

TEST_CASE("Producers: only a candidate with a proven key is made a producer")
{
   DefaultTestChain t;
   auto             none      = std::vector<char>{};
   auto             dana      = t.from(t.addAccount("dana"_a));
   auto             elena     = t.from(t.addAccount("elena"_a));
   auto             frank     = t.from(t.addAccount("frank"_a));
   auto             gary      = t.from(t.addAccount("gary"_a));
   auto             rando     = t.from(t.addAccount("rando"_a));
   auto             producers = t.from(Producers::service);
   auto             kd        = claimOf(dana_keys);
   auto             ke        = claimOf(elena_keys);
   auto             kf        = claimOf(frank_keys);
   auto             kg        = claimOf(gary_keys);

   auto prod = [](AccountNumber name, Claim auth) { return Producer{.name = name, .auth = auth}; };
   auto reg  = [&](auto& who, const Claim& claim, const KeyPair& keys)
   {
      return who.template to<Producers>().regCandidate(std::string{"https://example"}, claim,
                                                       proofFor(who.id, claim, keys));
   };
   auto current = [&] { return producersOf(statusOf(t).consensus.current); };

   REQUIRE(reg(dana, kd, dana_keys).succeeded());
   REQUIRE(reg(elena, ke, elena_keys).succeeded());
   REQUIRE(reg(frank, kf, frank_keys).succeeded());
   t.startBlock();
   t.startBlock();

   // ---- The whole list (setProducers, setConsensus)
   // A key that is not the candidate's
   CHECK(producers.to<Producers>()
             .setProducers(std::vector<Producer>{prod(dana.id, kd), prod(elena.id, kg)})
             .failed("The key of elena is not one it registered with a proof"));
   CHECK(producers.to<Producers>()
             .setConsensus(ConsensusData{
                 BftConsensus{.producers = {prod(dana.id, kd), prod(elena.id, kg)}}})
             .failed("The key of elena is not one it registered with a proof"));
   // An account that has not registered, with a key
   CHECK(producers.to<Producers>()
             .setProducers(std::vector<Producer>{prod(dana.id, kd), prod(gary.id, kg)})
             .failed("The key of gary is not one it registered with a proof"));
   // Two producers with one key: gary holds frank's key too, and has shown it
   REQUIRE(reg(gary, kf, frank_keys).succeeded());
   CHECK(producers.to<Producers>()
             .setProducers(
                 std::vector<Producer>{prod(dana.id, kd), prod(frank.id, kf), prod(gary.id, kf)})
             .failed("Two producers have the same key"));
   CHECK(producers.to<Producers>()
             .setConsensus(ConsensusData{CftConsensus{
                 .producers = {prod(dana.id, kd), prod(frank.id, kf), prod(gary.id, kf)}}})
             .failed("Two producers have the same key"));
   CHECK(!statusOf(t).consensus.next);

   // Proven keys
   auto three = std::vector<Producer>{prod(dana.id, kd), prod(elena.id, ke), prod(frank.id, kf)};
   // One change at a time: in the block after the one that asked for a
   // change, the change is pending.
   t.setAutoBlockStart(false);
   t.startBlock();
   REQUIRE(producers.to<Producers>().setProducers(three).succeeded());
   t.startBlock();
   REQUIRE(!!statusOf(t).consensus.next);
   CHECK(producers.to<Producers>().setProducers(three).failed("a change of consensus is pending"));
   CHECK(producers.to<Producers>()
             .setConsensus(ConsensusData{BftConsensus{.producers = three}})
             .failed("a change of consensus is pending"));
   CHECK(producers.to<Producers>().addProducer(gary.id).failed("a change of consensus is pending"));
   CHECK(producers.to<Producers>().removeProducer(frank.id).failed(
       "a change of consensus is pending"));
   t.setAutoBlockStart(true);
   settle(t);
   CHECK(current() == three);


   // A producer keeps the key the consensus has for it, whatever it has
   // registered since: dana gives up her registration's key
   REQUIRE(dana.to<Producers>().regCandidate(std::string{"https://dana"}, Claim{}, none).succeeded());
   REQUIRE(producers.to<Producers>()
               .setProducers(std::vector<Producer>{prod(dana.id, kd), prod(elena.id, ke)})
               .succeeded());
   settle(t);
   // ... but no other key than that one
   CHECK(producers.to<Producers>()
             .setProducers(std::vector<Producer>{prod(dana.id, kg), prod(elena.id, ke)})
             .failed("The key of dana is not one it registered with a proof"));
   REQUIRE(reg(dana, kd, dana_keys).succeeded());

   // ---- One at a time (addProducer, removeProducer)
   CHECK(rando.to<Producers>().addProducer(frank.id).failed("sender must match service account"));
   CHECK(rando.to<Producers>().removeProducer(elena.id).failed(
       "sender must match service account"));
   CHECK(producers.to<Producers>().addProducer(rando.id).failed("rando is not a registered candidate"));
   CHECK(producers.to<Producers>().addProducer(elena.id).failed("elena is already a producer"));
   CHECK(producers.to<Producers>().removeProducer(frank.id).failed("frank is not a producer"));
   // Gary's proven key is frank's: fine while frank is out, and then not
   // both of them
   REQUIRE(producers.to<Producers>().addProducer(gary.id).succeeded());
   settle(t);
   CHECK(current() ==
         std::vector<Producer>{prod(dana.id, kd), prod(elena.id, ke), prod(gary.id, kf)});
   CHECK(producers.to<Producers>().addProducer(frank.id).failed("Two producers have the same key"));

   // A producer's new key is voted in: gary proves his own, and the
   // consensus has the old one until the producers add him again
   REQUIRE(reg(gary, kg, gary_keys).succeeded());
   CHECK(current()[2].auth == kf);
   REQUIRE(producers.to<Producers>().addProducer(gary.id).succeeded());
   settle(t);
   CHECK(current() ==
         std::vector<Producer>{prod(dana.id, kd), prod(elena.id, ke), prod(gary.id, kg)});
   CHECK(producers.to<Producers>().addProducer(gary.id).failed("gary is already a producer"));

   // Two changes asked for in one block: the second starts from the first
   {
      transactor<Producers> p{Producers::service, Producers::service};
      auto trx = t.makeTransaction({p.addProducer(frank.id), p.removeProducer(elena.id)});
      REQUIRE(!t.pushTransaction(trx).error);
   }
   settle(t);
   CHECK(current() ==
         std::vector<Producer>{prod(dana.id, kd), prod(gary.id, kg), prod(frank.id, kf)});

   // The last producer stays
   REQUIRE(producers.to<Producers>().removeProducer(gary.id).succeeded());
   settle(t);
   REQUIRE(producers.to<Producers>().removeProducer(frank.id).succeeded());
   settle(t);
   CHECK(producers.to<Producers>().removeProducer(dana.id).failed("The last producer cannot be removed"));

   // ---- A verify service the consensus does not have yet
   // Elena takes a key under a verify service installed in this block: she
   // can prove it at once (the service runs), and cannot be voted in until
   // the consensus has the service.
   t.setAutoBlockStart(false);
   t.startBlock();
   t.addService("verify2"_a, "VerifyR1.wasm");
   REQUIRE(t.from(SetCode::service)
               .to<SetCode>()
               .setFlags("verify2"_a, VerifyR1::serviceFlags)
               .succeeded());
   auto k2 = Claim{"verify2"_a, ke.rawData};
   REQUIRE(reg(elena, k2, elena_keys).succeeded());
   CHECK(producers.to<Producers>().addProducer(elena.id).failed(
       "a producer's claim names a verify service the chain does not have yet"));
   CHECK(producers.to<Producers>()
             .setProducers(std::vector<Producer>{prod(dana.id, kd), prod(elena.id, k2)})
             .failed("a producer's claim names a verify service the chain does not have yet"));
   t.setAutoBlockStart(true);
   settle(t);
   REQUIRE(producers.to<Producers>().addProducer(elena.id).succeeded());
   settle(t);
   CHECK(current() == std::vector<Producer>{prod(dana.id, kd), prod(elena.id, k2)});
}

TEST_CASE("Producers: two open proposals do not undo each other")
{
   DefaultTestChain t;
   auto             dana      = t.from(t.addAccount("dana"_a));
   auto             elena     = t.from(t.addAccount("elena"_a));
   auto             frank     = t.from(t.addAccount("frank"_a));
   auto             gary      = t.from(t.addAccount("gary"_a));
   auto             rando     = t.from(t.addAccount("rando"_a));
   auto             producers = t.from(Producers::service);
   auto             kd        = claimOf(dana_keys);
   auto             ke        = claimOf(elena_keys);
   auto             kf        = claimOf(frank_keys);
   auto             kg        = claimOf(gary_keys);

   auto prod = [](AccountNumber name, Claim auth) { return Producer{.name = name, .auth = auth}; };
   auto reg  = [&](auto& who, const Claim& claim, const KeyPair& keys)
   {
      return who.template to<Producers>().regCandidate(std::string{"https://example"}, claim,
                                                       proofFor(who.id, claim, keys));
   };
   auto current = [&] { return producersOf(statusOf(t).consensus.current); };

   REQUIRE(reg(dana, kd, dana_keys).succeeded());
   REQUIRE(reg(elena, ke, elena_keys).succeeded());
   REQUIRE(reg(frank, kf, frank_keys).succeeded());
   REQUIRE(reg(gary, kg, gary_keys).succeeded());
   // The producers' accounts sign their votes
   t.setAuth<AuthSig::AuthSig>(dana.id, dana_keys.first);
   t.setAuth<AuthSig::AuthSig>(elena.id, elena_keys.first);
   t.setAuth<AuthSig::AuthSig>(frank.id, frank_keys.first);
   t.setAuth<AuthSig::AuthSig>(gary.id, gary_keys.first);
   t.startBlock();
   t.startBlock();

   // Three producers; and, as on a chain that was booted, the account of
   // the producers' service is the producers' own (more than half of them
   // here, under CFT).
   REQUIRE(producers.to<Producers>()
               .setProducers(
                   std::vector<Producer>{prod(dana.id, kd), prod(elena.id, ke), prod(frank.id, kf)})
               .succeeded());
   REQUIRE(producers.to<AuthDelegate>().setOwner(Producers::producerAccountStrong).succeeded());
   settle(t);

   // Two proposals, both open: one more producer, one less.
   auto action = [](MethodNumber method, AccountNumber name)
   {
      return std::vector<Action>{Action{.sender  = Producers::service,
                                        .service = Producers::service,
                                        .method  = method,
                                        .rawData = psio::to_pssz(std::tuple(name))}};
   };
   auto propose = [&](MethodNumber method, AccountNumber name)
   {
      auto proposed = rando.to<StagedTxService>().propose(action(method, name), true);
      REQUIRE(proposed.succeeded());
      return proposed.returnVal();
   };
   auto accept = [&](auto& who, const KeyPair& keys, uint32_t id)
   {
      auto txid = rando.template to<StagedTxService>().get_staged_tx(id).returnVal().txid;
      REQUIRE(who.with({keys}).template to<StagedTxService>().accept(id, txid).succeeded());
   };
   auto add    = propose("addProducer"_m, gary.id);
   auto remove = propose("removeProducer"_m, frank.id);

   // One vote of three decides nothing
   accept(dana, dana_keys, add);
   CHECK(!statusOf(t).consensus.next);
   // The second passes the first proposal
   accept(elena, elena_keys, add);
   settle(t);
   CHECK(names(current()) == std::vector<AccountNumber>{dana.id, elena.id, frank.id, gary.id});
   CHECK(current()[3].auth == kg);

   // The other proposal was made when there were three producers. It runs
   // on the four there are now (three of four vote for it), and gary stays.
   accept(dana, dana_keys, remove);
   accept(elena, elena_keys, remove);
   CHECK(!statusOf(t).consensus.next);
   accept(gary, gary_keys, remove);
   settle(t);
   CHECK(current() ==
         std::vector<Producer>{prod(dana.id, kd), prod(elena.id, ke), prod(gary.id, kg)});
}

// The producers' authority over a transaction is proven by the producers'
// ACCOUNTS (gofractally/psibase#2536): each current producer's own auth
// service is asked, with the transaction's claims, and those that say yes
// are counted against the threshold. A key that signs blocks signs blocks
// and nothing else: its claim in a transaction counts for nothing, and
// neither does its absence (gofractally/psibase#2538).
namespace
{
   // An account under the producers' authority, as `root` is on a chain
   // that was booted: auth-delegate, owned by `owner` (one of the two
   // accounts of the producers).
   auto ruledBy(DefaultTestChain& t, const char* name, AccountNumber owner)
   {
      auto account = t.from(t.addAccount(name));
      REQUIRE(account.to<AuthDelegate>().setOwner(owner).succeeded());
      REQUIRE(account.to<Accounts>().setAuthServ(AuthDelegate::service).succeeded());
      return account;
   }

   // Whether a transaction of `who` with the signatures of `keys` is taken.
   // Refused, it is refused by transact for want of authority, not by
   // something else on the way.
   bool acts(auto& who, const KeyList& keys)
   {
      auto trace = who.with(keys).template to<Nft>().mint(std::nullopt);
      if (trace.succeeded())
         return true;
      REQUIRE(trace.failed("Authorization for " + who.id.str() + " -> nft::mint failed"));
      return false;
   }

   Producer keyless(AccountNumber name)
   {
      return Producer{.name = name, .auth = Claim{}};
   }
}  // namespace

TEST_CASE("Producers: one producer's authority is its account's, not its block key's")
{
   DefaultTestChain t;
   auto             dana      = t.from(t.addAccount("dana"_a));
   auto             producers = t.from(Producers::service);
   auto             root      = ruledBy(t, "ruled", Producers::producerAccountStrong);
   // dana's account is on dana's key; the key it signs blocks with is another
   t.setAuth<AuthSig::AuthSig>(dana.id, dana_keys.first);

   SECTION("with a block key")
   {
      auto block = claimOf(gary_keys);
      REQUIRE(dana.with({dana_keys})
                  .to<Producers>()
                  .regCandidate(std::string{"https://example"}, block,
                                proofFor(dana.id, block, gary_keys))
                  .succeeded());
      REQUIRE(producers.to<Producers>()
                  .setProducers(std::vector<Producer>{Producer{.name = dana.id, .auth = block}})
                  .succeeded());
      settle(t);

      // (a) the account's key alone
      CHECK(acts(root, {dana_keys}));
      // (b) the block key alone
      CHECK(!acts(root, {gary_keys}));
      // (c) nothing
      CHECK(!acts(root, {}));
      // The block key adds nothing and takes nothing away
      CHECK(acts(root, {dana_keys, gary_keys}));
   }

   SECTION("without a block key")
   {
      REQUIRE(
          producers.to<Producers>().setProducers(std::vector<Producer>{keyless(dana.id)}).succeeded());
      settle(t);

      // (c) a producer that signs no blocks does not open the chain
      CHECK(!acts(root, {}));
      CHECK(!acts(root, {gary_keys}));
      CHECK(acts(root, {dana_keys}));
   }
}

// A chain booted without keys (a test chain): its producer's account is on
// auth-any, and it is that account's auth service which accepts an
// unsigned transaction, not the lack of a block key.
TEST_CASE("Producers: a keyless test chain is open while its producer's account is on auth-any")
{
   DefaultTestChain t;
   auto             root     = ruledBy(t, "ruled", Producers::producerAccountStrong);
   auto             producer = AccountNumber{"firstprod"};
   t.startBlock();
   REQUIRE(producersOf(statusOf(t).consensus.current) ==
           std::vector<Producer>{keyless(producer)});
   REQUIRE(t.from(Accounts::service).to<Accounts>().getAuthOf(producer).returnVal() ==
           AuthAny::service);

   CHECK(acts(root, {}));
   // A signature nobody asked for (a key that is no account's here) is
   // checked and then not needed: the transaction is taken ...
   CHECK(acts(root, {gary_keys}));
   CHECK(acts(root, {gary_keys, frank_keys}));
   // ... but a claim whose signature is not one of its key is refused,
   // needed or not.
   {
      auto bad = t.signTransaction(
          t.makeTransaction({transactor<Nft>{root.id, Nft::service}.mint(std::nullopt)}),
          {gary_keys});
      REQUIRE(bad.proofs.size() == 1);
      auto& proof = bad.proofs[0];
      proof[proof.size() / 2] ^= 1;
      auto trace = t.pushTransaction(bad);
      REQUIRE(trace.error.has_value());
      CHECK(trace.error->find("Authorization for") == std::string::npos);
   }

   // The producer's account takes a key: nothing else changes, and the
   // producer still signs no blocks.
   t.setAuth<AuthSig::AuthSig>(producer, dana_keys.first);
   REQUIRE(producersOf(statusOf(t).consensus.current) ==
           std::vector<Producer>{keyless(producer)});
   CHECK(!acts(root, {}));
   CHECK(!acts(root, {gary_keys}));
   CHECK(acts(root, {dana_keys}));
}

TEST_CASE("Producers: the producers' accounts that agree are counted against the threshold")
{
   DefaultTestChain t;
   auto             dana      = t.from(t.addAccount("dana"_a));
   auto             elena     = t.from(t.addAccount("elena"_a));
   auto             frank     = t.from(t.addAccount("frank"_a));
   auto             gary      = t.from(t.addAccount("gary"_a));
   auto             rando     = t.from(t.addAccount("rando"_a));
   auto             producers = t.from(Producers::service);
   auto             strong    = Producers::producerAccountStrong;
   auto             weak      = Producers::producerAccountWeak;
   auto             byStrong  = ruledBy(t, "ruled", strong);
   auto             byWeak    = ruledBy(t, "weakly", weak);
   t.setAuth<AuthSig::AuthSig>(dana.id, dana_keys.first);
   t.setAuth<AuthSig::AuthSig>(elena.id, elena_keys.first);
   t.setAuth<AuthSig::AuthSig>(frank.id, frank_keys.first);
   t.setAuth<AuthSig::AuthSig>(gary.id, gary_keys.first);
   using Names = std::vector<AccountNumber>;

   SECTION("three producers, CFT")
   {
      REQUIRE(producers.to<Producers>()
                  .setProducers(std::vector<Producer>{keyless(dana.id), keyless(elena.id),
                                                      keyless(frank.id)})
                  .succeeded());
      settle(t);
      REQUIRE(rando.to<Producers>().getThreshold(strong).returnVal() == 2);
      REQUIRE(rando.to<Producers>().getThreshold(weak).returnVal() == 1);

      // (d) two of three meet the strong threshold, one does not
      CHECK(!acts(byStrong, {}));
      CHECK(!acts(byStrong, {dana_keys}));
      CHECK(!acts(byStrong, {frank_keys}));
      CHECK(acts(byStrong, {dana_keys, elena_keys}));
      CHECK(acts(byStrong, {elena_keys, frank_keys}));
      CHECK(acts(byStrong, {dana_keys, elena_keys, frank_keys}));
      // An account that is no producer's adds nothing
      CHECK(!acts(byStrong, {dana_keys, gary_keys}));
      // The weak threshold: one, and not none
      CHECK(!acts(byWeak, {}));
      CHECK(!acts(byWeak, {gary_keys}));
      CHECK(acts(byWeak, {frank_keys}));

      // (g) what accepts a staged transaction agrees with it
      auto staged = [&](AccountNumber account, Names accepters)
      { return rando.to<Producers>().isAuthSys(account, accepters).returnVal(); };
      CHECK(!staged(strong, Names{}));
      CHECK(!staged(strong, Names{dana.id}));
      CHECK(staged(strong, Names{dana.id, elena.id}));
      CHECK(staged(strong, Names{elena.id, frank.id}));
      CHECK(!staged(strong, Names{dana.id, gary.id}));
      CHECK(!staged(weak, Names{}));
      CHECK(!staged(weak, Names{gary.id}));
      CHECK(staged(weak, Names{frank.id}));
      // ... and so does what rejects one: as many as leave too few to accept
      auto rejected = [&](AccountNumber account, Names rejecters)
      { return rando.to<Producers>().isRejectSys(account, rejecters).returnVal(); };
      CHECK(!rejected(strong, Names{dana.id}));
      CHECK(rejected(strong, Names{dana.id, elena.id}));
      CHECK(!rejected(weak, Names{dana.id, elena.id}));
      CHECK(rejected(weak, Names{dana.id, elena.id, frank.id}));
   }

   SECTION("four producers, BFT")
   {
      REQUIRE(producers.to<Producers>()
                  .setConsensus(ConsensusData{BftConsensus{
                      .producers = {keyless(dana.id), keyless(elena.id), keyless(frank.id),
                                    keyless(gary.id)}}})
                  .succeeded());
      settle(t);
      REQUIRE(rando.to<Producers>().getThreshold(strong).returnVal() == 3);
      REQUIRE(rando.to<Producers>().getThreshold(weak).returnVal() == 2);

      CHECK(!acts(byStrong, {dana_keys, elena_keys}));
      CHECK(acts(byStrong, {dana_keys, elena_keys, gary_keys}));
      CHECK(!acts(byWeak, {frank_keys}));
      CHECK(acts(byWeak, {frank_keys, gary_keys}));
   }
}

TEST_CASE("Producers: a producer's account that is another account's is asked through it")
{
   DefaultTestChain t;
   auto             dana      = t.from(t.addAccount("dana"_a));
   auto             elena     = t.from(t.addAccount("elena"_a));
   auto             frank     = t.from(t.addAccount("frank"_a));
   auto             holder    = t.from(t.addAccount("holder"_a));
   auto             producers = t.from(Producers::service);
   auto             root      = ruledBy(t, "ruled", Producers::producerAccountStrong);
   // dana's account is holder's, and holder's key is gary's
   t.setAuth<AuthSig::AuthSig>(holder.id, gary_keys.first);
   REQUIRE(dana.to<AuthDelegate>().setOwner(holder.id).succeeded());
   REQUIRE(dana.to<Accounts>().setAuthServ(AuthDelegate::service).succeeded());
   t.setAuth<AuthSig::AuthSig>(elena.id, elena_keys.first);

   auto three = std::vector<Producer>{keyless(dana.id), keyless(elena.id), keyless(frank.id)};

   SECTION("through the account that owns it")
   {
      t.setAuth<AuthSig::AuthSig>(frank.id, frank_keys.first);
      REQUIRE(producers.to<Producers>().setProducers(three).succeeded());
      settle(t);
      // (e) holder's key speaks for dana
      CHECK(!acts(root, {gary_keys}));
      CHECK(acts(root, {gary_keys, elena_keys}));
      CHECK(acts(root, {gary_keys, frank_keys}));
      // dana's own old key, the one of the vectors, is nobody's
      CHECK(!acts(root, {dana_keys, elena_keys}));
   }

   SECTION("a producer's account that is the producers' own proves nothing, and stops nothing")
   {
      // frank's account is owned by the producers: asking it would ask the
      // producers again.
      REQUIRE(frank.to<AuthDelegate>().setOwner(Producers::producerAccountStrong).succeeded());
      REQUIRE(frank.to<Accounts>().setAuthServ(AuthDelegate::service).succeeded());
      REQUIRE(producers.to<Producers>().setProducers(three).succeeded());
      settle(t);
      // frank is not counted ...
      CHECK(!acts(root, {elena_keys}));
      CHECK(!acts(root, {gary_keys}));
      // ... and the two others still decide
      CHECK(acts(root, {gary_keys, elena_keys}));
   }

   SECTION("the one producer's account owned by an account the producers own: refused, in a few calls")
   {
      // As a boot fault left it once: the producer's account on
      // auth-delegate, owned by an account whose authority is the
      // producers' (`root` on a booted chain). Asking the producers asks
      // the producer's account, which asks the producers: this service is
      // asked a second time and says no there, so the answer is a plain
      // refusal after a fixed number of calls, whatever is signed. It does
      // not depend on the limit of nested calls or on any limit of an
      // engine.
      auto owner = ruledBy(t, "rootlike", Producers::producerAccountStrong);
      REQUIRE(elena.with({elena_keys}).to<AuthDelegate>().setOwner(owner.id).succeeded());
      REQUIRE(
          elena.with({elena_keys}).to<Accounts>().setAuthServ(AuthDelegate::service).succeeded());
      REQUIRE(producers.to<Producers>()
                  .setProducers(std::vector<Producer>{keyless(elena.id)})
                  .succeeded());
      settle(t);
      for (const KeyList& keys :
           {KeyList{}, KeyList{elena_keys}, KeyList{gary_keys}, KeyList{elena_keys, gary_keys}})
      {
         for (auto* account : {&root, &owner})
         {
            auto trace = account->with(keys).to<Nft>().mint(std::nullopt);
            REQUIRE(trace.failed("Authorization for " + account->id.str() + " -> nft::mint failed"));
            // transact asks auth-delegate (the account), which asks this
            // service, which asks auth-delegate (the producer's account),
            // which asks auth-delegate (its owner), which asks this
            // service again: five questions, and no more.
            auto text = prettyTrace(trace.trace());
            std::ranges::transform(text, text.begin(),
                                   [](unsigned char c) { return std::tolower(c); });
            std::size_t asked = 0;
            for (auto pos = text.find("::checkauthsys"); pos != std::string::npos;
                 pos      = text.find("::checkauthsys", pos + 1))
               ++asked;
            CHECK(asked == 5);
         }
      }
   }

   SECTION("a producer whose name is no account's is not counted, and stops nothing")
   {
      t.setAuth<AuthSig::AuthSig>(frank.id, frank_keys.first);
      auto withNobody = std::vector<Producer>{keyless(AccountNumber{"nobody"}), keyless(dana.id),
                                              keyless(elena.id), keyless(frank.id)};
      REQUIRE(producers.to<Producers>().setProducers(withNobody).succeeded());
      settle(t);
      // Four producers under CFT: three must agree, and three can
      CHECK(!acts(root, {gary_keys, elena_keys}));
      CHECK(acts(root, {gary_keys, elena_keys, frank_keys}));
   }

   // (A chain of owners that does not end was cut by the limit of nested
   // calls. auth-delg refuses the ring where it would close,
   // gofractally/psibase#2666.)
   SECTION("a chain of owners that would not end cannot be made")
   {
      auto x = t.from(t.addAccount("x"_a));
      auto y = t.from(t.addAccount("y"_a));
      auto z = t.from(t.addAccount("z"_a));
      REQUIRE(x.to<AuthDelegate>().setOwner(y.id).succeeded());
      REQUIRE(y.to<AuthDelegate>().setOwner(z.id).succeeded());
      CHECK(z.to<AuthDelegate>().setOwner(x.id).failed("circular ownership"));
   }
}

TEST_CASE("Producers: while a change of the producers is pending, those in force decide")
{
   DefaultTestChain t;
   auto             dana      = t.from(t.addAccount("dana"_a));
   auto             elena     = t.from(t.addAccount("elena"_a));
   auto             producers = t.from(Producers::service);
   auto             root      = ruledBy(t, "ruled", Producers::producerAccountStrong);
   t.setAuth<AuthSig::AuthSig>(dana.id, dana_keys.first);
   t.setAuth<AuthSig::AuthSig>(elena.id, elena_keys.first);
   REQUIRE(
       producers.to<Producers>().setProducers(std::vector<Producer>{keyless(dana.id)}).succeeded());
   settle(t);

   t.setAutoBlockStart(false);
   t.startBlock();
   REQUIRE(producers.to<Producers>()
               .setProducers(std::vector<Producer>{keyless(elena.id)})
               .succeeded());
   t.startBlock();
   // (f) announced, not in force
   REQUIRE(!!statusOf(t).consensus.next);
   REQUIRE(names(producersOf(statusOf(t).consensus.current)) ==
           std::vector<AccountNumber>{dana.id});
   CHECK(!acts(root, {elena_keys}));
   CHECK(acts(root, {dana_keys}));
   REQUIRE(!!statusOf(t).consensus.next);

   t.setAutoBlockStart(true);
   settle(t);
   REQUIRE(names(producersOf(statusOf(t).consensus.current)) ==
           std::vector<AccountNumber>{elena.id});
   CHECK(!acts(root, {dana_keys}));
   CHECK(acts(root, {elena_keys}));
}

// The shape of a production chain: the producer's account is on
// auth-delegate, owned by an account (`fndrkey`) that is on auth-sig with a
// key the node's vault holds; later the producer's account moves to
// auth-sig with a key of its own. The producers' authority follows the
// producer's account at each step: it is asked anew for every transaction.
TEST_CASE("Producers: a producer's account owned by a keyed account, then on a key of its own")
{
   DefaultTestChain t;
   auto             dana      = t.from(t.addAccount("dana"_a));
   auto             founder   = t.from(t.addAccount("fndrkey"_a));
   auto             producers = t.from(Producers::service);
   auto             root      = ruledBy(t, "ruled", Producers::producerAccountStrong);
   // The key of fndrkey is dana_keys; the block key is gary_keys; the key
   // the producer's account takes later is elena_keys.
   auto block = claimOf(gary_keys);
   REQUIRE(dana.to<Producers>()
               .regCandidate(std::string{"https://example"}, block,
                             proofFor(dana.id, block, gary_keys))
               .succeeded());
   t.setAuth<AuthSig::AuthSig>(founder.id, dana_keys.first);
   REQUIRE(dana.to<AuthDelegate>().setOwner(founder.id).succeeded());
   REQUIRE(dana.to<Accounts>().setAuthServ(AuthDelegate::service).succeeded());
   REQUIRE(producers.to<Producers>()
               .setProducers(std::vector<Producer>{Producer{.name = dana.id, .auth = block}})
               .succeeded());
   settle(t);

   // producers -> dana (auth-delegate) -> fndrkey (auth-sig)
   CHECK(acts(root, {dana_keys}));
   CHECK(!acts(root, {gary_keys}));
   CHECK(!acts(root, {elena_keys}));
   CHECK(!acts(root, {}));

   // The producer's account takes a key of its own: its keys and its auth
   // service in one transaction, sent as the account, signed with the key
   // of the account that owns it.
   using AuthSig::KeySpec;
   auto move = t.pushTransaction(
       t.makeTransaction(
           {transactor<AuthSig::AuthSig>{dana.id, AuthSig::AuthSig::service}.setKeys(
                KeySpec::of(elena_keys.first), KeySpec::of(elena_keys.first)),
            transactor<Accounts>{dana.id, Accounts::service}.setAuthServ(
                AuthSig::AuthSig::service)}),
       {dana_keys});
   REQUIRE(psibase::show(false, move) == "");
   REQUIRE(t.from(Accounts::service).to<Accounts>().getAuthOf(dana.id).returnVal() ==
           AuthSig::AuthSig::service);

   // fndrkey's key is no longer the producers'; the new key is
   CHECK(!acts(root, {dana_keys}));
   CHECK(acts(root, {elena_keys}));
   CHECK(!acts(root, {gary_keys}));
   CHECK(!acts(root, {}));
   CHECK(!acts(root, {dana_keys, gary_keys}));
}
