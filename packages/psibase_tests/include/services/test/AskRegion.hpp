#pragma once

#include <cstdint>
#include <psibase/AccountNumber.hpp>
#include <psibase/Service.hpp>

namespace TestService
{
   // Asks this service's own `psibase_alloc` for `size` bytes, as the node
   // does before it enters a service with arguments, and uses none of them.
   // For the sizes no node asks for, because no memory holds them.
   //
   // askHeap: asks `malloc` for `size` bytes and uses none of them. The
   // service is linked the default way, so that is the SDK's own allocator
   // (libraries/psibase/service/src/simple_malloc.cpp). The result is the
   // address, which keeps the call from being optimized away.
   struct AskRegion : psibase::Service
   {
      static constexpr auto service = psibase::AccountNumber{"ask-region"};
      void                  ask(std::uint32_t size);
      std::uint32_t         askHeap(std::uint32_t size);
   };
   PSIO_REFLECT(AskRegion, method(ask, size), method(askHeap, size))
}  // namespace TestService
