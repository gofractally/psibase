#pragma once

// Native storage boundary. Payloads remain opaque legacy bytes in this stage.
// Engine types, allocator pointers and sessions never escape this interface.
#include <array>
#include <cstdint>
#include <filesystem>
#include <functional>
#include <memory>
#include <optional>
#include <span>
#include <string>
#include <string_view>
#include <thread>
#include <utility>
#include <vector>

namespace psibase::storage
{
   struct root;
   using shared_root = std::shared_ptr<const root>;
   // What a publication of the top root waits for. Durability is opt-in: the
   // default survives a process crash (the engine recovers on the next open) but
   // not a power loss or kernel crash, and never waits on the disk.
   enum class durability
   {
      none,   // never flush
      flush,  // fsync each top-root publication
      full    // also flush the drive cache (F_FULLFSYNC where it differs)
   };
   struct database_config
   {
      // Validated legacy tester ABI sizing hints. They do not reserve memory,
      // configure independent psitri tiers, or control an aggregate cache budget.
      std::uint64_t hot_bytes;
      std::uint64_t warm_bytes;
      std::uint64_t cool_bytes;
      std::uint64_t cold_bytes;
      durability    sync = durability::none;
      // The most the store's file may grow to; 0: no limit of the operator's.
      std::uint64_t max_bytes = 0;
      // What the store leaves free on its filesystem.
      std::uint64_t min_free_bytes = std::uint64_t{1} << 30;
   };
   // A write the store had no room for (gofractally/psibase#2322). The write
   // changed nothing and the caller gets the engine's exception; this is what
   // the node is told so that it can stop.
   struct full_info
   {
      bool          disk_bound = false;  // false: max_bytes was reached
      std::uint64_t limit_bytes = 0;
      std::uint64_t size_bytes = 0;
      std::uint64_t disk_free_bytes = 0;
      std::uint64_t min_free_bytes = 0;
   };
   struct usage_info
   {
      std::uint64_t size_bytes = 0;
      std::uint64_t limit_bytes = 0;
      bool          disk_bound = false;
      // False: the filesystem does not reserve blocks, so a full disk can
      // still end the process instead of refusing a write.
      bool blocks_reserved = true;
   };
   // The store's health figures for the node's health sampler
   // (gofractally/psibase#2396): the engine's passive snapshot, field for
   // field (sal/health.hpp says what each is). Gauges as they are; the
   // totals count since the store was opened and the caller takes
   // differences.
   struct health_info
   {
      std::uint64_t store_bytes                = 0;
      std::uint64_t limit_bytes                = 0;
      std::uint8_t  limit_kind                 = 0;    // 0 none, 1 configured size, 2 disk space
      bool          cannot_grow                = false;
      bool          compactor_running          = false;
      std::uint8_t  prior_shutdown             = 255;  // 0 clean, 1 process stopped, 2 system stopped, 255 unknown
      std::uint32_t segment_count              = 0;
      std::uint32_t segments_free              = 0;
      std::uint32_t segments_active            = 0;
      std::uint32_t segments_read_only         = 0;
      std::uint32_t segments_pending           = 0;
      std::uint32_t segments_queued            = 0;
      std::uint32_t segments_pinned            = 0;
      std::uint32_t segments_compactable       = 0;
      std::uint64_t reclaimable_bytes          = 0;
      std::uint32_t oldest_reader_lag          = 0;
      std::uint32_t sessions                   = 0;
      std::uint32_t recycled_queue_depth       = 0;
      std::uint32_t control_block_zones        = 0;
      std::uint64_t compactor_heartbeat_age_ms = 0;
      std::uint64_t bytes_written              = 0;
      std::uint64_t compactor_bytes_copied     = 0;
      std::uint64_t mlock_failures             = 0;
      std::uint64_t cache_difficulty           = 0;
      // Operations by kind, in the order of the store's session_ops.bin
      std::array<std::uint64_t, 25> operations{};
   };
   // The store's sizes for the node's health page
   // (gofractally/psibase#2396, GET /native/admin/health/info), in bytes,
   // as the engine reports them in its health figures.
   struct store_sizes
   {
      // The size of a segment (sal::store_health::segment_bytes)
      std::uint64_t segment_size = 0;
      // Freed space from which the compactor takes a segment that is not
      // pinned (sal::store_health::compact_unpinned_threshold_bytes)
      std::uint64_t compact_threshold = 0;
      // The same for a pinned segment
      // (sal::store_health::compact_pinned_threshold_bytes)
      std::uint64_t compact_threshold_pinned = 0;
   };
   // The address space of the store's segment file at this open, in bytes
   // (sal::store_health: address_space_asked_bytes,
   // address_space_granted_bytes, max_database_size_bytes).
   struct address_space_info
   {
      std::uint64_t asked      = 0;  // what the store asked of the system
      std::uint64_t granted    = 0;  // what the system gave: the file cannot grow past it
      std::uint64_t configured = 0;  // the limit configured (database-max-size), 32 TiB if none
   };
   // The warning for a store that is capped below its configured size
   // (gofractally/psibase#2400): the system refused the address space asked
   // for (granted < asked) and what it gave is less than the configured
   // limit (granted < configured). Empty otherwise. The node says it once
   // at open and starts all the same. The Rust node has the same text
   // (psinode-storage, capped_store_warning).
   std::optional<std::string> capped_store_warning(const address_space_info&);
   // One segment of the segment map: its meta as the store keeps it
   struct health_segment
   {
      std::uint64_t vage  = 0;  // age stamp, milliseconds of the store's clock (steady_clock)
      std::uint32_t freed = 0;  // bytes freed in the segment
      std::uint32_t flags = 0;  // 1 read-only, 2 pinned, 4 active, 8 pending, 16 free, 32 queued
   };
   enum class open_mode
   {
      create,
      create_new,
      read_write,
      read_only,
      temporary,
      trunc,
      resize
   };
   struct database_view;
   class database;

