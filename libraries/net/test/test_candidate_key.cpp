// The proof that a node holds a block key, for the account that registers
// the key as a candidate (POST /native/admin/keys/prove:
// psibase/proveKey.hpp, psibase/candidateKey.hpp).
//
// The bytes that are hashed and the digest are as
// doc/consensus/vectors/candidate-key.json has them. The verify service
// VerifyK1, on a chain whose producer has the vector's key, takes the
// vector's proof and a proof this node makes, and neither for another
// account. Then what the endpoint answers to a body: the reply, and each
// refusal with its status and its text.
//
// A node signs with OpenSSL, whose signatures of one digest are not the
// same every time, so a proof made here is verified and not compared with
// the vector's (the Rust node's are the same every time, and its test
// compares).
//
// The twin of
// the_proof_of_a_candidate_key_is_as_the_vector_says_and_verify_k1_takes_it
// in rust/node/psinode/tests/consensus_sim/candidate_key.rs.

#include <psibase/OpenSSLProver.hpp>
#include <psibase/Prover.hpp>
#include <psibase/candidateKey.hpp>
#include <psibase/cft.hpp>
#include <psibase/mock_routing.hpp>
#include <psibase/mock_timer.hpp>
#include <psibase/node.hpp>
#include <psibase/proveKey.hpp>
#include <psibase/verifier.hpp>
#include <psibase/wif.hpp>

#include <psio/json.hpp>
#include <psio/to_hex.hpp>

#include <boost/asio/io_context.hpp>

#include <rapidjson/document.h>

#include <catch2/catch_all.hpp>

#include <algorithm>
#include <cstdint>
#include <fstream>
#include <iterator>
#include <memory>
#include <stdexcept>
#include <string>
#include <string_view>
#include <vector>

#include "test_util.hpp"

using namespace psibase;
using namespace psibase::net;
using namespace psibase::test;
using namespace std::literals::chrono_literals;

namespace
{
   using cft_node = node<null_link, mock_routing, cft_consensus, ForkDb>;

   std::vector<char> unhex(std::string_view text)
   {
      auto nibble = [](char ch) -> unsigned
      { return ch <= '9' ? ch - '0' : (ch | 0x20) - 'a' + 10; };
      REQUIRE(text.size() % 2 == 0);
      std::vector<char> result;
      for (std::size_t i = 0; i + 1 < text.size(); i += 2)
         result.push_back(static_cast<char>(nibble(text[i]) * 16 + nibble(text[i + 1])));
      return result;
   }

   std::string hex(std::span<const char> bytes)
   {
      return psio::to_hex(bytes.begin(), bytes.end());
   }

   std::vector<char> bytesOf(std::string_view text)
   {
      return {text.begin(), text.end()};
   }

   std::string textOf(const std::vector<char>& bytes)
   {
      return {bytes.begin(), bytes.end()};
   }

   struct Vector
   {
      std::string       tag;
      std::string       account;
      std::vector<char> accountBytes;
      std::vector<char> verifier;
      std::vector<char> rawData;
      std::vector<char> claimPacked;
      std::vector<char> preimage;
      std::vector<char> digest;
      std::vector<char> secretKey;
      std::vector<char> proof;
   };

   Vector readVector()
   {
      rapidjson::Document doc;
      {
         std::ifstream in{PSIBASE_CANDIDATE_KEY_VECTOR, std::ios::binary};
         REQUIRE(in.good());
         std::string text{std::istreambuf_iterator<char>{in}, std::istreambuf_iterator<char>{}};
         doc.Parse(text.data(), text.size());
         REQUIRE(!doc.HasParseError());
      }
      auto text = [&](const auto& value)
      { return std::string{value.GetString(), value.GetStringLength()}; };
      Vector result;
      result.tag          = text(doc["tag"]);
      result.account      = text(doc["account"]);
      result.accountBytes = unhex(text(doc["accountBytes"]));
      result.verifier     = unhex(text(doc["claim"]["verifier"]));
      result.rawData      = unhex(text(doc["claim"]["rawData"]));
      result.claimPacked  = unhex(text(doc["claimPacked"]));
      result.preimage     = unhex(text(doc["preimage"]));
      result.digest       = unhex(text(doc["digest"]));
      result.secretKey    = unhex(text(doc["secretKey"]));
      result.proof        = unhex(text(doc["proof"]));
      return result;
   }

   // A prover whose device fails
   struct FailingProver : Prover
   {
      std::vector<char> prove(std::span<const char>, const Claim&) const override
      {
         throw std::runtime_error("the device did not sign");
      }
      bool remove(const Claim&) override { return false; }
      void get(std::vector<HeldKey>&) const override {}
      void get(std::vector<ClaimKey>&) const override {}
   };

   std::string hex(const Checksum256& hash)
   {
      return hex(std::span<const char>{reinterpret_cast<const char*>(hash.data()), hash.size()});
   }

   std::string request(std::string_view account, const Claim& claim)
   {
      return "{\"account\":\"" + std::string{account} + "\",\"claim\":{\"verifier\":\"" +
             hex(claim.verifier) + "\",\"rawData\":\"" + hex(claim.rawData) + "\"}}";
   }
}  // namespace

