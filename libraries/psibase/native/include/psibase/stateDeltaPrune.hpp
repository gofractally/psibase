#pragma once

// Removing delta files that an attested set has replaced
// (doc/consensus/delta-set-attestation.md, section 11; step 6 of its
// section 7, for files: the block log is not touched). The twin of
// rust/node/psinode-native/src/state_delta_prune.rs.
//
// The merge thread is the one writer of the delta files and the one that
// removes them (Pruner::pass, between its other work). A file goes only
// when all of these hold:
//
// (i)   Replaced by an attested set: a set that does not name the file
//       and whose range covers it is attested: the block that reveals it
//       is irreversible on this node's chain (DeltaAttestRow::attested in
//       the state at the head, with attestedAt at or below the block the
//       node says is irreversible, noteIrreversible: read by the merge
//       thread at each pass, so also after a restart), and this node's
//       own set at that checkpoint has the attested id.
// (ii)  The grace time: since this node saw that attestation, the size of
//       what replaced the file / the slowest supported rate has passed
//       (Pruner::rate, bits a second: a node setting; 0: no wait).
// (iii) Not being served: no stream of this node is giving it to a
//       joiner (lease).
//
// What that means for each kind of file:
//
// - An older set (sets/<c>.state, then <c>.set), c below the attested
//   checkpoint A: the grace time of the attested set's whole size has
//   passed since an attested set above c was first seen, and no stream
//   holds c.
// - A merged delta (merged/<id>.delta): no schedule that is still kept
//   names it (every older set that named it is gone, by the rule above;
//   the attested set, every newer set and the merge thread's own state
//   do not name it).
// - A block's delta (<block id>.delta) of a block below every kept set's
//   checkpoint, below A, and below what any stream is giving: at once;
//   what named it went by the rules above.
// - A block's delta of a block that is not this chain's, at or below the
//   irreversible block: the grace time of its own size has passed.
// - merged/*.partial that no merge under way writes: at once.
//
// Never: anything the attested set names; a block's delta from the
// attested checkpoint on (the tail, the head's with it); anything a newer
// set names; and, with no attested set, anything at all.
//
// Through a stop at any point: a set's schedule file is removed first,
// and a merged file only when no schedule file names it. So after a
// restart every kept schedule has its files, and a file whose schedule
// went is named by nothing and goes at the next pass (the grace time is
// counted again from the restart: longer, never shorter).

#include <psibase/stateDelta.hpp>

#include <chrono>
#include <cstdint>
#include <filesystem>
#include <functional>
#include <map>
#include <memory>
#include <mutex>
#include <optional>
#include <set>
#include <string>
#include <tuple>
#include <vector>

namespace psibase::state_delta::prune
{
   // The slowest supported rate, bits a second: 15 Mbit/s. PROVISIONAL: a
   // node setting until the chain has the parameter.
   inline constexpr std::uint64_t defaultRate = 15000000;

   // What a stream of this node is giving a joiner: the set at a
   // checkpoint (if it gives one) and the block deltas from a block on
   struct Lease
   {
      std::optional<std::uint32_t> set;
      std::uint32_t                fromBlock = 0;
      friend bool                  operator==(const Lease&, const Lease&) = default;
   };

   // For the admin read: bytes in files that stand and in files that are
   // replaced and wait, and what was removed since the node started
   struct Held
   {
      std::uint64_t standingBytes = 0;
      std::uint64_t waitingBytes  = 0;
      std::uint64_t freedBytes    = 0;
      std::uint64_t removedFiles  = 0;
      friend bool   operator==(const Held&, const Held&) = default;
   };

   // What the node, its streams and its merge thread share about one
   // directory of deltas. Every member is read and written under `mutex`.
   struct Shared
   {
      std::mutex                                 mutex;
      std::vector<std::pair<std::uint64_t, Lease>> leases;
      std::uint64_t                              nextLease = 0;
      // The attested set of the merge thread's last pass
      std::optional<std::pair<std::uint32_t, Checksum256>> attested;
      // What the node says is irreversible (noteIrreversible)
      std::uint32_t irreversible = 0;
      // The slowest supported rate the merge thread was started with
      std::uint64_t rate = 0;
      Held          held;
   };

   // The shared part for the deltas in `deltas`
   std::shared_ptr<Shared> shared(const std::filesystem::path& deltas);
   // The node's chain is irreversible through block `number`. (The node
   // says it, after every block: a node that does not vote learns it
   // later than the headers it runs say it.)
   void noteIrreversible(const std::filesystem::path& deltas, std::uint32_t number);
   // What `shared(deltas)` holds, read under its mutex
   std::uint32_t      irreversibleOf(const std::filesystem::path& deltas);
   Held               heldOf(const std::filesystem::path& deltas);
   // The `files` member of the admin read of the attested set
   // (deltaAttest.hpp, status): what the merge thread's last look at the
   // files found and the rate it counts the grace time with, read under
   // the mutex: `{"standingBytes":N,"waitingBytes":N,"freedBytes":N,
   // "removedFiles":N,"slowestRate":R}`
   std::string        heldText(const std::filesystem::path& deltas);
   std::vector<Lease> leasesOf(const std::filesystem::path& deltas);

