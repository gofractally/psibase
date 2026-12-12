#include <psibase/CpuAccounting.hpp>
#include <psibase/storage.hpp>
#include <psibase/storageLayout.hpp>
#include <psitri/engines/big.hpp>
#include <psitri/transactions.hpp>

#include <fcntl.h>
#include <unistd.h>
#include <algorithm>
#include <array>
#include <atomic>
#include <cassert>
#include <cerrno>
#include <cstdlib>
#include <cstring>
#include <exception>
#include <functional>
#include <deque>
#include <condition_variable>
#include <fstream>
#include <map>
#include <mutex>
#include <stdexcept>
#include <string>
#include <system_error>
#include <thread>
#include <type_traits>
#include <utility>
#include <vector>

namespace psibase::storage
{
   using Engine   = psitri::big_engine;
   using Snapshot = psitri::snapshot_for<Engine>;
   using Cursor   = Engine::cursor;
   static_assert(psitri::engine<Engine>);
   static_assert(psitri::range_engine<Engine>);
   // Public owned/detached subtree extensions required by the adapter. No raw
   // allocator address or engine-private root constructor is used.
   static_assert(requires(Engine::write_session& ws, Snapshot tree, std::string_view k) {
      ws.create_temporary_tree();
      ws.start_write_transaction(tree).get_tree();
      ws.start_write_transaction(tree).upsert_subtree(k, tree);
      ws.start_transaction(0).primary().set_root(tree);
   });

   constexpr std::string_view identity    = "psibase.psitri.big.manifest.v2\n";
   constexpr std::string_view identityKey = "\xffpsibase-storage-format";
   constexpr std::string_view formatFile  = "psibase-storage-format";
   // Present from before the engine creates its first file until the identity
   // sidecar is durable. While it exists without a valid sidecar, everything in
   // the directory is this adapter's own unfinished initialization.
   constexpr std::string_view initFile = "psibase-storage-initializing";
   constexpr std::string_view countKey    = "count";
   // The top roots (storageLayout.hpp). Root 0 is the fork database (the "top
   // root"); root 1 is node-local state; root 2 is rebuildable data
   // (cache_root), which nothing under roots 0 and 1 refers to; root 3 is a
   // copy of the head's objective state.
   constexpr std::uint32_t topRootIndex   = layout::rootIndex(layout::TopRoot::forkDb);
   constexpr std::uint32_t localRootIndex = layout::rootIndex(layout::TopRoot::nodeLocal);
   constexpr std::uint32_t cacheRootIndex = layout::rootIndex(layout::TopRoot::moduleCache);
   constexpr std::uint32_t headRootIndex  = layout::rootIndex(layout::TopRoot::headCache);

   // How every root but the fork database is published: the tree becomes the root
   // through a transaction of that root, committed without a flush. Never a
   // bare set_root: a transaction takes the root's writer, so two sessions that
   // publish the same root follow one another, and a session that already has
   // a transaction of the root open is refused instead of overwriting it.
   // Only the fork database's commit that moves the head (set_top_root with
   // sync) takes the store's sync mode.
   void publishUnflushed(Engine::write_session& ws, std::uint32_t root, Snapshot tree)
   {
      auto tx = ws.start_transaction(root);
      tx.primary().set_root(std::move(tree));
      tx.commit(psitri::sync_mode::none);
   }

   std::string_view bytes(std::span<const char> data)
   {
      return {data.data(), data.size()};
   }
   std::array<char, 4> indexKey(std::uint32_t index)
   {
      return {char(index >> 24), char(index >> 16), char(index >> 8), char(index)};
   }
   std::string_view bytes(const std::array<char, 4>& key)
   {
      return {key.data(), key.size()};
   }
   std::string prefixEnd(std::string_view prefix)
   {
      std::string result(prefix);
      while (!result.empty() && static_cast<unsigned char>(result.back()) == 255)
         result.pop_back();
      if (!result.empty())
         result.back() = char(static_cast<unsigned char>(result.back()) + 1);
      return result;
   }

   // The engine has one writer. SAL's session contract permits serialized
   // cross-thread use of it, so every MUTATING native operation enters this
   // gate and runs on its caller. Reads and root lifetimes do not: they use
   // per-thread reader sessions and thread-safe shared references (see
   // ReaderPool and root). Application callbacks stay outside this boundary,
   // after the higher-level publication locks.
   class SerializedNativeAccess
   {
      std::recursive_mutex mutex;
#ifndef NDEBUG
      std::thread::id activeThread{};
      unsigned        depth = 0;
#endif
     public:
      template <class F>
      auto invoke(F&& function, bool cleanup = false) -> std::invoke_result_t<F>
      {
         auto context =
             cleanup ? std::shared_ptr<accounting::Context>{} : accounting::currentContext();
         if (context)
            context->check();
         std::unique_lock lock(mutex);
#ifndef NDEBUG
         // Also covers recursive native cleanup; a second OS thread can never
         // be active inside this database's engine/session/handle graph.
         assert(!depth || activeThread == std::this_thread::get_id());
         activeThread = std::this_thread::get_id();
         ++depth;
         struct Exit
         {
            SerializedNativeAccess* access;
            ~Exit()
            {
               assert(access->depth);
               if (!--access->depth)
                  access->activeThread = {};
            }
         } exit{this};
#endif
         // Recheck after a potentially long mutex wait. A cancelled caller
         // never starts mutable native work or a new publication afterward.
         accounting::Scope request(context, accounting::adoptContext);
         try
         {
            if constexpr (std::is_void_v<std::invoke_result_t<F>>)
            {
               std::forward<F>(function)();
               accounting::check();
            }
            else
            {
               decltype(auto) result = std::forward<F>(function)();
               accounting::check();
               return result;
            }
         }
         catch (const psitri::storage_full& e)
         {
            // Every write of the chain's and the node's data comes through
            // here. Whoever called gets the exception; the node is told too,
            // because most callers treat it as one failed request.
            if (onFull)
               onFull({.disk_bound      = e.which == psitri::storage_full::bound::disk_space,
                       .limit_bytes     = e.limit_bytes,
                       .size_bytes      = e.size_bytes,
                       .disk_free_bytes = e.disk_free_bytes,
                       .min_free_bytes  = e.disk_margin_bytes});
            throw;
         }
      }
      std::function<void(const full_info&)> onFull;
   };

   // Reader sessions, one in use per thread at a time. Reads never enter the
   // writer's gate: each borrows an engine read session, opens its own cursor on
   // the (immutable) shared tree, and returns the session. Borrowing is a single
   // uncontended atomic exchange; the pool bounds how many engine sessions exist.
   class ReaderPool
   {
      static constexpr unsigned size = 32;
      struct Slot
      {
         std::atomic<bool>                     busy{false};
         std::shared_ptr<Engine::read_session> session;
      };
      std::array<Slot, size> slots;

     public:
      template <class F>
      auto use(Engine::database& engine, F&& function)
      {
         const unsigned start =
             static_cast<unsigned>(std::hash<std::thread::id>{}(std::this_thread::get_id()));
         for (;;)
         {
            for (unsigned i = 0; i < size; ++i)
            {
               auto& slot = slots[(start + i) % size];
               if (slot.busy.exchange(true, std::memory_order_acquire))
                  continue;
               struct Return
               {
                  Slot& slot;
                  ~Return() { slot.busy.store(false, std::memory_order_release); }
               } giveBack{slot};
               if (!slot.session)
                  slot.session = engine.start_read_session();
               return std::forward<F>(function)(*slot.session);
            }
            std::this_thread::yield();
         }
      }
      void close()
      {
         for (auto& slot : slots)
            slot.session.reset();
      }
   };

   // The one thread that writes the cache root. It creates the root's write
   // session itself and nothing else ever touches that session: an engine
   // write session is created and used on a single thread. Other threads hand
   // it a change and wait until it is published (or has failed).
   //
   // The queue holds no data, only the waiting callers' requests, and each
   // caller has at most one: what is queued is bounded by the threads that
   // are waiting, and a waiting thread compiles nothing more. It is capped
   // all the same; a caller that finds it full waits for room.
   class CacheWriter
   {
     public:
      using Change = std::function<Snapshot(Engine::write_session&)>;

      explicit CacheWriter(Engine::database& engine) : engine(engine)
      {
         thread = std::thread([this] { run(); });
      }
      // Finishes every request already handed over, then stops. The session
      // is closed by its own thread before the join returns.
      ~CacheWriter()
      {
         {
            std::lock_guard lock(mutex);
            stopping = true;
         }
         ready.notify_all();
         room.notify_all();
         thread.join();
      }
      std::thread::id id() const { return thread.get_id(); }

