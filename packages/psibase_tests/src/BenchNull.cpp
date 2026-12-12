// A measurement, not for landing: the emptiest service there is. A call of it
// costs what entering and leaving an instance costs and nothing else: it does
// not ask for its action and returns nothing.
#include <psibase/AccountNumber.hpp>

extern "C" void called(psibase::AccountNumber, psibase::AccountNumber) {}
extern "C" void __wasm_call_ctors();
extern "C" void start(psibase::AccountNumber)
{
   __wasm_call_ctors();
}
