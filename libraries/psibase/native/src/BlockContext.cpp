#include <algorithm>
#include <limits>
#include <psibase/EventIndexer.hpp>
#include <psibase/ExecutionContext.hpp>
#include <psibase/Failure.hpp>
#include <psibase/HealthCounters.hpp>
#include <psibase/IndexThreads.hpp>
#include <psibase/NativeFunctions.hpp>
#include <psibase/PsizamPolicy.hpp>
#include <psibase/TransactionContext.hpp>
#include <psibase/UiEvents.hpp>
#include <psibase/UsageMeter.hpp>
#include <psibase/chainLimits.hpp>
#include <psibase/claims.hpp>
#include <psibase/deltaAttest.hpp>
#include <psibase/deploymentTree.hpp>
#include <psibase/finally.hpp>
#include <psibase/headerValidation.hpp>
#include <psibase/saturating.hpp>
#include <psibase/serviceEntry.hpp>
#include <psibase/stateDelta.hpp>
#include <psio/to_hex.hpp>

#include <utility>

namespace psibase
{
   namespace
   {
      // A service wrote to its console in this action or one it called.
      bool wroteConsole(const ActionTrace& action)
      {
         for (const auto& inner : action.innerTraces)
         {
            if (auto* console = std::get_if<ConsoleTrace>(&inner.inner))
            {
               if (!console->console.empty())
                  return true;
            }
            else if (wroteConsole(std::get<ActionTrace>(inner.inner)))
               return true;
         }
         return false;
      }
      bool wroteConsole(const TransactionTrace& trace)
      {
         return std::ranges::any_of(trace.actionTraces,
                                    [](const auto& action) { return wroteConsole(action); });
      }
   }  // namespace

   BlockContext::BlockContext(psibase::SystemContext&         systemContext,
                              std::shared_ptr<const Revision> revision,
                              WriterPtr                       writer,
                              bool                            isProducing)
       : systemContext{systemContext},
         db{systemContext.sharedDatabase, std::move(revision)},
         writer{std::move(writer)},
         session{db.startWrite(this->writer)},
         isProducing{isProducing}
   {
      trxLogger.add_attribute("Channel",
                              boost::log::attributes::constant(std::string("transaction")));
   }

   BlockContext::BlockContext(psibase::SystemContext&         systemContext,
                              std::shared_ptr<const Revision> revision)
       : systemContext{systemContext},
         db{systemContext.sharedDatabase, std::move(revision)},
         session{db.startRead()},
         isProducing{true},  // a read_only block is never replayed
         isReadOnly{true}
   {
      trxLogger.add_attribute("Channel",
                              boost::log::attributes::constant(std::string("transaction")));
   }

   std::optional<BlockStamp> BlockContext::headStamp()
   {
      auto status = db.kvGet<StatusRow>(StatusRow::db, statusKey());
      if (!status || !status->head)
         return {};
      return BlockStamp{status->head->header.blockNum, status->head->blockId};
   }

   void updateAuthServices(Database&   db,
                           StatusRow&  status,
                           Block&      current,
                           const auto& modifiedAuthAccounts,
                           const auto& removedCode);

   // The verify services of the state against those of `consensus`, with
   // what `modifiedAuthAccounts` and `removedCode` say was touched: whether
   // they differ (whether updateAuthServices would announce a change).
   static bool authServicesDiffer(Database&        db,
                                  const Consensus& consensus,
                                  const auto&      modifiedAuthAccounts,
                                  const auto&      removedCode)
   {
      StatusRow status;
      status.consensus.current = consensus;
      Block block;
      updateAuthServices(db, status, block, modifiedAuthAccounts, removedCode);
      return status.consensus.next.has_value();
   }

   // Marks every verify service, of the state and of the consensus, as one
   // this block touched, so that updateAuthServices compares the whole
   // state with the consensus. Gives whether they differ now.
   static bool noteAllAuthServices(Database&                    db,
                                   const StatusRow&             status,
                                   std::set<AccountNumber>&     modifiedAuthAccounts,
                                   std::set<CodeByHashKeyType>& removedCode)
   {
      const auto& current = status.consensus.current;
      for (const auto& service : current.services)
         modifiedAuthAccounts.insert(service.codeNum);
      for (const auto& key : getCodeKeys(current.services))
         removedCode.insert(key);
      const auto        prefix = psio::to_key(codePrefix());
      std::vector<char> key(prefix.begin(), prefix.end());
      while (auto row = db.kvGreaterEqualRaw(CodeRow::db, key, prefix.size()))
      {
         if (psio::validate_strict<CodeRow>(psio::pssz{}, row->value).ok())
         {
            auto code = psio::pssz_view<CodeRow>(row->value);
            if (code.flags() & CodeRow::isVerify)
               modifiedAuthAccounts.insert(code.codeNum());
         }
         key.assign(row->key.begin(), row->key.end());
         key.push_back(0);
      }
      return authServicesDiffer(db, current, modifiedAuthAccounts, removedCode);
   }

   static bool singleProducer(const StatusRow& status, AccountNumber producer)
   {
      auto getProducers = [](auto& consensus) -> auto&
      {
         return std::visit([](auto& c) -> auto& { return c.producers; }, consensus);
      };
      auto& prods = getProducers(status.consensus.current.data);
      if (prods.size() == 1)
      {
         return !status.consensus.next;
      }
      else if (prods.size() == 0)
      {
         return true;
      }
      return false;
   }

   // The attesting of delta sets in a block, before its first transaction
   // (doc/consensus/delta-set-attestation.md, section 9): C8 and C9's
   // record, then the commits and the reveal of a block that was given,
   // or, for a block this node makes, those of what it was offered that
   // its state takes, which become the block's (`block`). `status` is
   // the state before the block with this block's promotion of a pending
   // change of the producers made; the header of `block` has the
   // block's number and its commitNum as this node sets it. The twin of
   // apply_delta_attest in rust/node/psinode-native/src/block_context.rs.
   static void applyDeltaAttest(Database&                                      db,
                                const StatusRow&                               status,
                                Block&                                         block,
                                bool                                           changePendingBefore,
                                const Block*                                   received,
                                std::optional<BlockContext::OfferedForAttest> offered)
   {
      const auto&               header = block.header;
      deltaAttest::DatabaseRows rows{db};
      deltaAttest::noteBlock(rows, header.blockNum, header.commitNum, changePendingBefore);
      if (received ? (!received->deltaCommits && !received->header.deltaSet) : !offered)
         return;
      auto names = [](const ConsensusData& data)
      {
         std::vector<AccountNumber> result;
         std::visit(
             [&](const auto& c)
             {
                for (const auto& producer : c.producers)
                   result.push_back(producer.name);
             },
             data);
         return result;
      };
      const auto                                current = names(status.consensus.current.data);
      std::optional<std::vector<AccountNumber>> next;
      if (status.consensus.next)
         next = names(status.consensus.next->consensus.data);
      deltaAttest::Producers producers{.current = current};
      if (next)
         producers.next = std::span<const AccountNumber>{*next};
      if (received)
      {
         deltaAttest::applyReceived(
             rows, header.blockNum, header.commitNum, producers,
             received->deltaCommits ? &*received->deltaCommits : nullptr,
             received->header.deltaSet ? &*received->header.deltaSet : nullptr);
         return;
      }
      // The leader's choice among valid blocks
      auto taken = deltaAttest::takeCommits(rows, header.commitNum, producers,
                                            std::move(offered->commits));
      auto reveal = deltaAttest::newestRevealable(rows, producers, offered->known);
      if (reveal)
         deltaAttest::applyReveal(rows, header.blockNum, producers, *reveal);
      if (taken.empty())
         block.deltaCommits.reset();
      else
         block.deltaCommits = std::move(taken);
      block.header.deltaSet = reveal;
   }

   void BlockContext::attestDeltaSets(std::vector<DeltaCommit> commits,
                                      std::vector<DeltaSetRef> known)
   {
      check(!started, "block has already been started");
      offeredForAttest.emplace(std::move(commits), std::move(known));
   }

   // TODO: (or elsewhere) graceful shutdown when db size hits threshold
   // A block's time is a whole number of seconds by its type (BlockTime,
   // 32 bits of seconds; issues 2580 and 2581): a header cannot carry a part
   // of one. With the rule that it is later than its parent's, no two blocks
   // of a chain share a second, which is what makes a sequence number
   // (getSequence: the block's second, a root and a count per block) unique
   // for the life of the chain.
   //
   // The second after a block's time. Not time + 1: the type's arithmetic is
   // unsigned and would wrap after the last second it holds (2106), where
   // this refuses.
   static BlockTime secondAfter(BlockTime time)
   {
      return blockTimeFromSeconds(secondsOf(time) + 1);
   }

