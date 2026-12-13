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

// Two pages that nothing uses: with them the module's memory starts with
// more than one page.
char askRegionBallast[2 * 65536];

std::uint64_t AskRegion::heapTop(std::uint32_t at)
{
   auto top = reinterpret_cast<std::uintptr_t>(std::malloc(1)) + 1 +
              askRegionBallast[at % sizeof(askRegionBallast)];
   return (std::uint64_t{__builtin_wasm_memory_size(0)} << 32) | top;
}

PSIBASE_DISPATCH(AskRegion)
