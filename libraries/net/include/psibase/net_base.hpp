#pragma once

#include <psibase/AccountNumber.hpp>

namespace psibase::net
{
   using producer_id                          = AccountNumber;
   using peer_id                              = int;
   static constexpr producer_id null_producer = {};

   // What consensus().validate_message gives for a message that a relay
   // forwards toward its destination at once, and never to the peer it
   // came from (a service's message for the producers: such a message
   // comes once for every transaction). Not `forwarded`: the relay drops
   // it.
   struct ForwardNotBack
   {
      bool     forwarded = false;
      explicit operator bool() const { return forwarded; }
   };
}  // namespace psibase::net