   StatusRow BlockContext::start(std::optional<BlockTime> time,
                                 AccountNumber            producer,
                                 TermNum                  term,
                                 BlockNum                 irreversible)
   {
      check(!started, "block has already been started");
      auto status = db.kvGet<StatusRow>(StatusRow::db, statusKey());
      if (!status)
         status.emplace();

      current.header.producer = producer;
      current.header.term     = term;
      if (status->head)
      {
         current.header.previous = status->head->blockId;
         current.header.blockNum = status->head->header.blockNum + 1;
         if (time)
         {
            check(time > status->head->header.time, "block is in the past");
            current.header.time = *time;
         }
         else
         {
            current.header.time = secondAfter(status->head->header.time);
         }
      }
      else
      {
         isGenesisBlock          = true;
         needGenesisAction       = true;
         current.header.blockNum = 2;
         if (time)
         {
            current.header.time = *time;
         }
      }
      // THE LAST SECOND IS NO BLOCK'S TIME. When a block is written the
      // status row names the second after it (writeRevision: what a query
      // sees as the block under way), and the row is state every node
      // must hold alike; so that second has to be one the 32 bits hold. A
      // block's time is at most 2^32 - 2 (2106-02-07T06:28:14Z): a block
      // made and a block received alike, refused here before anything of
      // it runs, with the text of the range.
      //
      // A context that makes no block (a query, a posted run, a
      // transaction tried before it is in a block) writes no status row
      // and is not refused: a chain whose head is at 2^32 - 2 has no next
      // block, and can still be read.
      if (!isReadOnly)
         (void)secondAfter(current.header.time);
      // (delta-set-attestation.md, C9: read before this block promotes it)
      const bool changePendingBefore = status->head && status->consensus.next;
      if (status->consensus.next &&
          status->consensus.next->blockNum <= status->head->header.commitNum)
      {
         status->consensus.current = std::move(status->consensus.next->consensus);
         status->consensus.next.reset();
         if (!isReadOnly)
         {
            db.setPrevAuthServices(nullptr);
            // What the state did to its verify services while the change
            // was pending was not announced: this block is the first
            // that can.
            servicesChangeDue = noteAllAuthServices(db, *status, modifiedAuthAccounts, removedCode);
         }
      }
      if (singleProducer(*status, producer))
      {
         // This will be updated to the current block in writeRevision unless
         // the block sets new producers.
         current.header.commitNum = current.header.blockNum - 1;
      }
      else
      {
         current.header.commitNum = irreversible;
      }
      // The rows of attesting delta sets are rows of this block: they are
      // in its delta
      if (!isReadOnly)
      {
         db.logWrites(makeDelta);
         applyDeltaAttest(db, *status, current, changePendingBefore, receivedForAttest,
                          std::exchange(offeredForAttest, std::nullopt));
      }
      offeredForAttest.reset();
      if (receivedForAttest)
         current.header.deltaSet = receivedForAttest->header.deltaSet;
      if (!status->head)
      {
         status->consensus.next.emplace(Consensus{}, current.header.blockNum);
      }
      // The deployment tree this block's end starts from
      // (doc/consensus/deployment-directory.md, 6.3): the one the head's
      // header names, and for a chain's first block the tree with no
      // leaf. Every chain has the tree from its first block; nothing of
      // this node's settings is asked. A head without a root is in no
      // state this node made or took, so it is this node's state that is
      // wrong, and no block's.
      if (status->head)
      {
         if (!status->head->header.deploymentRoot)
            throw StoreFailure(
                "deployment tree: the head of this node's state has no deploymentRoot");
         deploymentPrevious = *status->head->header.deploymentRoot;
      }
      else
         deploymentPrevious = deployment::noLeafRoot();
      // The status row holds the header, so the member is in the state
      // from the block that carries it (state-deltas.md, section 1, 6)
      current.header.previousDelta = previousDelta;
      status->current              = current.header;
      if (!isReadOnly)
      {
         db.kvPut(StatusRow::db, status->key(), *status);
      }
      // A change to the limit takes effect with the block after the one that
      // makes it.
      {
         auto config     = db.kvGetOrDefault<ConfigRow>(ConfigRow::db, ConfigRow::key());
         maxBlockSize    = config.maxBlockSize;
         maxEvents       = {config.maxUiEvents, config.maxHistoryEvents};
         eventCount      = {};
         sequenceCount   = 0;
         // Index requests: none yet, and for the thread of the services
         // that cannot fail the limits the block before left
         // (IndexConfigRow, a row of its own; absent, the defaults).
         indexEventCount     = 0;
         indexTxStart        = 0;
         indexGasStated      = 0;
         cannotFailCount     = 0;
         cannotFailTxStart   = 0;
         transactionsApplied = 0;
         cannotFailServices.clear();
         for (auto& requests : indexRequests)
            requests.clear();
         {
            auto indexConfig =
                db.kvGetOrDefault<IndexConfigRow>(IndexConfigRow::db, indexConfigKey());
            maxCannotFailPerBlock       = indexConfig.maxCannotFailEventsPerBlock;
            maxCannotFailPerTransaction = indexConfig.maxCannotFailEventsPerTransaction;
            // (read before the block's first transaction: what the block
            // before left)
            indexRootService = indexConfig.eventRootService == AccountNumber{}
                                   ? std::nullopt
                                   : std::optional{indexConfig.eventRootService};
            indexRoot.reset();
            indexCannotFail = false;
            indexRecordCount.reset();
            indexRecordFailed.clear();
         }
         // (under this block's `previous`, which is set above)
         hashes          = BlockHashes{current.header.previous};
         receivedBody    = false;
         uiEvents.reset();
         if (keepUiEvents && systemContext.uiEvents)
         {
            uiEvents = systemContext.uiEvents->open();
            streamTo = systemContext.uiEvents.get();
            if (uiEvents)
            {
               uiEvents->blockNum = current.header.blockNum;
               uiEvents->time     = current.header.time.time_since_epoch().count();
               uiEvents->previous = current.header.previous;
               // Said once for each limit the chain sets
               if (auto need = streamTo->ringShortOf(std::uint64_t{maxEvents[0]} + maxEvents[1] + 1))
                  PSIBASE_LOG(trxLogger, warning)
                      << "The event ring (" << streamTo->ring().capacity()
                      << " bytes) is smaller than is safe for the chain's event limits ("
                      << maxEvents[0] << " UI and " << maxEvents[1]
                      << " history events a block): " << need
                      << " bytes would hold them. A transaction whose history events do not "
                         "fit stops this node";
            }
         }
         if (keepUiEvents)
            beginIndexing();
      }
      transactionBytes = 0;
      startBytes       = 0;
      started          = true;
      active           = true;

      return *status;
   }

   namespace
   {
      std::string showDelta(const std::optional<StateDeltaRef>& ref)
      {
         if (!ref)
            return "none";
         return psio::to_hex(ref->id.begin(), ref->id.end()) + " of " + std::to_string(ref->size) +
                " bytes";
      }
   }  // namespace

   void BlockContext::start(Block&& src)
   {
      // A block whose header has no root of the deployment tree is
      // refused before anything of it is applied, whoever hands it in
      // (doc/consensus/deployment-directory.md, section 2). Which root it
      // must have is not asked here: the end of the block makes it, and
      // the block's id is of the header with it.
      (void)deployment::rootOf(src.header);
      if (makeDelta)
      {
         // Section 1, rule 5: before the block starts. The body is not
         // looked at.
         if (src.header.previousDelta != previousDelta)
            abortMessage("the state delta of block " + std::to_string(src.header.blockNum - 1) +
                         " is not the one the header of block " +
                         std::to_string(src.header.blockNum) + " names: this node made " +
                         showDelta(previousDelta) + ", the header names " +
                         showDelta(src.header.previousDelta));
      }
      else
      {
         // The header carries what it was given
         previousDelta = src.header.previousDelta;
      }
      // (its commits to delta sets and the set it reveals are held to
      // the rules as it starts)
      receivedForAttest = &src;
      psibase::finally  noReceived{[&] { receivedForAttest = nullptr; }};
      auto              status =
          start(src.header.time, src.header.producer, src.header.term, src.header.commitNum);
      active = false;
      check(src.header.previous == current.header.previous,
            "block previous does not match expected");
      check(src.header.blockNum == current.header.blockNum, "block num does not match expected");
      // R6 (doc/consensus/block-sections.md): before anything of it is
      // executed
      check(src.subjectiveData.size() == src.transactions.size() &&
                (!src.proofs || src.proofs->size() == src.transactions.size()),
            "block sections differ in length");
      receivedBody           = true;
      current.transactions   = std::move(src.transactions);
      current.subjectiveData = std::move(src.subjectiveData);
      current.proofHash      = src.proofHash;
      current.proofs         = std::move(src.proofs);
      // The block's record of failed events and its commits to delta sets
      // are sections of their own (doc/consensus/header-v2.md, section
      // 10; delta-set-attestation.md, section 3): the block keeps them as
      // it came, and trxHash is over them. They are no transaction's
      // bytes and are not counted as such.
      //
      // The record is read here, before the block's first transaction,
      // and the block is held to it at the join (writeRevision): its
      // count is the number of the block's index requests, and its bits
      // are the events that fail here.
      current.failedEvents = std::move(src.failedEvents);
      if (current.failedEvents)
      {
         auto record = unpackIndexRecord(*current.failedEvents);
         check(record.has_value(), "the block's record of failed events is not valid");
         indexRecordCount  = record->count;
         indexRecordFailed = std::move(record->failed);
      }
      current.deltaCommits = std::move(src.deltaCommits);
      for (const auto& trx : current.transactions)
         transactionBytes += trx.size();
      if (current.proofs)
         for (const auto& proofs : *current.proofs)
            for (const auto& proof : proofs)
               transactionBytes += proof.size();
      checkBlockSize();
      db.kvPut(StatusRow::db, status.key(), status);
      active = true;
   }

   void BlockContext::callStartBlock()
   {
      if (current.header.blockNum == 2)
         return;

      SignedTransaction trx{.transaction{Transaction{
          .tapos   = {.expiration = std::chrono::ceil<Seconds>(current.header.time + Seconds(1))},
          .actions = {{
              .sender  = {},
              .service = transactionServiceNum,
              .method  = MethodNumber("startBlock"),
              .rawData = psio::to_pssz(std::tuple()),
          }},
      }}};
      TransactionTrace  trace;

      // Failure here aborts the block since Transact relies on startBlock
      // functioning correctly. Fixing this type of failure requires forking
      // the chain, just like fixing bugs which block transactions within
      // Transact's processTransaction may require forking the chain.
      //
      pushTransaction(std::move(trx), trace, std::nullopt, false, true);
      startBytes = transactionBytes;
   }

   void BlockContext::callOnBlock()
   {
      auto notifyData =
          db.kvGetRaw(NotifyRow::db, psio::encode(psio::key{}, notifyKey(NotifyType::acceptBlock)));
      if (!notifyData)
         return;
      auto notifySpan = std::span<const char>{*notifyData};
      if (!psio::validate_pssz<NotifyRow>(notifySpan).ok())
         return;

      auto actions = psio::pssz_view<NotifyRow>(notifySpan).actions().unpack();

      auto oldIsProducing = isProducing;
      auto restore        = psibase::finally{[&] { isProducing = oldIsProducing; }};
      isProducing         = true;

      // What these callbacks send says "in this block", and the block is
      // not the head yet: it is kept until the block is published, so
      // that no caller is told of a block a query cannot read
      // (gofractally/psibase#2419; Sockets::holdForBlock).
      std::shared_ptr<Sockets> holding;
      if (writer && systemContext.sockets)
      {
         if (auto status = db.kvGet<StatusRow>(StatusRow::db, statusKey()); status && status->head)
         {
            holding = systemContext.sockets;
            holding->holdForBlock(status->head->header.blockNum, status->head->blockId);
         }
      }
      auto endHold = psibase::finally{[&]
                                      {
                                         if (holding)
                                            holding->endBlockHold();
                                      }};

      for (const Action& action : actions)
      {
         if (action.sender != AccountNumber{})
            continue;
         SignedTransaction  trx;
         TransactionTrace   trace;
         TransactionContext tc{*this, trx, trace, DbMode::callback()};
         auto&              atrace = trace.actionTraces.emplace_back();

         try
         {
            auto session = db.startWrite(writer);
            tc.execNonTrxAction(0, action, atrace);
            session.commit();
            BOOST_LOG_SCOPED_LOGGER_TAG(trxLogger, "Trace", trace);
            PSIBASE_LOG(trxLogger, debug) << "onBlock succeeded";
         }
         catch (std::exception& e)
         {
            trace.error = e.what();
            BOOST_LOG_SCOPED_LOGGER_TAG(trxLogger, "Trace", trace);
            PSIBASE_LOG(trxLogger, warning) << "onBlock failed: " << e.what();
         }
      }
   }

   void BlockContext::callOnTransaction(const Checksum256& id, const TransactionTrace& trace)
   {
      auto notifyType = trace.error ? NotifyType::rejectTransaction : NotifyType::acceptTransaction;
      auto notifyData =
          db.kvGetRaw(NotifyRow::db, psio::encode(psio::key{}, notifyKey(notifyType)));
      if (!notifyData)
         return;
      auto notifySpan = std::span<const char>{*notifyData};
      if (!psio::validate_pssz<NotifyRow>(notifySpan).ok())
         return;

      auto actions = psio::pssz_view<NotifyRow>(notifySpan).actions().unpack();

      auto oldIsProducing = isProducing;
      auto restore        = psibase::finally{[&] { isProducing = oldIsProducing; }};
      isProducing         = true;

      // A trace without an encoding goes to the callbacks cut: they are
      // told the outcome whatever the trace is (psibase/trace.hpp).
      Action action{.sender  = AccountNumber{},
                    .rawData = packWithTrace(trace, [&](const TransactionTrace& t)
                                             { return std::tuple(id, std::cref(t)); })};

      for (const auto& a : actions)
      {
         if (a.sender != AccountNumber{})
         {
            PSIBASE_LOG(trxLogger, warning) << "Invalid onTransaction callback" << std::endl;
            continue;
         }
         if (!a.rawData.empty())
         {
            PSIBASE_LOG(trxLogger, warning) << "Invalid onTransaction callback" << std::endl;
            continue;
         }
         action.service = a.service;
         action.method  = a.method;
         SignedTransaction  trx;
         TransactionTrace   trace;
         TransactionContext tc{*this, trx, trace, DbMode::callback()};
         auto&              atrace = trace.actionTraces.emplace_back();

         try
         {
            auto session = db.startWrite(writer);
            tc.execNonTrxAction(0, action, atrace);
            session.commit();
            BOOST_LOG_SCOPED_LOGGER_TAG(trxLogger, "Trace", trace);
            PSIBASE_LOG(trxLogger, debug) << "onTransaction succeeded";
         }
         catch (std::exception& e)
         {
            trace.error = e.what();
            BOOST_LOG_SCOPED_LOGGER_TAG(trxLogger, "Trace", trace);
            PSIBASE_LOG(trxLogger, warning) << "onTransaction failed: " << e.what();
         }
      }
   }

