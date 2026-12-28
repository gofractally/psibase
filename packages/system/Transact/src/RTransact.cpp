#include <services/local/XAdmin.hpp>
#include <services/local/XEvents.hpp>
#include <services/local/XRun.hpp>
#include <services/local/XTimer.hpp>
#include <services/local/XTransact.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/BillingInterface.hpp>
#include <services/system/BlockProofRow.hpp>
#include <services/system/HttpServer.hpp>
#include <services/system/RTransact.hpp>
#include <services/system/SetCode.hpp>
#include <services/system/Transact.hpp>

#include <algorithm>
#include <charconv>
#include <functional>
#include <psibase/HttpHeaders.hpp>
#include <psibase/Rpc.hpp>
#include <psibase/checker.hpp>
#include <psibase/dispatch.hpp>
#include <psibase/exactPssz.hpp>
#include <psibase/jwt.hpp>
#include <psibase/serveGraphQL.hpp>
#include <psibase/verifier.hpp>
#include <ranges>

using namespace psibase;
using namespace SystemService;
using namespace LocalService;

namespace
{
   // Must be run inside PSIBASE_SUBJECTIVE_TX
   void scheduleVerify(const Checksum256&                 id,
                       psio::pssz_view<SignedTransaction> trx,
                       bool                               verified,
                       std::optional<std::uint64_t>       speculative);

   void cancelSpeculative(const std::optional<std::uint64_t>& id);
   void forwardTransaction(psio::pssz_view<SignedTransaction> trx);
   void forwardStoredTransaction(const Checksum256& id);

   // Flushes the transaction queue and schedules all the
   // transactions in it to have their signatures verified again.
   // verifyId identifies the set of verify services.
   //
   // must be run inside a subjective-tx.
   void flushTransactions(ReverifySignaturesTable&  reverify,
                          ReverifySignaturesRecord& row,
                          const Checksum256&        verifyId)
   {
      auto available     = RTransact{}.open<AvailableSequenceTable>();
      auto nextAvailable = available.get({}).value_or(AvailableSequenceRecord{0}).nextSequence;
      bool running       = row.running;
      row                = {.endSequence = nextAvailable, .verifyId = verifyId, .running = true};
      reverify.put(row);

      if (!running)
      {
         transactor<RTransact> rtransact{RTransact::service, RTransact::service};
         to<XRun>().post(RunMode::rpc, rtransact.requeue(), MicroSeconds::max(),
                         MethodNumber{"onRequeue"});
      }
   }

   constexpr std::string_view supersededWords =
       "A later transaction of this account was applied; sign it again.";
   // (The chain keeps nothing of a sequenced transaction itself: with the
   // same sequence used and no record of the application here, it cannot
   // be told from another transaction that took the sequence.)
   constexpr std::string_view sameSequenceWords =
       "This transaction, or another of its account with the same sequence, was applied.";

   bool isSequenced(psio::pssz_view<Transaction> trx)
   {
      const std::uint16_t flags = trx.tapos().flags();
      return (flags & Tapos::sequenced_flag) != 0;
   }

   // A sequenced transaction's sequence (gofractally/psibase#2512): what
   // its `Tapos::expiration` carries
   std::int64_t sequenceOf(psio::pssz_view<Transaction> trx)
   {
      TimePointSec carried = trx.tapos().expiration();
      return carried.time_since_epoch().count();
   }

   // The last sequence the account used; 0 if none, or no such account.
   // (A call of the accounts service. Through the `db` service's door this
   // service may not read another service's rows: that door gives a
   // service the rows of its own account only. The node's own open gives
   // a privileged service any service's rows, and this service is
   // privileged: `authSequenceOf`, below, reads this same row that way,
   // and says why it does.)
   std::uint32_t lastSequence(AccountNumber account)
   {
      auto row = to<Accounts>().getAccount(account);
      return row ? row->txSequence : 0;
   }

   // What the keys of a transaction signed, and what each run that checks
   // one of its claims is handed (psibase/claims.hpp, signedHash): the
   // hash over the tag, the whole id of the block the transaction names
   // and the transaction's id. The block's id is the row of the node's
   // record of recent blocks at the slot the transaction names, as the
   // node reads it when it checks the proofs of a block. No row there:
   // the transaction is refused, with the node's text.
   Checksum256 signedHashOf(const Checksum256& id, std::uint8_t refBlockIndex)
   {
      auto row = Native::tables(KvMode::read).open<RecentBlockTable>().get(refBlockIndex);
      check(row.has_value(), namesNoBlock);
      return signedHash(row->blockId, id);
   }

   // See TrxLifetime (RTransact.hpp)
   TrxLifetime lifetimeOf(psio::pssz_view<Transaction> trx)
   {
      auto tapos = trx.tapos();
      if (!isSequenced(trx))
         return {.expiration = tapos.expiration()};
      TrxLifetime result{};
      auto        sequence = sequenceOf(trx);
      if (trx.actions().size() > 0)
         result.sender = trx.actions()[0].sender();
      result.txSequence = sequence < 0                             ? 0
                          : sequence > std::int64_t{0xffff'ffff} ? 0xffff'ffffu
                                                                   : static_cast<std::uint32_t>(sequence);
      const auto& stat = getOptionalStatus();
      if (stat && stat->head)
      {
         const BlockNum head = stat->head->header.blockNum;
         const std::uint8_t index = tapos.refBlockIndex();
         if (index & 0x80)
         {
            // The long form (one block in 8,192): the transaction lives
            // as long as its slot holds the block it names, which is
            // until the block 128 multiples of 8,192 later is written
            // there. A slot that names nothing: given up at once.
            const auto named = namedBlock(head, index);
            result.lastHead =
                named ? ((((*named >> 13) + 128) << 13) - 1) : BlockNum{1};
         }
         else
         {
            const auto age  = referenceBlockAge(head, index);
            result.lastHead = head - age + sequencedLifetimeBlocks;
         }
         // The head it is last valid after is expected a second a block
         // from here, and the block that can no longer hold it one later.
         const std::int64_t blocksLeft =
             result.lastHead >= head ? std::int64_t{result.lastHead - head} + 1 : 0;
         result.expiration = std::chrono::floor<Seconds>(stat->head->header.time) +
                             Seconds{blocksLeft + 1};
      }
      else
      {
         // No block yet: the chain refuses it (a sequenced transaction
         // names a block). Whatever is kept for it is given up at once.
         result.lastHead = 1;
      }
      return result;
   }

   // Whether the chain this run reads has applied the transaction, or can
   // no longer apply it (gofractally/psibase#2512). Lookups only.
   //
   // Not sequenced: its row is there, or its expiration has passed.
   // Sequenced: its account's last sequence is not below its own: it, or
   // a later transaction of the account, was applied.
   bool isAppliedOrDead(const Checksum256& id, psio::pssz_view<Transaction> trx)
   {
      if (isSequenced(trx))
      {
         if (trx.actions().size() == 0)
            return false;
         return sequenceOf(trx) <= std::int64_t{lastSequence(trx.actions()[0].sender())};
      }
      TimePointSec expiration = trx.tapos().expiration();
      if (const auto& stat = getOptionalStatus(); stat && stat->head)
      {
         // Every block from here on is later than the head.
         if (expiration <= stat->head->header.time)
            return true;
      }
      return isApplied(Transact::Tables{Transact::service}.open<AppliedTrxTable>(), expiration, id);
   }

   // A SEQUENCED TRANSACTION WHOSE SEQUENCE IS USED UP IS REFUSED AT ONCE,
   // before anything is run or kept for it. Unless this node has the
   // record of its own application: then it goes on as a second push of
   // an applied transaction does. (Without that record the node cannot
   // say which it was, this transaction or a later one: the words say
   // both, and the account's `applied` events say which.)
   //
   // The words of the refusal, or none.
   std::optional<std::string> supersededRefusal(const Checksum256&           id,
                                                psio::pssz_view<Transaction> trx)
   {
      if (!isSequenced(trx) || trx.actions().size() == 0)
         return {};
      AccountNumber sender   = trx.actions()[0].sender();
      auto          sequence = sequenceOf(trx);
      auto          last     = lastSequence(sender);
      if (sequence > std::int64_t{last})
         return {};
      if (RTransact::WriteOnly{RTransact::service, KvMode::read}.open<TxSuccessTable>().getView(id))
         return {};
      return txSequenceUsed(sender, sequence, last);
   }

   constexpr std::string_view proofsAndClaimsWords = "proofs and claims must have same size";

   // What this service itself refuses a transaction with before anything
   // is run or kept for it: the words, or none. (What Transact refuses in
   // checkFirstAuth, an expiry, a duplicate, an authorization, is
   // Transact's abort inside the caller's run and is not known here.)
   std::optional<std::string> ownRefusal(const Checksum256&                 id,
                                         psio::pssz_view<SignedTransaction> trx)
   {
      if (trx.transaction()->claims().size() != trx.proofs().size())
         return std::string{proofsAndClaimsWords};
      return supersededRefusal(id, *trx.transaction());
   }

   // WHO ASKS, at the two looks this node takes at a transaction before it
   // is in any block (the first sender's auth service, and the trial): what
   // Transact is told as `gateway`, and tells every auth service it asks.
   //
   // `gatewayPush`: a transaction a client pushed to this node over HTTP
   // (POST /push_transaction, at transact's own host or through an app's,
   // and a push that was held, when it is tried). The node's gateway asks,
   // and NOBODY IS SIGNED IN: no sign-in is taken from the request. An
   // account that is left to its host (auth-any, with host data) sends no
   // action of such a transaction: its auth service says no to a gateway
   // with nobody signed in. Every other account is answered as before.
   //
   // `noGateway`: what another node sent (`recv`: the gateway of the node
   // it was pushed to has looked at it, and this node will apply the block
   // that carries it with no gateway named), and what a service of this
   // node made itself (`submit`).
   constexpr std::optional<Gateway> gatewayPush{Gateway{}};
   constexpr std::optional<Gateway> noGateway{};

   // The first look. `gateway`: who asks (above).
   bool validateTransaction(const Checksum256&                 id,
                            psio::pssz_view<SignedTransaction> trx,
                            const std::optional<Gateway>&      gateway)
   {
      if (auto words = ownRefusal(id, trx))
         abortMessage(*words);
      return to<Transact>().checkFirstAuth(id, *trx.transaction(), gateway);
   }

   // Whether this node has the transaction already: it waits for its
   // signature checks or its trial, it waits to be included, or the chain
   // has applied it or can no longer apply it (`isAppliedOrDead`). Lookups
   // only (no section, nothing run).
   bool isKnown(const Checksum256& id, psio::pssz_view<Transaction> trx)
   {
      if (RTransact::Session{}.open<PendingTransactionTable>().get(id))
         return true;
      if (RTransact{}.open<UnverifiedTransactionTable>().get(id))
         return true;
      return isAppliedOrDead(id, trx);
   }

   // The service that bills, if `transact` was told of one: the account
   // its row names (`Transact::setBillingService`,
   // gofractally/psibase#3467). No row is no billing, and then nobody is
   // asked.
   std::optional<AccountNumber> billingService()
   {
      auto table = Transact{}.open<BillingServiceTable>(KvMode::read);
      auto row   = table.get({});
      if (!row)
         return std::nullopt;
      return row->service;
   }

   // A pending row is taken away WITH ITS ENTRY in the table of the
   // transactions that name the billing service (BillingSetRow), where
   // it is one of those. (One that was handed out has no entry any more;
   // erasing what is not there does nothing.) Every place that drops a
   // pending row for good goes through here. Must be run in a subjective
   // transaction.
   void removePending(PendingTransactionTable& table, const PendingTransactionRecord& row)
   {
      table.remove(row);
      if (row.namesBilling)
         RTransact::Session{}.open<BillingSetTable>().erase(row.sequence);
   }

   // THE TRANSACTION THAT NAMES THE BILLING SERVICE IS HANDED OUT FIRST,
   // AND NOBODY IS ASKED ABOUT IT (gofractally/psibase#3478; BillingSetRow
   // in the header). `next` calls this before it asks the billing service
   // whether the block has room: a billing service that aborts in that
   // call, has no code, or never says yes, holds back every other
   // transaction and not the one that takes it away. (One that DOES NOT
   // RETURN from that call holds back this one too, and everything: the
   // run `next` is called in has no time limit in either node program.
   // gofractally/psibase#3507.) `next` calls this before the soft limit
   // of a block during boot as well: the one transaction is not held to
   // that either.
   //
   // WHAT IT COSTS A CALL OF `next` THAT FINDS NONE: one lookup, in a
   // table that is empty but while such a transaction waits. No section
   // (so no lock: gofractally/psibase#2276) and no scan of the queue.
   //
   // HANDED OUT ONCE. The entry is taken away here, and the queue's own
   // pass in `next` steps over the transaction's row (`namesBilling`),
   // which stays, for `preverify` and for the answers to whoever waits,
   // until the transaction is final or has expired.
   //
   // NOTHING HERE STOPS `next`: an entry whose transaction is gone, is
   // in the chain already or has its sequence used up is dropped and the
   // next one looked at.
   //
   // THREE LIMITS. Each is of THE ORDER IN WHICH THIS NODE OFFERS WHAT
   // IT HOLDS, which is the node's own and no rule of a block: none of
   // the three is consensus, and each can be bettered without a fork.
   //
   // 1. A HAND-OUT THAT IS LOST IS NOT MADE AGAIN BY THIS SERVICE. The
   //    entry is session state, and nothing here brings it back. Where
   //    the block the transaction was handed out for is given up, or
   //    the node took the transaction from `next` and no block holds
   //    it, this service does not offer it again: its row waits here
   //    until it expires, and whoever sent it sends ANOTHER.
   //    THE SAME ONE, PUSHED HERE AGAIN, queues nothing while its row
   //    waits, AND ITS PUSHER IS NOT TOLD that the hand-out was lost.
   //    A push that waits for nothing is answered ok. One that waits
   //    for the trial run is told the trial passed. One that waits for
   //    a block, or for finality, hears nothing until the row expires.
   //    (Every other producer that has it holds an entry of its own.)
   //    ONE EXCEPTION: after the verify services change, `requeue`
   //    takes every pending row queued before the change, with an
   //    entry or without, and queues its transaction anew with a new
   //    entry (limit 3). Then it is offered again, unless the chain
   //    has it.
   //    THE NODE PROGRAM ITSELF keeps two kinds of transaction it took
   //    from `next` (blocknet.hpp; producer.rs of the node written in
   //    Rust). ONE THAT DID NOT FIT ITS BLOCK IS KEPT, also when the
   //    node stops leading: it is offered first to the next block this
   //    node produces (which refuses it if it has expired by then, as
   //    any block does). So such a hand-out is not lost if this node
   //    leads again in time. THOSE DEFERRED for code not yet compiled
   //    are offered again while the node leads and DROPPED when it
   //    stops (the node written in Rust defers none). The comment
   //    there, that this queue offers a dropped one again if the block
   //    it was taken in was abandoned, is true of an ordinary
   //    transaction and NOT OF THIS ONE.
   //    THAT IS LESS THAN AN ORDINARY TRANSACTION GETS: the queue's
   //    cursor follows forks, so an ordinary one whose block is given
   //    up is offered again.
   // 2. AHEAD OF ITS SENDER'S OTHER TRANSACTIONS. Where this one is
   //    sequenced, a transaction of `transact` that waits with a lower
   //    sequence is passed by it, and whoever waits for that one is
   //    told so (`answerSuperseded`).
   // 3. AFTER THE VERIFY SERVICES CHANGED, UNTIL `requeue` HAS RUN (a
   //    short while): an entry written before the change is left for
   //    `requeue`, which takes it away and has the transaction's
   //    signatures checked again, after which it is queued anew with a
   //    new entry. Until then a call of `next` finds none here and goes
   //    on to ask the billing service as before.
   std::optional<SignedTransaction> nextBillingSet()
   {
      auto waiting = RTransact::Session{}.open<BillingSetTable>();
      if (waiting.getIndex<0>().empty())
         return {};

      auto reverify = RTransact{}.open<ReverifySignaturesTable>();
      auto verifyId = RTransact{}.open<VerifyIdTable>().get({}).value_or(VerifyIdRecord{}).verifyId;
      auto applied  = Transact::Tables{Transact::service}.open<AppliedTrxTable>();
      std::optional<SignedTransaction> result;
      PSIBASE_SUBJECTIVE_TX
      {
         // (Every pass of the body starts from no result.)
         result.reset();
         // The verify services changed: whatever is queued has its
         // signatures checked again before it is handed out, as in
         // `next`. An entry below `endSequence` is left for `requeue`,
         // which takes it away and queues its transaction anew.
         auto invalidated = reverify.get({}).value_or(ReverifySignaturesRecord{});
         if (invalidated.verifyId != verifyId)
         {
            flushTransactions(reverify, invalidated, verifyId);
         }
         auto pending  = RTransact::Session{}.open<PendingTransactionTable>();
         auto index    = waiting.getIndex<0>();
         auto sequence = invalidated.endSequence;
         // (Looked up anew after each entry taken away; there is one
         // entry, or a few.)
         while (!result)
         {
            auto iter = index.lower_bound(sequence);
            if (iter == index.end())
               break;
            auto entry = *iter;
            sequence   = entry.sequence + 1;
            waiting.remove(entry);
            auto item = pending.get(entry.id);
            if (!item)
               continue;
            if (item->lastHead == 0)
            {
               // Not sequenced: not offered if it is in the chain already
               if (isApplied(applied, item->expiration, item->id))
                  continue;
            }
            else if (item->txSequence <= lastSequence(item->sender))
            {
               // Sequenced, and its sequence is used up
               continue;
            }
            auto data = RTransact::Session{}.open<TransactionDataTable>().get(item->id);
            if (!data)
               continue;
            result = std::move(data->trx);
         }
      }
      return result;
   }
}  // namespace

std::optional<SignedTransaction> SystemService::RTransact::next()
{
   check(getSender() == AccountNumber{}, "Wrong sender");
   // The one transaction that names the billing service, if one waits:
   // before any billing service is asked (gofractally/psibase#3478).
   if (auto first = nextBillingSet())
   {
      return first;
   }
   if (auto billing = billingService())
   {
      // THE QUESTION CARRIES THE BLOCK that is being produced
      // (`QueueQuestion`): a billing service is told of no block's start,
      // and one whose figures are of an earlier block answers for this
      // one, as if it had moved them. The row is read here and not taken
      // from a reading kept in this instance.
      const auto stat = Native::tables(KvMode::read).open<StatusTable>().get({});
      check(stat.has_value(), "missing status record");
      if (!to<BillingInterface>(*billing).canPushTransaction(
              QueueQuestion{.blockNum = stat->current.blockNum, .blockTime = stat->current.time}))
      {
         return {};
      }
   }
   else
   {
      // Soft limit for boot blocks (hard limit imposed by native storage
      // is 16 MiB for the packed block)
      constexpr std::uint32_t blockLimit = 8 * 1024 * 1024;
      if (auto sizeRow = open<BlockSizeTable>().get({}))
      {
         if (sizeRow->currentBlockSize >= blockLimit)
         {
            return {};
         }
      }
   }
   auto unapplied    = WriteOnly{}.open<UnappliedTransactionTable>();
   auto reverify     = open<ReverifySignaturesTable>();
   auto nextSequence = unapplied.get({}).value_or(UnappliedTransactionRecord{0}).nextSequence;
   auto applied      = Transact::Tables{Transact::service}.open<AppliedTrxTable>();
   std::optional<SignedTransaction> result;

   auto verifyId = open<VerifyIdTable>().get({}).value_or(VerifyIdRecord{}).verifyId;

   PSIBASE_SUBJECTIVE_TX
   {
      auto invalidated = reverify.get({}).value_or(ReverifySignaturesRecord{});
      if (invalidated.verifyId != verifyId)
      {
         flushTransactions(reverify, invalidated, verifyId);
      }
      // Every pass of the body starts from the sequence that was read
      // before it and from no result: a second pass must not start after
      // the transaction the first one found.
      result.reset();
      auto sequence = std::max(nextSequence, invalidated.endSequence);
      auto table    = Session{}.open<PendingTransactionTable>();
      auto index    = table.getIndex<1>();
      for (auto iter = index.lower_bound(sequence), end = index.end(); iter != end; ++iter)
      {
         auto item = *iter;
         sequence  = item.sequence + 1;
         // The one transaction that names the billing service is handed
         // out by `nextBillingSet`, once, and not from here.
         if (item.namesBilling)
            continue;
         if (item.lastHead == 0)
         {
            // Not sequenced: offered only if it is not in the chain
            // already. (`isApplied` answers by the first 64 bits of the
            // id: one time in 2^64 a pending transaction that is NOT in
            // the chain is passed over here and never offered by this
            // node; it then expires like one the chain refused as a
            // duplicate.)
            if (isApplied(applied, item.expiration, item.id))
               continue;
         }
         else
         {
            // SEQUENCED (gofractally/psibase#2512). One whose sequence is
            // used up is not offered: it, or a later transaction of its
            // account, was applied. (Whoever waits for it is told when the
            // block has ended: `answerSuperseded`.)
            const auto last = lastSequence(item.sender);
            if (item.txSequence <= last)
               continue;
            // ONE SENDER'S TRANSACTIONS ARE HANDED OUT IN THE ORDER OF
            // THEIR SEQUENCES. This one's turn has come; if the sender has
            // one with a lower sequence whose turn is still to come, the
            // two change places and the lower one is handed out now.
            // (One whose turn has passed was handed out before.)
            auto bySender = table.getIndex<4>();
            for (auto lower = bySender.lower_bound(std::tuple{item.sender, last + 1, std::uint64_t{0}}),
                      none  = bySender.end();
                 lower != none; ++lower)
            {
               auto first = *lower;
               if (first.sender != item.sender || first.txSequence >= item.txSequence)
                  break;
               // (Not this way: see above. Its place in the order is
               // also the key of its entry, and is not changed.)
               if (first.namesBilling)
                  continue;
               if (first.sequence > item.sequence)
               {
                  // (Both rows out before either goes back: a place in
                  // the order is one row's.)
                  table.remove(first);
                  table.remove(item);
                  std::swap(first.sequence, item.sequence);
                  table.put(first);
                  table.put(item);
                  item = first;
                  break;
               }
            }
         }
         auto trxData = Session{}.open<TransactionDataTable>();
         auto data    = trxData.get(item.id);
         check(!!data, "Internal error: missing transaction data");
         result = std::move(data->trx);
         break;
      }
      unapplied.put({sequence});
      if (!result)
      {
         to<XTransact>().removeCallback(TransactionCallbackType::nextTransaction,
                                        MethodNumber{"next"});
      }
   }
   return result;
}

std::optional<std::vector<std::optional<RunToken>>> RTransact::preverify(
    psio::pssz_view<SignedTransaction> trx)
{
   auto id = sha256(trx.transaction().bytes().data(), trx.transaction().bytes().size());
   // A lookup of one row, once for every transaction that goes into a
   // block: no section, so no lock (gofractally/psibase#2276).
   if (auto pending = open<PendingTransactionTable>().get(id))
   {
      std::vector<std::optional<RunToken>> result;
      for (auto& token : pending->verifies)
      {
         result.push_back(std::move(token));
      }
      return result;
   }
   return {};
}

namespace
{
   namespace refs
   {
      struct InnerTrace;
      struct Action
      {
         AccountNumber         sender;   ///< Account sending the action
         AccountNumber         service;  ///< Service to execute the action
         MethodNumber          method;   ///< Service method to execute
         std::span<const char> rawData;  ///< Data for the method
      };
      PSIO_REFLECT(Action, sender, service, method, rawData)