TEST_CASE("the proof of a candidate key is as the vector says and VerifyK1 takes it",
          "[candidate-key]")
{
   using Catch::Matchers::ContainsSubstring;
   TEST_START(logger);
   const Vector        v = readVector();
   const AccountNumber alice{v.account};
   const AccountNumber bob{"bob"};

   // The vector's key (secp256k1, the 32 bytes of the scalar), of the type
   // verify-k1 checks. Its claim under the code the vector names (the hash
   // checkers.json gives the account verify-k1) is the vector's.
   REQUIRE(v.secretKey.size() == 32);
   WifKey wif{.compressed = true, .network = WifNetwork::mainnet};
   std::copy(v.secretKey.begin(), v.secretKey.end(), wif.secret.begin());
   const auto  key   = std::make_shared<OpenSSLProver>(wif);
   REQUIRE(v.verifier.size() == 32);
   Checksum256 vectorCode;
   std::copy(v.verifier.begin(), v.verifier.end(), vectorCode.begin());
   const Claim claim = claimOf(key->key(), vectorCode);
   CHECK(key->key().service == verifierFor(KeyType::secp256k1));
   CHECK(!claim.namesNoCode());
   CHECK(claim.rawData == v.rawData);

   // The digest: the tag, the account as 8 bytes least significant first,
   // the PSSZ of the claim.
   CHECK(candidateKeyTag == v.tag);
   {
      std::vector<char> number;
      for (int i = 0; i < 8; ++i)
         number.push_back(static_cast<char>(alice.value >> (8 * i)));
      CHECK(number == v.accountBytes);
   }
   CHECK(psio::to_pssz(claim) == v.claimPacked);
   const auto preimage = candidateKeyPreimage(alice, claim);
   {
      std::vector<char> parts = bytesOf(v.tag);
      parts.insert(parts.end(), v.accountBytes.begin(), v.accountBytes.end());
      parts.insert(parts.end(), v.claimPacked.begin(), v.claimPacked.end());
      CHECK(v.preimage == parts);
   }
   CHECK(preimage == v.preimage);
   const auto digest = candidateKeyDigest(alice, claim);
   CHECK(std::vector<char>(digest.begin(), digest.end()) == v.digest);
   CHECK(digest == sha256(preimage.data(), preimage.size()));
   // (what a message of type 112 would be signed as begins as this does:
   // routing_base.hpp gives that type to no message)
   CHECK(static_cast<unsigned char>(preimage[0]) == 112);

   // What the node makes of it, with the key and without it
   const auto proved = proveCandidateKey(*key, alice, claim);
   REQUIRE(proved.has_value());
   CHECK(proved->first == digest);
   CHECK(proved->second.size() == v.proof.size());
   // A key the prover does not hold, and a claim that names no code
   const OpenSSLProver other{verifierFor(KeyType::secp256k1)};
   CHECK(!proveCandidateKey(*key, alice, claimOf(other.key(), vectorCode)).has_value());
   CHECK(!proveCandidateKey(*key, alice, Claim{}).has_value());
   CHECK(!proveCandidateKey(*key, alice, Claim{Checksum256{}, claim.rawData}).has_value());
   CHECK(!proveCandidateKey(CompoundProver{}, alice, claim).has_value());
   // (not from a prover that answers for any claim either)
   {
      const std::vector<char> bytes(64, 'x');
      const FixedProver       any{bytes};
      CHECK(proveCandidateKey(any, alice, claim).has_value());
      CHECK(!proveCandidateKey(any, alice, Claim{}).has_value());
      CHECK(!proveCandidateKey(any, alice, Claim{Checksum256{}, claim.rawData}).has_value());
   }

   // The node's keys as psinode holds them: those of its configuration,
   // and beside them those of each unlocked device, a set within the set
   auto fromConfiguration = std::make_shared<CompoundProver>();
   fromConfiguration->add(key);
   auto ofDevice = std::make_shared<CompoundProver>();
   ofDevice->add(key);
   auto withDevice = std::make_shared<CompoundProver>();
   withDevice->add(std::make_shared<OpenSSLProver>(verifierFor(KeyType::secp256k1)));
   withDevice->add(ofDevice);
   const auto ofDeviceProved = proveCandidateKey(*withDevice, alice, claim);
   REQUIRE(ofDeviceProved.has_value());
   CHECK(ofDeviceProved->first == digest);

   // The endpoint's answer to a body
   ProveKeyReply reply;
   {
      const auto asked  = request("alice", claim);
      const auto answer = answerProveKey(*fromConfiguration, asked);
      INFO(textOf(answer.body));
      REQUIRE(answer.status == 200);
      REQUIRE(psio::decode_json_checked(psio::ijson{}, textOf(answer.body), reply).ok());
      CHECK(reply.account == alice);
      CHECK(reply.claim == claim);
      CHECK(reply.digest == digest);
      CHECK(reply.proof.size() == v.proof.size());
      // Its text: the four members in this order, bytes as hex
      CHECK(textOf(answer.body) == "{\"account\":\"alice\",\"claim\":{\"verifier\":\"" +
                                       hex(vectorCode) + "\",\"rawData\":\"" + hex(v.rawData) +
                                       "\"},\"digest\":\"" + hex(v.digest) + "\",\"proof\":\"" +
                                       hex(reply.proof) + "\"}");
      // digest, proof and the claim's two members are hex with upper-case
      // letters, two digits a byte (http-endpoints.md, keys/prove): the
      // text above is made of these four
      for (const auto& part : {hex(vectorCode), hex(v.rawData), hex(v.digest), hex(reply.proof)})
      {
         INFO(part);
         CHECK(std::ranges::all_of(
             part, [](char c) { return (c >= '0' && c <= '9') || (c >= 'A' && c <= 'F'); }));
         // (a letter to tell the case by)
         CHECK(std::ranges::any_of(part, [](char c) { return c >= 'A' && c <= 'F'; }));
      }
      CHECK(hex(v.digest).size() == 64);
   }
   // Its refusals
   {
      // A key this node does not hold; a node without keys; a claim that
      // names no service
      const std::string none{noKeyForClaim};
      CHECK(none == "this node holds no key for that claim");
      auto answer =
          answerProveKey(*fromConfiguration, request("alice", claimOf(other.key(), vectorCode)));
      CHECK(answer.status == 404);
      CHECK(textOf(answer.body) == none);
      answer = answerProveKey(CompoundProver{}, request("alice", claim));
      CHECK(answer.status == 404);
      CHECK(textOf(answer.body) == none);
      answer =
          answerProveKey(*fromConfiguration, request("alice", Claim{Checksum256{}, claim.rawData}));
      CHECK(answer.status == 404);
      CHECK(textOf(answer.body) == none);
      // A body that is not a request
      for (std::string_view body : {"", "prove it", "[]", "{\"account\":7}"})
      {
         INFO("body: " << body);
         answer = answerProveKey(*fromConfiguration, body);
         INFO(textOf(answer.body));
         CHECK(answer.status == 400);
         CHECK(!answer.body.empty());
      }
      // An account without a name is no account: not a request, though the
      // node holds the key (and not the 404 of a key that is not held)
      answer = answerProveKey(*fromConfiguration, request("", claim));
      CHECK(answer.status == 400);
      CHECK(textOf(answer.body) == "AccountNumber: not an account name");
      // (the text of any other name that is none)
      answer = answerProveKey(*fromConfiguration, request("Alice", claim));
      CHECK(answer.status == 400);
      CHECK(textOf(answer.body) == "AccountNumber: not an account name");
      // A device that fails
      answer = answerProveKey(FailingProver{}, request("alice", claim));
      CHECK(answer.status == 500);
      CHECK(textOf(answer.body) == "the device did not sign");
   }

   // The service: a chain whose producer has the key from its first
   // block, so that the chain's verify services have verify-k1 with the
   // code of the build. That code has a hash of its own, not the one the
   // vector names, so the producer's claim there is the key under the
   // build's code. What verifies a producer's signature there is asked
   // for the digest, that claim and the proof: the code checks the proof
   // against the claim's key, and the digest holds the vector's claim.
   const Claim             onChain = claimOf(key->key());
   boost::asio::io_context ctx;
   TestNode<cft_node>      a{ctx, AccountNumber{"a"}, fromConfiguration};
   boot(a.node, ConsensusData{CftConsensus{{Producer{AccountNumber{"a"}, onChain}}}}, true);
   runFor(ctx, 5s);
   // (blocks signed with the key are taken)
   REQUIRE(a.chain().commit_index() >= 3);
   auto takes = [&](const std::vector<char>& data, const std::vector<char>& proof) -> std::string
   {
      try
      {
         a.chain().verifyAtHead(std::span<const char>{data.data(), data.size()}, AccountNumber{"a"},
                                onChain, proof);
         return "taken";
      }
      catch (std::exception& e)
      {
         return e.what();
      }
   };
   CHECK(takes(preimage, v.proof) == "taken");
   CHECK(takes(preimage, proved->second) == "taken");
   CHECK(takes(preimage, ofDeviceProved->second) == "taken");
   CHECK(takes(preimage, reply.proof) == "taken");
   // The proof is for this account and this claim: for another account
   // the digest is another, and the service refuses.
   const auto forBob = candidateKeyPreimage(bob, claim);
   CHECK(forBob != preimage);
   CHECK_THAT(takes(forBob, v.proof), ContainsSubstring("signature invalid"));
   CHECK_THAT(takes(forBob, proved->second), ContainsSubstring("signature invalid"));
   {
      auto changed = v.proof;
      changed[10] ^= 1;
      CHECK_THAT(takes(preimage, changed), ContainsSubstring("signature invalid"));
   }
   // (and a proof made for bob is one for bob)
   const auto forBobProved = proveCandidateKey(*key, bob, claim);
   REQUIRE(forBobProved.has_value());
   CHECK(takes(forBob, forBobProved->second) == "taken");
   CHECK_THAT(takes(preimage, forBobProved->second), ContainsSubstring("signature invalid"));
}
