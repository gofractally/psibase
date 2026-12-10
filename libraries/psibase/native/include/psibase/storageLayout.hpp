#pragma once

// The layout of the node's store: which top root is which, and the keys of the
// fork database. Both nodes use the same numbers and bytes; the Rust node's
// copy is `psinode_storage::layout`. Each has a test that prints the bytes for
// one known block id (StorageLayoutTests.cpp here), and the two tests assert
// the same hex. Nothing else in either node may spell a root number or build
// one of these keys by hand.
//
// A top root is for a tree that must survive a restart of the node. Anything
// else (a block's state while it is built, an index, the transactions waiting
// for a block, the tree of a trial run) is a tree handle in memory, and what of
// it is kept is stored whole as a value.

#include <array>
#include <cstddef>
#include <cstdint>
#include <cstring>

namespace psibase::storage::layout
{
   // The top roots that have a fixed number.
   enum class TopRoot : std::uint32_t
   {
      // Every block the node holds a state for, and the head (the keys below).
      forkDb = 0,
      // The node-local databases (`subjective`, `nativeSubjective`).
      nodeLocal = 1,
      // Compiled modules; can be rebuilt.
      moduleCache = 2,
      // The head block's objective state, so that a reader finds it in one
      // lookup. A copy of what the fork database holds under the head's id,
      // set when the head moves.
      headCache = 3,
   };

   // Roots 4 to 7 are not assigned. Roots from here up belong to node-local
   // services and are never named in code.
   // TODO: assign them dynamically (a persistent table, service -> root), so
   // that two services cannot hard-code the same number.
   inline constexpr std::uint32_t firstDynamicRoot = 8;

   constexpr std::uint32_t rootIndex(TopRoot root)
   {
      return static_cast<std::uint32_t>(root);
   }

   // ── the fork database ────────────────────────────────────────────────────
   //
   //   0x00                      -> the head: the 32-byte id of the head block
   //   0x01 ++ id[32] ++ part[1] -> a subtree: one part of that block's state
   //                                (part deltaRef is a value, not a subtree)
   //
   // A block id begins with its block number, big-endian, so the entries are
   // in height order: every block of one height is the range of
   // heightPrefix(num), and everything below a height is
   // [blocksBegin, heightPrefix(num)).

   inline constexpr std::size_t blockIdSize = 32;
   using BlockIdBytes                       = std::array<std::uint8_t, blockIdSize>;

   inline constexpr std::uint8_t headTag  = 0x00;
   inline constexpr std::uint8_t blockTag = 0x01;

   // The parts of a block's entry. `light` sorts first: it is what is written
   // when a header is accepted, before the block is executed.
   enum class BlockPart : std::uint8_t
   {
      // What validating headers needs and nothing else; a function of the
      // headers alone. A node that does not execute blocks has only this.
      light = 0x00,
      // The state after the block: one tree, each key a 1-byte DbId then the
      // database's own key.
      objective = 0x01,
      // Event index n is eventIndex0 + n (see eventIndex()).
      eventIndex0 = 0x10,
      // Reserved: a block-log part.
      blockLog = 0x20,
      // What names the block's state delta (doc/consensus/state-deltas.md,
      // section 6). A value of deltaRefSize bytes, not a tree: see
      // deltaRefValue(). It goes when the entry goes.
      deltaRef = 0x21,
   };

   inline constexpr unsigned maxEventIndexes = 16;

   constexpr BlockPart eventIndex(unsigned n)
   {
      return n < maxEventIndexes
                 ? static_cast<BlockPart>(static_cast<std::uint8_t>(BlockPart::eventIndex0) + n)
                 : throw "event index out of range";
   }

   using HeadKey        = std::array<char, 1>;
   using HeightPrefix   = std::array<char, 1 + 4>;
   using BlockPrefix    = std::array<char, 1 + blockIdSize>;
   using BlockPartKey   = std::array<char, 1 + blockIdSize + 1>;
   using BlocksBoundary = std::array<char, 1>;