   // Changes to one tree, kept aside in key order until they are applied.
   // Reading a tree "through" a delta shows the tree with the changes made.
   // Nothing here touches the store: writing, marking and rolling back cost no
   // lock and no copy of the tree, so a caller that throws its changes away
   // never becomes a writer at all. One thread at a time.
   class delta
   {
     public:
      delta();
      delta(delta&&) noexcept;
      delta& operator=(delta&&) noexcept;
      ~delta();
      void put(std::span<const char> key, std::span<const char> value);
      void erase(std::span<const char> key);
      bool empty() const noexcept;
      // Bytes held. Rolling back does not lower it; clear() does.
      std::uint64_t bytes() const noexcept;
      // A point the changes can be rolled back to. Marks nest.
      struct mark
      {
         std::uint32_t root = 0xffffffffu;
         std::uint32_t size = 0;
      };
      mark save();
      void restore(const mark&);
      void clear() noexcept;

     private:
      struct impl;
      std::unique_ptr<impl> self;
      friend class read_session;
      friend class write_session;
      friend class owned_writer;
   };

   // What the ordered searches through one tree's changes have found empty.
   //
   // A row removed while its tree's changes are kept aside is still in the
   // tree, with a removal in the changes, and a search through them steps
   // over every removal between the key it starts from and the row it
   // finds. So the search for the first row of a table cost a step for each
   // row taken from the table's front earlier in the block, and taking the
   // first row n times cost n * n / 2 steps.
   //
   // This remembers the stretches of keys a search went through: "there is
   // no row from `from` up to `to`, as the tree and its changes stand". A
   // later search that starts inside a stretch starts at its end, and a
   // search from the top whose bound is inside one goes on below its start.
   // It is the same search from another key and finds the same row; a
   // stretch answers nothing by itself.
   //
   // A search is the search of a range of keys (psitriStorage.cpp,
   // seekMerged): it looks at nothing outside [lower, upper), and what it
   // leaves here is the part of that range it found empty, never more:
   //  - nothing found: [lower, upper);
   //  - a row k found from the bottom: [lower, k);
   //  - a row k found from the top: from the key after k up to upper.
   //
   // So an end of a stretch is a row, the end of the tree, or a bound some
   // search was given, and nothing here takes an end for a row: `to` is not
   // part of its stretch, and the search that goes on from it looks at it;
   // `from` is part of it, and the search that goes on below it does not.
   // Stretches made from different ranges may overlap, which those that end
   // at rows cannot: one that is made takes in every one it overlaps
   // (insert), since what is empty in two is empty in both together.
   //
   // What keeps a stretch true is the owner's to call (the session that
   // holds the tree and its changes; one of these for each tree):
   //  - a removal cannot put a row into a stretch: nothing;
   //  - a put inside a stretch splits it at the key: put();
   //  - rolling the changes back to a mark brings rows back: every stretch
   //    made or changed since the mark goes, rollback() to a now();
   //  - the changes becoming trees (a fold) changes neither what is there
   //    nor what a stretch says: nothing;
   //  - the tree replaced or edited in place, the session ended: clear().
   //
   // Only a search that went far is remembered (remember_after), so a tree
   // whose changes hold no removals has no stretches, and its searches and
   // puts pay one test of empty(). One thread at a time, as the changes.
   class walked
   {
     public:
      bool        empty() const noexcept { return stretches.empty(); }
      std::size_t size() const noexcept { return stretches.size(); }
      void        clear() noexcept { stretches.clear(); }
      // A row was put (or put again) at `key`
      void put(std::span<const char> key);
      // A point in the order of what was remembered, and the return to it
      std::uint64_t now() const noexcept { return clock; }
      void          rollback(std::uint64_t point);

