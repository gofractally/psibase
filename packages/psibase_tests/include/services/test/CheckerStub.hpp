#pragma once

#include <psibase/AccountNumber.hpp>
#include <psibase/Service.hpp>
#include <psibase/nativeTables.hpp>

#include <string_view>
#include <vector>

namespace TestService
{
   /// A checker that checks nothing: whoever asks it picks its answer. For
   /// the tests of what ASKS a checker, which have to see every answer a
   /// code can give and can get most of them out of no real checker.
   ///
   /// `verifySys` and `verifyPop` look at the proof, and at nothing else but
   /// for one answer of `verifySys` (`answersWhereNamed`, which looks at the
   /// claim's `service` as well). A proof of exactly ONE byte names the
   /// answer (`Answer`). Every other proof, a real signature among them, is
   /// answered `false`: put where a real checker's code was, it answers
   /// every proof that code accepted with a "no" that is no abort.
   ///
   /// It keeps no state, calls nothing, and is for tests only.
   struct CheckerStub : psibase::Service
   {
      static constexpr auto service = psibase::AccountNumber{"checkerstub"};
      static constexpr auto flags   = psibase::CodeRow::isVerify;

      /// What a proof of one byte asks for
      enum Answer : char
      {
         answersFalse       = 0,  // returns the one byte 00
         answersTrue        = 1,  // returns the one byte 01
         answersTwo         = 2,  // returns the one byte 02
         answersTrueAndMore = 3,  // returns the two bytes 01 00
         answersNothing     = 4,  // returns, and returns no value
         abortsWithTrue     = 5,  // aborts; its message is the one byte 01
         abortsWithText     = 6,  // aborts with `refusal`
         // `verifySys` alone: returns the one byte 01 where the claim it
         // was handed names THIS code, and no value where it names
         // anything else. "This code" is the number it was entered as:
         // the id of its code where it was asked by id (the run mode
         // `verify`), its account where it was called by account. So it
         // answers by the claim, as no real checker does: for the test of
         // what whoever asks puts into the claim's `service`.
         // (`verifyPop` has no claim and answers `false`.)
         answersWhereNamed = 7,
      };
      /// (a one-byte proof that names none of them is answered `false` too)
      static constexpr std::string_view refusal = "CheckerStub: refused";

      bool verifySys(psibase::Checksum256 transactionHash,
                     psibase::Claim       claim,
                     std::vector<char>    proof);
      bool verifyPop(psibase::AccountNumber account,
                     std::vector<char>      key,
                     std::vector<char>      proof);
   };
   PSIO_REFLECT(CheckerStub,
                method(verifySys, transactionHash, claim, proof),
                method(verifyPop, account, key, proof))
}  // namespace TestService
