#pragma once

#include_next <psibase/db.hpp>

#include <psibase/blob.hpp>
#include <psibase/blockStore.hpp>
#include <psibase/storage.hpp>
#include <psio/key.hpp>
#include <psio/shapes.hpp>
#include <psio/pssz.hpp>
#include <psio/pssz_view.hpp>

#include <array>
#include <cstdint>
#include <filesystem>
#include <set>

namespace psibase::net
{
   struct connection_base;
}

namespace psibase
{
   struct Socket;
   struct SocketAutoCloseSet;
   struct Sockets;
   struct SocketChange;
   using SocketChangeSet = std::vector<SocketChange>;

   struct Revision;
   using ConstRevisionPtr = std::shared_ptr<const Revision>;

   using Writer    = storage::write_session;
   using WriterPtr = std::shared_ptr<Writer>;

   using DbPtr = storage::shared_root;

   using IndependentRevision  = std::array<DbPtr, numIndependentDatabases>;
   // Certain rows may trigger callbacks when they are written.
   //
   struct DatabaseCallbacks
   {
      std::function<void()>                      nextTransaction;
      std::function<void()>                      runQueue;
      std::function<void(std::span<const char>)> validateHostConfig;
      std::function<void()>                      hostConfig;
      std::function<void()>                      shutdown;
      // This isn't actually part of the db. It's triggered
      // by a separate host function, but there isn't a better
      // place to put it.
      std::function<void(std::span<const char>,
                         const std::function<void(const std::shared_ptr<Socket>&)>&)>
                                                                        socketOpen;
      std::function<void(const std::shared_ptr<net::connection_base>&)> socketP2P;

      static const unsigned nextTransactionFlag = 1;
      static const unsigned runQueueFlag        = 2;
      static const unsigned hostConfigFlag      = 4;
      static const unsigned shutdownFlag        = 8;
      using Flags                               = unsigned;
      void run(Flags& flags)
      {
         if ((flags & nextTransactionFlag) != 0 && nextTransaction)
         {
            nextTransaction();
         }
         if ((flags & runQueueFlag) && runQueue)
         {
            runQueue();
         }
         if ((flags & hostConfigFlag) && hostConfig)
         {
            hostConfig();
         }
         if ((flags & shutdownFlag) && shutdown)
         {
            shutdown();
         }
         flags = 0;
      }
   };

   struct SharedDatabaseImpl;
   struct SharedDatabase
   {
      std::shared_ptr<SharedDatabaseImpl> impl;

      SharedDatabase() = default;
      // Opens the database at `dir`. One that holds a join by deltas that
      // did not finish is refused (state_delta::joinUnfinished,
      // stateDelta.hpp; std::runtime_error): the state there is the word
      // of the node it came from, and only the join opens it (ToJoin).
      // So the node, replay, the snapshot tools and the tester on a
      // directory all refuse it, with one text.
      SharedDatabase(const std::filesystem::path&    dir,
                     const storage::database_config& config,
                     storage::open_mode              mode = storage::open_mode::create);
      // The same for a join by deltas, which begins or continues on a
      // database that holds an unfinished one
      struct ToJoin
      {
      };
      SharedDatabase(const std::filesystem::path&    dir,
                     const storage::database_config& config,
                     storage::open_mode              mode,
                     ToJoin);
      SharedDatabase(const SharedDatabase&) = default;
      SharedDatabase(SharedDatabase&&)      = default;

      SharedDatabase& operator=(const SharedDatabase&) = default;
      SharedDatabase& operator=(SharedDatabase&&)      = default;

      // Returns a fork of the database.
      // Warning: this should only be used for temporary databases as
      // the storage is shared.
      SharedDatabase clone() const;

      // The root of this database that is no part of the chain: rebuildable
      // data, kept out of every revision, fork and snapshot (storage.hpp).
      storage::cache_root cacheRoot() const;

      ConstRevisionPtr getHead();
      // The number of the head block; 0 when the chain has no block
      BlockNum         headBlockNum();
      ConstRevisionPtr emptyRevision();
      WriterPtr        createWriter();
      // A writer with an engine session of its own, for the thread that
      // calls this (storage::owned_writer). See Database::setOwnedWriter.
      std::shared_ptr<storage::owned_writer> createOwnedWriter();
      void             setHead(Writer& writer, ConstRevisionPtr revision);
      ConstRevisionPtr getRevision(Writer& writer, const Checksum256& blockId);
      // What names the state delta of a block, as the block's entry in the
      // fork database holds it (doc/consensus/state-deltas.md, section 6).
      // None: no entry, or an entry without one.
      std::optional<StateDeltaRef> getDeltaRef(Writer& writer, const Checksum256& blockId);
      void             removeRevisions(Writer& writer, const Checksum256& irreversible);