      struct ActionTrace
      {
         Action                          action;
         std::span<const char>           rawRetval;
         std::vector<InnerTrace>         innerTraces;
         std::chrono::nanoseconds        totalTime;
         std::optional<std::string_view> error;
      };
      PSIO_REFLECT(ActionTrace, action, rawRetval, innerTraces, totalTime, error)

      struct ConsoleTrace
      {
         std::string_view console;
      };
      PSIO_REFLECT(ConsoleTrace, console)

      struct InnerTrace
      {
         std::variant<ConsoleTrace, ActionTrace> inner;
      };
      PSIO_REFLECT(InnerTrace, inner)

      struct TransactionTrace
      {
         std::vector<ActionTrace>        actionTraces;
         std::optional<std::string_view> error;
         std::optional<std::uint8_t>     cause;
      };
      PSIO_REFLECT(TransactionTrace, actionTraces, error, cause)
   }  // namespace refs
   using ActionRef           = refs::Action;
   using ActionTraceRef      = refs::ActionTrace;
   using ConsoleTraceRef     = refs::ConsoleTrace;
   using InnerTraceRef       = refs::InnerTrace;
   using TransactionTraceRef = refs::TransactionTrace;

   struct PruneTrace
   {
      bool                            args = false;
      std::optional<std::string_view> operator()(psio::pssz_view<std::optional<std::string>> msg)
      {
         if (msg)
         {
            return static_cast<std::string_view>(*msg);
         }
         else
         {
            return {};
         }
      }
      ActionRef operator()(psio::pssz_view<Action> action)
      {
         return {
             .sender  = action.sender(),
             .service = action.service(),
             .method  = action.method(),
             .rawData = args ? action.rawData() : std::span<const char>{},
         };
      }
      auto operator()(psio::pssz_view<ConsoleTrace> trace)
      {
         return ConsoleTraceRef{trace.console()};
      }
      auto operator()(psio::pssz_view<ActionTrace> at)
      {
         ActionTraceRef pruned;
         pruned.error     = (*this)(at.error());
         pruned.totalTime = at.totalTime();
         pruned.rawRetval = at.rawRetval();
         pruned.action    = (*this)(at.action());
         pruned.innerTraces.reserve(at.innerTraces().size());
         for (const auto& inner : at.innerTraces())
         {
            pruned.innerTraces.push_back((*this)(inner));
         }
         return pruned;
      }
      InnerTraceRef operator()(psio::pssz_view<InnerTrace> inner)
      {
         return inner.inner().visit([this](const auto& trace)
                                    { return InnerTraceRef{(*this)(trace)}; });
      }

      auto operator()(psio::pssz_view<TransactionTrace> trace)
      {
         TransactionTraceRef pruned;
         pruned.error = (*this)(trace.error());
         pruned.cause = trace.cause().unpack();
         pruned.actionTraces.reserve(trace.actionTraces().size());
         for (const auto& at : trace.actionTraces())
         {
            pruned.actionTraces.push_back((*this)(at));
         }
         return pruned;
      }
   };

   // A trace repeats the arguments of every action, so the trace of a
   // large transaction is larger than the transaction. A trace above this
   // size, packed, is neither kept nor sent: reducedTrace stands for it.
   // The size leaves room for the row (ConfigRow's maxValueSize, 8 MiB)
   // and for the reply. The JSON text of a trace is 2 to 2.3 times its
   // bytes (hex for large arguments; member names for many small actions).
   // This service writes the text into the action that sends it and holds
   // 3 to 4.2 times the trace; what bounds a reply now is http-server and
   // x-http, which each hold the text three times in their 32 MiB.
   // Measured, a trace of 4.55 MiB of many small actions is answered and
   // one of 4.65 MiB is not; with one large argument, 5.21 and 5.31 MiB
   // (doc/migrations/2026-11-fracpack-to-pssz/pssz-conversion.md 7.12).
   constexpr std::size_t maxFullTraceSize = 13 * 1024 * 1024 / 4;

   bool isFullSize(psio::pssz_view<TransactionTrace> trace)
   {
      return psio::bytes(trace).size() <= maxFullTraceSize;
   }

   // A trace is taken apart and packed again, one function inside another
   // for every call the transaction nested (PruneTrace, the writers of the
   // packed and the JSON reply), on this service's stack, which is first in
   // its memory: running out of it is a trap, a trap cannot be caught, and
   // a trap in the block callback is the same trap at the next block, for
   // the row that caused it is still there (gofractally/psibase#2409). So
   // how deep a trace nests is measured before any of that, by a function
   // that goes no deeper than the limit: a trace that nests deeper than
   // the chain allows any transaction to (ConfigRow::callDepthCeiling; the
   // node does not produce one, and Transact-test.cpp runs the deepest it
   // does through every path here) is neither kept nor sent, like one that
   // is too large.
   constexpr std::uint32_t maxTraceCalls = ConfigRow::callDepthCeiling + 1;

   struct NestsWithin
   {
      // True if the chain of action traces from here is at most `left` long
      bool operator()(psio::pssz_view<ConsoleTrace>, std::uint32_t) const { return true; }
      bool operator()(psio::pssz_view<ActionTrace> at, std::uint32_t left) const
      {
         if (left == 0)
            return false;
         for (const auto& inner : at.innerTraces())
         {
            if (!inner.inner().visit([&](const auto& trace) { return (*this)(trace, left - 1); }))
               return false;
         }
         return true;
      }
      bool operator()(psio::pssz_view<TransactionTrace> trace) const
      {
         for (const auto& at : trace.actionTraces())
         {
            if (!(*this)(at, maxTraceCalls))
               return false;
         }
         return true;
      }
   };

   // Whether the trace is kept and sent as it is
   bool isWhole(psio::pssz_view<TransactionTrace> trace)
   {
      return isFullSize(trace) && NestsWithin{}(trace);
   }

   // What is kept and sent in place of a trace that is too large: its
   // outcome (the error, or none), and one action trace, in the name of
   // this service, whose console output says where the rest went. A client
   // reads the outcome as from any trace.
   TransactionTrace reducedTrace(psio::pssz_view<TransactionTrace> trace, bool tooDeep = false)
   {
      TransactionTrace result;
      auto&            note = result.actionTraces.emplace_back();
      note.action.sender    = RTransact::service;
      note.action.service   = RTransact::service;
      if (tooDeep)
         note.innerTraces.push_back({ConsoleTrace{std::format(
             "The trace of this transaction nests calls too deep for the packed reply {} sends: "
             "its action traces are omitted. The JSON reply has them.",
             RTransact::service.str())}});
      else if (isFullSize(trace))
         note.innerTraces.push_back({ConsoleTrace{
             std::format("The trace of this transaction nests calls deeper than the {} that {} "
                         "keeps and sends: its action traces are omitted.",
                         maxTraceCalls, RTransact::service.str())}});
      else
         note.innerTraces.push_back({ConsoleTrace{std::format(
             "The trace of this transaction is {} bytes packed, more than the {} that {} "
             "keeps and sends: its action traces are omitted.",
             psio::bytes(trace).size(), maxFullTraceSize, RTransact::service.str())}});
      if (auto error = trace.error())
         result.error = std::string{static_cast<std::string_view>(*error)};
      result.cause = trace.cause().unpack();
      return result;
   }

   void putFailed(const Checksum256&                id,
                  TimePointSec                      expiration,
                  psio::pssz_view<TransactionTrace> trace)
   {
      auto table = RTransact::Session{}.open<TxFailedTable>();
      if (isWhole(trace))
         table.put(TxFailedView{.id = id, .expiration = expiration, .trace = trace});
      else
         table.put(
             TxFailedRecord{.id = id, .expiration = expiration, .trace = reducedTrace(trace)});
   }

   std::vector<RunToken> resolveVerifies(
       std::vector<UnverifiedTransactionRecord::VerifyStatus>&& tokens)
   {
      std::vector<RunToken> result;
      for (auto& token : tokens)
      {
         result.push_back(std::move(std::get<RunToken>(token)));
      }
      return result;
   }

   // THE ONE PLACE A TRANSACTION IS TAKEN INTO THE QUEUE. It is reached
   // only when every signature check has passed and, where the chain
   // enforces authority, the trial run too (scheduleVerify, onVerify,
   // onSpecTrx). `namesBilling`: it is the one transaction that names the
   // billing service, and gets its entry here, with its row
   // (BillingSetRow; gofractally/psibase#3478).
   //
   // Must be run in a subjective transaction
   void queueTransaction(const Checksum256&                                       id,
                         const TrxLifetime&                                       lifetime,
                         std::vector<UnverifiedTransactionRecord::VerifyStatus>&& verifies,
                         std::optional<std::uint64_t>                             speculative,
                         bool                                                     namesBilling)
   {
      auto pending = RTransact{}.open<PendingTransactionTable>();
      // Find the next sequence number
      auto available = RTransact{}.open<AvailableSequenceTable>();
      auto sequence  = available.get({}).value_or(AvailableSequenceRecord{0}).nextSequence;
      available.put({sequence + 1});
      pending.put({.id         = id,
                   .expiration = lifetime.expiration,
                   .ctime      = std::chrono::time_point_cast<psibase::Seconds>(
                       std::chrono::system_clock::now()),
                   .sequence     = sequence,
                   .verifies     = resolveVerifies(std::move(verifies)),
                   .speculative  = speculative,
                   .sender       = lifetime.sender,
                   .txSequence   = lifetime.txSequence,
                   .lastHead     = lifetime.lastHead,
                   .namesBilling = namesBilling});
      if (namesBilling)
         RTransact::Session{}.open<BillingSetTable>().put({.sequence = sequence, .id = id});

      // Tell native that we have a transaction
      to<XTransact>().addCallback(TransactionCallbackType::nextTransaction, MethodNumber{"next"});
      to<XTransact>().addCallback(TransactionCallbackType::preverifyTransaction,
                                  MethodNumber{"preverify"});
   }

   // Checks whether the set of verify services has changed
   // and flushes the transaction queue if they have.
   // Should be run at the end of a block.
   void checkReverify(const Checksum256& headId)
   {
      auto verifyIdTable = RTransact{}.open<VerifyIdTable>();
      auto verifySeq     = to<SetCode>().verifySeq();
      auto verifyId      = verifyIdTable.get({}).value_or(VerifyIdRecord{});
      if (verifyId.verifyCodeSequence != verifySeq)
      {
         verifyId = {verifySeq, headId};
         verifyIdTable.put(verifyId);
      }

      auto reverify = RTransact{}.open<ReverifySignaturesTable>();
      PSIBASE_SUBJECTIVE_TX
      {
         auto row = reverify.get({}).value_or(ReverifySignaturesRecord{});
         if (verifyId.verifyId != row.verifyId)
         {
            flushTransactions(reverify, row, verifyId.verifyId);
         }
      }
   }

   using ClientFilter = std::function<bool(const TraceClientInfo&)>;
   bool noFilter(const TraceClientInfo&)
   {
      return true;
   }

   // Returns a tuple containing:
   // 1. Vector of sockets waiting for a JSON response
   // 2. Vector of sockets waiting for a binary response
   //
   // Removes any clients from TraceClientTable for whom replies have been claimed.
   using ClaimedSockets = std::tuple<std::vector<std::int32_t>, std::vector<std::int32_t>>;
   auto claimClientReply(const psibase::Checksum256& id, const ClientFilter& clientFilter)
       -> ClaimedSockets
   {
      {
         auto                      clients = RTransact{}.open<TraceClientTable>();
         std::vector<std::int32_t> json_clients, bin_clients;

         auto socketClaimed = [&](const auto& client)
         {
            return std::ranges::contains(json_clients, client.socket) ||
                   std::ranges::contains(bin_clients, client.socket);
         };

         PSIBASE_SUBJECTIVE_TX
         {
            // The body may run again (a commit that cannot apply a socket
            // change returns false): each pass starts with nothing claimed,
            // or a socket would be listed, and answered, once per pass.
            json_clients.clear();
            bin_clients.clear();
            if (auto row_opt = clients.get(id))
            {
               auto& row = *row_opt;

               auto filtered = row.clients | std::views::filter(clientFilter);
               for (const auto& client : filtered)
               {
                  to<HttpServer>().claimReply(client.socket);
                  auto& clientList = client.json ? json_clients : bin_clients;
                  clientList.push_back(client.socket);
               }

               std::erase_if(row.clients, socketClaimed);

               if (row.clients.empty())
                  clients.remove(row);
               else
                  clients.put(row);
            }
         }

         return {std::move(json_clients), std::move(bin_clients)};
      }
   }

   struct FinalizedBlocks
   {
      psibase::BlockNum  first;  // First finalized block
      size_t             count;  // Number of finalized blocks
      psibase::BlockTime time;   // Time of the last finalized block
      // The ids of the irreversible blocks this node still knew
      std::vector<std::pair<psibase::BlockNum, psibase::Checksum256>> ids;

      std::optional<PushBlock> block(psibase::BlockNum num) const;
      std::optional<psibase::Checksum256> id(psibase::BlockNum num) const;
   };

   std::string hexId(const psibase::Checksum256& id)
   {
      static constexpr char digits[] = "0123456789abcdef";
      std::string           result;
      result.reserve(id.size() * 2);
      for (auto byte : id)
      {
         auto b = static_cast<unsigned char>(byte);
         result.push_back(digits[b >> 4]);
         result.push_back(digits[b & 15]);
      }
      return result;
   }

   std::optional<PushBlock> FinalizedBlocks::block(psibase::BlockNum num) const
   {
      for (const auto& [n, id] : ids)
         if (n == num)
            return PushBlock{n, hexId(id)};
      return {};
   }

   std::optional<psibase::Checksum256> FinalizedBlocks::id(psibase::BlockNum num) const
   {
      for (const auto& [n, id] : ids)
         if (n == num)
            return id;
      return {};
   }

   // The head this run reads
   std::optional<PushBlock> currentHead()
   {
      if (auto stat = getOptionalStatus(); stat && stat->head)
         return PushBlock{stat->head->header.blockNum, hexId(stat->head->blockId)};
      return {};
   }

   auto finalizeBlocks(const psibase::BlockInfo& headInfo) -> std::optional<FinalizedBlocks>
   {
      const auto& head       = headInfo.header;
      auto        commitNum  = head.commitNum;
      auto        reversible = RTransact::WriteOnly{}.open<ReversibleBlocksTable>();
      reversible.put({.blockNum = head.blockNum, .time = head.time, .id = headInfo.blockId});

      BlockTime irreversibleTime = {};

      std::optional<FinalizedBlocks> result;
      for (auto r : reversible.getIndex<0>())
      {
         if (r.blockNum > commitNum)
            break;

         if (!result)
         {
            result = FinalizedBlocks{.first = r.blockNum, .count = 1, .time = r.time};
            result->ids.emplace_back(r.blockNum, r.id);
         }
         else
         {
            // Don't send responses for transactions in the current block,
            // because the client expects the results of the transaction
            // to be visible to queries, which doesn't happen till after onBlock.
            if (r.blockNum < head.blockNum)
               result->count++;
            result->time = r.time;
            result->ids.emplace_back(r.blockNum, r.id);
         }

         if (r.blockNum < commitNum)
         {
            // A block is irreversible if r.blockNum <= commitNum. The reason that the last
            // irreversible block is not removed here is so there will always be at least one
            // irreversible block to provide irreversibleTime.
            reversible.remove(r);
         }
      }

      return result;
   }

   void incFailedCount()
   {
      auto statsTable = RTransact::Session{}.open<TxStatsTable>();
      auto stats      = statsTable.get({}).value_or(TxStatsRecord{});
      ++stats.failed;

      --stats.unprocessed;
      statsTable.put(stats);
   }

   void stopTracking(const std::vector<psibase::Checksum256>& txids, TxStatsRecord statsDelta)
   {
      auto pendingTxTable = RTransact::Session{}.open<PendingTransactionTable>();
      auto dataTable      = RTransact::Session{}.open<TransactionDataTable>();
      auto statsTable     = RTransact::Session{}.open<TxStatsTable>();

      PSIBASE_SUBJECTIVE_TX
      {
         for (auto id : txids)
         {
            if (auto pending = pendingTxTable.get(id))
            {
               removePending(pendingTxTable, *pending);
               cancelSpeculative(pending->speculative);
            }
            dataTable.erase(id);
         }
         auto stats = statsTable.get({}).value_or(TxStatsRecord{});
         stats.unprocessed -= txids.size();
         stats.succeeded += statsDelta.succeeded;
         stats.failed += statsDelta.failed;
         stats.expired += statsDelta.expired;
         statsTable.put(stats);
      }
   }

   // The levels of gofractally/psibase#2419 as the query names them
   constexpr std::string_view levelName(PushLevel level)
   {
      switch (level)
      {
         case PushLevel::none:
            return "none";
         case PushLevel::speculative:
            return "speculative";
         case PushLevel::block:
            return "block";
         case PushLevel::final:
            return "final";
      }
      return "";
   }

   bool waitsFor(const TraceClientInfo& client, PushLevel level)
   {
      return client.waitFor == static_cast<std::uint8_t>(level);
   }
   ClientFilter atLevel(PushLevel level)
   {
      return [level](const TraceClientInfo& client) { return waitsFor(client, level); };
   }
   bool anyAtLevel(const TraceClientRow& row, PushLevel level)
   {
      return std::ranges::any_of(row.clients, atLevel(level));
   }

   constexpr std::string_view outcomeOk          = "ok";
   constexpr std::string_view outcomeTrialFailed = "trial_failed";
   constexpr std::string_view outcomeFailed      = "failed";
   constexpr std::string_view outcomeExpired     = "expired";

   constexpr std::string_view expiredWords =
       "The transaction expired before it was in a block.";

