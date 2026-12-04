#pragma once

#include_next <psibase/db.hpp>

#include <psibase/blob.hpp>
#include <psibase/storage.hpp>
#include <psio/key.hpp>
#include <psio/shapes.hpp>
#include <psio/pssz.hpp>
#include <psio/pssz_view.hpp>

#include <array>
#include <filesystem>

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
      SharedDatabase(const std::filesystem::path&    dir,
                     const storage::database_config& config,
                     storage::open_mode              mode = storage::open_mode::create);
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
      ConstRevisionPtr emptyRevision();
      WriterPtr        createWriter();
      // A writer with an engine session of its own, for the thread that
      // calls this (storage::owned_writer). See Database::setOwnedWriter.
      std::shared_ptr<storage::owned_writer> createOwnedWriter();
      void             setHead(Writer& writer, ConstRevisionPtr revision);
      ConstRevisionPtr getRevision(Writer& writer, const Checksum256& blockId);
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

      // `codeEpoch`: set to the epoch of the code tables of the
      // `nativeSubjective` returned (Database::codeEpoch).
      IndependentRevision getSubjective(std::uint64_t* codeEpoch = nullptr);
      // The write lock of the node-local databases, for a section
      // (Database::checkoutSubjective ... commitSubjective), and, with the
      // lock held, publication of what the section built: the roots are
      // replaced and the socket changes applied (false if they cannot be
      // applied; nothing is published then). `codeChanged`: the section
      // wrote a key of the code tables of `nativeSubjective`.
      void lockSubjective();
      void unlockSubjective();
      bool publishSubjective(Writer&             writer,
                             IndependentRevision updated,
                             SocketChangeSet&&   socketChanges,
                             Sockets&            sockets,
                             SocketAutoCloseSet& closing,
                             bool                codeChanged);

      std::optional<bool>                isSlow() const;
      storage::usage_info                storageUsage() const;
      // The store's health figures for the node's health sampler
      // (storage::database::health): no lock, any thread.
      storage::health_info storageHealth() const noexcept;
      std::uint32_t        storageHealthSegments(storage::health_segment* out,
                                                 std::uint32_t            capacity) const;
      // The store's segment size and compactor thresholds
      // (storage::database::sizes), for GET /native/admin/health/info.
      storage::store_sizes storageSizes() const;
      // Called each time a write finds the store full (storage::database::on_full).
      void onStorageFull(std::function<void(const storage::full_info&)>);
      std::filesystem::path             directory() const;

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

         ConstRevisionPtr writeRevision(const Checksum256& blockId)
         {
            if (!db)
               throw std::runtime_error("Session ended; can not create revision");
            ConstRevisionPtr result;
            result = db->writeRevision(*this, blockId);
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
      ConstRevisionPtr getModifiedRevision();
      Session          startRead();
      Session          startWrite(WriterPtr writer);
      void             commit(Session& session);
      ConstRevisionPtr writeRevision(Session& session, const Checksum256& blockId);
      void             abort(Session&);

      ConstRevisionPtr getPrevAuthServices();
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

      template <typename V, typename K>
      V kvGetOrDefault(DbId db, const K& key)
      {
         auto obj = kvGet<V>(db, key);
         if (obj)
            return std::move(*obj);
         return {};
      }

      void setCallbackFlags(DatabaseCallbacks::Flags);

      /// The epoch at which this database reads the service code tables
      /// (codeTable, codeByHashTable) of `db`, which is `native` or
      /// `nativeSubjective`, now; 0 if it has none (gofractally/psibase#2402).
      ///
      /// Two reads of those tables at the same epoch, which is not 0, see
      /// the same rows, whichever database object, session, thread, block
      /// or fork they are made from. So what an open of a service found
      /// may be used again while the epoch read here is the one it was
      /// found at (ServiceCode.hpp).
      ///
      /// The epoch of `native` is the base revision's until the open
      /// session writes a key of the two tables, and 0 from then until the
      /// top-level session ends (also when a nested session that made the
      /// write is rolled back). A revision keeps its base's epoch exactly
      /// when the session that made it wrote no such key; otherwise it has
      /// one of its own. The epoch of `nativeSubjective` is that of what is
      /// published, replaced by every publication that includes a write of
      /// a key of the two tables; inside a section it is that of what the
      /// section started on until the section writes such a key, then 0,
      /// and 0 in a section on empty databases.
      ///
      /// The rule depends on two things that a change must keep: a
      /// revision is immutable once it is shared, and a `Revision` can be
      /// made only in usePsitri.cpp, where every place that makes one
      /// gives it its epoch (the list is there, at newCodeEpoch).
      ///
      /// Reading it takes no lock: the epoch of `native` is a field of the
      /// revision, that of `nativeSubjective` one atomic load.
      std::uint64_t codeEpoch(DbId db);
   };  // Database
}  // namespace psibase