   namespace
   {
      struct VerifyTokenData
      {
         bool        success;
         RunMode     mode;
         Action      action;
         Checksum256 context;
         PSIO_REFLECT(VerifyTokenData, success, mode, action, context)
      };
   }  // namespace
   std::optional<Checksum256> BlockContext::claimRunContext(const Checksum256& named, bool madeCall)
   {
      check(current.transactions.empty(),
            "Internal error: a block context used to verify signatures should not have any "
            "transactions applied.");
      if (named == Checksum256{} || !codeOfHash(db, named))
         return std::nullopt;
      if (!proofLimitsId)
      {
         // The row as it is stored; none is the default limits
         std::optional<std::vector<unsigned char>> stored;
         if (auto row =
                 db.kvGetRaw(WasmConfigRow::db,
                             psio::encode(psio::key{}, WasmConfigRow::key(proofWasmConfigTable))))
            stored.emplace(row->begin(), row->end());
         proofLimitsId = sha256(stored);
      }
      return sha256(std::tuple{named, *proofLimitsId, madeCall});
   }

   std::optional<SignedTransaction> BlockContext::callNextTransaction()
   {
      auto notifyType = NotifyType::nextTransaction;
      auto notifyData = systemContext.sharedDatabase.kvGetSubjective(
          *writer, DbId::nativeSubjective, psio::to_key(notifyKey(notifyType)));
      if (!notifyData)
      {
         PSIBASE_LOG(trxLogger, debug) << "nextTransaction not set";
         return {};
      }
      if (!psio::validate_pssz<NotifyRow>(*notifyData).ok())
      {
         PSIBASE_LOG(trxLogger, warning) << "invalid nextTransaction row";
         return {};
      }

      auto actions = psio::pssz_view<NotifyRow>(*notifyData).actions();

      auto oldIsProducing = isProducing;
      auto restore        = psibase::finally{[&] { isProducing = oldIsProducing; }};
      isProducing         = true;

      Action action{.sender = AccountNumber{}, .rawData = psio::to_pssz(std::tuple())};

      for (auto a : actions)
      {
         if (a.sender() != AccountNumber{})
         {
            PSIBASE_LOG(trxLogger, warning) << "Invalid nextTransaction callback" << std::endl;
            continue;
         }
         if (!a.rawData().empty())
         {
            PSIBASE_LOG(trxLogger, warning) << "Invalid nextTransaction callback" << std::endl;
            continue;
         }
         action.service = a.service();
         action.method  = a.method();
         SignedTransaction  trx;
         TransactionTrace   trace;
         TransactionContext tc{*this, trx, trace, DbMode::callback()};
         auto&              atrace = trace.actionTraces.emplace_back();

         try
         {
            auto session = db.startWrite(writer);
            tc.execNonTrxAction(0, action, atrace);
            session.commit();

            std::optional<SignedTransaction> result;
            bool valid =
                psio::validate_pssz<std::optional<SignedTransaction>>(atrace.rawRetval).ok();
            if (valid)
               result = psio::from_pssz<std::optional<SignedTransaction>>(
                   psio::trusted{atrace.rawRetval});
            if (!valid)
            {
               BOOST_LOG_SCOPED_LOGGER_TAG(trxLogger, "Trace", std::move(trace));
               PSIBASE_LOG(trxLogger, warning)
                   << "failed to deserialize result of " << action.service.str()
                   << "::" << action.method.str();
            }
            else
            {
               BOOST_LOG_SCOPED_LOGGER_TAG(trxLogger, "Trace", std::move(trace));
               PSIBASE_LOG(trxLogger, debug) << "nextTransaction succeeded";
               if (result)
                  return result;
            }
         }
         catch (std::exception& e)
         {
            trace.error = e.what();
            BOOST_LOG_SCOPED_LOGGER_TAG(trxLogger, "Trace", trace);
            PSIBASE_LOG(trxLogger, warning) << "nextTransaction failed: " << e.what();
         }
      }
      return {};
   }

   namespace
   {
      // THE TOKEN OF EACH CLAIM, READ OUT OF THE ANSWER OF THE NODE'S
      // `preverifyTransaction` (doc/consensus/claims-build.md, 4.5): an entry
      // is the tokens of the claims it holds, 32 bytes each, and the entries
      // follow each other; an entry that is none, or whose bytes are no whole
      // number of tokens, stands for one claim with no token (zeros). What
      // the answer has past the last claim is not read, and a claim it does
      // not reach has none. (The pre-check of a pushed transaction hands its
      // continuation the tokens of all the claims as one string, and the
      // service answers with it as one entry.) The Rust node's
      // BlockContext::call_preverify reads the same.
      std::vector<Checksum256> tokensOfAnswer(const std::vector<std::optional<RunToken>>& answer,
                                              std::size_t                                 claims)
      {
         std::vector<Checksum256> tokens(claims);
         // The claim the next entry begins at
         std::size_t claim = 0;
         for (const auto& entry : answer)
         {
            if (entry && !entry->empty() && entry->size() % 32 == 0)
            {
               for (std::size_t at = 0; at < entry->size(); at += 32, ++claim)
                  if (claim < tokens.size())
                     std::copy_n(entry->begin() + at, 32, tokens[claim].begin());
            }
            else
               ++claim;
         }
         return tokens;
      }
   }  // namespace

   std::vector<Checksum256> BlockContext::callPreverify(const SignedTransaction& trx)
   {
      std::vector<Checksum256> tokens(trx.proofs.size());
      auto                     notifyType = NotifyType::preverifyTransaction;
      auto                     notifyData = systemContext.sharedDatabase.kvGetSubjective(
          *writer, DbId::nativeSubjective, psio::to_key(notifyKey(notifyType)));
      if (!notifyData)
         return tokens;
      if (!psio::validate_pssz<NotifyRow>(*notifyData).ok())
         return tokens;

      auto actions = psio::pssz_view<NotifyRow>(*notifyData).actions();

      auto oldIsProducing = isProducing;
      auto restore        = psibase::finally{[&] { isProducing = oldIsProducing; }};
      isProducing         = true;

      Action action{.sender = AccountNumber{}, .rawData = psio::to_pssz(std::tie(trx))};

      for (auto a : actions)
      {
         if (a.sender() != AccountNumber{})
         {
            PSIBASE_LOG(trxLogger, warning) << "Invalid preverifyTransaction callback" << std::endl;
            continue;
         }
         if (!a.rawData().empty())
         {
            PSIBASE_LOG(trxLogger, warning) << "Invalid preverifyTransaction callback" << std::endl;
            continue;
         }
         action.service = a.service();
         action.method  = a.method();
         SignedTransaction  trx;
         TransactionTrace   trace;
         TransactionContext tc{*this, trx, trace, DbMode::callback()};
         auto&              atrace = trace.actionTraces.emplace_back();

         try
         {
            auto session = db.startWrite(writer);
            tc.execNonTrxAction(0, action, atrace);
            session.commit();

            using Result = std::optional<std::vector<std::optional<RunToken>>>;
            Result result;
            bool   valid = psio::validate_pssz<Result>(atrace.rawRetval).ok();
            if (valid)
               result = psio::from_pssz<Result>(psio::trusted{atrace.rawRetval});
            if (!valid)
            {
               BOOST_LOG_SCOPED_LOGGER_TAG(trxLogger, "Trace", std::move(trace));
               PSIBASE_LOG(trxLogger, warning)
                   << "failed to deserialize result of " << action.service.str()
                   << "::" << action.method.str();
            }
            else
            {
               BOOST_LOG_SCOPED_LOGGER_TAG(trxLogger, "Trace", std::move(trace));
               PSIBASE_LOG(trxLogger, debug) << "preverifyTransaction succeeded";
               if (result)
               {
                  tokens = tokensOfAnswer(*result, tokens.size());
                  break;
               }
            }
         }
         catch (std::exception& e)
         {
            trace.error = e.what();
            BOOST_LOG_SCOPED_LOGGER_TAG(trxLogger, "Trace", trace);
            PSIBASE_LOG(trxLogger, warning) << "preverifyTransaction failed: " << e.what();
         }
      }

      return tokens;
   }

   // What a speculative run cost this node in compiles it started: the time
   // the project owner decided is to be charged, node-locally, to whoever
   // submitted the transaction (gofractally/psibase#2256). It is charged to
   // the usage record of this context, which callRun set to the identity
   // that posted the run (gofractally/psibase#2270).
   void BlockContext::reportSpeculativeCompile(std::uint64_t run, std::chrono::nanoseconds time)
   {
      if (time <= std::chrono::nanoseconds(0))
         return;
      if (usage)
         usage->add(UsageField::compileNs, time);
      PSIBASE_LOG(trxLogger, debug)
          << "Speculative run " << run << " waited "
          << std::chrono::duration_cast<std::chrono::microseconds>(time).count()
          << " us for service compiles, charged to "
          << (usage ? to_string(usage->identity) : std::string("nobody (no usage meter)"));
      if (speculativeCompileHook)
         speculativeCompileHook(run, time);
   }

   // THE CHECK A `verifyTransaction` ROW ASKS FOR, for whoever runs such a
   // row: the node's queue (callRun) and the tester, which runs a posted
   // row by its mode (programs/psitest). It is the check of the door of a
   // block, by the same function (checkProofs), made on the head:
   // everything that check asks before any run, then the claims in their
   // order, the first that fails ending it. The words of a refusal are
   // the check's. The Rust node's check_pushed and pre_check_proofs: A
   // NODE'S OWN PRE-CHECK IS HELD TO THE BUDGET THE TRANSACTION STATES
   // (doc/consensus/claims-build.md, 4.5), each claim given what the runs
   // before it left and one more. So a transaction with more claims than
   // the gas it states pays setups for is refused with nothing run, no
   // claim is run after one that failed, and the runs together use
   // `R + 1` units at most.
   //
   // It decides no block: what it refuses, this node does not queue or
   // send on. It is handed no token and takes none, so every claim it
   // comes to is run.
   //
   // `pushed`: the packed SignedTransaction, read by the serialization
   // library's checked reader. `limit`: the time limit of each claim's
   // run, if there is one. `withTokens`: the token of each run is made
   // (the one the door of a block takes the run by, runClaim).
   //
   // `trace` gets the actions of the claims that were run, in their
   // order, and where the transaction was refused the refusal's words. A
   // refused transaction has no token.
   BlockContext::PushedChecked BlockContext::checkPushed(std::span<const char>             packed,
                                                         std::optional<RunClock::duration> limit,
                                                         bool              withTokens,
                                                         TransactionTrace& trace)
   {
      PushedChecked made;
      try
      {
         if (auto read = psio::validate_pssz<SignedTransaction>(packed); !read.ok())
            throw std::runtime_error("invalid transaction: " + std::string(read.error().what));
         const auto pushed = psio::from_pssz<SignedTransaction>(psio::trusted{packed});
         checkProofs(pushed, trace, limit, nullptr, {}, &made, withTokens);
      }
      catch (std::exception& e)
      {
         // (a refusal of the check is in the trace already)
         if (!trace.error)
            failTrace(trace, e.what());
         // The tokens are of the transaction: a refused one has none.
         made.tokens.clear();
      }
      return made;
   }

