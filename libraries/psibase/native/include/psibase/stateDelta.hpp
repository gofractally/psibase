#pragma once

// State deltas (doc/consensus/state-deltas.md; the book, psibase/state-deltas.md):
// the canonical bytes, the runs of a part record, the id, the merge of
// adjoining deltas, the delta set, and which ranges are merged at which
// checkpoint. Everything here is a function of bytes and block numbers: no
// database is read. The Rust twin is psinode-rs's state-delta code; both
// are held to doc/consensus/vectors/state-deltas.json and
// state-delta-merge.json.
//
// Also here: which of the node's databases a delta covers and under which
// number (numberOf, databaseOf, isCovered), and applying a delta to a
// database (apply). The write log of a block is Database's (logWrites,
// appendWritten, takeWritten) and the delta is made of it by
// BlockContext::makeStateDelta.
//
// A fault in the bytes or a refused merge throws state_delta::Fault.

#include <psibase/crypto.hpp>
#include <psibase/siteFiles.hpp>

#include <chrono>
#include <cstdint>
#include <filesystem>
#include <functional>
#include <map>
#include <memory>
#include <optional>
#include <set>
#include <span>
#include <stdexcept>
#include <string>
#include <string_view>
#include <utility>
#include <vector>

namespace psibase
{
   class Database;
   // (psibase/db.hpp has the definition; this file needs the name only)
   enum class DbId : std::uint32_t;
}  // namespace psibase

namespace psibase::state_delta
{
   struct Fault : std::runtime_error
   {
      using std::runtime_error::runtime_error;
   };

   using Bytes = std::vector<unsigned char>;
   using View  = std::span<const unsigned char>;

   inline constexpr unsigned char magic[4] = {0x50, 0x53, 0x53, 0x44};  // PSSD
   inline constexpr unsigned char version  = 1;
   // The databases a delta covers, by their numbers in the canonical
   // form (which are not the DbId numbers services use): the native
   // state, the service state, and the four index databases (events0 is
   // what services call writeOnly).
   inline constexpr std::uint32_t dbNative   = 0;
   inline constexpr std::uint32_t dbService  = 1;
   inline constexpr std::uint32_t dbEvents0  = 2;
   inline constexpr std::uint32_t dbEvents1  = 3;
   inline constexpr std::uint32_t dbEvents2  = 4;
   inline constexpr std::uint32_t dbEvents3  = 5;
   inline constexpr std::uint32_t dbLast     = dbEvents3;

   // The one place the node's databases and the canonical form meet
   // (doc/consensus/state-deltas.md, section 14):
   //
   //   0        native            DbId::native
   //   1        service           DbId::service
   //   2        events0           DbId::writeOnly
   //   3, 4, 5  events1..events3  DbId::events1..events3
   //
   // The canonical number of a database of the node. Nothing: it is in
   // no delta.
   std::optional<std::uint32_t> numberOf(DbId db);
   // The node's database of a canonical number. Nothing: the form does
   // not define the number (a reader refuses a delta that has it).
   std::optional<DbId> databaseOf(std::uint32_t number);
   // The databases whose writes a block's delta holds: `native`,
   // `service` and the index threads' `events1` to `events3`, which are
   // state like any other. `events0` is the history index, each node's
   // own, and is in no block's delta: a delta that has it is read and
   // merged, and refused when it is applied (section 14, rule 10).
   bool isCovered(DbId db);

   enum class Kind : unsigned char
   {
      end      = 0,
      database = 1,
      put      = 2,
      remove   = 3,
      part     = 4,
   };

   // ---- lengths and runs ----

   // Unsigned LEB128, shortest form.
   void writeLength(Bytes& out, std::uint64_t value);

   // The runs of `x` (the exclusive-or of a value before and after), by
   // the run rule: one sequence only for any x.
   Bytes encodeRuns(View x);
   // The bytes the runs stand for. Refuses runs that do not cover exactly
   // `valueLength` bytes; with `byTheRule`, also runs that the run rule
   // would not write for that x.
   Bytes decodeRuns(View runs, std::uint64_t valueLength, bool byTheRule = false);

   // ---- one record, as read ----

   struct Record
   {
      Kind          kind = Kind::end;
      std::uint32_t database = 0;
      View          key;
      // put: the value's length; part: the value's length. remove: 0
      std::uint64_t valueLength = 0;
      // put: the value. part: the runs.
      View body;
   };