      // Applies `change` to the root on the writer thread and returns when it
      // is visible to readers. Throws what the change threw; throws if the
      // writer has been told to stop.
      void apply(const Change& change)
      {
         Request          request{&change};
         std::unique_lock lock(mutex);
         room.wait(lock, [&] { return stopping || queue.size() < maxQueued; });
         if (stopping)
            throw std::runtime_error("the cache root's writer has stopped");
         queue.push_back(&request);
         ready.notify_one();
         finished.wait(lock, [&] { return request.done; });
         if (request.error)
            std::rethrow_exception(request.error);
      }

     private:
      struct Request
      {
         const Change*      change;
         bool               done = false;
         std::exception_ptr error;
      };
      static constexpr std::size_t maxQueued = 64;

      void run()
      {
         // Created here, used here, destroyed here.
         std::shared_ptr<Engine::write_session> session;
         std::exception_ptr                     unusable;
         try
         {
            session = engine.start_write_session();
         }
         catch (...)
         {
            unusable = std::current_exception();
         }
         std::unique_lock lock(mutex);
         for (;;)
         {
            ready.wait(lock, [&] { return stopping || !queue.empty(); });
            if (queue.empty())
               break;  // stopping, and drained
            Request* request = queue.front();
            queue.pop_front();
            room.notify_one();
            lock.unlock();
            std::exception_ptr error = unusable;
            if (!error)
               try
               {
                  if (auto hook = cacheWriteHook.load())
                     hook();
                  publishUnflushed(*session, cacheRootIndex, (*request->change)(*session));
               }
               catch (...)
               {
                  // A failed change is the caller's to report; this thread
                  // goes on to the next.
                  error = std::current_exception();
               }
            lock.lock();
            request->error = error;
            request->done  = true;
            finished.notify_all();
         }
         lock.unlock();
         session.reset();
      }

      Engine::database&       engine;
      std::mutex              mutex;
      std::condition_variable ready, room, finished;
      std::deque<Request*>    queue;
      bool                    stopping = false;
      std::thread             thread;

     public:
      // Test hook: called on the thread that is about to write the root.
      static inline std::atomic<void (*)()> cacheWriteHook{nullptr};
   };

   inline std::atomic<std::uint64_t> nextStateId{1};
   struct State;
   // storage.hpp names the state without defining it.
   struct database_state
   {
   };
   struct State : database_state
   {
      SerializedNativeAccess                 access;  // the single writer; never taken by reads
      std::shared_ptr<Engine::database>      engine;
      std::shared_ptr<Engine::write_session> writer;
      ReaderPool                             readers;
      // One engine reader per thread that has read this database.
      // Engine sessions on one database: 64 slots. This layer uses at most
      // maxThreadReaders + the pool's 32 for reads and three for writes
      // (chain, subjective, compiled modules); the rest is the engine's own
      // background threads and headroom.
      static constexpr std::size_t                                         maxThreadReaders = 16;
      std::mutex                                                           threadReadersMutex;
      std::map<std::thread::id, std::shared_ptr<Engine::read_session>>     threadReaders;
      // The cache root's own writer thread (see cache_root), started by the
      // first write. Never involved with `access`.
      std::mutex                   cacheWriterMutex;
      std::unique_ptr<CacheWriter> cacheWriter;
      const std::uint64_t id = nextStateId.fetch_add(1, std::memory_order_relaxed);
      std::filesystem::path                  path;
      bool                                   readonly  = false;
      bool                                   temporary = false;
      ~State()
      {
         // First: the cache root's writer finishes what it was handed, closes
         // its session on its own thread and is joined. Nothing can hand it
         // more: whoever could holds this State, and no one does any longer.
         cacheWriter.reset();
         access.invoke(
             [&]
             {
                readers.close();
                threadReaders.clear();
                writer.reset();
                engine.reset();
             },
             true);
         if (temporary)
         {
            std::error_code ignored;
            std::filesystem::remove_all(path, ignored);
         }
      }
      void writable() const
      {
         if (readonly)
            throw std::runtime_error("database is read-only");
      }
   };
   // A root is an immutable tree plus a reference that keeps it alive. The
   // reference is thread-safe: copying and dropping need neither a session nor
   // the writer's gate, and the last drop is finished by the engine's release
   // thread. `tree` is declared after `state` so it is dropped while the engine
   // is still open.
   struct root
   {
      std::shared_ptr<State> state;
      Engine::shared_tree    tree;
   };
   shared_root retain(const std::shared_ptr<State>& state, Engine::shared_tree tree)
   {
      if (!tree)
         return {};
      return std::make_shared<const root>(state, std::move(tree));
   }
   // Writer side, inside the gate: continue from a root. The shared reference
   // makes every edit copy-on-write, so concurrent readers never see a change.
   Snapshot native(const std::shared_ptr<State>& state, const shared_root& r)
   {
      state->writable();
      if (!r)
         return state->writer->create_temporary_tree();
      if (r->state != state)
         throw std::runtime_error("foreign storage root");
      return state->writer->adopt(r->tree);
   }
   shared_root publishable(const std::shared_ptr<State>& state, Snapshot tree)
   {
      return retain(state, state->writer->share(std::move(tree)));
   }
   struct database_view
   {
      std::shared_ptr<State> state;
      std::mutex             mutex;
      shared_root            top;
      shared_root            local;
      bool                   publish = true;
   };

   // An engine reader may be used by one thread at a time, so each thread takes
   // one per database the first time it reads and keeps it. Requests come and go
   // (psibase makes a storage session per request); the thread's reader stays.
   // A strand that moves between threads simply uses whichever thread it is on.
   // The shared pool is the fallback once State::maxThreadReaders threads have one.
   Engine::read_session* threadReader(State& state)
   {
      struct Cached
      {
         const State*          state;
         std::uint64_t         id;
         Engine::read_session* session;
      };
      thread_local std::vector<Cached> cache;
      for (const auto& entry : cache)
         if (entry.state == &state && entry.id == state.id)
            return entry.session;
      Engine::read_session* session = nullptr;
      {
         std::lock_guard lock(state.threadReadersMutex);
         // The engine has a fixed number of session slots per database and
         // asking for one more ends the process (gofractally/psibase#2273),
         // so the sessions made here are counted, not tried: beyond the
         // budget a thread reads through the pool. An entry is kept until
         // the database closes, also for a thread that has exited.
         if (state.threadReaders.size() >= State::maxThreadReaders &&
             !state.threadReaders.contains(std::this_thread::get_id()))
            return nullptr;
         auto& slot = state.threadReaders[std::this_thread::get_id()];
         if (!slot)
         {
            try
            {
               slot = state.engine->start_read_session();
            }
            catch (const std::runtime_error&)
            {
               state.threadReaders.erase(std::this_thread::get_id());
               return nullptr;
            }
         }
         session = slot.get();
      }
      // A few entries at most: one per database this thread reads. Entries for
      // closed databases can never match again (ids are never reused).
      if (cache.size() >= 8)
         cache.erase(cache.begin());
      cache.push_back({&state, state.id, session});
      return session;
   }

   // Run a read on the caller's thread through that thread's reader.
   template <class F>
   auto reading(State& state, F&& function)
   {
      accounting::check();
      auto  body  = [&](Engine::read_session& session)
      {
         decltype(auto) result = std::forward<F>(function)(session);
         accounting::check();
         return result;
      };
      if (auto* session = threadReader(state))
         return body(*session);
      return state.readers.use(*state.engine, body);
   }
   template <class F>
   auto reading(const shared_root& source, F&& function)
   {
      return reading(*source->state, std::forward<F>(function));
   }