   bool BlockContext::callRun(psio::pssz_view<RunRow> row,
                              std::optional<std::chrono::microseconds> proofTimeout)
   {
      auto action = row.action().unpack();

      DbMode mode = DbMode::rpc();
      switch (row.mode().unpack())
      {
         case RunMode::verify:
            mode = DbMode::verify();
            break;
         case RunMode::speculative:
            mode = DbMode::transaction();
            break;
         case RunMode::rpc:
            mode = DbMode::rpc();
            break;
         case RunMode::verifyTransaction:
            // (the row's action is not run: it holds the transaction,
            // checkPushed below)
            mode = DbMode::verify();
            break;
         default:
            PSIBASE_LOG(trxLogger, warning) << "Wrong run mode should be caught earlier";
            break;
      }
      // Usage metering: the run, and its continuation, are charged to the
      // identity that posted the run; whatever they post in turn inherits it.
      const auto runMode = row.mode().unpack();
      if (auto meter = systemContext.usage.get(); meter && meter->enabled())
      {
         usage = meter->runOrigin(row.id());
         meter->enforceQuota(usage);
         if (runMode == RunMode::speculative)
            usage->add(UsageField::trxPushed, 1);
         else if (runMode == RunMode::verify)
            usage->add(UsageField::verifyRuns, 1);
      }

      SignedTransaction trx;
      TransactionTrace  trace;
      // The tokens of the claims' runs, where the row is of the mode
      // verifyTransaction
      std::optional<std::vector<unsigned char>> claimTokens;
      // Whether the run of a row in the mode `verify` made a call
      // (TransactionContext::verifyMadeCall): its token says so
      bool verifyMadeCall = false;
      if (runMode == RunMode::verifyTransaction)
      {
         // A ROW OF THE MODE `verifyTransaction`: THE NODE'S OWN PRE-CHECK
         // OF ALL THE CLAIMS OF THE PUSHED TRANSACTION THE ROW HOLDS
         // (doc/consensus/claims-build.md, 4.5; the Rust node's
         // check_transaction and pre_check_proofs). The row's action is
         // not run: its data is the packed SignedTransaction, and the
         // node itself asks what the door of a block asks (verifyProof),
         // on the head this context reads: the claims in their order,
         // the first that fails ending the check. The service that posts
         // the row hands the node the transaction and has no part in the
         // rule.
         //
         // HELD TO THE BUDGET THE TRANSACTION STATES (checkPushed).
         //
         // The row's time limit (the node's proof timeout if it has one)
         // is of each claim's run.
         //
         // WHAT THE CONTINUATION IS GIVEN. The trace: the actions of the
         // claims that were run, in their order, and where the
         // transaction was refused the refusal's words. The token: the
         // tokens of the claims' runs, 32 bytes each in the order of the
         // claims, each standing for its claim's run where the
         // transaction is checked for a block (verifyProof); no byte
         // where the transaction was refused.
         PushedChecked made;
         try
         {
            auto session = db.startWrite(writer);
            auto maxTime = saturatingCast<RunClock::duration>(row.maxTime().unpack());
            if (proofTimeout)
               maxTime = saturatingCast<RunClock::duration>(*proofTimeout);
            made = checkPushed(action.rawData, std::max(maxTime, RunClock::duration::zero()), true,
                               trace);
         }
         catch (std::exception& e)
         {
            failTrace(trace, e.what());
         }
         if (trace.actionTraces.empty())
            trace.actionTraces.emplace_back();
         BOOST_LOG_SCOPED_LOGGER_TAG(trxLogger, "Trace", trace);
         PSIBASE_LOG(trxLogger, debug)
             << "async check of a pushed transaction "
             << (trace.error ? "failed: " + *trace.error : std::string{"succeeded"});
         if (usage)
         {
            usage->add(UsageField::verifyRuns, made.runs);
            usage->add(UsageField::verifyNs, made.time);
         }
         claimTokens = std::move(made.tokens);
      }
      else
      {
         TransactionContext tc{*this, trx, trace, mode};
         auto&              atrace = trace.actionTraces.emplace_back();
         // (read where this block ends, however the run ended)
         auto madeCall = psibase::finally{[&] { verifyMadeCall = tc.verifyMadeCall; }};

         try
         {
            auto session = db.startWrite(writer);
            auto maxTime = saturatingCast<RunClock::duration>(row.maxTime().unpack());
            if (row.mode() == RunMode::verify && proofTimeout)
               maxTime = saturatingCast<RunClock::duration>(*proofTimeout);
            tc.setWatchdog(std::max(maxTime, RunClock::duration::zero()));
            if (row.mode() == RunMode::speculative)
            {
               // The limit measures the transaction's own execution: compiling
               // what it needs is outside it (BillingPause), bounded on its own
               // (WasmCache::speculativeCompileWait).
               tc.speculativeRun = true;
               // A trial run decides no block and has no check of the
               // transaction's proofs in hand: the one rule that asks for
               // it (a put that changes the claim gas pair, G6) is asked
               // where the transaction is applied.
               tc.proofs.kind = ProofsOf::notJudged;
               db.checkoutEmptySubjective();
               auto _ =
                   psibase::finally{[&]
                                    {
                                       db.abortSubjective();
                                       reportSpeculativeCompile(row.id(), tc.startedCompileTime);
                                    }};
               tc.execNonTrxAction(0, action, atrace);
            }
            else
            {
               tc.execNonTrxAction(0, action, atrace);
            }
            BOOST_LOG_SCOPED_LOGGER_TAG(trxLogger, "Trace", trace);
            PSIBASE_LOG(trxLogger, debug)
                << "async " << action.service.str() << "::" << action.method.str() << " succeeded";
         }
         catch (std::exception& e)
         {
            // The context outlives this handler (its time is read below), so
            // its destructor has not said whose failure this is
            if (tc.serviceAbort)
               trace.cause = 0;
            failTrace(trace, e.what());
            BOOST_LOG_SCOPED_LOGGER_TAG(trxLogger, "Trace", trace);
            PSIBASE_LOG(trxLogger, debug) << "async " << action.service.str()
                                          << "::" << action.method.str() << " failed: " << e.what();
         }

         if (usage)
         {
            // The time the action ran, compiles excluded (they are charged in
            // reportSpeculativeCompile).
            auto time = tc.getBillableTime();
            if (runMode == RunMode::speculative)
            {
               usage->add(trace.error ? UsageField::trialFailed : UsageField::trialOk, 1);
               usage->add(UsageField::trialNs, time);
            }
            else if (runMode == RunMode::verify)
               usage->add(UsageField::verifyNs, time);
            else
               usage->add(UsageField::callbackNs, time);
         }
      }

      // The continuation is what tells the service that posted the run how
      // it ended, and what takes the row out of the queue. If it fails the
      // row would be met again when the queue comes round and the action
      // run again, for as long as the row is there: for a transaction's
      // trial run, until the transaction expires, with nobody told why
      // (gofractally/psibase#2409). So a continuation is given a second
      // chance with the outcome alone (the token is of the outcome; a
      // trace it could not take is cut), and if it fails again the node
      // removes the row itself: nothing is remembered, and whoever posted
      // the run finds no row (x-run's cancel takes that as cancelled).
      auto continuation = [&](const TransactionTrace& result) -> std::optional<std::string>
      {
         TransactionTrace trace;
         try
         {
            auto session = db.startWrite(writer);
            // The token: of the outcome, the mode and the action; of a
            // pushed transaction's check, the tokens of its claims' runs.
            // Of a row in the mode `verify`, also of what the run of a
            // claim's code hangs on in this state (claimRunContext; an
            // action that names no code, and code this state does not
            // hold: zeros, and the run failed)
            Checksum256 context{};
            if (row.mode() == RunMode::verify)
               if (const auto named = codeNamed(action))
                  context = claimRunContext(named.codeHash, verifyMadeCall).value_or(Checksum256{});
            const auto ofRun = sha256(VerifyTokenData{!result.error, row.mode(), action, context});
            auto       token =
                claimTokens ? *claimTokens : std::vector<unsigned char>{ofRun.begin(), ofRun.end()};
            // Run the continuation
            Action action{
                .sender  = {},
                .service = row.continuation().service(),
                .method  = row.continuation().method(),
                // The continuation is told the outcome whatever the trace
                // is: one that has no encoding is cut.
                .rawData = packWithTrace(
                    result, [&](const TransactionTrace& t)
                    {
                       return std::tuple(row.id(), std::cref(t),
                                         std::optional{std::span(token.data(), token.size())});
                    })};
            TransactionContext tc{*this, trx, trace, DbMode::rpc()};
            auto&              atrace = trace.actionTraces.emplace_back();
            auto chargeContinuation = psibase::finally{
                [&]
                {
                   if (usage)
                      usage->add(UsageField::callbackNs, tc.getBillableTime());
                }};
            tc.execNonTrxAction(0, action, atrace);
            BOOST_LOG_SCOPED_LOGGER_TAG(trxLogger, "Trace", trace);
            PSIBASE_LOG(trxLogger, debug) << "async continuation " << action.service.str()
                                          << "::" << action.method.str() << " succeeded";
            return std::nullopt;
         }
         catch (std::exception& e)
         {
            failTrace(trace, e.what());
            BOOST_LOG_SCOPED_LOGGER_TAG(trxLogger, "Trace", trace);
            PSIBASE_LOG(trxLogger, warning)
                << "async continuation " << row.continuation().service().unpack().str()
                << "::" << row.continuation().method().unpack().str() << " failed: " << e.what();
            return std::string{e.what()};
         }
      };
      auto failed = continuation(trace);
      if (!failed)
         return true;
      failed = continuation(cutTrace(trace, "was refused by the continuation of its run (" + *failed + ")"));
      if (!failed)
         return true;
      PSIBASE_LOG(trxLogger, error)
          << "async continuation " << row.continuation().service().unpack().str()
          << "::" << row.continuation().method().unpack().str() << " of run "
          << std::uint64_t{row.id()} << " failed with the outcome alone: the run is removed";
      try
      {
         systemContext.sharedDatabase.kvRemoveSubjective(
             *writer, RunRow::db, psio::encode(psio::key{}, runKey(row.id())));
      }
      catch (std::exception& e)
      {
         PSIBASE_LOG(trxLogger, error) << "run " << std::uint64_t{row.id()}
                                       << " could not be removed: " << e.what();
      }
      return false;
   }

   void BlockContext::callTimer(psio::pssz_view<TimerRow> row)
   {
      SignedTransaction trx;
      TransactionTrace  trace;
      try
      {
         auto               session = db.startWrite(writer);
         psibase::Action    action{.service = row.service(),
                                   .method  = row.method(),
                                   .rawData = psio::to_pssz(std::tuple())};
         TransactionContext tc{*this, trx, trace, DbMode::rpc()};
         auto&              atrace = trace.actionTraces.emplace_back();
         tc.execNonTrxAction(0, action, atrace);
         BOOST_LOG_SCOPED_LOGGER_TAG(trxLogger, "Trace", trace);
         PSIBASE_LOG(trxLogger, debug) << "timer callback " << action.service.str()
                                       << "::" << action.method.str() << " succeeded";
      }
      catch (std::exception& e)
      {
         failTrace(trace, e.what());
         BOOST_LOG_SCOPED_LOGGER_TAG(trxLogger, "Trace", trace);
         PSIBASE_LOG(trxLogger, warning)
             << "timer callback " << row.service().unpack().str()
             << "::" << row.method().unpack().str() << " failed: " << e.what();
      }
   }

   // A transaction that was applied joins the block: an entry in each
   // section, and both hashes are fed (block-sections.md, section 2)
   void BlockContext::addToBlock(SignedTransaction&& trx)
   {
      check(!!trx.subjectiveData, "Missing subjective data");
      hashes.push(trx);
      current.transactions.push_back(std::move(trx.transaction));
      current.subjectiveData.push_back(std::move(*trx.subjectiveData));
      if (!current.proofs)
         current.proofs.emplace();
      current.proofs->push_back(std::move(trx.proofs));
   }

