#include <services/test/AskRegion.hpp>

#include <psibase/dispatch.hpp>

#include <cstdlib>

using namespace TestService;

// The SDK's export (libraries/psibase/service/src/arguments.cpp). What it
// hands out here is given back with the rest of this entry's when the entry
// returns.
extern "C" void* psibase_alloc(std::uint32_t size);

void AskRegion::ask(std::uint32_t size)
{
   psibase_alloc(size);
}

std::uint32_t AskRegion::askHeap(std::uint32_t size)
{
   return static_cast<std::uint32_t>(reinterpret_cast<std::uintptr_t>(std::malloc(size)));
}

std::uint32_t AskRegion::askZeroed(std::uint32_t count, std::uint32_t size)
{
   return static_cast<std::uint32_t>(reinterpret_cast<std::uintptr_t>(std::calloc(count, size)));
}

PSIBASE_DISPATCH(AskRegion)
