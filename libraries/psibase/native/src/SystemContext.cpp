#include <psibase/ActionContext.hpp>
#include <psibase/FileStore.hpp>
#include <psibase/Mount.hpp>
#include <psibase/Socket.hpp>
#include <psibase/UiEvents.hpp>
#include <psibase/UsageMeter.hpp>
#include <psibase/Watchdog.hpp>

#include <mutex>

namespace psibase
{
   std::optional<StatusRow> readStatusAtOpen(Database& db)
   {
      try
      {
         return db.kvGet<StatusRow>(StatusRow::db, statusKey());
      }
      catch (std::exception& e)
      {
         throw std::runtime_error(std::string("the status row of this database cannot be read (") +
                                  e.what() + "): it was not written by a node of this version");
      }
   }

   void checkStatusAtOpen(SharedDatabase database)
   {
      auto     head = database.getHead();
      Database db{std::move(database), std::move(head)};
      auto     session = db.startRead();
      (void)readStatusAtOpen(db);
   }

   struct SharedStateImpl
   {
      // TODO: need to redo cache since numExecutionMemories varies
      std::mutex                                  mutex;
      SharedDatabase                              db;
      WasmCache                                   wasmCache;
      std::vector<std::unique_ptr<SystemContext>> systemContextCache;
      std::shared_ptr<WatchdogManager>            watchdogManager;
      std::shared_ptr<Sockets>                    sockets;
      std::shared_ptr<Mount>                      mountpoints;
      std::shared_ptr<UsageMeter>                 usage;
      std::shared_ptr<FileStore>                  files;
      std::shared_ptr<UiEventHub>                 uiEvents;
      bool                                        trace = true;
      std::shared_ptr<SharedTestVault>            testVault;

      // TODO: This assumes that systemContexts are always returned to the cache
      std::vector<SystemContext*> allSystemContexts;

      SharedStateImpl(SharedDatabase db, WasmCache wasmCache)
          : db{std::move(db)},
            wasmCache{std::move(wasmCache)},
            watchdogManager(std::make_shared<WatchdogManager>()),
            sockets(std::make_shared<Sockets>(this->db)),
            mountpoints(std::make_shared<Mount>()),
            usage(std::make_shared<UsageMeter>()),
            files(std::make_shared<FileStore>(this->db.directory() / "files")),
            uiEvents(std::make_shared<UiEventHub>())
      {
      }
   };

   SharedState::SharedState(SharedDatabase db, WasmCache wasmCache)
       : impl{std::make_unique<SharedStateImpl>(std::move(db), std::move(wasmCache))}
   {
   }

   SharedState::~SharedState() {}

   std::filesystem::path SharedState::databaseDirectory() const
   {
      return impl->db.directory();
   }

   std::vector<std::span<const char>> SharedState::codeSpan() const
   {
      return impl->wasmCache.span();
   }

   std::vector<std::span<const char>> SharedState::linearMemorySpan() const
   {
      std::lock_guard                    lock{impl->mutex};
      std::vector<std::span<const char>> result;
      for (auto* ctx : impl->allSystemContexts)
      {
         // The pool of a context is as long as the context and is never
         // resized; a slot shows a copy of what it has reserved, under
         // its own lock (ExecutionMemory::appendSpans). Nothing here
         // reads what the context's thread is changing.
         const auto& memories = ctx->executionMemories;
         for (std::size_t i = 0; i < memories.size(); ++i)
            memories[i].appendSpans(result);
      }
      return result;
   }

   std::shared_ptr<Sockets> SharedState::sockets()
   {
      return impl->sockets;
   }

   std::shared_ptr<Mount> SharedState::mountpoints()
   {
      return impl->mountpoints;
   }

   std::shared_ptr<UsageMeter> SharedState::usage()
   {
      return impl->usage;
   }

   std::shared_ptr<FileStore> SharedState::files()
   {
      return impl->files;
   }

   std::shared_ptr<UiEventHub> SharedState::uiEvents()
   {
      return impl->uiEvents;
   }

   void SharedState::setTrace(bool trace)
   {
      std::lock_guard<std::mutex> lock{impl->mutex};
      impl->trace = trace;
      for (auto* context : impl->allSystemContexts)
         context->trace = trace;
   }

   void SharedState::setTestVault(std::shared_ptr<SharedTestVault> vault)
   {
      std::lock_guard<std::mutex> lock{impl->mutex};
      impl->testVault = std::move(vault);
      for (auto* context : impl->allSystemContexts)
         context->testVault = impl->testVault;
   }

   BlockNum SharedState::headBlockNum() const
   {
      auto sharedDb = [&]
      {
         std::lock_guard<std::mutex> lock{impl->mutex};
         return impl->db;
      }();
      return sharedDb.headBlockNum();
   }

   std::optional<std::vector<char>> SharedState::readRow(DbId                  dbId,
                                                         std::span<const char> key) const
   {
      auto sharedDb = [&]
      {
         std::lock_guard<std::mutex> lock{impl->mutex};
         return impl->db;
      }();
      auto     head = sharedDb.getHead();
      Database db{std::move(sharedDb), std::move(head)};
      auto     session = db.startRead();
      if (auto value = db.kvGetRaw(dbId, key))
         return std::vector<char>(value->begin(), value->end());
      return std::nullopt;
   }

   bool SharedState::needGenesis() const
   {
      auto sharedDb = [&]
      {
         std::lock_guard<std::mutex> lock{impl->mutex};
         return impl->db;
      }();
      auto     head = sharedDb.getHead();
      Database db{std::move(sharedDb), std::move(head)};
      auto     session = db.startRead();
      if (auto status = db.kvGet<StatusRow>(StatusRow::db, statusKey()))
      {
         if (status->head)
         {
            return false;
         }
      }
      return true;
   }

   std::unique_ptr<SystemContext> SharedState::getSystemContext()
   {
      std::lock_guard<std::mutex> lock{impl->mutex};
      if (impl->systemContextCache.empty())
      {
         auto result = std::make_unique<SystemContext>(SystemContext{impl->db,
                                                                     impl->wasmCache,
                                                                     {},
                                                                     impl->watchdogManager,
                                                                     impl->sockets,
                                                                     impl->mountpoints,
                                                                     impl->usage,
                                                                     impl->files,
                                                                     impl->uiEvents,
                                                                     impl->trace});
         result->testVault = impl->testVault;
         impl->allSystemContexts.push_back(result.get());
         return result;
      }
      auto result = std::move(impl->systemContextCache.back());
      impl->systemContextCache.pop_back();
      return result;
   }

   std::unique_ptr<SystemContext> SharedState::makeIndexContext(WasmCache cache)
   {
      std::lock_guard<std::mutex> lock{impl->mutex};
      // (an index event is ended by what it does, never by this node's
      // clock: nothing sets a watchdog in such a context)
      //
      // Not in allSystemContexts. That list is for setTrace, which is not
      // for these, and for the memory statistics, which read the
      // reservations of an engine index services do not run in (theirs
      // has a memory with each instance); and the list's contexts are
      // never destroyed while the shared state lives, which these are.
      return std::make_unique<SystemContext>(SystemContext{impl->db,
                                                           std::move(cache),
                                                           {},
                                                           impl->watchdogManager,
                                                           impl->sockets,
                                                           impl->mountpoints,
                                                           impl->usage,
                                                           impl->files,
                                                           impl->uiEvents,
                                                           false});
   }

   void SharedState::addSystemContext(std::unique_ptr<SystemContext> context)
   {
      std::lock_guard<std::mutex> lock{impl->mutex};
      impl->systemContextCache.push_back(std::move(context));
   }
}  // namespace psibase
