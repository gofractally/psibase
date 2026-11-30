// A complete psibase service in one file: its interface, its code, and the
// two lines that publish them. Build it as a service; the result is the
// .wasm that would be set as an account's code.
#include <psibase/Service.hpp>
#include <psibase/dispatch.hpp>

#include <cstdint>
#include <string>

struct Greeter : psibase::Service
{
   static constexpr auto service = psibase::AccountNumber{"greeter"};

   /// A greeting for `name`.
   std::string greet(std::string name) { return "hello, " + name; }

   /// The sum of two numbers; aborts the transaction if it does not fit.
   std::uint32_t add(std::uint32_t a, std::uint32_t b)
   {
      psibase::check(a <= UINT32_MAX - b, "the sum does not fit");
      return a + b;
   }
};
PSIO_REFLECT(Greeter, method(greet, attr(name, utf8)), method(add, a, b))

PSIBASE_DISPATCH(Greeter)
