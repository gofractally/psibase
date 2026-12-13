#include <services/test/AskRegion.hpp>

#include <psibase/dispatch.hpp>

using namespace TestService;

// The SDK's export (libraries/psibase/service/src/arguments.cpp). What it
// hands out here is given back with the rest of this entry's when the entry
// returns.
extern "C" void* psibase_alloc(std::uint32_t size);

void AskRegion::ask(std::uint32_t size)
{
   psibase_alloc(size);
}

PSIBASE_DISPATCH(AskRegion)
