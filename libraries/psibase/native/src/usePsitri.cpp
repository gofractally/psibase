#include <atomic>
#include <cassert>
#include <condition_variable>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <psibase/Failure.hpp>
#include <psibase/chainLimits.hpp>
#include <psibase/db.hpp>
#include <psibase/deploymentTree.hpp>
#include <system_error>
#include <thread>
#include <utility>

#include <boost/filesystem/operations.hpp>
#include <psibase/CpuAccounting.hpp>
#include <psibase/Socket.hpp>
#include <psibase/nativeTables.hpp>
#include <psibase/headerValidation.hpp>
#include <psibase/indexRequests.hpp>
#include <psibase/stateDelta.hpp>
#include <psibase/storage.hpp>
#include <psibase/storageLayout.hpp>

namespace psibase
{
   namespace layout = storage::layout;

   // TODO: should this be defined in a header or even loaded from the db?
   // It is not consensus, so it's somewhat safe to change it.
   static constexpr std::size_t maxSubjectiveTransactionDepth = 8;

   // The trees of a block's state, as they are stored in the block's entry of
   // the fork database (storageLayout.hpp): a database is either a whole tree
   // or the keys of a tree that begin with the database's byte.
   enum Tree : std::size_t
   {
      objectiveTree,  // BlockPart::objective: service, native, blockLog, blockProof
      eventTree,      // BlockPart::eventIndex0: writeOnly
      lightTree,      // BlockPart::light
      // BlockPart::eventIndex(1) to (3): events1 to events3, the databases
      // of index threads 1 to 3
      // (rust/node/psinode-native/INDEX-THREADS.md). Unlike writeOnly they
      // are state: the same on every node, in the state checksum, in a
      // snapshot and in a state delta.
      events1Tree,
      events2Tree,
      events3Tree,
      numTrees
   };
   static_assert(static_cast<int>(DbId::events2) == static_cast<int>(DbId::events1) + 1);
   static_assert(static_cast<int>(DbId::events3) == static_cast<int>(DbId::events1) + 2);
   // The tree of the events database of an index thread (1 to 3;
   // eventsThread, psibase/indexRequests.hpp).
   static constexpr std::size_t eventsTree(unsigned thread)
   {
      return events1Tree + (thread - 1);
   }
   // (thread 0 is the history index: its database is writeOnly, eventTree)
   static_assert(numTrees == events1Tree + (numIndexThreads - 1));

   // In the objective tree a database's byte is its DbId, and in the
   // node-local tree likewise. These are the store's format.
   static_assert(static_cast<int>(DbId::service) == 0x00);
   static_assert(static_cast<int>(DbId::native) == 0x02);
   static_assert(static_cast<int>(DbId::blockLog) == 0x03);
   static_assert(static_cast<int>(DbId::blockProof) == 0x04);
   static_assert(static_cast<int>(DbId::subjective) == 0x40);
   static_assert(static_cast<int>(DbId::nativeSubjective) == 0x41);
   // The node's records are in the node-local tree under their own bytes
   static_assert(static_cast<int>(DbId::blockConfirm) == 0x60);
   static_assert(static_cast<int>(DbId::producerChange) == 0x61);
   static_assert(static_cast<int>(DbId::firstBlock) == 0x62);
   static_assert(static_cast<int>(DbId::deltaReveal) == 0x63);

   static layout::BlockIdBytes idBytes(const Checksum256& blockId)
   {
      layout::BlockIdBytes result;
      static_assert(sizeof(result) == std::tuple_size<Checksum256>());
      std::memcpy(result.data(), blockId.data(), result.size());
      return result;
   }

   namespace
   {
      bool isIndependent(DbId db)
      {
         return db >= DbId::beginIndependent && db < DbId::endIndependent;
      }
      bool isPersistent(DbId db)
      {
         return db >= DbId::beginIndependent && db < DbId::endPersistent;
      }
      // Where a node-local database is in an IndependentRevision. The
      // persistent ones (subjective, nativeSubjective) are one tree, the
      // node-local root, each under its own byte; it is kept at index 0 and
      // index 1 is not used. The session databases are a tree each.
      std::uint32_t independentIndex(DbId db)
      {
         assert(isIndependent(db) || isNodeRecord(db));
         // (the node's records are in the node-local root too)
         if (isPersistent(db) || isNodeRecord(db))
            return 0;
         return static_cast<std::uint32_t>(db) - static_cast<std::uint32_t>(DbId::beginIndependent);
      }
      constexpr int noPrefix = -1;
      int           independentPrefix(DbId db)
      {
         return isPersistent(db) || isNodeRecord(db) ? static_cast<int>(db) : noPrefix;
      }

      // A key of a database inside its tree.
      std::span<const char> placed(std::vector<char>& buffer, int prefix, std::span<const char> key)
      {
         if (prefix == noPrefix)
            return key;
         buffer.resize(key.size() + 1);
         buffer[0] = static_cast<char>(prefix);
         if (!key.empty())
            std::memcpy(buffer.data() + 1, key.data(), key.size());
         return buffer;
      }
   }  // namespace

   struct Revision
   {
      storage::shared_root roots[numTrees];
      // The block this is the state of, once it is stored in the fork
      // database (or was read from it).
      std::optional<Checksum256> blockId;
      // The byte the `native` database has in roots[objectiveTree]. Not
      // DbId::native only in a view of a set of auth services (lightView): the
      // tree is then a block's light tree and holds nothing else a reader of
      // this revision may ask for.
      std::uint8_t nativePrefix = static_cast<std::uint8_t>(DbId::native);

      Revision()                           = default;
      Revision(const Revision&)            = delete;
      Revision(Revision&&)                 = default;
      Revision& operator=(const Revision&) = delete;
      Revision& operator=(Revision&&)      = default;

      std::shared_ptr<Revision> clone() const
      {
         std::shared_ptr<Revision> result = std::make_shared<Revision>();

         for (uint32_t i = 0; i < numTrees; ++i)
            result->roots[i] = roots[i];
         result->nativePrefix = nativePrefix;

         return result;
      }
   };  // Revision

   namespace
   {
      // The tree of a chain database in a revision, and its byte there.
      struct Place
      {
         std::size_t tree;
         int         prefix;
      };
      Place chainPlace(const Revision& revision, DbId db)
      {
         switch (db)
         {
            case DbId::native:
               return {objectiveTree, revision.nativePrefix};
            case DbId::service:
            case DbId::blockLog:
            case DbId::blockProof:
               return {objectiveTree, static_cast<int>(db)};
            case DbId::writeOnly:
               return {eventTree, noPrefix};
            case DbId::events1:
            case DbId::events2:
            case DbId::events3:
               return {eventsTree(*eventsThread(db)), noPrefix};
            case DbId::prevAuthServices:
               // No database of its own any more: the outgoing auth
               // services in the block's light tree.
               return {lightTree, static_cast<int>(layout::LightPart::authPrevious)};
            default:
               throw std::runtime_error("not a chain database");
         }
      }
      // One set of auth services of a light tree as a revision: its rows read
      // as the `native` database.
      std::shared_ptr<Revision> lightView(const storage::shared_root& light, layout::LightPart part)
      {
         auto result                  = std::make_shared<Revision>();
         result->roots[objectiveTree] = light;
         result->nativePrefix         = static_cast<std::uint8_t>(part);
         return result;
      }
      std::array<char, 2> partRange(std::uint8_t part)
      {
         return {static_cast<char>(part), static_cast<char>(part + 1)};
      }
   }  // namespace

   static std::optional<Checksum256> loadHeadId(storage::read_session&      s,
                                                const storage::shared_root& topRoot)
   {
      std::vector<char> bytes;
      if (!s.get(topRoot, layout::headKey, &bytes, nullptr))
         return std::nullopt;
      Checksum256 id;
      check(bytes.size() == id.size(), "wrong size of the head id");
      std::memcpy(id.data(), bytes.data(), id.size());
      return id;
   }

   // The state of a block from its entry in the fork database. Null when the
   // block has no entry.
   static std::shared_ptr<Revision> loadRevision(storage::read_session&      s,
                                                 const storage::shared_root& topRoot,
                                                 const Checksum256&          blockId)
   {
      const auto id        = idBytes(blockId);
      auto       objective = s.get_tree(topRoot, layout::blockPartKey(id, layout::BlockPart::objective));
      if (!objective)
         return nullptr;
      auto revision                  = std::make_shared<Revision>();
      revision->roots[objectiveTree] = std::move(objective);
      revision->roots[eventTree]     = s.get_tree(topRoot, layout::blockPartKey(id, layout::eventIndex(0)));
      revision->roots[lightTree]     = s.get_tree(topRoot, layout::blockPartKey(id, layout::BlockPart::light));
      // (a part that is not there is an empty database)
      for (unsigned thread = 1; thread < numIndexThreads; ++thread)
         revision->roots[eventsTree(thread)] =
             s.get_tree(topRoot, layout::blockPartKey(id, layout::eventIndex(thread)));
      revision->blockId              = blockId;
      return revision;
   }

   struct SharedDatabaseImpl
   {
      std::shared_ptr<storage::database> trie;
      // The directory the database was opened at (SharedDatabase::root)
      std::filesystem::path root;