      // A search is remembered once the merged cursor has turned to the tree
      // this often on its way (about three times for a removed row of the
      // tree), or has stepped over this many removals (which counts those of
      // rows that were never in the tree, where the tree may not be turned to
      // at all), and always when it started from a stretch. At most
      // `capacity` stretches, the longest unused going first. (Lowered by
      // tests.)
      std::uint32_t remember_after = 32;
      std::uint32_t capacity       = 16;
      // A search stepped over `removals` of the changes; and how many the
      // searches given this have stepped over in all since it was made: what
      // remembering is there to keep small. Not undone by clear() or
      // rollback(): it is a count of work done. Nothing reads it but tests
      // and measurements.
      void          stepped(std::uint32_t removals) noexcept { steppedOver += removals; }
      std::uint64_t stepped_in_all() const noexcept { return steppedOver; }
      // No end of a stretch is longer than this: the longest key a tree
      // takes (the engine's limit), and the key after it. A stretch keeps its
      // ends until the session ends, and the key a search is asked from has
      // no limit of its own: a search from a longer key is answered and not
      // remembered, and a put of a longer key forgets the stretch it is in.
      static constexpr std::size_t longest = 1025;

      // For the searches (read_session). A forward search from `key`: true
      // if it is to start from another key, which `key` then is, or, with
      // `nothing`, if there is no row at or after it at all.
      //
      // The key it is to start from is the end of a stretch, which is not
      // part of the stretch and need not be a row: the search starts AT it.
      // It may be at or past the upper bound of the search, which then has
      // nothing to find (the caller's test).
      bool forward(std::string& key, bool& nothing);
      // A forward search of [asked, upper) (an empty `upper`: to the end of
      // the tree) found `found` (null: nothing). No row from `asked` up to
      // the row found; or, with nothing found, up to `upper` and no further.
      void forward_found(std::string_view        asked,
                         std::string_view        upper,
                         const std::string_view* found);
      // A search for the last row before `bound` (`bounded` false: the last
      // row of all): true if it is to go on below another bound, which
      // `bound` then is (and `bounded` true).
      //
      // The bound it is to go on below is the start of a stretch, which is
      // part of the stretch: the search is for keys before it. It may be at
      // or before the lower bound of the search (or the empty key), which
      // then has nothing to find (the caller's test).
      bool backward(std::string& bound, bool& bounded);
      // A search from the top of [lower, asked) (`asked` null: to the end of
      // the tree) found `found` (null: nothing). No row after the row found
      // up to `asked`; or, with nothing found, from `lower` on and no further
      // down.
      void backward_found(const std::string_view* asked,
                          std::string_view        lower,
                          const std::string_view* found);

     private:
      // No row in [from, to), or at and after `from` when there is no `to`
      struct stretch
      {
         std::string   from;
         std::string   to;
         bool          to_end  = false;
         std::uint64_t changed = 0;
         std::uint64_t used    = 0;
      };
      // In key order and apart from each other
      std::vector<stretch> stretches;
      std::uint64_t        clock       = 0;
      std::uint64_t        steppedOver = 0;

      void insert(stretch&&);
   };

   class read_session
   {
     protected:
      std::shared_ptr<database_view> view;
      explicit read_session(std::shared_ptr<database_view> v);
      friend class database;