   // Reads a delta forward. The header is checked at construction; every
   // record is checked as it is read (order of databases and keys, the
   // covered databases, shortest lengths, nothing after the end).
   class Reader
   {
     public:
      explicit Reader(View delta);
      std::uint32_t first() const { return _first; }
      std::uint32_t last() const { return _last; }
      // The next row record (database records are folded into
      // Record::database); nullopt at the end.
      std::optional<Record> next();

     private:
      std::uint64_t length();
      View          take(std::uint64_t n);
      View          _in;
      std::uint32_t _first = 0, _last = 0;
      bool          _anyDatabase = false, _anyKey = false, _done = false;
      std::uint32_t _database = 0;
      View          _key;
   };

   // Writes a delta forward. Rows must come in order (it is checked).
   class Writer
   {
     public:
      Writer(std::uint32_t first, std::uint32_t last);
      void  put(std::uint32_t database, View key, View value);
      void  remove(std::uint32_t database, View key);
      // `x`: the exclusive-or; the runs are written by the run rule.
      void  part(std::uint32_t database, View key, View x);
      // A part record as it was read: its runs are copied, not written again.
      void  partAsRead(std::uint32_t database, View key, std::uint64_t valueLength, View runs);
      Bytes finish();
      // What is written so far is moved to the end of `out`; `finish`
      // then returns what was written after.
      void drain(Bytes& out);

     private:
      void          row(Kind kind, std::uint32_t database, View key);
      Bytes         _out;
      bool          _anyDatabase = false, _anyKey = false;
      std::uint32_t _database = 0;
      Bytes         _key;
   };

   // ---- a block's delta from its changes (tests, and the node when it
   // makes deltas) ----

   struct Change
   {
      std::uint32_t        database;
      Bytes                key;
      std::optional<Bytes> before;  // none: the row was not there
      std::optional<Bytes> after;   // none: the last write removed it
   };
   // `changes` in the order of the delta.
   Bytes blockDelta(std::uint32_t block, std::span<const Change> changes);

   // ---- the mark of a join that did not finish (section 12) ----
   //
   // The file `<database>/join-unfinished`, at the root of the database's
   // directory wherever a node keeps its deltas (the Rust node opens the
   // same database: the name and the moments are the same). It is there,
   // and synced, before the first thing of a join by deltas is applied
   // (the set, or the first group of block deltas), and is removed when
   // the join has ended at the block it was for. While it is there the
   // state is not one a node starts on: what was applied is the word of
   // the node it came from until the headers after it have led to the
   // block the operator trusts. A file and not a row: it is there before
   // the first transaction of the store and gone after the last, and it
   // is no state of the chain.
   //
   // What a database with the mark is refused with by everything that
   // opens it but the join (SharedDatabase, db.hpp; prune::check)
   inline constexpr const char joinUnfinished[] =
       "this database holds a join by deltas that did not finish: start with --delta-sync-from "
       "to continue it";
   std::filesystem::path joinMark(const std::filesystem::path& database);
   bool                  joinIsUnfinished(const std::filesystem::path& database);
   // Fault(joinUnfinished) if `database` holds a join that did not finish
   void refuseUnfinishedJoin(const std::filesystem::path& database);
   // Puts the mark and syncs it. One line, for the operator: the trusted
   // head in upper-case hex, or `-`. It is not read back. Putting it
   // again is no error. Fault: it cannot be written.
   void markJoin(const std::filesystem::path&      database,
                 const std::optional<Checksum256>& trustedHead);
   // Removes the mark; nothing if there is none. Fault: it cannot be
   // removed.
   void unmarkJoin(const std::filesystem::path& database);

   // ---- applying (section 5, rule 3) ----

   struct Applied
   {
      std::uint32_t first = 0, last = 0;
      // Records by kind: put, remove, part
      std::uint64_t records[3] = {};
   };
   // Applies a delta to the open write session of `database`, in native
   // code: a put record writes the row, a remove record removes it if it
   // is there, a part record reads the row, changes it and writes it.
   //
   // A record of `native` is held to the write check of the table its
   // key names, as a put or a removal by a service is in a block
   // (verifyNativeRowOfDelta, NativeFunctions.hpp): the row a put or a
   // part record leaves, and the table of a removal. Fault: "state delta:
   // native table N: " and the write check's own text ("native table
   // none: " for a key too short to name a table). The rows of the other
   // databases are the services' and are not looked at.
   //
   // Nothing is kept unless the caller makes a revision of the session;
   // a delta that is refused part way (Fault) leaves a session the
   // caller must abandon.
   Applied apply(Database& database, View delta);