      DatabaseCallbacks* callbacks = nullptr;

      mutable std::mutex   topMutex;
      storage::shared_root topRoot;

      mutable std::mutex              headMutex;
      std::shared_ptr<const Revision> head;

      // The write lock of the node-local (subjective) databases
      // (gofractally/psibase#2276). Whoever may change them holds it for as
      // long as it works on them: a section of a service from its start to
      // its commit or abort, native code for the one row it puts or
      // removes. So there is one writer at a time, what it publishes is
      // built on what was published last, nothing is compared or merged,
      // and a section never has to be run a second time. Reading never takes
      // it: a read made outside a section is a read of what was published
      // last, as a query reads the head block.
      //
      // Not a std::mutex: a section runs service code while it holds the
      // lock, and native code reached from that service code on the same
      // thread that tried to write the databases directly would wait for
      // itself for ever. That is refused with an error instead.
      class WriteLock
      {
         std::mutex              mutex;
         std::condition_variable released;
         bool                    held = false;
         std::thread::id         owner;

        public:
         void lock()
         {
            std::unique_lock l{mutex};
            if (held && owner == std::this_thread::get_id())
               throw std::runtime_error(
                   "the node-local database was written directly inside a section that is "
                   "writing it");
            released.wait(l, [&] { return !held; });
            held  = true;
            owner = std::this_thread::get_id();
         }
         bool try_lock()
         {
            std::lock_guard l{mutex};
            if (held)
               return false;
            held  = true;
            owner = std::this_thread::get_id();
            return true;
         }
         void unlock()
         {
            {
               std::lock_guard l{mutex};
               held  = false;
               owner = {};
            }
            released.notify_one();
         }
      };
      mutable WriteLock subjectiveMutex;
      // Guards only the value of `subjective`. A writer
      // holds subjectiveMutex for as long as it is writing;
      // readers that only need the current roots must not wait behind that.
      // Every execution context takes those roots when it is created, and on
      // a producer verifying signatures a sixth of the main thread's time
      // was spent waiting here for the service thread's commits.
      // Lock order: subjectiveMutex, then this.
      mutable std::mutex  subjectiveSnapshotMutex;
      void setSubjective(IndependentRevision&& next)
      {
         std::lock_guard l{subjectiveSnapshotMutex};
         subjective = std::move(next);
      }
      IndependentRevision subjective;

      static constexpr auto numPersistentDatabases =
          static_cast<std::uint32_t>(DbId::endPersistent) -
          static_cast<std::uint32_t>(DbId::beginIndependent);

      SharedDatabaseImpl(const std::filesystem::path&    dir,
                         const storage::database_config& config,
                         storage::open_mode              targetMode)
      {
         // The largest object is 16 MiB
         // Each file must be at least double this
         constexpr std::uint64_t min_size = 32 * 1024 * 1024;
         if (config.hot_bytes < min_size || config.warm_bytes < min_size ||
             config.cool_bytes < min_size || config.cold_bytes < min_size)
         {
            throw std::runtime_error("Requested database size is too small");
         }
         auto nativeDirectory = dir;
         if (targetMode != storage::open_mode::temporary)
         {
            // The node directory also owns configuration, logs and secrets.
            // Keep the strictly identified native store in its own namespace.
            // Never silently start a fresh chain over a prior storage layout.
            for (const char* marker : {"db", "psibase-storage-format", "roots", "segs"})
               if (std::filesystem::exists(dir / marker))
                  throw std::runtime_error(
                      "Database uses a previous storage layout; use a fresh chain directory");
            nativeDirectory /= "state";
         }
         trie = std::make_shared<storage::database>(nativeDirectory, config, targetMode);
         root = targetMode == storage::open_mode::temporary ? trie->directory() : dir;
         auto s  = trie->start_write_session();
         topRoot = s->get_top_root();
         // The head is a key of the fork database: the id of the head block,
         // whose entry holds its state.
         if (auto id = loadHeadId(*s, topRoot))
         {
            auto loaded = loadRevision(*s, topRoot, *id);
            check(loaded != nullptr, "the head block has no entry in the fork database");
            head = std::move(loaded);
         }
         else
            head = std::make_shared<Revision>();
         // The copy of the head's state readers of the store use is made
         // again at every open: it is never what the node reads.
         if (!trie->read_only())
            s->set_head_cache(head->roots[objectiveTree]);

         // The persistent node-local databases are the store's local root,
         // each under its own byte: published without flushing and without
         // touching the fork database.
         subjective[0] = s->get_local_root();
      }

      SharedDatabaseImpl(const SharedDatabaseImpl& other)
      {
         std::scoped_lock lock(other.topMutex, other.headMutex, other.subjectiveMutex);
         trie       = other.trie->clone();
         root       = other.root;
         topRoot    = other.topRoot;
         head       = other.head;
         subjective = other.subjective;
      }

      auto getTopRoot()
      {
         std::lock_guard lock{topMutex};
         return topRoot;
      }

      auto getNativeSubjective(DbId db = DbId::nativeSubjective)
      {
         std::lock_guard l{subjectiveSnapshotMutex};
         return subjective[independentIndex(db)];
      }

      auto getHead()
      {
         std::lock_guard<std::mutex> lock(headMutex);
         return head;
      }

      // Moves the head: the one publication that takes the store's
      // configured durability (database-sync). The head's state is then
      // copied to the head cache root, without a flush.
      void setHead(storage::write_session& session, std::shared_ptr<const Revision> r)
      {
         check(trie->owns(session), "writer belongs to another database view");
         std::optional<accounting::Publication> publication;
         {
            std::lock_guard lock{topMutex};
            auto            proposed = topRoot;
            if (r->blockId)
            {
               // A retained revision may have been pruned or replaced. Link
               // its trees and name it in the same publication.
               linkRevision(session, proposed, idBytes(*r->blockId), *r);
               session.upsert(
                   proposed, layout::headKey,
                   std::span<const char>{reinterpret_cast<const char*>(r->blockId->data()),
                                         r->blockId->size()});
            }
            else
            {
               // Only the state of no block at all has no id: a chain reset
               // to nothing.
               for (const auto& root : r->roots)
                  check(!root, "the head must be a block stored in the fork database");
               session.remove(proposed, layout::headKey);
            }
            publication.emplace();
            session.set_top_root(proposed, true);
            topRoot = std::move(proposed);
            session.set_head_cache(r->roots[objectiveTree]);
            std::lock_guard headLock{headMutex};
            head = std::move(r);
         }
         publication->finish();
      }

      static void linkRevision(storage::write_session&     session,
                               storage::shared_root&       proposed,
                               const layout::BlockIdBytes& id,
                               const Revision&             r)
      {
         session.upsert_tree(proposed, layout::blockPartKey(id, layout::BlockPart::light),
                             r.roots[lightTree]);
         session.upsert_tree(proposed, layout::blockPartKey(id, layout::BlockPart::objective),
                             r.roots[objectiveTree]);
         session.upsert_tree(proposed, layout::blockPartKey(id, layout::eventIndex(0)),
                             r.roots[eventTree]);
         // The databases of index threads 1 to 3: a part is there only
         // when its database has a row, so the entry of a block on a
         // chain without index requests is what it was. A block's entry
         // can be written again, by what gives a block a state without
         // running it (a snapshot loaded where the block has an entry, a
         // tester's commitState): the part of a database that has no row
         // any more goes, or the rows it had would be the state's again.
         for (unsigned thread = 1; thread < numIndexThreads; ++thread)
         {
            const auto part = layout::blockPartKey(id, layout::eventIndex(thread));
            if (const auto& tree = r.roots[eventsTree(thread)])
               session.upsert_tree(proposed, part, tree);
            else
               session.remove(proposed, part);
         }
      }

      // Appends a block to the fork database: its entry is the trees of its
      // state, each linked whole, and what names its state delta where
      // there is one. Committed without a flush; the head has not moved.
      void writeRevision(storage::write_session&             session,
                         const Checksum256&                  blockId,
                         const Revision&                     r,
                         const std::optional<StateDeltaRef>& deltaRef)
      {
         check(trie->owns(session), "writer belongs to another database view");
         const auto      id = idBytes(blockId);
         std::lock_guard lock{topMutex};
         auto            proposed = topRoot;
         linkRevision(session, proposed, id, r);
         if (deltaRef)
         {
            const auto value = layout::deltaRefValue(idBytes(deltaRef->id), deltaRef->size);
            session.upsert(proposed, layout::blockPartKey(id, layout::BlockPart::deltaRef),
                           std::span<const char>{value});
         }
         accounting::Publication publication;
         session.set_top_root(proposed, false);
         topRoot = std::move(proposed);
         publication.finish();
      }

      // Publish the persistent subjective databases. Caller holds subjectiveMutex.
      // Independent of topMutex: block publication and subjective commits only
      // meet at the engine's single-writer step, never across a flush.
      void publishSubjective(storage::write_session& session, const IndependentRevision& proposed)
      {
         session.set_local_root(proposed[0]);
      }

      std::span<DbPtr> persistent()
      {
         return std::span{subjective}.subspan(0, numPersistentDatabases);
      }
      std::span<DbPtr> session() { return std::span{subjective}.subspan(numPersistentDatabases); }
   };  // SharedDatabaseImpl

