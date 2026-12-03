#include <catch2/catch_all.hpp>
#include <catch2/catch_test_macros.hpp>
#include <cmath>
#include <psibase/DefaultTestChain.hpp>
#include <psibase/checkSchema.hpp>
#include <psio/pssz.hpp>
#include <psio/pssz_view.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/commonErrors.hpp>

#include "services/user/Nft.hpp"
#include "services/user/Symbol.hpp"
#include "services/user/symbolErrors.hpp"

using namespace psibase;
using namespace UserService;
using namespace UserService::Errors;

// What this service does with a symbol (buying one from what the buyer paid
// in, the price, who holds it as its NFT moves, putting it on a token) is
// tested on a chain in the service's own tests, service/src/tests.rs. The
// scenarios that were here paid for a symbol through the old `tokens`
// service, which the service no longer bills in. What is left is the check
// that this header and the service declare the same actions.

TEST_CASE("symbol schema")
{
   CHECK_SCHEMA(Symbol);
}