   // A reply to a push (PushReply), over a trace that is read where it lies
   struct Answer
   {
      PushLevel                                                 level;
      std::string_view                                          outcome = outcomeOk;
      std::optional<PushBlock>                                  head    = {};
      std::optional<PushBlock>                                  block   = {};
      std::optional<psio::pssz_view<psibase::TransactionTrace>> trace   = {};
      // For an outcome that is not ok and has no trace to take it from
      std::string_view error = {};
      // A failed trial: the action of the transaction that failed, where
      // the trace and the transaction said which (failedPushAction)
      std::optional<PushRefusalAction> action = {};
      // block, final, ok: the proof that the transaction is in `block`,
      // where the node could make it
      const InclusionProof* proof = nullptr;
   };

   // PushReply over a pruned trace: the same on the wire
   struct PushReplyRef
   {
      std::string_view                   level;
      std::string_view                   outcome;
      std::string                        id;
      std::optional<PushBlock>           head;
      std::optional<PushBlock>           block;
      std::optional<TransactionTraceRef> trace;
      std::optional<std::string_view>    error;
      std::optional<PushRefusal>         refusal;
      std::optional<InclusionProof>      proof;
   };
   PSIO_REFLECT(PushReplyRef, level, outcome, id, head, block, trace, error, refusal, proof)

   PushReplyRef makeReply(const psibase::Checksum256& id, const Answer& answer)
   {
      PushReplyRef reply{.level   = levelName(answer.level),
                         .outcome = answer.outcome,
                         .id      = hexId(id),
                         .head    = answer.head,
                         .block   = answer.block};
      if (answer.trace)
         reply.trace = PruneTrace{true}(*answer.trace);
      if (answer.outcome != outcomeOk)
      {
         if (reply.trace && reply.trace->error)
            reply.error = reply.trace->error;
         else if (!answer.error.empty())
            reply.error = answer.error;
         else
            reply.error = std::string_view{"The transaction failed."};
         // A failed trial says who refused it and with what: the refusal,
         // made in ONE place (makePushRefusal) as the body of a push this
         // service refuses itself is. The words are this service's own
         // where there is no failed trace (a duplicate). What failed in a
         // block or expired carries none: the block's trace, where there
         // is one, has the cause (doc/consensus/host-api.md, section 16).
         if (answer.outcome == outcomeTrialFailed)
            reply.refusal = makePushRefusal(id, answer.trace, *reply.error, answer.action);
      }
      else if (answer.proof)
         reply.proof = *answer.proof;
      return reply;
   }

   void sendReply(const ClaimedSockets& clients, const psibase::Checksum256& id, Answer answer)
   {
      const auto& [jsonClients, binClients] = clients;

      if (jsonClients.empty() && binClients.empty())  // failsafe
         return;

      // Also for a trace read from a row: whatever was stored, what
      // cannot be packed again here is answered reduced and never retried.
      if (answer.trace && !isWhole(*answer.trace))
      {
         auto reduced = psio::to_pssz(reducedTrace(*answer.trace));
         answer.trace = psio::pssz_view<TransactionTrace>{reduced};
         return sendReply(clients, id, answer);
      }

      PushReplyRef reply = makeReply(id, answer);

      ActionViewBuilder<HttpServer> http{getReceiver(), HttpServer::service};

      // The action is packed once; the socket, its first argument, is
      // overwritten in place for each client.
      // The reply is an HttpReply or a source of one.
      auto send = [&](const auto& httpReply, const std::vector<std::int32_t>& sockets)
      {
         auto action = http.sendReply(0, httpReply);
         auto args   = *psio::as_mutable_view(action).rawData();
         for (auto socket : sockets)
         {
            args.template get<0>() = socket;
            call(action.data(), action.size());
         }
      };

      if (!jsonClients.empty())
      {
         // The body is the JSON text of the reply, written into the action:
         // the text is measured (check) and never has a buffer of its own.
         // A trace may hold a string with no JSON text (an abort message that
         // is not UTF-8): the clients are told so rather than left waiting.
         auto body = psio::ijson_of(reply);
         if (body.check().ok())
         {
            send(BasicHttpReply<decltype(body)>{.contentType = "application/json",
                                                .body        = std::move(body),
                                                .headers     = allowCors()},
                 jsonClients);
         }
         else
         {
            std::string_view msg = "The transaction trace has no JSON text";
            send(HttpReply{.status      = HttpStatus::internalServerError,
                           .contentType = "text/plain",
                           .body        = std::vector(msg.begin(), msg.end()),
                           .headers     = allowCors()},
                 jsonClients);
         }
      }

      if (!binClients.empty())
      {
         // The body is the packed reply, as bytes: at most
         // maxFullTraceSize and a little. Packed, the reply nests two
         // levels deeper than its trace alone (the reply and its optional
         // member), and the deepest trace there is, with an error at its
         // deepest call, is within two levels of what a packed value may
         // nest: such a reply is sent with the marker in place of the
         // trace, never refused and never a trap.
         std::vector<char> packedReply;
         if (psio::encode_pssz_checked(psio::pssz{}, reply, packedReply).ok())
         {
            send(HttpReply{.contentType = "application/octet-stream",
                           .body        = std::move(packedReply),
                           .headers     = allowCors()},
                 binClients);
         }
         else
         {
            check(answer.trace.has_value(), "A reply without a trace can be packed");
            auto reduced = psio::to_pssz(reducedTrace(*answer.trace, true));
            answer.trace = psio::pssz_view<TransactionTrace>{reduced};
            sendReply(ClaimedSockets{{}, binClients}, id, answer);
         }
      }
   }

   // This function should only be called for a transaction id that has clients waiting for it.
   void sendReply(const psibase::Checksum256& id,
                  const Answer&               answer,
                  const ClientFilter&         clientFilter = noFilter)
   {
      sendReply(claimClientReply(id, clientFilter), id, answer);
   }

   // The trial failed, or a signature did not check, or the transaction
   // was refused before either: everyone who waits is told now, whatever
   // level they asked for. Nothing is queued.
   //
   // `head` is the head the TRIAL ran against and no other. A run and its
   // continuation read one head, so in the trial's own continuation
   // (`trialRun`) it is the head this run reads. A signature check is
   // another run and may read a later head: there, the head is the one
   // that was kept when the trial ended (keepTrial), or it is not said.
   //
   // `action` is the action of the transaction that failed, where the
   // trace is the trial's and said which (reportSpeculativeFailure).
   void sendTrialFailed(const psibase::Checksum256&                 id,
                        psio::pssz_view<psibase::TransactionTrace> trace,
                        bool                                        trialRun,
                        const std::optional<PushRefusalAction>&     action = {})
   {
      std::optional<PushBlock> head;
      if (trialRun)
         head = currentHead();
      else if (auto row = RTransact{}.open<TraceClientTable>().get(id))
         head = row->trialHead;
      sendReply(id, Answer{.level   = PushLevel::speculative,
                           .outcome = outcomeTrialFailed,
                           .head    = head,
                           .trace   = trace,
                           .action  = action});
   }

   // The trial has passed and the signatures are checked: whoever waits
   // for `speculative` is told. `trace` is the trial's when this run is
   // the trial's continuation, and `head` is then the head this run reads
   // (a run and its continuation read one head). From any other run (a
   // signature check, which may read a later head; a push) the trace and
   // the head are what was kept when the trial ended (keepTrial), or are
   // not said: no trial was made, or it was answered to whoever asked
   // first.
   void sendTrialPassed(const psibase::Checksum256&                               id,
                        std::optional<psio::pssz_view<psibase::TransactionTrace>> trace)
   {
      auto row = RTransact{}.open<TraceClientTable>().get(id);  // a lookup: no section
      if (!row || !anyAtLevel(*row, PushLevel::speculative))
         return;
      Answer answer{.level = PushLevel::speculative, .trace = trace};
      if (trace)
         answer.head = currentHead();
      else
      {
         if (!row->trial.empty())
            answer.trace = psio::pssz_view<TransactionTrace>{row->trial};
         answer.head = row->trialHead;
      }
      sendReply(id, answer, atLevel(PushLevel::speculative));
   }

   // Must be run in a subjective transaction. A trial that passed while
   // the signatures are still being checked: the head it ran against is
   // kept, and its trace for whoever waits for `speculative`. This runs in
   // the trial's continuation, which reads the head the trial read.
   void keepTrial(const psibase::Checksum256& id, psio::pssz_view<psibase::TransactionTrace> trace)
   {
      auto clients = RTransact{}.open<TraceClientTable>();
      auto row     = clients.get(id);
      if (!row)
         return;
      // The head for everyone (a signature that fails later is told with
      // it), the trace only for whoever will be sent it.
      if (!anyAtLevel(*row, PushLevel::speculative))
         row->trial.clear();
      else if (isWhole(trace))
      {
         auto bytes = psio::bytes(trace);
         row->trial.assign(bytes.begin(), bytes.end());
      }
      else
         row->trial = psio::to_pssz(reducedTrace(trace));
      row->trialHead = currentHead();
      clients.put(*row);
   }

   // What a trial of a transaction that is in the chain is refused with
   // (Transact's words, which are all the node reports of its abort): a
   // duplicate reads the same whether a trial found it or a lookup did.
   constexpr std::string_view duplicateWords = "duplicate transaction";

   // IN THE CHAIN, AND NO RECORD OF IT HERE (gofractally/psibase#2511).
   // The record of an application (TxSuccessTable) is made only when
   // somebody waits on this node at that moment (onTrx). A transaction
   // that came from another producer (recv), or whose only client asked
   // for `speculative`, is applied with nobody waiting; it stays queued
   // here until it expires, and is not offered again (next). Whoever
   // waits for such a transaction waits for an application that is past:
   // nothing would answer but the expiration. It can never be applied
   // again in this chain, so the answer is the one a trial of it gives.
   //
   // `applied` and `success` are read in one state: the published head
   // (a push) or the block that is ending (onBlock).
   //
   // (isApplied answers by 64 bits of the id: one time in 2^64 this is
   // said of a transaction that is not in the chain, as in `next`.)
   //
   // THIS IS THE ANSWER FOR A TRANSACTION THAT IS NOT SEQUENCED
   // (gofractally/psibase#2512): its row in transact's table says that it,
   // and no other, was applied. The chain keeps nothing of a sequenced
   // transaction itself, only its account's last sequence, and the same
   // state there (in the chain, no record here) is a sequence that is
   // used up: a push of it is refused before anything is kept
   // (`supersededRefusal`), and one that waits when the block ends is told
   // then (`answerSuperseded`), both in words that say what the node
   // knows. Asked about a sequenced transaction this is false.
   template <typename Applied, typename Success>
   bool appliedUnrecorded(const Applied&        applied,
                          const Success&        success,
                          const Checksum256&    id,
                          psibase::TimePointSec expiration)
   {
      return isApplied(applied, expiration, id) && !success.getView(id);
   }

   // Everyone who waits for the transaction is told that it is in the
   // chain already, in the words of a trial that was refused for it. No
   // trial was made: no head and no trace.
   void sendDuplicate(const psibase::Checksum256& id)
   {
      sendReply(id, Answer{.level   = PushLevel::speculative,
                           .outcome = outcomeTrialFailed,
                           .error   = duplicateWords});
   }

   // THE PROOF THAT A TRANSACTION IS IN ITS BLOCK (gofractally/psibase#3278;
   // InclusionProof.hpp, BlockProofRow.hpp). The service makes it from the
   // block's row of the block log, which the node has written before the
   // block's callbacks run. This service may open the log (it is
   // privileged), outside a transaction: in a block callback and in a
   // query.
   //
   // NOTHING ON THIS PATH MAY TRAP: a trap in onBlock rolls the callback
   // back and repeats at every block. Whatever cannot be read or does not
   // check gives no proof, and the answer goes out without one.
   //
   // The row is megabytes for a large block. Only what a proof needs is
   // copied out of it (kvGet with an offset): never the signatures.
   struct BlockLogRead
   {
      UniqueKvHandle       handle{psibase::kvOpen(DbId::blockLog, {}, KvMode::read)};
      std::array<char, 4>  key;

      explicit BlockLogRead(BlockNum blockNum)
          : key{static_cast<char>(blockNum >> 24), static_cast<char>(blockNum >> 16),
                static_cast<char>(blockNum >> 8), static_cast<char>(blockNum)}
      {
      }
      // (the reader of BlockProofRow.hpp)
      std::uint32_t operator()(std::uint32_t offset, std::span<char> dest) const
      {
         auto size = raw::kvGet(handle, key.data(), key.size(), dest.data(),
                                static_cast<std::int32_t>(dest.size()), offset);
         return size < 0 ? noBlockLogRow : static_cast<std::uint32_t>(size);
      }
   };

   // What the proofs of block `blockNum` are made from, built once for
   // the block, if the block the log holds there is `blockId`
   std::optional<BlockProofs> blockProofsOf(BlockNum blockNum, const Checksum256& blockId)
   {
      BlockLogRead read{blockNum};
      auto         proofs = blockLogRowProofs(read);
      if (proofs && proofs->blockId() != blockId)
         proofs.reset();
      return proofs;
   }

   // The proof of one transaction of that block. It is checked here as
   // whoever is handed it will check it, before it is sent.
   std::optional<InclusionProof> proofOf(const std::optional<BlockProofs>& proofs,
                                         const Checksum256&                id)
   {
      if (!proofs)
         return {};
      auto place = proofs->placeOf(id);
      if (!place)
         return {};
      auto proof = proofs->proof(*place);
      if (!checkInclusionProof(id, proof, proofs->blockId()))
         return {};
      return proof;
   }

   const InclusionProof* orNone(const std::optional<InclusionProof>& proof)
   {
      return proof ? &*proof : nullptr;
   }

   // The accounts the top-level actions of a transaction were sent as:
   // at most maxKeptSenders, each once. They are read from the
   // transaction itself, which the trace holds: the top of a trace is
   // not the transaction's actions but the one call of this chain's
   // processTransaction, sent as nobody, whose arguments are the
   // transaction (the verification of each signature is beside it, with
   // other arguments). A trace that was reduced holds no transaction and
   // gives no accounts: its senders are answered when they name the block.
   std::vector<AccountNumber> sendersOf(psio::pssz_view<psibase::TransactionTrace> trace)
   {
      std::vector<AccountNumber> result;
      for (const auto& at : trace.actionTraces())
      {
         const auto action = at.action();
         if (action.sender().unpack() != AccountNumber{} ||
             action.service().unpack() != Transact::service ||
             action.method().unpack() != MethodNumber{})
            continue;
         const auto                  raw = action.rawData();
         const std::span<const char> args{raw.data(), raw.size()};
         if (!psio::validate_pssz<ProcessTransactionArgs>(args).ok())
            continue;
         const auto transaction = psio::pssz_view<ProcessTransactionArgs>{args}.transaction();
         const std::span<const char> bytes = psio::bytes(transaction);
         if (!psio::validate_pssz<psibase::Transaction>(bytes).ok())
            continue;
         for (const auto& sent : psio::pssz_view<psibase::Transaction>{bytes}.actions())
         {
            const AccountNumber sender = sent.sender();
            if (std::ranges::find(result, sender) != result.end())
               continue;
            if (result.size() == maxKeptSenders)
               return result;
            result.push_back(sender);
         }
      }
      return result;
   }

   // Until when the node keeps which block a transaction is in: for
   // twice the time the transaction had to live when this node took the
   // push, counted from then. `expiration` as this node keeps it
   // (TrxLifetime); `accepted` the time of the head when the first push
   // somebody waits for was taken (TraceClientRow). So one that is
   // applied in its last second is still kept for its whole life after
   // it expires. THE ONE PLACE that says how long.
   TimePointSec keepUntilOf(TimePointSec expiration, TimePointSec accepted)
   {
      return expiration > accepted ? expiration + (expiration - accepted) : expiration;
   }

   // The most rows whose time has passed that one block removes
   constexpr std::size_t maxKeptForgotten = 256;

   // Run at the end of every block: the kept records whose time has
   // passed are removed, oldest first, by their place in the order of
   // their times. Nothing else is read.
   void forgetKept(BlockTime now)
   {
      auto                      kept = RTransact::WriteOnly{}.open<TxKeptTable>();
      const auto                at   = std::chrono::floor<Seconds>(now);
      std::vector<TxKeptRecord> past;
      for (auto row : kept.getIndex<1>())
      {
         if (row.keepUntil >= at || past.size() == maxKeptForgotten)
            break;
         past.push_back(std::move(row));
      }
      for (const auto& row : past)
         kept.remove(row);
   }

   // The transaction is applied in a block. Everyone who still waits is
   // told at the level they asked for and no higher: `final` only when
   // `isFinal`.
   void sendApplied(const psibase::Checksum256&                 id,
                    const std::optional<PushBlock>&             block,
                    psio::pssz_view<psibase::TransactionTrace> trace,
                    bool                                        isFinal,
                    const InclusionProof*                       proof = nullptr)
   {
      sendReply(id,
                Answer{.level = PushLevel::block, .block = block, .trace = trace, .proof = proof},
                atLevel(PushLevel::block));
      if (isFinal)
      {
         sendReply(id,
                   Answer{.level = PushLevel::final, .block = block, .trace = trace, .proof = proof},
                   atLevel(PushLevel::final));
         // Nobody is left waiting for `speculative` by now (it is answered
         // when the transaction is queued). One that is, is told what it
         // asked: the trial passed. The trace here is not the trial's.
         sendReply(id, Answer{.level = PushLevel::speculative}, atLevel(PushLevel::speculative));
      }
   }

   void sendReplies(const std::vector<psibase::Checksum256>& txids,
                    const FinalizedBlocks&                   finalized)
   {
      auto successfulTxs = RTransact::WriteOnly{}.open<TxSuccessTable>();
      auto failedTxs     = RTransact::Session{}.open<TxFailedTable>();

      TxStatsRecord stats{};

      // What the proofs of one block are made from: made once for a
      // block, for the transactions of it that follow one another here
      std::optional<BlockNum>    proofsBlock;
      std::optional<BlockProofs> proofs;

      for (auto id : txids)
      {
         // What keeps the bytes of the trace alive
         std::optional<psio::shared_pssz<TxSuccessRecord>> successStorage;
         std::optional<psio::shared_pssz<TxFailedRecord>>  failedStorage;

         if (auto tx = successfulTxs.getView(id))
         {
            successfulTxs.remove(**tx);
            successStorage = std::move(tx);
            PSIBASE_SUBJECTIVE_TX
            {
               // It is possible for a tx to have both failed and successful associated traces.
               // We want to prefer the successful result, so here we remove the failed trace
               //   (if it exists).
               failedTxs.erase(id);
            }
            ++stats.succeeded;
            const BlockNum                blockNum = (*successStorage)->blockNum();
            std::optional<InclusionProof> proof;
            if (auto blockId = finalized.id(blockNum))
            {
               if (proofsBlock != blockNum)
               {
                  proofs      = blockProofsOf(blockNum, *blockId);
                  proofsBlock = blockNum;
               }
               proof = proofOf(proofs, id);
            }
            sendApplied(id, finalized.block(blockNum), (*successStorage)->trace(), true,
                        orNone(proof));
         }
         else
         {
            // The body only takes the row; what depends on it (the count)
            // is done once, after the commit.
            PSIBASE_SUBJECTIVE_TX
            {
               failedStorage = failedTxs.getView(id);
               if (failedStorage)
                  failedTxs.remove(**failedStorage);
            }
            if (failedStorage)
            {
               ++stats.failed;
               sendReply(id, Answer{.level   = PushLevel::block,
                                    .outcome = outcomeFailed,
                                    .trace   = (*failedStorage)->trace()});
            }
            else
            {
               ++stats.expired;
               sendReply(id, Answer{.level   = PushLevel::block,
                                    .outcome = outcomeExpired,
                                    .error   = expiredWords});
            }
         }
      }

      stopTracking(txids, stats);

#ifdef __wasm32__
      printf("memory usage: %lu\n", __builtin_wasm_memory_size(0) * 65536);
#endif
   }

   // Send failure traces for expired transactions. This is intended
   // to handle transactions that were not put in the queue. It should
   // be run after sending any successful traces, to avoid false positives.
   void sendFailureTraces(TxFailedTable& failedTable, BlockTime finalizedTime)
   {
      auto byExpiration = failedTable.getIndex<1>();

      while (true)
      {
         std::optional<std::vector<char>>                                 trace;
         std::optional<Checksum256>                                       id;
         std::tuple<std::vector<std::int32_t>, std::vector<std::int32_t>> claimed;
         PSIBASE_SUBJECTIVE_TX
         {
            trace.reset();
            id.reset();
            claimed = {};
            if (auto iter = byExpiration.begin(); iter != byExpiration.end())
            {
               auto failedTx = *iter;
               if (failedTx.expiration <= finalizedTime)
               {
                  failedTable.remove(failedTx);
                  trace   = psio::to_pssz(failedTx.trace);
                  id      = failedTx.id;
                  claimed = claimClientReply(failedTx.id, noFilter);
               }
            }
         }
         if (trace)
         {
            auto traceView = psio::pssz_view<TransactionTrace>{*trace};
            sendReply(claimed, *id,
                      Answer{.level = PushLevel::block, .outcome = outcomeFailed, .trace = traceView});
         }
         else
         {
            break;
         }
      }
   }

