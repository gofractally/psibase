// THE DOORS OF A VERIFY RUN (doc/consensus/claims-build.md, 4.5 and H.5;
// H.8, test 9a).
//
// The code of a claim is run for a transaction, under the budget the
// transaction states. `x-run` writes the rows of posted runs. Through
// `post` and `postFor` it takes neither the mode `verify` (a run of one
// claim's code by itself, held to no transaction's budget) nor the mode
// `verifyTransaction`, and refuses both in the service's own words;
// `verify` alone posts the check of a pushed transaction's claims. It
// posts ONE row for the transaction, however many claims it has, and the
// row holds the transaction as it was pushed: the node that takes the row
// checks all the claims under the budget, by the rule it holds the
// transaction to in a block (psibase/nativeTables.hpp,
// RunMode::verifyTransaction). The service forms no action for a claim
// and adds up nothing.
//
// A door writes its row in the subjective section of whoever calls it,
// and opens none of its own. So the refusals are asked of the doors as
// they stand, which refuse before anything is written; and the row of
// `verify` is the one the transaction service has it write for a pushed
// transaction, read in the queue before anything of the queue is run.
//
// What each case fails for: `post` or `postFor` that takes one of the two
// modes writes a row and gives no error; `verify` that posts a row for
// each claim, or a row that does not hold the pushed bytes, leaves the
// node nothing to hold to the transaction's budget; and a check that
// asks the budget of no claim runs the code of claims the transaction
// did not pay the setups of.

#include <catch2/catch_all.hpp>
#include <psibase/DefaultTestChain.hpp>
#include <psibase/claims.hpp>
#include <psibase/nativeTables.hpp>
#include <psibase/testerApi.hpp>

#include <services/local/XRun.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/AuthAny.hpp>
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
using SystemService::Accounts;
using SystemService::AuthAny;
using SystemService::NewAccountMode;
using SystemService::RTransact;
using SystemService::Transact;
using TestService::Nest;

namespace
{
   // A claim (its code by a hash nothing stored has, a key) and a proof
   Claim madeUpClaim()
   {
      Checksum256 code;
      for (std::size_t i = 0; i < code.size(); ++i)
         code[i] = static_cast<std::uint8_t>(0xc0 + i);
      return Claim{code, {'k', 'e', 'y'}};
   }
   const std::vector<char> madeUpProof{'p', 'r', 'o', 'o', 'f'};

   // The rows of the run queue in the mode `mode`
   std::vector<RunRow> rowsIn(RunMode mode)
   {
      std::vector<RunRow>               result;
      TableIndex<RunRow, std::uint64_t> queue{RunRow::db, psio::encode(psio::key{}, runPrefix()),
                                              false};
      for (auto queued : queue)
         if (queued.mode == mode)
            result.push_back(std::move(queued));
      return result;
   }
}  // namespace

TEST_CASE("x-run: the check of a transaction's claims is one row, posted by verify alone")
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

   const Claim claim = madeUpClaim();

   // A transaction with TWO claims, each with a proof, from an account
   // that asks no key of a transaction. Its budget pays for both.
   const auto sender = t.addAccount("bob");
   Action     nop{.sender = sender, .service = AccountNumber{"nop"}};
   auto       trx = t.makeTransaction({nop}, 5);
   trx.claims     = {claim, claim};
   auto pushed    = t.signTransaction(std::move(trx));
   pushed.proofs  = {madeUpProof, madeUpProof};
   const std::vector<char> packed = psio::to_pssz(pushed);

   // THROUGH post AND postFor BOTH MODES ARE REFUSED, in the service's
   // words: for an action with sender 0 (which a verify run has) and for
   // the same action with the poster as its sender (which `post` asks of
   // every action). No row is written.
   const std::string_view words = "a verify run is posted by verify";
   Action                 holding{.rawData = packed};
   Action                 own = holding;
   own.sender                 = RTransact::service;
   for (const RunMode mode : {RunMode::verify, RunMode::verifyTransaction})
      for (const Action& action : {holding, own})
      {
         INFO("the mode: " << static_cast<int>(mode));
         INFO("the action's sender: " << action.sender.str());
         const auto posted = run(xRun(RTransact::service).post(mode, action, maxTime, callback));
         REQUIRE(posted.error);
         CHECK(posted.error->find(words) != std::string::npos);
         const auto postedFor = run(xRun(RTransact::service)
                                        .postFor(AccountNumber{"alice"}, mode, action, maxTime,
                                                 callback));
         REQUIRE(postedFor.error);
         CHECK(postedFor.error->find(words) != std::string::npos);
         CHECK(!row());
      }

   // THROUGH verify: ONE row for the transaction, in the mode
   // `verifyTransaction`, which holds the transaction as it was pushed,
   // and no row in the mode `verify`. The door is entered as the chain
   // enters it: the transaction service is pushed the transaction and has
   // the door write the row. Nothing of the queue is run. (Asked of the
   // door as it stands, as the refusals above are, `verify` gets as far
   // as its write and has no section to write in.)
   //
   // What the transaction service hands the door: the transaction, 200 ms
   // for each claim's run and `onVerify` to continue with.
   REQUIRE(rowsIn(RunMode::verifyTransaction).empty());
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
   CHECK(rowsIn(RunMode::verify).empty());
   const auto rows = rowsIn(RunMode::verifyTransaction);
   REQUIRE(rows.size() == 1);
   const RunRow&      posted    = rows[0];
   const MicroSeconds checkTime = std::chrono::milliseconds{200};
   CHECK(posted.maxTime == checkTime);
   CHECK(posted.continuation.service == RTransact::service);
   CHECK(posted.continuation.method == MethodNumber{"onVerify"});
   // (the row's action is not run: it names nobody, and its data is the
   // transaction, byte for byte)
   CHECK(posted.action.sender == AccountNumber{});
   CHECK(posted.action.service == AccountNumber{});
   CHECK(posted.action.method == MethodNumber{});
   CHECK(posted.action.rawData == packed);

   // Still only for those who may post
   const auto other = run(xRun(Nest::service)
                              .verify(psio::pssz_view<SignedTransaction>{packed}, maxTime,
                                      callback));
   REQUIRE(other.error);
   CHECK(other.error->find("not allowed to post async actions") != std::string::npos);
}

