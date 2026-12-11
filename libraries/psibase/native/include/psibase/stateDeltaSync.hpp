#pragma once

// Joining by state deltas, the joiner's side
// (doc/consensus/state-deltas.md, sections 5 and 12): a database with no
// state, or one that stopped part way through this, is brought to one
// block below a peer's head (or below a block the operator trusts) by
// taking every block's delta and applying it in native code. No service
// runs. The node then starts on that database and runs blocks from
// there. The twin of `Join` in rust/node/psinode/src/delta_sync.rs.
//
// What is checked: the headers link to each other by hash, up to the
// trusted head if one is given; each delta is the one the next header
// names; the state after each delta is the state of the block that header
// builds on (applyBlockDeltas). What is not: the producers' signatures on
// the headers (light validation). Without a trusted head the chain is the
// peer's word.

#include <psibase/stateDeltaJoin.hpp>
#include <psibase/stateDeltaStream.hpp>

#include <fstream>
#include <functional>
#include <optional>
#include <string>
#include <utility>
#include <vector>

namespace psibase::state_delta
{
   // How a Join groups what it applies: the deltas received are applied,
   // and the state published, when this many wait or their bytes reach
   // this (and at the end of the stream)
   struct Batch
   {
      std::size_t deltas = 64;
      std::size_t bytes  = 8 << 20;
   };

   // What a Join is to do
   struct JoinOptions
   {
      // A database with no state asks for a delta set (section 12)
      bool fromSet = false;
      // The join stops at the block before this one, and fails if the
      // stream's headers do not lead to it. A set is asked for from
      // before it.
      std::optional<Checksum256> trustedHead;
      Batch                      batch;
      // The only delta set that is taken: the one of this checkpoint
      // with this id, which a header of an irreversible block names.
      // Then `trustedHead` is that block.
      std::optional<std::pair<BlockNum, Checksum256>> attested;
      // A set is asked for from before this block, where that is lower
      // than what the trusted head asks, and only a set below it is
      // taken: the set at this checkpoint was refused (setWithinChange).
      // A set that is not below it is refused before anything of it is
      // taken, whatever the node is.
      std::optional<BlockNum> setBefore;
   };

   // A set a join took
   struct JoinedSet
   {
      BlockNum      checkpoint = 0;
      Checksum256   id{};
      std::size_t   deltas     = 0;
      std::uint64_t bytes      = 0;
      std::uint64_t records[3] = {};
   };

   // What a join did
   struct Synced
   {
      // The head before, if there was one, and after
      std::optional<BlockNum>                         from;
      std::optional<std::pair<BlockNum, Checksum256>> head;
      std::uint64_t                                   deltas     = 0;
      std::uint64_t                                   deltaBytes = 0;
      // Records applied, by kind: put, remove, part
      std::uint64_t records[3] = {};
      // Joined from a delta set
      std::optional<JoinedSet> set;
   };

   // What a Join has just done, for whoever watches it
   struct Progress
   {
      enum Kind
      {
         // The set's block is here and is the one its id names
         // (checkpoint, id, deltas)
         set,
         // A chunk of the set's delta `entry` was checked and written
         // (`of` deltas in the set; `bytes` of the set so far)
         chunk,
         // Every delta of the set is here and checked; nothing is
         // applied yet (checkpoint)
         setWhole,
         // The set is applied: the head is its checkpoint (checkpoint)
         setApplied,
         // A group of block deltas is applied: the head (`checkpoint`)
         // and the block deltas applied so far (`deltas`)
         group,
      };
      Kind          kind       = set;
      BlockNum      checkpoint = 0;
      Checksum256   id{};
      std::uint64_t deltas = 0;
      std::size_t   entry = 0, of = 0;
      std::uint64_t bytes = 0;
   };
   using OnProgress = std::function<void(const Progress&)>;

   // Joining by state deltas, a message of the stream at a time: the
   // joiner's side, with no connection in it. Whoever has the connection
   // feeds it the messages of a peer; the tests feed it messages of their
   // own.
   //
   // Each delta is checked and applied in groups (Batch): a group is
   // applied whole, with the move of the head, or not at all. A join that
   // is stopped at any point is taken up by a new Join on the same
   // database: it asks for what follows the database's head, so no delta
   // is applied twice.
   //
   // From a set (JoinOptions::fromSet, a database with no state): the
   // base and the merged deltas after it are checked chunk by chunk and
   // file by file against the set and kept; they are applied only when
   // the delta of the set's last block has come too, in one transaction
   // of the store with what names that delta (applySetWithHeadDelta). A
   // join stopped before that has no state and begins again; one stopped
   // after it has a head whose delta it can name. Without
   // JoinOptions::attested the set id is the peer's word.
   //
   // With a trusted head the join stops at the block before it. The
   // headers are not all there before the first delta is applied: a
   // stream whose block of that number is another block is refused when
   // that header comes, and what was applied before it is the peer's word
   // (the error says so).
   //
   // An id here is the hash of a header's bytes as they came in the
   // message (L2); a header that is not exactly its packing is refused.
   class Join
   {
     public:
      // `shared`: the database, which nothing else writes while the join
      // is there
      Join(SharedDatabase shared, JoinOptions options);
      ~Join();
      Join(const Join&)            = delete;
      Join& operator=(const Join&) = delete;

