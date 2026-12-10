#pragma once

// Attesting a delta set: the rules every node holds a block to
// (doc/consensus/delta-set-attestation.md, section 9, "The rules, as a
// block is applied"), over the rows of `native` they read and write
// (tables 25 and 26). The twin of
// rust/node/psinode-native/src/delta_attest.rs.
//
// Nothing here knows of the merge schedule: its parameters are not chain
// state, so no rule asks whether a block is a checkpoint.
//
// A block is applied in this order, before its first transaction:
//
// 1. noteBlock: C8 (a set whose revealing block this block says is
//    irreversible is the attested one) and C9's record of the blocks that
//    are within a change of the producers;
// 2. applyCommit for each of Block::deltaCommits, in order;
// 3. applyReveal for the header's deltaSet.
//
// So a commit and the reveal it completes may be in one block: with one
// producer they are.
//
// The signature of a commit (C1) is not checked here.
//
// A rule that does not hold throws (psibase::check): the block is refused.
// The texts are not consensus; they are the Rust node's.

#include <psibase/block.hpp>
#include <psibase/nativeTables.hpp>

#include <cstddef>
#include <optional>
#include <span>
#include <vector>

namespace psibase
{
   struct Database;
}

namespace psibase::deltaAttest
{
   // The rows of `native`, by their key bytes
   struct Rows
   {
      struct Row
      {
         std::span<const char> key;
         std::span<const char> value;
      };
      // (what get and atOrAfter return is read before the next call)
      virtual std::optional<std::span<const char>> get(std::span<const char> key)       = 0;
      virtual void put(std::span<const char> key, std::span<const char> value)          = 0;
      virtual void remove(std::span<const char> key)                                    = 0;
      // The first row whose key is at least `key` and begins with the
      // first `prefix` bytes of it
      virtual std::optional<Row> atOrAfter(std::span<const char> key, std::size_t prefix) = 0;

     protected:
      ~Rows() = default;
   };

   // The rows of a block's state
   struct DatabaseRows final : Rows
   {
      explicit DatabaseRows(Database& db) : db(db) {}
      std::optional<std::span<const char>> get(std::span<const char> key) override;
      void put(std::span<const char> key, std::span<const char> value) override;
      void remove(std::span<const char> key) override;
      std::optional<Row> atOrAfter(std::span<const char> key, std::size_t prefix) override;
      Database&          db;
   };

   // How many commits of one producer the state holds. A producer that
   // makes one more loses its commit to the lowest checkpoint. Reveals
   // remove commits; this bounds the rows when nothing is revealed (and
   // what a producer that commits to blocks that are not checkpoints can
   // add).
   inline constexpr std::size_t maxOpenCommits = 16;
   // The checkpoints a node knows set ids of: the newest this many above
   // the revealed one (as the rows are bounded). The twin of
   // MAX_KNOWN_CHECKPOINTS.
   inline constexpr std::size_t maxKnownCheckpoints = 16;
   // Commits in one producer's name that did not verify, between two
   // blocks, after which no more in that name are verified until the
   // next block (a verification runs the producer's verify service: a
   // peer must not be able to buy any number of them with unsigned
   // messages). The twin of MAX_UNVERIFIED_A_BLOCK.
   inline constexpr std::uint32_t maxUnverifiedABlock = 8;

   // The producers a block is made under: the current set, and the next
   // one while a change is pending
   struct Producers
   {
      std::span<const AccountNumber>                current;
      std::optional<std::span<const AccountNumber>> next;
      bool                                          has(AccountNumber producer) const;
   };

   // At least two thirds of `n`, as the consensus counts it: more than two
   // thirds (5 of 7, 3 of 4, 3 of 3, 2 of 2, 1 of 1)
   constexpr std::size_t twoThirds(std::size_t n)
   {
      return n * 2 / 3 + 1;
   }

   // The row of table 26: the set revealed last, the set attested last,
   // the blocks that revealed them and the blocks within a change of the
   // producers. A state without the row has the empty one.
   DeltaAttestRow state(Rows& rows);
   // Whether the state has the row
   bool hasState(Rows& rows);
   // Every commit the state holds, in key order (by checkpoint, then by
   // the producer's number)
   std::vector<DeltaCommitRow> commits(Rows& rows);

   // Whether the state holds a commit of `producer` to the checkpoint
   // `through`
   bool hasCommit(Rows& rows, BlockNum through, AccountNumber producer);

   // C8 and C9's record. `beforeIsWithinAChange`: the state after block
   // `num - 1` has a change of the producers pending (consensus.next,
   // read before this block promotes it). `irreversible`: the block's
   // commitNum as the node sets it when it starts the block.
   void noteBlock(Rows& rows, BlockNum num, BlockNum irreversible, bool beforeIsWithinAChange);

   // C2 without the signature
   void checkCommit(Rows&              rows,
                    BlockNum           irreversible,
                    const Producers&   producers,
                    const DeltaCommit& commit);
   // checkCommit, then the row (C3)
   void applyCommit(Rows&              rows,
                    BlockNum           irreversible,
                    const Producers&   producers,
                    const DeltaCommit& commit);

   // C5
   void checkReveal(Rows& rows, const Producers& producers, const DeltaSetRef& set);
   // checkReveal, then C3 and C6: the commits of every checkpoint at or
   // below the set's are removed, and the set is the one revealed last,
   // by block `num`
   void applyReveal(Rows& rows, BlockNum num, const Producers& producers, const DeltaSetRef& set);

   // Steps 3 and 4 for a block that was received: its commits, in order,
   // then its reveal (noteBlock comes before). What the block has is what
   // must be valid: the first that is not refuses the block.
   void applyReceived(Rows&                                  rows,
                      BlockNum                               num,
                      BlockNum                               irreversible,
                      const Producers&                       producers,
                      const std::vector<DeltaCommit>*        commits,
                      const DeltaSetRef*                     reveal);

   // Step 3 for the block a leader makes: of the commits it holds, those
   // the block takes, which are applied here. For each producer at most
   // one (C10): its commit to the newest checkpoint that is valid in this
   // block.
   //
   // Newest first, and nothing below a full producer's rows: a producer
   // that has maxOpenCommits rows loses its lowest to a new one, so a
   // leader that offered the oldest it holds would, once sixteen
   // checkpoints are open, put back each block the row the block before
   // dropped, and the commits to the newest checkpoint would never enter.
   // This is the leader's choice among valid blocks, not a rule: a block
   // that takes other valid commits is accepted. The twin of take_commits
   // in rust/node/psinode-native/src/delta_attest.rs.
   std::vector<DeltaCommit> takeCommits(Rows&                    rows,
                                        BlockNum                 irreversible,
                                        const Producers&         producers,
                                        std::vector<DeltaCommit> held);

   // C6, for the leader: of the sets it knows the id of, the one with the
   // newest checkpoint that the commits in the state (those of this block
   // included) let it reveal. The twin of newest_revealable.
   std::optional<DeltaSetRef> newestRevealable(Rows&                        rows,
                                               const Producers&             producers,
                                               std::span<const DeltaSetRef> known);

   // A commit of `producer` to the set `id` at `through`, with `proof`
   DeltaCommit makeCommit(AccountNumber      producer,
                          BlockNum           through,
                          const Checksum256& id,
                          std::vector<char>  proof);
}  // namespace psibase::deltaAttest