   namespace
   {
      // A database that holds a join by deltas that did not finish is
      // opened by the join alone (state_delta::joinMark). A temporary
      // database is made new, in a directory of its own below `dir`:
      // there is nothing of it to look at yet.
      void refuseUnfinishedJoinAt(const std::filesystem::path& dir, storage::open_mode mode)
      {
         if (mode == storage::open_mode::temporary)
            return;
         try
         {
            state_delta::refuseUnfinishedJoin(dir);
         }
         catch (state_delta::Fault& e)
         {
            throw std::runtime_error(e.what());
         }
      }
   }  // namespace

   SharedDatabase::SharedDatabase(const std::filesystem::path&    dir,
                                  const storage::database_config& config,
                                  storage::open_mode              mode)
       : impl{(refuseUnfinishedJoinAt(dir, mode),
               std::make_shared<SharedDatabaseImpl>(dir, config, mode))}
   {
   }

   SharedDatabase::SharedDatabase(const std::filesystem::path&    dir,
                                  const storage::database_config& config,
                                  storage::open_mode              mode,
                                  ToJoin)
       : impl{std::make_shared<SharedDatabaseImpl>(dir, config, mode)}
   {
   }

   SharedDatabase SharedDatabase::clone() const
   {
      SharedDatabase result{*this};
      result.impl = std::make_shared<SharedDatabaseImpl>(*impl);
      for (auto& sessionRoot : result.impl->session())
      {
         sessionRoot.reset();
      }
      return result;
   }

   storage::cache_root SharedDatabase::cacheRoot() const
   {
      return impl->trie->get_cache_root();
   }

   ConstRevisionPtr SharedDatabase::getHead()
   {
      return impl->getHead();
   }

   BlockNum SharedDatabase::headBlockNum()
   {
      auto head = impl->getHead();
      if (!head || !head->blockId)
         return 0;
      // A block's id starts with its number
      const auto& id = *head->blockId;
      return (BlockNum{static_cast<unsigned char>(id[0])} << 24) |
             (BlockNum{static_cast<unsigned char>(id[1])} << 16) |
             (BlockNum{static_cast<unsigned char>(id[2])} << 8) |
             BlockNum{static_cast<unsigned char>(id[3])};
   }

   ConstRevisionPtr SharedDatabase::emptyRevision()
   {
      return std::make_shared<Revision>();
   }

   WriterPtr SharedDatabase::createWriter()
   {
      return impl->trie->start_write_session();
   }

   std::shared_ptr<storage::owned_writer> SharedDatabase::createOwnedWriter()
   {
      return impl->trie->start_owned_writer();
   }

   void SharedDatabase::setHead(Writer& writer, ConstRevisionPtr revision)
   {
      return impl->setHead(writer, revision);
   }

   ConstRevisionPtr SharedDatabase::getRevision(Writer& writer, const Checksum256& blockId)
   {
      check(impl->trie->owns(writer), "writer belongs to another database view");
      return loadRevision(writer, impl->getTopRoot(), blockId);
   }

   std::optional<StateDeltaRef> SharedDatabase::getDeltaRef(Writer&            writer,
                                                           const Checksum256& blockId)
   {
      check(impl->trie->owns(writer), "writer belongs to another database view");
      std::vector<char> value;
      if (!writer.get(impl->getTopRoot(),
                      layout::blockPartKey(idBytes(blockId), layout::BlockPart::deltaRef), &value,
                      nullptr))
         return std::nullopt;
      check(value.size() == layout::deltaRefSize,
            "wrong size of the reference of a state delta in the fork database");
      layout::DeltaRefValue bytes;
      std::memcpy(bytes.data(), value.data(), bytes.size());
      StateDeltaRef result;
      std::memcpy(result.id.data(), bytes.data(), result.id.size());
      result.size = layout::deltaRefSizeOf(bytes);
      return result;
   }

   void SharedDatabase::removeRevisions(Writer& writer, const Checksum256& irreversible)
   {
      check(impl->trie->owns(writer), "writer belongs to another database view");
      auto            nativeSubjective = impl->getNativeSubjective();
      std::lock_guard   lock{impl->topMutex};
      auto              proposed        = impl->topRoot;
      const auto        head            = loadHeadId(writer, proposed);
      bool              hasIrreversible = false;
      std::vector<char> tmpKey, scratch;

      // The entries are in height order, each block's parts together. `key`
      // is where the search goes on; `found` is a part of the next block.
      std::vector<char> key{layout::blocksBegin.begin(), layout::blocksBegin.end()};
      std::vector<char> found;
      const std::size_t partKeySize = std::tuple_size<layout::BlockPartKey>();
      auto next = [&](Checksum256& id)
      {
         if (!writer.get_greater_equal(proposed, key, 0, &found, nullptr, nullptr))
            return false;
         if (found.size() != partKeySize || static_cast<std::uint8_t>(found[0]) != layout::blockTag)
            return false;
         std::memcpy(id.data(), found.data() + 1, id.size());
         // past every part of this block
         key.assign(found.begin(), found.end() - 1);
         key.push_back(static_cast<char>(0xff));
         return true;
      };
      auto removeBlock = [&](const Checksum256& id)
      {
         if (head == id)
            return;
         const auto begin = layout::blockPrefix(idBytes(id));
         auto       end   = std::vector<char>(begin.begin(), begin.end());
         end.push_back(static_cast<char>(0xff));
         writer.remove_range(proposed, begin, end);
      };

      // Keep the irreversible block, the head and saved snapshots at or
      // below the irreversible height.
      Checksum256 id;
      std::vector<Checksum256> later;
      while (next(id))
      {
         if (memcmp(id.data(), irreversible.data(), sizeof(BlockNum)) > 0)
         {
            later.push_back(id);
            continue;
         }
         if (id == irreversible)
         {
            hasIrreversible = true;
         }
         else
         {
            tmpKey.clear();
            psio::to_key(snapshotKey(id), tmpKey);
            if (!writer.get(nativeSubjective,
                            placed(scratch, static_cast<int>(DbId::nativeSubjective), tmpKey)))
               removeBlock(id);
         }
      }

      if (hasIrreversible)
      {
         // Remove everything with a blockNum > irreversible's which builds on a block
         // no longer present. (In height order: a block's parent is decided
         // before the block.)
         std::vector<char> statusBytes;
         auto              sk = psio::to_key(statusKey());
         for (const auto& block : later)
         {
            auto objective = writer.get_tree(
                proposed, layout::blockPartKey(idBytes(block), layout::BlockPart::objective));
            if (!objective ||
                !writer.get(objective, placed(scratch, static_cast<int>(StatusRow::db), sk),
                            &statusBytes, nullptr))
               throw std::runtime_error("Status row missing in fork");
            auto status = psio::from_pssz<StatusRow>(psio::trusted{statusBytes});
            if (!status.head)
               throw std::runtime_error("Status row is missing head information in fork");
            if (!writer.get_tree(proposed,
                                 layout::blockPartKey(idBytes(status.head->header.previous),
                                                      layout::BlockPart::objective)))
               removeBlock(block);
         }
      }

      // Pruning does not move the head: no flush.
      accounting::Publication publication;
      writer.set_top_root(proposed, false);
      impl->topRoot = std::move(proposed);
      publication.finish();
   }  // removeRevisions

   void SharedDatabase::kvPutSubjective(Writer&               writer,
                                        DbId                  db,
                                        std::span<const char> key,
                                        std::span<const char> value)
   {
      check(impl->trie->owns(writer), "writer belongs to another database view");
      std::lock_guard l{impl->subjectiveMutex};
      auto            proposedSubjective = impl->subjective;
      std::vector<char> scratch;
      writer.upsert(proposedSubjective[independentIndex(db)], placed(scratch, independentPrefix(db), key),
                    value);
      accounting::Publication publication;
      impl->publishSubjective(writer, proposedSubjective);
      impl->setSubjective(std::move(proposedSubjective));
      publication.finish();
   }

   void SharedDatabase::kvRemoveSubjective(Writer& writer, DbId db, std::span<const char> key)
   {
      check(impl->trie->owns(writer), "writer belongs to another database view");
      std::lock_guard l{impl->subjectiveMutex};
      auto            proposedSubjective = impl->subjective;
      std::vector<char> scratch;
      writer.remove(proposedSubjective[independentIndex(db)], placed(scratch, independentPrefix(db), key));
      accounting::Publication publication;
      impl->publishSubjective(writer, proposedSubjective);
      impl->setSubjective(std::move(proposedSubjective));
      publication.finish();
   }

   std::optional<std::vector<char>> SharedDatabase::kvGetSubjective(Writer&               reader,
                                                                    DbId                  db,
                                                                    std::span<const char> key)
   {
      check(impl->trie->owns(reader), "writer belongs to another database view");
      auto              root = impl->getNativeSubjective(db);
      std::vector<char> scratch;
      return reader.get(root, placed(scratch, independentPrefix(db), key));
   }