   // The query of push_transaction
   struct WaitFor
   {
      std::string wait_for;
      // The block the transaction is to be tried at or after: the block of
      // the sender's last applied transaction (gofractally/psibase#2368).
      // Present and empty is not a block number.
      std::optional<std::string> after;

      // No level named: final
      [[nodiscard]] std::optional<PushLevel> level() const
      {
         if (wait_for.empty() || wait_for == "final")
            return PushLevel::final;
         for (auto l : {PushLevel::none, PushLevel::speculative, PushLevel::block})
            if (wait_for == levelName(l))
               return l;
         return {};
      }
   };
   PSIO_REFLECT(WaitFor, wait_for, after)

   void cancelVerify(PendingVerifyTable& pendingVerifies, const UnverifiedTransactionRecord& tx)
   {
      for (const auto& v : tx.verifies)
      {
         if (auto* cancelId = std::get_if<std::uint64_t>(&v))
         {
            pendingVerifies.erase(*cancelId);
            to<XRun>().cancel(*cancelId, MethodNumber{"onVerify"});
         }
      }
   }

   void cancelSpeculative(const std::optional<std::uint64_t>& id)
   {
      auto speculative = RTransact{}.open<SpeculativeTransactionTable>();
      if (id)
      {
         speculative.erase(*id);
         to<XRun>().cancel(*id, MethodNumber{"onSpecTrx"});
      }
   }

   //
   // `failedAction`, where the trace is the trial's own: which action of
   // the transaction failed. It is read here, for whoever waits, because
   // the transaction is at hand only until it is forgotten below. (A
   // lookup of the stored row. A node that keeps no trace of calls shows
   // none, and the refusal then names no action.)
   void reportSpeculativeFailure(psio::pssz_view<TransactionTrace>  trace,
                                 const Checksum256&                 id,
                                 std::optional<Checksum256>&        errorTxId,
                                 std::optional<PushRefusalAction>*  failedAction = nullptr)
   {
      auto clients = RTransact{}.open<TraceClientTable>();
      auto data    = RTransact{}.open<TransactionDataTable>();
      const bool waited = clients.get(id).has_value();
      if (waited && failedAction)
         if (auto row = data.getView(id))
            *failedAction =
                failedPushAction(trace, *(*row)->trx().transaction(), Transact::service);
      data.erase(id);
      incFailedCount();
      // Whoever waits is told at once, at every level (sendTrialFailed)
      if (waited)
         errorTxId = id;
   }

   // A transaction pushed with `after=N` is held while the head is below
   // block N (HeldTransactionRecord). Holding costs the node memory and a
   // socket for a transaction nothing has looked at, so every side of it
   // is bounded:
   //
   // how far above the head N may be. The block a client names is the one
   // its last transaction is in, which is the block being produced: one
   // above the head. Two leaves room for a reply that was slow to arrive;
   constexpr BlockNum maxHeldAhead = 2;
   // how long it is held before it is given up. This must be longer than
   // maxHeldAhead blocks take to become the head, or a transaction within
   // the bound is given up for a head that was always going to arrive
   // (with one-second blocks, two blocks are at most two seconds away, and
   // the head is seen within a fraction of a second of that: wakeHeld);
   constexpr auto heldFor = std::chrono::seconds(3);
   // whom it is held for: a request that carries an account's session, and
   // for each account this many at once (a client holds one write at a
   // time; this leaves room for a few tabs);
   constexpr std::uint32_t maxHeldPerUser = 4;
   // how large a held transaction may be. One that depends on the
   // sender's last is an ordinary small transaction; a transaction that
   // sets code is megabytes and can wait for the head at its sender;
   constexpr std::uint32_t maxHeldSize = 64 * 1024;
   // and how many, and how many bytes, a node holds at once, whoever sent
   // them.
   constexpr std::uint32_t maxHeld      = 64;
   constexpr std::uint64_t maxHeldBytes = 1024 * 1024;

   BlockNum headBlockNum()
   {
      auto status = getOptionalStatus();
      return status && status->head ? status->head->header.blockNum : 0;
   }

   auto monotonicNow()
   {
      return std::chrono::time_point_cast<MicroSeconds>(std::chrono::steady_clock::now());
   }

   // What is said, in words, to whoever waits for a transaction that was
   // not tried.
   void sendText(const ClaimedSockets& clients, HttpStatus status, std::string_view text)
   {
      const auto& [jsonClients, binClients] = clients;
      for (const auto* sockets : {&jsonClients, &binClients})
         for (auto socket : *sockets)
            to<HttpServer>().sendReply(socket, HttpReply{.status      = status,
                                                         .contentType = "text/plain",
                                                         .body = std::vector(text.begin(), text.end()),
                                                         .headers = allowCors()});
   }

   std::string notTriedTooFar(BlockNum after, BlockNum head)
   {
      return std::format(
          "Not tried: the transaction asked to be tried at or after block {}, which is more than "
          "{} blocks above this node's head, block {}.",
          after, maxHeldAhead, head);
   }

   std::string notTriedGivenUp(BlockNum after, BlockNum head)
   {
      return std::format(
          "Not tried: the transaction asked to be tried at or after block {}, and this node's "
          "head, block {}, did not reach it in {} seconds.",
          after, head, heldFor.count());
   }

   std::string notTriedFull()
   {
      return std::format(
          "Not tried: this node already holds as much as it holds for a later block ({} "
          "transactions or {} bytes).",
          maxHeld, maxHeldBytes);
   }

   std::string notTriedNoSession(BlockNum after, BlockNum head)
   {
      return std::format(
          "Not tried: the transaction asked to be tried at or after block {}, which is above "
          "this node's head, block {}. A node holds a transaction for a later block only for a "
          "request that carries an account's session.",
          after, head);
   }

   std::string notTriedTooLarge(BlockNum after, BlockNum head, std::size_t size)
   {
      return std::format(
          "Not tried: the transaction asked to be tried at or after block {}, which is above "
          "this node's head, block {}, and is {} bytes. A node holds a transaction of at most {} "
          "bytes for a later block.",
          after, head, size, maxHeldSize);
   }

   std::string notTriedTooMany(AccountNumber user)
   {
      return std::format(
          "Not tried: this node already holds {} transactions of {} for a later block, which is "
          "as many as it holds for one account.",
          maxHeldPerUser, user.str());
   }

   // For a transaction whose block did arrive and which was still not
   // looked at long after (the node is not getting to its runs)
   std::string notTriedLate(BlockNum after)
   {
      return std::format(
          "Not tried: the transaction asked to be tried at or after block {}, and this node did "
          "not get to it in time.",
          after);
   }

   // Must be run in a subjective transaction. Forgets a held transaction
   // and returns what was known of it.
   std::optional<HeldTransactionRecord> dropHeld(const Checksum256& id)
   {
      auto held = RTransact{}.open<HeldTransactionTable>();
      auto row  = held.get(id);
      if (row)
      {
         held.remove(*row);
         RTransact{}.open<HeldDataTable>().erase(id);
         auto totalsTable = RTransact{}.open<HeldTotalsTable>();
         auto totals      = totalsTable.get({}).value_or(HeldTotalsRecord{});
         totals.count -= std::min<std::uint32_t>(totals.count, 1);
         totals.bytes -= std::min<std::uint64_t>(totals.bytes, row->size);
         totalsTable.put(totals);
      }
      return row;
   }

   // Run at the end of every block. While anything is held, the held
   // transactions are looked at (onHeld) in runs of their own, at 0, 3, 10,
   // 30 and 100 ms from now.
   //
   // INTERIM. What is wanted is one look when this block is the head that
   // other runs read. There is no hook for that: onBlock is the last thing
   // that runs for a block, inside it, and the block is published to
   // readers some time after onBlock has returned; nothing runs then. It
   // is the gap of gofractally/psibase#2363 (a query made right after an
   // event is answered as of the block before). A run that starts before
   // publication still reads the block before, so the look is repeated,
   // further and further apart; one that finds the head not there yet
   // changes nothing. When a hook after publication exists, the five
   // timers become one call from it. (onHeld cannot ask for the next look
   // itself: x-timer runs it, and cannot be called from what it runs.)
   void wakeHeld()
   {
      // One read, no section: nothing is held most of the time
      if (auto totals = RTransact{}.open<HeldTotalsTable>().get({}); !totals || totals->count == 0)
         return;
      const auto now = monotonicNow();
      PSIBASE_SUBJECTIVE_TX
      {
         for (auto ms : {0, 3, 10, 30, 100})
            to<XTimer>().runAt(now + std::chrono::milliseconds(ms), MethodNumber{"onHeld"});
      }
   }

   // Whoever waits for `block` is told here, at the end of the block the
   // transaction is in, with that block's number and id: the first moment
   // the id exists. The node holds a reply sent from this callback until
   // the block is published as its head, so a query sent when the reply
   // arrives reads the block (PUSH-LEVELS.md, "the hold"); if the block is
   // never published the node drops the reply and says so itself.
   void answerBlock(const BlockInfo& head)
   {
      auto                     clients = RTransact{}.open<TraceClientTable>();
      auto                     success = RTransact::WriteOnly{}.open<TxSuccessTable>();
      std::vector<Checksum256> waited;
      for (const auto& tx : success.getIndex<1>().subindex<Checksum256>(head.header.blockNum))
      {
         // a lookup: no section
         if (auto row = clients.get(tx.id); row && anyAtLevel(*row, PushLevel::block))
            waited.push_back(tx.id);
      }
      if (waited.empty())
         return;
      const PushBlock block{head.header.blockNum, hexId(head.blockId)};
      // Once for the block, and only for a block somebody waits in
      const auto proofs = blockProofsOf(head.header.blockNum, head.blockId);
      for (const auto& id : waited)
      {
         if (auto tx = success.getView(id))
         {
            const auto proof = proofOf(proofs, id);
            sendApplied(id, block, (*tx)->trace(), false, orNone(proof));
         }
      }
   }

   // Run at the end of every block, for the transactions somebody joined
   // the wait for since the last one (LateWaitTable). This block's state
   // is read: a transaction that is in the chain by now and has no record
   // was applied with nobody waiting (appliedUnrecorded), and whoever
   // waits is told so. Any other is either recorded, and answered from the
   // record, or not applied yet, and then it is applied with somebody
   // waiting and recorded. Each is looked at once.
   //
   // Sent from onBlock, the reply is held by the node until this block is
   // published, like every other (PUSH-LEVELS.md, "the hold").
   void answerLate()
   {
      auto                     late = RTransact{}.open<LateWaitTable>();
      std::vector<Checksum256> ids;
      // Reading only, no section: empty nearly always
      for (const auto& row : late.getIndex<0>())
         ids.push_back(row.id);
      if (ids.empty())
         return;
      PSIBASE_SUBJECTIVE_TX
      {
         for (const auto& id : ids)
            late.erase(id);
      }
      auto clients  = RTransact{}.open<TraceClientTable>();
      auto success  = RTransact::WriteOnly{}.open<TxSuccessTable>();
      auto applied  = Transact::Tables{Transact::service}.open<AppliedTrxTable>();
      for (const auto& id : ids)
      {
         // (A sequenced transaction has no row in `applied`, and what is
         // kept as its expiration is a time, not its sequence: nothing is
         // found for it here. It is `answerSuperseded`'s, which runs next.)
         if (auto row = clients.get(id);
             row && appliedUnrecorded(applied, success, id, row->expiration))
            sendDuplicate(id);
      }
   }

   // A PENDING SEQUENCED TRANSACTION WHOSE SEQUENCE IS USED UP IS DROPPED,
   // AND WHOEVER WAITS FOR IT IS TOLD NOW (gofractally/psibase#2512): a
   // later transaction of its account is in the chain, so it never will
   // be, and waiting for its reference block to age would only hold the
   // answer. Run when a block has ended, on every node.
   //
   // One that is in the chain itself (this node has the record of its
   // application) is left to the answers of an applied transaction.
   //
   // The answer is `expired` with its own words: like an expired
   // transaction it is in no block and never will be, and what its signer
   // does is sign it again.
   void answerSuperseded()
   {
      auto pending  = RTransact::Session{}.open<PendingTransactionTable>();
      auto success  = RTransact::WriteOnly{}.open<TxSuccessTable>();
      auto clients  = RTransact{}.open<TraceClientTable>();
      // Reading only, so no section: each id is looked up again below.
      std::vector<std::pair<Checksum256, bool>> dead;
      AccountNumber                             sender{};
      std::uint32_t                             last = 0;
      // (The transactions that are not sequenced are under sender 0.)
      AccountNumber firstSender{};
      firstSender.value = 1;
      auto bySender     = pending.getIndex<4>();
      for (auto iter = bySender.lower_bound(std::tuple{firstSender, std::uint32_t{0}, std::uint64_t{0}}),
                end  = bySender.end();
           iter != end; ++iter)
      {
         auto item = *iter;
         if (item.sender != sender)
         {
            // One call of the accounts service for each sender that has
            // sequenced transactions pending here
            sender = item.sender;
            last   = lastSequence(sender);
         }
         if (item.txSequence <= last && !success.getView(item.id))
            dead.push_back({item.id, item.txSequence == last});
      }
      for (const auto& [id, sameSequence] : dead)
      {
         const bool    waited = clients.get(id).has_value();  // a lookup: no section
         TxStatsRecord delta{};
         if (waited)
            delta.expired = 1;
         stopTracking({id}, delta);
         if (waited)
            sendReply(id, Answer{.level   = PushLevel::block,
                                 .outcome = outcomeExpired,
                                 .error   = sameSequence ? sameSequenceWords : supersededWords});
      }
   }

}  // namespace

void RTransact::onTrx(const Checksum256& id, psio::pssz_view<TransactionTrace> trace)
{
   check(getSender() == AccountNumber{}, "Wrong sender");
   printf("trace size: %zu\n", psio::bytes(trace).size());

   auto clients = open<TraceClientTable>();

   // The transaction failed in a block, and is in none
   bool failedInBlock = false;
   // Lookups (this row, and the size of the transaction below) take no
   // section: this runs on the producer's thread for every transaction and
   // a section would wait for every writer.
   std::optional<TraceClientRow> row = clients.get(id);
   if (!billingService())
   {
      auto          table   = open<BlockSizeTable>();
      auto          sizeRow = table.get({}).value_or(BlockSizeRecord{0});
      // The size of the transaction, near enough for a soft limit: the
      // arguments of its actions, which the trace has. The stored
      // transaction is not read for it: that would hold the transaction's
      // bytes a second time beside the trace, in a callback that must not
      // run out of memory (and a transaction that came in a block from
      // another producer is not stored here at all).
      std::uint32_t txSize = 0;
      for (const auto& at : trace.actionTraces())
         txSize += at.action().rawData().size() + 16;
      sizeRow.currentBlockSize += txSize;
      table.put(sizeRow);
   }

   if (row)
   {
      if (!trace.error().has_value())
      {
         auto       table     = WriteOnly{}.open<TxSuccessTable>();
         const auto current   = to<Transact>().currentBlock();
         auto       blockNum  = current.blockNum;
         const auto keepUntil = keepUntilOf(row->expiration, row->accepted);
         if (isWhole(trace))
            table.put(TxSuccessView{
                .id = id, .blockNum = blockNum, .trace = trace, .keepUntil = keepUntil});
         else
            table.put(TxSuccessRecord{.id        = id,
                                      .blockNum  = blockNum,
                                      .trace     = reducedTrace(trace),
                                      .keepUntil = keepUntil});
      }
      else if (isApplied(Transact::Tables{Transact::service}.open<AppliedTrxTable>(),
                         row->expiration, id) ||
               WriteOnly{}.open<TxSuccessTable>().getView(id))
      {
         // (Not sequenced: its row is in the chain's table. Sequenced:
         // the chain keeps nothing of the transaction itself, and this
         // node has the record of its application.)
         // The transaction is in the chain: this was a second attempt to
         // apply it (a producer offering a transaction it had kept, after
         // another producer included it), and it failed as a duplicate.
         // That is not the transaction failing, and nothing is reported.
         return;
      }
      else
      {
         // Kept until the transaction expires, for whoever pushes it
         // again and waits.
         PSIBASE_SUBJECTIVE_TX
         {
            putFailed(id, row->expiration, trace);
         }
         failedInBlock = true;
      }
   }

   // A transaction that is applied is answered when its block has ended
   // (onBlock: answerBlock) or is final. One that failed is answered now,
   // to everyone, with the block's error: never with the trial's success.
   if (failedInBlock)
   {
      sendReply(id, Answer{.level = PushLevel::block, .outcome = outcomeFailed, .trace = trace});
   }
#ifdef __wasm32__
   printf("memory usage: %lu\n", __builtin_wasm_memory_size(0) * 65536);
#endif
}

void RTransact::onBlock()
{
   check(getSender() == AccountNumber{}, "Wrong sender");
   const auto stat = getOptionalStatus();
   check(stat && stat->head, "Head block should be set before calling onBlock");

   checkReverify(stat->head->blockId);

   answerBlock(*stat->head);
   answerLate();
   answerSuperseded();
   wakeHeld();
   forgetKept(stat->head->header.time);

   if (!billingService())
   {
      open<BlockSizeTable>().erase({});
   }

   auto finalized = finalizeBlocks(*stat->head);
   if (!finalized)
      return;

   // Reasons to send a reply here:
   // 1. The transaction was successful and is irreversible (`final`)
   // 2. The transaction is expired
   // (`block` is answered above, a failure where it happens.)

   // In all cases where a reply is sent, we can stop subjectively tracking information about that tx
   //
   // To determine the trace for the reply, the txid can be used to look up the trace in subjective tables.
   //   If there is no record of that tx in the table, then it must be an expired pending transaction so
   //   it gets the standard "transaction expired" trace.

   std::vector<psibase::Checksum256> txids;

   auto successfulTxTable = WriteOnly{}.open<TxSuccessTable>();
   auto failedTxTable     = Session{}.open<TxFailedTable>();
   auto pendingTxTable    = Session{}.open<PendingTransactionTable>();
   auto dataTable         = Session{}.open<TransactionDataTable>();
   auto clientTable       = open<TraceClientTable>();
   auto statsTable        = open<TxStatsTable>();

   // Get all successful and irreversible transactions
   auto successTxIdx = successfulTxTable.getIndex<1>();
   for (BlockNum blockNum : std::views::iota(finalized->first) | std::views::take(finalized->count))
   {
      for (const auto& tx : successTxIdx.subindex<psibase::Checksum256>(blockNum))
      {
         txids.push_back(tx.id);
      }
   }

   const auto nSuccessful = txids.size();

   // The record of each is dropped below, or when whoever waits has been
   // answered. What is left of it (TxKeptRecord) is written here, for the
   // time the record says: which block, and who may ask.
   {
      auto       kept = WriteOnly{}.open<TxKeptTable>();
      const auto now  = std::chrono::floor<Seconds>(stat->head->header.time);
      for (const auto& id : txids)
      {
         auto tx = successfulTxTable.getView(id);
         if (!tx)
            continue;
         const std::optional<TimePointSec> until = (*tx)->keepUntil().unpack();
         if (!until || *until <= now)
            continue;
         kept.put(TxKeptRecord{.id        = id,
                               .blockNum  = (*tx)->blockNum(),
                               .keepUntil = *until,
                               .senders   = sendersOf((*tx)->trace())});
      }
   }

   // Get all expired transactions. Reading only, so no section; the rows
   // need not be read as of one moment, each id is looked up again below.
   for (auto pendingTx : pendingTxTable.getIndex<3>())
   {
      if (pendingTx.expiration > finalized->time)
         break;
      // A sequenced transaction lives by its reference block, not by a
      // time (gofractally/psibase#2512): it is given up once an
      // irreversible block is above the last head it is valid after, and
      // no block can hold it any more. (`expiration` is when that was
      // expected, and can be early.)
      if (pendingTx.lastHead != 0 && finalized->first + finalized->count <= pendingTx.lastHead + 1)
         continue;

      if (!successfulTxTable.get(pendingTx.id))
         txids.push_back(pendingTx.id);
   }
   // Ensure all txids have a client waiting for a reply
   std::vector<psibase::Checksum256> needsReply;
   std::size_t                       i = 0;
   for (auto id : txids)
   {
      // Set by every pass of the body; the list is appended to once, after
      // the commit.
      bool hasClient = false;
      PSIBASE_SUBJECTIVE_TX
      {
         hasClient = clientTable.get(id).has_value();
         if (!hasClient)
         {  // Stop tracking a finalized tx if no client is waiting for a reply.
            if (auto pending = pendingTxTable.get(id))
            {
               removePending(pendingTxTable, *pending);
               cancelSpeculative(pending->speculative);
            }
            dataTable.erase(id);

            successfulTxTable.erase(id);
            failedTxTable.erase(id);
            auto stats = statsTable.get({}).value_or(TxStatsRecord{});
            --stats.unprocessed;
            if (i < nSuccessful)
               ++stats.succeeded;
            else
               ++stats.expired;
            statsTable.put(stats);
         }
      }
      if (hasClient)
         needsReply.push_back(id);
      ++i;
   }

   sendReplies(needsReply, *finalized);
   sendFailureTraces(failedTxTable, finalized->time);
}

void RTransact::onVerify(std::uint64_t                      id,
                         psio::pssz_view<TransactionTrace> trace,
                         std::optional<RunToken>            token)
{
   check(getSender() == AccountNumber{}, "Wrong sender");
   auto pendingVerifies        = open<PendingVerifyTable>();
   auto unverifiedTransactions = open<UnverifiedTransactionTable>();
   auto reverify               = open<ReverifySignaturesTable>();
   auto runVerifyId = open<VerifyIdTable>(KvMode::read).get({}).value_or(VerifyIdRecord{}).verifyId;
   auto errorTxId   = std::optional<Checksum256>{};
   auto broadcastTxId = std::optional<Checksum256>{};
   auto passedTxId    = std::optional<Checksum256>{};
   PSIBASE_SUBJECTIVE_TX
   {
      errorTxId.reset();
      broadcastTxId.reset();
      passedTxId.reset();
      to<XRun>().finish(id);
      if (auto row = pendingVerifies.get(id))
      {
         pendingVerifies.remove(*row);
         auto tx = unverifiedTransactions.get(row->txid);
         check(tx.has_value(), "Missing unverified transaction");
         bool ready = true;
         for (auto& v : tx->verifies)
         {
            if (auto* vid = std::get_if<std::uint64_t>(&v))
            {
               if (*vid == id)
                  v = token.value();  // a copy: the body may run again
               else
                  ready = false;
            }
         }
         auto headVerifyId = reverify.get({}).value_or(ReverifySignaturesRecord{}).verifyId;
         if (tx->verifyId == Checksum256{})
            tx->verifyId = runVerifyId;
         bool prevVerified = tx->verified;
         tx->verified |= ready;
         if (!trace.error() && headVerifyId == tx->verifyId && tx->verifyId == runVerifyId)
         {
            if (ready && !tx->speculative)
            {
               if (!prevVerified)
                  broadcastTxId = tx->id;
               passedTxId = tx->id;
               queueTransaction(tx->id, tx->lifetime(), std::move(tx->verifies), std::nullopt,
                                tx->namesBilling);
               unverifiedTransactions.remove(*tx);
            }
            else
            {
               // Signatures still being checked, or checked and the
               // speculative run not finished: onSpecTrx queues it.
               unverifiedTransactions.put(*tx);
            }
         }
         else
         {
            cancelVerify(pendingVerifies, *tx);
            if (trace.error())
            {
               unverifiedTransactions.remove(*tx);
               cancelSpeculative(tx->speculative);
               reportSpeculativeFailure(trace, tx->id, errorTxId);
            }
            else
            {
               auto data = open<TransactionDataTable>().getView(tx->id);
               check(data.has_value(), "Missing transaction data");
               scheduleVerify(tx->id, (*data)->trx(), tx->verified, tx->speculative);
            }
         }
      }
   }
   if (errorTxId)
   {
      sendTrialFailed(*errorTxId, trace, false);
   }
   // The trial's trace is the one that was kept (keepTrial), not this
   // signature check's.
   // HANDED TO THE PRODUCERS FIRST, ANSWERED SECOND (gofractally/psibase#2478):
   // whoever waits for `speculative` is told once the transaction has been
   // handed to the producers, not before. That answer is provisional: it
   // looks good to this node, it was forwarded, and the producers have yet
   // to be heard from (PUSH-LEVELS.md; what they report back: TX-STATUS.md).
   if (broadcastTxId)
      forwardStoredTransaction(*broadcastTxId);
   if (passedTxId)
      sendTrialPassed(*passedTxId, std::nullopt);
}

void RTransact::onRequeue(std::uint64_t id, psio::pssz_view<TransactionTrace> trace)
{
   check(getSender() == AccountNumber{}, "Wrong sender");
   PSIBASE_SUBJECTIVE_TX
   {
      to<XRun>().finish(id);
   }
}

void RTransact::onSpecTrx(std::uint64_t id, psio::pssz_view<TransactionTrace> trace)
{
   check(getSender() == AccountNumber{}, "Wrong sender");
   auto                       speculative = open<SpeculativeTransactionTable>();
   auto                       unverified  = open<UnverifiedTransactionTable>();
   auto                       pending     = open<PendingTransactionTable>();
   auto                       clients     = open<TraceClientTable>();
   std::optional<Checksum256> errorTxId;
   std::optional<Checksum256> broadcastTxId;
   std::optional<Checksum256> passedTxId;
   // Of a trial that failed: the action of the transaction that did
   std::optional<PushRefusalAction> failedAction;
   PSIBASE_SUBJECTIVE_TX
   {
      errorTxId.reset();
      broadcastTxId.reset();
      passedTxId.reset();
      failedAction.reset();
      to<XRun>().finish(id);
      if (auto row = speculative.get(id))
      {
         speculative.remove(*row);

         if (!trace.error().has_value())
         {
            if (auto trx = unverified.get(row->txid))
            {
               check(trx->speculative.has_value(), "Missing speculative runid in unverified");
               check(*trx->speculative == id,
                     "Wrong runid for speculative transaction in unverified");
               trx->speculative.reset();
               if (trx->verified)
                  broadcastTxId = trx->id;
               // The run has passed. If every signature is checked too the
               // transaction can now be included; otherwise onVerify
               // queues it.
               const bool ready = std::ranges::none_of(
                   trx->verifies,
                   [](const auto& v) { return std::holds_alternative<std::uint64_t>(v); });
               if (!ready)
               {
                  unverified.put(*trx);
                  keepTrial(trx->id, trace);
               }
               else if (trx->verifies.empty() ||
                        trx->verifyId == open<ReverifySignaturesTable>()
                                             .get({})
                                             .value_or(ReverifySignaturesRecord{})
                                             .verifyId)
               {
                  passedTxId = trx->id;
                  queueTransaction(trx->id, trx->lifetime(), std::move(trx->verifies), std::nullopt,
                                   trx->namesBilling);
                  unverified.remove(*trx);
               }
               else
               {
                  // The verify services changed while the run was in
                  // flight: the signatures are checked again, as onVerify
                  // does.
                  auto data = open<TransactionDataTable>().getView(trx->id);
                  check(data.has_value(), "Missing transaction data");
                  scheduleVerify(trx->id, (*data)->trx(), trx->verified, std::nullopt);
                  keepTrial(trx->id, trace);
               }
            }
            else if (auto trx = pending.get(row->txid))
            {
               check(trx->speculative.has_value(), "Missing speculative runid in pending");
               check(*trx->speculative == id, "Wrong runid for speculative transaction in pening");
               trx->speculative.reset();
               pending.put(*trx);
               broadcastTxId = trx->id;
               passedTxId    = trx->id;
            }
            else
            {
               check(false,
                     "Speculative execution should be cancelled when a transaction is dropped");
            }
         }
         else
         {
            if (auto trx = unverified.get(row->txid))
            {
               unverified.remove(*trx);
               auto pending = open<PendingVerifyTable>();
               cancelVerify(pending, *trx);
            }
            else if (auto trx = pending.get(row->txid))
            {
               removePending(pending, *trx);
            }
            else
            {
               check(false,
                     "Speculative execution should be cancelled when a transaction is dropped");
            }
            reportSpeculativeFailure(trace, row->txid, errorTxId, &failedAction);
         }
      }
   }
   if (errorTxId)
   {
      sendTrialFailed(*errorTxId, trace, true, failedAction);
   }
   // Handed to the producers first, answered second: see onVerify.
   if (broadcastTxId)
      forwardStoredTransaction(*broadcastTxId);
   if (passedTxId)
      sendTrialPassed(*passedTxId, trace);
}

namespace
{
   using Subjective = RTransact::Subjective;
   using Session    = RTransact::Session;
   using WriteOnly  = RTransact::WriteOnly;