   // ---- the id ----

   struct Ref
   {
      Checksum256   id{};  // the sha256 of the file's root block
      std::uint64_t size = 0;
      friend bool   operator==(const Ref&, const Ref&) = default;
   };
   struct FileId
   {
      Ref             ref;
      site_files::Cid cid;        // raw when one chunk, dag-pb otherwise
      std::uint64_t   tsize = 0;  // the bytes of every block of the file
      friend bool     operator==(const FileId&, const FileId&) = default;
   };
   FileId fileId(View delta);
   // The same from the sha256 and the length of each 1 MiB of the bytes
   FileId fileIdOfChunks(std::span<const std::pair<Checksum256, std::uint32_t>> chunks);
   // The content id of the file `ref` names: of its one chunk, or of its
   // root node
   site_files::Cid cidOf(const Ref& ref);
   // What names a file whose id, size and Tsize are known
   FileId fileIdOf(const Ref& ref, std::uint64_t tsize);

   // ---- the merge ----

   // The delta of the whole range of `inputs`, oldest first
   // (doc/consensus/state-deltas.md, section 10). Two inputs or more;
   // with `toBase` (the output is the base: removes are left out and
   // every part must meet a put) one or more.
   Bytes merge(std::span<const View> inputs, bool toBase);

   // The same merge, its output given out as it is made. The inputs stay
   // as they are while it runs (the caller may map their files). The twin
   // of Merge in rust/node/psinode-native/src/state_delta_merge.rs.
   class Merge
   {
     public:
      Merge(std::vector<View> inputs, bool toBase);
      std::uint32_t first() const { return _first; }
      std::uint32_t last() const { return _last; }
      // Adds to `out` at least `atLeast` bytes of the result, or what is
      // left of it. True: the merge is done.
      bool step(Bytes& out, std::size_t atLeast);

     private:
      std::vector<Reader>                _readers;
      std::vector<std::optional<Record>> _at;
      std::optional<Writer>              _out;
      std::uint32_t                      _first = 0, _last = 0;
      bool                               _toBase = false;
      bool                               _done   = false;
   };

   // ---- the delta set ----

   struct SetEntry
   {
      std::uint32_t first = 0, last = 0;
      FileId        file;
   };
   // "%08x-%08x"
   std::string entryName(std::uint32_t first, std::uint32_t last);
   // The one block of the set: an IPFS directory, an entry a delta.
   Bytes       setBlock(std::span<const SetEntry> entries);
   Checksum256 setId(std::span<const SetEntry> entries);

   // ---- which ranges are merged (doc/consensus/state-deltas.md, section
   // 11). The twin of rust/node/psinode-native/src/state_delta_set.rs.

   // The first block of a chain
   inline constexpr std::uint32_t firstBlock = 2;

   // The three parameters that fix every range and every set
   struct Parameters
   {
      std::uint32_t fanOut      = 16;         // F
      std::uint32_t lowestLevel = 2;          // L
      std::uint64_t rate        = 100000000;  // R: bytes a block. PROVISIONAL
      friend bool   operator==(const Parameters&, const Parameters&) = default;

      // F >= 2, L >= 1, R >= 1, 3 <= F^L <= 2^30; Fault otherwise
      void check() const;
      // The blocks of a range of level `level`. Nothing: more than any
      // chain has.
      std::optional<std::uint64_t> span(std::uint32_t level) const;
      std::uint64_t                lowestSpan() const;
      // The first checkpoint at or after block `block`
      std::uint64_t checkpointAtOrAfter(std::uint64_t block) const;
      // The blocks of the level-L range that ends at `checkpoint`: from
      // the chain's first block if the range holds it
      std::pair<std::uint32_t, std::uint32_t> rangeAt(std::uint32_t checkpoint) const;
   };

   // What a delta is in the set: the base, or of a level
   struct Rank
   {
      bool          base  = false;
      std::uint32_t level = 0;
      static Rank   theBase() { return {true, 0}; }
      static Rank   of(std::uint32_t level) { return {false, level}; }
      friend bool   operator==(const Rank&, const Rank&) = default;
   };

