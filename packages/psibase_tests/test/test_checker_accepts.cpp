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
//
// EVERY CASE OF THIS FILE PASSES ONLY ON THE RUST TESTER. The node program
// written in C++ does not have the run mode `verify` of `call` yet: it
// refuses the flag's value (`Invalid call flags: 3`), so with
// -DPSIBASE_TESTER=cpp each case fails at its first question, and the run
// that compares the two testers (rust-node-psitest-compare) has each case
// in its list of those only the Rust tester passes
// (rust/node/psitest/compare.py, RUST_ONLY), where a case that begins to
// pass on the C++ tester is reported until its line is taken out. They
// wait for that node's half of doc/consensus/claims-build.md, 3.5:
// gofractally/psibase#3275. (The tag `[!shouldfail]` is not the mark for
// them: it would turn their pass on the Rust tester, which every build
// runs, into a failure.)
#include <catch2/catch_all.hpp>
#include <psibase/DefaultTestChain.hpp>
#include <psibase/claims.hpp>
#include <psibase/nativeTables.hpp>
#include <psibase/verifier.hpp>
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
   // The hash of the code `account` holds, all 32 bytes, which is what a
   // claim names to have that code check it. The account is a verifier of
   // the chain.
   Checksum256 hashOf(TestChain& t, AccountNumber account)
   {
      auto row = t.kvGet<CodeRow>(CodeRow::db, codeKey(account));
      REQUIRE(row.has_value());
      REQUIRE((row->flags & CodeRow::isVerify) != 0);
      return row->codeHash;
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

   // The DER SubjectPublicKeyInfo that names `point` as a point of the
   // curve of `type` (psibase/verifier.hpp, ecPoint, read backwards)
   std::vector<char> spkiOf(KeyType type, std::span<const unsigned char> point)
   {
      const auto        algorithm = verifier::algorithm(type);
      std::vector<char> der;
      der.push_back(0x30);
      der.push_back(static_cast<char>(algorithm.size() + 3 + point.size()));
      for (auto byte : algorithm)
         der.push_back(static_cast<char>(byte));
      der.push_back(0x03);
      der.push_back(static_cast<char>(point.size() + 1));
      der.push_back(0x00);
      for (auto byte : point)
         der.push_back(static_cast<char>(byte));
      return der;
   }
}  // namespace

TEST_CASE("checkerAccepts: the SDK asks the code a hash names and takes only true")
{
   DefaultTestChain t;
   t.addService(CheckerAsker::service, "CheckerAsker.wasm");
   t.addService(CheckerStub::service, "CheckerStub.wasm", CheckerStub::flags);
   const auto alice = t.addAccount("alice"_a);
   auto       asker = [&] { return t.from(alice).to<CheckerAsker>(); };
   const auto stub  = hashOf(t, CheckerStub::service);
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

   // TWO QUESTIONS IN ONE ACTION: each has its own answer.
   {
      auto twice = [&](CheckerStub::Answer first, CheckerStub::Answer second)
      {
         auto got =
             asker().acceptsTwice(stub, stub, hash, aKey, proofFor(first), proofFor(second));
         REQUIRE(got.succeeded());
         return got.returnVal();
      };
      // ONE FAULT ALONE FAILS EACH OF THESE.
      // A refusal does not end the action: the question after an abort is
      // asked and answered. (The fault: the abort of the asked code taken
      // for the service's own, which ends the action.)
      CHECK(twice(CheckerStub::abortsWithTrue, CheckerStub::answersTrue) ==
            TwoAnswers{false, true});
      // An answer is of its own question. (The fault: one answer given for
      // both, the second question not asked or its answer not read. Either
      // order, so that neither a kept `true` nor a kept `false` passes.)
      CHECK(twice(CheckerStub::answersTrue, CheckerStub::answersFalse) ==
            TwoAnswers{true, false});
      CHECK(twice(CheckerStub::answersFalse, CheckerStub::answersTrue) ==
            TwoAnswers{false, true});
      CHECK(twice(CheckerStub::answersNothing, CheckerStub::answersTrue) ==
            TwoAnswers{false, true});
      // After a `true`, an abort whose message is the byte 01: the byte at
      // the destination is 01 both times and only the size the node states
      // tells them apart. (The fault: a reader that goes by the byte.)
      CHECK(twice(CheckerStub::answersTrue, CheckerStub::abortsWithTrue) ==
            TwoAnswers{true, false});
      CHECK(twice(CheckerStub::answersTrue, CheckerStub::answersTrue) == TwoAnswers{true, true});

      // TWO FAULTS TOGETHER, AND NEITHER ALONE, FAIL THIS ONE: after a
      // `true`, a code that returns no value. It is `true` only for a
      // function that keeps its buffer from one question to the next AND
      // reads a value of no bytes from it. With the size read exactly, the
      // byte that is read is always one the node wrote for this question,
      // so a kept buffer by itself shows in no answer; and a value of no
      // bytes read from a zeroed buffer is `false`. The zeroed buffer of
      // each question is there against the pair, and this is its one case.
      CHECK(twice(CheckerStub::answersTrue, CheckerStub::answersNothing) ==
            TwoAnswers{true, false});
   }

   // WHAT THE NODE REFUSES IS NO `false`: the service's run ends. (A hash
   // of no code the chain holds; and one that only BEGINS as the stand-in's
   // does and then differs: nothing is named by the start of a hash.)
   CHECK(asker()
             .accepts(filled(7), hash, aKey, proofFor(CheckerStub::answersTrue))
             .failed("the claim names code this chain does not hold"));
   {
      auto alike = stub;
      alike[31] ^= 1;
      CHECK(asker()
                .accepts(alike, hash, aKey, proofFor(CheckerStub::answersTrue))
                .failed("the claim names code this chain does not hold"));
   }

   // NO OTHER WAY OF THE SDK ASKS IN THIS RUN MODE: its ordinary call,
   // which every typed call of an action goes through, and the call into
   // the caller's own buffer abort where they are handed the value 3.
   // (Without the refusal either would reach the code with arguments that
   // are no question: the one would end with other words, the other would
   // return `false`.)
   CHECK(asker().byCall(stub).failed("the run mode verify is asked through checker_accepts"));
   CHECK(asker().byCallInto(stub).failed("the run mode verify is asked through checker_accepts"));
}