   // The largest body push_transaction accepts. While a transaction is
   // handed on to the other producers this service holds it four to five
   // times of its 32 MiB: the trace of its speculative run, which has it
   // twice, the token of that run where it carries the action (the tester),
   // the stored row, and the call of sendProds, which is one buffer.
   // Measured, 6 MiB is handed on and 6.5 MiB is not
   // (doc/migrations/2026-11-fracpack-to-pssz/pssz-conversion.md 7.11).
   constexpr std::size_t maxPushedTransactionSize = 5 * 1024 * 1024;
   // A block of one pushed transaction is given its proof (BlockProofRow.hpp)
   static_assert(maxPushedTransactionSize <= maxProofRowPushed,
                 "the proofs of a block are read up to a smaller transaction than can be pushed");

   // The trial. `gateway`: who asks (`gatewayPush`, `noGateway`), as the
   // first look of this transaction was asked: the trial holds EVERY sender
   // of the transaction to it, where the first look held the first.
   std::uint64_t scheduleSpeculative(const Checksum256&                 id,
                                     psio::pssz_view<SignedTransaction> trx,
                                     const std::optional<Gateway>&      gateway)
   {
      // The call of execTrx is written into the call of post: one buffer.
      LazyActionBuilder<Transact> transact{RTransact::service, Transact::service};
      auto                        runid =
          to<XRun>().post(RunMode::speculative, transact.execTrx(trx.transaction(), true, gateway),
                          std::chrono::seconds(1), MethodNumber{"onSpecTrx"});
      RTransact{}.open<SpeculativeTransactionTable>().put({id, runid});
      return runid;
   }

   // Must be run inside PSIBASE_SUBJECTIVE_TX
   void scheduleVerify(const Checksum256&                 id,
                       psio::pssz_view<SignedTransaction> trx,
                       bool                               verified,
                       std::optional<std::uint64_t>       speculative)
   {
      auto pendingVerifies        = RTransact{}.open<PendingVerifyTable>();
      auto unverifiedTransactions = RTransact{}.open<UnverifiedTransactionTable>();

      std::vector<UnverifiedTransactionRecord::VerifyStatus> remaining;

      auto claims = trx.transaction()->claims();
      auto proofs = trx.proofs();
      check(claims.size() == proofs.size(), "Claims and proofs must have the same size");
      // (a transaction with no claim names its block to nobody: the
      // record is read for one that has a proof to check)
      const Checksum256 handed =
          claims.size() ? signedHashOf(id, trx.transaction()->tapos().refBlockIndex())
                        : Checksum256{};
      for (std::size_t i = 0; i < claims.size(); ++i)
      {
         auto runid = to<XRun>().verify(handed, claims[i], proofs[i],
                                        std::chrono::milliseconds(200), MethodNumber{"onVerify"});
         remaining.push_back(runid);
         pendingVerifies.put({.txid = id, .runid = runid});
      }
      // A transaction can be included once its signatures are checked AND
      // its speculative run, if it has one, has passed: until both, it
      // waits in the unverified table and next() cannot return it. A
      // transaction whose run fails is dropped and reported as failed
      // (onSpecTrx), also when it failed only because it depends on a
      // transaction that is not in a block yet. The project owner's rule
      // (gofractally/psibase#2256): "the speculative run must pass... dependent
      // transactions cannot pre-validate unless separated by a block
      // boundary... it rate limits the user to 1 per second dependent... or
      // forces them to group it into one transaction."
      const auto lifetime = lifetimeOf(*trx.transaction());
      // The one transaction that names the billing service: told by its
      // form here, where the transaction is at hand, and carried to where
      // it is queued (gofractally/psibase#3478).
      const bool namesBilling = isSetBillingService(*trx.transaction());
      if (claims.empty() && !speculative)
      {
         queueTransaction(id, lifetime, std::move(remaining), std::nullopt, namesBilling);
      }
      else
      {
         UnverifiedTransactionRecord row{
             .id         = id,
             .expiration = lifetime.expiration,
             .verifies   = std::move(remaining),
             // Nothing to check: only the speculative run is awaited.
             .verified     = verified || claims.empty(),
             .speculative  = speculative,
             .sender       = lifetime.sender,
             .txSequence   = lifetime.txSequence,
             .lastHead     = lifetime.lastHead,
             .namesBilling = namesBilling,
         };
         unverifiedTransactions.put(row);
      }
   }

   // The time of the head this run reads; the start of time if there is
   // none
   TimePointSec headTime()
   {
      if (auto stat = getOptionalStatus(); stat && stat->head)
         return std::chrono::floor<Seconds>(stat->head->header.time);
      return {};
   }

   // Must be run in a subjective transaction
   void addClient(const Checksum256&                 id,
                  psio::pssz_view<SignedTransaction> trx,
                  const TraceClientInfo&             client)
   {
      auto clients = RTransact{}.open<TraceClientTable>();
      auto row     = clients.get(id).value_or(
          TraceClientRow{.id         = id,
                         .expiration = lifetimeOf(*trx.transaction()).expiration,
                         .accepted   = headTime()});
      row.clients.push_back(client);
      clients.put(row);
      to<HttpServer>().deferReply(client.socket);
   }

   // `gateway`: who asks, for the trial: what the first look of this
   // transaction was asked with (`gatewayPush`, `noGateway`).
   // `received`: it came from another producer (recv), which has sent it
   // to every producer: this node does not send it on.
   bool pushTransaction(const Checksum256&                 id,
                        psio::pssz_view<SignedTransaction> trx,
                        bool                               speculate,
                        const std::optional<Gateway>&      gateway,
                        std::optional<TraceClientInfo>     client   = std::nullopt,
                        bool                               received = false)
   {
      // A client that waits for `block` when the transaction already is in
      // one, the head or below it (the record of it is in the state this
      // run reads, which is published): it is told now, from the record,
      // and the transaction is not looked at again. Otherwise the client
      // would wait until the block is final, where every waiter is answered.
      // (A client that waits for `final` joins the others below.)
      if (client && waitsFor(*client, PushLevel::block))
      {
         auto state   = WriteOnly{RTransact::service, KvMode::read};
         auto applied = state.open<TxSuccessTable>().getView(id);
         std::optional<ReversibleBlocksRow> block;
         if (applied)
         {
            const BlockNum num = (*applied)->blockNum();
            block              = state.open<ReversibleBlocksTable>().get(num);
         }
         if (block)
         {
            PSIBASE_SUBJECTIVE_TX
            {
               addClient(id, trx, *client);
            }
            const auto proofs = blockProofsOf(block->blockNum, block->id);
            const auto proof  = proofOf(proofs, id);
            sendApplied(id, PushBlock{block->blockNum, hexId(block->id)}, (*applied)->trace(),
                        false, orNone(proof));
            return false;
         }
      }

      // A client that waits, for a transaction this node applied in a
      // block where it FAILED, and has no record of in the chain: it is
      // told now, from the record of that failure (onTrx keeps it until
      // the transaction expires). The node still has the transaction and
      // offers it to no later block, so nothing else would answer before
      // it expires. (A record of its success, where there is one too, is
      // the one that counts: see sendReplies.)
      if (client && !WriteOnly{RTransact::service, KvMode::read}.open<TxSuccessTable>().getView(id))
      {
         std::optional<psio::shared_pssz<TxFailedRecord>> failed;
         PSIBASE_SUBJECTIVE_TX
         {
            failed = Session{}.open<TxFailedTable>().getView(id);
            if (failed)
               addClient(id, trx, *client);
         }
         if (failed)
         {
            sendReply(id, Answer{.level   = PushLevel::block,
                                 .outcome = outcomeFailed,
                                 .trace   = (*failed)->trace()});
            return false;
         }
      }

      bool result = true;
      // The transaction is past its trial and its signature checks (it is
      // queued, now or before): whoever waits for `speculative` is told.
      bool queued = false;
      PSIBASE_SUBJECTIVE_TX
      {
         result = true;
         queued = false;
         if (client)
            addClient(id, trx, *client);
         auto pending    = Session{}.open<PendingTransactionTable>();
         auto unverified = RTransact{}.open<UnverifiedTransactionTable>();
         queued          = pending.get(id).has_value();
         if (queued || unverified.get(id))
         {
            // This node has it already. If anybody waits now, it is looked
            // at when the next block ends (answerLate): it may be applied
            // already where this run cannot read it.
            result = false;
            if (RTransact{}.open<TraceClientTable>().get(id))
               Session{}.open<LateWaitTable>().put({id});
            continue;
         }
         auto speculative =
             speculate ? std::optional{scheduleSpeculative(id, trx, gateway)} : std::nullopt;
         scheduleVerify(id, trx, false, speculative);
         queued = pending.get(id).has_value();
         Session{}.open<TransactionDataTable>().put(TransactionDataView{id, received, trx});
         auto statsTable = Session{}.open<TxStatsTable>();
         auto stats      = statsTable.get({}).value_or(TxStatsRecord{});
         ++stats.unprocessed;
         ++stats.total;
         statsTable.put(stats);
      }
      // This node has it, and it is in the chain this run reads with no
      // record of that here: nothing is left to wait for, and whoever
      // waits is told now (appliedUnrecorded). (Not sequenced: a
      // sequenced transaction in that state was refused before it came
      // here, `supersededRefusal`.)
      if (!result && !isSequenced(*trx.transaction()))
      {
         auto state = WriteOnly{RTransact::service, KvMode::read};
         if (appliedUnrecorded(Transact::Tables{Transact::service}.open<AppliedTrxTable>(),
                               state.open<TxSuccessTable>(), id,
                               trx.transaction()->tapos().expiration()))
         {
            sendDuplicate(id);
            return false;
         }
      }
      // No trace: this run made no trial (the transaction is one that is
      // not tried, or its trial was answered to whoever pushed it first).
      // (Handed to the producers first, answered second: see onVerify.)
      if (result && !received && !speculate && trx.transaction()->claims().size() == 0)
      {
         forwardTransaction(trx);
      }
      if (queued && client && waitsFor(*client, PushLevel::speculative))
         sendTrialPassed(id, std::nullopt);
      return result;
   }

   enum class Hold
   {
      no,         // not held: it is to be tried now
      held,       // held, or already held and this client waits with the others
      tooFar,     // `after` is too far above the head
      noSession,  // the request does not say which account it is from
      tooLarge,   // the transaction is larger than what is held
      tooMany,    // the account already has as many held as one account may
      full,       // the node holds as much as it holds
   };

   // Holds a transaction that asked to be tried at or after a block above
   // this node's head, untried, until the head is there (onHeld) or its
   // time is up. `user` is the account whose session the request carries,
   // if it carries one; `client` is the request, which waits.
   //
   // Nothing is known of the transaction here but its bytes: who it says
   // it is from has not been checked and is not what it is held for. It is
   // held for the request's own identity, and that is an account's session
   // because that is all this service is told of a request (serveSys's
   // `user`; a visitor's id never leaves the HTTP service).
   //
   // LIMIT. A second push of an applied transaction that names a block
   // above the head is held like any other and tried when the head is
   // there (it is then refused as a duplicate, or answered when its block
   // is final): the answer from the record of its application
   // (pushTransaction) is for a push that is tried at once.
   Hold holdTransaction(const Checksum256&                  id,
                        psio::pssz_view<SignedTransaction>  trx,
                        BlockNum                            after,
                        BlockNum                            head,
                        const std::optional<AccountNumber>& user,
                        const TraceClientInfo&              client)
   {
      auto held = RTransact{}.open<HeldTransactionTable>();
      // Nearly every push: one lookup, no section
      if (after <= head && !held.get(id))
         return Hold::no;
      const auto size     = psio::bytes(trx).size();
      const auto deadline = monotonicNow() + heldFor;
      Hold       result   = Hold::held;
      PSIBASE_SUBJECTIVE_TX
      {
         result   = Hold::held;
         auto row = held.get(id);
         // The run that tries it has taken it (release): it is a pushed
         // transaction like any other now
         if (row && row->tried)
         {
            result = Hold::no;
            continue;
         }
         // A transaction that is held already is not held twice, and is
         // not tried on the side either: this client waits with the
         // others, whoever it is. That costs what any waiting push costs.
         if (!row)
         {
            if (after <= head)
            {
               result = Hold::no;
               continue;
            }
            if (after - head > maxHeldAhead)
            {
               result = Hold::tooFar;
               continue;
            }
            if (!user)
            {
               result = Hold::noSession;
               continue;
            }
            if (size > maxHeldSize)
            {
               result = Hold::tooLarge;
               continue;
            }
            auto totalsTable = RTransact{}.open<HeldTotalsTable>();
            auto totals      = totalsTable.get({}).value_or(HeldTotalsRecord{});
            if (totals.count >= maxHeld || totals.bytes + size > maxHeldBytes)
            {
               result = Hold::full;
               continue;
            }
            // At most maxHeld rows: counted, not indexed
            std::uint32_t mine = 0;
            for (const auto& other : held.getIndex<0>())
               if (other.user == *user)
                  ++mine;
            if (mine >= maxHeldPerUser)
            {
               result = Hold::tooMany;
               continue;
            }
            ++totals.count;
            totals.bytes += size;
            totalsTable.put(totals);
            held.put({.id         = id,
                      .user       = *user,
                      .after      = after,
                      .deadline   = deadline,
                      .expiration = lifetimeOf(*trx.transaction()).expiration,
                      .size       = static_cast<std::uint32_t>(size)});
            RTransact{}.open<HeldDataTable>().put(HeldDataView{id, trx});
            to<XTimer>().runAt(deadline, MethodNumber{"onHeld"});
         }
         addClient(id, trx, client);
      }
      return result;
   }

