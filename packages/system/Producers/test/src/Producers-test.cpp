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

   // The claim of a key pair on this chain: the key under the hash of the
   // code that the default checker account of the key's type holds here,
   // read from the chain.
   Claim claimOf(TestChain& t, const KeyPair& keys)
   {
      const auto& spki = keys.first.data;
      return t.keyClaim(std::span<const unsigned char>{spki});
   }

   // 32 bytes of a vector's hex, as a hash.
   Checksum256 hashOf(const psio::json_value& document, std::string_view member)
   {
      auto        bytes = hexOf(document, member);
      Checksum256 result{};
      REQUIRE(bytes.size() == result.size());
      std::copy(bytes.begin(), bytes.end(), result.begin());
      return result;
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

   // THE VECTOR: the bytes signed by the Rust node for
   // POST /native/admin/keys/prove. Refresh with PSIBASE_WRITE_VECTORS=1 on
   // the consensus_sim candidate_key proof test, then copy
   // doc/consensus/vectors/candidate-key.json here. Its claim names its
   // code by the 32 bytes of a hash, and the digest holds the claim whole:
   // what is held to it here is the digest this header makes. Its proof is
   // of that claim and no other, so nothing is registered with it on this
   // chain, whose verify-k1 holds the code its own build made.
   auto contents = readWholeFile("candidate-key.json");
   auto vector = psio::from_ijson<psio::json_value>(std::string{contents.data(), contents.size()});
   {
      const auto& given = *vector.find("claim");
      Claim       claim{hashOf(given, "verifier"), hexOf(given, "rawData")};
      auto        account = AccountNumber{*vector.find("account")->as_string()};
      REQUIRE(account == alice.id);
      CHECK(Producers::candidateKeyTag == *vector.find("tag")->as_string());
      CHECK(psio::to_pssz(claim) == hexOf(vector, "claimPacked"));
      auto digest   = Producers::candidateKeyDigest(account, claim);
      auto expected = hexOf(vector, "digest");
      CHECK(std::vector<char>(digest.begin(), digest.end()) == expected);
   }

   // A KEY OF THIS CHAIN: its claim names the code this chain's checker of
   // the key's type holds (secp256r1: verify-r1), which the record lists.
   const std::string_view notAccepted = "the claim's code did not accept the proof";
   const std::string_view notListed =
       "a producer's claim names code the consensus does not list";
   auto claim = claimOf(t, frank_keys);
   auto proof = proofFor(alice.id, claim, frank_keys);
   REQUIRE(isVerifyService(t, VerifyR1::service));
   REQUIRE(claim.verifier == t.codeHashOf(VerifyR1::service).value());

   // ---- Registering
   // No proof; another signature; a proof made for another account
   CHECK(alice.to<Producers>()
             .regCandidate(std::string{"https://alice"}, claim, none)
             .failed(notAccepted));
   {
      auto other = proof;
      other[5] ^= 1;
      CHECK(alice.to<Producers>()
                .regCandidate(std::string{"https://alice"}, claim, other)
                .failed(notAccepted));
   }
   CHECK(bob.to<Producers>()
             .regCandidate(std::string{"https://bob"}, claim, proof)
             .failed(notAccepted));
   // Code that the record does not list (the code of a service that
   // verifies nothing), and a hash no code has
   {
      auto nft = t.codeHashOf(Nft::service);
      REQUIRE(nft.has_value());
      CHECK(alice.to<Producers>()
                .regCandidate(std::string{"https://alice"}, Claim{*nft, claim.rawData}, proof)
                .failed(notListed));
      Checksum256 nothing{};
      nothing[0] = 1;
      CHECK(alice.to<Producers>()
                .regCandidate(std::string{"https://alice"}, Claim{nothing, claim.rawData}, proof)
                .failed(notListed));
   }
   CHECK(!registered(alice));
   CHECK(!registered(bob));

   // The key's own proof, for the account it was made for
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
             .failed(notAccepted));
   REQUIRE(alice.to<Producers>()
               .regCandidate(std::string{"https://alice"}, claim, proof)
               .succeeded());
   CHECK(registered(alice)->proven);

   // ---- A second account's key, and the proofs that are not its own
   {
      auto r1 = claimOf(t, dana_keys);
      REQUIRE(r1.verifier == t.codeHashOf(VerifyR1::service).value());
      CHECK(dana.to<Producers>()
                .regCandidate(std::string{"https://dana"}, r1, proofFor(elena.id, r1, dana_keys))
                .failed(notAccepted));
      CHECK(dana.to<Producers>()
                .regCandidate(std::string{"https://dana"}, r1, proofFor(dana.id, r1, elena_keys))
                .failed(notAccepted));
      REQUIRE(dana.to<Producers>()
                  .regCandidate(std::string{"https://dana"}, r1, proofFor(dana.id, r1, dana_keys))
                  .succeeded());
      CHECK(registered(dana)->proven);
   }
   // secp256r1, by the code of verify-br1. The claim names its code, so
   // its proof is another than the one for the code of verify-r1. A key
   // is registered under code the record lists, and the record lists
   // this code from the block after the one that gave the account its
   // flag.
   {
      if (!isVerifyService(t, VerifyBr1::service))
      {
         t.addService(VerifyBr1::service, "VerifyBr1.wasm");
         REQUIRE(t.from(SetCode::service)
                     .to<SetCode>()
                     .setFlags(VerifyBr1::service, VerifyBr1::serviceFlags)
                     .succeeded());
         t.startBlock();
         t.startBlock();
      }
      auto held = t.codeHashOf(VerifyBr1::service);
      REQUIRE(held.has_value());
      auto br1 = claimOf(t, elena_keys);
      REQUIRE(br1.verifier != *held);
      br1.verifier = *held;
      CHECK(elena.to<Producers>()
                .regCandidate(std::string{"https://elena"}, br1,
                              proofFor(elena.id, claimOf(t, elena_keys), elena_keys))
                .failed(notAccepted));
      REQUIRE(elena.to<Producers>()
                  .regCandidate(std::string{"https://elena"}, br1,
                                proofFor(elena.id, br1, elena_keys))
                  .succeeded());
      CHECK(registered(elena)->proven);
   }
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
