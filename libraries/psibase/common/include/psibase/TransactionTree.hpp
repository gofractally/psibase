#pragma once

// The tree over a block's transactions (gofractally/psibase#3278). The
// header's trxHash is SHA-256(executionRoot ‖ proofHash), and
// executionRoot is the top of this tree:
//
//   leaf(i) = SHA-256(00 ‖ id of transaction i ‖ SHA-256(list(S[i])))    32 bytes
//   node    = the first 16 bytes of
//             SHA-256(01 ‖ previous ‖ le32(level) ‖ le32(index) ‖ left ‖ right)
//
// where list(v) is le32(number of items) and then, for each item,
// le32(its length) and the item, and `previous` is the header's
// `previous`. After the transactions' leaves come, where the block has
// the section, one leaf for its record of failed events and one for its
// producers' commits:
//
//   SHA-256(02 ‖ F)     F: the bytes of the record
//   SHA-256(03 ‖ P)     P: the PSSZ of the list of commits
//
// The shape is RFC 6962's. The tree over the leaves [a, b): one leaf is
// that leaf (32 bytes, no node is made); more, with k the largest power
// of two smaller than b - a, is the node of the tree over [a, a+k) and
// the tree over [a+k, b), with level = log2(k) + 1 and
// index = a / 2^level. No leaf at all is no bytes at all.

#include <psibase/crypto.hpp>

#include <array>
#include <cstddef>
#include <cstdint>
#include <cstring>
#include <optional>
#include <span>
#include <vector>

namespace psibase
{
   // A hash of the tree: a leaf (32 bytes), a node (16 bytes), or the
   // root of a tree without leaves (no bytes).
   struct TreeHash
   {
      std::array<unsigned char, 32> bytes = {};
      std::uint8_t                  size  = 0;

      TreeHash() = default;
      // A leaf
      TreeHash(const Checksum256& leaf) : size(32)
      {
         std::memcpy(bytes.data(), leaf.data(), 32);
      }

      std::span<const unsigned char> span() const { return {bytes.data(), size}; }
      friend bool                    operator==(const TreeHash& a, const TreeHash& b)
      {
         return a.size == b.size && std::memcmp(a.bytes.data(), b.bytes.data(), a.size) == 0;
      }
   };

   // SHA-256(list(S)) of a transaction's subjective data
   Checksum256 subjectiveDataHash(const std::vector<std::vector<char>>& subjectiveData);

   // The three kinds of leaf
   Checksum256 transactionLeaf(const Checksum256& transactionId,
                               const Checksum256& subjectiveDataHash);
   Checksum256 failedEventsLeaf(std::span<const char> record);
   Checksum256 deltaCommitsLeaf(std::span<const char> packed);

   // A node. `left` and `right` are each a leaf or a node.
   TreeHash treeNode(const Checksum256& previous,
                     std::uint32_t      level,
                     std::uint32_t      index,
                     const TreeHash&    left,
                     const TreeHash&    right);

   // The tree, fed one leaf at a time in the block's order. It keeps one
   // hash for each one bit of the number of leaves fed.
   class TransactionTree
   {
     public:
      explicit TransactionTree(const Checksum256& previous) : previous(previous) {}
      void          push(const Checksum256& leaf);
      std::uint32_t size() const { return count; }
      // No bytes (no leaf), the leaf (one), or the top node
      TreeHash root() const;

     private:
      struct Part
      {
         TreeHash      hash;
         std::uint32_t level;  // covers 2^level leaves
         std::uint32_t first;  // from this leaf on
      };
      Checksum256       previous;
      std::vector<Part> parts;
      std::uint32_t     count = 0;
   };

   // SHA-256(executionRoot ‖ proofHash): 32, 64 or 48 bytes are hashed
   Checksum256 trxHashOf(const TreeHash& executionRoot, const Checksum256& proofHash);

   // The path of the leaf at `place`: the other side of each node from
   // the leaf up to the top, bottom first. Empty for a tree of one leaf.
   // Nothing when there is no such place: `place` is not below the
   // number of leaves.
   std::optional<std::vector<TreeHash>> transactionTreePath(const Checksum256&           previous,
                                                            std::span<const Checksum256> leaves,
                                                            std::uint32_t                place);

   // The root that `leaf` at `place` of `numberOfLeaves` leaves and
   // `path` fold to. Nothing if there is no such place, or the path has
   // not the number of hashes, or a hash has not the length, that the
   // place and the number of leaves ask for. A path proves its leaf when
   // what it folds to is the block's executionRoot.
   std::optional<TreeHash> foldTransactionTreePath(const Checksum256&        previous,
                                                   const Checksum256&        leaf,
                                                   std::uint32_t             place,
                                                   std::uint32_t             numberOfLeaves,
                                                   std::span<const TreeHash> path);
}  // namespace psibase
