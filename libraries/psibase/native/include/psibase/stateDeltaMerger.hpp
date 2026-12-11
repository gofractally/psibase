#pragma once

// The merge thread of a node (doc/consensus/state-deltas.md, section 12).
// The twin of rust/node/psinode-native/src/state_delta_merger.rs.
//
// One thread owns the schedule, runs every merge, writes the delta set of
// each checkpoint and its own state (state_delta::Merger).
//
// | Thread | Reads | Writes | Synchronized by |
// |---|---|---|---|
// | Merge thread | The status row and the block log, through a read
// |   session of its own. Delta files that are complete | Merged files,
// |   the sets, its state file. One slot: the last finished checkpoint,
// |   its set and the state a joining node is given | A file is written
// |   under another name and renamed when whole. The slot is behind a
// |   mutex that is held for a copy |
// | The thread that makes blocks | The slot's checkpoint and set id, after
// |   a block | Nothing of this | It never waits for the merge thread |
//
// Order of work: a checkpoint that is irreversible is done first (the
// merges that take their place there are finished, then the level-L
// merge); otherwise a step of the decided merge whose place comes first;
// otherwise the thread sleeps and looks again.
//
// Through a stop at any point: a merged file is renamed to its id only
// when it is whole, and the state file is replaced only after the files
// it names are there. A node that starts again goes on from its state
// file; a merge that was under way is made again from its inputs.
//
// Between its other work the thread removes the delta files that an
// attested set has replaced (stateDeltaPrune.hpp: the rule, and why a
// stop at any point is safe). The attested set is read from the state
// at the head; that its revealing block is irreversible is the node's
// own word (prune::noteIrreversible), not a header's.

#include <psibase/db.hpp>
#include <psibase/stateDelta.hpp>
#include <psibase/stateDeltaPrune.hpp>

#include <atomic>
#include <condition_variable>
#include <filesystem>
#include <functional>
#include <memory>
#include <mutex>
#include <optional>
#include <string>
#include <thread>

namespace psibase::state_delta
{
   // What the merge thread has finished: the set of its last checkpoint
   // and its state as a joining node is given it (Merger::stateText)
   struct Finished
   {
      SetAt       set;
      std::string state;
   };

   // The slot
   class Slot
   {
     public:
      std::optional<Finished> get() const;
      // The checkpoint and the id of the set, alone
      std::optional<std::pair<std::uint32_t, Checksum256>> last() const;
      void                                                 put(Finished finished);

     private:
      mutable std::mutex      _mutex;
      std::optional<Finished> _finished;
   };

   // Where a node keeps its block deltas (beside its database), and under
   // that its merged deltas, its sets and the merge state
   std::filesystem::path deltasDirectory(const std::filesystem::path& database);
   std::filesystem::path mergedDirectory(const std::filesystem::path& deltas);
   std::filesystem::path setsDirectory(const std::filesystem::path& deltas);
   std::filesystem::path stateFile(const std::filesystem::path& deltas);
   // What the node answers GET <admin>/state-delta-set with
   // (doc/consensus/state-deltas.md, "What a node shows"): the last
   // finished checkpoint, its set id, the parameters, the standing
   // deltas and the decided merges, as JSON, read from the merge state
   // file: `{"checkpoint":N,"id":"<set id>","fanOut":F,"lowestLevel":L,
   // "rate":R,"deltas":[{"first","last","kind":"base" or the level,"id",
   // "size","reserved"}],"decided":[{"first","last","kind","place",
   // "bytes"}]}`; `{"checkpoint":null}` before the first checkpoint and
   // for a file that is no merge state. A read of one file: nothing
   // waits for the merge thread. The twin of state_delta_set_status in
   // rust/node/psinode/src/http.rs, byte for byte.
   std::string setStatus(const std::filesystem::path& deltas);
   // The file of the delta of the block `id` among the block deltas:
   // `<block id, upper-case hex>.delta`
   std::filesystem::path blockDeltaFile(const std::filesystem::path& deltas, const Checksum256& id);
   // Keeps the delta of the block `id` as its file among the block deltas
   // (`deltas` is made if it is not there). The bytes go to
   // `<file>.partial`, which then takes the file's name: the file is there
   // whole or not at all. Throws if it cannot be written. What makes a
   // block's delta keeps it with this before the block can be head: a node
   // (ForkDb) and the tester.
   void keepBlockDelta(const std::filesystem::path& deltas, const Checksum256& id, View delta);
   // The file of the delta of block `number` among the block deltas in
   // `directory`, found by its name alone: a block's id begins with its
   // number. Nothing: there is none, or more than one (forks).
   std::optional<std::filesystem::path> blockDeltaByNumber(const std::filesystem::path& directory,
                                                           std::uint32_t                number);

   // The three parameters as a node is given them, `F,L,R` (tests: small
   // ranges). Fault: not three numbers.
   Parameters parametersOf(std::string_view text);

   class MergeThread
   {
     public:
      // `deltas`: the directory of the node's block deltas. The state
      // that is there is taken up before the thread starts: parameters
      // that are not allowed, or other parameters than the node's merged
      // deltas were made with, are refused here (Fault). `slowestRate`:
      // the slowest supported rate, bits a second (prune::Pruner::rate).
      //
      // `onStopped`: called once, on the merge thread, with why, if the
      // thread ends by itself later (an error of a file or of the
      // database). A node stops on it: without the thread it would make
      // no set, commit to none and remove no file.
      using OnStopped = std::function<void(const std::string&)>;
      MergeThread(SharedDatabase        database,
                  std::filesystem::path deltas,
                  Parameters            params,
                  std::uint64_t         slowestRate = prune::defaultRate,
                  OnStopped             onStopped   = {});
      // The thread ends at its next step. What it had not finished is
      // made again when the node starts.
      ~MergeThread();
      MergeThread(const MergeThread&)            = delete;
      MergeThread& operator=(const MergeThread&) = delete;

      const std::shared_ptr<Slot> slot = std::make_shared<Slot>();
      // Whether the thread has stopped for an error (logged)
      bool stopped() const { return _stopped.load(); }
      // Why the thread ended by itself, if it did
      std::optional<std::string> failure() const;

     private:
      void run();
      void publish();

      SharedDatabase          _database;
      std::filesystem::path   _deltas;
      Merger                  _merger;
      prune::Pruner           _pruner;
      std::atomic<bool>       _stop{false};
      std::atomic<bool>       _stopped{false};
      OnStopped               _onStopped;
      // (with _mutex)
      std::optional<std::string> _failure;
      mutable std::mutex         _mutex;
      std::condition_variable _wake;
      std::thread             _thread;
   };
}  // namespace psibase::state_delta