   // May start joint consensus if the set of services changed. (A consensus
   // is pending here in the genesis block alone: writeRevision.)
   void updateAuthServices(Database&   db,
                           StatusRow&  status,
                           Block&      current,
                           const auto& modifiedAuthAccounts,
                           const auto& removedCode)
   {
      auto& currentAuthServices = status.consensus.next ? status.consensus.next->consensus.services
                                                        : status.consensus.current.services;

      std::vector<BlockHeaderAuthAccount> modifiedAuthServices;
      std::vector<BlockHeaderCode>        authCode;
      // Used for set-union of modified and current accounts
      auto currentIter = currentAuthServices.begin();
      auto currentEnd  = currentAuthServices.end();
      // Tracking of CodeByHashRows
      auto origCodeKeys    = getCodeKeys(currentAuthServices);
      auto visitedCodeKeys = std::map<CodeByHashKeyType, bool>{};
      auto hasCode         = [&](const BlockHeaderAuthAccount& account, bool existing = true)
      {
         auto key             = codeByHashKey(account.codeHash, account.vmType, account.vmVersion);
         auto [pos, inserted] = visitedCodeKeys.insert({key, false});
         if (inserted)
         {
            existing = existing || std::ranges::binary_search(origCodeKeys, key);
            if (existing && removedCode.find(key) == removedCode.end())
            {
               pos->second = true;
            }
            if (!pos->second)
            {
               if (auto code = db.kvGet<CodeByHashRow>(CodeByHashRow::db, key))
               {
                  if (!existing)
                  {
                     authCode.push_back({.vmType    = code->vmType,
                                         .vmVersion = code->vmVersion,
                                         .code      = std::move(code->code)});
                  }
                  pos->second = true;
               }
            }
         }
         return pos->second;
      };
      for (const auto& account : modifiedAuthAccounts)
      {
         // Copy elements of currentAuthServices that were not touched
         const BlockHeaderAuthAccount* existing = nullptr;
         while (currentIter != currentEnd)
         {
            if (currentIter->codeNum < account)
            {
               if (hasCode(*currentIter))
                  modifiedAuthServices.push_back(*currentIter);
               ++currentIter;
            }
            else
            {
               if (currentIter->codeNum == account)
               {
                  existing = &*currentIter;
                  ++currentIter;
               }
               break;
            }
         }
         // look up the account
         if (auto row = db.kvGet<CodeRow>(CodeRow::db, codeKey(account)))
         {
            if (row->flags & CodeRow::isVerify)
            {
               BlockHeaderAuthAccount item{.codeNum   = row->codeNum,
                                           .codeHash  = row->codeHash,
                                           .vmType    = row->vmType,
                                           .vmVersion = row->vmVersion};
               if (hasCode(item, existing && *existing == item))
                  modifiedAuthServices.push_back(item);
            }
         }
      }
      // Copy any trailing elements
      std::copy_if(currentIter, currentEnd, std::back_inserter(modifiedAuthServices), hasCode);

      auto& oldWasmConfig =
          (status.consensus.next ? status.consensus.next->consensus : status.consensus.current)
              .wasmConfig;
      // (a chain that wrote no limits for proofs has the default of
      // their table, and its headers say that default: wasmConfigOf)
      auto proofWasmConfig = wasmConfigOf(db, proofWasmConfigTable);
      auto newWasmConfig =
          BlockHeaderWasmConfig{.numExecutionMemories = proofWasmConfig.numExecutionMemories,
                                .vmOptions            = proofWasmConfig.vmOptions};

      // Check for changes and update the consensus field
      if (modifiedAuthServices != currentAuthServices || oldWasmConfig != newWasmConfig)
      {
         current.header.authCode = std::move(authCode);
         if (!status.consensus.next)
            status.consensus.next =
                PendingConsensus{{status.consensus.current.data, std::move(modifiedAuthServices),
                                  std::move(newWasmConfig),
                                  status.consensus.current.aggregateFinality},
                                 status.current.blockNum};
         else
         {
            status.consensus.next->consensus.services   = std::move(modifiedAuthServices);
            status.consensus.next->consensus.wasmConfig = newWasmConfig;
            status.consensus.next->blockNum             = status.current.blockNum;
         }
      }
   }

   std::pair<ConstRevisionPtr, Checksum256> BlockContext::writeRevision(
       const Prover&           prover,
       const Claim&            claim,
       const ConstRevisionPtr& prevAuthServices)
   {
      checkActive();
      check(!needGenesisAction, "missing genesis action in block");
      active = false;

      // The join (the Rust node's INDEX-THREADS.md, "The join"): before
      // anything of the header is decided the block's index requests are
      // run, those of each index thread in the order of their numbers,
      // on the state the block is built on. Here that is done now, on
      // this thread (the document's `inline`, which it holds to the same
      // blocks as index threads of their own). From each thread: the tree
      // of its events database, its write log, and thread 1's root.
      //
      // A thread works in a block that has a request for it; thread 1
      // also in every block of a chain that names a root service (the end
      // of the block); and any thread whose table of failed events has
      // rows to remove (read here, from the state of the block before:
      // nothing of this block has written an events database).
      std::array<ConstRevisionPtr, numIndexThreads> indexRevisions;
      // The header's event root on a chain that names a root service: the
      // last root the service reported in the block, zeros if none
      std::optional<Checksum256> joinedRoot;
      // (the index work is done for a block of the chain, one that may
      // become the head: keepUiEvents, as the Rust node's keep_ui_events)
      auto* partition =
          keepUiEvents && !isReadOnly ? systemContext.indexPartition.get() : nullptr;
      if (partition)
      {
         IndexBlock shared{.blockNum    = current.header.blockNum,
                           .time        = current.header.time,
                           .producing   = isProducing,
                           .base        = db.getBaseRevision(),
                           .rootService = indexRootService};
         if (!isProducing)
            shared.failed.load(indexRecordFailed);
         std::optional<Checksum256> root;
         for (std::uint32_t thread = 1; thread < numIndexThreads; ++thread)
         {
            const bool works = !indexRequests[thread].empty() ||
                               (thread == cannotFailIndexThread && indexRootService) ||
                               hasErasedIndexEvents(db, thread, current.header.time);
            if (!works)
               continue;
            auto result = partition->runRequests(thread, shared, indexRequests[thread]);
            // The block is not valid on this node: its record and what
            // happened here differ, or the thread could not run
            if (result.invalid)
               throw std::runtime_error(*result.invalid);
            if (thread == cannotFailIndexThread)
               root = result.root;
            indexRevisions[thread] = std::move(result.revision);
            // The threads' writes to events1 to events3 enter the block's
            // write log here: after the join, before the delta is closed
            // (doc/consensus/state-deltas.md, section 14).
            db.appendWritten(std::move(result.log));
         }
         if (indexRootService)
            joinedRoot = root.value_or(Checksum256{});
         // The record of failed events is a section of the block
         // (Block::failedEvents; doc/consensus/header-v2.md, section 10),
         // written here by the node that produces the block and covered
         // by the transaction tree. Present exactly when an index request
         // of the block failed.
         if (isProducing)
         {
            current.failedEvents.reset();
            if (indexEventCount != 0)
               current.failedEvents = packIndexRecord(
                   IndexRecord{indexEventCount, shared.failed.words(indexEventCount)});
         }
      }
      else if (isProducing)
         current.failedEvents.reset();
      // A node that follows holds the block's record to the block's index
      // requests: its count is their number. (The threads refuse a failure
      // the record does not mark; without a record, that the block has
      // none.)
      if (!isProducing)
         check(indexRecordCount ? *indexRecordCount == indexEventCount : !current.failedEvents,
               "the block's record of failed events does not match its index requests");

      auto status = db.kvGet<StatusRow>(StatusRow::db, statusKey());
      check(status.has_value(), "missing status record");

      // A change of consensus changes one thing (doc/consensus/header-v2.md,
      // L5): with a change pending, or with a change of the producers asked
      // for in this block, the verify services of the state are not
      // announced. The first block after the change has ended announces
      // them (noteAllAuthServices). The genesis block sets both.
      if (isGenesisBlock || !status->consensus.next)
         updateAuthServices(db, *status, current, modifiedAuthAccounts, removedCode);

      if (status->consensus.next && status->consensus.next->blockNum == status->current.blockNum)
      {
         auto& nextConsensus = status->consensus.next->consensus;
         auto& prods = std::visit([](auto& c) -> auto& { return c.producers; }, nextConsensus.data);
         // Special case: If no producers are specified, use the producers of the current block
         if (prods.empty())
         {
            prods.push_back({current.header.producer, Claim{}});
         }
         if (!isGenesisBlock)
            checkConsensusChange(status->consensus.current, nextConsensus);

         status->current.newConsensus = current.header.newConsensus = nextConsensus;
      }

      if (singleProducer(*status, current.header.producer))
      {
         // If singleProducer is true here, then it must have been true at the start of
         // the block as well, unless an existing newConsensus was modified, which is
         // not permitted.
         check(current.header.commitNum == current.header.blockNum - 1,
               "Forbidden consensus update");
         status->current.commitNum = current.header.commitNum = current.header.blockNum;
      }

      if (status->consensus.next && status->consensus.next->blockNum <= current.header.commitNum)
      {
         ConsensusChangeRow changeRow{status->consensus.next->blockNum, current.header.commitNum,
                                      current.header.blockNum};
         systemContext.sharedDatabase.kvPutSubjective(*writer, ConsensusChangeRow::db,
                                                      psio::to_key(changeRow.key()),
                                                      psio::to_pssz(changeRow));
      }

      if (status->consensus.next)
      {
         if (prevAuthServices)
         {
            db.setPrevAuthServices(prevAuthServices);
         }
         else if (!status->consensus.current.services.empty() && !db.getPrevAuthServices())
         {
            assert(status->consensus.next->blockNum == current.header.blockNum);
            // What the previous block's light tree holds for its newest
            // consensus, which had no successor yet: these producers'.
            db.setPrevAuthServices(db.getBaseAuthServices());
         }
      }
      else
      {
         check(!db.getPrevAuthServices(),
               "prevAuthServices should not be set outside joint consensus");
      }

      status->current.consensusState = current.header.consensusState = sha256(status->consensus);
      // The proofs section, if the block has it, gives proofHash; a block
      // that came without it keeps the member it came with, and its id
      // then says whether that was the producer's.
      if (receivedBody)
      {
         // Whoever ran its transactions ran exactly these sections
         if (current.proofs)
            current.proofHash = Block::proofHashOf(*current.proofs);
         status->current.trxHash = current.header.trxHash =
             BlockHashes::trxHashOf(current.executionRoot(), current.proofHash);
      }
      else
      {
         if (!current.proofs)
            current.proofs.emplace();
         current.proofHash = hashes.proofHash();
         // The record of failed events comes after the last transaction,
         // and only here is it known: the index threads have finished the
         // block (header-v2.md, M1 and M3). The commits to delta sets
         // come after it. A block with neither feeds nothing more.
         auto withSections = hashes;
         if (current.failedEvents)
            withSections.pushFailedEvents(*current.failedEvents);
         if (current.deltaCommits)
            withSections.pushDeltaCommits(psio::to_pssz(*current.deltaCommits));
         status->current.trxHash = current.header.trxHash = withSections.trxHash();
      }
      current.header.eventMerkleRoot = status->current.eventMerkleRoot;
      // On a chain that names a root service the header's event root is
      // the last root that service reported in this block, read after the
      // join; zeros when it reported none. On a chain without one the
      // root is the status row's, as before.
      if (joinedRoot)
         status->current.eventMerkleRoot = current.header.eventMerkleRoot = *joinedRoot;

      // The deployment tree is brought up to date once in a block, here:
      // the block's transactions have run and its id is not made yet
      // (doc/consensus/deployment-directory.md, section 6). Its rows are
      // rows of this block, in its state and its delta. The root a
      // received block came with is never copied: this node makes the
      // root from its own state, and the id from the header with it.
      current.header.deploymentRoot =
          deployment::finish(db, deploymentPrevious, db.takeDeploymentCandidates());
      status->current.deploymentRoot = current.header.deploymentRoot;

      status->head = current;  // Also calculates blockId
      // authCode can be loaded from the database. We don't need an
      // extra copy in the status table.
      status->head->header.authCode.reset();
      if (isGenesisBlock)
      {
         status->chainId = status->head->blockId;
         // (the genesis block's services write the row unchecked)
         check(status->isDebug() == genesisDebug.value_or(false),
               "the status row's debug is not the genesis record's");
      }

      // These values will be replaced at the start of the next block.
      // Changing the these here gives services running in RPC mode
      // the illusion that they're running during the production of a new
      // block. This helps to give them a consistent view between production
      // and RPC modes.
      status->current.previous = status->head->blockId;
      status->current.blockNum = status->head->header.blockNum + 1;
      status->current.time     = secondAfter(status->head->header.time);

      db.kvPut(StatusRow::db, status->key(), *status);

      // The record of recent blocks (doc/consensus/claims-build.md, 2.2):
      // the new head's id in each slot its number writes. A transaction of
      // a later block names it by its slot (Tapos::refBlockIndex).
      {
         const auto slots = recentBlockSlots(status->head->header.blockNum);
         auto       put   = [&](std::uint8_t slot)
         {
            const RecentBlockRow row{slot, status->head->blockId};
            db.kvPut(RecentBlockRow::db, row.key(), row);
         };
         put(slots.recent);
         if (slots.old)
            put(*slots.old);
      }

      if (!storedRow)
         storedRow = std::make_shared<const std::vector<char>>(toStored(current));
      db.kvPutRaw(DbId::blockLog, psio::encode(psio::key{}, current.header.blockNum), *storedRow);
      db.kvPut(DbId::blockProof, current.header.blockNum,
               prover.prove(BlockSignatureInfo(*status->head), claim));

      callOnBlock();

      // The trees the index work built become the block's. Only now:
      // everything the block ran, its onBlock callbacks included, read
      // the events databases as the block before left them.
      for (std::uint32_t thread = 1; thread < numIndexThreads; ++thread)
         if (indexRevisions[thread])
            db.adoptEvents(thread, indexRevisions[thread]);

      // The block waits for its history index (the back-pressure) and
      // stores the tree the indexer built beside the state. What this
      // thread wrote to that database itself goes on top of it.
      if (indexing)
      {
         // What the block emitted outside a transaction is published
         // first: the indexer has the block when it has read to there
         if (uiEvents && streamTo)
            streamTo->indexEnd(*uiEvents);
         auto index = systemContext.eventIndexer->finish(std::exchange(indexing, 0));
         if (index)
            db.adoptRoot(DbId::writeOnly, index);
      }

      if (makeDelta)
         makeStateDelta();

      // What names the block's delta is written with the block's entry
      // (doc/consensus/state-deltas.md, section 6). The delta is made on
      // this thread, so it is there for a block this node produced as
      // well: the node never has an entry of a block it ran without it.
      return {session.writeRevision(status->head->blockId,
                                    makeDelta ? std::optional{deltaRef} : std::nullopt),
              status->head->blockId};
   }

