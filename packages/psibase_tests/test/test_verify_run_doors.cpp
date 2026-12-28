// THE DOORS OF A VERIFY RUN (doc/consensus/claims-build.md, H.5; H.8,
// test 9a).
//
// A verify run is the check of one claim: an action with sender 0 that
// names the claim's code by the 32 bytes of its hash. `x-run` writes the
// rows of posted runs. Through `post` and `postFor` an action has the
// poster's account as its sender, so they refuse the mode `verify` in the
// service's own words; `verify` alone posts such a row, and the action of
// its row is the entry the library forms (`makeVerify`), which the vectors
// hold to the byte (code-hash.json, `entry`;
// libraries/psibase/common/tests/claims_vectors.cpp).
//
// What each case fails for: `post` or `postFor` that takes the mode
// writes a row and gives no error; `verify` that forms the action by
// hand, with a service that is not 0 or without the hash before the
// arguments, posts an action that is not the library's.

#include <catch2/catch_all.hpp>
#include <psibase/DefaultTestChain.hpp>
#include <psibase/serviceEntry.hpp>
#include <psibase/testerApi.hpp>

#include <services/local/XRun.hpp>
#include <services/system/RTransact.hpp>
#include <services/test/Nest.hpp>

#include <cstdint>
#include <string>
#include <string_view>
#include <vector>

using namespace psibase;
using LocalService::XRun;
using SystemService::RTransact;
using TestService::Nest;

TEST_CASE("x-run: a verify run is posted by verify, and post and postFor refuse the mode")
{
   DefaultTestChain t;
   const auto       callback = MethodNumber{"onSpecTrx"};
   const auto       maxTime  = MicroSeconds{1000};
   auto             run      = [&](const Action& action)
   { return psibase::tester::runAction(t.nativeHandle(), RunMode::rpc, true, action); };
   auto xRun = [](AccountNumber sender) { return transactor<XRun>{sender, XRun::service}; };
   // (the first row of the run queue, if it has one)
   auto row = [&]
   { return t.kvGreaterEqual<RunRow>(RunRow::db, runPrefix(), psio::key_size(runPrefix())); };
   REQUIRE(!row());

   // A claim (its code by a hash, a key), a proof and the hash that was
   // signed; and the entry the library forms of them.
   Checksum256 code;
   for (std::size_t i = 0; i < code.size(); ++i)
      code[i] = static_cast<std::uint8_t>(0xc0 + i);
   Checksum256 signedHash;
   signedHash.fill(0x5a);
   const Claim             claim{code, {'k', 'e', 'y'}};
   const std::vector<char> proof{'p', 'r', 'o', 'o', 'f'};
   const Action            entry = makeVerify(signedHash, claim, proof);

   // THROUGH post AND postFor THE MODE IS REFUSED, in the service's words:
   // for the entry as it is (sender 0, which a verify run has) and for
   // the same action with the poster as its sender (which `post` asks of
   // every action). No row is written.
   const std::string_view words = "a verify run is posted by verify";
   Action                 own   = entry;
   own.sender                   = RTransact::service;
   for (const Action& action : {entry, own})
   {
      INFO("the action's sender: " << action.sender.str());
      const auto posted =
          run(xRun(RTransact::service).post(RunMode::verify, action, maxTime, callback));
      REQUIRE(posted.error);
      CHECK(posted.error->find(words) != std::string::npos);
      const auto postedFor = run(xRun(RTransact::service)
                                     .postFor(AccountNumber{"alice"}, RunMode::verify, action,
                                              maxTime, callback));
      REQUIRE(postedFor.error);
      CHECK(postedFor.error->find(words) != std::string::npos);
      CHECK(!row());
   }

   // THROUGH verify: one row in the mode `verify`, whose action is the
   // entry the library forms.
   const auto verified =
       run(xRun(RTransact::service).verify(signedHash, claim, proof, maxTime, callback));
   INFO(verified.error.value_or(""));
   REQUIRE(!verified.error);
   const auto posted = row();
   REQUIRE(posted);
   CHECK(posted->mode == RunMode::verify);
   CHECK(posted->maxTime == maxTime);
   CHECK(posted->continuation.service == RTransact::service);
   CHECK(posted->continuation.method == callback);
   CHECK(posted->action == entry);
   // (and the root's rule reads it as a verify run of that code: sender 0,
   // the 32 bytes of the hash, and after them the packed arguments)
   CHECK(posted->action.sender == AccountNumber{});
   const auto named = verifyRunNames(posted->action);
   REQUIRE(named);
   CHECK(named.codeHash == code);
   const auto args = psio::to_pssz(VerifyArgs{signedHash, claim, proof});
   CHECK(std::vector<char>(named.arguments.begin(), named.arguments.end()) == args);

   // Still only for those who may post
   const auto other =
       run(xRun(Nest::service).verify(signedHash, claim, proof, maxTime, callback));
   REQUIRE(other.error);
   CHECK(other.error->find("not allowed to post async actions") != std::string::npos);
}
