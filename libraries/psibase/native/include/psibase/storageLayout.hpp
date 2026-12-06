#pragma once

// The layout of the node's store: which top root is which, and the keys of the
// fork database. Both nodes use the same numbers and bytes; the Rust node's
// copy is `psinode_storage::layout`. Each has a test that prints the bytes for
// one known block id (StorageLayoutTests.cpp here), and the two tests assert
// the same hex. Nothing else in either node may spell a root number or build
// one of these keys by hand.
//
// A top root is for a tree that must be found after a restart and that several
// writers read, modify and write. A tree with one writer (a block's state while
// it is built, an index) is a temporary tree, stored whole as a value.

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
      // Reserved: the pending-transaction store.
      pendingTransactions = 4,
   };

   // Roots from here up belong to node-local services and are never named in
   // code.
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