   // A delta that stands in the set
   struct Standing
   {
      std::uint32_t first = 0, last = 0;
      Rank          rank;
      // What names it, and the bytes of every block of its file
      FileId file;
      // An input of a merge that is decided: in no other merge
      bool        reserved = false;
      std::string name() const { return entryName(first, last); }
      friend bool operator==(const Standing&, const Standing&) = default;
   };

   // A merge that is decided: its inputs are the entries of its range
   struct Decided
   {
      std::uint32_t first = 0, last = 0;
      Rank          rank;
      // The checkpoint at which the result takes its place
      std::uint32_t place = 0;
      // The bytes of the inputs
      std::uint64_t bytes = 0;
      friend bool   operator==(const Decided&, const Decided&) = default;
   };

   // The rule: which deltas stand, which merges are decided. The same on
   // every node for the same chain. No file, no thread (Merger has
   // those). At each checkpoint, in order: `due` and `place` for each
   // (step 0), `stand` (step 1), `decideAt` (steps 2 and 3), `done`
   // (step 4).
   struct Schedule
   {
      explicit Schedule(Parameters params = {}) : params(params) {}
      Parameters params;
      // In the order of their ranges, each beginning after the one before
      std::vector<Standing> entries;
      std::vector<Decided>  decided;
      // The last checkpoint done
      std::optional<std::uint32_t> checkpoint;
      friend bool operator==(const Schedule&, const Schedule&) = default;

      std::uint64_t nextCheckpoint() const;
      // Step 0: the decided merges that take their place at `checkpoint`,
      // in the order of their places, then of their ranges
      std::vector<Decided> due(std::uint32_t checkpoint) const;
      // The entries that are the inputs of `decided`
      std::vector<Standing> inputsOf(const Decided& decided) const;
      // Step 0 for one merge: its inputs leave the set and its result
      // stands
      void place(const Decided& decided, const FileId& made);
      // Step 1: the level-L delta of the range that ends at the
      // checkpoint stands
      void stand(std::uint32_t first, std::uint32_t last, const FileId& made);
      // Steps 2 and 3 at `checkpoint`, after steps 0 and 1: each level
      // upward, then the base. Returns what was decided.
      std::vector<Decided> decideAt(std::uint32_t checkpoint);
      // Step 4
      void done(std::uint32_t checkpoint) { this->checkpoint = checkpoint; }

      // The state as text: what a node keeps through a restart, and what
      // a joining node is given with the set. Byte for byte the Rust
      // node's.
      std::string toText() const;
      // toText read back; a line of another kind is given to `other`,
      // which says whether it took it. Fault: not such a text.
      using Other = std::function<bool(std::span<const std::string_view> words)>;
      static Schedule fromText(std::string_view text, const Other& other = {});

     private:
      Decided decide(std::uint32_t checkpoint, std::size_t from, std::size_t to, Rank rank);
   };

   // The delta set of standing deltas: setBlock of them in their order
   Bytes setDirectory(std::span<const Standing> entries);

   // The set of a checkpoint
   struct SetAt
   {
      std::uint32_t         checkpoint = 0;
      Checksum256           id{};
      Bytes                 directory;
      std::vector<Standing> entries;
      // `checkpoint <block> set <set id> : <name> <delta id> <size> ...`:
      // the line the two nodes' tools print, to be compared
      std::string line() const;
      friend bool operator==(const SetAt&, const SetAt&) = default;
   };

   // ---- the files (section 12) ----