     public:
      virtual ~read_session();
      bool                             get(const shared_root&,
                                           std::span<const char>,
                                           std::vector<char>*        value,
                                           std::vector<shared_root>* roots = nullptr);
      std::optional<std::vector<char>> get(const shared_root&, std::span<const char>);
      // The ordered reads. Each is the search of a range of keys from one of
      // its ends, and looks at nothing outside the range:
      //  - get_greater_equal(key, match): the first key >= key that agrees
      //    with key on its first `match` bytes (0: the first key >= key),
      //    which is the first key from `key` up to the end of that prefix;
      //  - get_less_than(key, match): the last key < key that agrees with key
      //    on its first `match` bytes (0: the last key < key), the last key
      //    from that prefix up to `key`;
      //  - get_max(prefix): the last key that starts with `prefix`.
      // A `match` longer than the key finds nothing.
      bool                             get_greater_equal(const shared_root&,
                                                         std::span<const char>,
                                                         std::size_t match,
                                                         std::vector<char>*,
                                                         std::vector<char>*,
                                                         std::vector<shared_root>* = nullptr);
      bool                             get_less_than(const shared_root&,
                                                     std::span<const char>,
                                                     std::size_t match,
                                                     std::vector<char>*,
                                                     std::vector<char>*,
                                                     std::vector<shared_root>* = nullptr);
      bool                             get_max(const shared_root&,
                                               std::span<const char>,
                                               std::vector<char>*,
                                               std::vector<char>*,
                                               std::vector<shared_root>* = nullptr);
      // The same reads through changes kept aside. A null root is an empty tree.
      bool get(const shared_root&, const delta&, std::span<const char>, std::vector<char>* value);
      // The ordered ones may be given what earlier ones have found empty in
      // this tree as these changes stand (walked), and add to it.
      bool get_greater_equal(const shared_root&,
                             const delta&,
                             std::span<const char>,
                             std::size_t match,
                             std::vector<char>*,
                             std::vector<char>*,
                             walked* = nullptr);
      bool get_less_than(const shared_root&,
                         const delta&,
                         std::span<const char>,
                         std::size_t match,
                         std::vector<char>*,
                         std::vector<char>*,
                         walked* = nullptr);
      bool get_max(const shared_root&,
                   const delta&,
                   std::span<const char>,
                   std::vector<char>*,
                   std::vector<char>*,
                   walked* = nullptr);
      bool is_empty(const shared_root&, std::span<const char> lower, std::span<const char> upper);
      // The tree stored whole as the value of `key` (write_session::upsert_tree).
      // Null when the key is absent or its value is bytes.
      shared_root get_tree(const shared_root&, std::span<const char> key);
   };

   class write_session : public read_session
   {
      explicit write_session(std::shared_ptr<database_view> v);
      friend class database;

     public:
      shared_root get_top_root();
      // Publishes the top root (the fork database). `sync`: the commit takes
      // the store's configured durability; false: it is committed without a
      // flush whatever that is. Only the publication that moves the head
      // takes the configured durability.
      void        set_top_root(shared_root, bool sync = true);
      // The head block's objective state, published on a root of its own
      // (TopRoot::headCache) without a flush, so that a reader of the store
      // finds it in one lookup. A copy: the fork database holds the same
      // tree under the head's id.
      void        set_head_cache(const shared_root&);
      // A second published root for node-local state. Publishing it never
      // flushes and never touches the top root, so it does not wait behind (or
      // delay) top-root publications beyond the engine's single-writer step.
      // After a power loss it is the newest version that reached the disk
      // whole, which may be older than the top root.
      shared_root get_local_root();
      void        set_local_root(shared_root);
      void        upsert(shared_root&, std::span<const char>, std::span<const char>);
      void        upsert(shared_root&, std::span<const char>, std::span<const shared_root>);
      // A tree stored whole as the value of `key`: a link to it, no copy.
      // A null tree is stored as an empty one.
      void        upsert_tree(shared_root&, std::span<const char> key, const shared_root& tree);
      void        remove(shared_root&, std::span<const char>);
      // Removes every key in [lower, upper).
      void        remove_range(shared_root&, std::span<const char> lower, std::span<const char> upper);
      // Apply changes kept aside to a tree, in key order, as one edit. With a
      // mark: the changes as they were at that mark. The delta keeps them.
      void        apply(shared_root&, delta&, const delta::mark* at = nullptr);
      // Throws on a read-only database.
      void        require_writable() const;
   };

   // A writer of trees that belong to one thread (gofractally/psibase#2311:
   // the history index of a block, built while another thread executes the
   // block). It has an engine write session of its own, made on the thread
   // that asks for the writer and used on that thread only, so its edits
   // do not enter, and never wait behind, the gate every other writer of
   // this database shares. What it builds is a detached tree, in no root
   // until the chain's writer stores it in a block's entry beside the trees
   // it built itself; shared, it is immutable like any other.
   class owned_writer
   {
     public:
      ~owned_writer();
      // As write_session::apply: the changes, in key order, as one edit of
      // `source`, which becomes the new tree. The delta keeps them.
      void apply(shared_root& source, delta& changes);

     private:
      struct impl;
      std::unique_ptr<impl> self;
      owned_writer();
      friend class database;
   };

