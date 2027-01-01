#include <services/system/Credentials.hpp>

#include <catch2/catch_test_macros.hpp>
#include <psibase/DefaultTestChain.hpp>
#include <psibase/checkSchema.hpp>

using namespace SystemService;
using namespace psibase;

TEST_CASE("schema")
{
   CHECK_SCHEMA(Credentials);
}