      void kvPutSubjective(Writer&               writer,
                           DbId                  db,
                           std::span<const char> key,
                           std::span<const char> value);
      void kvRemoveSubjective(Writer& writer, DbId db, std::span<const char> key);
      std::optional<std::vector<char>> kvGetSubjective(Writer&               writer,
                                                       DbId                  db,
                                                       std::span<const char> key);

      // Several puts and removes of native rows published together: the
      // write lock of the node-local databases is taken once for the whole
      // batch, as kvPutSubjective takes it for one row. For native code
      // that writes many rows off the request path (the usage meter's
      // flush); keep a batch small, since every section and every other
      // direct write waits while it is applied. Like the other direct
      // writes it must not be called on a thread that is inside a section.
      struct SubjectiveWrite
      {
         std::vector<char>                key;
         std::optional<std::vector<char>> value;  // empty: remove
      };
      void kvWriteSubjective(Writer& writer, DbId db, std::span<const SubjectiveWrite> writes);
      // Every row whose key starts with `prefix`, in key order, from the
      // current published state.
      void kvScanSubjective(
          Writer&               reader,
          DbId                  db,
          std::span<const char> prefix,
          const std::function<void(std::span<const char> key, std::span<const char> value)>& f);

      // The first row whose key is >= `key`, from the current published
      // state: its key and value. Nothing if the database has no such row.
      std::optional<std::pair<std::vector<char>, std::vector<char>>> kvGreaterEqualSubjective(
          Writer&               reader,
          DbId                  db,
          std::span<const char> key);

      IndependentRevision getSubjective();
      // The write lock of the node-local databases, for a section
      // (Database::checkoutSubjective ... commitSubjective), and, with the
      // lock held, publication of what the section built: the roots are
      // replaced and the socket changes applied (false if they cannot be
      // applied; nothing is published then).
      void lockSubjective();
      void unlockSubjective();
      bool publishSubjective(Writer&             writer,
                             IndependentRevision updated,
                             SocketChangeSet&&   socketChanges,
                             Sockets&            sockets,
                             SocketAutoCloseSet& closing);

      std::optional<bool>                isSlow() const;
      storage::usage_info                storageUsage() const;
      // The store's health figures for the node's health sampler
      // (storage::database::health): no lock, any thread.
      storage::health_info storageHealth() const noexcept;
      // storage::database::commit_flushes
      std::uint64_t storageCommitFlushes() const noexcept;
      std::uint32_t        storageHealthSegments(storage::health_segment* out,
                                                 std::uint32_t            capacity) const;
      // The store's segment size and compactor thresholds
      // (storage::database::sizes), for GET /native/admin/health/info.
      storage::store_sizes storageSizes() const;
      // What the store asked for and was given at this open
      // (storage::database::address_space).
      storage::address_space_info storageAddressSpace() const noexcept;
      // Called each time a write finds the store full (storage::database::on_full).
      void onStorageFull(std::function<void(const storage::full_info&)>);
      // The store's own directory (`<database>/state`; of a temporary
      // database, the directory made for it)
      std::filesystem::path             directory() const;
      // The directory the database was opened at, the node's: where the
      // mark of a join that did not finish is (state_delta::joinMark).
      // Of a temporary database, the directory made for it.
      std::filesystem::path root() const;

      void               setCallbacks(DatabaseCallbacks*);
      DatabaseCallbacks* getCallbacks() const;
   };

   struct DatabaseImpl;
   struct Database
   {
      std::unique_ptr<DatabaseImpl> impl;

      struct KVResult
      {
         std::span<const char> key;
         std::span<const char> value;
      };

      struct Session
      {
         Database* db = {};

         Session() = default;
         Session(Database* db) : db{db} {}
         Session(const Session&) = delete;
         Session(Session&& src)
         {
            db     = src.db;
            src.db = nullptr;
         }
         ~Session()
         {
            if (db)
               db->abort(*this);
         }

         Session& operator=(const Session&) = delete;

         Session& operator=(Session&& src)
         {
            db     = src.db;
            src.db = nullptr;
            return *this;
         }

         void commit()
         {
            if (db)
               db->commit(*this);
            db = nullptr;
         }