   void readValue(const shared_root&        source,
                  Cursor&                   cursor,
                  std::vector<char>*        value,
                  std::vector<shared_root>* roots)
   {
      if (value)
         value->clear();
      if (roots)
         roots->clear();
      if (cursor.is_subtree())
      {
         if (!roots)
            return;
         auto       list    = cursor.subtree_cursor();
         const auto encoded = list.get<std::string>(countKey);
         if (!encoded || encoded->size() != 4)
            throw std::runtime_error("invalid root-list header");
         std::uint32_t count = 0;
         for (unsigned i = 0; i < 4; ++i)
            count = (count << 8) | static_cast<unsigned char>((*encoded)[i]);
         if (count > 4096)
            throw std::runtime_error("invalid root-list length");
         roots->resize(count);
         for (std::uint32_t i = 0; i < count; ++i)
         {
            accounting::check();
            const auto key = indexKey(i);
            if (!list.lower_bound(bytes(key)) || list.key() != bytes(key))
               continue;
            if (!list.is_subtree())
               throw std::runtime_error("invalid owned root-list entry");
            (*roots)[i] = retain(source->state, list.subtree_shared());
         }
      }
      else if (value)
      {
         const auto v = cursor.value<std::string>();
         if (!v)
            throw std::runtime_error("invalid byte value");
         value->assign(v->begin(), v->end());
      }
   }

   read_session::read_session(std::shared_ptr<database_view> v) : view(std::move(v)) {}
   read_session::~read_session() = default;
   bool read_session::get(const shared_root&        source,
                          std::span<const char>     key,
                          std::vector<char>*        value,
                          std::vector<shared_root>* roots)
   {
      if (!source)
         return false;
      if (source->state != view->state)
         throw std::runtime_error("foreign storage root");
      return reading(source,
                     [&](Engine::read_session& session)
                     {
                        auto c = session.borrow_cursor(source->tree);
                        // A caller with a buffer for the bytes, which is nearly
                        // every read: the store's point read, which keeps no
                        // cursor position, copied once into the buffer
                        // (gofractally/psibase#2402). What the caller is given
                        // is what readValue gives.
                        if (value)
                        {
                           try
                           {
                              switch (c.get_point(bytes(key), [&](std::string_view v)
                                                  { value->assign(v.begin(), v.end()); }))
                              {
                                 case adb::point_result::not_found:
                                    return false;
                                 case adb::point_result::found:
                                    if (roots)
                                       roots->clear();
                                    return true;
                                 case adb::point_result::subtree:
                                    break;
                              }
                           }
                           catch (const sal_art_ref::invalid_type&)
                           {
                              // Not bytes and not a tree (nothing the node
                              // writes): answered below, as it always was.
                           }
                        }
                        // A root list, and a caller that asks only whether the
                        // key is there (or only for roots): the cursor, which
                        // does not read the value. The point read would. Unchanged.
                        if (!c.lower_bound(bytes(key)) || c.key() != bytes(key))
                           return false;
                        readValue(source, c, value, roots);
                        return true;
                     });
   }
   std::optional<std::vector<char>> read_session::get(const shared_root&    source,
                                                      std::span<const char> key)
   {
      std::vector<char> result;
      if (!get(source, key, &result, nullptr))
         return {};
      return result;
   }

   // The three seeks of the node. Each is the search of a range of keys,
   // from one of its ends: nothing outside the range is looked at.
   struct Seek
   {
      enum Kind
      {
         lower,  // the first key >= key that agrees with key on `match` bytes
         less,   // the last key < key that agrees with key on `match` bytes
         max     // the last key that starts with key
      };
      Kind        kind;
      std::size_t match = 0;
      // From the top of its range, or from the bottom
      bool fromTheTop() const { return kind != lower; }
   };
   // What a seek for `key` may find: the keys k with lower <= k < upper, and
   // an empty `upper` is no upper bound (the form of the cursors' first and
   // last). False: no key at all.
   //
   //            lower            upper
   //   lower    key              the end of the prefix key[0, match)
   //   less     key[0, match)    key
   //   max      key              the end of the prefix key
   //
   // The end of a prefix is prefixEnd: the least key greater than every key
   // that starts with it, and none (empty) for the empty prefix and for one
   // of 0xff bytes only. No key is less than the empty key, and none agrees
   // with `key` on more bytes than `key` has. (`end`: what `upper` is a view
   // of where it is not one of `key`.)
   bool rangeOf(Seek              seek,
                std::string_view  key,
                std::string_view& lower,
                std::string_view& upper,
                std::string&      end)
   {
      if (seek.kind != Seek::max && seek.match > key.size())
         return false;
      if (seek.kind == Seek::less)
      {
         lower = key.substr(0, seek.match);
         upper = key;
         return lower < key;
      }
      lower = key;
      end   = prefixEnd(seek.kind == Seek::max ? key : key.substr(0, seek.match));
      upper = end;
      return true;
   }
   bool seek(const shared_root&        source,
             std::span<const char>     key,
             Seek                      kind,
             std::vector<char>*        outKey,
             std::vector<char>*        value,
             std::vector<shared_root>* roots)
   {
      if (!source)
         return false;
      std::string_view lower, upper;
      std::string      end;
      if (!rangeOf(kind, bytes(key), lower, upper, end))
      {
         // No key to find and nothing searched: still a storage call that
         // the caller's budget has to be able to stop.
         accounting::check();
         return false;
      }
      return reading(
          source,
          [&](Engine::read_session& session)
          {
             auto c = session.borrow_cursor(source->tree);
             if (!(kind.fromTheTop() ? c.last(lower, upper) : c.first(lower, upper)))
                return false;
             // Copy after seeking: old callers commonly alias input key/outKey.
             if (outKey)
                outKey->assign(c.key().begin(), c.key().end());
             readValue(source, c, value, roots);
             return true;
          });
   }
   bool read_session::get_greater_equal(const shared_root&        r,
                                        std::span<const char>     k,
                                        std::size_t               m,
                                        std::vector<char>*        o,
                                        std::vector<char>*        v,
                                        std::vector<shared_root>* s)
   {
      if (r && r->state != view->state)
         throw std::runtime_error("foreign storage root");
      return seek(r, k, Seek{Seek::lower, m}, o, v, s);
   }
   bool read_session::get_less_than(const shared_root&        r,
                                    std::span<const char>     k,
                                    std::size_t               m,
                                    std::vector<char>*        o,
                                    std::vector<char>*        v,
                                    std::vector<shared_root>* s)
   {
      if (r && r->state != view->state)
         throw std::runtime_error("foreign storage root");
      return seek(r, k, Seek{Seek::less, m}, o, v, s);
   }
   bool read_session::get_max(const shared_root&        r,
                              std::span<const char>     k,
                              std::vector<char>*        o,
                              std::vector<char>*        v,
                              std::vector<shared_root>* s)
   {
      if (r && r->state != view->state)
         throw std::runtime_error("foreign storage root");
      return seek(r, k, Seek{Seek::max}, o, v, s);
   }
   bool read_session::is_empty(const shared_root&    r,
                               std::span<const char> lower,
                               std::span<const char> upper)
   {
      if (!r)
         return true;
      if (r->state != view->state)
         throw std::runtime_error("foreign storage root");
      return reading(r,
                     [&](Engine::read_session& session)
                     {
                        auto c = session.borrow_cursor(r->tree);
                        return !c.lower_bound(bytes(lower)) ||
                               (!upper.empty() && c.key() >= bytes(upper));
                     });
   }

   shared_root read_session::get_tree(const shared_root& source, std::span<const char> key)
   {
      if (!source)
         return {};
      if (source->state != view->state)
         throw std::runtime_error("foreign storage root");
      return reading(source,
                     [&](Engine::read_session& session) -> shared_root
                     {
                        auto c = session.borrow_cursor(source->tree);
                        if (!c.lower_bound(bytes(key)) || c.key() != bytes(key) || !c.is_subtree())
                           return {};
                        return std::make_shared<const root>(source->state, c.subtree_shared());
                     });
   }

   // ---- changes kept aside -------------------------------------------------
   struct delta::impl
   {
      psitri::pooled_delta_store store;
   };
   delta::delta()                            = default;
   delta::delta(delta&&) noexcept            = default;
   delta& delta::operator=(delta&&) noexcept = default;
   delta::~delta()                           = default;
   void delta::put(std::span<const char> key, std::span<const char> value)
   {
      if (!self)
         self = std::make_unique<impl>();
      self->store->put(storage::bytes(key), storage::bytes(value));
   }
   void delta::erase(std::span<const char> key)
   {
      if (!self)
         self = std::make_unique<impl>();
      self->store->erase(storage::bytes(key));
   }
   bool delta::empty() const noexcept
   {
      return !self || self->store->empty();
   }
   std::uint64_t delta::bytes() const noexcept
   {
      return self ? self->store->bytes() : 0;
   }
   delta::mark delta::save()
   {
      if (!self)
         return {};
      const auto m = self->store->save();
      return {m.root, m.size};
   }
   void delta::restore(const mark& m)
   {
      if (self)
         self->store->restore({m.root, m.size});
   }
   void delta::clear() noexcept
   {
      if (self)
         self->store->clear();
   }

