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
   //
   // askZeroed: the same of `calloc`, for `count` blocks of `size` bytes.
   //
   // heapTop: how large the memory is and where the heap ends. The upper
   // half of the result is the pages the memory has, the lower half the
   // address after a block of one byte that `malloc` hands out now. The
   // module holds two pages that nothing uses (`at` reads a byte of them,
   // which keeps them), so that its memory starts with more than one page.
   struct AskRegion : psibase::Service
   {
      static constexpr auto service = psibase::AccountNumber{"ask-region"};
      void                  ask(std::uint32_t size);
      std::uint32_t         askHeap(std::uint32_t size);
      std::uint32_t         askZeroed(std::uint32_t count, std::uint32_t size);
      std::uint64_t         heapTop(std::uint32_t at);
   };
   PSIO_REFLECT(AskRegion,
                method(ask, size),
                method(askHeap, size),
                method(askZeroed, count, size),
                method(heapTop, at))
}  // namespace TestService
