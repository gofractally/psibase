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
// A door writes its row in the subjective section of whoever calls it,
// and opens none of its own. So the refusals are asked of the doors as
// they stand, which refuse before anything is written; and the row of
// `verify` is the one the transaction service has it write for the claim
// of a pushed transaction, read in the queue before anything of the queue
// is run.
//
// What each case fails for: `post` or `postFor` that takes the mode
// writes a row and gives no error; `verify` that forms the action by
// hand, with a service that is not 0 or without the hash before the
// arguments, posts an action that is not the library's.

#include <catch2/catch_all.hpp>
#include <psibase/DefaultTestChain.hpp>
#include <psibase/nativeTables.hpp>
#include <psibase/serviceEntry.hpp>
#include <psibase/testerApi.hpp>

#include <services/local/XRun.hpp>
#include <services/system/RTransact.hpp>
#include <services/system/Transact.hpp>
#include <services/test/Nest.hpp>

#include <chrono>
#include <cstdint>
#include <string>
#include <string_view>
#include <vector>

using namespace psibase;
using LocalService::XRun;
using SystemService::RTransact;
using SystemService::Transact;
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
   // entry the library forms. The door is entered as the chain enters it:
   // the transaction service is pushed a transaction that carries the
   // claim and the proof, and has the door write a row for the claim.
   // Nothing of the queue is run. (Asked of the door as it stands, as the
   // refusals above are, `verify` gets as far as its write and has no
   // section to write in.)
   //
   // What the transaction service hands the door: the hash the
   // transaction's keys sign (`TestChain::hashToSign`), the claim and its
   // proof, 200 ms for the run and `onVerify` to continue with.
   auto verifyRows = [&]
   {
      std::vector<RunRow>               result;
      TableIndex<RunRow, std::uint64_t> queue{RunRow::db, psio::encode(psio::key{}, runPrefix()),
                                              false};
      for (auto queued : queue)
         if (queued.mode == RunMode::verify)
            result.push_back(std::move(queued));
      return result;
   };
   // (an account that asks no key of a transaction, and an action)
   const auto sender = t.addAccount("bob");
   Action     nop{.sender = sender, .service = AccountNumber{"nop"}};
   auto       trx = t.makeTransaction({nop}, 5);
   trx.claims.push_back(claim);
   auto pushed = t.signTransaction(std::move(trx));
   pushed.proofs.push_back(proof);
   const Checksum256 handed = t.hashToSign(pushed);
   const Action      formed = makeVerify(handed, claim, proof);
   REQUIRE(verifyRows().empty());

   t.setAutoRun(false);
   auto reply =
       t.asyncPost(Transact::service, "/push_transaction?wait_for=block", PsszBody{pushed});
   // (a push that is taken is answered when its block ends; one that is
   // refused, at once)
   {
      const auto refused = reply.poll();
      INFO((refused ? std::string(refused->body.begin(), refused->body.end()) : std::string{}));
      REQUIRE(!refused);
   }
   const auto rows = verifyRows();
   REQUIRE(rows.size() == 1);
   const RunRow& posted = rows[0];
   const MicroSeconds checkTime = std::chrono::milliseconds{200};
   CHECK(posted.maxTime == checkTime);
   CHECK(posted.continuation.service == RTransact::service);
   CHECK(posted.continuation.method == MethodNumber{"onVerify"});
   CHECK(posted.action == formed);
   // (and the root's rule reads it as a verify run of that code: sender 0,
   // the 32 bytes of the hash, and after them the packed arguments)
   CHECK(posted.action.sender == AccountNumber{});
   const auto named = verifyRunNames(posted.action);
   REQUIRE(named);
   CHECK(named.codeHash == code);
   const auto args = psio::to_pssz(VerifyArgs{handed, claim, proof});
   CHECK(std::vector<char>(named.arguments.begin(), named.arguments.end()) == args);

   // Still only for those who may post
   const auto other =
       run(xRun(Nest::service).verify(signedHash, claim, proof, maxTime, callback));
   REQUIRE(other.error);
   CHECK(other.error->find("not allowed to post async actions") != std::string::npos);
}