   void SharedDatabase::kvWriteSubjective(Writer&                          writer,
                                          DbId                             db,
                                          std::span<const SubjectiveWrite> writes)
   {
      check(impl->trie->owns(writer), "writer belongs to another database view");
      if (writes.empty())
         return;
      std::lock_guard l{impl->subjectiveMutex};
      auto            proposedSubjective = impl->subjective;
      auto&           root               = proposedSubjective[independentIndex(db)];
      std::vector<char> scratch;
      for (const auto& w : writes)
      {
         if (w.value)
            writer.upsert(root, placed(scratch, independentPrefix(db), w.key), *w.value);
         else
            writer.remove(root, placed(scratch, independentPrefix(db), w.key));
      }
      accounting::Publication publication;
      impl->publishSubjective(writer, proposedSubjective);
      impl->setSubjective(std::move(proposedSubjective));
      publication.finish();
   }

   void SharedDatabase::kvScanSubjective(
       Writer&               reader,
       DbId                  db,
       std::span<const char> prefix,
       const std::function<void(std::span<const char> key, std::span<const char> value)>& f)
   {
      check(impl->trie->owns(reader), "writer belongs to another database view");
      auto              root = impl->getNativeSubjective(db);
      std::vector<char> key;
      {
         std::vector<char> scratch;
         auto              first = placed(scratch, independentPrefix(db), prefix);
         key.assign(first.begin(), first.end());
      }
      // the database's byte, if it has one, is before the caller's prefix
      const std::size_t skip  = key.size() - prefix.size();
      const auto        start = key;
      std::vector<char> value;
      while (reader.get_greater_equal(root, key, 0, &key, &value))
      {
         if (key.size() < start.size() || !std::equal(start.begin(), start.end(), key.begin()))
            break;
         f(std::span<const char>{key}.subspan(skip), value);
         // The next key in order
         key.push_back(0);
      }
   }

   std::optional<std::pair<std::vector<char>, std::vector<char>>>
   SharedDatabase::kvGreaterEqualSubjective(Writer& reader, DbId db, std::span<const char> key)
   {
      check(impl->trie->owns(reader), "writer belongs to another database view");
      auto              root   = impl->getNativeSubjective(db);
      const int         prefix = independentPrefix(db);
      std::vector<char> scratch, found, value;
      auto              first = placed(scratch, prefix, key);
      if (!reader.get_greater_equal(root, first, 0, &found, &value))
         return {};
      if (prefix != noPrefix)
      {
         // (another database's row is not this one's)
         if (found.empty() || static_cast<unsigned char>(found[0]) != prefix)
            return {};
         found.erase(found.begin());
      }
      return std::pair{std::move(found), std::move(value)};
   }

   IndependentRevision SharedDatabase::getSubjective()
   {
      std::lock_guard l{impl->subjectiveSnapshotMutex};
      return impl->subjective;
   }

   void SharedDatabase::lockSubjective()
   {
      impl->subjectiveMutex.lock();
   }

   void SharedDatabase::unlockSubjective()
   {
      impl->subjectiveMutex.unlock();
   }

   // The caller holds the write lock and built `updated` on what was
   // published last, so publishing is replacing the roots. Nothing the
   // caller's callbacks need is called from here: no lock of these
   // databases may be held when they run.
   bool SharedDatabase::publishSubjective(Writer&              writer,
                                          IndependentRevision  updated,
                                          SocketChangeSet&&    socketChanges,
                                          Sockets&             sockets,
                                          SocketAutoCloseSet&  closing)
   {
      check(impl->trie->owns(writer), "writer belongs to another database view");
      // Only the irreversible effects are accepted/uncancellable.
      accounting::Publication publication;
      // Applying socket changes can start delivery on a socket (the recv
      // flag), and the action that handles the first message runs on
      // another thread and takes the current subjective roots. It must
      // see the rows this commit writes for that socket, so when there
      // are socket changes readers of the roots are held from the moment
      // the changes apply until the new roots are in place. A proxy lost
      // the first message of a connection through that window. Commits
      // without socket changes, the common case, do not hold readers.
      std::unique_lock snapshot{impl->subjectiveSnapshotMutex, std::defer_lock};
      if (!socketChanges.empty())
         snapshot.lock();
      if (!sockets.applyChanges(std::move(socketChanges), &closing, impl->callbacks))
      {
         publication.finish();
         return false;
      }
      impl->publishSubjective(writer, updated);
      if (snapshot.owns_lock())
         impl->subjective = std::move(updated);
      else
         impl->setSubjective(std::move(updated));
      publication.finish();
      return true;
   }

   std::optional<bool> SharedDatabase::isSlow() const
   {
      return impl->trie->is_slow();
   }

   storage::usage_info SharedDatabase::storageUsage() const
   {
      return impl->trie->usage();
   }

   storage::health_info SharedDatabase::storageHealth() const noexcept
   {
      return impl->trie->health();
   }

   std::uint64_t SharedDatabase::storageCommitFlushes() const noexcept
   {
      return impl->trie->commit_flushes();
   }

   storage::store_sizes SharedDatabase::storageSizes() const
   {
      return impl->trie->sizes();
   }

   storage::address_space_info SharedDatabase::storageAddressSpace() const noexcept
   {
      return impl->trie->address_space();
   }

   std::uint32_t SharedDatabase::storageHealthSegments(storage::health_segment* out,
                                                       std::uint32_t capacity) const
   {
      return impl->trie->health_segments(out, capacity);
   }

   void SharedDatabase::onStorageFull(std::function<void(const storage::full_info&)> f)
   {
      impl->trie->on_full(std::move(f));
   }

   std::filesystem::path SharedDatabase::directory() const
   {
      return impl->trie->directory();
   }

   std::filesystem::path SharedDatabase::root() const
   {
      return impl->root;
   }

   void SharedDatabase::setCallbacks(DatabaseCallbacks* callbacks)
   {
      impl->callbacks = callbacks;
   }

   DatabaseCallbacks* SharedDatabase::getCallbacks() const
   {
      return impl->callbacks;
   }

   struct SubjectiveRevision
   {
      std::size_t                                      socketChangePos;
      IndependentRevision                              db;
      DbPtr                                            temporaryDb;
   };


   // Prints the per-database write counts and returns their sum.
   std::uint64_t psibaseWriteCountsHook();
   struct DatabaseImpl
   {
      SharedDatabase                          shared;
      std::shared_ptr<const Revision>         baseRevision;
      std::shared_ptr<storage::write_session> writeSession;
      std::shared_ptr<storage::read_session>  readSession;
      std::shared_ptr<const Revision>         readOnlyRevision;

      // The open write session. Writes to the chain databases are not made to
      // the trees: they are kept aside, one set of changes per database, and
      // reads see them merged over the tree. They become trees only when a
      // revision is asked for (the end of a block, normally), in one ordered
      // edit per database. A session that is abandoned, which is every
      // speculative execution, never writes to the store at all and so never
      // waits for, or holds up, the store's writer.
      //
      // `work` holds the trees the changes sit on. A nested session is a mark
      // in each set of changes plus the trees as they were, so abandoning it
      // is a rollback to the mark.
      struct Frame
      {
         storage::shared_root  roots[numTrees];
         storage::delta::mark  marks[numTrees];
         // Where `walked` stood: what was remembered since goes with the
         // nested session's changes if it is abandoned
         std::uint64_t         walked[numTrees] = {};
         std::size_t           written = 0;
         // How many accounts were noted for the deployment tree
         // (deploymentCandidates): those noted since go with the nested
         // session's changes if it is abandoned
         std::size_t candidates = 0;
      };
      // The keys the open write session wrote or removed in the databases
      // a state delta covers, in the order of the writes, when the
      // session keeps them (Database::logWrites): what a block's state
      // delta is made from (doc/consensus/state-deltas.md, section 2). A
      // nested session that is abandoned takes its keys with it.
      bool                                           logWrites = false;
      std::vector<std::pair<DbId, std::vector<char>>> written;
      // The accounts whose code row or row of code entries this write
      // session put or removed (deployment::candidate), in the order of
      // the writes; an account is here once for each. They are what the
      // end of a block makes leaves of the deployment tree for
      // (Database::takeDeploymentCandidates), so they follow the changes
      // themselves: a nested session that is abandoned (a transaction
      // that fails) takes away what was noted since it began (abort), one
      // that is committed leaves its own to the session around it, and
      // the end of the write session clears them (endWrite).
      std::vector<std::uint64_t>                     deploymentCandidates;
      bool                                           writing = false;
      Revision                                       work;
      // One set of changes per tree; a database's keys are in it as they
      // are in the tree, with the database's byte.
      std::array<storage::delta, numTrees>           pending;
      // What the ordered searches through a tree's changes found empty, so
      // that the next one does not step over the same removals again
      // (storage::walked, which says what keeps it true). Here: put() tells
      // it of a row; a nested session that is abandoned takes back what was
      // remembered since it began (abort()); the end of the write session,
      // a tree replaced (adoptRoot, adoptEvents) and a tree edited in place
      // (light()) clear it. A removal and a fold need nothing.
      std::array<storage::walked, numTrees>          walked;
      std::vector<Frame>                             frames;
      // The changes of one database are folded into its tree early once they
      // hold this much; their memory is one region of at most 4 GiB. The most
      // a session can hold aside is therefore this plus one value (16 MiB at
      // most) for each chain database. The region is given back to the
      // allocator, not kept on the thread, once it has grown past 8 MiB.
      static constexpr std::uint64_t foldBytes = std::uint64_t(256) << 20;
      std::vector<char>                       keyBuffer;
      std::vector<char>                       valueBuffer;
      // A caller's key with its database's byte before it
      std::vector<char>                       placedKey;

