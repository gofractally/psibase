// TODO(cpp-catch-up): this C++ form lacks what the Rust form
// (../service-rs/src) has: wherever it asks an account's auth service for
// a decision it asks `Accounts::getAuthOf`, where the Rust form asks who
// decides for the account (`accounts::decider`, which is `accounts` itself
// while the account is held). Three places: the check of an action's
// sender, the requester `runAs` takes unasked, and the walk of delegates.
// And `runAs` takes the base of a numbered sub-account unasked whatever
// the hold, where the Rust form asks while the sub-account is held.
// And an action of a transaction whose sender is a sub-account
// (gofractally/psibase#3612): the Rust form reads the sub-account's row
// before it asks who decides for it and again after, and refuses the
// action (`subaccount authority changed`) where the auth service, the
// `authSequence` or the `state` of the row is other than it was. This
// form asks once and reads nothing.
// And a sub-account that acts as its primary account (bit 1 of the
// `state` of its row, gofractally/psibase#3612): the Rust form runs an
// action of a transaction that such a sub-account sends with the primary
// account as its sender. It refuses the action, before it asks who
// decides for the sub-account, where the primary has no row or is held
// (`delegation unavailable`) and where the action is one of the
// `accounts` service or of a service whose code holds the privilege
// (`CodeRow::isPrivileged`: `setcode`, `staged-tx`, `transact` and any
// other that can itself act as another account); then it asks who
// decides for the sub-account,
// and then who decides for the primary whether the primary's own word is
// enough for the action (`isAuthSys(primary, {primary}, the action's
// service and method)`), and refuses on a no (`the primary's auth service
// does not let a sub-account do this as the primary`); and after both
// questions it refuses where the row of either account is other than it
// was. This form runs every action as the account that sent it.
// It lacks the owner's entry too: the action `asOwner`, for which the
// check of an action's sender asks `accounts::ownerAuth` with the
// transaction's claims and no auth service, and the action `callFrame`
// with what it answers from (set around each action of a transaction,
// set by `asOwner` around its action, cleared by `runAs` around its own).
#include <algorithm>
#include <optional>
#include <psibase/UiEvent.hpp>
#include <psibase/dispatch.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/AuthAny.hpp>
#include <services/system/BillingInterface.hpp>
#include <services/system/CpuLimit.hpp>
#include <services/system/RTransact.hpp>
#include <services/system/Transact.hpp>

#include <boost/container/flat_map.hpp>
#include <cstdio>
#include <psibase/api.hpp>
#include <psibase/crypto.hpp>
#include <psibase/serviceEntry.hpp>

using namespace psibase;

static constexpr bool enable_print = false;

namespace SystemService
{

   namespace
   {
      // The service that bills, if one is set (`BillingServiceTable`), as
      // read once in this transaction: each reading is a call to open the
      // table, which a traced transaction records. Only `setBillingService`
      // changes the row, and it sets this.
      //
      // The calls are the billing interface the library declares
      // (`BillingInterface.hpp`), sent to the account of the row: the same
      // calls with the same records whichever account that is.
      std::optional<AccountNumber> billingServiceCache;
      bool                         billingServiceRead = false;

      std::optional<AccountNumber> billingService()
      {
         if (!billingServiceRead)
         {
            auto table = Transact::Tables(Transact::service).open<BillingServiceTable>();
            auto row   = table.get({});
            billingServiceCache.reset();
            if (row)
               billingServiceCache = row->service;
            billingServiceRead = true;
         }
         return billingServiceCache;
      }

      // THE TRANSACTION BEING RUN CALLS NO BILLING SERVICE
      // (gofractally/psibase#3478). Two transactions are so, each known
      // by its form alone:
      //
      // * the node's own transaction at a block's start (`isStartBlock`):
      //   a call that fails there gives the block up;
      // * the one transaction that names the billing service
      //   (`isSetBillingService`): a billing service that aborts in a call
      //   every transaction makes could otherwise never be taken away.
      //
      // Set when a transaction begins and cleared when it has ended.
      bool unbilled = false;

      // The billing service to call for the transaction being run: the
      // one that is set, and none for a transaction that calls no billing
      // service.
      std::optional<AccountNumber> billing()
      {
         if (unbilled)
            return std::nullopt;
         return billingService();
      }

      // THE ONE CALL BACK of a billing service: `setTransactionLimits`. It
      // is taken from the service the transaction being run was STARTED
      // WITH, and only in THE STRETCH between the return of that service's
      // `startTransaction` and the call of `endTransaction`.

      // The service `startTransaction` was sent to in this transaction,
      // from when the call is made. None before it; none in a transaction
      // that makes no such call (a boot's, a block's start, the one that
      // names the billing service); and none again once
      // `setBillingService` has named another service or none: nobody sets
      // a limit for the rest of that transaction.
      std::optional<AccountNumber> startedWith;
      // From the return of `startTransaction` to the call of
      // `endTransaction`
      bool inStretch = false;

      // The billing service is another one, or none, from here on
      // (`setBillingService`): the stretch of the one this transaction was
      // started with is over.
      void endStretch()
      {
         startedWith.reset();
         inStretch = false;
      }

      // THE DEFAULT RUN LIMIT (gofractally/psibase#3471): the time the run
      // of a transaction is given, with or without a billing service. The
      // row's, or the starting value where there is none. One row read.
      //
      // THE LIMIT ACTS ONLY WHERE A BLOCK IS BEING PRODUCED, AND IS NO RULE
      // OF BLOCKS. It is handed to the node with the host call
      // `setMaxCpuTime` (the Rust node's `set_max_cpu_time`), which ends a
      // run that is over it only on a node that is producing the block (or
      // running a trial or a query); a node that applies a block applies
      // no limit, whatever the block's transactions took where it was
      // made.
      //
      // THIS SERVICE MAKES THE HOST CALL ITSELF (it is privileged) and asks
      // no service for it. A call of `cpu-limit` is a call in another run
      // mode, and the answer of every such call is recorded in the block
      // (doc/consensus/block-sections.md, section 1): the default would
      // then be one more call and one more recorded item for every
      // transaction of every chain. So it costs a block nothing, and no
      // trace shows it.
      std::uint64_t runLimit()
      {
         auto row = Transact::Tables(Transact::service, KvMode::read).open<RunLimitTable>().get({});
         return row ? row->nanoseconds : Transact::defaultRunLimitNs;
      }

      // WHAT A TRANSACTION STORED (gofractally/psibase#2437).
      //
      // The node counts the bytes every write of an execution adds and
      // removes (`getStorageUsage`); nothing is told to this service write
      // by write. This service reads the counters and subtracts:
      //
      //   window   from the start of the transaction (`openStorageWindow`,
      //            before anything of it has run) to the return of its
      //            last action (`closeStorageWindow`);
      //   system   the spans inside the window in which the system works
      //            on its own account (`SystemStorage`): the record of the
      //            transaction, and the call that starts it with the
      //            billing service (`startTransaction`), where that
      //            service may bring its figures up to the block being
      //            built, take the payer's fuel escrow and make its
      //            credit row. Both are before the first action's
      //            authority is checked, and no span is open while an
      //            action runs: a billing service marks nothing as the
      //            system's.
      //
      // The user's is the window less the system's: every write of the
      // transaction's actions and of the checks of their authority, which
      // run code the accounts chose. It is told ROOT ACTION BY ROOT ACTION
      // (gofractally/psibase#2445): a reading when each action of the
      // transaction has returned (`closeRootAction`), so one more reading
      // per action and no call of any service; what an action stored is
      // what the window gained since the action before it returned, less
      // the system's spans in between. Everything after the window (the
      // callbacks, the end of the transaction with the billing service)
      // is the system's: it is counted up to the reading the end is given
      // and told in the same record, apart from the actions' figures.
      // What was stored since `earlier`, an earlier reading of the same
      // execution (the counters only grow)
      StorageUsage since(const StorageUsage& now, const StorageUsage& earlier)
      {
         return {now.objectiveAdded - earlier.objectiveAdded,
                 now.objectiveRemoved - earlier.objectiveRemoved,
                 now.writeOnlyAdded - earlier.writeOnlyAdded,
                 now.writeOnlyRemoved - earlier.writeOnlyRemoved};
      }

      void add(StorageUsage& total, const StorageUsage& part)
      {
         total.objectiveAdded += part.objectiveAdded;
         total.objectiveRemoved += part.objectiveRemoved;
         total.writeOnlyAdded += part.writeOnlyAdded;
         total.writeOnlyRemoved += part.writeOnlyRemoved;
      }

      struct StorageWindow
      {
         bool          open = false;
         StorageUsage  start;         // the reading the window opened at
         StorageUsage  system;        // the system's spans closed so far
         StorageUsage  sectionStart;  // the reading the open span began at
         std::uint32_t sections = 0;  // spans open, one inside another
         StorageUsage  actionStart;   // the reading the running root action began at
         StorageUsage  actionSystem;  // `system` as it was then
      };
      StorageWindow storageWindow;
      // What each root action of the running transaction stored, in order
      std::vector<StorageUsage> storedByAction;

