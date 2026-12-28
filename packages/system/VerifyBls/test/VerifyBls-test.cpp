// verify-bls against the shared vectors, doc/consensus/vectors/bls.json:
// every case of the file is put to the service's wasm and must get the
// answer the file gives. The file is written by the Rust test
// rust/node/psinode-difftest/tests/bls_vectors.rs, which also requires blst's
// Rust interface to answer the same; see doc/consensus/vectors/README.md.
#include <catch2/catch_all.hpp>
#include <psibase/DefaultTestChain.hpp>
#include <psibase/block.hpp>
#include <psibase/serviceEntry.hpp>
#include <psio/json_value.hpp>
#include <services/system/SetCode.hpp>
#include <services/system/VerifyBls.hpp>

#include <chrono>
#include <iostream>
#include <variant>

using namespace psibase;
using SystemService::SetCode;
using SystemService::VerifyAggArgs;
using SystemService::VerifyBls;
using SystemService::VerifyPopArgs;

namespace
{
   using Bytes = std::vector<char>;

   // The service whose abort failed the transaction: that of the deepest
   // action in the trace that failed. (Before the host API's new forms a
   // node wrote it into the error, "service 'x' aborted with message: ";
   // now the error is the service's own bytes and nothing else.)
   const ActionTrace* deepestFailed(const ActionTrace& action)
   {
      if (!action.error)
         return nullptr;
      for (const auto& inner : action.innerTraces)
         if (auto* below = std::get_if<ActionTrace>(&inner.inner))
            if (auto* found = deepestFailed(*below))
               return found;
      return &action;
   }
   AccountNumber abortedIn(const TransactionTrace& trace)
   {
      for (const auto& action : trace.actionTraces)
         if (auto* found = deepestFailed(action))
            return found->action.service;
      return {};
   }

   Bytes fromHex(std::string_view hex)
   {
      auto digit = [](char c) -> int
      {
         if (c >= '0' && c <= '9')
            return c - '0';
         if (c >= 'a' && c <= 'f')
            return c - 'a' + 10;
         return -1;
      };
      REQUIRE(hex.size() % 2 == 0);
      Bytes result;
      for (std::size_t i = 0; i < hex.size(); i += 2)
      {
         REQUIRE(digit(hex[i]) >= 0);
         REQUIRE(digit(hex[i + 1]) >= 0);
         result.push_back(static_cast<char>(digit(hex[i]) * 16 + digit(hex[i + 1])));
      }
      return result;
   }

   Bytes hexOf(const psio::json_value& object, std::string_view member)
   {
      auto value = object.find(member);
      REQUIRE(value != nullptr);
      REQUIRE(value->as_string() != nullptr);
      return fromHex(*value->as_string());
   }

   Checksum256 hashOf(const Bytes& bytes)
   {
      Checksum256 result;
      REQUIRE(bytes.size() == result.size());
      std::memcpy(result.data(), bytes.data(), result.size());
      return result;
   }

   // The trace of the action of verify-bls, wherever it is in the trace.
   const ActionTrace* ownTrace(const ActionTrace& action)
   {
      if (action.action.service == VerifyBls::service)
         return &action;
      for (const auto& inner : action.innerTraces)
         if (auto* below = std::get_if<ActionTrace>(&inner.inner))
            if (auto* found = ownTrace(*below))
               return found;
      return nullptr;
   }
   // What the action of verify-bls returned, byte for byte; three bytes
   // ff, which no answer is, if the trace has no such action.
   std::vector<char> answerOf(const TransactionTrace& trace)
   {
      for (const auto& action : trace.actionTraces)
         if (auto* found = ownTrace(action))
            return found->rawRetval;
      return {'\xff', '\xff', '\xff'};
   }

   psio::json_value vectors()
   {
      auto contents = readWholeFile("bls.json");
      return psio::from_ijson<psio::json_value>(std::string{contents.data(), contents.size()});
   }

   struct Fixture
   {
      DefaultTestChain t;
      AccountNumber    alice = t.addAccount(AccountNumber("alice"));

      Fixture()
      {
         // Not part of the default chain: a network that proves finality
         // with one signature installs it.
         t.addService(VerifyBls::service, "VerifyBls.wasm");
         REQUIRE(t.from(SetCode::service)
                     .to<SetCode>()
                     .setFlags(VerifyBls::service, VerifyBls::serviceFlags)
                     .succeeded());
      }