   // ---- what the searches through them found empty ---------------------------
   namespace
   {
      // The key after `key` in the order of keys
      std::string keyAfter(std::string_view key)
      {
         std::string result;
         result.reserve(key.size() + 1);
         result.assign(key);
         result.push_back('\0');
         return result;
      }
   }  // namespace
   void walked::insert(stretch&& made)
   {
      // Not kept: the stretches that are there stay, and are as true
      if (made.from.size() > longest || made.to.size() > longest)
         return;
      made.changed = made.used = ++clock;
      // Whatever the new stretch overlaps is part of it now, and where one of
      // those reaches further than the new one, at either end, so does the
      // new one. (An end may be the bound of a search, and a stretch may begin
      // on one side of a bound and end on the other.) What only touches it,
      // ending where it begins or beginning where it ends, stays apart:
      // forward() and backward() go from one to the next.
      //
      // The one before, when it reaches into the new one:
      auto first = std::lower_bound(stretches.begin(), stretches.end(), made.from,
                                    [](const stretch& s, const std::string& key)
                                    { return s.from < key; });
      if (first != stretches.begin())
      {
         const auto before = std::prev(first);
         if (before->to_end || before->to > made.from)
         {
            first     = before;
            made.from = before->from;
         }
      }
      // And every one that begins before the new one ends, as that end moves:
      auto last = first;
      while (last != stretches.end() && (made.to_end || last->from < made.to))
      {
         if (last->to_end)
         {
            made.to_end = true;
            made.to.clear();
         }
         else if (!made.to_end && last->to > made.to)
            made.to = last->to;
         ++last;
      }
      first = stretches.erase(first, last);
      stretches.insert(first, std::move(made));
      if (stretches.size() > capacity)
         stretches.erase(std::min_element(stretches.begin(), stretches.end(),
                                          [](const stretch& a, const stretch& b)
                                          { return a.used < b.used; }));
   }
   void walked::put(std::span<const char> k)
   {
      const auto key = storage::bytes(k);
      // The stretch `key` is in: the last that begins at or before it
      auto it = std::upper_bound(stretches.begin(), stretches.end(), key,
                                 [](std::string_view key, const stretch& s)
                                 { return key < s.from; });
      if (it == stretches.begin())
         return;
      --it;
      if (!it->to_end && key >= it->to)
         return;
      // No row before the new one, and none after it, as far as was known
      stretch whole = std::move(*it);
      stretches.erase(it);
      if (whole.from < key)
         insert(stretch{.from = whole.from, .to = std::string(key)});
      auto next = keyAfter(key);
      if (whole.to_end || next < whole.to)
         insert(
             stretch{.from = std::move(next), .to = std::move(whole.to), .to_end = whole.to_end});
   }
   void walked::rollback(std::uint64_t point)
   {
      std::erase_if(stretches, [&](const stretch& s) { return s.changed > point; });
   }
   bool walked::forward(std::string& key, bool& nothing)
   {
      bool moved = false;
      nothing    = false;
      for (;;)
      {
         auto it = std::upper_bound(stretches.begin(), stretches.end(), key,
                                    [](const std::string& key, const stretch& s)
                                    { return key < s.from; });
         if (it == stretches.begin())
            break;
         --it;
         if (!it->to_end && key >= it->to)
            break;
         it->used = ++clock;
         moved    = true;
         if (it->to_end)
         {
            nothing = true;
            break;
         }
         key = it->to;  // and on, if another stretch begins there
      }
      return moved;
   }
   void walked::forward_found(std::string_view        asked,
                              std::string_view        upper,
                              const std::string_view* found)
   {
      stretch made;
      made.from = asked;
      // The stretch the search was asked from inside of is the start of this one
      auto it = std::upper_bound(stretches.begin(), stretches.end(), asked,
                                 [](std::string_view key, const stretch& s)
                                 { return key < s.from; });
      if (it != stretches.begin() && ((--it)->to_end || asked < it->to))
      {
         // It says as much already: it ends at the row found, or reaches the
         // bound nothing was found below
         const bool said = found ? !it->to_end && it->to == *found
                                 : it->to_end || (!upper.empty() && it->to >= upper);
         if (said)
         {
            it->used = ++clock;  // as it was
            return;
         }
         made.from = it->from;
      }
      if (found)
         made.to = *found;
      else if (upper.empty())
         made.to_end = true;
      else
         made.to = upper;
      if (!made.to_end && made.to <= made.from)
         return;  // found where it was asked for
      insert(std::move(made));
   }
   // The stretch a bound is in or at the end of: it begins below the bound and
   // reaches it. With no bound, the stretch that has no end.
   bool walked::backward(std::string& bound, bool& bounded)
   {
      bool moved = false;
      for (;;)
      {
         auto it = stretches.end();
         if (!bounded)
         {
            if (stretches.empty() || !stretches.back().to_end)
               break;
            --it;
         }
         else
         {
            it = std::lower_bound(stretches.begin(), stretches.end(), bound,
                                  [](const stretch& s, const std::string& key)
                                  { return s.from < key; });
            if (it == stretches.begin())
               break;
            --it;
            if (!it->to_end && it->to < bound)
               break;
         }
         it->used = ++clock;
         moved    = true;
         bound    = it->from;  // and on, if another stretch ends there
         bounded  = true;
      }
      return moved;
   }
   void walked::backward_found(const std::string_view* asked,
                               std::string_view        lower,
                               const std::string_view* found)
   {
      stretch made;
      made.from = found ? keyAfter(*found) : std::string(lower);
      // The stretch the bound asked for is in is the end of this one
      auto it = stretches.end();
      if (!asked)
      {
         if (!stretches.empty() && stretches.back().to_end)
            --it;
      }
      else
      {
         it = std::lower_bound(stretches.begin(), stretches.end(), *asked,
                               [](const stretch& s, std::string_view key) { return s.from < key; });
         if (it == stretches.begin() || (!(--it)->to_end && it->to < *asked))
            it = stretches.end();
      }
      if (it != stretches.end())
      {
         // It says as much already: it begins after the row found, or at or
         // before the bound nothing was found above
         if (it->from <= made.from)
         {
            it->used = ++clock;  // as it was
            return;
         }
         made.to     = it->to;
         made.to_end = it->to_end;
      }
      else if (asked)
         made.to = *asked;
      else
         made.to_end = true;
      if (!made.to_end && made.to <= made.from)
         return;  // found right below the bound, or a range of no keys
      insert(std::move(made));
   }

   namespace
   {
      // Stands in for the tree of a null root: nothing in it.
      struct EmptyCursor
      {
         bool             seek_begin() { return false; }
         bool             lower_bound(std::string_view) { return false; }
         bool             upper_bound(std::string_view) { return false; }
         bool             seek_last() { return false; }
         bool             first(std::string_view, std::string_view) { return false; }
         bool             last(std::string_view, std::string_view) { return false; }
         bool             next() { return false; }
         bool             prev() { return false; }
         bool             is_end() const { return true; }
         bool             is_rend() const { return true; }
         bool             is_subtree() { return false; }
         std::string_view key() const { return {}; }
         template <class T = std::string>
         std::optional<T> value()
         {
            return {};
         }
         template <class F>
         bool get_value(F&&)
         {
            return false;
         }
         template <class F>
         bool get(std::string_view, F&&)
         {
            return false;
         }
         template <class T = std::string>
         std::optional<T> get(std::string_view)
         {
            return {};
         }
      };
      static_assert(adb::ranged_cursor<EmptyCursor>);