      DbPtr                           temporaryDb;
      // A section's hold on the write lock of the node-local databases
      // (SharedDatabaseImpl::subjectiveMutex). A section is how these
      // databases are written: it takes the lock when it starts and keeps
      // it until it has committed or is abandoned, so it works on the
      // published state, nobody else can publish meanwhile, and it is never
      // run a second time because of another writer. Reading needs no
      // section: outside one, every read is of what was published last
      // and takes no lock. (Reads inside a section see the section's own
      // changes.)
      //
      // The lock is held while the section's service code runs. If that
      // code has to wait for another service to be compiled, the other
      // writers wait with it. Giving the lock up and running the section
      // again in that case is possible, but it is rare and was judged not
      // worth the complexity.
      bool subjectiveLocked   = false;
      // The published roots, for reads outside a section.
      IndependentRevision subjectiveHead;
      // Something was written, so there is something to publish.
      bool subjectiveDirty    = false;
      // checkoutEmptySubjective: a section on empty databases that is never
      // published (a speculative run). It takes no lock.
      bool subjectiveIsolated = false;
      void subjectiveWrite()
      {
         check(!subjectiveRevisions.empty(),
               Cause::refused, "subjectiveCheckout is required to write the subjective database");
         subjectiveDirty = true;
      }
      void releaseSubjective()
      {
         if (subjectiveLocked)
            shared.unlockSubjective();
         subjectiveLocked   = false;
         subjectiveDirty    = false;
         subjectiveIsolated = false;
      }
      std::vector<SocketChange>       socketChanges;
      std::vector<SubjectiveRevision> subjectiveRevisions;
      std::size_t                     subjectiveLimit;
      DatabaseCallbacks::Flags        callbackFlags = {};

      // The byte a database's keys begin with in its tree, or noPrefix.
      int prefix(const Revision& revision, DbId db) const
      {
         if (isIndependent(db) || isNodeRecord(db))
            return independentPrefix(db);
         if (db == DbId::temporary)
            return noPrefix;
         return chainPlace(revision, db).prefix;
      }
      // A key of `db` as it is in the tree. Valid until the next call.
      std::span<const char> key(const Revision& revision, DbId db, std::span<const char> k)
      {
         return placed(placedKey, prefix(revision, db), k);
      }
      // What a seek found, as the caller's database has it: the key without
      // the database's byte. Nothing if it is another database's key.
      std::optional<Database::KVResult> found(const Revision& revision, DbId db)
      {
         const int p = prefix(revision, db);
         if (p == noPrefix)
            return {{{keyBuffer}, {valueBuffer}}};
         if (keyBuffer.empty() || static_cast<unsigned char>(keyBuffer[0]) != p)
            return {};
         return {{std::span<const char>{keyBuffer}.subspan(1), {valueBuffer}}};
      }

      // The row a seek of `db` found, which agrees with `key` on its first
      // `matchKeySize` bytes. The search was given that many (and the
      // database's byte) and looked at no key that does not agree on them
      // (storage, rangeOf): a row it found passes this test, which is kept as
      // the statement of what the caller is promised.
      static std::optional<Database::KVResult> matched(std::optional<Database::KVResult> result,
                                                       std::span<const char>             key,
                                                       std::size_t matchKeySize)
      {
         if (!result)
            return {};
         const bool agrees =
             key.size() >= matchKeySize && result->key.size() >= matchKeySize &&
             (!matchKeySize || !std::memcmp(result->key.data(), key.data(), matchKeySize));
         assert(agrees && "a search found a row outside its range");
         if (!agrees)
            return {};
         return result;
      }

      auto db(auto& revision, DbId db) -> decltype((revision.roots[0]))
      {
         if (isNodeRecord(db))
         {
            // Never a section's: nothing but native code writes them
            // (SharedDatabase::kvPutSubjective), and not inside a section.
            // Read as they are published.
            subjectiveHead = shared.getSubjective();
            return subjectiveHead[independentIndex(db)];
         }
         if (isIndependent(db))
         {
            if (subjectiveRevisions.empty())
            {
               // Not in a section: what is published now. (A write is
               // refused before it gets here, see subjectiveWrite.)
               subjectiveHead = shared.getSubjective();
               return subjectiveHead[independentIndex(db)];
            }
            return subjectiveRevisions.back().db[independentIndex(db)];
         }
         else if (db == DbId::temporary)
         {
            if (!subjectiveRevisions.empty())
            {
               return subjectiveRevisions.back().temporaryDb;
            }
            else
            {
               return temporaryDb;
            }
         }
         else
         {
            return revision.roots[chainPlace(revision, db).tree];
         }
      }

      // Chain databases keep their changes aside; node-local ones are edited as trees.
      static bool keptAside(DbId db)
      {
         return !isIndependent(db) && db != DbId::temporary && !isNodeRecord(db);
      }
      const storage::delta* pendingFor(DbId db) const
      {
         if (!writing || !keptAside(db))
            return nullptr;
         const auto& changes = pending[chainPlace(work, db).tree];
         return changes.empty() ? nullptr : &changes;
      }
      // What the searches through pendingFor(db) have found empty
      storage::walked* walkedFor(DbId db) { return &walked[chainPlace(work, db).tree]; }
      // `key` is the key in the tree (DatabaseImpl::key).
      void put(storage::write_session& session,
               DbId                    db,
               std::span<const char>   key,
               std::span<const char>   value)
      {
         session.require_writable();
         // No store work happens here, but every storage call is a point
         // where an exhausted budget stops the caller.
         accounting::check();
         const auto tree    = chainPlace(work, db).tree;
         auto&      changes = pending[tree];
         // Before the put, so that no stretch says the key is not there
         // however the put ends
         if (!walked[tree].empty())
            walked[tree].put(key);
         changes.put(key, value);
         // (Folding early only bounds memory. The trees of a database
         // with a writer of its own are made when its revision is asked
         // for, outside every nested session: an index thread's events
         // run in nested sessions, and fold() refuses those for it.)
         if (changes.bytes() > foldBytes && !owned[tree])
            fold();
      }
      void erase(storage::write_session& session, DbId db, std::span<const char> key)
      {
         session.require_writable();
         accounting::check();
         pending[chainPlace(work, db).tree].erase(key);
      }
      // Make the trees current: apply every database's changes to its tree and
      // drop them. Each open nested session's saved trees are brought up to its
      // own mark first, so rolling back to it still gives what it saw.
      //
      // The order of the steps is what makes this safe to interrupt. apply()
      // replaces a root only once its whole edit has succeeded, and it can
      // throw part-way (the caller's budget is checked for every key). Each
      // frame's tree is brought up to its mark and the mark reset together,
      // and the session's own tree is brought up before the changes are
      // cleared; whichever step an exception leaves from, every frame's tree
      // plus its mark, and the session's tree plus the changes, still describe
      // the same contents as before. Do not reorder.
      //
      // Cost: one edit per database for the session and one more per open
      // nested session. Meant for once per block (or per snapshot batch), not
      // once per transaction.
      //
      // When reached from put(), it runs under the budget of whatever
      // transaction made the write, and a cancellation there fails that
      // transaction like any other storage call it makes. The fold that ends
      // a block runs from writeRevision(), outside any transaction.
      // A database whose changes stay aside until the revision is written
      // (Database::deferFold): its tree is replaced by one another thread
      // built, and these changes go on top of that.
      std::array<bool, numTrees> deferred = {};
      // Databases whose trees are edited by a writer of this thread's own
      // (Database::setOwnedWriter)
      std::array<std::shared_ptr<storage::owned_writer>, numTrees> owned;
      // A call of the store under a read or a write of a row ended in an
      // exception (Database::storeFailed)
      bool storeFailed = false;
      // For a test: the next call through `stored` fails as the store
      // would
      bool failNextStoreCall = false;
      // What a read or a write of a row asks of the store. An exception
      // from here is the store's (an I/O error, a damaged file, no room, a
      // budget that ran out) and not a refusal of what the caller asked:
      // those are made before the store is asked.
      template <typename F>
      decltype(auto) stored(F&& f)
      {
         try
         {
            if (failNextStoreCall) [[unlikely]]
            {
               failNextStoreCall = false;
               throw std::system_error(std::make_error_code(std::errc::io_error),
                                       "the store failed (as a test asked)");
            }
            return f();
         }
         catch (...)
         {
            storeFailed = true;
            throw;
         }
      }
      void fold(bool all = false)
      {
         check((bool)writeSession, "writeSession is missing");
         for (std::size_t i = 0; i < numTrees; ++i)
         {
            auto& changes = pending[i];
            if (changes.empty() || (deferred[i] && !all))
               continue;
            if (owned[i])
            {
               check(frames.empty(), "an owned writer has no nested sessions");
               owned[i]->apply(work.roots[i], changes);
               changes.clear();
               continue;
            }
            for (auto& frame : frames)
            {
               writeSession->apply(frame.roots[i], changes, &frame.marks[i]);
               frame.marks[i] = {};
            }
            writeSession->apply(work.roots[i], changes);
            changes.clear();
         }
      }
      void endWrite()
      {
         writing  = false;
         deferred = {};
         frames.clear();
         written.clear();
         deploymentCandidates.clear();
         for (auto& changes : pending)
            changes.clear();
         for (auto& stretches : walked)
            stretches.clear();
         for (auto& root : work.roots)
            root.reset();
      }