      // (returns the reading it opened at)
      StorageUsage openStorageWindow()
      {
         storageWindow       = {};
         storageWindow.open  = true;
         storageWindow.start = getStorageUsage();
         storageWindow.actionStart = storageWindow.start;
         storedByAction.clear();
         return storageWindow.start;
      }

      // A root action has returned: what it stored (with the check of its
      // authority, and for the first one whatever of the transaction came
      // before it), less the system's spans inside it. The next root
      // action begins at this reading.
      StorageUsage closeRootAction()
      {
         auto now    = getStorageUsage();
         auto user   = since(now, storageWindow.actionStart);
         auto system = since(storageWindow.system, storageWindow.actionSystem);
         user.objectiveAdded -= system.objectiveAdded;
         user.objectiveRemoved -= system.objectiveRemoved;
         user.writeOnlyAdded -= system.writeOnlyAdded;
         user.writeOnlyRemoved -= system.writeOnlyRemoved;
         storageWindow.actionStart  = now;
         storageWindow.actionSystem = storageWindow.system;
         return user;
      }

      void beginSystemStorage()
      {
         if (storageWindow.sections++ == 0 && storageWindow.open)
            storageWindow.sectionStart = getStorageUsage();
      }

      void endSystemStorage()
      {
         if (--storageWindow.sections == 0 && storageWindow.open)
            add(storageWindow.system, since(getStorageUsage(), storageWindow.sectionStart));
      }

      // A span of the system's own writes inside the window
      struct SystemStorage
      {
         SystemStorage() { beginSystemStorage(); }
         ~SystemStorage() { endSystemStorage(); }
         SystemStorage(const SystemStorage&)            = delete;
         SystemStorage& operator=(const SystemStorage&) = delete;
      };

      // What an ended transaction stored on the system's account (the
      // user's part is told action by action: `closeRootAction`)
      struct StoredByTransaction
      {
         StorageUsage system;
         StorageUsage windowEnd;
      };

      // Closes the window, at the return of the last action: what the
      // system stored in it, and the reading it closed at.
      StoredByTransaction closeStorageWindow()
      {
         auto                now = getStorageUsage();
         StoredByTransaction result;
         result.system    = storageWindow.system;
         result.windowEnd = now;
         storageWindow = {};
         return result;
      }

      // THE BYTES NOBODY WAS TOLD OF YET (gofractally/psibase#3478; see
      // `StartBytesTable`). Two things are stored where no billing service
      // is called, and are kept in one row and handed on with the end of
      // the next transaction that is ended with the billing service:
      //
      // * what the node's own transaction at a block's start stored: no
      //   billing service is called in it;
      // * what a transaction stored AFTER THE LAST READING ITS BILLING
      //   SERVICE WAS TOLD, which is the reading taken before its end is
      //   called. A transaction has exactly two calls of its billing
      //   service: nothing is read and nobody is called when the end has
      //   returned. So what the end itself stored (a row a settlement
      //   made) is here, and what the save of the event tree's root
      //   stored: the root is saved last, after everything of the billing
      //   service has run, so that a billing service can emit an event of
      //   the proven kind while it settles (the tree's row grows in a
      //   transaction that emitted such an event, and a block's start
      //   empties it again). Both are told with the next end, as the
      //   system's, and once: that end takes the row away.
      //
      // An ordinary transaction stores nothing net after its last
      // reading, and writes no row for it.

      // KEEPS what was stored since the reading `from`, at the very end
      // of a transaction: for the node's own transaction, the reading it
      // began at; for a transaction that was ended with the billing
      // service, the last reading that service was told. Only where a
      // billing service is named, and only where something was stored
      // net.
      //
      // THE ROW'S OWN BYTES ARE IN WHAT IT HOLDS. Where this makes the
      // row, the row is counted like any other, and that is read and
      // written into it (the second write is of a row that is there and
      // keeps its size, so nothing follows it). The end that takes the
      // row away counts its removal, so the two meet and the service is
      // told what was stored, to the byte.
      void keepUntold(const StorageUsage& from)
      {
         if (!billingService())
            return;
         auto stored = since(getStorageUsage(), from);
         if (stored.objectiveAdded == stored.objectiveRemoved)
            return;
         auto table = Transact::Tables(Transact::service).open<StartBytesTable>();
         auto row   = table.get({}).value_or(StartBytes{});
         row.added += stored.objectiveAdded;
         row.removed += stored.objectiveRemoved;
         auto before = getStorageUsage();
         table.put(row);
         auto own = since(getStorageUsage(), before);
         if (own.objectiveAdded != own.objectiveRemoved)
         {
            row.added += own.objectiveAdded;
            row.removed += own.objectiveRemoved;
            table.put(row);
         }
      }

      // HANDS ON what the row holds, and takes the row away: for the end
      // of the transaction being run, before the reading that end is given
      // (the removal of the row is in that reading). Nothing where no row
      // is.
      StorageUsage takeUntold()
      {
         auto         table = Transact::Tables(Transact::service).open<StartBytesTable>();
         StorageUsage held{};
         if (auto row = table.get({}))
         {
            held.objectiveAdded   = row->added;
            held.objectiveRemoved = row->removed;
            table.erase({});
         }
         return held;
      }

      // What `setBillingService` does with the row where the service that
      // bills changes: nobody is told of it.
      void dropUntold()
      {
         Transact::Tables(Transact::service).open<StartBytesTable>().erase({});
      }

      // THE SERVICES THAT RAN in the transaction so far, as the node
      // tells a privileged service (`getCalledServices`,
      // gofractally/psibase#3275): each once, the lowest number first, at
      // most 64. One host call; nothing is stored. Asked once, at the end
      // of a transaction, and only where a billing service is named: it is
      // a member of the record `endTransaction` is handed.
      std::vector<AccountNumber> calledServices()
      {
         // (8 bytes a name, at most 64 names)
         char                       bytes[512];
         auto                       size = raw::getCalledServices(bytes, sizeof(bytes));
         std::vector<AccountNumber> names;
         if (size <= 0)
            return names;
         auto count = static_cast<std::size_t>(size) / 8;
         if (count > sizeof(bytes) / 8)
            count = sizeof(bytes) / 8;
         names.reserve(count);
         for (std::size_t i = 0; i < count; ++i)
         {
            std::uint64_t number = 0;
            for (std::size_t byte = 0; byte < 8; ++byte)
               number |= static_cast<std::uint64_t>(static_cast<unsigned char>(bytes[8 * i + byte]))
                         << (8 * byte);
            names.push_back(AccountNumber{number});
         }
         return names;
      }
   }  // namespace

   void Transact::startBoot(psio::pssz_view<std::vector<Checksum256>> bootTransactions)
   {
      auto _           = recurse();
      auto statusTable = open<TransactStatusTable>();
      auto statusIdx   = statusTable.getIndex<0>();
      check(!statusIdx.get(std::tuple{}), "already started");
      statusTable.put({.enforceAuth = false, .bootTransactions = bootTransactions.unpack()});
   }

   void Transact::finishBoot()
   {
      auto _           = recurse();
      auto tables      = Transact::Tables(Transact::service);
      auto statusTable = tables.open<TransactStatusTable>();
      auto statusIdx   = statusTable.getIndex<0>();
      auto status      = statusIdx.get(std::tuple{});
      if (!status)
      {
         check(
             !getStatus().head,
             "fatal error: The boot process must use startBoot when split across multiple blocks");
      }
      else
      {
         check(!status->enforceAuth, "already started");
         check(!!status->bootTransactions, "Invariant failure");
         check(status->bootTransactions->empty(), "Not all boot transactions have been run");
      }
      statusTable.put({.enforceAuth = true});

      // TODO: Move these to a config service
      // TODO: Reduce numExecutionMemories on proofWasmConfigTable. Waiting for
      //       a fix to SystemContext caching, to prevent frequent allocating
      //       and freeing of ExecutionMemory instances.
      //       (Still open: the default of the proofs' table differs from
      //       the transactions' in the pages of memory only; its
      //       numExecutionMemories is the 32 of the member initializer.)
      auto      native = Native::tables(KvMode::write);
      ConfigRow config;
      native.open<ConfigTable>().put(config);
      // Each table's own default: the limits for proofs allow fewer pages
      // of memory than the limits for transactions
      // (WasmConfigRow::defaultFor; doc/consensus/claims-build.md, 4.1,
      // "Memory", "The limits for proofs").
      native.open<transactionWasmConfigTable>().put(
          WasmConfigRow::defaultFor(transactionWasmConfigTable));
      native.open<proofWasmConfigTable>().put(WasmConfigRow::defaultFor(proofWasmConfigTable));
   }