      // The tree's cursor as the merged cursor is given it, counting how often
      // the merged cursor turns to it. A search that steps over removals turns
      // to the tree for each of them: for its key, to compare, and with a step
      // when the row there is the removed one. The count is a measure of how
      // far a search went, for what is worth remembering (walked), and of
      // nothing else.
      struct CountedCursor
      {
         Cursor         c;
         std::uint32_t* turns;
         bool           seek_begin() { return c.seek_begin(); }
         bool           lower_bound(std::string_view key) { return c.lower_bound(key); }
         bool           upper_bound(std::string_view key) { return c.upper_bound(key); }
         bool           seek_last() { return c.seek_last(); }
         bool           first(std::string_view lower, std::string_view upper)
         {
            return c.first(lower, upper);
         }
         bool last(std::string_view lower, std::string_view upper) { return c.last(lower, upper); }
         bool next()
         {
            ++*turns;
            return c.next();
         }
         bool prev()
         {
            ++*turns;
            return c.prev();
         }
         bool             is_end() const { return c.is_end(); }
         bool             is_rend() const { return c.is_rend(); }
         bool             is_subtree() { return c.is_subtree(); }
         std::string_view key() const
         {
            ++*turns;
            return c.key();
         }
         template <class T = std::string>
         std::optional<T> value()
         {
            return c.template value<T>();
         }
         template <class F>
         bool get_value(F&& f)
         {
            return c.get_value(std::forward<F>(f));
         }
         template <class F>
         bool get(std::string_view key, F&& f)
         {
            return c.get(key, std::forward<F>(f));
         }
         template <class T = std::string>
         std::optional<T> get(std::string_view key)
         {
            return c.template get<T>(key);
         }
      };
      static_assert(adb::ranged_cursor<CountedCursor>);
      static_assert(walked::longest == psitri::max_key_size + 1);

      // The same seeks on a tree seen through changes, with what earlier ones
      // remembered. The search itself is the tree's: the range of keys the
      // seek may find (rangeOf), from one of its ends. The merged cursor looks
      // at nothing outside the range, so the removals of whatever lies before
      // and after it (another table's rows, another service's) cost the
      // search nothing.
      //
      // `memory`: what earlier searches of this tree through these changes
      // found empty (walked). A search that starts in such a stretch starts
      // where the stretch ends, and one that went far or started from a
      // stretch leaves what it went through: the part of its range it found
      // empty, and nothing outside the range.
      //
      // A search went far when the merged cursor turned to the tree often
      // (`turns`), or stepped over many removals of the changes
      // (merged_cursor::skipped): walked::remember_after of either. The
      // second is what the first does not see: removals of rows the tree
      // never had (put and removed in the same block), which the search steps
      // over in the changes alone when the tree has no row left in its range
      // to compare them with.
      template <class Base>
      bool seekMerged(psitri::merged_cursor<Base> c,
                      std::span<const char>       key,
                      Seek                        kind,
                      std::vector<char>*          outKey,
                      std::vector<char>*          value,
                      walked*                     memory = nullptr,
                      const std::uint32_t*        turns  = nullptr)
      {
         std::string_view lower, upper;
         std::string      end;
         if (!rangeOf(kind, bytes(key), lower, upper, end))
            return false;
         const bool remembered = memory && !memory->empty();
         // (`skipped`: read right after the search, before the cursor is
         // asked for anything else)
         auto far = [&](std::uint32_t skipped)
         {
            memory->stepped(skipped);
            return skipped >= memory->remember_after ||
                   (turns && *turns >= memory->remember_after);
         };
         bool found = false;
         if (!kind.fromTheTop())
         {
            std::string start;
            bool        moved = false, nothing = false;
            if (remembered)
            {
               start = lower;
               moved = memory->forward(start, nothing);
            }
            if (nothing)
               return false;
            // (from the end of a stretch that reaches the upper bound:
            // nothing, without a search)
            found              = c.first(moved ? std::string_view{start} : lower, upper);
            const auto skipped = c.skipped();
            if (memory && (far(skipped) || moved))
            {
               const auto at = c.key();
               memory->forward_found(lower, upper, found ? &at : nullptr);
            }
         }
         else
         {
            // Where a stretch the upper bound is in says to go on below
            const bool  bounded = !upper.empty();
            std::string below;
            bool        moved = false, belowBounded = bounded;
            if (remembered)
            {
               below = upper;
               moved = memory->backward(below, belowBounded);
            }
            // A stretch that begins at or before the lower bound: nothing,
            // without a search. (And an empty `below` is "no key", which the
            // cursor would take for "no bound".)
            std::uint32_t skipped = 0;
            if (!(moved && below <= lower))
            {
               found   = c.last(lower, moved ? std::string_view{below} : upper);
               skipped = c.skipped();
            }
            if (memory && (far(skipped) || moved))
            {
               const auto at = c.key();
               memory->backward_found(bounded ? &upper : nullptr, lower, found ? &at : nullptr);
            }
         }
         if (!found)
            return false;
         if (c.is_subtree())
            throw std::runtime_error("root-list read through pending changes");
         // Copy after seeking: callers commonly alias the input key and outKey.
         if (outKey)
            outKey->assign(c.key().begin(), c.key().end());
         if (value)
         {
            value->clear();
            c.get_value([&](std::string_view v) { value->assign(v.begin(), v.end()); });
         }
         return true;
      }
   }  // namespace

   bool read_session::get(const shared_root&     source,
                          const delta&           changes,
                          std::span<const char>  key,
                          std::vector<char>*     value)
   {
      if (changes.self)
         if (const auto* entry = changes.self->store->find(bytes(key)))
         {
            // Answered without touching the store; still a storage call the
            // caller's budget has to be able to stop.
            accounting::check();
            if (entry->removed)
               return false;
            if (value)
            {
               const auto v = entry->value();
               value->assign(v.begin(), v.end());
            }
            return true;
         }
      return get(source, key, value, nullptr);
   }
   static bool seek(database_view&         view,
                    const shared_root&     source,
                    const delta&           changes,
                    psitri::delta_store*   store,
                    std::span<const char>  key,
                    Seek                   kind,
                    std::vector<char>*     outKey,
                    std::vector<char>*     value,
                    walked*                memory)
   {
      if (source && source->state != view.state)
         throw std::runtime_error("foreign storage root");
      // With no changes the tree is searched as it is: there is nothing to
      // step over, and nothing is remembered or looked up.
      if (!store || store->empty())
         return seek(source, key, kind, outKey, value, nullptr);
      if (!source)
      {
         accounting::check();
         return seekMerged(psitri::merged_cursor<EmptyCursor>(store->freeze(), EmptyCursor{}), key,
                           kind, outKey, value, memory);
      }
      return reading(source,
                     [&](Engine::read_session& session)
                     {
                        std::uint32_t turns = 0;
                        return seekMerged(
                            psitri::merged_cursor<CountedCursor>(
                                store->freeze(),
                                CountedCursor{session.borrow_cursor(source->tree), &turns}),
                            key, kind, outKey, value, memory, &turns);
                     });
   }
   bool read_session::get_greater_equal(const shared_root&    r,
                                        const delta&          d,
                                        std::span<const char> k,
                                        std::size_t           m,
                                        std::vector<char>*    o,
                                        std::vector<char>*    v,
                                        walked*               w)
   {
      return seek(*view, r, d, d.self ? &*d.self->store : nullptr, k, Seek{Seek::lower, m}, o, v,
                  w);
   }
   bool read_session::get_less_than(const shared_root&    r,
                                    const delta&          d,
                                    std::span<const char> k,
                                    std::size_t           m,
                                    std::vector<char>*    o,
                                    std::vector<char>*    v,
                                    walked*               w)
   {
      return seek(*view, r, d, d.self ? &*d.self->store : nullptr, k, Seek{Seek::less, m}, o, v,
                  w);
   }
   bool read_session::get_max(const shared_root&    r,
                              const delta&          d,
                              std::span<const char> k,
                              std::vector<char>*    o,
                              std::vector<char>*    v,
                              walked*               w)
   {
      return seek(*view, r, d, d.self ? &*d.self->store : nullptr, k, Seek{Seek::max}, o, v, w);
   }

