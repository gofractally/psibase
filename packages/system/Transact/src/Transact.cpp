#include <algorithm>
#include <optional>
#include <psibase/UiEvent.hpp>
#include <psibase/dispatch.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/AuthAny.hpp>
#include <services/system/CpuLimit.hpp>
#include <services/system/RTransact.hpp>
#include <services/system/SetCode.hpp>
#include <services/system/Transact.hpp>
#include <services/system/VirtualServer.hpp>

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
      // Whether resource monitoring is on, as read once in this transaction:
      // each reading is a call to open the table, which a traced transaction
      // records. Only `resMonitoring` changes the row, and it sets this.
      std::optional<bool> resMonitoringCache;

      bool resMonitoringEnabled()
      {
         if (!resMonitoringCache)
         {
            auto table  = Transact::Tables(Transact::service).open<ResMonitoringConfigTable>();
            auto config = table.get({});
            resMonitoringCache = config && config->enabled;
         }
         return *resMonitoringCache;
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
      //            on its own account (`SystemStorage`): telling the
      //            resource service who pays, which may take the payer's
      //            fuel escrow and make its credit row, the charge for
      //            bandwidth, and what the resource service brackets
      //            itself (`systemWrite`), again the taking of an escrow.
      //
      // The user's is the window less the system's: every write of the
      // transaction's actions and of the checks of their authority, which
      // run code the accounts chose. It is told ROOT ACTION BY ROOT ACTION
      // (gofractally/psibase#2445): a reading when each action of the
      // transaction has returned (`closeRootAction`), so one more reading
      // per action and no call of any service; what an action stored is
      // what the window gained since the action before it returned, less
      // the system's spans in between. The resource service settles each
      // action's net in order, as a use of disk or a free. Everything after the window (the
      // record of the transaction, the callbacks, settlement, the event
      // merkle root) is the system's: it is counted up to settlement and
      // told to the resource service apart, which accounts it on the
      // capacity curve and charges nobody.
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

      void openStorageWindow()
      {
         storageWindow       = {};
         storageWindow.open  = true;
         storageWindow.start = getStorageUsage();
         storageWindow.actionStart = storageWindow.start;
         storedByAction.clear();
      }

      // A root action has returned: what it stored (with the check of its
      // authority, and for the first one whatever of the transaction came
      // before it), less the system's spans inside it. The next root
      // action begins at this reading.
      StorageUsage closeRootAction()
      {
         auto now = getStorageUsage();
         if (storageWindow.sections > 0)
         {
            // A span the resource service has open is the system's up to
            // here, and goes on.
            add(storageWindow.system, since(now, storageWindow.sectionStart));
            storageWindow.sectionStart = now;
         }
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
         check(storageWindow.sections > 0, "no system write is active");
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

      // What a settled transaction stored on the system's account (the
      // user's part is told action by action: `closeRootAction`)
      struct StoredByTransaction
      {
         StorageUsage system;
         StorageUsage windowEnd;
      };

      // Closes the window, at the return of the last action. A span the
      // resource service left open is closed with it.
      StoredByTransaction closeStorageWindow()
      {
         auto now = getStorageUsage();
         if (storageWindow.sections > 0)
            add(storageWindow.system, since(now, storageWindow.sectionStart));
         StoredByTransaction result;
         result.system    = storageWindow.system;
         result.windowEnd = now;
         storageWindow = {};
         return result;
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
      auto      native = Native::tables(KvMode::write);
      ConfigRow config;
      native.open<ConfigTable>().put(config);
      WasmConfigRow wasmConfig;
      native.open<transactionWasmConfigTable>().put(wasmConfig);
      native.open<proofWasmConfigTable>().put(wasmConfig);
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

      // Add head block to BlockSummaryTable; processTransaction uses it to
      // verify TAPoS on transactions.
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

      if (resMonitoringEnabled())
      {
         auto _ = recurse();
         to<VirtualServer>().notifyBlock(stat.current.blockNum);
      }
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
      Transact::Tables(Transact::service).open<EventIndexerTable>().put({service});
   }

   // THE TWO AUTHORITIES OF AN ACCOUNT (gofractally/psibase#2593), and
   // which of them an action is for. Held here, in one place.
   namespace
   {
      // One read of the accounts service's owner table: a row only where
      // an owner is set. Opened by this service itself: it is privileged,
      // and the row is another service's.
      std::optional<AccountNumber> ownerRowOf(AccountNumber account)
      {
         using AccountsTables =
             ExternTables<AccountsStatusTable, AccountTable, FrozenTable, OwnerTable>;
         auto row = AccountsTables{UniqueKvHandle{kvOpen(
                                       DbId::service, psio::encode(psio::key{}, Accounts::service),
                                       KvMode::read)}}
                        .open<OwnerTable>()
                        .get(account);
         if (row)
            return row->authService;
         return {};
      }

      // THE OWNER-LEVEL ACTIONS of an account, when it is the sender. Told
      // from the action and the account's manager alone, which the
      // account's row gives: no read of the owner row.
      //   1. accounts::setManager
      //   2. accounts::setOwner
      //   3. transact::runAs
      //   4. any action sent to the account's manager
      //   5. any action sent to setcode: an account's code speaks as the
      //      account, so setting it (or consenting to it, or staging it)
      //      is its owner's
      // (An action sent to the account's OWNER, where that is another
      // service, is not told here: that service asks `authorizedAsOwner`.)
      //
      // `service` and `method` may be the pattern of a consent
      // (`allowedActions` of runAs), where the null name stands for any: a
      // pattern that COVERS an owner-level action is owner-level.
      bool isOwnerLevel(AccountNumber manager, AccountNumber service, MethodNumber method)
      {
         if (service == AccountNumber{})
            return true;
         if (service == Accounts::service)
         {
            if (method == MethodNumber{} || method == MethodNumber{"setManager"} ||
                method == MethodNumber{"setOwner"})
               return true;
         }
         else if (service == Transact::service)
         {
            if (method == MethodNumber{} || method == MethodNumber{"runAs"})
               return true;
         }
         else if (service == SetCode::service)
         {
            return true;
         }
         return service == manager;
      }

      // THE AUTHORITY THE ACTION NOW RUNNING WAS LET THROUGH BY: the
      // top-level action of the transaction, or the action of the innermost
      // `runAs`. In this instance's memory, for `authorizedAsOwner`.
      enum class ApprovedBy : std::uint8_t
      {
         // Neither of the two below
         other,
         // The sender's manager, asked as a manager, and the owner row was
         // not read: it is the owner too if the account has no owner row.
         manager,
         // The sender's owner: asked with the owner flag, or through its
         // `isAuthSys` for an owner-level action or after the manager's
         // no, or the manager of an account known to have no owner row.
         owner,
      };
      struct RunningAuthority
      {
         AccountNumber sender;
         AccountNumber service;
         ApprovedBy    by = ApprovedBy::other;
      };
      RunningAuthority runningAuthority;
   }  // namespace

   struct RunAsKey
   {
      AccountNumber sender;
      AccountNumber authorizedSender;
      AccountNumber receiver;
      MethodNumber  method;

      friend auto operator<=>(const RunAsKey&, const RunAsKey&) = default;
   };
   // A consent in force: how many times it was given, and how many of
   // those with the sender's owner's authority. One given with the
   // manager's alone covers no owner-level action.
   struct RunAsConsent
   {
      uint32_t count   = 0;
      uint32_t byOwner = 0;
   };
   boost::container::flat_map<RunAsKey, RunAsConsent> runAsMap;

   // WHO STANDS BEHIND AN ACCOUNT, AND AT WHICH LEVEL
   // (gofractally/psibase#2593). A vertex is an account asked about at one
   // of two levels:
   //
   //   as an OWNER:   its owner's service is asked (its manager's, where
   //                  it set no owner), and the accounts that service
   //                  names must stand behind it as owners too;
   //   as a MANAGER:  its manager's service is asked, and the accounts it
   //                  names stand behind it as managers; if that fails and
   //                  the account set an owner that is another service,
   //                  the owner's service is asked, and the accounts IT
   //                  names must stand behind it as owners.
   //
   // An owner-level action of an account asks about it as an owner, any
   // other as a manager: the level, once the owner's, stays the owner's
   // all the way down a chain, so nowhere along it does a manager decide
   // what is an owner's. (`isAuthSys` carries no level: the level is in
   // which service is asked, and about whom.)
   //
   // THE ACTION ASKED ABOUT IS PUT TO EVERY ACCOUNT ALONG THE CHAIN, as an
   // auth service that forwards a top-level question passes it on: a
   // service that has two thresholds of its own (auth-sig's keys,
   // auth-multi's numbers) tells them by the action. A vertex is therefore
   // an account at a level FOR ONE ROOT'S ACTION.
   struct AuthKey
   {
      psibase::AccountNumber account;
      bool                   owner = false;
      // The root's action (by its place: one root, one action)
      const ServiceMethod* action = nullptr;
      friend auto          operator<=>(const AuthKey&, const AuthKey&) = default;
   };
   struct AuthVertex;
   using AuthItem = std::pair<const AuthKey, AuthVertex>;
   using AuthMap  = std::map<AuthKey, AuthVertex>;
   struct AuthVertex
   {
      // The auth services asked about this vertex, in order (see above)
      psibase::AccountNumber authService[2] = {};
      // The delegates of both; `childService[i]`: which of the two named
      // `children[i]`.
      std::vector<AuthItem*>    parents;
      std::vector<AuthItem*>    children;
      std::vector<std::uint8_t> childService;
      // The services above were looked up
      bool resolved = false;
      // Made for one action of one account (a root): its level is told
      // from the action. Any other vertex has the level of its key.
      bool root = false;
      // The account stands behind the question itself, but only as a
      // manager does, and is asked about as an owner, and set no owner:
      // its own service is asked whether the account suffices
      // (`isAuthSys(account, [account, ...], action)`), not taken at its
      // word.
      bool selfStands = false;
      // Asked about as an owner: the key's level, or, for a vertex made
      // for one action, whether the action is owner-level
      bool ownerLevel = false;
      // The account set no owner: its manager is its owner
      bool noOwnerRow = false;
      // Authorized by the account's owner (its service, or the account
      // itself where it acts as its own owner)
      bool                 byOwner    = false;
      bool                 authorized = false;
      bool                 queued     = false;
      std::uint16_t        refs       = 0;
      const ServiceMethod* action     = nullptr;
      // Returns true if the refcount becomes zero
      bool decref() { return !authorized && --refs == 0; }
      bool incref() { return !authorized && refs++ == 0; }
      // The authorized delegates that auth service `which` named
      void getArgs(std::vector<AccountNumber>& out,
                   std::uint8_t                which,
                   AccountNumber               account) const
      {
         out.clear();
         if (selfStands)
            out.push_back(account);
         for (std::size_t i = 0; i < children.size(); ++i)
         {
            if (childService[i] == which && children[i]->second.authorized)
            {
               out.push_back(children[i]->first.account);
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
      // The accounts that stand behind the question themselves, and
      // whether as owners too (else as managers: that is an owner's
      // standing only for an account that set no owner)
      std::map<psibase::AccountNumber, bool> direct;

      // Safe to call multiple times
      AuthItem* addRoot(AccountNumber account, bool owner)
      {
         auto [iter, _] = authorized.try_emplace(AuthKey{account, owner, nullptr});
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
         item->second.root = true;
         stack.push_back(item);
         ++item->second.refs;
         item->second.queued = true;
      }

      // Before any root is run
      void setAuthorized(psibase::AccountNumber account, bool asOwnerToo)
      {
         auto [iter, _] = direct.try_emplace(account, asOwnerToo);
         iter->second   = iter->second || asOwnerToo;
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
      // Which auth services are asked about the vertex: one read of the
      // account's row (a call of accounts) and one of its owner row.
      // Returns true if nobody needs asking: the account itself stands
      // behind the question at this level.
      bool getAuthServices(AuthItem& self)
      {
         auto account            = self.first.account;
         auto manager            = to<Accounts>().getAuthOf(account);
         auto owner              = ownerRowOf(account);
         self.second.resolved    = true;
         self.second.noOwnerRow  = !owner;
         self.second.ownerLevel =
             self.second.root && self.second.action
                 ? isOwnerLevel(manager, self.second.action->service, self.second.action->method)
                 : self.first.owner;
         if (auto it = direct.find(account); it != direct.end())
         {
            // In full, or as a manager where a manager is asked for: it
            // stands. (As a manager, a manager's standing is an owner's
            // for an account that set no owner, as at the top level.)
            if (it->second || !self.second.ownerLevel)
            {
               self.second.byOwner = it->second || !owner;
               return true;
            }
            // As a manager where an owner is asked for: an account that
            // set an owner is not its owner, and its owner's service is
            // asked below; one that set none has its own service asked
            // whether the account is enough for THIS action.
            self.second.selfStands = !owner;
         }
         if (self.second.ownerLevel)
         {
            self.second.authService[0] = owner ? *owner : manager;
         }
         else
         {
            self.second.authService[0] = manager;
            if (owner && *owner != manager)
               self.second.authService[1] = *owner;
         }
         return false;
      }
      void getDelegates(AuthItem& self, std::uint8_t which)
      {
         auto delegates = to<AuthInterface>(self.second.authService[which])
                              .getDlgsSys(self.first.account, self.second.getAction());
         // What the owner's service names stands behind the account as an
         // owner; so does everything below a vertex asked about as one.
         bool asOwner = self.second.ownerLevel || which == 1;
         for (auto child : delegates)
         {
            auto [iter, inserted] =
                authorized.try_emplace(AuthKey{child, asOwner, self.second.action});
            iter->second.action = self.second.action;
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
            self.second.childService.push_back(which);
         }
      }
      void checkAuth(AuthItem& self)
      {
         for (std::uint8_t which = 0; which < 2; ++which)
         {
            if (self.second.authService[which] == psibase::AccountNumber{})
               break;
            self.second.getArgs(accounts, which, self.first.account);
            if (to<AuthInterface>(self.second.authService[which])
                    .isAuthSys(self.first.account, accounts, self.second.getAction()))
            {
               self.second.byOwner =
                   which == 1 || self.second.ownerLevel || self.second.noOwnerRow;
               setAuthorized(self);
               break;
            }
         }
      }
      void run()
      {
         while (!stack.empty())
         {
            auto item = stack.back();
            stack.pop_back();
            item->second.queued = false;
            if (item->second.refs > 0 && !item->second.authorized)
            {
               if (!item->second.resolved)
               {
                  if (getAuthServices(*item))
                  {
                     setAuthorized(*item);
                     continue;
                  }
                  getDelegates(*item, 0);
                  if (item->second.authService[1] != psibase::AccountNumber{})
                     getDelegates(*item, 1);
               }
               checkAuth(*item);
            }
         }
      }
   };

   // Aborts unless `requester` stands behind `sender` for `action` (not
   // asked about if `matched`) and for each of `allowed`. Returns whether
   // `action` was authorized through the sender's owner; `allowedByOwner`
   // says the same of each of `allowed`.
   bool checkRunAsAuth(psibase::AccountNumber            requester,
                       psibase::AccountNumber            sender,
                       ServiceMethod                     action,
                       const std::vector<ServiceMethod>& allowed,
                       bool                              matched,
                       std::vector<bool>&                allowedByOwner)
   {
      AuthState             state;
      std::vector<AuthItem> roots;
      roots.reserve(allowed.size() + 1);
      if (!matched)
      {
         roots.emplace_back(AuthKey{sender}, AuthVertex{});
         roots.back().second.action = &action;
         state.addRoot(&roots.back());
      }
      for (const ServiceMethod& act : allowed)
      {
         roots.emplace_back(AuthKey{sender}, AuthVertex{});
         roots.back().second.action = &act;
         state.addRoot(&roots.back());
      }
      // (The requester asks for itself: it stands behind the question in
      // full.)
      state.setAuthorized(requester, true);
      state.run();
      for (const auto& item : roots)
      {
         if (!item.second.authorized)
         {
            abortMessage("runAs: caller is not authorized");
         }
      }
      allowedByOwner.clear();
      for (std::size_t i = matched ? 0 : 1; i < roots.size(); ++i)
         allowedByOwner.push_back(roots[i].second.byOwner);
      return !matched && roots.front().second.byOwner;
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

      // The authority the action runs under (`authorizedAsOwner`). No
      // check of authority: the owner's.
      auto by = ApprovedBy::owner;
      // Which of `allowedActions` are consented to with the sender's
      // owner's authority: only those cover an owner-level action later.
      std::vector<bool> allowedByOwner(allowedActions.size(), true);
      if (transactStatus && transactStatus->enforceAuth)
      {
         by = ApprovedBy::other;
         allowedByOwner.assign(allowedActions.size(), false);
         // WHO NEEDS NO FURTHER AUTHORITY to act as the sender: the sender
         // itself, the account it is a sub-account of, and the sender's
         // owner (its manager, where no owner is set).
         //
         // The sender's MANAGER, where an owner is set that is another
         // service, needs none for what is not owner-level
         // (gofractally/psibase#2593); an owner-level action, or one it
         // asks to be allowed (a pattern that covers one counts), is the
         // owner's to authorize, as it is for any other requester.
         auto manager = to<Accounts>().getAuthOf(action.sender);
         bool free    = false;
         // What is checked, if not everything: `action` itself unless
         // `actionFree`, and these of `allowedActions` (by their places).
         bool                              actionFree = false;
         std::optional<std::vector<size_t>> checkedPlaces;
         if (requester == action.sender)
         {
            // The sender itself. This runAs is the action the account sent
            // (a transaction's action, or the action of a runAs): it runs
            // its action under the authority it was let through by. A
            // runAs the account's CODE requests while another action runs
            // is nobody's authority: code is not the account's owner.
            free = true;
            if (runningAuthority.sender == action.sender &&
                runningAuthority.service == Transact::service)
            {
               // (What it consents to must be known now: the manager's
               // approval is the owner's only where no owner is set.)
               if (runningAuthority.by == ApprovedBy::manager && !allowedActions.empty())
                  runningAuthority.by =
                      ownerRowOf(action.sender) ? ApprovedBy::other : ApprovedBy::owner;
               by = runningAuthority.by;
            }
            allowedByOwner.assign(allowedActions.size(), by == ApprovedBy::owner);
         }
         else if (requester == action.sender.base())
         {
            free = true;
            by   = ApprovedBy::owner;
            allowedByOwner.assign(allowedActions.size(), true);
         }
         else
         {
            auto owner = ownerRowOf(action.sender);
            if (requester == (owner ? *owner : manager))
            {
               free = true;
               by   = ApprovedBy::owner;
               allowedByOwner.assign(allowedActions.size(), true);
            }
            else if (requester == manager)
            {
               actionFree = !isOwnerLevel(manager, action.service, action.method);
               checkedPlaces.emplace();
               for (std::size_t i = 0; i < allowedActions.size(); ++i)
                  if (isOwnerLevel(manager, allowedActions[i].service, allowedActions[i].method))
                     checkedPlaces->push_back(i);
               free = actionFree && checkedPlaces->empty();
            }
         }

         if (!free)
         {
            bool ownerLevel = isOwnerLevel(manager, action.service, action.method);
            // A consent in force covers the action: an owner-level action
            // only if the consent was given with the owner's authority.
            bool matched        = actionFree;
            bool matchedByOwner = false;
            if (!matched)
            {
               auto it = runAsMap.lower_bound(RunAsKey{action.sender, requester, {}, {}});
               while (it != runAsMap.end() &&  //
                      it->first.sender == action.sender && it->first.authorizedSender == requester)
               {
                  if ((!it->first.receiver.value || it->first.receiver == action.service) &&
                      (!it->first.method.value || it->first.method == action.method))
                  {
                     if (it->second.byOwner)
                        matched = matchedByOwner = true;
                     else if (it->second.count && !ownerLevel)
                        matched = true;
                  }
                  ++it;
               }
            }

            std::vector<ServiceMethod> checked;
            if (checkedPlaces)
            {
               for (auto place : *checkedPlaces)
                  checked.push_back(allowedActions[place]);
            }
            std::vector<bool> checkedByOwner;
            bool actionByOwner =
                checkRunAsAuth(requester, action.sender,
                               ServiceMethod{action.service, action.method},
                               checkedPlaces ? checked : allowedActions, matched, checkedByOwner);
            if (checkedPlaces)
            {
               for (std::size_t i = 0; i < checkedPlaces->size(); ++i)
                  allowedByOwner[(*checkedPlaces)[i]] = checkedByOwner[i];
            }
            else
               allowedByOwner = std::move(checkedByOwner);
            if (actionByOwner || matchedByOwner)
               by = ApprovedBy::owner;
         }  // if (!free)
      }  // if(enforceAuth)

      for (std::size_t i = 0; i < allowedActions.size(); ++i)
      {
         auto& consent = runAsMap[{action.sender, action.service, allowedActions[i].service,
                                   allowedActions[i].method}];
         ++consent.count;
         if (allowedByOwner[i])
            ++consent.byOwner;
      }

      auto outer       = runningAuthority;
      runningAuthority = {action.sender, action.service, by};
      auto result      = call(action);
      runningAuthority = outer;

      for (std::size_t i = 0; i < allowedActions.size(); ++i)
      {
         auto& consent = runAsMap[{action.sender, action.service, allowedActions[i].service,
                                   allowedActions[i].method}];
         --consent.count;
         if (allowedByOwner[i])
            --consent.byOwner;
      }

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
      // AN AUTHORIZER STANDS BEHIND THE QUESTION AS A MANAGER: whoever
      // collected the authorizers (an approval is a routine action) knows
      // no more of them. That is an owner's standing only for an account
      // that set no owner.
      for (auto account : authorizers)
      {
         state.setAuthorized(account, false);
      }
      for (auto& target : actions)
      {
         if (target.action)
         {
            auto& item         = actionRoots.emplace_back(AuthKey{target.sender}, AuthVertex{});
            item.second.action = &*target.action;
            state.addRoot(&item);
            roots.push_back(&item);
         }
         else
         {
            // No action named: any action, so as an owner
            roots.push_back(state.addRoot(target.sender, true));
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

   bool Transact::authorizedAsOwner(psibase::AccountNumber account)
   {
      if (runningAuthority.sender != account || runningAuthority.service != getSender())
         return false;
      if (runningAuthority.by == ApprovedBy::manager)
      {
         // The manager approved, and nothing was read to know whether the
         // account has an owner besides: read now, once.
         runningAuthority.by = ownerRowOf(account) ? ApprovedBy::other : ApprovedBy::owner;
      }
      return runningAuthority.by == ApprovedBy::owner;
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

   std::pair<uint8_t, uint32_t> Transact::headTapos()
   {
      return SystemService::headTapos();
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
            check(!tapos.refBlockIndex && !tapos.refBlockSuffix,
                  "tapos must be zero for startBlock");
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
            // The long form names one block in 8,192 and would give a
            // lifetime of days: not for a sequenced transaction. What must
            // live long is a staged transaction.
            check(!(tapos.refBlockIndex & 0x80),
                  "a sequenced transaction must name one of the last 128 blocks");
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
            check(!tapos.refBlockIndex && !tapos.refBlockSuffix,
                  "transaction references non-existing block");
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
            // The index names a block that exists: the first block is
            // number 2, so index i is in use once block 2 + ((i - 2) mod
            // 128) is the head or below it.
            if (tapos.refBlockIndex & 0x80)
               check(((tapos.refBlockIndex - 2) & 0x7f) <= (stat.head->header.blockNum >> 13) - 2,
                     "transaction references non-existing block");
            else
               check(((tapos.refBlockIndex - 2) & 0x7f) <= stat.head->header.blockNum - 2,
                     "transaction references non-existing block");

            // printf("expected suffix: ", summary->blockSuffixes[tapos.refBlockIndex], "\n");
            check(tapos.refBlockSuffix == summary->blockSuffixes[tapos.refBlockIndex],
                  "transaction references non-existing block");

            // A SEQUENCED TRANSACTION LIVES AS LONG AS ITS REFERENCE BLOCK
            // IS RECENT: the head is at most `sequencedLifetimeBlocks`
            // blocks after it. (The suffix has just been matched, so the
            // block named is the latest one with that index: see
            // `referenceBlockAge`.)
            if (sequenced)
               check(referenceBlockAge(stat.head->header.blockNum, tapos.refBlockIndex) <=
                         sequencedLifetimeBlocks,
                     "transaction's reference block is more than " +
                         std::to_string(sequencedLifetimeBlocks) + " blocks old");
         }
         else
         {
            // printf("refBlockIndex: ", tapos.refBlockIndex,
            //       " refBlockSuffix: ", tapos.refBlockSuffix, "; should be 0\n");
            check(!tapos.refBlockIndex && !tapos.refBlockSuffix,
                  "transaction references non-existing block");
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

      // `authService`: the sender's, if the caller has it already (the
      // sender of the first action of a sequenced transaction: the call
      // that checks its sequence returns it).
      // Returns who let the action through: the owner (asked with the owner
      // flag) or the manager.
      ApprovedBy checkAuth(psio::pssz_view<Action>      act,
                     const std::vector<Claim>&     claims,
                     bool                          first,
                     bool                          readOnly,
                     std::optional<AccountNumber> knownAuthService = {})
      {
         AccountNumber sender = act.sender();
         // The sender's manager: from the account's row, read by the call
         // that gave `knownAuthService` or by this one.
         auto manager =
             knownAuthService ? *knownAuthService : to<Accounts>().getAuthOf(sender);
         bool ownerLevel = isOwnerLevel(manager, act.service(), act.method());

         if constexpr (enable_print)
            std::printf("call checkAuthSys on %s for sender account %s\n",
                        manager.str().c_str(), sender.str().c_str());
         uint32_t flags = 0;
         if (first && !readOnly)
         {
            flags |= AuthInterface::firstAuthFlag;

            if (resMonitoringEnabled())
            {
               // If resMonitoring is disabled, no CPU limit is set for the transaction
               //
               // The system's own: the payer's fuel escrow may be taken
               // here and its credit row made. The check of authority
               // below is not: it runs code the account chose.
               SystemStorage sys;
               to<VirtualServer>().setBillableAcc(act.sender());
            }
         }
         if (readOnly)
            flags |= AuthInterface::readOnlyFlag;
         // This can execute user defined code, so we must set the timer first
         auto ask = [&](AccountNumber authService, uint32_t askFlags)
         {
            return Actor<AuthInterface>(Transact::service, authService)
                .checkAuthSys(askFlags, sender, ServiceMethod{act.service(), act.method()}, claims);
         };
         // THE ORDER OF ASKING (gofractally/psibase#2593).
         //
         // An owner-level action (told with no read): the manager is not
         // asked. The owner row is read to know whom to ask: the owner, or
         // the manager's service where no owner is set, with the owner
         // flag.
         //
         // Any other action: the manager, with NO read of the owner row.
         // Only if it says no is the owner row read, and the owner, if
         // there is one, asked with the owner flag.
         bool authorized;
         auto by = ApprovedBy::manager;
         if (ownerLevel)
         {
            auto owner = ownerRowOf(sender);
            authorized = ask(owner ? *owner : manager, flags | AuthInterface::ownerFlag);
            by         = ApprovedBy::owner;
         }
         else
         {
            authorized = ask(manager, flags);
            if (!authorized)
            {
               if (auto owner = ownerRowOf(sender))
               {
                  authorized = ask(*owner, flags | AuthInterface::ownerFlag);
                  by         = ApprovedBy::owner;
               }
            }
         }
         if (!authorized)
         {
            abortMessage(std::format("Authorization for {} -> {}::{} failed",
                                     act.sender().unpack().str(), act.service().unpack().str(),
                                     act.method().unpack().str()));
         }
         return by;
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
   std::vector<char> Transact::runAsAuthorized(psibase::Action                     action,
                                               std::vector<psibase::AccountNumber> authorizers)
   {
      checkPrivilegedSender();
      auto transactStatus = open<TransactStatusTable>(KvMode::read).getIndex<0>().get(std::tuple{});
      auto _              = recurse();

      // (No check of authority: the owner's.)
      auto by = ApprovedBy::owner;
      if (transactStatus && transactStatus->enforceAuth)
      {
         AuthState     state;
         ServiceMethod method{action.service, action.method};
         AuthItem      root{AuthKey{action.sender}, AuthVertex{}};
         root.second.action = &method;
         for (auto account : authorizers)
            state.setAuthorized(account, false);
         state.addRoot(&root);
         state.run();
         if (!root.second.authorized)
            abortMessage("runAsAuthorized: the authorizers do not stand behind " +
                         action.sender.str() + " for " + action.service.str() +
                         "::" + action.method.str());
         by = root.second.byOwner ? ApprovedBy::owner : ApprovedBy::other;
      }

      auto outer       = runningAuthority;
      runningAuthority = {action.sender, action.service, by};
      auto result      = call(action);
      runningAuthority = outer;
      return result;
   }

   bool Transact::checkFirstAuth(Checksum256 id, psio::pssz_view<psibase::Transaction> trx)
   {
      check(trx.actions().size() > 0, "transaction has no actions");
      auto _           = recurse();
      // (A sequenced transaction's sequence is not looked at here: nothing
      // is stored by this action, and whether a sequence is used up is a
      // lookup whoever asks can make: `Account::txSequence`.)
      bool enforceAuth = checkTapos(id, trx.tapos(), true, false);
      if (enforceAuth)
         checkAuth(trx.actions().front(), trx.claims().unpack(), true, true);
      return enforceAuth;
   }

   void Transact::resMonitoring(bool enable)
   {
      check(getSender() == VirtualServer::service, "Wrong sender");
      auto _ = recurse();

      Transact::Tables(Transact::service)
          .open<ResMonitoringConfigTable>()  //
          .put({.enabled = enable});
      resMonitoringCache = enable;
      // Monitoring starts here: what the transaction stored before is not
      // told at its settlement (the resource service has just counted the
      // whole database, `init`).
      if (enable && storageWindow.open)
      {
         auto sections              = storageWindow.sections;
         storageWindow              = {};
         storageWindow.open         = true;
         storageWindow.start        = getStorageUsage();
         storageWindow.sectionStart = storageWindow.start;
         storageWindow.actionStart  = storageWindow.start;
         storageWindow.sections     = sections;
         // (Nor what the root actions before this one stored: the
         // resource service has counted it with the rest.)
         storedByAction.clear();
      }
   }

   bool Transact::isResMonitoring()
   {
      return resMonitoringEnabled();
   }

   void Transact::systemWrite(bool enable)
   {
      check(getSender() == VirtualServer::service, "Wrong sender");
      if (enable)
         beginSystemStorage();
      else
         endSystemStorage();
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

   // The accounts the transaction being processed is applied as, and its id
   static std::vector<AccountNumber> appliedSenders;
   static Checksum256                appliedId;

   // Tells the accounts a transaction was applied as that it was: the
   // history event TransactionApplied. It is called once the transaction
   // has been processed, by whoever called processTransactionImpl and not
   // inside it: a service has 8 KB of stack, and packing the event on top
   // of that function's frame does not fit.
   [[gnu::noinline]] static void announceApplied()
   {
      if (appliedSenders.empty())
         return;
      Transact{}.emit().history().applied(Audience{std::move(appliedSenders)}, appliedId);
      appliedSenders.clear();
   }

   // Asks the event indexer for the merkle root of the events and writes it
   // into the status row. On its own and not inlined, for the same reason as
   // announceApplied: the status row is large (it holds up to four consensus
   // records), a copy of it and the optional it comes in are two of them, and
   // in processTransactionImpl's frame they would be on the stack under
   // everything that function calls, the check of authority among it.
   //
   // THE SYSTEM'S OWN WRITE. The indexer stores the block's merkle tree,
   // which has grown by the transaction's merkle events, and this runs
   // after the transaction was settled (`finishTx`), so nobody is charged
   // for it (gofractally/psibase#2437: the user's storage is what was
   // counted up to the return of its last action). The tree is the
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

   static ActionResults processTransactionImpl(
       psio::pssz_view<psio::shared_pssz<psibase::Transaction>> arg,
       bool                                                          speculative)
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
      resMonitoringCache.reset();
      // FIRST READING of what the execution has stored
      // (gofractally/psibase#2437): before anything of this transaction
      // has run or written. See StorageWindow.
      openStorageWindow();
      auto trx = psio::pssz_view<Transaction>(t);
      auto id  = sha256(t.data(), t.size());

      check(trx.actions().size() > 0, "transaction has no actions");

      trxSender = trx.actions()[0].sender();

      // unpack some fields for convenience
      auto tapos  = trx.tapos().unpack();
      auto claims = trx.claims().unpack();

      auto tables = Transact::Tables(Transact::service, KvMode::readWrite);

      const bool startBlockTrx = isStartBlock(trx);
      bool       enforceAuth   = checkTapos(id, tapos, speculative, startBlockTrx);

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

      if (enforceAuth && resMonitoringEnabled())
      {
         to<VirtualServer>().prestartTx(trxSender.value());
      }

      for (auto act : trx.actions())
      {
         // WHILE AN ACTION'S AUTHORITY IS CHECKED, AND BETWEEN ACTIONS,
         // NOBODY IS ANYBODY'S OWNER: the authority is in force for the
         // action's own run and no longer. (No check of authority: every
         // action runs as its sender's owner.)
         runningAuthority = {};
         auto by          = ApprovedBy::owner;
         if (enforceAuth)
         {
            auto first = psio::bytes(act).data() == psio::bytes(trx.actions()[0]).data();
            by         = checkAuth(act, claims, first, false,
                                   first ? firstAuthService : std::optional<AccountNumber>{});

            if (first)
            {
               // Anything that could be billed should be done after first auth, because first
               //   auth may set a billable subaccount on the VirtualServer.

               if (resMonitoringEnabled())
               {
                  uint64_t      netUsage = t.size();
                  AccountNumber sender   = act.sender();
                  // The system's own (an escrow may be taken here too)
                  SystemStorage sys;
                  to<VirtualServer>().useNetSys(sender, netUsage);
               }
            }
         }
         if constexpr (enable_print)
            std::printf("call action\n");

         // An element of the transaction's action list, as it is (the
         // transaction was validated)
         runningAuthority = {act.sender(), act.service(), by};
         auto result = psibase::call(act.sender(), act.service(), act.method(), act.rawData(),
                                     CallFlags::none);
         runningAuthority = {};
         if (!result.empty())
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
      // record of the transaction below, the callbacks and settlement are
      // the system's.
      auto stored   = closeStorageWindow();
      auto closedAt = stored.windowEnd;

      // Who is told it was applied (gofractally/psibase#2311): see
      // announceApplied
      appliedId = id;
      appliedSenders.clear();
      for (auto act : trx.actions())
      {
         AccountNumber sender = act.sender();
         if (sender != AccountNumber{} && appliedSenders.size() < maxUiEventAudience &&
             std::ranges::find(appliedSenders, sender) == appliedSenders.end())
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
      if (resMonitoringEnabled())
      {
         // What the system stored after the window, up to here: on the
         // capacity curve, and nobody's charge. What settlement itself
         // writes comes after this reading: see the end of this function.
         stored.windowEnd = getStorageUsage();
         add(stored.system, since(stored.windowEnd, closedAt));
         if (enforceAuth)
         {
            std::chrono::nanoseconds cpuUsage = cpuLimit.getCpuTime();
            to<VirtualServer>().useCpuSys(trx.actions()[0].sender(), cpuUsage.count());
         }
         // ONE settlement of the transaction, storage included: each root
         // action's net is a use of disk or a free, in order, and the
         // payer's credit moves once for the sum (gofractally/psibase#2437,
         // gofractally/psibase#2445). A transaction of the boot has no
         // payer: the resource service counts what it stored as bytes
         // nobody paid for.
         to<VirtualServer>().finishTx(storedByAction, stored.system);
      }

      if (auto eventIndexer = tables.open<EventIndexerTable>().get({}))
      {
         // Events were already indexed before useCpuSys, which is intentional because we want to bill CPU time for event
         // indexing. However, if indexing is done before useCpuSys, then the event(s) emitted by useCpuSys and finishTx
         // don't get indexed (or billed).
         //
         // Therefore, we do one more event indexer sync, which will only index the new events (and uses
         // cached service schemas so isn't as expensive).
         saveEventMerkleRoot(eventIndexer->service);
      }

      // What was stored after the reading settlement was given: a credit
      // row settlement made, the block's event merkle tree. Nobody's
      // charge; told to the resource service so that the capacity curve
      // holds every byte there is, and only when there is a net (settlement
      // rewrites rows that exist, which is none).
      if (resMonitoringEnabled())
      {
         auto tail = since(getStorageUsage(), stored.windowEnd);
         if (tail.objectiveAdded != tail.objectiveRemoved)
            to<VirtualServer>().sysStored(tail);
      }

      trxData = std::span<const char>{};
      trxSender.reset();

      if (!remainingWork.empty())
         abortMessage(std::format("Work not completed: {}", remainingWork[0].str()));
      return results;
   }

   void Transact::execTrx(psio::pssz_view<psio::shared_pssz<psibase::Transaction>> transaction,
                          bool                                                          speculative)
   {
      check(trxData.data() == nullptr, "Cannot reenter execTrx");
      auto sender = getSender();
      check(sender == AccountNumber{} || sender == RTransact::service, "Wrong sender");
      auto _ = recurse();
      processTransactionImpl(transaction, speculative);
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
      // The result of this call is the result of the transaction
      auto results = processTransactionImpl(args.transaction(), false);
      // Only here, where a block's transactions are applied: execTrx is a
      // trial run, which is in no block and may not emit.
      announceApplied();
      if (!results.empty())
         setRetval(results);
   }

#endif

}  // namespace SystemService

PSIBASE_DISPATCH(SystemService::Transact)
