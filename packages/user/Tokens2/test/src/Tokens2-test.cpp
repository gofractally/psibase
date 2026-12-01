#include <catch2/catch_all.hpp>
#include <catch2/catch_test_macros.hpp>
#include <psibase/DefaultTestChain.hpp>
#include <psibase/checkSchema.hpp>

#include "services/user/Tokens2.hpp"

using namespace psibase;
using namespace UserService;

// The service is written in Rust. What C++ code is given to call it with
// (services/user/Tokens2.hpp) has to say the same as the package does.
TEST_CASE("tokens2 schema")
{
   CHECK_SCHEMA(Tokens2);
}
