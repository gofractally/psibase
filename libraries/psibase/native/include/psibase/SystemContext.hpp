#pragma once

#include <psibase/ExecutionContext.hpp>
#include <psibase/db.hpp>
#include <psibase/nativeTables.hpp>

namespace psibase
{
   class EventIndexer;
   class IndexPartition;
   struct WatchdogManager;
   class SharedTestVault;
   struct Sockets;
   struct Mount;
   class FileStore;
   class UsageMeter;
   class UiEventHub;

   struct SystemContext
   {
      SharedDatabase                   sharedDatabase;
      WasmCache                        wasmCache;
      // The slots service instances are given: as many as an execution
      // can ever need (WasmConfigRow::executionMemorySlots), from the
      // start. Nothing resizes it: the node's memory statistics read it
      // from other threads (SharedState::linearMemorySpan).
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
      // The chain's history indexer (gofractally/psibase#2311). Last, so that the
      // members before it keep their places for those who list them. Null where
      // history is not indexed. Used by the chain's thread only.
      std::shared_ptr<EventIndexer> eventIndexer;
      // Set in the indexer thread's own context: the indexer whose block
      // the node-local service running in it is indexing
      EventIndexer* indexerPort = nullptr;
      // The chain's index work (psibase/IndexThreads.hpp): what runs a
      // block's index requests, at the join (BlockContext::writeRevision).
      // Null where nothing indexes: a block's index requests are numbered
      // and kept, none is run or marked, and a received block is held to
      // the count of its record and no more. Used by the chain's thread
      // only.
      std::shared_ptr<IndexPartition> indexPartition;
      // The vault of a test node (psibase/TestVault.hpp): what the host
      // function `vault` asks. Null on every node that was not started
      // with --insecure-test-mode: such a node has no vault yet.
      std::shared_ptr<SharedTestVault> testVault;

   };  // SystemContext

   /// The status row of a database's head as a node reads it when it opens
   /// the database: the first row it reads. A row that cannot be read was
   /// not written by a node of this version (a block's time was 8 bytes
   /// before gofractally/psibase#2581, and every row that holds a header
   /// changed with it). The node refuses the database and says so:
   ///   the status row of this database cannot be read (<the reader's
   ///   words>): it was not written by a node of this version
   /// (the Rust node says the same). It is the one check there is of the
   /// version of a database; nothing reads a database of another version.
   /// `db` has a session.
   std::optional<StatusRow> readStatusAtOpen(Database& db);
   /// The same of a database that was just opened, before anything is
   /// written to it.
   void checkStatusAtOpen(SharedDatabase database);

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
      // The number of the published head block, the one a query run now
      // would read; 0 when the chain has no block. One lock and no read of
      // the database.
      BlockNum headBlockNum() const;
      // A row of the state published now, read outside any run (the HTTP
      // threads send a reply's rows with it). nullopt: no such row.
      std::optional<std::vector<char>> readRow(DbId db, std::span<const char> key) const;

      std::shared_ptr<Sockets> sockets();
      std::shared_ptr<Mount>   mountpoints();
      std::shared_ptr<UsageMeter> usage();
      std::shared_ptr<FileStore>  files();
      std::shared_ptr<UiEventHub> uiEvents();
      /// Whether the contexts handed out from now on keep traces. Call
      /// before the first getSystemContext.
      void setTrace(bool trace);
      /// The vault of a test node, for every context handed out, those
      /// already handed out too. WHO CALLS THIS MAKES THE NODE A TEST NODE:
      /// its keys are behind a value every build has. psinode calls it
      /// only for --insecure-test-mode, after the refusals of
      /// psibase/testMode.hpp; the tester for a chain whose test asked.
      void setTestVault(std::shared_ptr<SharedTestVault> vault);

      std::unique_ptr<SystemContext> getSystemContext();
      void                           addSystemContext(std::unique_ptr<SystemContext> context);
      /// A system context for the node's index work (IndexPartition): over
      /// the node's database with `cache` as its module cache, a metered
      /// one for the services that run under gas. It keeps no traces,
      /// whatever setTrace is told. Not one of the contexts
      /// getSystemContext hands out, never given back, and its owner's
      /// to destroy: the shared state keeps no pointer to it.
      std::unique_ptr<SystemContext> makeIndexContext(WasmCache cache);
   };
}  // namespace psibase