// THE CHECK OF A PUSHED TRANSACTION'S CLAIMS IS HELD TO THE BUDGET THE
// TRANSACTION STATES (doc/consensus/claims-build.md, 4.5). Two claims
// under a budget that pays the setup of one. The row of the check is run,
// and nothing else: no block is started. The push is answered then, with
// the budget rule's words, which are the library's
// (psibase/claims.hpp, claim_gas::Refusal::underSetup): the check asked
// the budget before it looked for the code of either claim, which the
// chain does not hold.
//
// (The faults: a check that runs each claim by itself, where the answer
// is what the first claim's run failed with and says nothing of the
// budget; and a check that is not asked until the transaction is in a
// block, where no answer is there before a block is started.)
TEST_CASE("x-run: the check of a pushed transaction's claims is held to its budget")
{
   DefaultTestChain t;
   const Claim      claim = madeUpClaim();
   // (a transaction that asks no key: the accounts service makes an
   // account)
   auto accounts = transactor<Accounts>{Accounts::service, Accounts::service};
   auto trx      = t.makeTransaction(
       {accounts.newAccount(AccountNumber{"alice"}, AuthAny::service, NewAccountMode::requireNew)},
       5);
   trx.claims = {claim, claim};
   {
      // The smallest budget that pays one setup, with nothing for a run
      const std::vector<std::uint64_t> noRun{0};
      const auto                       forOne = claim_gas::budget(claim_gas::defaultPair, noRun);
      REQUIRE(forOne.has_value());
      const auto stated = claim_gas::gas(claim_gas::defaultPair.limit, *forOne);
      REQUIRE(stated >= claim_gas::defaultPair.setup);
      REQUIRE(stated < 2 * claim_gas::defaultPair.setup);
      trx.tapos.claimBudget = *forOne;
   }
   SignedTransaction pushed;
   pushed.transaction = psio::shared_pssz<Transaction>{trx};
   pushed.proofs      = {madeUpProof, madeUpProof};

   t.setAutoRun(false);
   auto reply =
       t.asyncPost(Transact::service, "/push_transaction?wait_for=block", PsszBody{pushed});
   REQUIRE(!reply.poll());
   REQUIRE(rowsIn(RunMode::verifyTransaction).size() == 1);
   // (the trial of the transaction, and the check of its claims)
   while (t.runQueueItem())
   {
   }
   const auto answered = reply.poll();
   REQUIRE(answered);
   const std::string body{answered->body.begin(), answered->body.end()};
   INFO(body);
   CHECK(body.find(claim_gas::to_string(claim_gas::Refusal::underSetup)) != std::string::npos);
   CHECK(rowsIn(RunMode::verifyTransaction).empty());
   CHECK(rowsIn(RunMode::verify).empty());
   // (and it is in no block: the account was not made)
   t.startBlock();
   CHECK(t.from(Accounts::service).to<Accounts>().exists(AccountNumber{"alice"}).returnVal() ==
         false);
}