      // The service's answer: nothing if it accepts, or why it does not
      std::string call(std::string_view method, Bytes args)
      {
         auto trace = t.pushTransaction(t.makeTransaction({Action{
             .sender  = alice,
             .service = VerifyBls::service,
             .method  = MethodNumber{method},
             .rawData = std::move(args),
         }}));
         if (!trace.error)
         {
            // Each action accepts by answering `true`, the one byte 01, and
            // by nothing else: whoever asks takes that and does not go on
            // for "it returned" (doc/consensus/claims-build.md, 3.2 and
            // 3.3).
            REQUIRE(answerOf(trace) == std::vector<char>{'\x01'});
            return {};
         }
         REQUIRE(!trace.error->empty());
         // Anything but the service's own refusal is a fault of this test:
         // a service's abort (cause 0), and of this service.
         REQUIRE(trace.cause == std::optional<std::uint8_t>{0});
         REQUIRE(abortedIn(trace) == VerifyBls::service);
         return *trace.error;
      }

      // The claim of a key as a transaction carries it: the code by the 32
      // bytes of the hash of what `verify-bls` holds on this chain, and
      // the key. (Of a claim the service reads the key alone.)
      Claim claimOf(Bytes key)
      {
         const auto code = t.codeHashOf(VerifyBls::service);
         REQUIRE(code.has_value());
         return Claim{*code, std::move(key)};
      }

      std::string verifyAgg(const Checksum256& hash, std::vector<Bytes> keys, Bytes proof)
      {
         return call("verifyAgg",
                     psio::to_pssz(VerifyAggArgs{hash, std::move(keys), std::move(proof)}));
      }
   };
}  // namespace

TEST_CASE("verify-bls: the shared vectors")
{
   Fixture f;
   auto    document = vectors();
   REQUIRE(*document.find("signatureTag")->as_string() == VerifyBls::signatureTag);
   REQUIRE(*document.find("possessionTag")->as_string() == VerifyBls::possessionTag);

   auto cases = document.find("cases");
   REQUIRE(cases != nullptr);
   REQUIRE(cases->as_array() != nullptr);
   std::size_t valid = 0, invalid = 0;
   for (const auto& c : *cases->as_array())
   {
      const auto& name   = *c.find("name")->as_string();
      const auto& method = *c.find("method")->as_string();
      INFO(name);
      std::vector<Bytes> keys;
      for (const auto& key : *c.find("keys")->as_array())
         keys.push_back(fromHex(*key.as_string()));
      auto        proof = hexOf(c, "proof");
      std::string answer;
      if (method == "verifySys")
      {
         REQUIRE(keys.size() == 1);
         answer =
             f.call(method, psio::to_pssz(VerifyArgs{hashOf(hexOf(c, "hash")), f.claimOf(keys[0]),
                                                     proof}));
      }
      else if (method == "verifyAgg")
         answer = f.verifyAgg(hashOf(hexOf(c, "hash")), keys, proof);
      else
      {
         REQUIRE(method == "verifyPop");
         REQUIRE(keys.size() == 1);
         answer = f.call(method, psio::to_pssz(VerifyPopArgs{
                                     AccountNumber{*c.find("account")->as_string()}, keys[0], proof}));
      }
      bool expected = *c.find("valid")->as_bool();
      INFO(answer);
      CHECK(answer.empty() == expected);
      ++(expected ? valid : invalid);
   }
   // The file is not a short one by accident
   CHECK(valid >= 9);
   CHECK(invalid >= 20);

   // Every listed key's proofs of possession: each for its account, and for
   // no other. (Each loop a block later: the chain does not take the same
   // transaction twice.)
   for (const auto& key : *document.find("keys")->as_array())
   {
      f.t.startBlock();
      INFO(*key.find("name")->as_string());
      const auto&   possessions = *key.find("possessions")->as_array();
      AccountNumber previous{*possessions.back().find("account")->as_string()};
      for (const auto& p : possessions)
      {
         AccountNumber account{*p.find("account")->as_string()};
         INFO(account.str());
         CHECK(f.call("verifyPop",
                      psio::to_pssz(VerifyPopArgs{account, hexOf(key, "public"), hexOf(p, "proof")}))
                   .empty());
         CHECK(!f.call("verifyPop", psio::to_pssz(VerifyPopArgs{previous, hexOf(key, "public"),
                                                                hexOf(p, "proof")}))
                    .empty());
         previous = account;
      }
   }
}

