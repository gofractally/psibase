#pragma once

// A node that joins by state deltas itself
// (doc/consensus/state-deltas.md, section 12, "In the node"): started
// with `--delta-sync-from ADDRESS --trusted-head ID`, it brings its own
// database to the block before the trusted one by deltas from the node at
// ADDRESS, before anything else of it starts, and then starts on that
// database as it starts on any other. The twin of
// rust/node/psinode/src/delta_join.rs and of http_get and run_stream in
// rust/node/psinode/src/delta_sync.rs.
//
// | The database has | The node |
// |---|---|
// | No state | Takes the peer's newest delta set from before the trusted
// |   block (the base, the merged deltas), then the block deltas up to
// |   the block before the trusted one |
// | A state more than the threshold before the block before the trusted
// |   one | Takes the block deltas after its head, up to that block |
// | A state nearer than that, or at or past it | Takes nothing: it
// |   catches up by running blocks, as without the option |
//
// UNATTESTED. What is checked is what state_delta::Join checks: every
// block delta is the one the next header names, the headers link to each
// other and to the trusted block, and every chunk and file of the set is
// the one the set id names. The set id itself is the peer's word; so is
// the state of the set's checkpoint, of which only the head block's id is
// tied to the trusted block. Before anything is applied the peer is asked
// for the header of the trusted block's number: a peer on another chain,
// or one that does not have the block, is refused with nothing written.
//
// NOT HERE: `--trusted-genesis`, the join by a set the producers attested
// (doc/consensus/delta-set-attestation.md, section 10). The proof of an
// attested set is not twinned yet.
//
// Any failure is an exception and the node does not start; the database
// holds what was applied before it, each group of deltas whole. Started
// again with the same options the node goes on from its head.
//
// THE MARK. From before the first thing a join applies until the join is
// at the block before the trusted one, the database holds the file
// `join-unfinished` (state_delta::joinMark): its state is the peer's word,
// not yet tied to the trusted block, and nothing but a join opens it
// (SharedDatabase; state_delta::joinUnfinished is what the others are
// refused with). A node started on such a database with
// `--delta-sync-from` continues the join from the head it finds, by block
// deltas however near the trusted block is (the threshold is for a
// database with no mark). First the peer's block of the head's number
// must be the head; if not: `this database holds a join by deltas that
// did not finish, and it is not of the chain the options name: ...`, and
// nothing is applied. A join that finds the database at or past its block
// removes a mark that was left. (The Rust node's other way to continue,
// from the proof an attested join kept, comes with `--trusted-genesis`.)
//
// A SET WITHIN A CHANGE. A set whose checkpoint is within a change of
// consensus cannot be joined from (state_delta::setWithinChange): nothing
// of it is applied, the join says so ("Delta join: the delta set at block
// C is within a change of the producers and cannot be joined from: nothing
// of it was applied. The newest set before it is asked for") and asks the
// same node for the newest set before that checkpoint, again if that one
// is within a change too, and takes the block deltas from the older
// checkpoint on, through the change. A refused set leaves nothing behind,
// whatever it was refused for: the set's block, its kept schedule, the
// merge state and the files of the deltas it named are removed with the
// refusal, so that a node which fell back gives no joiner anything of a
// set it refused. A joiner that asked for a set from before block N
// refuses a set that is not below N before it takes anything of it ("the
// delta set is at block C, which is not below block N, where a set was
// asked for from before: nothing of it is applied"): a node that does not
// heed `before` would otherwise be asked for ever. The fallback is bounded
// besides: after 16 sets in turn that are within a change the join is
// given up (deltaFallBack). It fails otherwise only when the node has no
// older set, or not the block deltas after it. (The node that serves still
// offers the newest set below a block: the joiner has the refused set
// whole before it knows.)
//
// For tests, PSINODE_TEST_DELTA_JOIN_PAUSE=STAGE:MS makes the join sleep
// MS milliseconds each time it is at STAGE (`base`: a chunk of the set's
// first delta is written; `merged`: a chunk of a later one; `set`: the
// set is whole and not applied; `applied`: the set is applied; `tail`: a
// group of block deltas is applied; `unmark`: the join has ended at its
// block and the mark of an unfinished join is still there, about to be
// removed), after it has logged `Delta join: at STAGE`.
// PSINODE_TEST_DELTA_JOIN_BATCH=N makes a group of block deltas N deltas
// (64 otherwise). The Rust node's PSINODE_RS_TEST_... of the same names.

#include <psibase/db.hpp>
#include <psibase/http.hpp>
#include <psibase/stateDeltaSync.hpp>

#include <chrono>
#include <cstdint>
#include <optional>
#include <string>
#include <string_view>
#include <vector>