   // Hands a transaction to the other producers. The action that does it
   // (recv) is written from the transaction's bytes into the call of
   // sendProds: one buffer beside the transaction.
   void forwardTransaction(psio::pssz_view<SignedTransaction> trx)
   {
      LazyActionBuilder<RTransact> rtransact{HttpServer::service, RTransact::service};
      to<HttpServer>().sendProds(rtransact.recv(trx));
   }
   // The row is read as it is stored and is what the call is packed from.
   void forwardStoredTransaction(const Checksum256& id)
   {
      auto table = RTransact{}.open<TransactionDataTable>();
      auto data  = table.getView(id);  // a lookup: no section
      // ONLY THE NODE A CLIENT GAVE IT TO SENDS IT (gofractally/psibase#2478).
      // Sent on again by each of N producers it arrived N - 1 times at
      // every node.
      //
      // A PRODUCER THE ORIGIN HAS NO CONNECTION TO IS REACHED BY THE NODE,
      // not by this service: a node passes an envelope that holds a
      // service's message for the producers on toward its destination, as
      // it does a consensus message, once and never back to the peer it
      // came from (rust/node/psinode/src/shortest_path_routing.rs,
      // recv_routing_envelope; the node program written in C++ the same,
      // validate_message for WasmProducerMessage in blocknet.hpp). So a
      // receiver need not send it on again, and does not.
      if (data && !(*data)->received())
         forwardTransaction((*data)->trx());
   }

   constexpr auto ws = " \t";  // (SP / HTAB)

   std::string_view trim(std::string_view s)
   {
      auto low  = s.find_first_not_of(ws);
      auto high = s.find_last_not_of(ws);
      if (low == std::string::npos)
         return {};
      else
         return s.substr(low, high - low + 1);
   }

   template <typename F>
   void parseHeader(std::string_view value, F&& f)
   {
      for (auto&& part : value | std::views::split(','))
      {
         f(trim(std::string_view(part.begin(), part.end())));
      }
   }

   bool acceptJson(const HttpHeaders& headers)
   {
      return acceptWeight(headers, "application", "json") >=
             acceptWeight(headers, "application", "octet-stream");
   }

   struct LoginTokenData
   {
      AccountNumber sub;
      std::string   aud;
      std::int64_t  exp;
      // Guest sessions have no account: sub is the null account and gst
      // identifies the guest's key. Empty for account sessions.
      std::string gst;
      // The token's own id: what tells it from any other token for the
      // same subject, so that this one can be retired (RetiredTokenTable)
      // and the others left alone. A token made before ids has none and
      // cannot be retired.
      std::string jti;
      // Set only in the token of a browser that is not signed in
      // (`__Secure-ANON`): its id, 32 hex digits. Such a token has no
      // subject and no guest, and is accepted nowhere as a session.
      std::string anon;
      // WHAT ENDS A SIGN-IN WHEN THE ACCOUNT'S KEYS CHANGE
      // (gofractally/psibase#2817): the `authSequence` of the subject's
      // row in the accounts service when the token was made, and nothing
      // where the subject had no row then. The accounts service moves
      // that number whenever the account's authority changes, and a token
      // whose number is not the row's is no session any more
      // (`authorityUnchanged`, below). Only a token that names an account
      // carries one: a guest's token and a browser's have none.
      //
      // Optional, and "none" is NOT 0: an account's row starts at 0, and a
      // token with no number is one for a subject that has no row.
      std::optional<std::uint64_t> authSeq;
   };
   PSIO_REFLECT(LoginTokenData,
                sub,
                aud,
                exp,
                attr(gst, utf8),
                attr(jti, utf8),
                attr(anon, utf8),
                authSeq)

   // The number of a table among a service's tables
   template <typename T, typename Tables>
   struct TableNumber;
   template <typename T, DbId Db, typename... Ts>
   struct TableNumber<T, DbTables<Db, Ts...>>
       : boost::mp11::mp_find<boost::mp11::mp_list<Ts...>, T>
   {
   };

   // THE NUMBER OF AN ACCOUNT'S AUTHORITY: `authSequence` of the account's
   // row in the accounts service, or nothing where the account has no row.
   //
   // READ FROM THE ACCOUNTS SERVICE'S OWN TABLE, by its own table and row
   // types (Accounts.hpp), so that the form of the row is written in one
   // place. The table is another service's: the `db` service's door does
   // not open it for this service, and the node's own open does, for a
   // privileged service, which this one is.
   //
   // NOT A CALL of the accounts service (`getAccount`): the lookup of a
   // request's session runs twice for every request that brings a token
   // (the node's HTTP service asks, then the chain's), and a call each
   // time would start two more programs for every such request. This is
   // one row read.
   std::optional<std::uint64_t> authSequenceOf(AccountNumber account)
   {
      UniqueKvHandle base{psibase::kvOpen(DbId::service, std::span<const char>{}, KvMode::read)};
      AccountTable   rows{static_cast<KvHandle>(base),
                          psibase::tablePrefix(Accounts::service,
                                               TableNumber<AccountTable, Accounts::Tables>::value),
                          KvMode::read};
      auto row = rows.getIndex<0>().get(account);
      if (!row)
         return std::nullopt;
      return row->authSequence;
   }

   // An id for a new token: the time it was made, to the microsecond. Two
   // tokens for one subject are never made in the same microsecond.
   std::string newTokenId()
   {
      auto now = std::chrono::time_point_cast<std::chrono::microseconds>(
          std::chrono::system_clock::now());
      return std::to_string(now.time_since_epoch().count());
   }

   // POST /guest-login. The guest proves control of `key` by signing
   // sha256(guestLoginMessage(rootHost, exp)).
   struct GuestLoginRequest
   {
      std::vector<char> key;  // DER SubjectPublicKeyInfo
      std::int64_t      exp;  // seconds since the epoch
      std::vector<char> sig;  // 64-byte r || s, low-S
      // The service that verifies sig: any verifier allowed for the key
      // (psibase/verifier.hpp). The default for the key's type if absent.
      std::optional<AccountNumber> verifier;
   };
   PSIO_REFLECT(GuestLoginRequest, key, exp, sig, verifier)

   struct GuestLoginReply
   {
      std::string  access_token;
      std::string  token_type = "bearer";
      std::string  guest;
      std::int64_t exp;
   };
   PSIO_REFLECT(GuestLoginReply,
                attr(access_token, utf8),
                attr(token_type, utf8),
                attr(guest, utf8),
                exp)

   // A guest login proof is accepted for at most this long.
   constexpr std::int64_t maxGuestLoginWindow = 120;

   std::string guestLoginMessage(std::string_view rootHost, std::int64_t exp)
   {
      return std::format("psibase guest login\n{}\n{}", rootHost, exp);
   }

   std::string guestId(std::span<const char> key)
   {
      static const char digits[] = "0123456789abcdef";
      auto              hash     = sha256(key.data(), key.size());
      std::string       result;
      for (std::size_t i = 0; i < 16; ++i)
      {
         auto b = static_cast<unsigned char>(hash[i]);
         result += digits[b >> 4];
         result += digits[b & 15];
      }
      return result;
   }

   struct LoginReply
   {
      std::string access_token;
      std::string token_type = "bearer";
   };
   PSIO_REFLECT(LoginReply, attr(access_token, utf8), attr(token_type, utf8))

   std::vector<char> getJWTKey()
   {
      // Every request reads the key (getUser); only the first one on a node
      // makes it. The read takes no section and so no lock; making the key
      // does, and looks again inside it, since another thread may have
      // made one meanwhile.
      auto table = Subjective{}.open<JWTKeyTable>();
      auto row   = table.getIndex<0>().get({});
      if (!row)
      {
         PSIBASE_SUBJECTIVE_TX
         {
            row = table.getIndex<0>().get({});
            if (!row)
            {
               char buf[16];
               raw::getRandom(buf, sizeof(buf));
               row = JWTKeyRecord{std::vector(buf, buf + sizeof(buf))};
               table.put(*row);
            }
         }
      }
      return std::move(row->key);
   }

   // How far ahead a signed login may expire (see /login).
   constexpr std::int64_t maxLoginSeconds = 600;

   // THE MOST CLAIMS ONE SIGN-IN HOLDS (see /login). A sign-in is one
   // request that nobody paid for, and the code each of its claims names is
   // run for it. An account's key and the id of its checker's code are
   // public: anybody can form a request that the account's auth service
   // passes and that carries more claims beside, each naming stored code
   // of their choice. This is how many such runs one request can have. A
   // person signs in with one key; an account of several holders with a
   // few.
   constexpr std::size_t maxSignInClaims = 16;
   std::string tooManySignInClaims()
   {
      return "a sign-in holds at most " + std::to_string(maxSignInClaims) + " claims";
   }
   // A chain whose `transact` answers no pair for proofs (no head yet, or
   // a setup of 0, under which the budget's rule would hold nothing)
   constexpr std::string_view noLimitForProofs = "this chain has no limit for proofs yet";

   bool checkExp(TimePointSec exp)
   {
      auto now =
          std::chrono::time_point_cast<std::chrono::seconds>(std::chrono::system_clock::now());
      return now <= exp;
   }

   bool checkExp(std::int64_t exp)
   {
      return checkExp(TimePointSec{std::chrono::seconds{exp}});
   }

   template <typename T>
   T parseBody(const psibase::HttpRequest& request)
   {
      T result;
      if (request.contentType == "application/json")
      {
         result = psio::from_ijson<T>(request.body);
      }
      else if (request.contentType == "application/octet-stream")
      {
         // The body comes from a client: it is used only if it is a valid
         // packed T.
         if (!psio::validate_pssz<T>(request.body).ok())
            abortMessage("The body is not a valid packed value");
         result = psio::from_pssz<T>(psio::trusted{request.body});
      }
      else
      {
         abortMessage("Expected a json or packed body");
      }
      return result;
   }

}  // namespace

void RTransact::requeue()
{
   auto          reverify          = RTransact{}.open<ReverifySignaturesTable>();
   auto          txdata            = RTransact{}.open<TransactionDataTable>();
   auto          pending           = RTransact{}.open<PendingTransactionTable>();
   auto          pendingBySequence = pending.getIndex<1>();
   std::uint64_t nextSequence      = 0;
   std::uint64_t endSequence;
   while (true)
   {
      PSIBASE_SUBJECTIVE_TX
      {
         auto row    = reverify.get({}).value_or(ReverifySignaturesRecord{});
         endSequence = row.endSequence;
         if (nextSequence >= endSequence)
         {
            row.running = false;
            reverify.put(row);
         }
      }
      if (nextSequence >= endSequence)
         break;
      while (true)
      {
         std::uint64_t foundSequence;
         PSIBASE_SUBJECTIVE_TX
         {
            auto iter = pendingBySequence.lower_bound(nextSequence);
            // The queue is empty after a restart, and can run out before
            // endSequence at any time.
            if (iter == pendingBySequence.end())
            {
               foundSequence = endSequence;
            }
            else
            {
               auto item = *iter;
               if (item.sequence < endSequence)
               {
                  auto data = txdata.getView(item.id);
                  check(!!data, "Missing transaction data");

                  removePending(pending, item);

                  scheduleVerify(item.id, (*data)->trx(), true, item.speculative);
               }
               foundSequence = item.sequence;
            }
         }
         nextSequence = foundSequence + 1;
         if (nextSequence >= endSequence)
            break;
      }
   }
}

void RTransact::recv(psio::pssz_view<SignedTransaction> trx)
{
   check(getSender() == HttpServer::service, "Wrong sender");
   auto packed = trx.transaction().bytes();
   auto id     = psibase::sha256(packed.data(), packed.size());
   // KNOWN FIRST (gofractally/psibase#2478): a transaction this node has
   // already (waiting for its checks, waiting to be included, or in the
   // chain) is done with here, by lookups, before anything is run for it.
   // Validating it first cost a run of transact, accounts and the auth
   // service for every copy that arrived.
   if (isKnown(id, *trx.transaction()))
      return;
   // (no gateway named: the node it was pushed to has looked at it)
   bool enforceAuth = validateTransaction(id, trx, noGateway);
   pushTransaction(id, trx, enforceAuth, noGateway, std::nullopt, true);
}

void RTransact::submit(psio::pssz_view<SignedTransaction> trx)
{
   // See RTransact.hpp for why nobody else may.
   check(getSender() == AccountNumber{"x-signup"}, "Wrong sender");
   auto packed      = trx.transaction().bytes();
   auto id          = psibase::sha256(packed.data(), packed.size());
   // (no gateway named: the node's own service made it, for the account
   // the node's administrator named, and no request chose its sender)
   bool enforceAuth = validateTransaction(id, trx, noGateway);
   pushTransaction(id, trx, enforceAuth, noGateway);
}

// Looks at the held transactions. Run by x-timer when a block has ended
// (wakeHeld) and when a held transaction's time is up; it does not matter
// which, or how often.
//
// Each transaction is handled in a section of its own, which forgets it
// and takes the replies of whoever waits for it together: a transaction
// is told "not tried" only by the section that makes sure it will not be
// (release takes it in a section too, and whichever is first has it).
//
// Taking a reply (HttpServer::claimReply) aborts if the socket is not this
// service's to answer. A client that went away while its transaction was
// held does not cause that: nothing closes the socket of an incoming
// request before its reply is sent (the node closes sockets of its own
// requests and websockets when their peer goes, Sockets::asyncClose; for
// an incoming request it finds out when it writes the reply), so the
// claim succeeds and the reply is written to nobody. test_hold_bounds
// leaves held pushes behind and sees them all given up and their room
// freed.
void RTransact::onHeld(std::uint64_t)
{
   check(getSender() == XTimer::service, "Wrong sender");
   const auto head = headBlockNum();
   const auto now  = monotonicNow();
   auto       held = open<HeldTransactionTable>();

   std::vector<Checksum256> ids;
   for (const auto& row : held.getIndex<0>())
      ids.push_back(row.id);
   for (const auto& id : ids)
   {
      std::optional<std::string> notTried;
      ClaimedSockets             clients;
      PSIBASE_SUBJECTIVE_TX
      {
         notTried.reset();
         clients  = {};
         auto row = held.get(id);
         if (!row)
            continue;
         if (row->tried)
         {
            // Taken by its run, which ends with onRelease forgetting the
            // row. One that is still here long after is forgotten here:
            // it is a pushed transaction, and nothing is said.
            if (row->deadline + heldFor <= now)
               dropHeld(id);
         }
         else if (row->run)
         {
            // The head arrived and the run that tries it has not started.
            // If that lasts, it is given up like one whose head never
            // came: its room is not kept for ever.
            if (row->deadline + heldFor <= now)
            {
               dropHeld(id);
               clients  = claimClientReply(id, noFilter);
               notTried = notTriedLate(row->after);
            }
         }
         else if (row->after <= head)
         {
            // The head is there. It is tried in a run of its own: a
            // transaction that fails its first check aborts the run it is
            // checked in, and that must be nobody else's.
            transactor<RTransact> rtransact{RTransact::service, RTransact::service};
            // Posted for the account whose session the push came with
            // (holdTransaction took it from the request's session, never
            // from its text): this is a timer's callback, which is nobody,
            // and the trial, the signature checks and the count of pushed
            // transactions of a held push are that account's as an
            // ordinary push's are, not the node's.
            row->run = to<XRun>().postFor(row->user, RunMode::rpc, rtransact.release(id),
                                          MicroSeconds::max(), MethodNumber{"onRelease"});
            held.put(*row);
         }
         else if (row->deadline <= now)
         {
            dropHeld(id);
            clients  = claimClientReply(id, noFilter);
            notTried = notTriedGivenUp(row->after, head);
         }
      }
      if (notTried)
         sendText(clients, HttpStatus::conflict, *notTried);
   }
}

// Tries a held transaction: from here on it is a pushed transaction like
// any other. Posted by onHeld as a run of its own.
void RTransact::release(const Checksum256& id)
{
   check(getSender() == RTransact::service, "Wrong sender");
   // The transaction is taken first, in one section: if it is no longer
   // held (onHeld gave it up between posting this run and now, and whoever
   // waited was told it was not tried), it is not tried. No test makes
   // that order happen: it needs a give-up to commit between this run
   // being posted and starting, which are microseconds apart and three
   // seconds from a deadline. What holds it is that both sides decide in a
   // section on the same row: this one requires the row and marks it
   // tried, and onHeld gives up only a row that is not marked.
   bool taken = false;
   PSIBASE_SUBJECTIVE_TX
   {
      taken     = false;
      auto held = open<HeldTransactionTable>();
      if (auto row = held.get(id); row && !row->tried)
      {
         row->tried = true;
         held.put(*row);
         taken = true;
      }
   }
   if (!taken)
      return;
   auto data = open<HeldDataTable>().getView(id);  // a lookup: no section
   check(data.has_value(), "A held transaction has its bytes");
   auto trx = (*data)->trx();
   // What follows can abort: the first check does when the sender does not
   // pass it, and so would anything that fails inside pushTransaction. The
   // row is still there then, and onRelease, which is given this run's
   // trace, answers whoever waits with it. Whoever waits is in
   // TraceClientTable already.
   //
   // It is a push over HTTP that is tried late, and is asked about as one:
   // the node's gateway, and nobody signed in. (The account it was held
   // for is whom the run is billed to and no sender's sign-in.)
   bool enforceAuth = validateTransaction(id, trx, gatewayPush);
   pushTransaction(id, trx, enforceAuth, gatewayPush);
}

void RTransact::onRelease(std::uint64_t id, psio::pssz_view<TransactionTrace> trace)
{
   check(getSender() == AccountNumber{}, "Wrong sender");
   auto                       held = open<HeldTransactionTable>();
   std::optional<Checksum256> errorTxId;
   PSIBASE_SUBJECTIVE_TX
   {
      errorTxId.reset();
      to<XRun>().finish(id);
      std::optional<HeldTransactionRecord> done;
      for (auto row : held.getIndex<0>())
      {
         if (row.run == id)
         {
            done = std::move(row);
            break;
         }
      }
      // The row is forgotten here, whatever the run did, and not before:
      // a run that aborted (the first check refused the transaction) is
      // told as the failure of a trial is, to whoever waits.
      if (done)
      {
         dropHeld(done->id);
         if (trace.error().has_value())
         {
            if (open<TraceClientTable>().get(done->id))
               errorTxId = done->id;
         }
      }
   }
   // Refused by the first check, before any trial: no head to name
   if (errorTxId)
      sendTrialFailed(*errorTxId, trace, false);
}

namespace
{
   // THE NODE'S EVENT SERVICE IS TOLD OF A TOKEN THAT IS GIVEN UP
   // (gofractally/psibase#3381). It holds each of its sockets to a token,
   // and a socket whose token is given up elsewhere is to be closed then,
   // not when it next asks something: `id` is what the token was retired
   // under. Called after the retirement is written, so the token is no
   // session whatever becomes of this call.
   //
   // The service is not part of every node, and a service that is not
   // there cannot be called. It is told only where it has asked about a
   // token since the node started (EventSocketsRow): where it has not, it
   // holds no socket to any.
   void tellEventSockets(const std::string& id)
   {
      if (RTransact::Session{}.open<EventSocketsTable>().get({}))
         to<LocalService::XEvents>().tokenRetired(id);
   }
}  // namespace

std::string RTransact::login(std::string rootHost)
{
   auto sender = getSender();
   auto exp = std::chrono::time_point_cast<std::chrono::seconds>(std::chrono::system_clock::now() +
                                                                 std::chrono::days(30));
   // The sender's own number, read now: none for a service of the node
   // itself, which has no account (`authorityUnchanged`).
   return encodeJWT(getJWTKey(), LoginTokenData{.sub     = sender,
                                                .aud     = std::move(rootHost),
                                                .exp     = exp.time_since_epoch().count(),
                                                .jti     = newTokenId(),
                                                .authSeq = authSequenceOf(sender)});
}

IssuedLogin RTransact::loginFor(std::string rootHost, std::uint32_t seconds)
{
   auto          sender = getSender();
   std::uint32_t most   = 30 * 24 * 60 * 60;
   auto exp = std::chrono::time_point_cast<std::chrono::seconds>(
       std::chrono::system_clock::now() + std::chrono::seconds(std::min(seconds, most)));
   IssuedLogin result{.id = newTokenId(), .exp = exp.time_since_epoch().count()};
   // (the sender's own number, as in `login`)
   result.token = encodeJWT(getJWTKey(), LoginTokenData{.sub     = sender,
                                                        .aud     = std::move(rootHost),
                                                        .exp     = result.exp,
                                                        .jti     = result.id,
                                                        .authSeq = authSequenceOf(sender)});
   return result;
}

void RTransact::retireLogin(std::string id, std::int64_t exp)
{
   auto sender = getSender();
   check(sender == LocalService::XAdmin::service, "Wrong sender");
   auto now = std::chrono::duration_cast<std::chrono::seconds>(
                  std::chrono::system_clock::now().time_since_epoch())
                  .count();
   // What retiredKey gives for a token of the sender with this id
   RetiredTokenRow retired{sender.str() + "/" + id, exp};
   if (id.empty() || exp < now)
      return;
   PSIBASE_SUBJECTIVE_TX
   {
      auto table = Subjective{}.open<RetiredTokenTable>();
      // Those whose tokens have expired by themselves go.
      std::vector<RetiredTokenRow> expired;
      for (auto row : table.getIndex<0>())
         if (row.exp < now)
            expired.push_back(std::move(row));
      for (const auto& row : expired)
         table.remove(row);
      table.put(retired);
   }
   tellEventSockets(retired.id);
}

namespace
{
   struct FoundSession
   {
      std::optional<LoginTokenData> session;
      bool                          bearer = false;
      std::optional<LoginTokenData> visitor;
      std::string                   anon;
      // A value carried as a session that has the form of this service's
      // token and was not taken (SessionLookup, RTransact.hpp): in an
      // `Authorization: Bearer` header, in the cookie `__Host-SESSION`
      bool bearerPassedOver = false;
      bool cookiePassedOver = false;
   };

