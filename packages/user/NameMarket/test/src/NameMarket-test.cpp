#include <catch2/catch_all.hpp>
#include <catch2/catch_test_macros.hpp>
#include <psibase/DefaultTestChain.hpp>
#include <psibase/checkSchema.hpp>

#include "services/user/NameMarket.hpp"

using namespace psibase;
using namespace UserService;

// What the market does is tested on a chain in the service's own tests
// (service/src/tests.rs, service/src/invite_tests.rs). This is the check that
// the C++ header and the service declare the same actions and events.

TEST_CASE("name market schema")
{
   CHECK_SCHEMA(NameMarket);
}
