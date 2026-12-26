#pragma once

#include <psibase/AccountNumber.hpp>
#include <psibase/Service.hpp>
#include <psibase/claims.hpp>
#include <psibase/crypto.hpp>

#include <vector>

namespace TestService
{
   /// The answers to two questions asked in one action
   struct TwoAnswers
   {
      bool first  = false;
      bool second = false;

      friend bool operator==(const TwoAnswers&, const TwoAnswers&) = default;
      PSIO_REFLECT(TwoAnswers, first, second)
   };

   /// A service that has claims checked (doc/consensus/claims-build.md,
   /// 3.5): the stand-in, in tests, for a service that checks a signature
   /// for itself (a sign-in). It asks through the one function the SDK has
   /// for that (`psibase::checkerAccepts`) and returns the SDK's answer, so
   /// a test holds the SDK's reading of what a code answered. The twin of
   /// the Rust SDK's stand-in, rust/node/conformance/asker.
   ///
   /// It takes the id from whoever calls it, which a real service must
   /// never do: a service asks the id the chain's record gives for the key
   /// (3.5, "Where the id comes from").
   struct CheckerAsker : psibase::Service
   {
      static constexpr auto service = psibase::AccountNumber{"checkerasker"};

      /// Whether the code `id` names accepts `proof` for `key` and `hash`:
      /// the answer of `checkerAccepts`
      bool accepts(psibase::CodeId      id,
                   psibase::Checksum256 hash,
                   std::vector<char>    key,
                   std::vector<char>    proof);

      /// Two questions in one action, the answers as they came: what a
      /// code answered the first time is no part of the second answer, and
      /// a refusal by the first does not end the action. (A proof for each
      /// question: the stand-in code of these tests, CheckerStub, picks its
      /// answer by the proof.)
      TwoAnswers acceptsTwice(psibase::CodeId      first,
                              psibase::CodeId      second,
                              psibase::Checksum256 hash,
                              std::vector<char>    key,
                              std::vector<char>    firstProof,
                              std::vector<char>    secondProof);

      /// The run mode `verify` asked of the SDK's ordinary call, which
      /// every typed call of an action goes through: the SDK refuses.
      bool byCall(psibase::CodeId id);

      /// The same of the call into the caller's own buffer
      bool byCallInto(psibase::CodeId id);
   };
   PSIO_REFLECT(CheckerAsker,
                method(accepts, id, hash, key, proof),
                method(acceptsTwice, first, second, hash, key, firstProof, secondProof),
                method(byCall, id),
                method(byCallInto, id))
}  // namespace TestService
