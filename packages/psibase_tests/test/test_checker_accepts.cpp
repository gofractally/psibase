// THE SDK ASKS A CODE AND TAKES ONLY `true`
// (doc/consensus/claims-build.md, 3.5, "The library's function"). The
// service CheckerAsker, built with the C++ SDK, hands a question to
// `psibase::checkerAccepts`, the SDK's one way to ask in the run mode
// `verify`, and returns its answer. The codes it asks: one that answers what
// the proof asks for (CheckerStub: every kind of answer a code can give),
// and the chain's real checkers with real signatures.
//
// The twin of the Rust SDK's test, `the_library_asks_a_code_and_takes_only_
// true` (rust/node/psinode-native/tests/system_services.rs).
#include <catch2/catch_all.hpp>
#include <psibase/DefaultTestChain.hpp>
#include <psibase/claims.hpp>
#include <psibase/nativeTables.hpp>
#include <services/system/AuthSig.hpp>
#include <services/system/SetCode.hpp>
#include <services/system/VerifyBr1.hpp>
#include <services/system/VerifyK1.hpp>
#include <services/system/VerifyR1.hpp>
#include <services/test/CheckerAsker.hpp>
#include <services/test/CheckerStub.hpp>

using namespace psibase;
using namespace TestService;
using SystemService::SetCode;
using SystemService::VerifyBr1;
using SystemService::VerifyK1;
using SystemService::VerifyR1;
using SystemService::AuthSig::PrivateKeyInfo;

namespace
{
   // The id of the code `account` holds, which is what a claim names to
   // have that code check it. The account is a verifier of the chain.
   CodeId idOf(TestChain& t, AccountNumber account)
   {
      auto row = t.kvGet<CodeRow>(CodeRow::db, codeKey(account));
      REQUIRE(row.has_value());
      REQUIRE((row->flags & CodeRow::isVerify) != 0);
      return codeId(row->codeHash);
   }

   std::vector<char> proofFor(CheckerStub::Answer answer)
   {
      return {static_cast<char>(answer)};
   }

   const std::vector<char> aKey{'a', ' ', 'k', 'e', 'y'};

   Checksum256 filled(unsigned char byte)
   {
      Checksum256 hash;
      hash.fill(byte);
      return hash;
   }
}  // namespace

TEST_CASE("checkerAccepts: the SDK asks the code of an id and takes only true")
{
   DefaultTestChain t;
   t.addService(CheckerAsker::service, "CheckerAsker.wasm");
   t.addService(CheckerStub::service, "CheckerStub.wasm", CheckerStub::flags);
   const auto alice = t.addAccount("alice"_a);
   auto       asker = [&] { return t.from(alice).to<CheckerAsker>(); };
   const auto stub  = idOf(t, CheckerStub::service);
   const auto hash  = filled(0x5a);

   // `true` for the one byte 01 that a code returned ...
   {
      auto answer = asker().accepts(stub, hash, aKey, proofFor(CheckerStub::answersTrue));
      REQUIRE(answer.succeeded());
      CHECK(answer.returnVal() == true);
   }
   // ... and `false` for everything else a code can say. The service's run
   // goes on each time: an abort of the code that was asked is an answer.
   // (The faults: a reader that takes a size of at least 1, or the first
   // byte whatever the size; one that reads the bytes of an abort as a
   // value, which are written where a value's would be.)
   for (auto answer : {CheckerStub::answersFalse, CheckerStub::answersTrueAndMore,
                       CheckerStub::answersTwo, CheckerStub::answersNothing,
                       CheckerStub::abortsWithTrue, CheckerStub::abortsWithText})
   {
      INFO(int{answer});
      auto got = asker().accepts(stub, hash, aKey, proofFor(answer));
      REQUIRE(got.succeeded());
      CHECK(got.returnVal() == false);
   }

   // TWO QUESTIONS IN ONE ACTION. A refusal does not end the action, and
   // each answer is read from a buffer of its own: a `true` leaves nothing
   // for the answer after it.
   {
      auto twice = [&](CheckerStub::Answer first, CheckerStub::Answer second)
      {
         auto got =
             asker().acceptsTwice(stub, stub, hash, aKey, proofFor(first), proofFor(second));
         REQUIRE(got.succeeded());
         return got.returnVal();
      };
      CHECK(twice(CheckerStub::abortsWithTrue, CheckerStub::answersTrue) ==
            TwoAnswers{false, true});
      CHECK(twice(CheckerStub::answersTrue, CheckerStub::abortsWithTrue) ==
            TwoAnswers{true, false});
      CHECK(twice(CheckerStub::answersTrue, CheckerStub::answersNothing) ==
            TwoAnswers{true, false});
      CHECK(twice(CheckerStub::answersTrue, CheckerStub::answersTrue) == TwoAnswers{true, true});
   }

   // WHAT THE NODE REFUSES IS NO `false`: the service's run ends. (An id
   // the chain has bound to nothing.)
   CHECK(asker()
             .accepts(CodeId{7, 7, 7, 7, 7, 7, 7, 7}, hash, aKey,
                      proofFor(CheckerStub::answersTrue))
             .failed("the claim names code this chain does not hold"));

   // NO OTHER WAY OF THE SDK ASKS IN THIS RUN MODE: its ordinary call,
   // which every typed call of an action goes through, and the call into
   // the caller's own buffer abort where they are handed the value 3.
   // (Without the refusal either would reach the code with arguments that
   // are no question: the one would end with other words, the other would
   // return `false`.)
   CHECK(asker().byCall(stub).failed("the run mode verify is asked through checker_accepts"));
   CHECK(asker().byCallInto(stub).failed("the run mode verify is asked through checker_accepts"));
}