// THE CLAIM THE SDK FORMS NAMES THE CODE THAT IS ASKED: its `verifier` is
// the hash the question is asked by (service/src/callInto.cpp,
// `checkerAccepts`). No real checker reads that member, and the stand-in's
// other answers go by the proof alone: so this case asks code that accepts
// only a claim which names it (CheckerStub, `answersWhereNamed`: it calls
// the code the claim names, and its own instance alone sets its mark). The
// twin of the Rust test's "the claim the library forms names the code that
// is asked".
//
// First the stand-in's rule itself, from outside the SDK's function
// (CheckerAsker, `acceptsNaming`: the code that is asked and the code the
// claim names are given apart). Asked by its hash with a claim that names
// its hash, it answers the one byte 01. Asked by its hash with a claim that
// names other code the chain holds, it returns no value. So where the SDK
// asks it, its `true` says that the claim named the code that was asked.
// The faults the last question fails on: a claim formed with any hash that
// is not the asked code's, each of which the SDK is answered `false` for.
TEST_CASE("checkerAccepts: the claim the SDK forms names the code that is asked")
{
   DefaultTestChain t;
   t.addService(CheckerAsker::service, "CheckerAsker.wasm");
   t.addService(CheckerStub::service, "CheckerStub.wasm", CheckerStub::flags);
   // The same module under a second account, compressed otherwise or not,
   // is the same code or other code; a real checker is other code for
   // certain.
   const auto alice = t.addAccount("alice"_a);
   const auto stub  = hashOf(t, CheckerStub::service);
   const auto other = hashOf(t, VerifyK1::service);
   const auto hash  = filled(0x5a);
   const auto named = proofFor(CheckerStub::answersWhereNamed);
   REQUIRE(stub != other);

   // What the stand-in answered, asked by its hash with a claim that names
   // `claimNames`
   auto naming = [&](const Checksum256& claimNames)
   {
      return t.from(alice).to<CheckerAsker>().acceptsNaming(stub, claimNames, hash, aKey, named);
   };
   {
      auto itself = naming(stub);
      REQUIRE(itself.succeeded());
      CHECK(itself.returnVal() == true);
   }
   // Other code of the chain: it is entered with the method `mark`, which
   // is no method of a real checker, and aborts. The stand-in is told of
   // the abort and aborts in its turn, as code that is told must (one that
   // went on would end the whole transaction, and did, before the stand-in
   // looked at what its call returned). The service that asked is told of
   // an abort and may go on: the question is answered `false`.
   {
      auto another = naming(other);
      REQUIRE(another.succeeded());
      CHECK(another.returnVal() == false);
   }

   // Asked through the SDK, by its hash
   auto answer = t.from(alice).to<CheckerAsker>().accepts(stub, hash, aKey, named);
   REQUIRE(answer.succeeded());
   CHECK(answer.returnVal() == true);
}

// REAL CHECKERS AND REAL SIGNATURES. The stored code of each checker, asked
// by its hash: the hash, the key and the proof reach it at `verifySys` as the
// node hands them to the code of a transaction's claim. It accepts the
// key's signature of the hash, and not that signature for another hash, a
// changed signature, or the key named as one of another curve (each of
// which it refuses by aborting, which the service is answered `false`
// for).
//
// The checkers are those the chain runs: `verify-k1`, `verify-r1`, and
// `verify-br1`, which has a C++ build only. The faults this fails on: a
// checker that accepts by returning and answers nothing is `false` here
// for its own signature; arguments packed otherwise than the node packs
// them are refused by every one of them.
TEST_CASE("checkerAccepts: a checker's code is asked by its hash about a signature")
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
      const auto              code = hashOf(t, checker);
      const auto              spki = getSubjectPublicKeyInfo(*priv).data;
      const std::vector<char> key(spki.begin(), spki.end());
      const auto              hash = filled(0x5a);
      const auto              sig  = SystemService::AuthSig::sign(*priv, hash);
      const std::vector<char> proof(sig.begin(), sig.end());
      auto accepts = [&](const Checksum256& signedHash, const std::vector<char>& given)
      {
         auto got = asker().accepts(code, signedHash, key, given);
         REQUIRE(got.succeeded());
         return got.returnVal();
      };
      CHECK(accepts(hash, proof) == true);
      CHECK(accepts(filled(0x5b), proof) == false);
      auto changed = proof;
      changed[5] ^= 1;
      CHECK(accepts(hash, changed) == false);
      // The key named as one of another curve: the same point under the
      // other 256-bit curve's identifier. No key of this checker's.
      {
         const auto type = keyType(spki);
         REQUIRE(type.has_value());
         const auto point = verifier::ecPoint(spki, *type);
         REQUIRE(!point.empty());
         const auto otherCurve =
             spkiOf(*type == KeyType::secp256k1 ? KeyType::secp256r1 : KeyType::secp256k1, point);
         REQUIRE(otherCurve != key);
         auto got = asker().accepts(code, hash, otherCurve, proof);
         REQUIRE(got.succeeded());
         CHECK(got.returnVal() == false);
      }
   }
}