         // `deltaRef`: what names the block's state delta. It is written
         // with the block's entry, in the same publication.
         ConstRevisionPtr writeRevision(const Checksum256&                  blockId,
                                        const std::optional<StateDeltaRef>& deltaRef = {})
         {
            if (!db)
               throw std::runtime_error("Session ended; can not create revision");
            ConstRevisionPtr result;
            result = db->writeRevision(*this, blockId, deltaRef);
            db     = nullptr;
            return result;
         }
      };  // Session

      Database(SharedDatabase shared, ConstRevisionPtr revision);
      Database(const Database&) = delete;
      ~Database();

      void             setRevision(ConstRevisionPtr revision);
      ConstRevisionPtr getBaseRevision();

      // The history index of a block is built by another thread, in a
      // Database of its own on the same base revision, while this one
      // executes the block (gofractally/psibase#2311). When that thread has
      // finished, its tree of `db` replaces this session's: adoptRoot. This
      // session's own changes to `db` are few (they are not the index) and
      // are applied on top of the adopted tree when the revision is
      // written, so until then they must stay aside and not be made into a
      // tree: deferFold says so, before anything is written. Both need the
      // top-level write session and nothing nested.
      // The trees of `db` are edited with this writer, on this thread,
      // from now on (the indexer's Database: the chain's writer and its
      // gate are not used for them).
      void setOwnedWriter(DbId db, std::shared_ptr<storage::owned_writer> writer);
      void deferFold(DbId db);
      void adoptRoot(DbId db, const ConstRevisionPtr& from);
      // The tree the index work of a block built for the events database
      // of `thread` (1 and up) becomes this session's: the join at the
      // close of a block. The chain's thread writes nothing to such a
      // database, so there is nothing to put on top, and nothing to say
      // beforehand. Needs the top-level write session.
      void adoptEvents(std::uint32_t thread, const ConstRevisionPtr& from);
      ConstRevisionPtr getModifiedRevision();
      // For tests of the ordered searches through changes kept aside: how far
      // a search has to go to be remembered, and how many stretches are kept
      // for a tree (storage::walked::remember_after, capacity). With (0, n)
      // every search is.
      void testingRemembered(std::uint32_t after, std::uint32_t capacity);
      // How many stretches are remembered for the tree of `db` now
      std::size_t testingRemembered(DbId db) const;
      Session          startRead();
      Session          startWrite(WriterPtr writer);
      void             commit(Session& session);
      ConstRevisionPtr writeRevision(Session&                            session,
                                     const Checksum256&                  blockId,
                                     const std::optional<StateDeltaRef>& deltaRef = {});
      void             abort(Session&);

      // The auth services of the outgoing producers (the block's light
      // tree), as a revision whose `native` database holds them and nothing
      // else. Null when there are none.
      ConstRevisionPtr getPrevAuthServices();
      // The auth services of the newest consensus of the block this
      // database was opened on, likewise.
      ConstRevisionPtr getBaseAuthServices();
      void             setPrevAuthServices(ConstRevisionPtr revision);

      // Manage access to subjective database
      void checkoutEmptySubjective();
      // A section on the node-local databases: the way to write them. It
      // holds their write lock from here to its commit or abort. Reading
      // needs no section: outside one, a read is of what was published last.
      void checkoutSubjective();
      bool commitSubjective(Sockets& sockets, SocketAutoCloseSet& closing);
      void abortSubjective();
      // sockets options are linked to subjective checkouts. Eventually the state might
      // be exposed in a table.
      std::int32_t socketSetFlags(std::int32_t        socket,
                                  std::uint32_t       mask,
                                  std::uint32_t       value,
                                  Sockets&            sockets,
                                  SocketAutoCloseSet& closing);
      std::int32_t socketEnableP2P(std::int32_t        socket,
                                   Sockets&            sockets,
                                   SocketAutoCloseSet& closing);
      // Used to ensure that checkout and commit are run in the same action
      std::size_t saveSubjective();
      void        restoreSubjective(std::size_t depth);

      void clearTemporary();

