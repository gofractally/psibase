#pragma once

#include <cstdint>
#include <psibase/AccountNumber.hpp>
#include <psibase/Service.hpp>

namespace TestService
{
   // Asks this service's own `psibase_alloc` for `size` bytes, as the node
   // does before it enters a service with arguments, and uses none of them.
   // For the sizes no node asks for, because no memory holds them.
   struct AskRegion : psibase::Service
   {
      static constexpr auto service = psibase::AccountNumber{"ask-region"};
      void                  ask(std::uint32_t size);
   };
   PSIO_REFLECT(AskRegion, method(ask, size))
}  // namespace TestService