      template <typename F>
      auto read(F f)
      {
         const auto& revision = [this]() -> const Revision&
         {
            if (readOnlyRevision)
               return *readOnlyRevision;
            check(writing, "no database sessions active");
            return work;
         }();

         if (readSession)
            return f(*readSession, revision);
         else if (writeSession)
            return f(*writeSession, revision);
         else
            throw std::runtime_error("no database sessions active");
      }

      template <typename F>
      auto write(F f)
      {
         check(writeSession && writing, "no database write sessions active");
         return f(*writeSession, work);
      }

      // TODO: release old revision roots in GC thread
      void setRevision(ConstRevisionPtr revision)
      {
         check(!writing && !readOnlyRevision, "setRevision: database session is active");
         check(revision != nullptr, "null revision");
         baseRevision = std::move(revision);
      }

      void startRead()
      {
         check(!writing && !readOnlyRevision, "startRead: database session already active");
         if (!readSession && !writeSession)
            readSession = shared.impl->trie->start_read_session();
         readOnlyRevision = baseRevision;
      }

      void startWrite(WriterPtr writer)
      {
         check(!readOnlyRevision, "startWrite: can't mix read and write revisions");
         check(writer != nullptr, "startWrite: writer is null");
         check(shared.impl->trie->owns(*writer), "writer belongs to another database view");
         writeSession = std::move(writer);
         readSession  = nullptr;
         if (!writing)
         {
            for (std::size_t i = 0; i < numTrees; ++i)
               work.roots[i] = baseRevision->roots[i];
            work.nativePrefix = baseRevision->nativePrefix;
            writing           = true;
         }
         else
         {
            auto& frame = frames.emplace_back();
            for (std::size_t i = 0; i < numTrees; ++i)
            {
               frame.roots[i]  = work.roots[i];
               frame.marks[i]  = pending[i].save();
               frame.walked[i] = walked[i].now();
            }
            frame.written    = written.size();
            frame.candidates = deploymentCandidates.size();
         }
      }

      void commit()
      {
         if (readOnlyRevision)
            readOnlyRevision = nullptr;
         else if (writing && frames.empty())
            throw std::runtime_error("final commit needs writeRevision()");
         else if (writing)
            frames.pop_back();  // the nested session's changes stay
         else
            throw std::runtime_error("mismatched commit");
      }

      ConstRevisionPtr writeRevision(const Checksum256&                  blockId,
                                     const std::optional<StateDeltaRef>& deltaRef)
      {
         check((bool)writeSession, "writeSession is missing");
         check(writing && frames.empty(), "not final commit");
         fold(true);
         writeLight();
         auto rev     = work.clone();
         rev->blockId = blockId;
         shared.impl->writeRevision(*writeSession, blockId, *rev, deltaRef);
         baseRevision = std::move(rev);
         endWrite();
         return baseRevision;
      }

      // ── the block's light tree ─────────────────────────────────────────
      //
      // Edited as a tree, never through changes kept aside: a few rows, most
      // blocks only the header.
      storage::shared_root& light()
      {
         check(pending[lightTree].empty(), "the light tree has pending changes");
         walked[lightTree].clear();
         return work.roots[lightTree];
      }
      // The rows of a set of auth services, as a revision whose `native`
      // database they are. Null when there are none.
      ConstRevisionPtr lightAuth(storage::read_session& session,
                                 const Revision&        revision,
                                 layout::LightPart      part)
      {
         const auto& tree  = revision.roots[lightTree];
         const auto  range = partRange(static_cast<std::uint8_t>(part));
         if (session.is_empty(tree, std::span{range}.first(1), std::span{range}.subspan(1)))
            return nullptr;
         return lightView(tree, part);
      }
      // Replaces a set of auth services by the `native` rows of `from`: every
      // one of them, so `from` holds auth services only (a view of a light
      // tree, or a revision made by copyServices). Null empties the set.
      void setLightAuth(layout::LightPart part, const ConstRevisionPtr& from)
      {
         auto&      tree  = light();
         const auto range = partRange(static_cast<std::uint8_t>(part));
         if (from && from->roots[objectiveTree] == tree &&
             from->nativePrefix == static_cast<std::uint8_t>(part))
            return;  // itself
         writeSession->remove_range(tree, std::span{range}.first(1), std::span{range}.subspan(1));
         if (!from)
            return;
         const auto&       source = from->roots[objectiveTree];
         std::vector<char> k{static_cast<char>(from->nativePrefix)}, v;
         while (writeSession->get_greater_equal(source, k, 0, &k, &v) &&
                static_cast<std::uint8_t>(k[0]) == from->nativePrefix)
         {
            k[0] = static_cast<char>(part);
            writeSession->upsert(tree, k, v);
            k[0] = static_cast<char>(from->nativePrefix);
            k.push_back(0);  // the next key in order
         }
      }
      // The rows of the light tree that are a function of the block's own
      // state, written when the block's state is final: the consensus record
      // and the header as the status row holds them, and the auth services of
      // the newest consensus (the next one while two are in force). The auth
      // services are copied again only when the consensus record changed.
      // A state with no status row (no chain yet) has no light tree.
      void writeLight();

      void abort()
      {
         if (readOnlyRevision)
            readOnlyRevision = nullptr;
         else if (writing && frames.empty())
            endWrite();
         else if (writing)
         {
            auto& frame = frames.back();
            for (std::size_t i = 0; i < numTrees; ++i)
            {
               work.roots[i] = std::move(frame.roots[i]);
               pending[i].restore(frame.marks[i]);
               // Rows removed since the nested session began are back
               walked[i].rollback(frame.walked[i]);
            }
            written.resize(frame.written);
            // And the accounts it gave the end of the block to look at
            // are not looked at: their rows are as they were
            deploymentCandidates.resize(frame.candidates);
            frames.pop_back();
         }
      }

      // The state of the open write session as trees.
      ConstRevisionPtr modifiedRevision()
      {
         if (!writing)
            return baseRevision;
         fold();
         auto result = work.clone();
         // What is kept aside until the end is in the trees handed out
         // all the same: applied to a copy, and kept.
         for (std::size_t i = 0; i < numTrees; ++i)
            if (deferred[i] && !pending[i].empty())
               writeSession->apply(result->roots[i], pending[i]);
         return result;
      }

      void checkoutEmptySubjective()
      {
         check(subjectiveRevisions.empty(),
               Cause::refused, "Checking out specific subjective content is only possible at the top level");
         subjectiveRevisions.resize(2);
         subjectiveIsolated = true;
         callbackFlags      = 0;
      }

      void checkoutSubjective()
      {
         check(subjectiveRevisions.size() <= maxSubjectiveTransactionDepth,
               Cause::limit, "checkoutSubjective nesting exceeded limit");
         if (subjectiveRevisions.empty())
         {
            // Without a write session nothing can be published.
            if (writeSession)
            {
               shared.lockSubjective();
               subjectiveLocked = true;
            }
            subjectiveRevisions.push_back({0, shared.getSubjective(), temporaryDb});
            callbackFlags = 0;
         }
         subjectiveRevisions.push_back({socketChanges.size(), subjectiveRevisions.back().db,
                                        subjectiveRevisions.back().temporaryDb});
      }