   // Held while a stream gives a joiner files
   class LeaseGuard
   {
     public:
      LeaseGuard(std::shared_ptr<Shared> shared, std::uint64_t id);
      ~LeaseGuard();
      LeaseGuard(LeaseGuard&& other) noexcept;
      LeaseGuard(const LeaseGuard&)            = delete;
      LeaseGuard& operator=(const LeaseGuard&) = delete;
      // The stream is past the set: it gives block deltas from here on
      void movedTo(const Lease& lease);

     private:
      std::shared_ptr<Shared> _shared;
      std::uint64_t           _id = 0;
   };
   // A stream begins to give `lease`. Taken before the stream opens a
   // file; a file that went before that is not there, and the stream
   // says so to the joiner.
   LeaseGuard lease(const std::filesystem::path& deltas, const Lease& lease);

   // Why a file stays
   enum class Keep
   {
      // No set is attested (or this node's set at the attested checkpoint
      // is not the attested one)
      noAttestedSet,
      // It is of the attested set or of a newer one, or the merge thread
      // works with it
      named,
      // A block's delta from the attested checkpoint on, or from a kept
      // set's checkpoint on
      tail,
      // The grace time has not passed
      grace,
      // A stream is giving it to a joiner
      served,
   };

   // What the rules are asked against
   struct View
   {
      // The attested checkpoint, if this node's set there is the attested one
      std::optional<std::uint32_t> attested;
      // Every schedule file that is kept: checkpoint -> the deltas it names
      const std::map<std::uint32_t, std::set<Checksum256>>* schedules = nullptr;
      // What the merge thread's own state names (entries, finished merges)
      const std::set<Checksum256>* current = nullptr;
      std::span<const Lease>       leases;
      // Whether the grace time of the set at this checkpoint has passed
      std::function<bool(std::uint32_t)> gracePassed;
   };

   // May the set at `checkpoint` (its schedule, its directory block) go?
   // Nothing: it may. Otherwise why it stays.
   std::optional<Keep> oldSet(std::uint32_t checkpoint, const View& view);
   // May the merged delta `id` go?
   std::optional<Keep> mergedDelta(const Checksum256& id, const View& view);
   // May the delta of block `number` go?
   std::optional<Keep> blockDelta(std::uint32_t number, const View& view);

   // The grace time: `bytes` at `rate` bits a second
   std::chrono::steady_clock::duration grace(std::uint64_t bytes, std::uint64_t rate);

   // Every schedule kept in `sets`: checkpoint -> (what it names, its
   // bytes, its set id)
   struct Kept
   {
      std::set<Checksum256> names;
      std::uint64_t         bytes = 0;
      Checksum256           id{};
   };
   std::map<std::uint32_t, Kept> keptSchedules(const std::filesystem::path& sets);

   // What `check` found of one set that is kept
   struct Checked
   {
      std::uint32_t checkpoint = 0;
      Checksum256   id{};
      std::size_t   deltas = 0;
      std::uint64_t bytes  = 0;
      friend bool   operator==(const Checked&, const Checked&) = default;
   };
   // Reads every file the kept sets of `deltas` name and holds each to
   // its name: a delta's bytes to its id and size, a set's directory
   // block to the schedule beside it. With the sets, the merged deltas
   // that no kept schedule and not the merge state names. For tests; the
   // node does not call it. Fault: a file is missing or is not what its
   // name says.
   std::pair<std::vector<Checked>, std::vector<std::filesystem::path>> check(
       const std::filesystem::path& deltas);

   // The merge thread's part
   class Pruner
   {
     public:
      Pruner(std::filesystem::path deltas, std::uint64_t rate);
      // The slowest supported rate, bits a second
      std::uint64_t rate;
      // For tests: the removal of every file waits this long
      std::optional<std::chrono::milliseconds> pause;

      // What the node has said is irreversible
      std::uint32_t irreversible() const;
      // The next pass is made whatever the time since the last
      void forget() { _last.reset(); }

      // One pass. `chain`: the attested set, by the state at the head
      // (its revealing block irreversible). `current`: what the merge
      // thread's own state names; `writing`: the `.partial` files of
      // merges under way. `canonical(n)`: the id of this chain's block
      // `n`, for a block at or below `irreversible` (nothing: not known).
      // True: something was removed or waits (the caller looks again
      // soon).
      using Canonical = std::function<std::optional<Checksum256>(std::uint32_t)>;
      bool pass(std::optional<std::pair<std::uint32_t, Checksum256>> chain,
                const std::set<Checksum256>&                         current,
                const std::set<std::filesystem::path>&               writing,
                std::uint32_t                                        irreversible,
                const Canonical&                                     canonical);

     private:
      using Clock = std::chrono::steady_clock;
      void remove(const std::filesystem::path& path, std::uint64_t& freed, std::uint64_t& removed);

      std::filesystem::path   _deltas;
      std::shared_ptr<Shared> _shared;
      // An older set -> when its grace time ends
      std::map<std::uint32_t, Clock::time_point> _waiting;
      // A fork's block delta -> when its grace time ends
      std::map<std::filesystem::path, Clock::time_point> _forks;
      // The attested checkpoint the last pass was made for, and when
      std::optional<std::pair<std::uint32_t, Clock::time_point>> _last;
   };
}  // namespace psibase::state_delta::prune