   // CAUTION: startBlock() is critical to chain operations. If it fails, the chain stops.
   //          If the chain stops, it can only be fixed by forking out the misbehaving
   //          transact.wasm and replacing it with a working one. That procedure
   //          isn't implemented yet, and will likely be painful once it is (if ever).
   //          If you're tempted to do anything application-specific in startBlock,
   //          or are considering adding new features to startBlock, then consider
   //          the risk of it halting the chain if a bug or exploit appears.
   void Transact::startBlock()
   {
      check(getSender().value == 0, "Only native code may call startBlock");
      auto _ = recurse();

      // The node runs this as the one action of a transaction of its own,
      // which has no payer: what it writes and frees here is counted like
      // any transaction's and settled at that transaction's end, where the
      // resource service accounts it on the capacity curve and charges
      // nobody (gofractally/psibase#2437).

      if (auto eventIndexer = open<EventIndexerTable>().get({}))
      {
         to<EventIndexerInterface>(eventIndexer->service).startBlock();
      }

      Tables tables(Transact::service);

      // The block this ran in: processTransaction reads it to tell that
      // the block of a transaction was started.
      tables.open<BlockSummaryTable>().put(getBlockSummary());

      const auto& stat = getStatus();
      emit().history().blockStart(stat.current.blockNum, stat.current.time);

      // (Nothing is removed here of the transactions that were applied:
      // each transaction that adds a row removes up to two expired ones
      // first. See AppliedTrx.)

      auto snap    = tables.open<SnapshotInfoTable>();
      auto snapRow = snap.get({});
      if (snapRow)
      {
         // Block times count in 32 unsigned bits: the difference is taken
         // in 64 signed bits, so a row later than this block is a negative
         // interval, not a huge one.
         const psibase::Seconds sinceLast{psibase::secondsOf(stat.current.time) -
                                          psibase::secondsOf(snapRow->lastSnapshot)};
         if (snapRow->snapshotInterval != psibase::Seconds{0} &&
             sinceLast >= snapRow->snapshotInterval)
         {
            ScheduledSnapshotRow row{stat.current.blockNum};
            Native::tables(KvMode::write).open<ScheduledSnapshotTable>().put(row);
            snapRow->lastSnapshot = stat.current.time;
            snap.put(*snapRow);
         }
      }
      else
      {
         snap.put({stat.head->header.time, psibase::Seconds{0}});
      }

      // NO BILLING SERVICE IS CALLED HERE (gofractally/psibase#3478): a
      // call that fails here gives the block up, and a billing service is
      // a network's own code. A billing service that wants a block's
      // number or time reads them when it is next called; what this
      // transaction stored is kept for it (`keepUntold`, at the end of
      // the transaction).
   }

   void Transact::setMaxBlockSize(uint32_t bytes)
   {
      check(getSender() == getReceiver(), "Wrong sender");
      auto _              = recurse();
      auto table          = Native::tables(KvMode::readWrite).open<ConfigTable>();
      auto config         = table.get({}).value_or(ConfigRow{});
      config.maxBlockSize = bytes;
      // The node checks the range when the row is written.
      table.put(config);
   }

   void Transact::setMaxUiEvents(uint32_t count)
   {
      check(getSender() == getReceiver(), "Wrong sender");
      auto _             = recurse();
      auto table         = Native::tables(KvMode::readWrite).open<ConfigTable>();
      auto config        = table.get({}).value_or(ConfigRow{});
      config.maxUiEvents = count;
      // The node checks the range when the row is written.
      table.put(config);
   }

   void Transact::setMaxHistoryEvents(uint32_t count)
   {
      check(getSender() == getReceiver(), "Wrong sender");
      auto _                  = recurse();
      auto table              = Native::tables(KvMode::readWrite).open<ConfigTable>();
      auto config             = table.get({}).value_or(ConfigRow{});
      // Every block and every transaction emits history events of the
      // system's own (the block's start, the transaction's `applied`, what
      // it consumed), the one that changes this limit too: below this, no
      // transaction could raise it again.
      check(count >= 64, "a block must have room for 64 history events");
      config.maxHistoryEvents = count;
      // The node checks the range when the row is written.
      table.put(config);
   }

   void Transact::setMaxCallDepth(uint32_t depth)
   {
      check(getSender() == getReceiver(), "Wrong sender");
      auto _      = recurse();
      auto table  = Native::tables(KvMode::readWrite).open<ConfigTable>();
      auto config = table.get({}).value_or(ConfigRow{});
      // The node checks the range when the row is written; these say it
      // with the numbers.
      check(depth >= ConfigRow::callDepthFloor,
            "maxCallDepth must be at least " + std::to_string(ConfigRow::callDepthFloor));
      check(depth <= ConfigRow::callDepthCeiling,
            "maxCallDepth must be at most " + std::to_string(ConfigRow::callDepthCeiling));
      config.maxCallDepth = depth;
      table.put(config);
   }

   // The least maxServicesPerTransaction may be while the objective
   // callbacks name `callbackServices` distinct services.
   //
   // An objective callback runs in every transaction, so the service it
   // names is counted in every transaction: also in the one that sets the
   // limit again and in the one that removes the callback. The floor
   // (ConfigRow::servicesPerTransactionFloor) is what that transaction
   // needs with no callbacks; each service a callback names is one more.
   // Both ways of getting below it are refused, lowering the limit and
   // adding a callback, so no state this service can be brought to leaves
   // the producers unable to change it. (What a callback's service calls
   // in turn is not known here and is theirs to answer for.)
   static std::uint32_t servicesNeeded(std::size_t callbackServices)
   {
      return ConfigRow::servicesPerTransactionFloor +
             static_cast<std::uint32_t>(callbackServices);
   }

   // The distinct services the objective callbacks name, with `added` if
   // it were one of them
   static std::size_t objectiveCallbackServices(const psibase::Action* added = nullptr)
   {
      std::vector<AccountNumber> names;
      auto                       add = [&](AccountNumber service)
      {
         if (!std::ranges::contains(names, service))
            names.push_back(service);
      };
      Transact::Tables tables(Transact::service);
      if (auto callbacks =
              tables.open<CallbacksTable>().getIndex<0>().get(CallbackType::onTransaction))
         for (const auto& action : callbacks->actions)
            add(action.service);
      if (added)
         add(added->service);
      return names.size();
   }

   void Transact::setMaxServicesPerTransaction(uint32_t count)
   {
      check(getSender() == getReceiver(), "Wrong sender");
      auto _      = recurse();
      auto table  = Native::tables(KvMode::readWrite).open<ConfigTable>();
      auto config = table.get({}).value_or(ConfigRow{});
      check(count >= ConfigRow::servicesPerTransactionFloor,
            "maxServicesPerTransaction must be at least " +
                std::to_string(ConfigRow::servicesPerTransactionFloor));
      check(count <= ConfigRow::servicesPerTransactionCeiling,
            "maxServicesPerTransaction must be at most " +
                std::to_string(ConfigRow::servicesPerTransactionCeiling));
      auto callbackServices = objectiveCallbackServices();
      check(count >= servicesNeeded(callbackServices),
            "maxServicesPerTransaction must be at least " +
                std::to_string(servicesNeeded(callbackServices)) + " while objective callbacks name " +
                std::to_string(callbackServices) + " services");
      config.maxServicesPerTransaction = count;
      table.put(config);
   }

   void Transact::setSnapTime(uint32_t seconds)
   {
      check(getSender() == getReceiver(), "Wrong sender");
      auto   _ = recurse();
      Tables tables(Transact::service);

      auto& stat = getStatus();

      auto table = tables.open<SnapshotInfoTable>();
      auto row   = table.get({});
      if (!row)
         row = {.lastSnapshot     = stat.head ? stat.head->header.time : stat.current.time,
                .snapshotInterval = psibase::Seconds{seconds}};
      else
         row->snapshotInterval = psibase::Seconds{seconds};
      table.put(*row);
   }

   static void checkObjectiveCallback(CallbackType type)
   {
      switch (type)
      {
         case CallbackType::onBlock:
            abortMessage("Objective block callbacks not supported");
         case CallbackType::onTransaction:
            break;
         case CallbackType::onFailedTransaction:
            abortMessage("Objective failed transaction callbacks not supported");
         default:
            abortMessage("Unknown callback type");
      }
   }

   static NotifyType getNotifyType(CallbackType type)
   {
      switch (type)
      {
         case CallbackType::onBlock:
            return NotifyType::acceptBlock;
         case CallbackType::onTransaction:
            return NotifyType::acceptTransaction;
         case CallbackType::onFailedTransaction:
            return NotifyType::rejectTransaction;
         default:
            abortMessage("Unknown callback type");
      }
   }

   void Transact::addCallback(CallbackType type, bool objective, psibase::Action action)
   {
      auto me = getReceiver();
      check(getSender() == me, "Wrong sender");
      auto _ = recurse();
      if (objective)
      {
         check(action.sender == me, "Objective callbacks must have 'transact' as sender");
         checkObjectiveCallback(type);
         // The service it names is counted in every transaction from now
         // on (servicesNeeded)
         auto callbackServices = objectiveCallbackServices(&action);
         auto limit = Native::tables(KvMode::read).open<ConfigTable>().get({}).value_or(ConfigRow{})
                          .servicesLimit();
         check(servicesNeeded(callbackServices) <= limit,
               "objective callbacks naming " + std::to_string(callbackServices) +
                   " services need maxServicesPerTransaction of at least " +
                   std::to_string(servicesNeeded(callbackServices)));
         Tables tables(me);
         auto   table = tables.open<CallbacksTable>();
         auto   index = table.getIndex<0>();
         auto   value = index.get(type);
         if (!value)
         {
            value = Callbacks{.type = type};
         }
         if (!std::ranges::contains(value->actions, action))
         {
            value->actions.push_back(std::move(action));
            table.put(*value);
         }
      }
      else
      {
         check(action.sender == AccountNumber{}, "Subjective callbacks must not have a sender");
         auto table = Native::tables().open<NotifyTable>();
         auto ntype = getNotifyType(type);
         auto value = table.get(ntype);
         if (!value)
         {
            value = NotifyRow{.type = ntype};
         }
         if (!std::ranges::contains(value->actions, action))
         {
            value->actions.push_back(std::move(action));
            table.put(*value);
         }
      }
   }

