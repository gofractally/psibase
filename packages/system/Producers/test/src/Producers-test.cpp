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
}  // namespace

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

// A candidate's key is proven when it is registered
// (gofractally/psibase#2484).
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
   const std::string_view noBool = "value returned from verifysys was not serialized as expected";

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
       "value returned from verifypop was not serialized as expected";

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

// WHAT A NODE'S GATEWAY TELLS IS PASSED ON TO EACH PRODUCER'S SERVICE,
// unchanged: the bit of `flags` (`AuthInterface::gatewayFlag`) and whose
// sign-in the request carries (the fifth argument of `checkAuthSys`). So
// where the one producer's account is left to its host, the producers'
// joint account is let through at a gateway under THAT PRODUCER'S sign-in
// and no other: not with none, not under the joint account's own, and not
// under another account's. Where no gateway asks it is the yes it was, and
// a transaction of an account the producers rule is applied in a block as
// before.
// The service is asked directly: no road sets the bit yet.
// (The case of the Rust form:
// `producers_pass_the_gateway_facts_on_to_each_producers_service` of
// rust/node/psinode-native/tests/system_services.rs.)
// FAULT this keeps out: no sign-in is passed on, so no sign-in lets the
// joint account through at a gateway.
// FAULT: the bit is not passed on, so the producer's service answers as in
// a block, and a gateway with nobody signed in is told yes.
TEST_CASE("Producers: a producer left to its host is counted at a gateway under its own sign-in")
{
   DefaultTestChain t;
   auto             root     = ruledBy(t, "ruled", Producers::producerAccountStrong);
   const auto       producer = AccountNumber{"firstprod"};
   const auto       joint    = Producers::producerAccountStrong;
   auto             bob      = t.from(t.addAccount("bob"_a));
   t.startBlock();
   REQUIRE(producersOf(statusOf(t).consensus.current) == std::vector<Producer>{keyless(producer)});

   constexpr auto bit    = AuthInterface::gatewayFlag;
   const auto     nobody = std::optional<AccountNumber>{};
   auto           asked  = [&](std::uint32_t flags, std::optional<AccountNumber> signedIn)
   {
      return bob.to<Producers>()
          .checkAuthSys(flags, joint, ServiceMethod{}, std::vector<Claim>{}, signedIn)
          .returnVal();
   };
   // The answers, in this order: asked as before; with the bit and nobody
   // signed in; with the bit and the producer's sign-in; with the bit and
   // the joint account's own; with the bit and another account's; with no
   // bit and another account's
   auto answers = [&](std::uint32_t flags)
   {
      return std::vector<bool>{asked(flags, nobody),         asked(flags | bit, nobody),
                               asked(flags | bit, producer), asked(flags | bit, joint),
                               asked(flags | bit, bob.id),   asked(flags, bob.id)};
   };
   const std::vector<std::uint32_t> before{0, AuthInterface::firstAuthFlag};

   // the producer is open: yes, however it is asked
   for (auto flags : before)
      CHECK(answers(flags) == std::vector<bool>{true, true, true, true, true, true});

   // the producer is left to its host
   REQUIRE(t.from(producer).to<AuthAny>().setHost(std::vector<char>{1, 2, 3}).succeeded());
   for (auto flags : before)
      CHECK(answers(flags) == std::vector<bool>{true, false, true, false, false, true});

   // ... and in a block an account the producers rule sends as before
   CHECK(acts(root, {}));
}