   // The block's state delta: for every key the block wrote in a database
   // a delta covers (`native`, `service`, and the index threads' `events1`
   // to `events3`, whose records were appended to this session's log
   // after the join) and did not undo, the row as the block before left
   // it and as it is now (doc/consensus/state-deltas.md, sections 2, 3
   // and 14).
   void BlockContext::makeStateDelta()
   {
      auto written = db.takeWritten();
      // (the log holds writes to covered databases only)
      auto number = [](DbId id) { return *state_delta::numberOf(id); };
      std::ranges::sort(written, [&](const auto& a, const auto& b)
                        {
                           if (number(a.first) != number(b.first))
                              return number(a.first) < number(b.first);
                           return std::ranges::lexicographical_compare(
                               a.second, b.second,
                               [](char x, char y)
                               { return static_cast<unsigned char>(x) < static_cast<unsigned char>(y); });
                        });
      written.erase(std::unique(written.begin(), written.end()), written.end());

      Database before{systemContext.sharedDatabase, db.getBaseRevision()};
      auto     reading = before.startRead();
      auto     bytes   = [](std::span<const char> s)
      { return state_delta::Bytes(s.begin(), s.end()); };
      std::vector<state_delta::Change> changes;
      changes.reserve(written.size());
      for (const auto& [id, key] : written)
      {
         state_delta::Change change{.database = number(id), .key = bytes(key)};
         if (auto row = before.kvGetRaw(id, key))
            change.before = bytes(*row);
         if (auto row = db.kvGetRaw(id, key))
            change.after = bytes(*row);
         changes.push_back(std::move(change));
      }
      delta         = state_delta::blockDelta(current.header.blockNum, changes);
      auto ref      = state_delta::fileId(delta).ref;
      deltaRef.id   = ref.id;
      deltaRef.size = ref.size;
   }

   namespace
   {
      // The id of the block a transaction names: the row of the record of
      // recent blocks at the slot `tapos.refBlockIndex`, read from the
      // state the check runs on. No row there: the transaction names no
      // block of this chain (B0).
      Checksum256 namedBlockOf(Database& db, std::uint8_t slot)
      {
         auto row = db.kvGet<RecentBlockRow>(RecentBlockRow::db, recentBlockKey(slot));
         if (!row)
            throw std::runtime_error(std::string{namesNoBlock});
         return row->blockId;
      }
   }  // namespace

   Checksum256 BlockContext::signedHashOf(const SignedTransaction& trx, const Checksum256& id)
   {
      return signedHash(namedBlockOf(db, trx.transaction->tapos().refBlockIndex()), id);
   }

   BlockContext::BeforeRuns BlockContext::beforeRuns(std::span<const char>      transaction,
                                                     const Checksum256&         id,
                                                     std::optional<std::size_t> proofs)
   {
      checkActive();
      // The checked reader, here and nowhere before: bytes it refuses are
      // no transaction, and nothing else is asked of them at any door.
      if (auto read = psio::validate_pssz<Transaction>(transaction); !read.ok())
         throw std::runtime_error("invalid transaction: " + std::string(read.error().what));
      const auto          body    = psio::pssz_view<Transaction>{transaction};
      const std::uint16_t budget  = body.tapos().claimBudget();
      const std::size_t   claims  = body.claims().size();
      auto                refused = [](claim_gas::Refusal refusal)
      { fail(Cause::gas, claim_gas::to_string(refusal)); };
      // B1, and nothing more of a transaction with no claim and no proof:
      // it states the budget 0, under whatever pair (the library's
      // runLimit for no claim, which looks at no pair). The block it
      // names is not looked up: no key signed it for a block, and the
      // transactions of a chain's first block name none that is held.
      if (claims == 0 && (!proofs || *proofs == 0))
      {
         if (auto outcome = claim_gas::runLimit(claim_gas::defaultPair, budget, 0); !outcome)
            refused(*outcome.refusal);
         return {};
      }
      // B0
      const auto named = namedBlockOf(db, body.tapos().refBlockIndex());
      // B0a
      check(!proofs || *proofs == claims, "proofs and claims must have same size");
      // The pair the transaction is held to: the one in force at the
      // block it names, whose number is the first 4 bytes of its id.
      const std::uint32_t namedNum = (std::uint32_t{named[0]} << 24) |
                                     (std::uint32_t{named[1]} << 16) |
                                     (std::uint32_t{named[2]} << 8) | std::uint32_t{named[3]};
      const auto          pair     = claim_gas::inForce(claimGasRecord(db), namedNum);
      // B2
      const auto limit = claim_gas::runLimit(pair, budget, claims);
      if (!limit)
         refused(*limit.refusal);
      // B2a to B2d, of the limits a claim's code is run under: what
      // loading the first such code would ask first (the stack setting),
      // what the run of a claim asks where it counts that code (room for
      // it), the first thing admission asks where the code is loaded
      // (its first stage, which reads no byte of a module), and what the
      // run of every claim comes to where its entry is entered (the
      // stack the entry costs at the least). One row and constants: asked
      // here, before any code of a claim is looked for.
      const auto limits = wasmConfigOf(db, proofWasmConfigTable);
      checkStackSetting(limits.vmOptions);
      checkRoomForClaimedCode(limits);
      checkLimitsAdmitCodeByHash(limits.vmOptions);
      checkStackEntersClaimedCode(limits.vmOptions);
      return {.noClaim    = false,
              .signedHash = signedHash(named, id),
              .pair       = pair,
              .budget     = budget,
              .limit      = limit.gas};
   }

   BlockContext::ProofsChecked BlockContext::verifyProofs(
       const SignedTransaction&          trx,
       TransactionTrace&                 trace,
       std::optional<RunClock::duration> watchdogLimit,
       BlockContext*                     errorContext,
       const TokensQuestion&             tokens)
   {
      return checkProofs(trx, trace, watchdogLimit, errorContext, tokens, nullptr, false);
   }

   BlockContext::ProofsChecked BlockContext::checkProofs(
       const SignedTransaction&          trx,
       TransactionTrace&                 trace,
       std::optional<RunClock::duration> watchdogLimit,
       BlockContext*                     errorContext,
       const TokensQuestion&             tokens,
       PushedChecked*                    preCheck,
       bool                              withTokens)
   {
      const std::span<const char> body{trx.transaction.data(), trx.transaction.size()};
      const auto                  id = sha256(body.data(), body.size());
      BOOST_LOG_SCOPED_THREAD_TAG("TransactionId", id);
      // THE TRANSACTION IS REFUSED (call it in the handler of what refused
      // it): the words and who failed it go into the trace, and whoever
      // waits to hear of the transaction is told through the block it
      // would have run in.
      auto refused = [&](const std::exception& e)
      {
         failTrace(trace, e.what());
         if (!preCheck)
         {
            BOOST_LOG_SCOPED_LOGGER_TAG(trxLogger, "Trace", trace);
            PSIBASE_LOG(trxLogger, info) << "Transaction signature verification failed";
         }
         if (errorContext)
            errorContext->callOnTransaction(id, trace);
      };
      // B1, or B0, B0a, B2 and B2a to B2d
      BeforeRuns before;
      try
      {
         before = beforeRuns(body, id, trx.proofs.size());
      }
      catch (const std::exception& e)
      {
         refused(e);
         throw;
      }
      // No claim and no proof: the budget it states is 0 (B1)
      if (before.noClaim)
         return {.id = id};
      // THE QUESTION, of a transaction with claims that all of those let
      // by and of no other. Its failure is the node's own and leaves
      // here: no trace, and nobody told.
      std::vector<Checksum256> given;
      if (tokens)
         given = tokens();
      ProofsChecked checked{.id     = id,
                            .gas    = claim_gas::gas(before.pair.limit, before.budget),
                            .budget = before.budget};
      checked.runs.reserve(trx.proofs.size());
      try
      {
         // B3 and B4, claim by claim: what the runs so far have left of `R`
         std::uint64_t left = before.limit;
         for (std::size_t i = 0; i < trx.proofs.size(); ++i)
         {
            // What a run that is over what is left is refused as: a run
            // that had the whole of `R` is over by itself (B3); after
            // runs that used some of it, the runs together are over (B4).
            const auto over = left == before.limit ? claim_gas::Refusal::runOver
                                                   : claim_gas::Refusal::togetherOver;
            const auto run =
                runClaim(trx, trace, i, before.signedHash,
                         ClaimCount{.left = left, .over = over, .pair = before.pair}, watchdogLimit,
                         i < given.size() ? given[i] : Checksum256{}, preCheck, withTokens);
            // (a counted run answers what is kept of it. One made here
            // that used more than was left was refused where it was made:
            // this refusal is the one a remembered run will get, and until
            // this program remembers runs nothing reaches it)
            const auto used = run->used(before.pair);
            if (used > left)
               fail(Cause::gas, claim_gas::to_string(over));
            left -= static_cast<std::uint64_t>(used);
            checked.runs.push_back(*run);
         }
      }
      catch (const std::exception& e)
      {
         refused(e);
         throw;
      }
      return checked;
   }

   namespace
   {
      thread_local BlockContext::ClaimWork claimWorkOfThread;
   }

   BlockContext::ClaimWork BlockContext::claimWork()
   {
      return claimWorkOfThread;
   }