// REAL CHECKERS AND REAL SIGNATURES. The stored code of each checker, asked
// by its id: the hash, the key and the proof reach it at `verifySys` as the
// node hands them to the code of a transaction's claim. It accepts the
// key's signature of the hash, and not that signature for another hash nor
// a changed signature (each of which it refuses by aborting, which the
// service is answered `false` for).
//
// The checkers are those the chain runs: `verify-k1`, `verify-r1`, and
// `verify-br1`, which has a C++ build only. The faults this fails on: a
// checker that accepts by returning and answers nothing is `false` here
// for its own signature; arguments packed otherwise than the node packs
// them are refused by every one of them.
TEST_CASE("checkerAccepts: a checker's code is asked by its id about a signature")
{
   DefaultTestChain t;
   t.addService(CheckerAsker::service, "CheckerAsker.wasm");
   const auto alice = t.addAccount("alice"_a);
   auto       asker = [&] { return t.from(alice).to<CheckerAsker>(); };
   // (`verify-br1` is installed here where the chain's packages did not
   // bring it as a verifier)
   if (auto row = t.kvGet<CodeRow>(CodeRow::db, codeKey(VerifyBr1::service));
       !row || (row->flags & CodeRow::isVerify) == 0)
   {
      t.addService(VerifyBr1::service, "VerifyBr1.wasm");
      REQUIRE(t.from(SetCode::service)
                  .to<SetCode>()
                  .setFlags(VerifyBr1::service, VerifyBr1::serviceFlags)
                  .succeeded());
   }

   const auto k1 = PrivateKeyInfo::create("secp256k1");
   const auto r1 = PrivateKeyInfo::create("secp256r1");
   struct Subject
   {
      AccountNumber         checker;
      const PrivateKeyInfo* priv;
   };
   for (const auto& [checker, priv] :
        {Subject{VerifyK1::service, &k1}, Subject{VerifyR1::service, &r1},
         Subject{VerifyBr1::service, &r1}})
   {
      INFO(checker.str());
      const auto              id   = idOf(t, checker);
      const auto              spki = getSubjectPublicKeyInfo(*priv).data;
      const std::vector<char> key(spki.begin(), spki.end());
      const auto              hash = filled(0x5a);
      const auto              sig  = SystemService::AuthSig::sign(*priv, hash);
      const std::vector<char> proof(sig.begin(), sig.end());
      auto accepts = [&](const Checksum256& signedHash, const std::vector<char>& given)
      {
         auto got = asker().accepts(id, signedHash, key, given);
         REQUIRE(got.succeeded());
         return got.returnVal();
      };
      CHECK(accepts(hash, proof) == true);
      CHECK(accepts(filled(0x5b), proof) == false);
      auto changed = proof;
      changed[5] ^= 1;
      CHECK(accepts(hash, changed) == false);
   }
}
