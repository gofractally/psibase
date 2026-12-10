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

#include <cstdint>
#include <functional>
#include <map>
#include <optional>
#include <span>
#include <stdexcept>
#include <string>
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
   };
   FileId fileId(View delta);

   // ---- the merge ----

   // The delta of the whole range of `inputs`, oldest first
   // (doc/consensus/state-deltas.md, section 10). Two inputs or more;
   // with `toBase` (the output is the base: removes are left out and
   // every part must meet a put) one or more.
   Bytes merge(std::span<const View> inputs, bool toBase);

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

   // ---- which ranges are merged ----

   struct Parameters
   {
      std::uint32_t fanOut      = 16;         // F
      std::uint32_t lowestLevel = 2;          // L
      std::uint64_t rate        = 100000000;  // R: bytes a block
   };

   // The deltas of a chain as its checkpoints pass. The caller gives each
   // block's delta in order (block 2 first); at every checkpoint the
   // schedule merges what the rules say and reports the delta set.
   // Files are held by the caller: `load` gives the bytes of a delta by
   // its id, `store` takes the bytes of a new one.
   class Schedule
   {
     public:
      struct Standing
      {
         std::uint32_t first = 0, last = 0;
         std::uint32_t level = 0;  // 0: the base
         FileId        file;
         bool          reserved = false;
      };
      using Load  = std::function<Bytes(const Checksum256& id)>;
      using Store = std::function<void(const Checksum256& id, const Bytes& delta)>;

      Schedule(Parameters parameters, Load load, Store store);

      // The delta of the next block. Returns the delta set if the block
      // is a checkpoint (the base first, then the merged deltas in order).
      std::optional<std::vector<SetEntry>> block(std::uint32_t number, const FileId& file);

      // The first block of the chain that has a delta.
      static constexpr std::uint32_t firstBlock = 2;

     private:
      struct Decided
      {
         std::uint32_t         place = 0;  // the checkpoint block it stands from
         std::uint32_t         first = 0, last = 0;
         std::uint32_t         level  = 0;
         bool                  toBase = false;
         std::vector<Standing> inputs;
      };
      std::uint64_t  span(std::uint32_t level) const;
      Standing       run(std::span<const Standing> inputs, std::uint32_t level, bool toBase);
      void           decide(std::uint32_t checkpoint, std::vector<Standing> inputs,
                            std::uint32_t level, bool toBase);
      Parameters     _p;
      Load           _load;
      Store          _store;
      std::uint32_t  _next = firstBlock;
      std::vector<Standing>   _tail;      // block deltas since the last checkpoint
      std::optional<Standing> _base;
      std::vector<Standing>   _merged;    // after the base, in range order
      std::vector<Decided>    _decided;
   };
}  // namespace psibase::state_delta
