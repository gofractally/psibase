#include <algorithm>
#include <optional>
#include <psibase/UiEvent.hpp>
#include <psibase/dispatch.hpp>
#include <services/system/Accounts.hpp>
#include <services/system/AuthAny.hpp>
#include <services/system/CpuLimit.hpp>
#include <services/system/RTransact.hpp>
#include <services/system/Transact.hpp>
#include <services/system/VirtualServer.hpp>

#include <boost/container/flat_map.hpp>
#include <cstdio>
#include <psibase/api.hpp>
#include <psibase/crypto.hpp>
#include <psibase/serviceEntry.hpp>

using namespace psibase;

static constexpr bool enable_print = false;

// TODO: remove this limit after billing accounts for the storage
static constexpr auto maxTrxLifetime = psibase::Seconds{60 * 60};  // 1 hour

namespace SystemService
{

   namespace
   {
      // Whether resource monitoring is on, as read once in this transaction: the
      // node asks on every database write (kvNotify), and each reading is a call
      // to open the table, which a traced transaction records. Only
      // `resMonitoring` changes the row, and it sets this.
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

      // While nonzero, kv writes are attributed to the system account (`{}`) instead of
      // `trxSender`, up to a budget of `systemWriteBudget` net bytes written.
      uint64_t systemWriteBudget = 0;

      // When set with `skipBilling`, the next `N` disk writes are not billed; exactly N unbilled
      // writes must occur before `endSkipBilling` is called.
      std::optional<uint32_t> skipDiskWrites;

      // RAII guard that marks the enclosing scope as performing authorized system
      // writes. All writes are attributed to the system account until the guard is
      // destroyed.
      struct SystemWriteGuard
      {
         SystemWriteGuard()
         {
            check(systemWriteBudget == 0, "system write already active");
            // Use the guard when the limit is specified by the scope of the guard,
            // rather than a byte limit.
            systemWriteBudget = static_cast<uint64_t>(-1);
         }
         ~SystemWriteGuard() { systemWriteBudget = 0; }
         SystemWriteGuard(const SystemWriteGuard&)            = delete;
         SystemWriteGuard& operator=(const SystemWriteGuard&) = delete;
      };

      // The same for a scope that may write at most `numBytes` net bytes on
      // the system account. What goes past the budget is attributed to the
      // normal sender (`chargeSystemWrite`), as with `systemWrite`.
      struct SystemWriteBudget
      {
         explicit SystemWriteBudget(uint64_t numBytes)
         {
            check(systemWriteBudget == 0, "system write already active");
            systemWriteBudget = numBytes;
         }
         ~SystemWriteBudget() { systemWriteBudget = 0; }
         SystemWriteBudget(const SystemWriteBudget&)            = delete;
         SystemWriteBudget& operator=(const SystemWriteBudget&) = delete;
      };

      // The most the block's merkle tree may grow in one transaction on
      // the system account. The stored tree is a frontier: about 32 bytes
      // for each level, log2 of the events of the block, emptied at every
      // block's start: some 2 KB at the most. A faulty indexer cannot
      // write free state under it.
      constexpr uint64_t merkleTreeBudget = 4096;