   std::vector<BlockContext::ProofsChecked> validateTransactionSignatures(
       SystemContext&          systemContext,
       BlockContext&           bc,
       const Block&            block,
       const ConstRevisionPtr& revision)
   {
      BlockContext verifyBc(systemContext, revision);
      verifyBc.start(block.header.time);
      // A node that verifies proofs needs the section
      // (doc/consensus/block-sections.md, R7)
      check(!!block.proofs, "block has no proofs section");
      std::vector<BlockContext::ProofsChecked> checked;
      checked.reserve(block.transactions.size());
      for (std::size_t i = 0; i < block.transactions.size(); ++i)
      {
         const auto trx = block.signedTransaction(i);
         // All its proofs, by the one function, of every transaction,
         // also one with no claim (doc/consensus/claims-build.md, 4.3).
         // THIS DOOR ASKS NOTHING OF THE TRANSACTION FIRST: the count of
         // its proofs is the check's to ask, in its place, and the
         // node's pre-check is asked through the check, which asks it
         // once and only for a transaction with claims that nothing
         // before a run refuses.
         //
         // What the check left is answered at the transaction's
         // position (G6).
         TransactionTrace trace;
         checked.push_back(verifyBc.verifyProofs(trx, trace, std::nullopt, nullptr,
                                                 [&] { return bc.callPreverify(trx); }));
      }
      return checked;
   }

   std::optional<claim_gas::Run> BlockContext::runClaim(
       const SignedTransaction&          trx,
       TransactionTrace&                 trace,
       std::size_t                       i,
       const Checksum256&                signedHash,
       const std::optional<ClaimCount>&  count,
       std::optional<RunClock::duration> watchdogLimit,
       const Checksum256&                token,
       PushedChecked*                    preCheck,
       bool                              withTokens)
   {
      auto act = makeVerifyByHash(trx, signedHash, i);
      // (the hash is taken out of the action by the library's one
      // function, as the run does)
      const auto named = codeNamed(act);
      // THE TOKEN OF THIS CLAIM'S RUN ON THIS STATE: of a run that accepted,
      // in the mode `verify`, of this action, and of what the run hangs on
      // in this state (claimRunContext). None where this state does not
      // hold the claim's code.
      auto tokenOfRun = [&](bool madeCall) -> std::optional<Checksum256>
      {
         if (!named)
            return std::nullopt;
         const auto context = claimRunContext(named.codeHash, madeCall);
         if (!context)
            return std::nullopt;
         return sha256(VerifyTokenData{true, RunMode::verify, act, *context});
      };
      if (token != Checksum256{})
      {
         // A TOKEN STANDS FOR THE RUN ONLY ON A STATE THAT MAKES THE SAME
         // RUN. The token that came was made on the state of a pre-check,
         // which is an earlier one. So, before it is compared:
         // V1 and V3 are asked whatever the token is, with the claim's
         // texts, as the run asks them first (an action that names no
         // code stands for no run, and the run's root refuses it in its
         // own words). And what the token must equal is made from THIS
         // state: code that is held no longer, or other limits for proofs,
         // make another token or none, and the claim is run.
         if (named)
            checkClaimedCode(db, named.codeHash);
         // A COUNTED RUN IS NOT TAKEN BY ITS TOKEN: what it used is known
         // to a process that remembers the run alone, and this program
         // remembers none yet. The claim is run.
         if (!count)
         {
            if (tokenOfRun(false) == token)
            {
               PSIBASE_LOG(trxLogger, debug) << "Skipped signature verification " << i
                                             << " because a matching token was provided";
               return std::nullopt;
            }
            // (the token of a run that made a call is neither: no check
            // takes it, and the claim is run with nothing said)
            if (tokenOfRun(true) != token)
               PSIBASE_LOG(trxLogger, warning)
                   << "Signature verification token " << i << "is out-dated or invalid";
         }
      }
      TransactionContext t{*this, trx, trace, DbMode::verify()};
      if (watchdogLimit)
         t.setWatchdog(*watchdogLimit);
      auto& atrace = trace.actionTraces.emplace_back();
      if (preCheck)
         ++preCheck->runs;
      auto timed = psibase::finally{[&]
                                    {
                                       if (preCheck)
                                          preCheck->time += t.getBillableTime();
                                    }};
      // (`left` itself where one more does not fit 64 bits)
      const std::uint64_t given = !count ? 0
                                  : count->left == std::numeric_limits<std::uint64_t>::max()
                                      ? count->left
                                      : count->left + 1;
      if (count)
         t.countClaim(given, ClaimDraws::of(count->pair));
      // What the run cost this thread, however it ended
      auto worked = psibase::finally{[&]
                                     {
                                        if (count)
                                        {
                                           ++claimWorkOfThread.runs;
                                           claimWorkOfThread.units += given - t.fuel.value_or(0);
                                        }
                                     }};
      // OVER (4.4, claimRun), whatever else the run did: the refusal is
      // the node's, with the cause of gas, whatever the code aborted with
      auto over = [&] { fail(Cause::gas, claim_gas::to_string(count->over)); };
      std::optional<claim_gas::Run> run;
      try
      {
         // (where the run fails by a service's own abort, the context
         // says so in the trace as it goes: ~TransactionContext, for
         // failTrace)
         t.execNonTrxAction(0, act, atrace);
         if (!t.subjectiveData.empty())
            throw std::runtime_error("proof called a subjective service");
      }
      catch (const TimeoutException&)
      {
         // A node's own time limit is told apart: it declines the
         // transaction and says nothing of the budget.
         throw;
      }
      catch (...)
      {
         if (count && !t.claimRun())
            over();
         throw;
      }
      if (count)
      {
         run = t.claimRun();
         if (!run)
            over();
      }
      if (preCheck && withTokens)
      {
         // (the state held the code a moment ago: the run entered it. Of a
         // run that made a call: a token no check takes)
         const auto made = tokenOfRun(t.verifyMadeCall).value_or(Checksum256{});
         preCheck->tokens.insert(preCheck->tokens.end(), made.begin(), made.end());
      }
      return run;
   }

   void BlockContext::verifyProof(const SignedTransaction&                 trx,
                                  TransactionTrace&                        trace,
                                  size_t                                   i,
                                  std::optional<std::chrono::microseconds> watchdogLimit,
                                  BlockContext*                            errorContext,
                                  const Checksum256&                       token)
   {
      auto id = sha256(trx.transaction.data(), trx.transaction.size());
      BOOST_LOG_SCOPED_THREAD_TAG("TransactionId", id);
      try
      {
         checkActive();
         // (not counted: no door asks this, and it asks nothing of the
         // budget)
         runClaim(trx, trace, i, signedHashOf(trx, id), std::nullopt, watchdogLimit, token, nullptr,
                  false);
      }
      catch (const std::exception& e)
      {
         failTrace(trace, e.what());
         BOOST_LOG_SCOPED_LOGGER_TAG(trxLogger, "Trace", trace);
         PSIBASE_LOG(trxLogger, info) << "Transaction signature verification failed";
         if (errorContext)
            errorContext->callOnTransaction(id, trace);
         throw;
      }
   }

   void BlockContext::pushTransaction(SignedTransaction&&                      trx,
                                      TransactionTrace&                        trace,
                                      std::optional<std::chrono::microseconds> initialWatchdogLimit,
                                      bool                                     enableUndo,
                                      bool                                     commit,
                                      std::optional<ProofsChecked>             checked)
   {
      check(!trx.subjectiveData, "Subjective data should be set by the block producer");
      trx.subjectiveData =
          exec(trx, trace, initialWatchdogLimit, enableUndo, commit, std::move(checked));
      transactionBytes += blockBytes(trx);
      addToBlock(std::move(trx));
   }

   std::uint64_t BlockContext::blockBytes(const SignedTransaction& trx)
   {
      std::uint64_t result = trx.transaction.size();
      for (const auto& proof : trx.proofs)
         result += proof.size();
      return result;
   }

   void BlockContext::checkBlockSize() const
   {
      check(isGenesisBlock || current.transactions.size() <= 1 ||
                transactionBytes <= maxBlockSize,
            "block exceeds maxBlockSize");
   }

   bool BlockContext::fits(const SignedTransaction& trx) const
   {
      return current.transactions.empty() || transactionBytes + blockBytes(trx) <= maxBlockSize;
   }

   bool BlockContext::fitsAlone(const SignedTransaction& trx) const
   {
      return startBytes + blockBytes(trx) <= maxBlockSize;
   }

   void BlockContext::replayTransaction(SignedTransaction&&          trx,
                                        TransactionTrace&            trace,
                                        std::optional<ProofsChecked> checked)
   {
      assert(!isProducing);
      check(!!trx.subjectiveData, "Missing subjective data");
      exec(trx, trace, std::nullopt, false, true, std::move(checked));
      addToBlock(std::move(trx));
   }

   void BlockContext::execAsyncAction(Action&& action)
   {
      SignedTransaction  trx;
      TransactionTrace   trace;
      auto&              atrace = trace.actionTraces.emplace_back();
      TransactionContext tc{*this, trx, trace, DbMode::rpc()};

      tc.execNonTrxAction(0, action, atrace);
   }

   auto BlockContext::execAsyncExport(std::string_view fn, Action&& action, TransactionTrace& trace)
       -> ActionTrace&
   {
      SignedTransaction  trx;
      auto&              atrace = trace.actionTraces.emplace_back();
      TransactionContext tc{*this, trx, trace, DbMode::rpc()};

      tc.execExport(fn, action, atrace);
      return atrace;
   }

   // TODO: call callStartBlock() here? caller's responsibility?
   // TODO: caller needs to verify proofs
   void BlockContext::execAllInBlock(std::optional<std::vector<ProofsChecked>> checked)
   {
      // One check for each transaction, in the block's order
      check(!checked || checked->size() == current.transactions.size(),
            "the checks of a block's proofs are not one for each of its transactions");
      // The sections are the block's already: each transaction runs with
      // its entry of each (the hashes are taken from the sections when the
      // block is finished)
      for (std::size_t i = 0; i < current.transactions.size(); ++i)
      {
         auto             trx = current.signedTransaction(i);
         TransactionTrace trace;
         // (the check at the transaction's position is its own: G6)
         std::optional<ProofsChecked> own;
         if (checked)
            own = std::move((*checked)[i]);
         exec(trx, trace, std::nullopt, false, true, std::move(own));
      }
   }