// Answers this project did not compute: the published vectors of the
// Ethereum consensus specifications, for the same ciphersuite with 32-byte
// messages (doc/consensus/vectors/bls-published.json; README.md there says
// where they are from).
TEST_CASE("verify-bls: published vectors")
{
   Fixture f;
   auto    contents = readWholeFile("bls-published.json");
   auto    document =
       psio::from_ijson<psio::json_value>(std::string{contents.data(), contents.size()});
   REQUIRE(*document.find("scheme")->as_string() == VerifyBls::signatureTag);
   std::size_t valid = 0, invalid = 0;
   for (const auto& c : *document.find("verify")->as_array())
   {
      INFO(*c.find("name")->as_string());
      auto answer =
          f.call("verifySys", psio::to_pssz(VerifyArgs{hashOf(hexOf(c, "message")),
                                                       f.claimOf(hexOf(c, "pubkey")),
                                                       hexOf(c, "signature")}));
      bool expected = *c.find("output")->as_bool();
      INFO(answer);
      CHECK(answer.empty() == expected);
      ++(expected ? valid : invalid);
   }
   for (const auto& c : *document.find("fast_aggregate_verify")->as_array())
   {
      INFO(*c.find("name")->as_string());
      std::vector<Bytes> keys;
      for (const auto& key : *c.find("pubkeys")->as_array())
         keys.push_back(fromHex(*key.as_string()));
      auto answer   = f.verifyAgg(hashOf(hexOf(c, "message")), keys, hexOf(c, "signature"));
      bool expected = *c.find("output")->as_bool();
      INFO(answer);
      CHECK(answer.empty() == expected);
      ++(expected ? valid : invalid);
   }
   CHECK(valid == 13);
   CHECK(invalid == 28);
}

// What producers sign for a block's finality, from the block's id to the
// service's answer.
TEST_CASE("verify-bls: the commit of several producers")
{
   Fixture f;
   auto    document = vectors();
   auto    commit   = document.find("commit");
   REQUIRE(commit != nullptr);

   auto                  blockId = hashOf(hexOf(*commit, "blockId"));
   AggregateCommitInfo   info{blockId};
   std::span<const char> preimage = info;
   CHECK(Bytes(preimage.begin(), preimage.end()) == hexOf(*commit, "preimage"));
   auto hash = sha256(preimage.data(), preimage.size());
   CHECK(hash == hashOf(hexOf(*commit, "sha256")));

   auto               signers = hexOf(*commit, "signers");
   std::vector<Bytes> signed_, all;
   std::size_t        i = 0;
   for (const auto& producer : *commit->find("producers")->as_array())
   {
      bool named = (static_cast<unsigned char>(signers.at(i / 8)) >> (i % 8)) & 1;
      CHECK(named == *producer.find("signed")->as_bool());
      // Each producer's own signature of the common bytes
      CHECK(f.call("verifySys",
                   psio::to_pssz(VerifyArgs{hash, f.claimOf(hexOf(producer, "key")),
                                            hexOf(producer, "signature")}))
                .empty());
      all.push_back(hexOf(producer, "key"));
      if (named)
         signed_.push_back(hexOf(producer, "key"));
      ++i;
   }
   CHECK(signers.size() == (i + 7) / 8);
   auto proof = hexOf(*commit, "signature");
   CHECK(f.verifyAgg(hash, signed_, proof).empty());
   // Against the keys of all the producers, one of whom did not sign
   CHECK(!f.verifyAgg(hash, all, proof).empty());
   // For another block
   Checksum256 other = blockId;
   other[0] ^= 1;
   AggregateCommitInfo   otherInfo{other};
   std::span<const char> otherPreimage = otherInfo;
   CHECK(!f.verifyAgg(sha256(otherPreimage.data(), otherPreimage.size()), signed_, proof).empty());
}

// How long a check takes in the service, as the chain runs it. Printed, not
// judged: the numbers are for whoever decides where the check should run
// (gofractally/psibase#2399).
TEST_CASE("verify-bls: time of a check", "[.timing]")
{
   Fixture f;
   auto    document = vectors();
   auto    time     = [&](auto&& run)
   {
      using clock = std::chrono::steady_clock;
      double best = 1e9;
      for (int i = 0; i < 8; ++i)
      {
         f.t.startBlock();
         auto start = clock::now();
         run();
         best = std::min(best,
                         std::chrono::duration<double, std::milli>(clock::now() - start).count());
      }
      return best;
   };
   // What a transaction costs without any check
   auto nothing = time([&] { f.call("none", {}); });
   std::cout << "an action the service refuses at once: " << nothing << " ms\n";
   for (const auto& c : *document.find("cases")->as_array())
   {
      if (!*c.find("valid")->as_bool() || *c.find("method")->as_string() != "verifyAgg")
         continue;
      std::vector<Bytes> keys;
      for (const auto& key : *c.find("keys")->as_array())
         keys.push_back(fromHex(*key.as_string()));
      auto hash  = hashOf(hexOf(c, "hash"));
      auto proof = hexOf(c, "proof");
      // A block later, the same transaction is another one (its expiration)
      auto ms = time([&] { REQUIRE(f.verifyAgg(hash, keys, proof).empty()); });
      std::cout << *c.find("name")->as_string() << " (" << keys.size() << " keys): " << ms
                << " ms, less the empty action " << ms - nothing << " ms\n";
   }
}