      bool commitSubjective(Sockets& sockets, SocketAutoCloseSet& closing)
      {
         check(subjectiveRevisions.size() > subjectiveLimit,
               Cause::refused, "commitSubjective requires checkoutSubjective");
         if (subjectiveRevisions.size() > 2)
         {
            subjectiveRevisions[subjectiveRevisions.size() - 2].db =
                std::move(subjectiveRevisions.back().db);
            subjectiveRevisions[subjectiveRevisions.size() - 2].temporaryDb =
                std::move(subjectiveRevisions.back().temporaryDb);
            subjectiveRevisions.pop_back();
            return true;
         }
         assert(subjectiveRevisions.size() == 2);
         DatabaseCallbacks::Flags flags = {};
         if (writeSession && !subjectiveIsolated)
         {
            if (subjectiveLocked && (subjectiveDirty || !socketChanges.empty()))
            {
               if (!shared.publishSubjective(*writeSession, subjectiveRevisions.back().db,
                                             std::move(socketChanges), sockets, closing))
               {
                  // The socket changes could not be applied (a socket went
                  // away meanwhile). Nothing was published; the caller runs
                  // the section again on what is published, which is what
                  // it started from: the lock is still held.
                  subjectiveRevisions[1].db              = subjectiveRevisions[0].db;
                  subjectiveRevisions[1].temporaryDb     = subjectiveRevisions[0].temporaryDb;
                  subjectiveRevisions[0].socketChangePos = 0;
                  subjectiveRevisions[1].socketChangePos = 0;
                  socketChanges.clear();
                  return false;
               }
            }
            temporaryDb = std::move(subjectiveRevisions.back().temporaryDb);
            flags       = callbackFlags;
         }
         subjectiveRevisions.clear();
         socketChanges.clear();
         releaseSubjective();
         // After the lock is released: a callback takes locks of its own
         // (the run queue's), and a thread that holds one of those may be
         // starting a section.
         if (flags && shared.impl->callbacks)
         {
            accounting::Publication publication;
            shared.impl->callbacks->run(flags);
            publication.finish();
         }
         return true;
      }
      void abortSubjective()
      {
         check(subjectiveRevisions.size() > subjectiveLimit,
               Cause::refused, "abortSubjective requires checkoutSubjective");
         if (subjectiveRevisions.size() > 2)
         {
            assert(subjectiveRevisions.back().socketChangePos <= socketChanges.size());
            socketChanges.resize(subjectiveRevisions.back().socketChangePos);
            subjectiveRevisions.pop_back();
         }
         else
         {
            assert(subjectiveRevisions.size() == 2);
            subjectiveRevisions.clear();
            socketChanges.clear();
            releaseSubjective();
         }
      }
      std::int32_t socketSetFlags(std::int32_t        socket,
                                  std::uint32_t       mask,
                                  std::uint32_t       value,
                                  Sockets&            sockets,
                                  SocketAutoCloseSet& closing)
      {
         return sockets.setFlags(socket, mask, value, &closing,
                                 subjectiveRevisions.empty() ? nullptr : &socketChanges);
      }
      std::int32_t socketEnableP2P(std::int32_t        socket,
                                   Sockets&            sockets,
                                   SocketAutoCloseSet& closing)
      {
         const auto* callbacks = shared.getCallbacks();
         if (!callbacks || !callbacks->socketP2P)
            fail(Cause::node, "P2P not supported");
         return sockets.enableP2P(socket, &closing,
                                  subjectiveRevisions.empty() ? nullptr : &socketChanges,
                                  callbacks->socketP2P);
      }
      std::size_t saveSubjective()
      {
         auto result     = subjectiveLimit;
         subjectiveLimit = subjectiveRevisions.size();
         return result;
      }
      void restoreSubjective(std::size_t depth)
      {
         check(depth <= subjectiveLimit, "Wrong subjective depth");
         if (subjectiveLimit == 0)
         {
            subjectiveRevisions.clear();
            socketChanges.clear();
            releaseSubjective();
         }
         else if (subjectiveLimit < subjectiveRevisions.size())
         {
            socketChanges.resize(subjectiveRevisions[subjectiveLimit].socketChangePos);
            subjectiveRevisions.resize(subjectiveLimit);
         }
         subjectiveLimit = depth;
      }

      void clearTemporary()
      {
         check(subjectiveRevisions.empty(),
               "Cannot clear subjective db while a subjective transaction is pending");
         temporaryDb.reset();
      }
   };  // DatabaseImpl

   Database::Database(SharedDatabase shared, ConstRevisionPtr revision)
   {
      check(shared.impl != nullptr, "SharedDatabase is null");
      check(revision != nullptr, "Revision is null");
      impl = std::make_unique<DatabaseImpl>(DatabaseImpl{std::move(shared), std::move(revision)});
   }

   Database::~Database()
   {
      if (impl)
         impl->releaseSubjective();
   }

   void Database::setRevision(ConstRevisionPtr revision)
   {
      impl->setRevision(std::move(revision));
   }

   ConstRevisionPtr Database::getBaseRevision()
   {
      return impl->baseRevision;
   }

   void Database::setOwnedWriter(DbId db, std::shared_ptr<storage::owned_writer> writer)
   {
      impl->owned[chainPlace(impl->work, db).tree] = std::move(writer);
   }

   void Database::deferFold(DbId db)
   {
      check(impl->writing && impl->frames.empty(), "deferFold needs the top-level write session");
      const auto tree = chainPlace(impl->work, db).tree;
      check(impl->pending[tree].empty(), "deferFold comes before the first write");
      impl->deferred[tree] = true;
   }

   void Database::adoptRoot(DbId db, const ConstRevisionPtr& from)
   {
      check(impl->writing && impl->frames.empty(), "adoptRoot needs the top-level write session");
      const auto tree = chainPlace(impl->work, db).tree;
      check(impl->deferred[tree], "adoptRoot needs deferFold");
      impl->work.roots[tree] = from->roots[tree];
      impl->walked[tree].clear();  // another tree under the same changes
   }

   void Database::adoptEvents(std::uint32_t thread, const ConstRevisionPtr& from)
   {
      check(impl->writing && impl->frames.empty(),
            "adoptEvents needs the top-level write session");
      check(thread >= 1 && thread < numIndexThreads, "no such events database");
      const auto tree = chainPlace(impl->work, eventsDb(thread)).tree;
      check(impl->pending[tree].empty(), "an events database has one writer");
      impl->work.roots[tree] = from->roots[tree];
      impl->walked[tree].clear();
   }

   ConstRevisionPtr Database::getModifiedRevision()
   {
      return impl->modifiedRevision();
   }

   std::size_t Database::testingRemembered(DbId db) const
   {
      return impl->walked[chainPlace(impl->work, db).tree].size();
   }

   void Database::testingRemembered(std::uint32_t after, std::uint32_t capacity)
   {
      for (auto& stretches : impl->walked)
      {
         stretches.remember_after = after;
         stretches.capacity       = capacity;
      }
   }

   Database::Session Database::startRead()
   {
      impl->startRead();
      return {this};
   }

   Database::Session Database::startWrite(WriterPtr writer)
   {
      impl->startWrite(writer);
      return {this};
   }

   void Database::commit(Database::Session&)
   {
      impl->commit();
   }

   ConstRevisionPtr Database::writeRevision(Database::Session&                  session,
                                            const Checksum256&                  blockId,
                                            const std::optional<StateDeltaRef>& deltaRef)
   {
      return impl->writeRevision(blockId, deltaRef);
   }

   void Database::abort(Database::Session&)
   {
      impl->abort();
   }

   ConstRevisionPtr Database::getPrevAuthServices()
   {
      return impl->read(
          [&](auto& session, auto& revision) -> ConstRevisionPtr
          {
             check(impl->pending[lightTree].empty(), "the light tree has pending changes");
             return impl->lightAuth(session, revision, layout::LightPart::authPrevious);
          });
   }

   ConstRevisionPtr Database::getBaseAuthServices()
   {
      return impl->read(
          [&](auto& session, auto&) -> ConstRevisionPtr
          { return impl->lightAuth(session, *impl->baseRevision, layout::LightPart::authCurrent); });
   }

   void Database::setPrevAuthServices(ConstRevisionPtr revision)
   {
      impl->write([&](auto&, auto&)
                  { impl->setLightAuth(layout::LightPart::authPrevious, revision); });
   }

   void DatabaseImpl::writeLight()
   {
      std::vector<char> statusBytes, scratch;
      const auto        sk = psio::to_key(statusKey());
      if (!writeSession->get(work.roots[objectiveTree],
                             placed(scratch, chainPlace(work, StatusRow::db).prefix, sk),
                             &statusBytes, nullptr))
         return;
      auto  status = psio::from_pssz<StatusRow>(psio::trusted{statusBytes});
      auto& tree   = light();

      const auto        consensusKey = layout::lightPrefix(layout::LightPart::consensus);
      const auto        consensus    = psio::to_pssz(status.consensus);
      std::vector<char> stored;
      if (!writeSession->get(tree, consensusKey, &stored, nullptr) ||
          !std::ranges::equal(stored, consensus))
      {
         // The auth services of the newest consensus, read from this state
         // as a node reads them when it loads the block.
         const auto& newest =
             status.consensus.next ? status.consensus.next->consensus : status.consensus.current;
         // A state with limits for proofs that no block could have
         // written is not made final: the failure is this node's own, and
         // says nothing of the block (checkOwnStateLimits).
         checkOwnStateLimits(newest.wasmConfig);
         auto     state = work.clone();
         Database source{shared, state};
         auto     reading = source.startRead();
         Database copy{shared, shared.emptyRevision()};
         auto     writing = copy.startWrite(writeSession);
         copyServices(copy, source, newest.services, newest.wasmConfig);
         setLightAuth(layout::LightPart::authCurrent, copy.getModifiedRevision());
         writeSession->upsert(tree, consensusKey,
                              std::span<const char>{consensus.data(), consensus.size()});
      }
      if (status.head)
      {
         const auto header = psio::to_pssz(status.head->header);
         writeSession->upsert(tree, layout::lightPrefix(layout::LightPart::header),
                              std::span<const char>{header.data(), header.size()});
      }
   }

   void Database::checkoutEmptySubjective()
   {
      impl->checkoutEmptySubjective();
   }
   void Database::checkoutSubjective()
   {
      impl->checkoutSubjective();
   }
   bool Database::commitSubjective(Sockets& sockets, SocketAutoCloseSet& closing)
   {
      return impl->commitSubjective(sockets, closing);
   }
   bool Database::storeFailed() const
   {
      return impl->storeFailed;
   }
   void Database::failNextStoreCall(bool on)
   {
      impl->failNextStoreCall = on;
   }