      // Returns true if a write of net size `delta` should be attributed to the
      // system account
      bool chargeSystemWrite(int64_t delta)
      {
         if (systemWriteBudget == 0)
            return false;
         if (delta > 0)
         {
            auto d = static_cast<uint64_t>(delta);
            if (d > systemWriteBudget)
            {
               systemWriteBudget = 0;
               // If the budget is exceeded, attribute the whole write to
               // the normal sender.
               return false;
            }
            systemWriteBudget -= d;
         }
         return true;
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

      // This function is executed outside the context of any action/transaction context.
      // Therefore, any database write operations are treated as system writes, and their
      // cost is socialized.
      SystemWriteGuard sysWrite;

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

      // Remove expired transaction IDs. The iteration limit on the loop helps to
      // mitigate a potential attack.
      auto includedTable = tables.open<IncludedTrxTable>();
      auto includedIndex = includedTable.getIndex<0>();
      auto includedEnd   = includedIndex.end();
      for (int i = 0; i < 20; ++i)
      {
         auto it = includedIndex.begin();
         if (it == includedEnd)
            break;
         auto obj = *it;
         if (obj.expiration > stat.current.time)
            break;
         includedTable.remove(obj);
      }

      auto snap    = tables.open<SnapshotInfoTable>();
      auto snapRow = snap.get({});
      if (snapRow)
      {
         if (snapRow->snapshotInterval != psibase::Seconds{0} &&
             stat.current.time - snapRow->lastSnapshot >= snapRow->snapshotInterval)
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

   struct RunAsKey
   {
      AccountNumber sender;
      AccountNumber authorizedSender;
      AccountNumber receiver;
      MethodNumber  method;

      friend auto operator<=>(const RunAsKey&, const RunAsKey&) = default;
   };
   boost::container::flat_map<RunAsKey, uint32_t> runAsMap;

   struct AuthVertex;
   using AuthItem = std::pair<const psibase::AccountNumber, AuthVertex>;
   using AuthMap  = std::map<psibase::AccountNumber, AuthVertex>;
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
               out.push_back(child->first);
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

      // Safe to call multiple times
      AuthItem* addRoot(AccountNumber account)
      {
         auto [iter, _] = authorized.try_emplace(account);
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
         auto [iter, _] = authorized.try_emplace(account);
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
                              .getDlgsSys(self.first, self.second.getAction());
         for (auto child : delegates)
         {
            auto [iter, inserted] = authorized.try_emplace(child);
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
                 .isAuthSys(self.first, accounts, self.second.getAction()))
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
                  item->second.authService = to<Accounts>().getAuthOf(item->first);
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
         roots.emplace_back(sender, AuthVertex{});
         roots.back().second.action = &action;
         state.addRoot(&roots.back());
      }
      for (ServiceMethod& act : allowedActions)
      {
         roots.emplace_back(sender, AuthVertex{});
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
            auto& item         = actionRoots.emplace_back(target.sender, AuthVertex{});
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

   std::pair<uint8_t, uint32_t> Transact::headTapos()
   {
      return SystemService::headTapos();
   }

   namespace
   {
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
         check(stat.current.time < tapos.expiration, "transaction has expired");
         check(tapos.expiration < stat.current.time + maxTrxLifetime,
               "transaction was submitted too early");
         auto transactStatus = statusIdx.get(std::tuple{});

         std::optional<BlockSummary> summary;
         if (speculative)
            summary = getBlockSummary();  // startBlock() might not have run
         else
            summary = summaryIdx.get(std::tuple<>{});

         if (isStartBlock)
         {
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
            if (tapos.refBlockIndex & 0x80)
               check(((tapos.refBlockIndex - 2) & 0x7f) <= (stat.head->header.blockNum >> 13) - 2,
                     "transaction references non-existing block");
            else
               check(((tapos.refBlockIndex - 2) & 0x7f) <= stat.head->header.blockNum - 2,
                     "transaction references non-existing block");

            // printf("expected suffix: ", summary->blockSuffixes[tapos.refBlockIndex], "\n");
            check(tapos.refBlockSuffix == summary->blockSuffixes[tapos.refBlockIndex],
                  "transaction references non-existing block");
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

      void checkAuth(psio::pssz_view<Action>  act,
                     const std::vector<Claim>& claims,
                     bool                      first,
                     bool                      readOnly)
      {
         auto authService = to<Accounts>().getAuthOf(act.sender());

         if constexpr (enable_print)
            std::printf("call checkAuthSys on %s for sender account %s\n",
                        authService.str().c_str(), act.sender().unpack().str().c_str());
         Actor<AuthInterface> auth(Transact::service, authService);
         uint32_t             flags = 0;
         if (first && !readOnly)
         {
            flags |= AuthInterface::firstAuthFlag;

            if (resMonitoringEnabled())
            {
               // If resMonitoring is disabled, no CPU limit is set for the transaction
               to<VirtualServer>().setBillableAcc(act.sender());
            }
         }
         if (readOnly)
            flags |= AuthInterface::readOnlyFlag;
         // This can execute user defined code, so we must set the timer first
         if (!auth.checkAuthSys(flags, act.sender(), ServiceMethod{act.service(), act.method()},
                                claims))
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
   bool Transact::checkFirstAuth(Checksum256 id, psio::pssz_view<psibase::Transaction> trx)
   {
      check(trx.actions().size() > 0, "transaction has no actions");
      auto _           = recurse();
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
   }

   bool Transact::isResMonitoring()
   {
      return resMonitoringEnabled();
   }

   void Transact::skipBilling(uint32_t numWrites)
   {
      checkPrivilegedSender();
      check(!skipDiskWrites.has_value(), "skipBilling already active");
      skipDiskWrites = numWrites;
   }

   void Transact::endSkipBilling()
   {
      checkPrivilegedSender();
      check(skipDiskWrites.has_value(), "endSkipBilling without active skipBilling");
      check(*skipDiskWrites == 0, "endSkipBilling called before all skipped writes occurred");
      skipDiskWrites.reset();
   }

   void Transact::systemWrite(uint64_t numBytes)
   {
      check(getSender() == VirtualServer::service, "Wrong sender");
      if (numBytes > 0)
         check(systemWriteBudget == 0, "system write already active");

      systemWriteBudget = numBytes;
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
   // A SYSTEM WRITE. The indexer stores the block's merkle tree, which has
   // grown by the transaction's merkle events, and this runs after the
   // transaction was settled (`finishTx`): a write that allocates there
   // can be billed to nobody, and the billing service refuses it. Without
   // this a transaction that emitted a merkle event failed on a
   // network that bills (gofractally/psibase#2404, where the token
   // service began to emit them). The tree is the block's and is emptied
   // at the next block's start, itself a system write; what a merkle
   // event should cost its sender is gofractally/psibase#2405's to say.
   [[gnu::noinline]] static void saveEventMerkleRoot(AccountNumber indexer)
   {
      SystemWriteBudget sysWrite{merkleTreeBudget};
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
      auto trx = psio::pssz_view<Transaction>(t);
      auto id  = sha256(t.data(), t.size());

      check(trx.actions().size() > 0, "transaction has no actions");

      trxSender = trx.actions()[0].sender();

      // unpack some fields for convenience
      auto tapos  = trx.tapos().unpack();
      auto claims = trx.claims().unpack();

      auto tables        = Transact::Tables(Transact::service, KvMode::readWrite);
      auto includedTable = tables.open<IncludedTrxTable>();
      auto includedIdx   = includedTable.getIndex<0>();

      check(!includedIdx.get(std::tuple{tapos.expiration, id}), "duplicate transaction");

      bool enforceAuth = checkTapos(id, tapos, speculative, isStartBlock(trx));

      Actor<CpuLimit> cpuLimit(Transact::service, CpuLimit::service, CallFlags::runModeRpc);
      Actor<Accounts> accounts(Transact::service, Accounts::service);

      if (enforceAuth && resMonitoringEnabled())
      {
         to<VirtualServer>().prestartTx(trxSender.value());
      }

      for (auto act : trx.actions())
      {
         if (enforceAuth)
         {
            auto first = psio::bytes(act).data() == psio::bytes(trx.actions()[0]).data();
            checkAuth(act, claims, first, false);

            if (first)
            {
               // Anything that could be billed should be done after first auth, because first
               //   auth may set a billable subaccount on the VirtualServer.

               if (resMonitoringEnabled())
               {
                  uint64_t      netUsage = t.size();
                  AccountNumber sender   = act.sender();
                  to<VirtualServer>().useNetSys(sender, netUsage);
               }
            }
         }
         if constexpr (enable_print)
            std::printf("call action\n");

         // An element of the transaction's action list: its bytes are a
         // packed Action as they are (the transaction was validated).
         static_assert(
             std::is_same_v<typename std::remove_cvref_t<decltype(act)>::format_type, psio::pssz>);
         auto data = psio::bytes(act);
         if (auto size = psibase::callOrAbort(data.data(), data.size(), CallFlags::none))
         {
            results.resize(actionIndex + 1);
            results[actionIndex] = getResult(size);
         }
         ++actionIndex;
      }
      if (!results.empty())
         results.resize(actionIndex);

      includedTable.put({tapos.expiration, id});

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
      if (enforceAuth)
      {
         if (resMonitoringEnabled())
         {
            std::chrono::nanoseconds cpuUsage = cpuLimit.getCpuTime();
            to<VirtualServer>().useCpuSys(trx.actions()[0].sender(), cpuUsage.count());
            to<VirtualServer>().finishTx();
         }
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

   void Transact::kvNotify(AccountNumber service,
                           DbId          db,
                           std::uint32_t keyLen,
                           std::uint32_t oldValueLen,
                           std::uint32_t newValueLen)
   {
      check(getSender() == AccountNumber{}, "Wrong sender");

      constexpr std::uint32_t DNE = static_cast<std::uint32_t>(-1);
      check(!(oldValueLen == DNE && newValueLen == DNE), "Invalid kv notify");

      if (resMonitoringEnabled())
      {
         if (skipDiskWrites.has_value())
         {
            check(*skipDiskWrites > 0, "more writes occurred than promised by skipBilling");
            --*skipDiskWrites;
            return;
         }

         int64_t delta = 0;
         if (oldValueLen == DNE)
         {
            delta = static_cast<int64_t>(keyLen) + static_cast<int64_t>(newValueLen);
         }
         else if (newValueLen == DNE)
         {
            delta = -(static_cast<int64_t>(keyLen) + static_cast<int64_t>(oldValueLen));
         }
         else
         {
            delta = static_cast<int64_t>(newValueLen) - static_cast<int64_t>(oldValueLen);
         }
         if (delta != 0)
         {
            AccountNumber user;

            if (chargeSystemWrite(delta))
            {
               user = AccountNumber{};
            }
            else
            {
               check(trxSender.has_value(), "unauthorized db write: trxSender not set");
               user = *trxSender;
            }

            recurse().to<VirtualServer>().useDiskSys(user, db, delta);
         }
      }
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
   extern "C" [[clang::export_name("processTransaction")]] void processTransaction()
   {
      if constexpr (enable_print)
         std::printf("processTransaction\n");

      // TODO: subjective mitigation hooks
      // TODO: limit charged CPU & NET which can go into a block
      auto top_act                = getCurrentActionView();
      std::span<const char> packedArgs = top_act->rawData();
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

   extern "C" [[clang::export_name("nextTransaction")]] void nextTransaction()
   {
      // forward to r-transact
      auto act         = getCurrentActionPacked();
      auto action      = psio::as_mutable_view(act);
      action.sender()  = act->service();
      action.service() = RTransact::service;
      action.method()  = MethodNumber{"next"};
      setRetvalBytes(call(act.bytes()));
   }

#endif

}  // namespace SystemService

PSIBASE_DISPATCH(SystemService::Transact)
