#pragma once

#include <deque>
#include <psibase/ExecutionContext.hpp>
#include <psibase/db.hpp>

namespace psibase
{
   class EventIndexer;
   struct WatchdogManager;
   struct Sockets;
   struct Mount;
   class FileStore;
   class UsageMeter;
   class UiEventHub;

   using ExecutionMemories = std::deque<ExecutionMemory>;

   struct SystemContext
   {
      SharedDatabase                   sharedDatabase;
      WasmCache                        wasmCache;
      // The slots service instances are given. A deque that only grows:
      // an instance keeps a reference to its slot, and an execution may
      // start (and size the pool for itself) while another's instances
      // are alive in the same context.
      ExecutionMemories                executionMemories;
      std::shared_ptr<WatchdogManager> watchdogManager;
      std::shared_ptr<Sockets>         sockets;
      std::shared_ptr<Mount>           mountpoints;
      // Node-local usage metering (gofractally/psibase#2270). Null where
      // nothing meters (the tester); every measuring point checks.
      std::shared_ptr<UsageMeter> usage;
      // Plain files kept by node-local services (gofractally/psibase#2312).
      // Null where there is no place for them.
      std::shared_ptr<FileStore> files;
      // UI events (gofractally/psibase#2311). Null where there are none
      // (the tester); a hub that was not started keeps nothing.
      std::shared_ptr<UiEventHub> uiEvents;
      // Whether what runs here keeps a trace (gofractally/psibase#2311): for
      // every action and nested call, the action with its arguments, what
      // it returned, its console output and how long it took. A trace is a
      // developer's tool. Without it a transaction has an outcome (its
      // error, if any) and a result (what its actions returned), and
      // nothing is built, copied or timed per call.
      bool trace = true;
      // Whether a service's abort returns to the service that called it
      // before it ends the transaction (gofractally/psibase#2311): the
      // caller is told with the negative size from `call` and may replace
      // the error with its own; it can do nothing else that lasts. Off, an
      // abort unwinds straight to the top and no caller runs again. It is
      // only worth the time where somebody will read the error.
      bool returnAborts = false;
      // The chain's history indexer (gofractally/psibase#2311). Last, so that the
      // members before it keep their places for those who list them. Null where
      // history is not indexed. Used by the chain's thread only.
      std::shared_ptr<EventIndexer> eventIndexer;
      // Set in the indexer thread's own context: the indexer whose block
      // the node-local service running in it is indexing
      EventIndexer* indexerPort = nullptr;

      // At least n slots (TransactionContext::sizeExecutionMemories). A
      // slot is a few words until a service runs in it.
      void setNumMemories(size_t n)
      {
         while (n > executionMemories.size())
            executionMemories.emplace_back();
      }
   };  // SystemContext

   struct SharedStateImpl;
   struct SharedState
   {
      const std::unique_ptr<SharedStateImpl> impl;

      SharedState(SharedDatabase db, psibase::WasmCache wasmCache);
      ~SharedState();

      std::filesystem::path databaseDirectory() const;
      std::vector<std::span<const char>> codeSpan() const;
      std::vector<std::span<const char>> linearMemorySpan() const;

      bool needGenesis() const;

      std::shared_ptr<Sockets> sockets();
      std::shared_ptr<Mount>   mountpoints();
      std::shared_ptr<UsageMeter> usage();
      std::shared_ptr<FileStore>  files();
      std::shared_ptr<UiEventHub> uiEvents();
      /// Whether the contexts handed out from now on keep traces. Call
      /// before the first getSystemContext.
      void setTrace(bool trace);

      std::unique_ptr<SystemContext> getSystemContext();
      void                           addSystemContext(std::unique_ptr<SystemContext> context);
   };
}  // namespace psibase
