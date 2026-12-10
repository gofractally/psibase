#pragma once

// Joining by state deltas, the store's part
// (doc/consensus/state-deltas.md, sections 5 and 12): a store becomes the
// state of a later block by applying deltas in native code. No service
// runs. The twins of apply_block_deltas, apply_set,
// apply_set_with_head_delta and finish_join in
// rust/node/psinode-native/src/state_deltas.rs.
//
// Who gives the deltas, and whether the headers they come with are the
// chain's, is the caller's (stateDeltaSync.hpp).

#include <psibase/block.hpp>
#include <psibase/db.hpp>
#include <psibase/stateDelta.hpp>

#include <filesystem>
#include <span>

namespace psibase::state_delta
{
   // The state of a store that joins by deltas, after more deltas
   struct Joined
   {
      // The block the state is now the state of
      BlockInfo head;
      Applied   applied;
   };

   // The canonical bytes of a block's delta and the header of the block
   // after it
   struct DeltaWithNext
   {
      View               bytes;
      const BlockHeader* nextHeader = nullptr;
   };

   // Keeps the delta of block `id` among the block deltas in `deltas`:
   // written under another name and renamed when it is whole. Fault: it
   // cannot be written.
   void writeBlockDelta(const std::filesystem::path& deltas, const Checksum256& id, View bytes);

   // The state of the store's head becomes the state of a later block.
   //
   // `deltas` are those of the blocks after the store's head, in order,
   // each with the header of the block after its own; the caller has
   // checked that the headers belong to the chain (their hashes are
   // linked from a block the caller trusts). Checked here for each,
   // before anything of it is kept:
   //
   // 1. the delta's bytes are the ones the header's `previousDelta` names
   //    (the id of their IPFS file and their length);
   // 2. the delta is of one block, the one after the block before it (the
   //    first block of a chain if the store has none);
   // 3. the state after it says its head is that block, with the id the
   //    header has as `previous`, and that id is the id of the header the
   //    state holds;
   // 4. that block builds on the block the state was the state of before
   //    (the store's head, or the delta before it).
   //
   // All of them are applied in one transaction of the store with the
   // move of the head (but a delta that changes the consensus begins and
   // ends a transaction of its own: the light tree of its block is made
   // from the block before). The state a transaction leaves records its
   // last block (the status row is a row of every delta): a node that
   // stops part way has applied a delta whole or not at all, and never
   // applies one twice.
   //
   // `store`: where this node keeps its block deltas
   // (state_delta::deltasDirectory), or null. Each delta is kept there,
   // so the node can serve them all; what names the delta of the new
   // head is written with the head's entry in the store.
   //
   // Fault: the deltas of the transactions that were published stay
   // applied (the store's head says which); nothing else is kept.
   Joined applyBlockDeltas(SharedDatabase&                  shared,
                           const WriterPtr&                 writer,
                           std::span<const DeltaWithNext>   deltas,
                           const std::filesystem::path*     store);
   // applyBlockDeltas of one delta
   Joined applyBlockDelta(SharedDatabase&              shared,
                          const WriterPtr&             writer,
                          View                         bytes,
                          const BlockHeader&           nextHeader,
                          const std::filesystem::path* store);

   // What a set whose checkpoint is within a change of consensus is
   // refused with: a set does not carry the auth services of the outgoing
   // producers as they were when the change began, which the light tree
   // of such a block holds. Nothing of the set is applied; a joiner takes
   // the newest set before it (Join::withinChange, http::deltaJoin).
   inline constexpr const char setWithinChange[] =
       "delta set: the checkpoint is within a change of consensus: such a set cannot be joined "
       "from, an older one can";

   // Joining from a delta set (section 12): a store with no state becomes
   // the state of the set's checkpoint by applying the base, then each
   // merged delta after it.
   //
   // `deltas`: the canonical bytes of the set's deltas in the order of
   // their ranges; the caller has checked each against the link of the
   // set that names it. Checked here: the store has no state; the first
   // delta begins at the chain's first block (it is the base, or at a
   // chain's first checkpoints the level-L delta that will be: a remove
   // in it removes nothing, and a part in it refuses the set, since no
   // row is there); each begins after the one before; the last ends at
   // `checkpoint`; the state after them says its head is that block, and
   // the head's id is the id of its header.
   //
   // All of it is one transaction of the store with the move of the
   // head: a node that stops part way has no state and begins again.
   // (The design applies the base in steps that record the last key
   // written. Not built.)
   //
   // A set whose checkpoint is within a change of consensus is refused
   // with `setWithinChange`, and nothing of it is applied.
   Joined applySet(SharedDatabase&       shared,
                   const WriterPtr&      writer,
                   std::span<const View> deltas,
                   std::uint32_t         checkpoint);

   // The delta of a set's last block, which the set's state does not
   // hold (section 6): its canonical bytes, the header of the block after
   // it, and where this node keeps its block deltas (or null)
   struct HeadDelta
   {
      View                         bytes;
      const BlockHeader*           nextHeader = nullptr;
      const std::filesystem::path* store      = nullptr;
   };
   // applySet, and in the same publication what names the delta of the
   // checkpoint's own block is written with the head's entry: a node that
   // stops at any point has either no state or a head whose delta it can
   // name. Checked before anything is kept: the bytes are a delta of the
   // checkpoint's block alone and the ones the next header names; that
   // header is of the block after the checkpoint and builds on the head
   // the set's state names. The bytes are kept in `store` and not applied
   // (the set's state has them).
   Joined applySetWithHeadDelta(SharedDatabase&       shared,
                                const WriterPtr&      writer,
                                std::span<const View> deltas,
                                std::uint32_t         checkpoint,
                                const HeadDelta&      headDelta);

   // The last step of joining by deltas: the node's own row that says
   // where its block log begins (it holds no block at or below `head`;
   // the blocks from the one after it come from peers and are run).
   void finishJoin(SharedDatabase& shared, const WriterPtr& writer, const BlockInfo& head);
}  // namespace psibase::state_delta