   std::vector<std::vector<char>> BlockContext::exec(
       const SignedTransaction&                 trx,
       TransactionTrace&                        trace,
       std::optional<std::chrono::microseconds> initialWatchdogLimit,
       bool                                     enableUndo,
       bool                                     commit,
       std::optional<ProofsChecked>             checked)
   {
      auto id = sha256(trx.transaction.data(), trx.transaction.size());
      BOOST_LOG_SCOPED_THREAD_TAG("TransactionId", id);
      // The index requests of a transaction that is not in the block are
      // forgotten, and their numbers are the next transaction's.
      const auto indexBefore   = indexMark();
      // Nor does it take sequence numbers: the next transaction is given
      // the ones it was given (getSequence).
      const auto sequenceBefore = sequenceCount;
      bool       reachedCommit = false;
      indexTxStart             = indexBefore.events;
      indexGasStated           = 0;
      cannotFailTxStart        = indexBefore.cannotFail;
      finally forgetIndexRequests{[&]
                                  {
                                     if (!reachedCommit)
                                     {
                                        rollbackIndexRequests(indexBefore);
                                        sequenceCount = sequenceBefore;
                                     }
                                  }};
      try
      {
         checkActive();
         deferral.reset();
         check(enableUndo || commit, "neither enableUndo or commit is set");

         // TODO: verify the PSSZ encoding, allow new fields. Might be redundant elsewhere?
         check(!commit || !(trx.transaction->tapos().flags() & Tapos::do_not_broadcast_flag),
               "cannot commit a do_not_broadcast transaction");

         // if !enableUndo then BlockContext becomes unusable if transaction fails.
         active = enableUndo;

         Database::Session session;
         if (enableUndo)
            session = db.startWrite(writer);

         std::vector<std::vector<char>> result;
         {
            TransactionContext t{*this, trx, trace, DbMode::transaction()};
            // What the check of its proofs left, where this run was
            // handed it (G6, asked at the put that changes the claim gas
            // pair)
            if (checked)
               t.proofs = {.kind   = ProofsOf::checked,
                           .budget = checked->budget,
                           .runs   = std::move(checked->runs)};
            if (initialWatchdogLimit)
               t.setWatchdog(*initialWatchdogLimit);
            t.execTransaction();
            // It ran to the end, but stored code this producer has not
            // compiled: discarded like one that stopped for that reason.
            if (deferral)
               throw TransactionDeferred{*deferral};

            if (!isProducing)
            {
               check(t.nextSubjectiveRead == trx.subjectiveData->size(),
                     "transaction has unread subjective data");
            }
            result = std::move(t.subjectiveData);
         }

         if (commit)
         {
            session.commit();
            reachedCommit = true;
            ++transactionsApplied;
            publishEvents();
            callOnTransaction(id, trace);
            active = true;
         }
         BOOST_LOG_SCOPED_LOGGER_TAG(trxLogger, "Trace", trace);
         // Counted, not told (gofractally/psibase#2401): the block's
         // transactions are in the health record and in the log's activity
         // line. A tool that shows each transaction (psitest) asks for it,
         // and a transaction in which a service wrote to its console is
         // told as before: that output is what its developer is looking
         // for, and it is carried by this line's trace.
         BOOST_LOG_SEV(trxLogger, logEveryTransaction || wroteConsole(trace)
                                      ? loggers::level::info
                                      : loggers::level::debug)
             << "Transaction succeeded";
         return result;
      }
      catch (const std::exception& e)
      {
         if (deferral)
         {
            // Not a result of the transaction: no trace, no report. Only
            // asked for with enableUndo, so the block goes on.
            PSIBASE_LOG(trxLogger, info) << "Transaction deferred: " << *deferral;
            throw TransactionDeferred{*std::exchange(deferral, std::nullopt)};
         }
         failTrace(trace, e.what());
         BOOST_LOG_SCOPED_LOGGER_TAG(trxLogger, "Trace", trace);
         PSIBASE_LOG(trxLogger, info) << "Transaction failed";
         health::transactionFailed();
         callOnTransaction(id, trace);
         throw;
      }
   }

   BlockContext::~BlockContext()
   {
      // Abandoned: the indexer stops reading the buffer before it goes
      if (indexing)
         systemContext.eventIndexer->abandon(indexing);
   }

   void BlockContext::beginIndexing()
   {
      // (A tester gives the block its buffer itself and calls this then.)
      // The indexer reads the block's events out of the ring they are
      // written into: no ring, no index
      if (indexing || !uiEvents || !streamTo || !systemContext.eventIndexer || isReadOnly)
         return;
      // This thread's own changes to the history database stay aside until
      // the indexer's tree is there to put them on. (Not possible once
      // something was written to it: then the block is not indexed.)
      try
      {
         db.deferFold(DbId::writeOnly);
      }
      catch (std::exception& e)
      {
         return;
      }
      indexing = systemContext.eventIndexer->begin(current.header.blockNum, db.getBaseRevision(),
                                                   *streamTo, *uiEvents);
   }

   void BlockContext::publishEvents()
   {
      // One store, and a wake for whichever reader sleeps: the socket
      // thread and the indexer both read from there
      if (uiEvents && streamTo)
      {
         uiEvents->blockNum = current.header.blockNum;
         uiEvents->time     = current.header.time.time_since_epoch().count();
         uiEvents->previous = current.header.previous;
         streamTo->stream(*uiEvents);
      }
   }

   bool BlockContext::execIndexerAction(Action&& action)
   {
      SignedTransaction  trx;
      TransactionTrace   trace;
      auto&              atrace = trace.actionTraces.emplace_back();
      TransactionContext tc{*this, trx, trace, DbMode::callback()};
      // Destroyed before `tc`, and so before the instance whose memory the
      // chain thread writes into: however the call ends, nothing is
      // written there afterwards.
      struct Release
      {
         EventIndexer* indexer;
         ~Release()
         {
            if (indexer)
               indexer->releaseRegion();
         }
      } release{systemContext.indexerPort};
      indexerFinished = false;
      tc.execNonTrxAction(0, action, atrace);
      return indexerFinished;
   }

   void BlockContext::emitEvent(AccountNumber         service,
                                EventKind             kind,
                                std::span<const char> event,
                                const EventMark&      transactionStart)
   {
      const auto k = static_cast<std::size_t>(kind);
      // The limit is checked the same way everywhere. Nothing else here
      // may depend on whether this node keeps the events. (The size of one
      // event is bounded by the caller, so the count bounds the bytes.)
      if (eventCount[k] >= maxEvents[k])
      {
         // A producer that took the transaction from its queue offers it
         // again in a later block, unless the transaction is over the
         // limit by itself: then no block has room for it.
         if (deferUncompiledCode && eventCount[k] - transactionStart[k] < maxEvents[k])
         {
            deferral = "the block has no room for the transaction's events";
            throw TransactionDeferred{*deferral};
         }
         fail(Cause::limit, "transaction exceeds the events a block may emit");
      }
      ++eventCount[k];
      // One copy, into the ring, if any reader wants this kind
      if (uiEvents)
         uiEvents->append(service, kind, event);
   }

   UiEventBlock::Mark BlockContext::streamedEvents() const
   {
      return uiEvents ? uiEvents->mark() : UiEventBlock::Mark{};
   }

   void BlockContext::rollbackEvents(const EventMark& mark, const UiEventBlock::Mark& streamed)
   {
      if (uiEvents)
         uiEvents->rollback(streamed);
      eventCount = mark;
   }

   std::uint32_t BlockContext::emitIndexEvent(AccountNumber                        emitter,
                                              std::uint64_t                        gas,
                                              std::uint32_t                        thread,
                                              AccountNumber                        service,
                                              std::span<const char>                key,
                                              std::optional<std::span<const char>> value)
   {
      const auto count = indexEventCount;
      if (count >= maxBlockIndexEvents)
      {
         // As for the other events: a producer offers the transaction
         // again in a later block unless it is over the limit alone.
         if (deferUncompiledCode && count - indexTxStart < maxBlockIndexEvents)
         {
            deferral = "the block has no room for the transaction's index requests";
            throw TransactionDeferred{*deferral};
         }
         fail(Cause::limit, "transaction exceeds the index requests a block may hold");
      }
      // One thread is for the services that cannot fail, and they are
      // indexed nowhere else. What a service is, is what it was when the
      // block began: the state its index work reads its code from. So a
      // flag set or taken away in a block holds from the next block on,
      // like the code itself.
      auto known = cannotFailServices.find(service);
      if (known == cannotFailServices.end())
      {
         Database parent{systemContext.sharedDatabase, db.getBaseRevision()};
         auto     reading = parent.startRead();
         auto     row     = parent.kvGet<CodeRow>(CodeRow::db, codeKey(service));
         known            = cannotFailServices
                     .emplace(service, row && (row->flags & CodeRow::indexCannotFail) != 0)
                     .first;
      }
      const bool trusted = known->second;
      if (thread == cannotFailIndexThread)
      {
         check(trusted,
               "only an index service that cannot fail is indexed on the thread of the "
               "services that cannot fail");
         const auto made          = cannotFailCount;
         const auto byTransaction = made - cannotFailTxStart;
         if (byTransaction >= maxCannotFailPerTransaction)
            fail(Cause::limit,
                 "transaction exceeds maxCannotFailEventsPerTransaction (" +
                     std::to_string(maxCannotFailPerTransaction) +
                     "): the index requests a transaction may make to the services that cannot "
                     "fail");
         if (made >= maxCannotFailPerBlock)
         {
            // As above: a producer offers it again in a later block,
            // unless it is over the limit alone.
            if (deferUncompiledCode && byTransaction < maxCannotFailPerBlock)
            {
               deferral =
                   "the block has no room for the transaction's index requests to the "
                   "services that cannot fail";
               throw TransactionDeferred{*deferral};
            }
            fail(Cause::limit,
                 "block exceeds maxCannotFailEventsPerBlock (" +
                     std::to_string(maxCannotFailPerBlock) +
                     "): the index requests a block may make to the services that cannot fail");
         }
         cannotFailCount = made + 1;
      }
      else
      {
         check(!trusted,
               "an index service that cannot fail is indexed on the thread of the "
               "services that cannot fail only");
      }
      indexRequests.at(thread).push_back(IndexRequest{
          .eventNum = count,
          .trxNum   = transactionsApplied,
          .emitter  = emitter,
          .service  = service,
          .gas      = gas,
          .key      = {key.begin(), key.end()},
          .value    = value ? std::optional{std::vector<char>{value->begin(), value->end()}}
                            : std::nullopt});
      indexEventCount = count + 1;
      // (thread 1 states none: `gas` is 0 there)
      indexGasStated = gas > std::numeric_limits<std::uint64_t>::max() - indexGasStated
                           ? std::numeric_limits<std::uint64_t>::max()
                           : indexGasStated + gas;
      return count;
   }

   BlockContext::IndexMark BlockContext::indexMark() const
   {
      IndexMark mark{.events = indexEventCount, .cannotFail = cannotFailCount};
      for (std::size_t thread = 0; thread < indexRequests.size(); ++thread)
         mark.requests[thread] = indexRequests[thread].size();
      return mark;
   }

   void BlockContext::rollbackIndexRequests(const IndexMark& mark)
   {
      indexEventCount = mark.events;
      cannotFailCount = mark.cannotFail;
      for (std::size_t thread = 0; thread < indexRequests.size(); ++thread)
         indexRequests[thread].resize(mark.requests[thread]);
   }

   void BlockContext::indexCountsForTest(std::uint32_t events,
                                         std::uint32_t eventsByTransaction,
                                         std::uint32_t cannotFail,
                                         std::uint32_t cannotFailByTransaction)
   {
      indexEventCount   = events;
      indexTxStart      = events - eventsByTransaction;
      cannotFailCount   = cannotFail;
      cannotFailTxStart = cannotFail - cannotFailByTransaction;
   }

   std::vector<char> BlockContext::blockEvent(const BlockHeader& header, const Checksum256& blockId)
   {
      // (The UI's block event keeps its time as a 64-bit count of
      // microseconds: a UI field, not consensus. Issue 2581, "What stays".)
      BlockEvent block{
          .blockNum  = header.blockNum,
          .time      = std::chrono::duration_cast<std::chrono::microseconds>(
                           header.time.time_since_epoch())
                           .count(),
          .producer  = header.producer,
          .commitNum = header.commitNum,
          .blockId   = blockId,
          .previous  = header.previous,
      };
      UiEvent event{
          .audience = EventKey{},  // public
          .body     = psio::nested<UiEventBody>::from(
              UiEventBody{blockEventService, blockEventBit, psio::to_pssz(block)}),
      };
      return psio::to_pssz(event);
   }

   void BlockContext::addBlockEvent(UiEventBlock& events, const BlockHeader& header)
   {
      events.append(blockEventService, EventKind::ui, blockEvent(header, events.blockId));
   }

   std::unique_ptr<UiEventBlock> BlockContext::takeUiEvents(const Checksum256& blockId)
   {
      if (uiEvents)
      {
         uiEvents->blockNum = current.header.blockNum;
         uiEvents->time     = current.header.time.time_since_epoch().count();
         uiEvents->blockId  = blockId;
         uiEvents->previous = current.header.previous;
      }
      return std::move(uiEvents);
   }

   psibase::BlockTime BlockContext::getHeadBlockTime()
   {
      auto status = db.kvGet<StatusRow>(StatusRow::db, statusKey());
      if (!status || !(status->head))
      {
         return psibase::BlockTime{};
      }
      else
      {
         return status->head->header.time;
      }
   }

}  // namespace psibase