   write_session::write_session(std::shared_ptr<database_view> v) : read_session(std::move(v)) {}
   void write_session::require_writable() const
   {
      view->state->writable();
   }
   void write_session::apply(shared_root& source, delta& changes, const delta::mark* at)
   {
      if (!changes.self)
         return;
      auto& store   = *changes.self->store;
      auto  pending = at ? store.at({at->root, at->size}) : store.freeze();
      if (pending.begin() == pending.end())
         return;
      auto state = view->state;
      state->writable();
      if (source && source->state != state)
         throw std::runtime_error("foreign storage root");
      // One edit for all of it: each node on the way to a changed key is
      // copied once, however many of the keys below it changed, and the
      // writer's gate is entered once.
      source = state->access.invoke(
          [&]
          {
             auto edit = state->writer->start_write_transaction(native(state, source));
             for (auto it = pending.begin(), end = pending.end(); it != end; ++it)
             {
                accounting::check();
                if (it.value().removed)
                   edit.remove(it.key());
                else
                   edit.upsert(it.key(), it.value().value());
             }
             return publishable(state, edit.get_tree());
          });
   }
   shared_root write_session::get_top_root()
   {
      std::lock_guard lock(view->mutex);
      return view->top;
   }
   void write_session::set_top_root(shared_root source, bool sync)
   {
      auto state = view->state;
      state->writable();
      // Keep publication and the logical view's cached manifest in the same
      // order even when independent callers publish through one physical DB.
      std::lock_guard viewLock(view->mutex);
      auto            updated = state->access.invoke(
          [&]
          {
             auto edit = state->writer->start_write_transaction(native(state, source));
             edit.upsert(identityKey, identity);
             return publishable(state, edit.get_tree());
          });
      accounting::Publication publication;
      if (view->publish)
         state->access.invoke(
             [&]
             {
                // SAL retries interrupted flushes; the publication gate still requires
                // accepted root/effect work to finish before cancellation is reported.
                auto tx = state->writer->start_transaction(topRootIndex);
                tx.primary().set_root(native(state, updated));
                if (sync)
                   tx.commit();
                else
                   tx.commit(psitri::sync_mode::none);
             });
      view->top = std::move(updated);
      publication.finish();
   }
   void write_session::set_head_cache(const shared_root& source)
   {
      auto state = view->state;
      state->writable();
      if (source && source->state != state)
         throw std::runtime_error("foreign storage root");
      if (view->publish)
         state->access.invoke(
             [&] { publishUnflushed(*state->writer, headRootIndex, native(state, source)); });
   }
   shared_root write_session::get_local_root()
   {
      std::lock_guard lock(view->mutex);
      return view->local;
   }
   void write_session::set_local_root(shared_root source)
   {
      auto state = view->state;
      state->writable();
      std::lock_guard         viewLock(view->mutex);
      accounting::Publication publication;
      if (view->publish)
         state->access.invoke(
             [&]
             {
                // Published, never flushed. It survives the process, not a
                // power loss: a later flushed publication of the top root
                // does not make it durable (gofractally/psibase#2432).
                publishUnflushed(*state->writer, localRootIndex, native(state, source));
             });
      else if (source && source->state != state)
         throw std::runtime_error("foreign storage root");
      view->local = std::move(source);
      publication.finish();
   }
   void write_session::upsert(shared_root&          source,
                              std::span<const char> key,
                              std::span<const char> value)
   {
      auto state = view->state;
      state->writable();
      source = state->access.invoke(
          [&]
          {
             auto edit = state->writer->start_write_transaction(native(state, source));
             edit.upsert(bytes(key), bytes(value));
             return publishable(state, edit.get_tree());
          });
   }
   void write_session::upsert(shared_root&                 source,
                              std::span<const char>        key,
                              std::span<const shared_root> roots)
   {
      if (roots.size() > 4096)
         throw std::runtime_error("root-list too large");
      auto state = view->state;
      state->writable();
      source = state->access.invoke(
          [&]
          {
             auto list =
                 state->writer->start_write_transaction(state->writer->create_temporary_tree());
             list.upsert(countKey, bytes(indexKey(roots.size())));
             for (std::uint32_t i = 0; i < roots.size(); ++i)
             {
                accounting::check();
                if (roots[i])
                   list.upsert_subtree(bytes(indexKey(i)), native(state, roots[i]));
             }
             auto edit = state->writer->start_write_transaction(native(state, source));
             edit.upsert_subtree(bytes(key), list.get_tree());
             return publishable(state, edit.get_tree());
          });
   }
   void write_session::upsert_tree(shared_root&          source,
                                   std::span<const char> key,
                                   const shared_root&    tree)
   {
      auto state = view->state;
      state->writable();
      source = state->access.invoke(
          [&]
          {
             auto edit = state->writer->start_write_transaction(native(state, source));
             edit.upsert_subtree(bytes(key), native(state, tree));
             return publishable(state, edit.get_tree());
          });
   }
   void write_session::remove_range(shared_root&          source,
                                    std::span<const char> lower,
                                    std::span<const char> upper)
   {
      auto state = view->state;
      state->writable();
      if (!source)
         return;
      source = state->access.invoke(
          [&]
          {
             auto edit = state->writer->start_write_transaction(native(state, source));
             edit.remove_range_counted(bytes(lower), bytes(upper));
             return publishable(state, edit.get_tree());
          });
   }
   void write_session::remove(shared_root& source, std::span<const char> key)
   {
      auto state = view->state;
      state->writable();
      if (!source)
         return;
      source = state->access.invoke(
          [&]
          {
             auto edit = state->writer->start_write_transaction(native(state, source));
             edit.remove(bytes(key));
             return publishable(state, edit.get_tree());
          });
   }
   std::string readIdentityFile(const std::filesystem::path& path)
   {
      std::ifstream file(path / formatFile, std::ios::binary);
      if (!file)
         throw std::runtime_error("psitri database identity missing");
      return {std::istreambuf_iterator<char>(file), {}};
   }
   void writeIdentityFile(const std::filesystem::path& path)
   {
      const auto filename = path / formatFile;
      int        fd       = ::open(filename.c_str(), O_WRONLY | O_CREAT | O_EXCL, 0644);
      if (fd < 0)
         throw std::runtime_error("cannot create database identity");
      std::size_t offset = 0;
      while (offset < identity.size())
      {
         const auto written = ::write(fd, identity.data() + offset, identity.size() - offset);
         if (written < 0 && errno == EINTR)
            continue;
         if (written <= 0)
            break;
         offset += written;
      }
      auto sync = [](int descriptor)
      {
         int result;
         do
         {
            result = ::fsync(descriptor);
         } while (result < 0 && errno == EINTR);
         return result;
      };
      const bool failed = offset != identity.size() || sync(fd) != 0;
      ::close(fd);
      if (failed)
         throw std::runtime_error("cannot persist database identity");
      fd = ::open(path.c_str(), O_RDONLY | O_DIRECTORY);
      if (fd < 0)
         throw std::runtime_error("cannot open database directory");
      const int result = sync(fd);
      ::close(fd);
      if (result)
         throw std::runtime_error("cannot persist database directory");
   }
   void syncDirectory(const std::filesystem::path& path)
   {
      const int fd = ::open(path.c_str(), O_RDONLY | O_DIRECTORY);
      if (fd < 0)
         throw std::runtime_error("cannot open database directory");
      int result;
      do
      {
         result = ::fsync(fd);
      } while (result < 0 && errno == EINTR);
      ::close(fd);
      if (result)
         throw std::runtime_error("cannot persist database directory");
   }
   void writeInitializingFile(const std::filesystem::path& path)
   {
      const auto filename = path / initFile;
      const int  fd       = ::open(filename.c_str(), O_WRONLY | O_CREAT | O_EXCL, 0644);
      if (fd < 0)
         throw std::runtime_error("cannot begin database initialization");
      int result;
      do
      {
         result = ::fsync(fd);
      } while (result < 0 && errno == EINTR);
      ::close(fd);
      if (result)
         throw std::runtime_error("cannot begin database initialization");
      syncDirectory(path);
   }
   void removeContents(const std::filesystem::path& path)
   {
      std::error_code ignored;
      for (const auto& entry : std::filesystem::directory_iterator(path, ignored))
         std::filesystem::remove_all(entry.path(), ignored);
   }
   database::database(std::shared_ptr<database_view> v) : view(std::move(v)) {}
   database::database(const std::filesystem::path& requested,
                      const database_config&       config,
                      open_mode                    mode)
   {
      // The maintained engine retains these benchmark environment overrides.
      // Reject them before its cached environment is initialized or any store
      // is opened; the node's reported explicit cache policy must be true.
      for (const char* name :
           {"HEART_PAGE_BYTES", "HEART_PINNED_MB", "HEART_READ_CACHE", "HEART_READ_CACHE_SEC"})
         if (std::getenv(name))
            throw std::runtime_error(
                std::string("Unsupported psitri engine environment override ") + name +
                "; psibase uses explicit storage configuration");
      auto state      = std::make_shared<State>();
      state->readonly = mode == open_mode::read_only;
      auto path       = std::filesystem::absolute(mode == open_mode::temporary && requested.empty()
                                                      ? std::filesystem::temp_directory_path()
                                                      : requested)
                            .lexically_normal();
      if (mode == open_mode::temporary)
      {
         std::filesystem::create_directories(path);
         auto pattern = (path / "psibase-temporary-XXXXXX").string();
         if (!::mkdtemp(pattern.data()))
            throw std::system_error(errno, std::generic_category(),
                                    "create temporary psibase database directory");
         // mkdtemp owns a new, empty, private directory. Install cleanup before
         // opening the engine; never adopt or remove a pre-existing store.
         try
         {
            state->path = pattern;
         }
         catch (...)
         {
            ::rmdir(pattern.c_str());
            throw;
         }
         state->temporary = true;
         path             = state->path;
      }
      bool directoryExists = std::filesystem::exists(path);
      if (std::filesystem::exists(path / initFile))
      {
         const bool complete = std::filesystem::exists(path / formatFile) &&
                               readIdentityFile(path) == identity;
         if (complete)
         {
            // Only removing the marker was left to do.
            if (!state->readonly)
               std::filesystem::remove(path / initFile);
         }
         else if (mode == open_mode::read_only || mode == open_mode::read_write)
            throw std::runtime_error(
                "database does not exist: its initialization was interrupted");
         else
            // An earlier initialization of this directory stopped before the
            // identity was durable. Nothing was ever published from it.
            removeContents(path);
      }
      const bool nonempty = directoryExists && !std::filesystem::is_empty(path);
      const bool existing = std::filesystem::exists(path / formatFile);
      if (existing && readIdentityFile(path) != identity)
         throw std::runtime_error("unsupported psibase storage format");
      if (nonempty && !existing)
         throw std::runtime_error("unidentified database directory; use a fresh psitri database");
      if ((mode == open_mode::read_only || mode == open_mode::read_write) && !existing)
         throw std::runtime_error("database does not exist");
      if (mode == open_mode::create_new && nonempty)
         throw std::runtime_error("database already exists");
      if (mode == open_mode::trunc && existing)
         std::filesystem::remove_all(path);
      const bool fresh = !existing || mode == open_mode::trunc;
      // A store whose last writer never closed it (killed, crashed, fail-stopped) is
      // recovered by the engine on the next read-write open. Recovery writes, so a
      // read-only open cannot do it and must not read through what was left behind.
      const bool unclean = !fresh && !Engine::database::closed_cleanly(path);
      if (unclean && state->readonly)
         throw std::runtime_error(
             "database was not shut down cleanly; open it read-write once to recover it");
      state->path = path;
      view        = std::make_shared<database_view>();
      view->state = state;
      const bool createdDirectory = fresh && !std::filesystem::exists(path);
      try
      {
         if (fresh && !state->temporary)
         {
            std::filesystem::create_directories(path);
            writeInitializingFile(path);
         }
         state->access.invoke(
             [&]
             {
                Engine::config cfg;
                // A temporary store is deleted when it closes; nothing in it can
                // outlive the process, so it never pays for a flush.
                cfg.sync_mode = state->temporary || config.sync == durability::none
                                    ? psitri::sync_mode::none
                                    : config.sync == durability::full ? psitri::sync_mode::full
                                                                      : psitri::sync_mode::fsync;
                // A flushed commit is only as good as the proof that all of it
                // reached the disk: checksum what each durable commit covers so a
                // power-loss rebuild can tell a complete flush from a partial one.
                cfg.checksum_on_commit = cfg.sync_mode != psitri::sync_mode::none;
                cfg.enable_read_cache        = false;
                cfg.max_pinned_cache_size_mb = 0;
                // The store's bounds (gofractally/psibase#2322): a write that
                // needs room beyond them is refused with psitri::storage_full.
                if (config.max_bytes)
                   cfg.max_database_size = static_cast<std::int64_t>(config.max_bytes);
                cfg.min_free_disk_space = static_cast<std::int64_t>(config.min_free_bytes);
                if (!fresh && !unclean)
                {
                   // Validate the native manifest in genuine read-only mode before
                   // acquiring a writable engine/session. Never repair another store.
                   auto check  = Engine::database::open(path, psitri::open_mode::read_only, cfg);
                   auto reader = check->start_read_session();
                   if (reader->create_cursor(0).get<std::string>(identityKey) != identity)
                      throw std::runtime_error("psibase manifest identity mismatch");
                }
                state->engine = Engine::database::open(
                    path,
                    state->readonly ? psitri::open_mode::read_only
                                    : (fresh ? psitri::open_mode::create_only
                                             : psitri::open_mode::open_existing),
                    cfg);
                if (state->readonly)
                {
                   auto reader = state->engine->start_read_session();
                   view->top   = retain(state, reader->get_root(0));
                   view->local = retain(state, reader->get_root(localRootIndex));
                }
                else
                {
                   state->writer = state->engine->start_write_session();
                   if (fresh)
                   {
                      auto tx = state->writer->start_transaction(0);
                      tx.upsert(identityKey, identity);
                      tx.commit();
                   }
                   view->top   = publishable(state, state->writer->get_root(0));
                   view->local = publishable(state, state->writer->get_root(localRootIndex));
                   // The sidecar identified this store as ours; after recovery the
                   // manifest must still agree before anything is published to it.
                   if (unclean &&
                       state->writer->get_root(0).get<std::string>(identityKey) != identity)
                      throw std::runtime_error("psibase manifest identity mismatch");
                }
             });
         if (fresh)
         {
            writeIdentityFile(path);
            if (!state->temporary)
               std::filesystem::remove(path / initFile);
         }
      }
      catch (...)
      {
         if (fresh && !state->temporary)
         {
            // Close the engine, then take back everything this constructor created,
            // so the same path can be initialized again. An existing store is never
            // touched: `fresh` means the directory was absent or empty.
            const auto owner = std::move(state);
            view.reset();
            owner->access.invoke(
                [&]
                {
                   owner->readers.close();
                   owner->threadReaders.clear();
                   owner->writer.reset();
                   owner->engine.reset();
                },
                true);
            removeContents(path);
            if (createdDirectory)
            {
               std::error_code ignored;
               std::filesystem::remove(path, ignored);
            }
         }
         throw;
      }
   }
   std::shared_ptr<database> database::clone() const
   {
      auto result     = std::make_shared<database_view>();
      result->state   = view->state;
      result->publish = false;
      {
         std::lock_guard lock(view->mutex);
         result->top   = view->top;
         result->local = view->local;
      }
      return std::shared_ptr<database>(new database(std::move(result)));
   }
   cache_root database::get_cache_root() const
   {
      return cache_root(view->state);
   }