   // What a retired token is known by: whom it was for, and its own id.
   std::string retiredKey(const LoginTokenData& token)
   {
      return (token.gst.empty() ? token.sub.str() : token.gst) + "/" + token.jti;
   }

   // Whether this token was given up before it expired (RetiredTokenTable).
   // One read, with no section and so no lock, as for the key.
   bool isRetired(const LoginTokenData& token)
   {
      if (token.jti.empty())
         return false;
      return RTransact::Subjective{}.open<RetiredTokenTable>().get(retiredKey(token)).has_value();
   }

   // WHETHER THE SIGN-IN A TOKEN STANDS FOR STILL STANDS
   // (gofractally/psibase#2817). A sign-in is given under the account's
   // authority as it was then: the keys, the owner or the members that
   // signed it in. When that authority changes, a NEW sign-in under what
   // it was is refused, and the sign-ins made under it end with it.
   //
   // ONE RULE, for every token that names an account, whichever cookie
   // or header brings it: the token's number EQUALS the number of the
   // subject's row as it is now, where "no number" and "no row" are equal
   // to each other and to nothing else.
   //
   //    a row, and the same number     a session
   //    a row, and another number      no session (not "behind": not EQUAL)
   //    a row, and no number           no session
   //    no row, and no number          a session
   //    no row, and a number           no session
   //
   // "No row and no number" is a service of the node itself: x-admin,
   // which has `login` make the token the node's admin is signed in with,
   // and any other of them. Such a service has no account, and nobody can
   // give its name one: the accounts service refuses a name that begins
   // `x-` to every sender but itself (Accounts.cpp, createAccount):
   //
   //    else if (getSender() != service)
   //    {
   //       check(!strName.starts_with("x-"),
   //             "The 'x-' account prefix is reserved for infrastructure providers");
   //
   // That check is what this line of the rule rests on. (Were such a name
   // given a row all the same, the tokens made for it before would end: a
   // row, and no number.)
   //
   // THE NUMBER IS THE SUBJECT'S OWN. It moves when the account's auth
   // service is set and when that service tells the accounts service
   // that the account's authority changed (`incAuthSeq`). It does not
   // move when the authority the account RESTS ON changes elsewhere: the
   // keys of the owner of an account owned through auth-delg, or of a
   // member of a shared account. Those sign-ins are not ended by this.
   //
   // A guest's token names no account, and nothing here ends one.
   bool authorityUnchanged(const LoginTokenData& token)
   {
      if (!token.gst.empty() || token.sub == AccountNumber{})
         return true;
      return token.authSeq == authSequenceOf(token.sub);
   }

   FoundSession findSessionToken(const HttpRequest& request)
   {
      std::vector<char> key = getJWTKey();
      FoundSession      result;
      auto              rootHost = to<HttpServer>().rootHost(request.host);

      // A token that names a browser and nobody else is not a session,
      // whichever cookie or header it arrives in. Nor is a token whose
      // sign-in has ended: it is passed over, and the request goes on as
      // one that came without it. (The account's row is read last, and
      // only for a token that is this host's, in time and not retired.)
      auto isValidJwt = [&](const LoginTokenData& decoded)
      {
         return decoded.anon.empty() && decoded.aud == rootHost && checkExp(decoded.exp) &&
                !isRetired(decoded) && authorityUnchanged(decoded);
      };

      for (const auto& token : request.getCookie("__Secure-ANON"))
      {
         auto decoded = decodeJWT<LoginTokenData>(key, token);
         if (decoded && decoded->anon.size() == 32 && decoded->sub == AccountNumber{} &&
             decoded->gst.empty() && decoded->aud == rootHost && checkExp(decoded->exp))
         {
            result.anon = std::move(decoded->anon);
            break;
         }
      }

      for (const auto& token : request.getCookie("__Secure-VISITOR"))
      {
         auto decoded = decodeJWT<LoginTokenData>(key, token);
         if (decoded && isValidJwt(*decoded))
         {
            result.visitor = std::move(decoded);
            break;
         }
      }

      // A value that is carried AS A SESSION (a bearer, the session
      // cookie): the session it is, or nothing. Where it is nothing and
      // yet has the form of this service's token, `passedOver` is set:
      // that is a token its holder should be told is not taken.
      //
      // The form is read apart from the signature (parseJWT). The payload
      // of a value this node's key did not sign is anybody's text: it is
      // asked one question, whether it reads as this service's token
      // data, and nothing in it is looked at or believed. In particular
      // no account's row is read for it.
      auto asSession = [&](std::string_view text, bool& passedOver) -> std::optional<LoginTokenData>
      {
         auto           parsed = parseJWT(key, text);
         LoginTokenData decoded;
         if (!parsed || !psio::decode_json_checked(psio::ijson{},
                                                   std::span<const char>{parsed->payload}, decoded)
                             .ok())
            return std::nullopt;
         if (parsed->signedByKey && isValidJwt(decoded))
            return decoded;
         passedOver = true;
         return std::nullopt;
      };

      for (const auto& header : request.headers)
      {
         if (iequal(header.name, "authorization"))
         {
            parseHeader(header.value,
                        [&](std::string_view value)
                        {
                           std::string_view prefix = "Bearer ";
                           if (value.starts_with(prefix))
                           {
                              auto token = value.substr(prefix.size());
                              if (auto session = asSession(token, result.bearerPassedOver))
                              {
                                 result.session = std::move(*session);
                                 result.bearer  = true;
                              }
                           }
                        });
            // (the cookie is not looked at behind a bearer that was taken,
            // and so is never said to have been passed over there)
            if (result.session)
               return result;
         }
      }

      for (const auto& token : request.getCookie("__Host-SESSION"))
      {
         if (auto session = asSession(token, result.cookiePassedOver))
         {
            result.session = std::move(session);
            break;
         }
      }
      return result;
   }

   // The guest id or account name a token stands for.
   std::string subjectOf(const LoginTokenData& token)
   {
      if (!token.gst.empty())
         return token.gst;
      if (token.sub != AccountNumber{})
         return token.sub.str();
      return {};
   }
}  // namespace

namespace
{
   // What the lookup found, as the two actions below answer it
   SessionInfo sessionInfoOf(FoundSession&& found)
   {
      SessionInfo result;
      if (auto& token = found.session)
      {
         result.bearer = found.bearer;
         if (!token->gst.empty())
            result.guest = token->gst;
         else if (token->sub != AccountNumber{})
            result.user = token->sub;
      }
      if (found.visitor)
         result.visitor = subjectOf(*found.visitor);
      // Only for a browser nobody is signed in on
      if (!result.identified())
         result.anon = std::move(found.anon);
      return result;
   }
}  // namespace

SessionInfo RTransact::getSession(HttpRequest request)
{
   return sessionInfoOf(findSessionToken(request));
}

SessionLookup RTransact::lookupSession(HttpRequest request)
{
   auto       found            = findSessionToken(request);
   const bool bearerPassedOver = found.bearerPassedOver;
   const bool cookiePassedOver = found.cookiePassedOver;
   return SessionLookup{.session          = sessionInfoOf(std::move(found)),
                        .bearerPassedOver = bearerPassedOver,
                        .cookiePassedOver = cookiePassedOver};
}

BoundSession RTransact::getBoundSession(HttpRequest request)
{
   check(getSender() == LocalService::XEvents::service, "Wrong sender");
   auto         found = findSessionToken(request);
   BoundSession result;
   // (a bearer: what the caller's socket says its token as)
   if (found.session && found.bearer)
   {
      if (!found.session->jti.empty())
         result.id = retiredKey(*found.session);
      result.exp = found.session->exp;
      // From here on the caller may hold a socket to a token
      // (tellEventSockets). One read, with no section, but for the first.
      auto table = Session{}.open<EventSocketsTable>();
      if (!table.get({}))
      {
         PSIBASE_SUBJECTIVE_TX
         {
            table.put({.bound = true});
         }
      }
   }
   result.session = sessionInfoOf(std::move(found));
   return result;
}

std::string RTransact::newAnonToken(std::string rootHost)
{
   check(getSender() == HttpServer::service, "Wrong sender");
   unsigned char raw[16];
   raw::getRandom(reinterpret_cast<char*>(raw), sizeof(raw));
   static constexpr char digits[] = "0123456789abcdef";
   std::string           id;
   for (auto byte : raw)
   {
      id += digits[byte >> 4];
      id += digits[byte & 15];
   }
   auto exp = std::chrono::time_point_cast<std::chrono::seconds>(std::chrono::system_clock::now() +
                                                                 std::chrono::days(365));
   return encodeJWT(getJWTKey(), LoginTokenData{.sub  = AccountNumber{},
                                                .aud  = std::move(rootHost),
                                                .exp  = exp.time_since_epoch().count(),
                                                .anon = std::move(id)});
}

// Retires the login token a request presents as its bearer token
// (gofractally/psibase#2328). The supervisor asks for this (POST /logout)
// when an app is switched to another account or signed out, before it
// forgets the token, so that a copy of the token stops working at once
// instead of when it expires. Only the token itself is needed: whoever
// holds it may give it up. A cookie is not taken: a page of another site
// can make a browser send one. A token that is unknown, expired or already
// retired changes nothing.
void RTransact::retireToken(HttpRequest request)
{
   check(getSender() == HttpServer::service, "Wrong sender");
   auto key  = getJWTKey();
   auto host = to<HttpServer>().rootHost(request.host);
   for (const auto& header : request.headers)
   {
      if (!iequal(header.name, "authorization"))
         continue;
      parseHeader(header.value,
                  [&](std::string_view value)
                  {
                     std::string_view prefix = "Bearer ";
                     if (!value.starts_with(prefix))
                        return;
                     auto decoded = decodeJWT<LoginTokenData>(key, value.substr(prefix.size()));
                     if (!decoded || decoded->aud != host || !checkExp(decoded->exp) ||
                         decoded->jti.empty())
                        return;
                     auto now = std::chrono::duration_cast<std::chrono::seconds>(
                                    std::chrono::system_clock::now().time_since_epoch())
                                    .count();
                     PSIBASE_SUBJECTIVE_TX
                     {
                        auto table = Subjective{}.open<RetiredTokenTable>();
                        // Those whose tokens have expired by themselves go.
                        std::vector<RetiredTokenRow> expired;
                        for (auto row : table.getIndex<0>())
                           if (row.exp < now)
                              expired.push_back(std::move(row));
                        for (const auto& row : expired)
                           table.remove(row);
                        table.put(RetiredTokenRow{retiredKey(*decoded), decoded->exp});
                     }
                     tellEventSockets(retiredKey(*decoded));
                  });
   }
}

namespace
{
   constexpr std::string_view proofGiven     = "proof";
   constexpr std::string_view proofUnchanged = "unchanged";
   constexpr std::string_view proofNone      = "no_proof";
   constexpr std::string_view proofOverLimit = "over_limit";
   constexpr std::string_view proofUnknown   = "unknown";
   constexpr std::string_view proofNotHeld   = "not_held";

   // The id of a block from its header as the log has it, if those bytes
   // are a header
   std::optional<Checksum256> idOfHeader(std::span<const char> header)
   {
      if (!psio::validate_pssz<BlockHeader>(header).ok() || !isExactPssz<BlockHeader>(header))
         return {};
      return packedHeaderBlockId(header);
   }