   void Transact::removeCallback(CallbackType type, bool objective, psibase::Action action)
   {
      auto me = getReceiver();
      check(getSender() == me, "Wrong sender");
      auto _ = recurse();
      if (objective)
      {
         Tables tables(me);
         auto   table = tables.open<CallbacksTable>();
         auto   index = table.getIndex<0>();
         if (auto value = index.get(type))
         {
            auto pos = std::ranges::find(value->actions, action);
            if (pos != value->actions.end())
            {
               value->actions.erase(pos);
               if (value->actions.empty())
                  table.remove(*value);
               else
                  table.put(*value);
               return;
            }
         }
      }
      else
      {
         auto table = Native::tables().open<NotifyTable>();
         auto ntype = getNotifyType(type);
         if (auto value = table.get(ntype))
         {
            auto pos = std::ranges::find(value->actions, action);
            if (pos != value->actions.end())
            {
               value->actions.erase(pos);
               if (value->actions.empty())
                  table.remove(*value);
               else
                  table.put(*value);
               return;
            }
         }
      }
      abortMessage("Callback not found");
   }

   void Transact::regEvIdx(psibase::AccountNumber service)
   {
      auto me = getReceiver();
      check(getSender() == me, "Wrong sender");
      auto _ = recurse();
      // TODO(cpp-catch-up): the Rust form (../service-rs/src/lib.rs,
      // `regEvIdx`) tells the indexers: it calls `indexerSet(false)` on
      // the account replaced, where that account has code, and
      // `indexerSet(true)` on the account named; a refusal of either
      // fails the registration. This form writes the row and calls
      // neither (doc/consensus/cpp-follows.md).
      Transact::Tables(Transact::service).open<EventIndexerTable>().put({service});
   }

   struct RunAsKey
   {
      AccountNumber sender;
      AccountNumber authorizedSender;
      AccountNumber receiver;
      MethodNumber  method;

      friend auto operator<=>(const RunAsKey&, const RunAsKey&) = default;
   };
   boost::container::flat_map<RunAsKey, uint32_t> runAsMap;

   // Who stands behind an account is asked FOR ONE ACTION all the way down:
   // the accounts an auth service names as its delegates are asked about
   // the action their root was asked about, as an auth service that
   // forwards a top-level question passes it on. A service with two
   // thresholds of its own (auth-sig's keys, auth-multi's numbers) tells
   // them by the action (gofractally/psibase#2666). So a vertex is an
   // account for one root's action (by its place: one root, one action),
   // or an account asked about with no action.
   struct AuthKey
   {
      psibase::AccountNumber account;
      const ServiceMethod*   action = nullptr;
      friend auto            operator<=>(const AuthKey&, const AuthKey&) = default;
   };
   struct AuthVertex;
   using AuthItem = std::pair<const AuthKey, AuthVertex>;
   using AuthMap  = std::map<AuthKey, AuthVertex>;
   struct AuthVertex
   {
      psibase::AccountNumber authService = {};
      std::vector<AuthItem*> parents;
      std::vector<AuthItem*> children;
      bool                   authorized = false;
      bool                   queued     = false;
      std::uint16_t          refs       = 0;
      const ServiceMethod*   action     = nullptr;
      // Returns true if the refcount becomes zero
      bool decref() { return !authorized && --refs == 0; }
      bool incref() { return !authorized && refs++ == 0; }
      void getArgs(std::vector<AccountNumber>& out) const
      {
         out.clear();
         for (AuthItem* child : children)
         {
            if (child->second.authorized)
            {
               out.push_back(child->first.account);
            }
         }
      }
      std::optional<ServiceMethod> getAction() const
      {
         if (action)
            return *action;
         else
            return {};
      }
   };

   struct AuthState
   {
      std::vector<psibase::AccountNumber> accounts;
      std::vector<AuthItem*>              stack;
      AuthMap                             authorized;
      // The accounts that stand as they are, whatever the action
      std::vector<psibase::AccountNumber> direct;

      // Safe to call multiple times
      AuthItem* addRoot(AccountNumber account)
      {
         auto [iter, _] = authorized.try_emplace(AuthKey{account});
         ++iter->second.refs;
         if (!iter->second.queued && !iter->second.authorized)
         {
            stack.push_back(&*iter);
            iter->second.queued = true;
         }
         return &*iter;
      }

      // item must be an external item, and can only be added once
      void addRoot(AuthItem* item)
      {
         stack.push_back(item);
         ++item->second.refs;
         item->second.queued = true;
      }

      void setAuthorized(psibase::AccountNumber account)
      {
         if (!std::ranges::contains(direct, account))
            direct.push_back(account);
         auto [iter, _] = authorized.try_emplace(AuthKey{account});
         if (!iter->second.authorized)
         {
            // The queue isn't set up for removing arbitrary items
            check(!iter->second.queued, "addRoot should be called after setAuthorized");
            setAuthorized(*iter);
         }
      }

      template <auto F>
      void updateChildRefs(AuthItem& self)
      {
         auto handleChildren = [this](const AuthItem& item)
         {
            for (AuthItem* c : item.second.children)
            {
               if ((c->second.*F)())
               {
                  stack.push_back(c);
               }
            }
         };
         // reuse stack, making sure to leave it in the original state
         auto initial = stack.size();
         handleChildren(self);
         while (stack.size() > initial)
         {
            auto item = stack.back();
            stack.pop_back();
            handleChildren(*item);
         }
      }

      void setAuthorized(AuthItem& self)
      {
         check(!self.second.authorized, "Internal error: cannot set authorized again");
         self.second.authorized = true;
         // Add parents to the stack, as their results might have changed
         for (AuthItem* p : self.second.parents)
         {
            if (!p->second.queued && !p->second.authorized && p->second.refs != 0)
            {
               p->second.queued = true;
               stack.push_back(p);
            }
         }
         updateChildRefs<&AuthVertex::decref>(self);
      }
      void getDelegates(AuthItem& self)
      {
         auto delegates = to<AuthInterface>(self.second.authService)
                              .getDlgsSys(self.first.account, self.second.getAction());
         for (auto child : delegates)
         {
            auto [iter, inserted] = authorized.try_emplace(AuthKey{child, self.second.action});
            if (inserted && self.second.action)
            {
               iter->second.action     = self.second.action;
               iter->second.authorized = std::ranges::contains(direct, child);
            }
            if (!iter->second.queued && !iter->second.authorized)
            {
               stack.push_back(&*iter);
               iter->second.queued = true;
            }
            if (iter->second.incref())
            {
               updateChildRefs<&AuthVertex::incref>(*iter);
            }
            iter->second.parents.push_back(&self);
            self.second.children.push_back(&*iter);
         }
      }
      void checkAuth(AuthItem& self)
      {
         self.second.getArgs(accounts);
         if (to<AuthInterface>(self.second.authService)
                 .isAuthSys(self.first.account, accounts, self.second.getAction()))
         {
            setAuthorized(self);
         }
      }
      void run()
      {
         while (!stack.empty())
         {
            auto item = stack.back();
            stack.pop_back();
            item->second.queued = false;
            if (item->second.refs > 0)
            {
               if (item->second.authService == psibase::AccountNumber{})
               {
                  // TODO(cpp-catch-up): asks `accounts::decider`
                  item->second.authService = to<Accounts>().getAuthOf(item->first.account);
                  getDelegates(*item);
               }
               checkAuth(*item);
            }
         }
      }
   };

   void checkRunAsAuth(psibase::AccountNumber     requester,
                       psibase::AccountNumber     sender,
                       ServiceMethod              action,
                       std::vector<ServiceMethod> allowedActions,
                       bool                       matched)
   {
      AuthState             state;
      std::vector<AuthItem> roots;
      roots.reserve(allowedActions.size() + 1);
      if (!matched)
      {
         roots.emplace_back(AuthKey{sender, &action}, AuthVertex{});
         roots.back().second.action = &action;
         state.addRoot(&roots.back());
      }
      for (ServiceMethod& act : allowedActions)
      {
         roots.emplace_back(AuthKey{sender, &act}, AuthVertex{});
         roots.back().second.action = &act;
         state.addRoot(&roots.back());
      }
      state.setAuthorized(requester);
      state.run();
      for (const auto& item : roots)
      {
         if (!item.second.authorized)
         {
            abortMessage("runAs: caller is not authorized");
         }
      }
   }