   namespace
   {
      State& cacheState(const std::shared_ptr<database_state>& state)
      {
         return static_cast<State&>(*state);
      }
      // A read of the cache root on the caller's thread. Unlike `reading`, it
      // is not charged to, or cancelled with, the request that happens to
      // need a module: the module is the node's, not the request's.
      template <class F>
      auto readingCache(State& state, F&& function)
      {
         if (auto* session = threadReader(state))
            return function(*session);
         return state.readers.use(*state.engine, function);
      }
      // One change to the cache root: continue from what is published, edit
      // copy-on-write, publish without a flush. Readers see the root before
      // or after, never between. Runs on the root's writer thread; returns
      // once the change is published.
      void editCache(State& state, const CacheWriter::Change& change)
      {
         if (state.readonly)
            return;
         CacheWriter* writer;
         {
            std::lock_guard lock(state.cacheWriterMutex);
            if (!state.cacheWriter)
               state.cacheWriter = std::make_unique<CacheWriter>(*state.engine);
            writer = state.cacheWriter.get();
         }
         writer->apply(change);
      }
   }  // namespace

   cache_root::cache_root(std::shared_ptr<database_state> state) : state(std::move(state)) {}

   std::thread::id cache_root::writer_thread() const
   {
      auto&           s = cacheState(state);
      std::lock_guard lock(s.cacheWriterMutex);
      return s.cacheWriter ? s.cacheWriter->id() : std::thread::id{};
   }

   void cache_root::set_write_hook(void (*hook)())
   {
      CacheWriter::cacheWriteHook = hook;
   }

   bool cache_root::writable() const noexcept
   {
      return !cacheState(state).readonly;
   }

   std::optional<std::vector<char>> cache_root::get(std::span<const char> key)
   {
      std::optional<std::vector<char>> result;
      readingCache(cacheState(state),
                   [&](Engine::read_session& session)
                   {
                      auto cursor = session.create_cursor(cacheRootIndex);
                      cursor.get(bytes(key), [&](std::string_view value)
                                 { result.emplace(value.begin(), value.end()); });
                      return 0;
                   });
      return result;
   }