namespace psibase::http
{
   // The admin targets of a node that gives deltas. They have the names
   // the Rust node gives them: a joiner of either node takes from either.
   inline constexpr std::string_view stateDeltaStreamTarget  = "/native/admin/rs/state-delta-stream";
   inline constexpr std::string_view stateDeltaStreamsTarget = "/native/admin/rs/state-delta-streams";
   inline constexpr std::string_view stateDeltaTarget        = "/native/admin/rs/state-delta/";
   // GET <deltaSetProofTarget>newest, <deltaSetProofTarget>before/<N>:
   // the proof of an attested delta set (psibase/deltaProof.hpp)
   inline constexpr std::string_view deltaSetProofTarget = "/native/admin/rs/delta-set-proof/";

   // What a node gives its joiners (http_config::delta_stream): the
   // stream and the reads beside it, from the node's block log and the
   // delta files in `deltas`. A stream runs on a thread of the streams'
   // own, with a handle of its own on the database; nothing of the node
   // waits for a joiner. `headWait`: how long a stream waits for the
   // delta of a set's last block when that block is the node's head (the
   // Rust node waits as long).
   std::shared_ptr<delta_stream_config> deltaStreamConfig(
       SharedDatabase               shared,
       const std::filesystem::path& deltas,
       std::chrono::milliseconds    headWait = std::chrono::seconds(30));

   // How long a message of the stream is waited for. (The peer itself
   // waits up to 30 s for the block after a set's checkpoint.)
   inline constexpr std::chrono::milliseconds deltaReadTimeout{120'000};

   // The host name of x-admin on the node at `address`
   std::string deltaAdminHost(std::string_view address, const std::optional<std::string>& given);

   // GET `target` from the node at `address` (host:port of its HTTP
   // listener, or the path of its unix socket: an address with a `/`),
   // with the Host `host`. The body; nothing for 404. Throws
   // std::runtime_error.
   std::optional<std::vector<char>> deltaHttpGet(const std::string&        address,
                                                 const std::string&        host,
                                                 const std::string&        target,
                                                 std::chrono::milliseconds timeout = deltaReadTimeout);

   // One stream of the node at `address`: sends the join's request and
   // gives the join every message until it needs no more. Throws
   // std::runtime_error: the node's error, the join's refusal, or the
   // connection's end.
   void deltaRunStream(state_delta::Join&                       join,
                       const std::string&                       address,
                       const std::string&                       host,
                       std::optional<std::chrono::milliseconds> readTimeout,
                       const state_delta::OnProgress&           progress = {});

   // How many sets in turn a join falls back from before it gives up.
   // (Each is at a lower checkpoint than the one before, so the turns end
   // by themselves; this holds whatever a node answers.)
   inline constexpr std::uint32_t deltaMaxFallbacks = 16;

   // One more fallback to an older set, from the set at `checkpoint`
   // (which was refused as within a change of consensus): it is below
   // `before`, the block a set was asked for from before, and there were
   // not too many. Throws std::runtime_error otherwise. `fallbacks`: how
   // many there were, this one counted.
   void deltaFallBack(const std::string&      address,
                      std::uint32_t&          fallbacks,
                      std::optional<BlockNum> before,
                      BlockNum                checkpoint);

   // `delta-sync-from`, `trusted-head`, `delta-sync-threshold`,
   // `delta-sync-host`
   struct DeltaSync
   {
      std::optional<std::string> from;
      std::optional<Checksum256> trustedHead;
      // A database that has a state takes deltas only if its head is
      // more than this many blocks before the block before the trusted
      // one (one level-L range of the default merge parameters)
      std::uint32_t              threshold = 256;
      std::optional<std::string> host;
   };

   // What deltaJoin did
   struct DeltaJoined
   {
      enum Kind
      {
         // `delta-sync-from` was not given
         notAsked,
         // The database is at or past the block before the trusted one
         atTrusted,
         // The database is within the threshold of it (`behind`): by blocks
         near,
         // Deltas were applied; the head is the block before the trusted one
         joined,
      };
      Kind                         kind   = notAsked;
      std::uint32_t                behind = 0;
      std::uint32_t                head   = 0;
      std::optional<std::uint32_t> fromSet;
      std::uint64_t                deltas = 0;
   };

   // What a database with an unfinished join of another chain is refused
   // with (before the reason)
   inline constexpr std::string_view joinUnfinishedOther =
       "this database holds a join by deltas that did not finish, and it is not of the chain "
       "the options name";

   // Joins by deltas if the options ask for it and the database is far
   // enough behind. `shared`: the node's database, which nothing else
   // has begun to use, opened for a join if `options.from`
   // (SharedDatabase::ToJoin). Throws std::runtime_error: the node does
   // not start.
   DeltaJoined deltaJoin(SharedDatabase shared, const DeltaSync& options);
}  // namespace psibase::http