   std::vector<char> Transact::runAs(psibase::Action            action,
                                     std::vector<ServiceMethod> allowedActions)
   {
      auto requester = getSender();

      auto statusTable    = open<TransactStatusTable>(KvMode::read);
      auto statusIdx      = statusTable.getIndex<0>();
      auto transactStatus = statusIdx.get(std::tuple{});

      if constexpr (enable_print)
      {
         psibase::writeConsole(getSender().str() + "@transact->runAs(" + action.sender.str() + "@" +
                               action.service.str() + "->" + action.method.str() + ")\n");
         if (!allowedActions.empty())
         {
            psibase::writeConsole("Allowed actions: \n");
            for (auto& a : allowedActions)
               psibase::writeConsole(" - " + a.service.str() + "->" + a.method.str() + "\n");
         }
      }
      auto _ = recurse();

      if (transactStatus && transactStatus->enforceAuth)
      {
         // TODO(cpp-catch-up): asks `accounts::decider`; the base of a
         // held sub-account is not taken unasked
         auto authService = to<Accounts>().getAuthOf(action.sender);

         if (requester != authService && requester != action.sender &&
             requester != action.sender.base())
         {
            bool matched = false;
            {
               auto it = runAsMap.lower_bound(RunAsKey{action.sender, requester, {}, {}});
               while (it != runAsMap.end() &&  //
                      it->first.sender == action.sender && it->first.authorizedSender == requester)
               {
                  if (it->second &&  //
                      (!it->first.receiver.value || it->first.receiver == action.service) &&
                      (!it->first.method.value || it->first.method == action.method))
                  {
                     matched = true;
                     break;
                  }
                  ++it;
               }
            }

            checkRunAsAuth(requester, action.sender, ServiceMethod{action.service, action.method},
                           allowedActions, matched);
         }  // if (requester != authService)
      }  // if(enforceAuth)

      for (auto& a : allowedActions)
         ++runAsMap[{action.sender, action.service, a.service, a.method}];

      auto result = call(action);

      for (auto& a : allowedActions)
         --runAsMap[{action.sender, action.service, a.service, a.method}];

      return result;
   }  // Transact::runAs

   bool Transact::isAuth(std::vector<AuthTarget>             actions,
                         std::vector<psibase::AccountNumber> authorizers)
   {
      AuthState              state;
      std::vector<AuthItem>  actionRoots;
      std::vector<AuthItem*> roots;
      roots.reserve(actions.size());
      // reserve is required, because the address needs to be stable
      actionRoots.reserve(actions.size());
      for (auto account : authorizers)
      {
         state.setAuthorized(account);
      }
      for (auto& target : actions)
      {
         if (std::ranges::contains(authorizers, target.sender))
         {
            // If the sender is in the authorizers, it directly counts
            // as authorization regardless of whether the target includes
            // an action or not.
         }
         else if (target.action)
         {
            auto& item =
                actionRoots.emplace_back(AuthKey{target.sender, &*target.action}, AuthVertex{});
            item.second.action = &*target.action;
            state.addRoot(&item);
            roots.push_back(&item);
         }
         else
         {
            roots.push_back(state.addRoot(target.sender));
         }
      }
      state.run();
      for (const auto& item : roots)
      {
         if (!item->second.authorized)
         {
            return false;
         }
      }
      return true;
   }

   static std::span<const char>  trxData;
   psio::pssz_view<Transaction> Transact::getTransaction() const
   {
      check(trxData.data() != nullptr, "No transaction");
      return psio::pssz_view<Transaction>(trxData);
   }

   bool Transact::isTransaction() const
   {
      return trxData.data() != nullptr;
   }

   psibase::BlockHeader Transact::currentBlock() const
   {
      return getStatus().current;
   }

   psibase::BlockHeader Transact::headBlock() const
   {
      auto& stat = getStatus();
      check(stat.head.has_value(), "head does not exist yet");
      return stat.head->header;
   }

   psibase::SigningHead Transact::signingHead()
   {
      return SystemService::signingHead();
   }

   namespace
   {
      // `Tapos::expiration` of a sequenced transaction: its sequence.
      // (The field is 64 bits wide in the header. A sequence that is not
      // above 0 can pass no account's check, and one that is not a 32-bit
      // number is above every block time there will be.)
      std::int64_t sequenceOf(const Tapos& tapos)
      {
         return tapos.expiration.time_since_epoch().count();
      }

      // THE HEADER OF A TRANSACTION (gofractally/psibase#2512): its flags,
      // its time or its sequence's bound, its reference block. Nothing is
      // written here but the list of boot transactions. Returns whether
      // authority is checked.
      //
      // What is NOT checked here: that a sequence is above its account's
      // last (the accounts service, with the write: `Accounts::useTxSeq`),
      // and that a transaction which is not sequenced was not applied
      // before (`recordApplied`).
      bool checkTapos(const Checksum256& id,
                      const Tapos&       tapos,
                      bool               speculative,
                      bool               isStartBlock)
      {
         auto statusTable =
             Transact{}.open<TransactStatusTable>(speculative ? KvMode::read : KvMode::readWrite);
         auto statusIdx    = statusTable.getIndex<0>();
         auto summaryTable = Transact{}.open<BlockSummaryTable>(KvMode::read);
         auto summaryIdx   = summaryTable.getIndex<0>();

         const auto& stat = getStatus();

         check(!(tapos.flags & ~Tapos::valid_flags), "unsupported flags on transaction");
         const bool sequenced = tapos.flags & Tapos::sequenced_flag;
         // Not sequenced: `expiration` is a time, and it has not passed.
         if (!sequenced)
            check(stat.current.time < tapos.expiration, "transaction has expired");
         auto transactStatus = statusIdx.get(std::tuple{});

         std::optional<BlockSummary> summary;
         if (speculative)
            summary = getBlockSummary();  // startBlock() might not have run
         else
            summary = summaryIdx.get(std::tuple<>{});

         if (isStartBlock)
         {
            // The node's own transaction: flags 0, a time one second ahead,
            // no reference block.
            check(!sequenced, "startBlock is not a sequenced transaction");
            check(tapos.expiration <= stat.current.time + hashWindow,
                  "transaction was submitted too early");
            if (summary)
            {
               check(summary->blockNum + 1 >= getStatus().current.blockNum,
                     "startBlock was not run in the previous block");
               check(summary->blockNum + 1 == getStatus().current.blockNum,
                     "startBlock has already been run");
            }
            check(!tapos.refBlockIndex, "tapos must be zero for startBlock");
            return false;
         }
         else
         {
            if (!summary)
            {
               check(!getStatus().head, "startBlock has not been run");
            }
            else
            {
               check(summary->blockNum == getStatus().current.blockNum,
                     "startBlock has not been run");
            }
         }
         // BOOT: the transactions of the first block, which has no block
         // before it, and those the boot named for the blocks after it
         // (`startBoot`). There is no block for them to name. They are not
         // sequenced, and their expiration is not held to `hashWindow`:
         // whoever boots the chain signs them before it runs.
         const bool boot = (transactStatus && transactStatus->bootTransactions) || !summary;
         if (sequenced)
         {
            check(!boot,
                  "a sequenced transaction must name a reference block: there is none during boot");
            // (It may name its block in either form. In the short form it
            // lives 120 blocks, below; in the long form, one block in
            // 8,192, as long as the record holds that block.)
            auto sequence = sequenceOf(tapos);
            check(sequence > 0, "transaction sequence must be above 0");
            auto now      = std::chrono::floor<Seconds>(stat.current.time).time_since_epoch().count();
            check(sequence <= now + std::int64_t{maxSequenceAhead},
                  "transaction sequence is more than " + std::to_string(maxSequenceAhead) +
                      " above the block's time in seconds");
         }
         else if (!boot)
         {
            check(tapos.expiration <= stat.current.time + hashWindow,
                  "transaction was submitted too early: it may expire at most " +
                      std::to_string(hashWindow.count()) + " seconds after the block's time");
         }
         if (transactStatus && transactStatus->bootTransactions)
         {
            auto& bootTransactions = *transactStatus->bootTransactions;
            check(
                !bootTransactions.empty(),
                "fatal error: All boot transactions have been pushed, but finishBoot was not run.");
            check(!tapos.refBlockIndex, namesNoBlock);
            if (!speculative)
            {
               check(id == bootTransactions.front(),
                     "Wrong transaction during boot " + psio::to_ijson(id) +
                         " != " + psio::to_ijson(bootTransactions.front()));
               bootTransactions.erase(bootTransactions.begin());
               statusTable.put(*transactStatus);
            }
            else
            {
               check(std::ranges::contains(bootTransactions, id),
                     "Wrong transaction during boot " + psio::to_ijson(id));
            }
         }
         else if (summary)
         {
            // The index names a block the chain holds in its record of
            // recent blocks (psibase/claims.hpp, namedBlock): the newest
            // one whose number has those low 7 bits, or for an index of
            // 128 or more the newest multiple of 8,192 of that quotient,
            // the chain's first block standing for the multiple 0. That
            // the transaction was signed for THAT block is not looked at
            // here: the block's whole id is part of what its keys signed,
            // and the node checks the proofs with it.
            const auto named = namedBlock(stat.head->header.blockNum, tapos.refBlockIndex);
            check(named.has_value(), namesNoBlock);

            // A SEQUENCED TRANSACTION THAT NAMES ITS BLOCK IN THE SHORT
            // FORM LIVES AS LONG AS THAT BLOCK IS RECENT: the head is at
            // most `sequencedLifetimeBlocks` blocks after it. In the long
            // form its life is the slot's.
            if (sequenced && !(tapos.refBlockIndex & 0x80))
               check(stat.head->header.blockNum - *named <= sequencedLifetimeBlocks,
                     "transaction's reference block is more than " +
                         std::to_string(sequencedLifetimeBlocks) + " blocks old");
         }
         else
         {
            check(!tapos.refBlockIndex, namesNoBlock);
         }
         return transactStatus && transactStatus->enforceAuth;
      }