      // The head of the database as it is now
      std::optional<std::pair<BlockNum, Checksum256>> head() const;
      // The block of the database's block log with this number, if it
      // has it
      std::optional<Checksum256> blockIdOf(BlockNum number);
      // What this join asks the peer for: the one text message of the
      // stream
      Request request() const;
      // One binary message of the stream. True: the join needs no more
      // (it is at the block before the trusted head, or the stream
      // ended). Fault ends the join: what was applied before it stays,
      // each group whole.
      bool frame(View frame, const OnProgress& progress = {});
      // After the last message (`frame` gave true): what the join did,
      // and the join is over. It ended as it should (with a trusted head:
      // at the block before it, every header after what was applied
      // having led to it): the mark of an unfinished join is removed.
      // Fault: why it is not where it was to end; the mark stays.
      Synced finish(std::vector<std::string>& notes);
      // The mark of a join that did not finish (state_delta::joinMark,
      // stateDelta.hpp). The join puts it, synced, before the first
      // thing it applies (the set, or the first group of block deltas),
      // and removes it in `finish` when it has ended as it should. A
      // stream that ended anywhere else leaves a database only a join
      // opens.
      //
      // Whether the database held an unfinished join, or holds this one
      bool isMarked() const;
      // The mark is removed: for a join that found the database at the
      // block it was for already, with a mark that was left. (`finish`
      // is at the test stage `unmark` before it removes the mark:
      // pauseFor.)
      void unmark();
      // The checkpoint of the set this join was given and refused because
      // it is within a change of consensus (setWithinChange): nothing of
      // it was applied, and a database that had no state has no mark. (A
      // set that is refused when it is applied, for whatever reason,
      // leaves nothing behind in such a database: its directory block,
      // kept schedule, merge state and the files of its deltas are
      // removed.)
      // Whoever runs the join takes the newest set before it
      // (JoinOptions::setBefore).
      std::optional<BlockNum> withinChange() const { return _withinChange; }

     private:
      // A set being taken: its schedule, the entry and the chunks of it
      // so far, the file being written
      struct Taking
      {
         // Declared, not implicit. With the implicit one, whether a
         // Taking can be made from nothing depends on the default member
         // initializer of `entry`, which cannot be used before Join is
         // complete: std::is_constructible<Taking>, asked before that, is
         // false and stays false, and libstdc++'s optional then has no
         // emplace() for it.
         Taking() {}
         Schedule                                           schedule;
         Bytes                                              directory;
         std::size_t                                        entry = 0;
         std::vector<std::pair<Checksum256, std::uint32_t>> chunks;
         std::ofstream                                      file;
         std::filesystem::path                              path;
      };
      struct Waiting
      {
         Bytes       delta;
         BlockHeader nextHeader;
      };

      std::optional<BlockNum> trustedNum() const;
      Synced                  finishChecked(std::vector<std::string>& notes);
      void                    mark();
      void                    apply(const OnProgress& progress);
      bool                    link(const DeltaFrame& delta);
      std::string             unvouched() const;

      SharedDatabase           _shared;
      WriterPtr                _writer;
      // Whether this join has put its mark
      bool                     _marked = false;
      std::optional<BlockNum>  _withinChange;
      std::filesystem::path    _store;
      std::filesystem::path    _merged;
      JoinOptions              _options;
      std::optional<BlockInfo> _localHead;
      Synced                   _result;
      // The block whose delta comes next
      BlockNum _expected = 2;
      // The id of the last header received: the next one builds on it
      std::optional<Checksum256> _lastHeader;
      std::vector<Waiting>       _waiting;
      std::size_t                _waitingBytes = 0;
      std::optional<BlockInfo>   _head;
      bool                       _foundTrusted = false;
      // What the peer said when it ended the stream with an error
      std::optional<std::string> _failed;
      std::optional<Taking>      _taking;
      // A set whose deltas are all here and checked, and which waits for
      // the delta of its last block
      std::optional<Taking> _whole;
   };

   // For tests, PSINODE_TEST_DELTA_JOIN_PAUSE=STAGE:MS (the Rust node's
   // PSINODE_RS_TEST_DELTA_JOIN_PAUSE): a join sleeps MS milliseconds
   // each time it is at STAGE, after it has logged `Delta join: at
   // STAGE`. The stages are those of psibase/deltaJoin.hpp; `unmark` is
   // Join::finish's: the join has ended at its block and the mark of an
   // unfinished join is still there, about to be removed.
   void pauseFor(std::string_view stage);
}  // namespace psibase::state_delta