   void cache_root::put(std::span<const char> key, std::span<const char> value)
   {
      editCache(cacheState(state),
                [&](Engine::write_session& writer)
                {
                   auto edit = writer.start_write_transaction(writer.get_root(cacheRootIndex));
                   edit.upsert(bytes(key), bytes(value));
                   return edit.get_tree();
                });
   }

   void cache_root::erase(std::span<const char> key)
   {
      editCache(cacheState(state),
                [&](Engine::write_session& writer)
                {
                   auto edit = writer.start_write_transaction(writer.get_root(cacheRootIndex));
                   edit.remove(bytes(key));
                   return edit.get_tree();
                });
   }

   void cache_root::clear()
   {
      editCache(cacheState(state),
                [&](Engine::write_session& writer) { return writer.create_temporary_tree(); });
   }

   std::vector<std::pair<std::vector<char>, std::uint64_t>> cache_root::sizes()
   {
      std::vector<std::pair<std::vector<char>, std::uint64_t>> result;
      readingCache(cacheState(state),
                   [&](Engine::read_session& session)
                   {
                      auto cursor = session.create_cursor(cacheRootIndex);
                      for (bool found = cursor.seek_begin(); found; found = cursor.next())
                      {
                         auto key  = cursor.key();
                         auto size = cursor.value_size();
                         if (size >= 0)
                            result.emplace_back(std::vector<char>(key.begin(), key.end()),
                                                static_cast<std::uint64_t>(size));
                      }
                      return 0;
                   });
      return result;
   }

   std::shared_ptr<write_session> database::start_write_session()
   {
      // A compatibility proxy is also used for reads by existing psibase
      // callers. Read-only State has no native Engine::write_session; every
      // mutating proxy method rejects the operation before touching storage.
      return std::shared_ptr<write_session>(new write_session(view));
   }
   struct owned_writer::impl
   {
      std::shared_ptr<State>                 state;
      std::shared_ptr<Engine::write_session> session;
      std::thread::id                        owner;
   };
   owned_writer::owned_writer() = default;
   owned_writer::~owned_writer()
   {
      // The session is closed while the engine is still open: this holds
      // the state. (On the owning thread, by the contract.)
      if (self)
         self->session.reset();
   }
   void owned_writer::apply(shared_root& source, delta& changes)
   {
      if (!changes.self)
         return;
      if (std::this_thread::get_id() != self->owner)
         throw std::runtime_error("an owned writer is used by the thread that made it");
      auto& store   = *changes.self->store;
      auto  pending = store.freeze();
      if (pending.begin() == pending.end())
         return;
      auto& state = self->state;
      state->writable();
      if (source && source->state != state)
         throw std::runtime_error("foreign storage root");
      auto& session = *self->session;
      auto  edit    = session.start_write_transaction(source ? session.adopt(source->tree)
                                                             : session.create_temporary_tree());
      for (auto it = pending.begin(), end = pending.end(); it != end; ++it)
      {
         accounting::check();
         if (it.value().removed)
            edit.remove(it.key());
         else
            edit.upsert(it.key(), it.value().value());
      }
      // A detached tree: in no root until the chain's writer stores it in a
      // block's entry. Shared, it is immutable from here on.
      source = retain(state, session.share(edit.get_tree()));
   }
   std::shared_ptr<owned_writer> database::start_owned_writer()
   {
      view->state->writable();
      std::shared_ptr<owned_writer> result(new owned_writer);
      result->self          = std::make_unique<owned_writer::impl>();
      result->self->state   = view->state;
      result->self->owner   = std::this_thread::get_id();
      result->self->session = view->state->engine->start_write_session();
      return result;
   }
   std::shared_ptr<read_session> database::start_read_session()
   {
      return std::shared_ptr<read_session>(new read_session(view));
   }
   std::optional<bool> database::is_slow() const
   {
      return std::nullopt;
   }
   usage_info database::usage() const
   {
      auto u = view->state->engine->usage();
      return {.size_bytes      = u.size_bytes,
              .limit_bytes     = u.limit_bytes,
              .disk_bound      = u.bound == psitri::storage_full::bound::disk_space,
              .blocks_reserved = u.blocks_reserved};
   }
   // Node-local statistics (gofractally/psibase#2396): the engine's passive
   // accessor, copied field by field. No lock is taken here or there.
   std::uint64_t database::commit_flushes() const noexcept
   {
      return view->state->engine->commit_flushes();
   }
   health_info database::health() const noexcept
   {
      static_assert(std::tuple_size<decltype(sal::store_health::operations)>::value ==
                    std::tuple_size<decltype(health_info::operations)>::value);
      const auto  h = view->state->engine->health();
      health_info result;
      result.store_bytes                = h.store_bytes;
      result.limit_bytes                = h.limit_bytes;
      result.limit_kind                 = static_cast<std::uint8_t>(h.limit_kind);
      result.cannot_grow                = h.cannot_grow;
      result.compactor_running          = h.compactor_running;
      result.prior_shutdown             = static_cast<std::uint8_t>(h.prior_shutdown);
      result.segment_count              = h.segment_count;
      result.segments_free              = h.segments_free;
      result.segments_active            = h.segments_active;
      result.segments_read_only         = h.segments_read_only;
      result.segments_pending           = h.segments_pending;
      result.segments_queued            = h.segments_queued;
      result.segments_pinned            = h.segments_pinned;
      result.segments_compactable       = h.segments_compactable;
      result.reclaimable_bytes          = h.reclaimable_bytes;
      result.oldest_reader_lag          = h.oldest_reader_lag;
      result.sessions                   = h.sessions;
      result.recycled_queue_depth       = h.recycled_queue_depth;
      result.control_block_zones        = h.control_block_zones;
      result.compactor_heartbeat_age_ms = h.compactor_heartbeat_age_ms;
      result.bytes_written              = h.bytes_written;
      result.compactor_bytes_copied     = h.compactor_bytes_copied;
      result.mlock_failures             = h.mlock_failures;
      result.cache_difficulty           = h.cache_difficulty;
      for (std::size_t i = 0; i < result.operations.size(); ++i)
         result.operations[i] = h.operations[i];
      return result;
   }
   std::uint32_t database::health_segments(health_segment* out,
                                           std::uint32_t   capacity) const
   {
      // The engine fills its own type; ours is copied from it so that the
      // engine's type stays behind this file. (The buffer is the caller's
      // only allocation: the sampler asks at most every ten seconds.)
      std::vector<sal::segment_health> buffer(capacity);
      const auto count = view->state->engine->health_segments(buffer.data(), capacity);
      for (std::uint32_t i = 0; i < count; ++i)
         out[i] = {buffer[i].vage, buffer[i].freed, buffer[i].flags};
      return count;
   }
   store_sizes database::sizes() const
   {
      // The engine's health figures hold the segment size and the thresholds
      // in force (psitri 5fa82ca0): the same passive read as health().
      const auto h = view->state->engine->health();
      return {.segment_size             = h.segment_bytes,
              .compact_threshold        = h.compact_unpinned_threshold_bytes,
              .compact_threshold_pinned = h.compact_pinned_threshold_bytes};
   }
   address_space_info database::address_space() const noexcept
   {
      const auto h = view->state->engine->health();
      return {.asked      = h.address_space_asked_bytes,
              .granted    = h.address_space_granted_bytes,
              .configured = h.max_database_size_bytes};
   }
   std::optional<std::string> capped_store_warning(const address_space_info& a)
   {
      // sal/health.hpp: capped below the configured size exactly when both
      // hold. The first alone is not that (the store asks for four times its
      // limit), nor the second (with no limit it asks for the filesystem's
      // capacity).
      if (!(a.granted < a.asked && a.granted < a.configured))
         return std::nullopt;
      const auto mib = [](std::uint64_t bytes) { return std::to_string(bytes >> 20); };
      return "The database is capped below its configured size: the system granted " +
             mib(a.granted) + " MiB of address space where " + mib(a.asked) +
             " MiB were asked for, and database-max-size is " + mib(a.configured) +
             " MiB. It cannot grow past " + mib(a.granted) + " MiB while this node runs";
   }
   void database::on_full(std::function<void(const full_info&)> f)
   {
      view->state->access.onFull = std::move(f);
   }
   std::filesystem::path database::directory() const
   {
      return view->state->path;
   }
   bool database::read_only() const
   {
      return view->state->readonly;
   }
   bool database::owns(const write_session& writer) const
   {
      return writer.view == view;
   }
}  // namespace psibase::storage