   void Database::logWrites(bool on)
   {
      impl->logWrites = on;
   }
   Database::WriteLog Database::takeWritten()
   {
      return std::exchange(impl->written, {});
   }
   std::set<std::uint64_t> Database::takeDeploymentCandidates()
   {
      check(impl->frames.empty(), "a transaction is still open");
      const auto noted = std::exchange(impl->deploymentCandidates, {});
      return {noted.begin(), noted.end()};
   }
   void Database::appendWritten(WriteLog&& records)
   {
      for (const auto& record : records)
         check(state_delta::isCovered(record.first),
               "the write log holds writes to the databases of a state delta only");
      if (!impl->logWrites)
         return;
      impl->written.insert(impl->written.end(), std::make_move_iterator(records.begin()),
                           std::make_move_iterator(records.end()));
   }

   void Database::abortSubjective()
   {
      impl->abortSubjective();
   }
   std::int32_t Database::socketSetFlags(std::int32_t        socket,
                                         std::uint32_t       mask,
                                         std::uint32_t       value,
                                         Sockets&            sockets,
                                         SocketAutoCloseSet& closing)
   {
      return impl->socketSetFlags(socket, mask, value, sockets, closing);
   }
   std::int32_t Database::socketEnableP2P(std::int32_t        socket,
                                          Sockets&            sockets,
                                          SocketAutoCloseSet& closing)
   {
      return impl->socketEnableP2P(socket, sockets, closing);
   }
   std::size_t Database::saveSubjective()
   {
      return impl->saveSubjective();
   }
   void Database::restoreSubjective(std::size_t depth)
   {
      impl->restoreSubjective(depth);
   }

   void Database::clearTemporary()
   {
      impl->clearTemporary();
   }


   // With PSIBASE_CALL_PROFILE set: writes per logical database, printed with
   // the subjective commit counts.
   namespace
   {
      std::atomic<std::uint64_t> writeCounts[8];
      const bool countWrites = std::getenv("PSIBASE_CALL_PROFILE") != nullptr;
      std::size_t writeSlot(DbId db)
      {
         switch (db)
         {
            case DbId::service:          return 0;
            case DbId::writeOnly:        return 1;
            case DbId::native:           return 2;
            case DbId::subjective:       return 3;
            case DbId::nativeSubjective: return 4;
            case DbId::session:          return 5;
            case DbId::nativeSession:    return 6;
            default:                     return 7;
         }
      }
   }  // namespace

   std::uint64_t psibaseWriteCountsHook()
   {
      static const char* names[8] = {"service", "writeOnly", "native", "subjective",
                                     "nativeSubjective", "session", "nativeSession", "other"};
      std::uint64_t total = 0;
      std::fprintf(stderr, "WRITES");
      for (int i = 0; i < 8; ++i)
      {
         auto v = writeCounts[i].load();
         total += v;
         std::fprintf(stderr, " %s=%llu", names[i], (unsigned long long)v);
      }
      std::fprintf(stderr, "\n");
      return total;
   }
   void Database::kvPutRaw(DbId db, std::span<const char> key, std::span<const char> value)
   {
      if (countWrites)
         ++writeCounts[writeSlot(db)];
      impl->write(
          [&](auto& session, auto& revision)
          {
             check(!isNodeRecord(db),
                   "the node's records are not written through a database session");
             if (impl->logWrites && state_delta::isCovered(db))
                impl->written.emplace_back(db, std::vector<char>(key.begin(), key.end()));
             if (isIndependent(db))
                impl->subjectiveWrite();
             const auto k = impl->key(revision, db, key);
             impl->stored(
                 [&]
                 {
                    if (impl->keptAside(db))
                       impl->put(session, db, k, value);
                    else
                       session.upsert(impl->db(revision, db), k, value);
                 });
             // The change is made: if it is of a code row or of a row of
             // code entries, the end of the block looks at its account
             if (auto account = deployment::candidate(db, key))
                impl->deploymentCandidates.push_back(*account);
          });
   }

   void Database::kvRemoveRaw(DbId db, std::span<const char> key)
   {
      if (countWrites)
         ++writeCounts[writeSlot(db)];
      impl->write(
          [&](auto& session, auto& revision)
          {
             check(!isNodeRecord(db),
                   "the node's records are not written through a database session");
             if (impl->logWrites && state_delta::isCovered(db))
                impl->written.emplace_back(db, std::vector<char>(key.begin(), key.end()));
             if (isIndependent(db))
                impl->subjectiveWrite();
             const auto k = impl->key(revision, db, key);
             impl->stored(
                 [&]
                 {
                    if (impl->keptAside(db))
                       impl->erase(session, db, k);
                    else
                       session.remove(impl->db(revision, db), k);
                 });
             if (auto account = deployment::candidate(db, key))
                impl->deploymentCandidates.push_back(*account);
          });
   }

   std::optional<std::span<const char>> Database::kvGetRaw(DbId db, std::span<const char> key)
   {
      return impl->read(
          [&](auto& session, auto& revision) -> std::optional<std::span<const char>>
          {
             const auto* pending = impl->pendingFor(db);
             const auto  k       = impl->key(revision, db, key);
             if (!impl->stored(
                     [&]
                     {
                        return pending ? session.get(impl->db(revision, db), *pending, k,
                                                     &impl->valueBuffer)
                                       : session.get(impl->db(revision, db), k,
                                                     &impl->valueBuffer, nullptr);
                     }))
             {
                return {};
             }

             return {{impl->valueBuffer}};
          });
   }  // Database::kvGetRaw

   bool Database::kvContains(DbId db, std::span<const char> key)
   {
      return impl->read(
          [&](auto& session, auto& revision) -> bool
          {
             const auto k = impl->key(revision, db, key);
             return impl->stored(
                 [&]() -> bool
                 {
                    if (const auto* pending = impl->pendingFor(db))
                       return session.get(impl->db(revision, db), *pending, k, nullptr);
                    return session.get(impl->db(revision, db), k, nullptr, nullptr);
                 });
          });
   }

   std::optional<Database::KVResult> Database::kvGreaterEqualRaw(DbId               db,
                                                                 std::span<const char> key,
                                                                 size_t             matchKeySize)
   {
      return impl->read(
          [&](auto& session, auto& revision) -> std::optional<Database::KVResult>
          {
             // A match longer than the key finds nothing (and the sum below
             // is then one that cannot wrap)
             if (matchKeySize > key.size())
                return {};
             const auto* pending = impl->pendingFor(db);
             const auto  k       = impl->key(revision, db, key);
             // (under a prefix the row must be the database's: its byte is
             // one more that has to agree)
             const auto match = matchKeySize + (k.size() - key.size());
             if (!impl->stored(
                     [&]
                     {
                        return pending ? session.get_greater_equal(impl->db(revision, db), *pending, k,
                                                    match, &impl->keyBuffer, &impl->valueBuffer,
                                                    impl->walkedFor(db))
                                       : session.get_greater_equal(impl->db(revision, db), k, match,
                                                    &impl->keyBuffer, &impl->valueBuffer,
                                                    nullptr);
                     }))
                return {};
             return impl->matched(impl->found(revision, db), key, matchKeySize);
          });
   }  // Database::kvGreaterEqualRaw

   std::optional<Database::KVResult> Database::kvLessThanRaw(DbId               db,
                                                             std::span<const char> key,
                                                             size_t             matchKeySize)
   {
      return impl->read(
          [&](auto& session, auto& revision) -> std::optional<Database::KVResult>
          {
             if (matchKeySize > key.size())
                return {};
             const auto* pending = impl->pendingFor(db);
             const auto  k       = impl->key(revision, db, key);
             const auto  match   = matchKeySize + (k.size() - key.size());
             if (!impl->stored(
                     [&]
                     {
                        return pending ? session.get_less_than(impl->db(revision, db), *pending, k,
                                                    match, &impl->keyBuffer, &impl->valueBuffer,
                                                    impl->walkedFor(db))
                                       : session.get_less_than(impl->db(revision, db), k, match,
                                                    &impl->keyBuffer, &impl->valueBuffer,
                                                    nullptr);
                     }))
                return {};
             return impl->matched(impl->found(revision, db), key, matchKeySize);
          });
   }  // Database::kvLessThanRaw

   std::optional<Database::KVResult> Database::kvMaxRaw(DbId db, std::span<const char> key)
   {
      return impl->read(
          [&](auto& session, auto& revision) -> std::optional<Database::KVResult>
          {
             const auto* pending = impl->pendingFor(db);
             const auto  k       = impl->key(revision, db, key);
             if (!impl->stored(
                     [&]
                     {
                        return pending ? session.get_max(impl->db(revision, db), *pending, k,
                                                         &impl->keyBuffer, &impl->valueBuffer,
                                                         impl->walkedFor(db))
                                       : session.get_max(impl->db(revision, db), k,
                                                         &impl->keyBuffer, &impl->valueBuffer,
                                                         nullptr);
                     }))
                return {};
             return impl->matched(impl->found(revision, db), key, key.size());
          });
   }  // Database::kvMaxRaw

   void Database::setCallbackFlags(DatabaseCallbacks::Flags flags)
   {
      impl->callbackFlags |= flags;
   }

}  // namespace psibase