   // THE ANSWER TO /tx_proof (PUSH-LEVELS.md, "Asking for the proof").
   //
   // WHO IS ANSWERED: `user`, the account of the session, where it is
   // one of the accounts the transaction's top-level actions were sent
   // as. For any other account everything below goes as if this node had
   // no record of the id and the transaction were in no block: the block
   // a record names is never looked in for it, and what it is told of a
   // block it named itself is what anyone is told who names that block
   // with an id that does not exist.
   //
   // Nothing is stored for a query and nothing is read but the record of
   // the id, the head, and the one block's row.
   TxProofAnswer txProof(const TxProofQuery& query, AccountNumber user)
   {
      const auto   stat = getOptionalStatus();
      TimePointSec now{};
      BlockNum     commitNum = 0;
      if (stat && stat->head)
      {
         now       = std::chrono::floor<Seconds>(stat->head->header.time);
         commitNum = stat->head->header.commitNum;
      }
      // The block the record of the id names, for one of its senders
      std::optional<BlockNum> recorded;
      {
         auto state = RTransact::WriteOnly{RTransact::service, KvMode::read};
         if (auto applied = state.open<TxSuccessTable>().getView(query.id))
         {
            if (std::ranges::contains(sendersOf((*applied)->trace()), user))
               recorded = (*applied)->blockNum();
         }
         else if (auto kept = state.open<TxKeptTable>().get(query.id))
         {
            if (kept->keepUntil > now && std::ranges::contains(kept->senders, user))
               recorded = kept->blockNum;
         }
      }
      if (!recorded && !query.block)
         return {.outcome = std::string{proofUnknown}};
      const BlockNum blockNum = recorded ? *recorded : *query.block;
      // The block is named in an answer that has no proof only to one who
      // named it
      const bool named = query.block && *query.block == blockNum;

      BlockLogRead read{blockNum};
      if (!blockLogRowHeld(read))
         return {.outcome = std::string{proofNotHeld}};
      std::optional<Checksum256> blockId;
      if (auto header = blockLogRowHeader(read))
         blockId = idOfHeader(*header);
      if (!blockId)
         return {.outcome = std::string{proofNone}};
      const TxProofBlock block{blockNum, *blockId};
      const bool         final = blockNum <= commitNum;

      // The record says the transaction is in this block, and the asker
      // has its proof of this very block: a record and a header were
      // read, and nothing of the block is hashed
      if (recorded && query.have && *query.have == *blockId)
         return {.outcome = std::string{proofUnchanged}, .block = block, .final = final};

      std::optional<InclusionProof> proof;
      bool                          overLimit = false;
      if (auto proofs = blockLogRowProofs(read, &overLimit);
          proofs && proofs->blockId() == *blockId)
      {
         if (auto place = proofs->placeOf(query.id); place && proofs->sentAs(*place, user))
         {
            proof = proofs->proof(*place);
            if (!checkInclusionProof(query.id, *proof, *blockId))
               proof.reset();
         }
      }
      if (!proof)
      {
         // A block with a part over the limit is whole and held, and this
         // service proves nothing of it: that is said of the block, the
         // same to whoever asks of it, whatever the id. It is named to
         // one who named it, and to one the record names it for.
         TxProofAnswer answer{.outcome = std::string{overLimit ? proofOverLimit : proofNone}};
         if (named || (overLimit && recorded))
            answer.block = block;
         return answer;
      }
      if (query.have && *query.have == *blockId)
         return {.outcome = std::string{proofUnchanged}, .block = block, .final = final};
      return {.outcome = std::string{proofGiven},
              .block   = block,
              .final   = final,
              .proof   = std::move(proof)};
   }
}  // namespace

std::optional<AccountNumber> RTransact::getUser(HttpRequest request)
{
   // A guest is not a user: apps see no account for a guest session.
   return getSession(std::move(request)).user;
}

struct SnapInfo
{
   psibase::BlockTime lastSnapshot;
   uint32_t           snapshotInterval;
};
PSIO_REFLECT(SnapInfo, lastSnapshot, snapshotInterval);

struct TransactQuery
{
   auto snapshotInfo() const -> std::optional<SnapInfo>
   {
      auto snapInfo = Transact::Tables{Transact::service}.open<SnapshotInfoTable>().get({});
      if (snapInfo.has_value())
      {
         auto count = snapInfo->snapshotInterval.count();
         check(count >= 0 && static_cast<uint64_t>(count) <= std::numeric_limits<uint32_t>::max(),
               "snapshotInterval out of range");
         auto ret = SnapInfo{.lastSnapshot     = snapInfo->lastSnapshot,
                             .snapshotInterval = static_cast<uint32_t>(count)};
         return std::optional<SnapInfo>{std::move(ret)};
      }

      return {};
   }
};
PSIO_REFLECT(TransactQuery, method(snapshotInfo));
PSIO_TYPE_ATTRS(TransactQuery, psio::graphql::name_as{"Query"})

std::optional<HttpReply> RTransact::serveSys(psio::pssz_view<psibase::HttpRequest> packedRequest,
                                             std::optional<std::int32_t>           socket,
                                             std::optional<AccountNumber>          user)
{
   // Everything but the body, which push_transaction reads where it lies
   // and the other endpoints copy below.
   HttpRequest           request{.host        = std::string{packedRequest.host()},
                                 .method      = std::string{packedRequest.method()},
                                 .target      = std::string{packedRequest.target()},
                                 .contentType = std::string{packedRequest.contentType()},
                                 .headers     = packedRequest.headers().unpack()};
   std::span<const char> body = packedRequest.body();

   auto make400 = [&](std::string_view message)
   {
      return HttpReply{
          .status      = HttpStatus::badRequest,
          .contentType = "text/html",
          .body{message.begin(), message.end()},
          .headers = allowCors(request, AccountNumber{"supervisor"}),
      };
   };
   auto make404 = [&](std::string_view message)
   {
      return HttpReply{
          .status      = HttpStatus::notFound,
          .contentType = "text/html",
          .body{message.begin(), message.end()},
          .headers = allowCors(request, AccountNumber{"supervisor"}),
      };
   };
   auto make415 = [&](std::string_view message)
   {
      return HttpReply{
          .status      = HttpStatus::unsupportedMediaType,
          .contentType = "text/html",
          .body{message.begin(), message.end()},
          .headers = allowCors(request, AccountNumber{"supervisor"}),
      };
   };
   auto make503 = [&](std::string_view message)
   {
      return HttpReply{
          .status      = HttpStatus::serviceUnavailable,
          .contentType = "text/html",
          .body{message.begin(), message.end()},
          .headers = allowCors(request, AccountNumber{"supervisor"}),
      };
   };

   check(getSender() == HttpServer::service, "Wrong sender");
   // A request may come with no socket: HttpServer's virtual /graphql
   // asks a service that way (HttpServer.cpp, `ask`). Only a push that
   // waits needs one (below); every other route answers in this call.
   auto target = request.path();
   if (target == "/push_transaction")
   {
      if (request.method == "OPTIONS")
         return HttpReply{.headers = allowCorsSubdomains(request)};
      if (request.method != "POST")
      {
         auto message = std::format("The resouce '{}' does not accept the method {}.",
                                    request.target, request.method);
         auto headers = allowCorsSubdomains(request);
         headers.push_back({"Allow", "POST, OPTIONS"});
         return HttpReply{
             .status      = HttpStatus::methodNotAllowed,
             .contentType = "text/html",
             .body{message.begin(), message.end()},
             .headers = std::move(headers),
         };
      }
      if (request.contentType != "application/octet-stream")
         return make415("Expected PSSZ encoded signed transaction (application/octet-stream)");

      if (body.size() > maxPushedTransactionSize)
      {
         auto message =
             std::format("The transaction is {} bytes. push_transaction accepts at most {} bytes.",
                         body.size(), maxPushedTransactionSize);
         return HttpReply{
             .status      = HttpStatus::contentTooLarge,
             .contentType = "text/html",
             .body{message.begin(), message.end()},
             .headers = allowCorsSubdomains(request),
         };
      }

      auto textReply = [&](HttpStatus status, std::string_view message)
      {
         return HttpReply{
             .status      = status,
             .contentType = "text/plain",
             .body{message.begin(), message.end()},
             .headers = allowCorsSubdomains(request),
         };
      };
      auto       query = request.query<WaitFor>();
      const auto level = query.level();
      if (!level)
         return textReply(HttpStatus::badRequest,
                          "wait_for is one of none, speculative, block, final");
      // Nobody waits for a push at `none`, and a transaction is held for a
      // later block only for a request that waits.
      if (*level == PushLevel::none && query.after)
         return textReply(HttpStatus::badRequest,
                          "after needs a wait_for that waits: speculative, block or final");
      BlockNum after = 0;
      if (query.after)
      {
         auto end = query.after->data() + query.after->size();
         auto res = std::from_chars(query.after->data(), end, after);
         if (res.ec != std::errc{} || res.ptr != end)
            return textReply(HttpStatus::badRequest,
                             "The after parameter of push_transaction is a block number.");
      }
      // The body comes from a client: it is validated once, here, and
      // then read through the view. Nothing below unpacks it.
      auto trx         = psio::validated_view<SignedTransaction>(psio::pssz{}, body).value();
      auto packed      = trx.transaction().bytes();
      // A transaction over the chain's block size limit can enter no block
      // (gofractally/psibase#2319). The submitter is told now. The producer
      // makes the exact check, which also counts the proofs.
      if (auto maxBlockSize = Native::tables(KvMode::read)
                                  .open<ConfigTable>()
                                  .get({})
                                  .value_or(ConfigRow{})
                                  .maxBlockSize;
          packed.size() > maxBlockSize)
      {
         auto message = std::format(
             "The transaction is {} bytes. A block on this chain holds at most {} bytes.",
             packed.size(), maxBlockSize);
         return HttpReply{
             .status      = HttpStatus::contentTooLarge,
             .contentType = "text/html",
             .body{message.begin(), message.end()},
             .headers = allowCorsSubdomains(request),
         };
      }
      auto id          = psibase::sha256(packed.data(), packed.size());
      bool json        = acceptJson(request.headers);
      // A push this service refuses itself, before anything is run or
      // kept for it: status 500 and the refusal, whatever the client
      // accepts (doc/consensus/host-api.md, section 16). There is no
      // trace: the refusal is this service's, and its bytes are the words.
      auto refused = [&](std::string_view words)
      {
         HttpReply result{.status      = HttpStatus::internalServerError,
                          .contentType = "application/json",
                          .headers     = allowCorsSubdomains(request)};
         psio::to_ijson(makePushRefusal(id, std::nullopt, words), result.body);
         return result;
      };
      if (*level == PushLevel::none)
      {
         if (auto words = ownRefusal(id, trx))
            return refused(*words);
         // Accepted, and nothing more is said: not tried yet.
         bool enforceAuth = validateTransaction(id, trx, gatewayPush);
         pushTransaction(id, trx, enforceAuth, gatewayPush);
         PushReply reply{.level   = std::string{levelName(PushLevel::none)},
                         .outcome = std::string{outcomeOk},
                         .id      = hexId(id)};
         HttpReply result{.contentType = json ? "application/json" : "application/octet-stream",
                          .headers     = allowCorsSubdomains(request)};
         if (json)
            psio::to_ijson(reply, result.body);
         else
            result.body = psio::to_pssz(reply);
         return result;
      }
      // From here the reply is sent later, to the request's socket, when
      // the transaction has got as far as the client asked to wait.
      check(socket.has_value(), "Missing socket");
      auto client      = TraceClientInfo{*socket, json, static_cast<std::uint8_t>(*level)};
      // A transaction that asked to be tried at or after a block this node
      // has not reached is held until it has, and nothing here looks at it
      // before that (gofractally/psibase#2368). Where it is not held it is
      // not tried either, and the reply says so in words.
      const auto head = headBlockNum();
      switch (holdTransaction(id, trx, after, head, user, client))
      {
         case Hold::held:
            return {};
         case Hold::tooFar:
            return textReply(HttpStatus::conflict, notTriedTooFar(after, head));
         case Hold::noSession:
            return textReply(HttpStatus::unauthorized, notTriedNoSession(after, head));
         case Hold::tooLarge:
            return textReply(HttpStatus::contentTooLarge,
                             notTriedTooLarge(after, head, psio::bytes(trx).size()));
         case Hold::tooMany:
            return textReply(HttpStatus::tooManyRequests, notTriedTooMany(*user));
         case Hold::full:
            return textReply(HttpStatus::serviceUnavailable, notTriedFull());
         case Hold::no:
            break;
      }
      if (auto words = ownRefusal(id, trx))
         return refused(*words);
      bool enforceAuth = validateTransaction(id, trx, gatewayPush);
      pushTransaction(id, trx, enforceAuth, gatewayPush, std::move(client));
      return {};
   }

   request.body.assign(body.begin(), body.end());

   if (request.method == "POST" && target == "/guest-login")
   {
      auto data = parseBody<GuestLoginRequest>(request);
      auto now  = std::chrono::duration_cast<std::chrono::seconds>(
                      std::chrono::system_clock::now().time_since_epoch())
                      .count();
      if (data.exp < now || data.exp > now + maxGuestLoginWindow)
         return make400("Guest login proof expired or too far in the future");
      if (data.key.empty() || data.key.size() > 128 || data.sig.size() != 64)
         return make400("Malformed guest login");
      auto host    = std::string(rootHost(request));
      auto message = guestLoginMessage(host, data.exp);
      // Aborts the request if the key is unsupported or the proof is wrong.
      const AccountNumber verifier = data.verifier.value_or(requireVerifierFor(data.key));
      if (!isAllowedVerifier(verifier, data.key))
         return make400("That service does not verify this kind of key");
      // The key is one no service has stored. What checks its signature is
      // the code that this account of the table of verifiers holds NOW,
      // where the account is a verifier of this chain (psibase/checker.hpp,
      // checkerHash): the hash is read from the chain's state while this
      // request is answered, and none is taken from the request. The node
      // runs that code as it runs the code of a transaction's claim, and
      // only its `true` is a yes: an abort, no value and every other value
      // are a no (doc/consensus/claims-build.md, 3.5).
      const auto checker = checkerHash(verifier);
      if (!checker)
         return make400("That service holds no code this chain runs to check a key");
      check(checkerAccepts(*checker, sha256(message.data(), message.size()), data.key, data.sig),
            "the claim's code did not accept the proof");

      auto exp = now + std::chrono::duration_cast<std::chrono::seconds>(std::chrono::days(30))
                           .count();
      auto id    = guestId(data.key);
      auto token = encodeJWT(getJWTKey(), LoginTokenData{.sub = AccountNumber{},
                                                         .aud = host,
                                                         .exp = exp,
                                                         .gst = id,
                                                         .jti = newTokenId()});
      HttpReply reply{.contentType = "application/json",
                      .headers     = allowCors(request, AccountNumber{"supervisor"})};
      psio::to_ijson(GuestLoginReply{.access_token = token, .guest = id, .exp = exp}, reply.body);
      return reply;
   }

   // POST /logout: the reply to a request to retire the token it carried
   // (gofractally/psibase#2328). The token is not here to be seen: the http
   // service takes it off every request before a service is called, and
   // has already handed this one to retireToken. Every call is answered the
   // same way, so the call tells nothing.
   if (request.method == "POST" && target == "/logout")
   {
      HttpReply reply{.contentType = "application/json",
                      .headers     = allowCors(request, AccountNumber{"supervisor"})};
      reply.headers.push_back({"Cache-Control", "no-store"});
      std::string_view body = "{}";
      reply.body            = std::vector(body.begin(), body.end());
      return reply;
   }

   if (request.method == "POST" && target == "/login")
   {
      auto trx = parseBody<SignedTransaction>(request);
      // A JSON body gives the transaction as an object (the text of the
      // value itself, not hex), which the JSON reader packs; the views
      // below read it.
      if (!psio::validate_pssz<Transaction>(
              std::span<const char>{trx.transaction.data(), trx.transaction.size()}).ok())
         return make400("Invalid transaction");
      if (trx.transaction->actions().size() != 1 ||
          trx.transaction->actions()[0].method() != MethodNumber{"loginSys"})
         return make400("Expected a login transaction");
      if (!(trx.transaction->tapos().flags() & Tapos::do_not_broadcast_flag))
         return make400("Login transaction must be do_not_broadcast");
      if (trx.transaction->tapos().refBlockIndex() != 0)
         return make400(loginNamesBlock);
      auto loginAct = trx.transaction->actions()[0];
      auto sender   = loginAct.sender().unpack();
      auto app      = loginAct.service().unpack();
      auto data     = psio::from_pssz<LoginData>(loginAct.rawData());
      if (!checkExp(trx.transaction->tapos().expiration()))
         return make400("Login expired");
      // A signed login is exchanged once (SpentLoginTable), and the
      // record of that is kept until it expires: so it may not expire far
      // ahead. The supervisor signs one for a few seconds; the vault signs
      // one a few minutes ahead of an account's creation.
      TimePointSec loginExpAt = trx.transaction->tapos().expiration();
      std::int64_t loginExp   = loginExpAt.time_since_epoch().count();
      auto loginNow = std::chrono::duration_cast<std::chrono::seconds>(
                          std::chrono::system_clock::now().time_since_epoch())
                          .count();
      if (loginExp - loginNow > maxLoginSeconds)
         return make400("Login expires too far ahead");
      auto loginId = sha256(trx.transaction.data(), trx.transaction.size());
      if (data.rootHost == rootHost(request))
      {
         auto claims = trx.transaction->claims();
         if (claims.size() != trx.proofs.size())
            return make400("Proofs and claims must have the same size");
         // WHAT ONE REQUEST MAY HAVE THE NODE RUN IS BOUNDED, before the
         // auth service or any code is asked: it holds at most
         // `maxSignInClaims` claims (the constant says why).
         if (claims.size() > maxSignInClaims)
            return make400(tooManySignInClaims());
         // Beneath that cap the claims are held to the header's budget by
         // the rule for a transaction's proofs (doc/consensus/claims.md,
         // section 7): the setups of all the claims are within the gas the
         // header states, UNDER THE PAIR `signingHead` ANSWERS ON THIS NODE
         // NOW. That is the pair a signer who asked this node for its head
         // was told, so the two agree also between a change of the pair and
         // the change being final, when the answer still carries the pair
         // before the change. A sign-in names no block and is never in one:
         // this is the node's own door and no rule between nodes
         // (doc/consensus/claims-build.md, 3.5 and 4.6). A chain that
         // answers no pair has no limit for proofs, and the request is
         // refused: under a setup of 0 the rule would hold nothing. What
         // each run then uses is not held to this budget: no limit for a
         // run is worked out here (the comparison below is the one
         // `claim_gas::runLimit` makes before it works that limit out), and
         // no runs are summed. A run is in the request's own time, as any
         // call is; a node that counts a run in the mode verify counts it
         // by its own rule for a service's question (4.3 there). (A sign-in
         // with no claim is not held to the rule: its budget is not read.)
         if (claims.size() != 0)
         {
            const auto naming = to<Transact>().signingHead();
            const auto pair   = naming.pair();
            if (naming.headNum == 0 || pair.setup == 0)
               return make503(noLimitForProofs);
            const std::uint64_t stated =
                claim_gas::gas(pair.limit, trx.transaction->tapos().claimBudget());
            if (static_cast<unsigned __int128>(claims.size()) * pair.setup > stated)
               return make400(claim_gas::to_string(claim_gas::Refusal::underSetup));
         }
         // THE ACCOUNT'S AUTH SERVICE FIRST, with all the claims as they
         // are. It says, from its record read now, whether these claims
         // are the account's: for a stored key that takes a claim of the id
         // of its checker's code AND the key (auth-sig). THAT answer is
         // what lets a request in as the account. It is given for the
         // claims together and says nothing of each one. For the claim the
         // auth service went by, the id asked below is the one in the
         // chain's record of the account. For every claim it did not need,
         // and for every claim of an account whose auth service takes them
         // all (auth-any), the id comes from the REQUEST and from nowhere
         // else: a `true` from such code proves nothing about anybody, and
         // nothing here takes it for proof. Below, a claim's code can only
         // refuse the request.
         //
         // What the order gives: a request that nobody paid for has no
         // stored code run for an account whose auth service refuses its
         // claims. A request the auth service passes has the code of every
         // claim it carries run, up to the cap above, within the limits of
         // a run in the mode verify (doc/consensus/claims-build.md, 3.5).
         //
         // THE DOOR ASKS AS A GATEWAY, AND NOBODY IS SIGNED IN YET: the
         // question carries `gatewayFlag` and no sign-in. An OPEN account
         // on auth-any asks for no key: a request is signed in as it with
         // no claim at all, and with claims unless code that one of them
         // names says no. An account on auth-any that is left to its host
         // is not signed in here at all: its auth service says no to a
         // gateway with nobody signed in, and its sign-in is its host's to
         // give. An auth service that goes by keys does not read the bit.
         auto account = to<Accounts>().getAccount(sender);
         if (!account)
            return make404("Account not found");
         Actor<AuthInterface> auth(RTransact::service, account->authService);
         auto                 flags = AuthInterface::firstAuthFlag | AuthInterface::gatewayFlag;
         if (!auth.checkAuthSys(flags, sender, ServiceMethod{AccountNumber{}, MethodNumber{}},
                                claims, std::nullopt))
         {
            return make400("Login failed");
         }
         // THEN EACH CLAIM'S PROOF, by the code the claim's 32 bytes name:
         // the hash of the code as it is stored (doc/consensus/
         // claims-build.md, H.2), never an account. The node runs that code
         // as it runs the code of a transaction's claim, and only its `true`
         // is a yes: an abort, no value and every other value are a no. A
         // hash of 32 zero bytes and a hash no code of this chain has are
         // the node's to refuse, in its words for a transaction's claim, and
         // end the request.
         //
         // A sign-in names no block and is never put in one: its keys
         // signed the hash with 32 zero bytes in the block's place.
         const auto signedFor = signedHash(noBlockId, loginId);
         for (std::size_t i = 0; i < trx.proofs.size(); ++i)
         {
            const Claim claim = claims[i].unpack();
            check(checkerAccepts(claim.verifier, signedFor, claim.rawData, trx.proofs[i]),
                  "the claim's code did not accept the proof");
         }
         // Once: after everything else has been checked, so that a login
         // presented before its account exists (404 above), or with a proof
         // its claim's code did not accept, is not spent.
         bool spent = false;
         PSIBASE_SUBJECTIVE_TX
         {
            auto table = Subjective{}.open<SpentLoginTable>();
            spent      = table.get(loginId).has_value();
            if (!spent)
            {
               std::vector<SpentLoginRow> expired;
               for (auto row : table.getIndex<0>())
                  if (row.exp < loginNow)
                     expired.push_back(std::move(row));
               for (const auto& row : expired)
                  table.remove(row);
               table.put(SpentLoginRow{loginId, loginExp});
            }
         }
         if (spent)
            return make400("Login already used");
         // Construct token
         auto exp = std::chrono::time_point_cast<std::chrono::seconds>(
             std::chrono::system_clock::now() + std::chrono::days(30));
         // The token carries the number of the account's row as it was
         // read above, in the state the auth service answered from: the
         // sign-in is of the account's authority as it is now, and ends
         // when that number moves (`authorityUnchanged`).
         auto token =
             encodeJWT(getJWTKey(), LoginTokenData{.sub     = sender,
                                                   .aud     = std::string(rootHost(request)),
                                                   .exp     = exp.time_since_epoch().count(),
                                                   .jti     = newTokenId(),
                                                   .authSeq = account->authSequence});
         HttpReply           reply{.contentType = "application/json",
                                   .headers     = allowCors(request, AccountNumber{"supervisor"})};
         psio::to_ijson(LoginReply{token}, reply.body);
         return reply;
      }
      else
      {
         return make400("Login data contians invalid root host");
      }
   }
   else if (target == "/tx_proof")
   {
      // The proof that a transaction is in a block, for one of the
      // accounts it was sent as (PUSH-LEVELS.md, "Asking for the proof")
      if (request.method == "OPTIONS")
         return HttpReply{.headers = allowCorsSubdomains(request)};
      auto text = [&](HttpStatus status, std::string_view message)
      {
         return HttpReply{.status      = status,
                          .contentType = "text/html",
                          .body{message.begin(), message.end()},
                          .headers = allowCorsSubdomains(request)};
      };
      if (request.method != "POST")
      {
         auto reply = text(HttpStatus::methodNotAllowed,
                           std::format("The resouce '{}' does not accept the method {}.",
                                       request.target, request.method));
         reply.headers.push_back({"Allow", "POST, OPTIONS"});
         return reply;
      }
      if (request.contentType != "application/octet-stream")
         return text(HttpStatus::unsupportedMediaType,
                     "Expected a PSSZ encoded TxProofQuery (application/octet-stream)");
      // Only an account that is signed in is answered. No session, a
      // guest's, or one that has expired is none of the answers below:
      // it is refused, so that it never reads as a missing transaction.
      if (!user)
         return text(HttpStatus::unauthorized, "Not authorized");
      if (!psio::validate_pssz<TxProofQuery>(body).ok())
         return text(HttpStatus::badRequest, "The body is not a packed TxProofQuery");
      const auto answer = txProof(psio::from_pssz<TxProofQuery>(psio::trusted{body}), *user);
      const bool json   = acceptJson(request.headers);
      HttpReply  reply{.contentType = json ? "application/json" : "application/octet-stream",
                       .headers     = allowCorsSubdomains(request)};
      if (json)
         psio::to_ijson(answer, reply.body);
      else
         reply.body = psio::to_pssz(answer);
      return reply;
   }
   else if (target == "/jwt_key" && request.method == "GET")
   {
      // THE KEY THAT SIGNS EVERY SIGN-IN TOKEN OF THIS NODE. A session
      // never gets the key that makes sessions. So the one thing asked
      // here is whether the request came on the node's own admin
      // connection (XAdmin::isAdmin with no account named: what is left
      // is the connection), and never who is signed in. One refusal,
      // whoever asks. No answer names an origin that may read it: no page
      // is meant to.
      if (!to<XAdmin>().isAdmin(std::optional<AccountNumber>{}, socket, forwardedFor(request)))
      {
         std::string_view msg = "Not authorized";
         return HttpReply{.status      = HttpStatus::forbidden,
                          .contentType = "text/html",
                          .body        = std::vector(msg.begin(), msg.end())};
      }
      return HttpReply{.contentType = "application/octet-stream", .body = getJWTKey()};
   }
   else if (target == "/stats" && request.method == "GET")
   {
      if (!to<XAdmin>().isAdmin(user, socket, forwardedFor(request)))
      {
         std::string_view msg = "Not authorized";
         return HttpReply{.status      = user ? HttpStatus::forbidden : HttpStatus::unauthorized,
                          .contentType = "text/html",
                          .body        = std::vector(msg.begin(), msg.end()),
                          .headers     = allowCors(request, AccountNumber{"x-admin"})};
      }
      HttpReply reply{
          .contentType = "application/json",
          .headers     = allowCors(request, AccountNumber{"x-admin"}),
      };
      TxStatsRecord stats = open<TxStatsTable>().get({}).value_or(TxStatsRecord{});
      psio::to_ijson(stats, reply.body);
      return reply;
   }
   else if (auto result = serveGraphQL(request, TransactQuery{}))
      return result;

   return {};
}

PSIBASE_DISPATCH(RTransact)