   // An id as the files, the texts and the log have it: lower-case hex
   std::string hexOf(const Checksum256& id);
   // The id a word of the merge state, or of a kept schedule, names: the
   // word is exactly what hexOf writes for the id. The same id in the
   // other letter case, or with anything about it, names nothing: the
   // text is one this node did not write.
   std::optional<Checksum256> idOfHex(std::string_view word);
   // The file of the merged delta `id` in `directory`: `<id in lower-case
   // hex>.delta`
   std::filesystem::path fileOf(const std::filesystem::path& directory, const Checksum256& id);
   // The file of the schedule at `checkpoint` among the sets
   // (Schedule::toText), `<%08x>.state`
   std::filesystem::path scheduleFile(const std::filesystem::path& sets, std::uint32_t checkpoint);
   // Keeps `schedule` beside the set of its checkpoint: written under
   // another name and renamed when whole
   void keepSchedule(const std::filesystem::path& sets, const Schedule& schedule);
   // The checkpoint a file of the sets directory is named for: `name` is
   // exactly what the node writes there, eight lower-case hex digits and
   // `suffix` (".state": scheduleFile; ".set": the directory block beside
   // it). Any other name is not a file of the node's and names no
   // checkpoint: a number is not read out of it ("+0000007.state" was the
   // schedule of block 7 to a reader of numbers, and "0000001F.state" is
   // another file than the one the node writes).
   std::optional<std::uint32_t> checkpointOfName(std::string_view name, std::string_view suffix);
   // The block a file among the block deltas is named for: `name` is
   // exactly a block id in upper-case hex and `.delta`, as the node
   // writes it (blockDeltaFile, stateDeltaMerger.hpp), and a block's id
   // begins with its number. Any other name names no block.
   std::optional<std::uint32_t> blockOfDeltaName(std::string_view name);
   // The newest checkpoint below `before` whose schedule is kept in
   // `sets`, with that schedule. Nothing: there is none.
   std::optional<Schedule> scheduleBefore(const std::filesystem::path& sets, std::uint32_t before);

   // A file mapped for reading. A delta's file is complete before it is
   // read and never changed.
   class Mapped
   {
     public:
      explicit Mapped(const std::filesystem::path& path);
      ~Mapped();
      Mapped(Mapped&& other) noexcept;
      Mapped& operator=(Mapped&&) = delete;
      Mapped(const Mapped&)       = delete;
      View view() const { return {_at, _size}; }

     private:
      const unsigned char* _at   = nullptr;
      std::size_t          _size = 0;
   };

   // The schedule with the files: runs the merges, a step at a time for
   // the long ones, writes each merged delta under its id, the set of
   // each checkpoint, and its own state. One owner, one thread. The twin
   // of Merger in state_delta_set.rs.
   class Merger
   {
     public:
      // `merged`: the directory of the merged deltas, each `<delta
      // id>.delta`. `sets`, `state`: where the directory block of each
      // checkpoint's set (`<%08x>.set`, with its schedule beside it) and
      // this state are kept, if they are. A state that is there is taken
      // up: it must be of the same parameters. What a merge that was
      // under way left (`*.partial`) is removed.
      Merger(Parameters                           params,
             std::filesystem::path                merged,
             std::optional<std::filesystem::path> sets  = {},
             std::optional<std::filesystem::path> state = {});
      ~Merger();
      Merger(Merger&&) noexcept;

      Schedule schedule;
      // For the tests of a stop in the middle of a merge: every merge
      // waits this long with its file written and not yet named
      std::optional<std::chrono::milliseconds> pause;

      // Takes up a state (stateText)
      void adopt(std::string_view text);
      // The schedule, and the decided merges that are done
      std::string                  stateText() const;
      const std::filesystem::path& mergedDirectory() const { return _merged; }
      // Every delta this state names: those that stand, and the merges
      // that are done before their place
      std::set<Checksum256> names() const;
      // The files the merges under way are writing
      std::set<std::filesystem::path> writing() const;
      // Between checkpoints: a step of the decided merge whose place
      // comes first and that is not done (at least `atLeast` bytes of its
      // output, or to its end). False: there is none.
      bool work(std::size_t atLeast);
      // The checkpoint `checkpoint`, which is the next: steps 0 to 4 of
      // the rule. `blockDelta(n)`: the canonical bytes of the delta of
      // block n. A throw leaves the merger as it was before the call, but
      // for merges that were finished.
      using BlockDelta = std::function<Bytes(std::uint32_t)>;
      SetAt checkpoint(std::uint32_t checkpoint, const BlockDelta& blockDelta);
      // The set of the last checkpoint done
      std::optional<SetAt> set() const;

     private:
      struct Job;
      using Range = std::pair<std::uint32_t, std::uint32_t>;
      void keepState() const;
      Job& jobOf(const Decided& decided);
      bool step(const Decided& decided, std::size_t atLeast);

      std::filesystem::path                 _merged;
      std::optional<std::filesystem::path>  _sets;
      std::optional<std::filesystem::path>  _state;
      // Decided merges that are done before their place
      std::map<Range, FileId>               _ready;
      std::map<Range, std::unique_ptr<Job>> _jobs;
   };
}  // namespace psibase::state_delta
