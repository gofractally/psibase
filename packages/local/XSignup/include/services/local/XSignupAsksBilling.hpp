#pragma once

// WHAT THIS SERVICE ASKS OF THE SERVICE THAT BILLS, IF THE NETWORK HAS ONE.
//
// The base system has no billing service. A network built on it may install
// one and have `transact` name it (`Transact::setBillingService`). No account
// is named here: the account asked is the one `transact` answers at run time
// (`Transact::getBillingService`), and where it answers the null account
// nothing of this is asked.
//
// What Transact itself calls a billing service by is the billing interface
// (services/system/BillingInterface.hpp). This header is the statement of
// what is asked of that service beyond it, so that the base builds without
// the service's source: the two calls made and read the answers of,
// get_billing_token and is_billing_enabled.
//
// A billing service that a network installs must answer these calls with
// these types: an answer is read as the bytes the service packed.
//
// Nothing here is checked against a billing service in this tree: there is
// none. It is held to the service where the service lives
// (tools/basesdk/untested-in-the-base.txt).

#include <cstdint>
#include <optional>
#include <psio/reflect.hpp>

namespace LocalService
{
   namespace AsksBilling
   {
      /// The calls made to the service that bills
      struct BillingAsked
      {
         /// The `tokens` token resources are billed in; nothing while the
         /// service bills in none
         std::optional<std::uint32_t> get_billing_token();

         /// Whether billing has been enabled
         bool is_billing_enabled();
      };
      PSIO_REFLECT(BillingAsked, method(get_billing_token), method(is_billing_enabled))
   }  // namespace AsksBilling
}  // namespace LocalService