   inline constexpr HeadKey headKey = {static_cast<char>(headTag)};
   // [blocksBegin, blocksEnd) is every block entry.
   inline constexpr BlocksBoundary blocksBegin = {static_cast<char>(blockTag)};
   inline constexpr BlocksBoundary blocksEnd   = {static_cast<char>(blockTag + 1)};

   // The prefix of every entry of the blocks with this number.
   constexpr HeightPrefix heightPrefix(std::uint32_t blockNum)
   {
      return {static_cast<char>(blockTag), static_cast<char>(blockNum >> 24),
              static_cast<char>(blockNum >> 16), static_cast<char>(blockNum >> 8),
              static_cast<char>(blockNum)};
   }

   // The prefix of every part of one block.
   constexpr BlockPrefix blockPrefix(const BlockIdBytes& id)
   {
      BlockPrefix key{};
      key[0] = static_cast<char>(blockTag);
      for (std::size_t i = 0; i < blockIdSize; ++i)
         key[1 + i] = static_cast<char>(id[i]);
      return key;
   }

   constexpr BlockPartKey blockPartKey(const BlockIdBytes& id, BlockPart part)
   {
      BlockPartKey key{};
      key[0] = static_cast<char>(blockTag);
      for (std::size_t i = 0; i < blockIdSize; ++i)
         key[1 + i] = static_cast<char>(id[i]);
      key[1 + blockIdSize] = static_cast<char>(part);
      return key;
   }

   // The value of a block's deltaRef part: the id of the delta, then its
   // size as a little-endian u64 (the bytes of a packed StateDeltaRef).
   inline constexpr std::size_t deltaIdSize  = 32;
   inline constexpr std::size_t deltaRefSize = deltaIdSize + 8;
   using DeltaIdBytes                        = std::array<std::uint8_t, deltaIdSize>;
   using DeltaRefValue                       = std::array<char, deltaRefSize>;

   constexpr DeltaRefValue deltaRefValue(const DeltaIdBytes& id, std::uint64_t size)
   {
      DeltaRefValue value{};
      for (std::size_t i = 0; i < deltaIdSize; ++i)
         value[i] = static_cast<char>(id[i]);
      for (std::size_t i = 0; i < 8; ++i)
         value[deltaIdSize + i] = static_cast<char>(size >> (8 * i));
      return value;
   }

   // The size a deltaRef value names.
   constexpr std::uint64_t deltaRefSizeOf(const DeltaRefValue& value)
   {
      std::uint64_t size = 0;
      for (std::size_t i = 0; i < 8; ++i)
         size |= std::uint64_t{static_cast<std::uint8_t>(value[deltaIdSize + i])} << (8 * i);
      return size;
   }

   // The block number an id begins with.
   constexpr std::uint32_t blockNumOf(const BlockIdBytes& id)
   {
      return std::uint32_t{id[0]} << 24 | std::uint32_t{id[1]} << 16 | std::uint32_t{id[2]} << 8 |
             std::uint32_t{id[3]};
   }

   // ── inside a block's `light` subtree ─────────────────────────────────────
   //
   // One byte, then (for the two auth sets) the row's key exactly as it is in
   // the `native` database. The auth sets hold what verifying a producer's
   // signature reads and nothing else: the CodeRow and CodeByHashRow of each
   // verify service and the proof WasmConfigRow.
   enum class LightPart : std::uint8_t
   {
      // The auth services of the producers in force.
      authCurrent = 0x00,
      // Those of the outgoing producers; present only while two consensus
      // configurations are in force. This is what the `prevAuthServices`
      // database (DbId 5) was: that database's rows are these with the prefix
      // removed.
      authPrevious = 0x01,
      // The consensus record (current and next), one row with no further key.
      consensus = 0x02,
      // This block's header, one row with no further key.
      header = 0x03,
   };

   using LightPrefix = std::array<char, 1>;
   constexpr LightPrefix lightPrefix(LightPart part)
   {
      return {static_cast<char>(part)};
   }
}  // namespace psibase::storage::layout
