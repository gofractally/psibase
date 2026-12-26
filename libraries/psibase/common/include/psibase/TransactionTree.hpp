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
   // The length of a leaf, a whole SHA-256, and of a node, its first
   // bytes. The one place the node's length is written.
   inline constexpr std::size_t treeLeafBytes = 32;
   inline constexpr std::size_t treeNodeBytes = 16;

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
   // The same two leaves for a section that is read a piece at a time:
   // `update` with the section's bytes in order; the leaf is `digest()`
   Sha256Stream failedEventsLeafOfPieces();
   Sha256Stream deltaCommitsLeafOfPieces();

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

   // The same tree, made once from all its leaves, with every whole node
   // kept: the path of any leaf is then read and nothing is hashed for it.
   // For whoever needs many paths of one block.
   class TransactionTreeLevels
   {
     public:
      TransactionTreeLevels(const Checksum256& previous, std::vector<Checksum256> leaves);
      std::uint32_t size() const { return count; }
      TreeHash      root() const;
      // As transactionTreePath: nothing where there is no such place.
      std::optional<std::vector<TreeHash>> path(std::uint32_t place) const;

     private:
      TreeHash over(std::uint32_t a, std::uint32_t b) const;

      TreeHash whole(std::uint32_t level, std::uint32_t j) const;

      // 32 bytes a leaf, and 16 a node: 48 bytes a leaf at most, and
      // nothing more while the tree is made
      using Node = std::array<unsigned char, treeNodeBytes>;
      std::vector<Checksum256> leaves;
      // nodes[l - 1][j]: the tree over the 2^l leaves from j * 2^l on,
      // for every j it fits
      std::vector<std::vector<Node>> nodes;
      // The trees that end at the last leaf and are not whole, from the
      // top down: each is the right side of the one before it
      struct Ragged
      {
         std::uint32_t first;
         TreeHash      hash;
      };
      std::vector<Ragged> ragged;
      std::uint32_t       count = 0;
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

   // The lengths of the hashes of the path of the leaf at `place` of
   // `numberOfLeaves` leaves, from the leaf up: 32 where the other side
   // is a lone leaf, 16 where it is a node. Nothing if there is no such
   // leaf.
   std::optional<std::vector<std::uint8_t>> transactionTreePathLengths(std::uint32_t place,
                                                                       std::uint32_t numberOfLeaves);

   // A path whose hashes lie one after the other, cut into its hashes.
   // Nothing if there is no such leaf or the bytes are not exactly as
   // long as the path of that leaf is.
   std::optional<std::vector<TreeHash>> splitTransactionTreePath(std::uint32_t         place,
                                                                 std::uint32_t         numberOfLeaves,
                                                                 std::span<const char> bytes);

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