      // A TRANSACTION THAT IS NOT SEQUENCED IS RECORDED, before anything
      // of it runs: up to `maxExpiredRemoved` rows whose expiration has
      // passed are removed, oldest first; its key present, it is refused;
      // its row is written. See AppliedTrx. The system's own write: the
      // caller has a `SystemStorage` span open.
      [[gnu::noinline]] void recordApplied(const Checksum256& id, const Tapos& tapos)
      {
         auto seconds = tapos.expiration.time_since_epoch().count();
         // (Only a boot transaction can be this far ahead.)
         check(seconds <= std::int64_t{0xffff'ffff}, "transaction expires too far ahead");
         auto table = Transact::Tables(Transact::service, KvMode::readWrite).open<AppliedTrxTable>();
         auto index = table.getIndex<0>();
         auto now   = getStatus().current.time;
         for (int i = 0; i < maxExpiredRemoved; ++i)
         {
            auto it = index.begin();
            if (it == index.end())
               break;
            auto oldest = *it;
            if (TimePointSec{Seconds{oldest.expiration}} > now)
               break;
            table.remove(oldest);
         }
         AppliedTrx row{static_cast<std::uint32_t>(seconds), AppliedTrx::id64(id)};
         check(!index.get(std::tuple{row.expiration, row.id}), "duplicate transaction");
         table.put(row);
      }

      // `gateway`: what a node's gateway told of the transaction, where
      // the caller of `checkFirstAuth` or `execTrx` named one. The auth
      // service is then asked with the bit that says so and with the
      // gateway's sign-in, which may be nobody's. With none it is asked
      // as before: no bit, and no sign-in named.
      //
      // `authService`: the sender's, if the caller has it already (the
      // sender of the first action of a sequenced transaction: the call
      // that checks its sequence returns it).
      void checkAuth(psio::pssz_view<Action>       act,
                     const std::vector<Claim>&     claims,
                     bool                          first,
                     bool                          readOnly,
                     const std::optional<Gateway>& gateway,
                     std::optional<AccountNumber>  knownAuthService = {})
      {
         // TODO(cpp-catch-up): asks `accounts::decider`
         auto authService =
             knownAuthService ? *knownAuthService : to<Accounts>().getAuthOf(act.sender());

         if constexpr (enable_print)
            std::printf("call checkAuthSys on %s for sender account %s\n",
                        authService.str().c_str(), act.sender().unpack().str().c_str());
         Actor<AuthInterface> auth(Transact::service, authService);
         uint32_t             flags = 0;
         // (No billing service is called here: it was told who pays
         // when the transaction was started with it.)
         if (first && !readOnly)
            flags |= AuthInterface::firstAuthFlag;
         if (readOnly)
            flags |= AuthInterface::readOnlyFlag;
         if (gateway)
            flags |= AuthInterface::gatewayFlag;
         // This can execute user defined code, so we must set the timer first
         if (!auth.checkAuthSys(flags, act.sender(), ServiceMethod{act.service(), act.method()},
                                claims,
                                gateway ? gateway->signedIn : std::optional<AccountNumber>{}))
         {
            abortMessage(std::format("Authorization for {} -> {}::{} failed",
                                     act.sender().unpack().str(), act.service().unpack().str(),
                                     act.method().unpack().str()));
         }
      }

      namespace
      {
         // Asserts that the sender is a privileged service.
         void checkPrivilegedSender()
         {
            auto code = Native::tables(KvMode::read).open<CodeTable>().get(getSender());
            check(code && (code->flags & CodeRow::isPrivileged),
                  "operation requires a privileged service");
         }

         // The sender of the currently executing transaction.
         //
         // It is set to the sender of the first action at the start of a transaction, unset when
         // processing is complete.
         std::optional<AccountNumber> trxSender;
      }  // namespace

   }  // namespace
   // `gateway`: what a node's gateway tells of the transaction, or none.
   // ANYBODY MAY ASK, with any gateway: this is a question. It stores
   // nothing and its answer lets nothing through, so the sender is not
   // looked at.
   bool Transact::checkFirstAuth(Checksum256                           id,
                                 psio::pssz_view<psibase::Transaction> trx,
                                 std::optional<Gateway>                gateway)
   {
      check(trx.actions().size() > 0, "transaction has no actions");
      auto _           = recurse();
      // (A sequenced transaction's sequence is not looked at here: nothing
      // is stored by this action, and whether a sequence is used up is a
      // lookup whoever asks can make: `Account::txSequence`.)
      bool enforceAuth = checkTapos(id, trx.tapos(), true, false);
      if (enforceAuth)
         checkAuth(trx.actions().front(), trx.claims().unpack(), true, true, gateway);
      return enforceAuth;
   }

   // Names the service that bills, or none (see `BillingServiceTable`).
   // THE NULL ACCOUNT SAYS NONE, and is the one form of it: it takes the
   // row away, and no row is kept that names nobody. (A chain starts with
   // none; it needs no billing service.) Sent by this account alone:
   // whoever may act as `transact` decides who bills, and no service
   // turns itself on.
   //
   // THE FIRST CALL: a service that is named is called here, once, after
   // the row is written, with the block it is started in. None calls
   // nobody, and the service that billed is not told. What is set already
   // is left as it is: nothing is written and nobody is called.
   //
   // A TRANSACTION OF THIS ONE ACTION, SENT BY THIS ACCOUNT, MAKES NONE OF
   // A TRANSACTION'S CALLS TO A BILLING SERVICE (gofractally/psibase#3478;
   // `isSetBillingService`): a billing service that aborts in its calls
   // cannot stop the transaction that takes it away.
   void Transact::setBillingService(psibase::AccountNumber service)
   {
      check(getSender() == getReceiver(), "Wrong sender");
      auto _ = recurse();

      std::optional<AccountNumber> named;
      if (service != AccountNumber{})
         named = service;
      if (named == billingService())
         return;

      // What the service that billed was not told yet goes with it: the
      // service that comes counts what the chain holds at its own start,
      // and none is told nothing.
      dropUntold();

      auto table = Transact::Tables(Transact::service).open<BillingServiceTable>();
      if (named)
         table.put({*named});
      else
         table.erase({});
      // (before the call: asked from inside its start who bills, the
      // service is told its own account)
      billingServiceCache = named;
      billingServiceRead  = true;
      // The transaction was started with another service, or with none:
      // nobody sets a limit for the rest of it.
      endStretch();
      if (!named)
         return;

      // The start action of the billing interface, with the block it is
      // started in. If it aborts, this action does, and nothing of it is
      // kept: no service is named that did not start.
      const auto& current = getStatus().current;
      to<BillingInterface>(*named).startBilling(
          BillingInit{.blockNum = current.blockNum, .blockTime = current.time});

      // The service is told from HERE on, the return of its start action:
      // what the transaction stored up to here is not told at its
      // end. A service that counts what the chain holds counts it
      // in its start, with the row that names it and the rows it writes
      // there itself. So its count and what it is told meet at this
      // reading, wherever an installer cuts its list into transactions.
      if (storageWindow.open)
      {
         auto sections              = storageWindow.sections;
         storageWindow              = {};
         storageWindow.open         = true;
         storageWindow.start        = getStorageUsage();
         storageWindow.sectionStart = storageWindow.start;
         storageWindow.actionStart  = storageWindow.start;
         storageWindow.sections     = sections;
         // (Nor what the root actions before this one stored.)
         storedByAction.clear();
      }
   }

   // The service that bills, or the null account where none is named
   psibase::AccountNumber Transact::getBillingService()
   {
      return billingService().value_or(AccountNumber{});
   }

   // Sets the default run limit, in nanoseconds (see `RunLimitTable`).
   // Sent by this account alone, as `setBillingService` is. A limit under
   // the least is refused: every transaction is given the default, the one
   // that sets it again too, and a chain whose default cuts every
   // transaction could not be given another.
   void Transact::setRunLimit(std::uint64_t nanoseconds)
   {
      check(getSender() == getReceiver(), "Wrong sender");
      check(nanoseconds >= leastRunLimitNs, "the default run limit is at least 50 ms");
      Transact::Tables(Transact::service).open<RunLimitTable>().put({nanoseconds});
   }

   std::uint64_t Transact::getRunLimit()
   {
      return runLimit();
   }

   // THE ONE CALL BACK OF A BILLING SERVICE: other limits for the
   // transaction being run, in the place of those it answered
   // `startTransaction` with. An absent `runNs` is the default run limit
   // again. Taken from the service the transaction was started with, and
   // from nobody else: not from a service `setBillingService` named in
   // this transaction, and from nobody in a transaction no billing service
   // was started in. Taken between the return of `startTransaction` and
   // the call of `endTransaction` only. No value is refused; the answer is
   // the limits in force after the call.
   TransactionLimits Transact::setTransactionLimits(TransactionLimits limits)
   {
      check(startedWith && *startedWith == getSender(), "Wrong sender");
      check(inStretch, "no transaction was started");
      auto runNs = limits.runNs ? *limits.runNs : runLimit();
      raw::setMaxCpuTime(runNs);
      return TransactionLimits{.runNs = runNs};
   }

   namespace
   {
      std::vector<AccountNumber> remainingWork;
   }

   void Transact::setWork(bool work)
   {
      auto sender = getSender();
      if (work)
      {
         if (!std::ranges::contains(remainingWork, sender))
            remainingWork.push_back(sender);
      }
      else
      {
         std::erase(remainingWork, sender);
      }
   }

   // What the actions of the transaction returned, one entry per action in
   // order; empty if none of them returned anything (the common case, which
   // then costs nothing). This is the result of a transaction: it does not
   // depend on a trace being kept (gofractally/psibase#2311).
   using ActionResults = std::vector<std::vector<char>>;

   // The senders of the top-level actions of the transaction being
   // processed, one entry per action in action order (an account as often
   // as it sent), and the transaction's id
   static std::vector<AccountNumber> appliedSenders;
   static Checksum256                appliedId;

   // Tells the accounts a transaction was applied as that it was: the
   // history event TransactionApplied. It is called once the transaction
   // has been processed, by whoever called processTransactionImpl and not
   // inside it: a service has 8 KB of stack, and packing the event on top
   // of that function's frame does not fit.
   //
   // EVERY DISTINCT SENDER IS TOLD, ONCE (gofractally/psibase#2720). An
   // event names at most maxUiEventAudience accounts, so the distinct
   // senders, in action order by first occurrence, are told 64 to an event:
   // as many events as that takes, each with the transaction's id, and
   // every sender in exactly one of them. (Cut at the first 64, whoever
   // holds a key of an account and of 64 others could have a transaction
   // applied as that account without it being told.) The Rust service
   // does the same, line for line (service-rs: announce_applied); the
   // number of events is counted against the block's limit, so it is a
   // rule of consensus.
   //
   // The senders are told apart by sorting, not by looking each one up in
   // the list of those seen: a transaction may have as many senders as its
   // size allows, and this stays n log n.
   [[gnu::noinline]] static void announceApplied()
   {
      if (appliedSenders.empty())
         return;
      // (sender, place of the action): sorted, the first action of each
      // sender is the first of its entries
      std::vector<std::pair<std::uint64_t, std::uint32_t>> order;
      order.reserve(appliedSenders.size());
      for (std::uint32_t i = 0; i < appliedSenders.size(); ++i)
         order.push_back({appliedSenders[i].value, i});
      appliedSenders.clear();
      std::sort(order.begin(), order.end());
      order.erase(std::unique(order.begin(), order.end(),
                              [](const auto& a, const auto& b) { return a.first == b.first; }),
                  order.end());
      // Back in action order
      std::sort(order.begin(), order.end(),
                [](const auto& a, const auto& b) { return a.second < b.second; });
      for (std::size_t start = 0; start < order.size(); start += maxUiEventAudience)
      {
         auto     end = std::min(order.size(), start + maxUiEventAudience);
         Audience who;
         who.readers.reserve(end - start);
         for (std::size_t i = start; i < end; ++i)
            who.readers.push_back(AccountNumber{order[i].first});
         Transact{}.emit().history().applied(who, appliedId);
      }
   }

   // Asks the event indexer for the merkle root of the events and writes it
   // into the status row. On its own and not inlined, for the same reason as
   // announceApplied: the status row is large (it holds up to four consensus
   // records), a copy of it and the optional it comes in are two of them, and
   // in processTransactionImpl's frame they would be on the stack under
   // everything that function calls, the check of authority among it.
   //
   // THE SYSTEM'S OWN WRITE, and the last thing of a transaction: nothing
   // of a billing service runs after it, so no code of one can emit an
   // event the saved root does not cover. The indexer stores the block's
   // merkle tree, which has grown by the transaction's merkle events, and
   // this runs after the transaction was ended with the billing service
   // (`endTransaction`), so nobody is charged for it
   // (gofractally/psibase#2437: the user's storage is what was counted up
   // to the return of its last action; see `keepUntold`). The tree is the
   // block's and is emptied at the next block's start; what a merkle
   // event should cost its sender is gofractally/psibase#2405's to say.
   [[gnu::noinline]] static void saveEventMerkleRoot(AccountNumber indexer)
   {
      auto mroot       = to<EventIndexerInterface>(indexer).saveMerkle();
      auto statusTable = Native::tables().open<StatusTable>();
      auto status      = statusTable.get({}).value();
      status.current.eventMerkleRoot = mroot;
      statusTable.put(status);
   }

   // THE GAS A TRANSACTION STATES FOR THE CHECKS OF ITS CLAIMS, in the
   // units a run is counted in: what its sender is billed for them,
   // whatever the checks used (doc/consensus/claims-build.md, 4.7). It is
   // the library's reading of the header's 16 bits (claim_gas::gas) under
   // the pair the node held the transaction to, the one in force at the
   // block it names (claim_gas::inForce, by that block's number:
   // namedBlock, which reads no row). The record is read here BEFORE THE
   // TRANSACTION'S ACTIONS RUN (the figure is handed in
   // `startTransaction`), as the node read it before the transaction ran:
   // the two agree, and an action of the transaction that changes the pair
   // changes neither reading. As the Rust build works it out
   // (`stated_proof_gas`, service-rs/src/state.rs).
   //
   // A transaction with no claim states nothing: 0, and no row is read
   // for it.
   static std::uint64_t statedProofGas(const Tapos& tapos, const std::vector<Claim>& claims)
   {
      if (claims.empty())
         return 0;
      // (`checkTapos` has refused a transaction that names no block)
      const auto& stat = getStatus();
      check(stat.head.has_value(), namesNoBlock);
      const auto named = namedBlock(stat.head->header.blockNum, tapos.refBlockIndex);
      check(named.has_value(), namesNoBlock);
      return claim_gas::gas(claim_gas::inForce(claimGasRecord(), named).limit, tapos.claimBudget);
   }

   // `gateway`: what a node's gateway told of the transaction (see
   // `checkAuth`); none for a transaction of a block.
   static ActionResults processTransactionImpl(
       psio::pssz_view<psio::shared_pssz<psibase::Transaction>> arg,
       bool                                                          speculative,
       const std::optional<Gateway>&                                 gateway)
   {
      ActionResults results;
      std::size_t   actionIndex = 0;
      auto t = arg.bytes();
      // Canonical, and no members this build does not know: they would be
      // part of the transaction's id and ignored by its execution.
      check(psio::validate_strict<Transaction>(psio::pssz{}, t).ok(),
            "transaction has invalid format");
      trxData  = t;
      // A reading kept from an earlier transaction is not this one's: every
      // node must read the row at the same point, whether or not it runs
      // transactions in one instance of this service.
      billingServiceRead = false;
      endStretch();
      // FIRST READING of what the execution has stored
      // (gofractally/psibase#2437): before anything of this transaction
      // has run or written. See StorageWindow.
      const auto opened = openStorageWindow();
      auto trx = psio::pssz_view<Transaction>(t);
      auto id  = sha256(t.data(), t.size());

      check(trx.actions().size() > 0, "transaction has no actions");

      trxSender = trx.actions()[0].sender();

      // unpack some fields for convenience
      auto tapos  = trx.tapos().unpack();
      auto claims = trx.claims().unpack();

      auto tables = Transact::Tables(Transact::service, KvMode::readWrite);

      const bool startBlockTrx = isStartBlock(trx);
      // (from here to the end of the transaction `billing()` answers none
      // for these two)
      unbilled         = startBlockTrx || isSetBillingService(trx);
      bool enforceAuth = checkTapos(id, tapos, speculative, startBlockTrx);

      // NO TRANSACTION IS APPLIED TWICE (gofractally/psibase#2512), and
      // that is settled HERE, check and write, before anything of the
      // transaction runs. Nothing a transaction runs can come back to
      // either write: `execTrx` refuses to be entered while a transaction
      // runs, `processTransaction` is the node's alone, and the accounts
      // service stores a sequence for this service only.
      //
      // A transaction that fails takes both writes with it, like every
      // write of its own: it used no sequence and left no row. So does a
      // trial run (`execTrx`): the node runs it in a session it never
      // commits.
      //
      // The node's own start-of-block transaction is neither: nothing can
      // repeat it (`checkTapos`: "startBlock has already been run").
      const bool sequenced = tapos.flags & Tapos::sequenced_flag;
      // The sequenced transaction's first sender's auth service
      std::optional<AccountNumber> firstAuthService;
      if (sequenced)
      {
         // ONE CALL of the accounts service, which the check of authority
         // makes for every transaction to find the auth service: here it
         // also checks the sequence and stores it. One read and one write,
         // at the same size, of a row that is read anyway.
         SystemStorage sys;
         firstAuthService = to<Accounts>().useTxSeq(
             trxSender.value(), static_cast<std::uint32_t>(sequenceOf(tapos)));
      }
      else if (!startBlockTrx)
      {
         SystemStorage sys;
         recordApplied(id, tapos);
      }

      Actor<CpuLimit> cpuLimit(Transact::service, CpuLimit::service, CallFlags::runModeRpc);
      Actor<Accounts> accounts(Transact::service, Accounts::service);

      if (enforceAuth)
      {
         // THE DEFAULT RUN LIMIT IS ARMED HERE (`runLimit`): for every
         // transaction whose authority is checked, before that check. NOT
         // for the transactions of a chain's first block, where an install
         // may be long, and NOT for the node's own transaction at the
         // start of a block: the authority of neither is checked. The
         // billing service, where one is set, may set another limit after
         // this: in its answer to `startTransaction`, and with
         // `setTransactionLimits` while the transaction's actions run. The
         // limit set last holds.
         psibase::raw::setMaxCpuTime(runLimit());
         if (auto service = billing())
         {
            // THE START (`startTransaction`): who pays, the size, the gas
            // stated for the claims, and the block. Under the default run
            // limit, and before any code an account chose has run.
            //
            // The system's own: what a billing service stores in it is no
            // account's. (It may take the payer's fuel escrow here, and
            // bring its figures up to the block being built: it is told
            // of no block's start, and learns the block from this call.)
            SystemStorage    sys;
            const auto&      current = getStatus().current;
            TransactionStart start{.payer     = trxSender.value(),
                                   .actor     = trxSender.value(),
                                   .netBytes  = static_cast<std::uint32_t>(t.size()),
                                   .claimGas  = statedProofGas(tapos, claims),
                                   .blockNum  = current.blockNum,
                                   .blockTime = current.time};
            startedWith = service;
            // An answer that cannot be read fails the transaction here,
            // in the library's words: it is never taken for "no limit".
            TransactionLimits limits =
                to<BillingInterface>(*service).startTransaction(std::move(start));
            // THE ANSWER IS APPLIED AT ONCE: a limit it names replaces
            // the default; none leaves the default armed.
            if (limits.runNs)
               psibase::raw::setMaxCpuTime(*limits.runNs);
            // From here to the call of `endTransaction` the service may
            // set other limits (`setTransactionLimits`).
            inStretch = true;
         }
      }

      for (auto act : trx.actions())
      {
         if (enforceAuth)
         {
            auto first = psio::bytes(act).data() == psio::bytes(trx.actions()[0]).data();
            checkAuth(act, claims, first, false, gateway,
                      first ? firstAuthService : std::optional<AccountNumber>{});
         }
         if constexpr (enable_print)
            std::printf("call action\n");

         // An element of the transaction's action list, as it is (the
         // transaction was validated)
         if (auto result = psibase::call(act.sender(), act.service(), act.method(), act.rawData(),
                                         CallFlags::none);
             !result.empty())
         {
            results.resize(actionIndex + 1);
            results[actionIndex] = std::move(result);
         }
         ++actionIndex;
         // A READING AFTER EACH ROOT ACTION: what it stored is settled
         // for its own net (gofractally/psibase#2445).
         storedByAction.push_back(closeRootAction());
      }
      if (!results.empty())
         results.resize(actionIndex);

      // The last action has returned: the window is closed. What it held,
      // less the system's spans, was told action by action above. The
      // callbacks below and the end of the transaction are the system's.
      auto stored   = closeStorageWindow();
      auto closedAt = stored.windowEnd;

      // Who is told it was applied (gofractally/psibase#2311): see
      // announceApplied
      appliedId = id;
      appliedSenders.clear();
      for (auto act : trx.actions())
      {
         AccountNumber sender = act.sender();
         if (sender != AccountNumber{})
            appliedSenders.push_back(sender);
      }

      if (auto callbacks =
              tables.open<CallbacksTable>().getIndex<0>().get(CallbackType::onTransaction))
      {
         for (const auto& act : callbacks->actions)
         {
            psibase::call(act);
         }
      }

      check(!trx.actions().empty(), "transaction must have at least one action");
      // THE END (`endTransaction`), with the billing service that is named
      // NOW: an action of the transaction may have set the service, or
      // another, or none. A boot's transaction is ended too, though it was
      // never started. `told` is the last reading that service is told of:
      // the one taken before its end is called.
      std::optional<StorageUsage> told;
      if (auto service = billing())
      {
         // What nobody was told of yet (`StartBytesTable`): handed on
         // here, with the system's bytes. The row is taken away before the
         // reading, which so holds its removal.
         const auto untold = takeUntold();
         // THE LAST READING BEFORE THE END. What the system stored after
         // the window, up to here: on the capacity curve, and nobody's
         // charge.
         const auto reading = getStorageUsage();
         add(stored.system, since(reading, closedAt));
         add(stored.system, untold);
         // THE SERVICES THAT RAN: the node's own count of the accounts
         // this execution has called so far (gofractally/psibase#3275),
         // asked ONCE a transaction and only here, where a billing service
         // is named. Nothing is written for it and nothing is kept. (Each
         // service whose code ran in the transaction's own run mode, once:
         // this one, the auth services and the billing service's start
         // among them. What the end itself calls is not in it.)
         auto called = calledServices();
         // THE CLOCK, only where this same service was started in this
         // transaction: where it was not, nobody is billed for the run,
         // the clock is not read, and no answer of it is recorded in the
         // block. (Read last: what is above is part of the time billed.)
         std::uint64_t cpuNs = 0;
         if (startedWith && startedWith == billingService())
         {
            std::chrono::nanoseconds cpuUsage = cpuLimit.getCpuTime();
            cpuNs                             = static_cast<std::uint64_t>(cpuUsage.count());
         }
         // The stretch of `setTransactionLimits` ends with this call.
         inStretch = false;
         to<BillingInterface>(*service).endTransaction(
             TransactionUsage{.cpuNs          = cpuNs,
                              .systemStored   = stored.system,
                              .storedByAction = storedByAction,
                              .calledServices = std::move(called)});
         // THE END IS THE LAST CALL OF A TRANSACTION: no reading follows
         // it and nobody is called. What the end itself stored is nobody's
         // charge, and is told with the next end (below).
         told = reading;
      }

      // THE ROOT OF THE EVENT TREE IS SAVED LAST: after the end, so that an
      // event of the proven kind a billing service emitted while it
      // settled is under the root, and after everything of the billing
      // service, so that none of its code can run into the refusal of an
      // event emitted after the save.
      if (auto eventIndexer = tables.open<EventIndexerTable>().get({}))
         saveEventMerkleRoot(eventIndexer->service);

      // What was stored after the last reading the billing service was
      // told (what its end stored, and the save): kept for the next end,
      // which hands it on in `systemStored`. And all of the node's own
      // transaction at a block's start, which told no billing service
      // anything.
      if (told)
         keepUntold(*told);
      else if (startBlockTrx)
         keepUntold(opened);

      trxData = std::span<const char>{};
      trxSender.reset();
      unbilled = false;
      endStretch();

      if (!remainingWork.empty())
         abortMessage(std::format("Work not completed: {}", remainingWork[0].str()));
      return results;
   }

   // `gateway`: as for `checkFirstAuth`. Every sender of the transaction
   // is asked about with it, not the first alone.
   void Transact::execTrx(psio::pssz_view<psio::shared_pssz<psibase::Transaction>> transaction,
                          bool                                                          speculative,
                          std::optional<Gateway>                                        gateway)
   {
      check(trxData.data() == nullptr, "Cannot reenter execTrx");
      auto sender = getSender();
      check(sender == AccountNumber{} || sender == RTransact::service, "Wrong sender");
      auto _ = recurse();
      processTransactionImpl(transaction, speculative, gateway);
   }

#ifndef PSIBASE_GENERATE_SCHEMA

   // Native code calls this on the Transact account
   //
   // All transactions pass through this function, so it's critical
   // for chain operations. A bug here can stop any new transactions
   // from entering the chain, including transactions which try to
   // fix the problem.
   //
   // TODO: reconsider which functions, if any, are direct exports
   //       instead of going through dispatch
   //
   // Its arguments are a packed ProcessTransactionArgs, which the node
   // placed through psibase_alloc. Not through dispatch: no re-entry guard
   // is set and the sender stays 0.
   extern "C" [[clang::export_name("processTransaction")]] void processTransaction(
       const char*   argsPtr,
       std::uint32_t argsLen)
   {
      if constexpr (enable_print)
         std::printf("processTransaction\n");

      // TODO: subjective mitigation hooks
      // TODO: limit charged CPU & NET which can go into a block
      psibase::EntryArguments given{argsPtr, argsLen};
      std::span<const char>   packedArgs = given.bytes();
      check(psio::validate_pssz<ProcessTransactionArgs>(packedArgs).ok(),
            "invalid arguments of processTransaction");
      auto args                   = psio::pssz_view<ProcessTransactionArgs>(packedArgs);
      psibase::internal::receiver = Transact::service;
      // The result of this call is the result of the transaction.
      // NO GATEWAY: a block's transaction is asked about as it always
      // was, on every node the same.
      auto results = processTransactionImpl(args.transaction(), false, std::nullopt);
      // Only here, where a block's transactions are applied: execTrx is a
      // trial run, which is in no block and may not emit.
      announceApplied();
      if (!results.empty())
         setRetval(results);
   }

#endif

}  // namespace SystemService

PSIBASE_DISPATCH(SystemService::Transact)
