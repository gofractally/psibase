#pragma once

#include <psibase/AccountNumber.hpp>
#include <psibase/MethodNumber.hpp>
#include <psio/reflect.hpp>
#include <vector>

namespace psibase
{
   /// A synchronous call
   ///
   /// An Action represents a synchronous call between services.
   /// It is the argument to [call] and can be fetched using
   /// [getCurrentAction].
   ///
   /// Transactions also contains actions requested by the
   /// transaction authorizers.
   struct Action
   {
      AccountNumber     sender;   ///< Account sending the action
      AccountNumber     service;  ///< Service to execute the action
      MethodNumber      method;   ///< Service method to execute
      std::vector<char> rawData;  ///< Data for the method
      //
      friend bool operator==(const Action&, const Action&) = default;
#if !defined(PSIBASE_CANONICAL_PSIO) || !PSIBASE_CANONICAL_PSIO
      PSIO_REFLECT(Action, sender, service, method, rawData)
#endif
   };
#if defined(PSIBASE_CANONICAL_PSIO) && PSIBASE_CANONICAL_PSIO
   PSIO_REFLECT(Action, sender, service, method, rawData)
#endif
   inline constexpr bool psio_custom_schema(Action*)
   {
      return true;
   }

   struct Claim
   {
      AccountNumber     service;
      std::vector<char> rawData;
      friend bool       operator==(const Claim&, const Claim&) = default;
#if !defined(PSIBASE_CANONICAL_PSIO) || !PSIBASE_CANONICAL_PSIO
      PSIO_REFLECT(Claim, service, rawData)
#endif
   };

#if defined(PSIBASE_CANONICAL_PSIO) && PSIBASE_CANONICAL_PSIO
   PSIO_REFLECT(Claim, service, rawData)
#endif
   struct ClaimKey
   {
      AccountNumber     service;
      std::vector<char> rawData;
#if !defined(PSIBASE_CANONICAL_PSIO) || !PSIBASE_CANONICAL_PSIO
      PSIO_REFLECT(ClaimKey, service, rawData)
#endif
   };

#if defined(PSIBASE_CANONICAL_PSIO) && PSIBASE_CANONICAL_PSIO
   PSIO_REFLECT(ClaimKey, service, rawData)
#endif
}  // namespace psibase
