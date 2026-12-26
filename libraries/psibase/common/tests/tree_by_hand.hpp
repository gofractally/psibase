#pragma once

// The tree under a header's trxHash (doc/consensus/block-sections.md,
// section 2), written out plainly for the tests that pin a block's
// hashes: what they expect is made here from the rule's text and not by
// the library they test (psibase/TransactionTree.hpp, BlockHashes).

#include <psibase/TransactionTree.hpp>
#include <psibase/crypto.hpp>

#include <cstdint>
#include <cstring>
#include <span>
#include <vector>

namespace tree_by_hand
{
   using psibase::Checksum256;
   using psibase::TreeHash;

   inline void put32(std::vector<char>& out, std::uint32_t n)
   {
      for (int i = 0; i < 4; ++i)
         out.push_back(static_cast<char>(n >> (8 * i)));
   }

   inline Checksum256 hash(const std::vector<char>& bytes)
   {
      return psibase::sha256(bytes.data(), bytes.size());
   }

   // SHA-256( 00 ‖ id ‖ SHA-256( list(S) ) )
   inline Checksum256 transactionLeaf(const Checksum256&                    id,
                                      const std::vector<std::vector<char>>& subjectiveData)
   {
      std::vector<char> list;
      put32(list, static_cast<std::uint32_t>(subjectiveData.size()));
      for (const auto& item : subjectiveData)
      {
         put32(list, static_cast<std::uint32_t>(item.size()));
         list.insert(list.end(), item.begin(), item.end());
      }
      const auto        listed = hash(list);
      std::vector<char> pre{'\x00'};
      pre.insert(pre.end(), id.begin(), id.end());
      pre.insert(pre.end(), listed.begin(), listed.end());
      return hash(pre);
   }

   // SHA-256( 02 ‖ F ) and SHA-256( 03 ‖ P )
   inline Checksum256 sectionLeaf(char kind, std::span<const char> bytes)
   {
      std::vector<char> pre{kind};
      pre.insert(pre.end(), bytes.begin(), bytes.end());
      return hash(pre);
   }
   inline Checksum256 failedEventsLeaf(std::span<const char> record)
   {
      return sectionLeaf('\x02', record);
   }
   inline Checksum256 deltaCommitsLeaf(std::span<const char> packed)
   {
      return sectionLeaf('\x03', packed);
   }

   // The tree over the leaves [a, b): one leaf is that leaf; more, with k
   // the largest power of two smaller than b - a, is the first 16 bytes
   // of SHA-256( 01 ‖ previous ‖ le32(level) ‖ le32(index) ‖ left ‖ right )
   inline std::vector<char> over(const Checksum256&              previous,
                                 const std::vector<Checksum256>& leaves,
                                 std::uint32_t                   a,
                                 std::uint32_t                   b)
   {
      if (b - a == 1)
         return {leaves[a].begin(), leaves[a].end()};
      std::uint32_t k = 1, level = 1;
      while (k * 2 < b - a)
      {
         k *= 2;
         ++level;
      }
      std::vector<char> pre{'\x01'};
      pre.insert(pre.end(), previous.begin(), previous.end());
      put32(pre, level);
      put32(pre, a >> level);
      const auto left  = over(previous, leaves, a, a + k);
      const auto right = over(previous, leaves, a + k, b);
      pre.insert(pre.end(), left.begin(), left.end());
      pre.insert(pre.end(), right.begin(), right.end());
      const auto full = hash(pre);
      return {full.begin(), full.begin() + 16};
   }

   // The root as bytes: none, 32 or 16
   inline std::vector<char> rootBytes(const Checksum256&              previous,
                                      const std::vector<Checksum256>& leaves)
   {
      if (leaves.empty())
         return {};
      return over(previous, leaves, 0, static_cast<std::uint32_t>(leaves.size()));
   }

   // The lengths of the hashes on the path of leaf `index` of `count`
   // leaves, from the leaf up: the other side of each node, 32 bytes
   // where it is one leaf and 16 where it is a node. Counted in 64 bits.
   inline std::vector<std::uint8_t> pathLengths(std::uint64_t index, std::uint64_t count)
   {
      std::vector<std::uint8_t> down;
      std::uint64_t             a = 0, b = count;
      while (b - a > 1)
      {
         std::uint64_t k = 1;
         while (k * 2 < b - a)
            k *= 2;
         const auto other = index < a + k ? b - (a + k) : k;
         down.push_back(other == 1 ? 32 : 16);
         if (index < a + k)
            b = a + k;
         else
            a += k;
      }
      return {down.rbegin(), down.rend()};
   }

   // The root from one leaf and its path (from the leaf up), by the
   // definition of the tree over [a, b), counted in 64 bits: a tree of
   // more than 2^31 leaves has a node of level 32 at its top.
   inline std::vector<char> rootFromPath(const Checksum256&                    previous,
                                         const Checksum256&                    leaf,
                                         std::uint64_t                         index,
                                         std::uint64_t                         a,
                                         std::uint64_t                         b,
                                         const std::vector<std::vector<char>>& path,
                                         std::size_t                           depth = 0)
   {
      if (b - a == 1)
         return {leaf.begin(), leaf.end()};
      std::uint64_t k     = 1;
      std::uint32_t level = 1;
      while (k * 2 < b - a)
      {
         k *= 2;
         ++level;
      }
      const auto&       other = path.at(path.size() - 1 - depth);
      const bool        isLeft = index < a + k;
      const auto        under = isLeft ? rootFromPath(previous, leaf, index, a, a + k, path, depth + 1)
                                       : rootFromPath(previous, leaf, index, a + k, b, path, depth + 1);
      std::vector<char> pre{'\x01'};
      pre.insert(pre.end(), previous.begin(), previous.end());
      put32(pre, level);
      put32(pre, static_cast<std::uint32_t>(a >> level));
      const auto& left  = isLeft ? under : other;
      const auto& right = isLeft ? other : under;
      pre.insert(pre.end(), left.begin(), left.end());
      pre.insert(pre.end(), right.begin(), right.end());
      const auto full = hash(pre);
      return {full.begin(), full.begin() + 16};
   }

   // Bytes of the file as a hash of the tree (none, 32 or 16 bytes)
   inline TreeHash treeHash(const std::vector<char>& bytes)
   {
      TreeHash result;
      result.size = static_cast<std::uint8_t>(bytes.size() <= 32 ? bytes.size() : 0);
      std::memcpy(result.bytes.data(), bytes.data(), result.size);
      return result;
   }

   // SHA-256( root ‖ proofHash )
   inline Checksum256 trxHash(const std::vector<char>& root, const Checksum256& proofHash)
   {
      auto pre = root;
      pre.insert(pre.end(), proofHash.begin(), proofHash.end());
      return hash(pre);
   }
}  // namespace tree_by_hand