      // The write log of a block. The keys the open write session wrote
      // or removed in the databases a state delta covers
      // (state_delta::isCovered: `native`, `service`, `events1` to
      // `events3`) are kept from here on, in the order of the writes and
      // without those of a nested session that was abandoned: what a
      // block's state delta is made from (doc/consensus/state-deltas.md,
      // sections 2 and 14). takeWritten gives them up; a session that
      // ends drops them.
      using WriteLog = std::vector<std::pair<DbId, std::vector<char>>>;
      void     logWrites(bool on);
      WriteLog takeWritten();
      // The accounts whose code row or row of code entries the open write
      // session put or removed, each once, and none of a nested session
      // that was abandoned: what the end of a block makes leaves of the
      // deployment tree for (deployment::finish, deploymentTree.hpp).
      // They are taken: asked again, the answer is what was written
      // since. Not inside a nested session.
      std::set<std::uint64_t> takeDeploymentCandidates();
      // The records another writer made of its own writes for this block
      // (an index thread's session, which logs and takes them the same
      // way) join this session's log, at its end (header-v2.md, M5, 3:
      // after the join and before the block's delta is closed). Nothing
      // if this session keeps no log. A record names the database by its
      // DbId and must be of a database a delta covers. The delta is made
      // from the rows as this session reads them when it is made, so the
      // other writer's rows must be this session's by then.
      void appendWritten(WriteLog&& records);

      // Whether a read or a write of a row through this Database has
      // ended in an exception of the store since the Database was made:
      // an I/O error, a damaged file, no room, a budget that ran out.
      // Such an exception is never the caller's doing: what a caller may
      // not ask for is refused before the store is asked. For whoever
      // must tell a failure of the node from a failure of the code it ran
      // (IndexThreads.hpp, isNodeFailure).
      bool storeFailed() const;
      // For a test: the next read or write of a row fails as the store
      // would (an I/O error), whichever call it is. `on` false: not any
      // more.
      void failNextStoreCall(bool on = true);

      // TODO: kvPutRaw, kvRemoveRaw: return deltas
      // TODO: getters: pass in input buffers instead of returning KVResult

      void kvPutRaw(DbId db, std::span<const char> key, std::span<const char> value);
      void kvRemoveRaw(DbId db, std::span<const char> key);
      std::optional<std::span<const char>> kvGetRaw(DbId db, std::span<const char> key);
      /// Whether the key exists. Recorded as a read like kvGetRaw, without
      /// copying the value.
      bool kvContains(DbId db, std::span<const char> key);
      std::optional<KVResult>           kvGreaterEqualRaw(DbId               db,
                                                          std::span<const char> key,
                                                          size_t             matchKeySize);
      std::optional<KVResult> kvLessThanRaw(DbId db, std::span<const char> key, size_t matchKeySize);
      std::optional<KVResult> kvMaxRaw(DbId db, std::span<const char> key);

      template <typename K, typename V>
      auto kvPut(DbId db, const K& key, const V& value)
          -> std::enable_if_t<!psio::is_optional<V>::value, void>
      {
         kvPutRaw(db, psio::encode(psio::key{}, key), psio::to_pssz(value));
      }

      template <typename K>
      void kvRemove(DbId db, const K& key)
      {
         kvRemoveRaw(db, psio::encode(psio::key{}, key));
      }

      template <typename V, typename K>
      std::optional<V> kvGet(DbId db, const K& key)
      {
         auto s = kvGetRaw(db, psio::encode(psio::key{}, key));
         if (!s)
            return std::nullopt;
         return psio::from_pssz<V>(psio::trusted{std::span<const char>{*s}});
      }

      // The block log holds blocks in their stored form
      // (doc/consensus/block-sections.md, section 11), not their PSSZ.
      void putBlock(const Block& block)
      {
         kvPutRaw(DbId::blockLog, psio::encode(psio::key{}, block.header.blockNum),
                  toStored(block));
      }
      std::optional<Block> getBlock(BlockNum num)
      {
         auto s = kvGetRaw(DbId::blockLog, psio::encode(psio::key{}, num));
         if (!s)
            return std::nullopt;
         return fromStored(*s);
      }
      /// The header of a block of the log. Nothing is inflated.
      std::optional<BlockHeader> getBlockHeader(BlockNum num)
      {
         auto s = kvGetRaw(DbId::blockLog, psio::encode(psio::key{}, num));
         if (!s)
            return std::nullopt;
         return storedHeader(*s);
      }
      /// The id of a block of the log, from its header's bytes as they
      /// lie in the row (L2 of doc/consensus/header-v2.md)
      std::optional<Checksum256> storedBlockId(BlockNum num)
      {
         auto s = kvGetRaw(DbId::blockLog, psio::encode(psio::key{}, num));
         if (!s)
            return std::nullopt;
         return psibase::storedBlockId(*s);
      }

      template <typename V, typename K>
      V kvGetOrDefault(DbId db, const K& key)
      {
         auto obj = kvGet<V>(db, key);
         if (obj)
            return std::move(*obj);
         return {};
      }

      void setCallbackFlags(DatabaseCallbacks::Flags);
   };  // Database
}  // namespace psibase