   struct database_state;
   // A flat key/value tree on an engine root of its own (root 2), for data
   // that can be rebuilt: the node's compiled service modules.
   //
   // It is no part of the chain. The chain's state is reached from the top
   // root (root 0: head, revisions, saved snapshots) and the node's
   // persistent subjective state from the local root (root 1). Nothing under
   // either refers to this root, so it is in no revision, fork, state hash or
   // snapshot; publishing, reverting or pruning a revision does not touch it,
   // and a clone of the database sees the same one. clear() empties it.
   //
   // Writers. The engine has one writer per root, and writers of different
   // roots do not wait for each other. This root is written by one thread of
   // its own, started by the first write: that thread creates the root's
   // write session, is the only one that ever uses it, and closes it. An
   // engine write session is created and used on a single thread, always.
   // put(), erase() and clear() hand the change to that thread and return
   // when it is published, so what a caller stored is there for the next
   // reader, or throw what went wrong. The chain's writer and the gate chain
   // publication goes through are never involved. What is queued is one
   // request per waiting caller (the data stays with the caller), at most
   // 64. When the last handle to the database goes, the thread finishes what
   // it was handed and is joined before the engine closes.
   //
   // Values. The engine stores a value of any size up to 4 GiB in chunks of
   // just under 32 MiB. The largest stored and read back through this root
   // in a test is 40 MiB (NativeAotDatabaseTests); the largest compiled
   // module of the services in the tree is 5.6 MB.
   //
   // Readers use the calling thread's engine reader, as every read of the
   // database does, and take a snapshot of the root: they wait for no writer.
   //
   // Durability. Like the local root, this root is published without a
   // flush, whatever the database's sync level, and after a power loss it is
   // whatever version reached the disk whole. Callers must check what they
   // read (NativeAotCache does, by digest). With the default sync level
   // nothing is flushed at all. With flushing on, the data written here is in
   // the same file as the chain's, so the chain's next flushed publication
   // also writes it out: about half a millisecond per megabyte stored since
   // the last flush, measured on an SSD (NativeAotDatabaseTests).
   class cache_root
   {
      std::shared_ptr<database_state> state;
      explicit cache_root(std::shared_ptr<database_state>);
      friend class database;

     public:
      // False for a read-only database: reads work, writes do nothing.
      bool                             writable() const noexcept;
      std::optional<std::vector<char>> get(std::span<const char> key);
      void put(std::span<const char> key, std::span<const char> value);
      void erase(std::span<const char> key);
      void clear();
      // Every key with the size of its value, in key order.
      std::vector<std::pair<std::vector<char>, std::uint64_t>> sizes();
      // The thread that writes this root, once something has been written.
      std::thread::id writer_thread() const;
      // For tests: called, on the thread about to write, before every write
      // to a cache root of this process. Null removes it.
      static void set_write_hook(void (*hook)());
   };

   class database
   {
      std::shared_ptr<database_view> view;
      explicit database(std::shared_ptr<database_view>);

     public:
      database(const std::filesystem::path&, const database_config&, open_mode);
      std::shared_ptr<database>      clone() const;
      std::shared_ptr<write_session> start_write_session();
      // Called on the thread that will use it. See owned_writer.
      std::shared_ptr<owned_writer>  start_owned_writer();
      std::shared_ptr<read_session>  start_read_session();
      std::optional<bool>   is_slow() const;  // unknown: generic API has no pressure signal
      usage_info            usage() const;
      // The store's health figures (health_info), read passively: atomics of
      // the engine and of its mapped files. No lock a writer takes, no
      // allocation, no segment read, nothing asked of the filesystem. Any
      // thread, at any time while this object lives.
      health_info health() const noexcept;
      // How many times a commit has flushed the store since it was opened
      // (the engine's count of store-wide flushes: a commit at a flushing
      // level, never one at none). For tests of which commits flush.
      std::uint64_t commit_flushes() const noexcept;
      // The meta of the first `capacity` segments, in the order of the file,
      // into `out`. Returns how many were written. Takes no lock either; it
      // allocates a buffer of `capacity` entries for the call.
      std::uint32_t health_segments(health_segment* out, std::uint32_t capacity) const;
      // The segment size and the compactor's thresholds in force, from the
      // store's health figures (what the compactor's next pass goes by).
      store_sizes sizes() const;
      // What the store asked for and was given at this open (health
      // figures: no lock). capped_store_warning() makes the node's warning.
      address_space_info address_space() const noexcept;
      // Called, on the thread that made the write, each time a write is
      // refused for lack of room. Set once, before the database is shared.
      void on_full(std::function<void(const full_info&)>);
      std::filesystem::path directory() const;
      bool                  read_only() const;
      bool                  owns(const write_session&) const;
      // The root beside the chain's two. Every handle is the same root.
      cache_root            get_cache_root() const;
   };
}  // namespace psibase::storage
