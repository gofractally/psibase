// The tree over a block's transactions (gofractally/psibase#3278), held
// to the text of the issue: the bytes of a leaf and of a node are built
// here by hand from that text, the shape is that of a second, plainly
// recursive tree written here from the text's definition, and the table
// of nodes is the text's own.

#include <psibase/TransactionTree.hpp>

#include "tree_by_hand.hpp"

#include <catch2/catch_all.hpp>

#include <algorithm>
#include <cstdint>
#include <cstring>
#include <optional>
#include <string>
#include <tuple>
#include <vector>

using namespace psibase;

namespace
{
   using Bytes = std::vector<unsigned char>;

   void put(Bytes& out, std::span<const unsigned char> bytes)
   {
      out.insert(out.end(), bytes.begin(), bytes.end());
   }
   void put32(Bytes& out, std::uint32_t v)
   {
      for (int i = 0; i < 4; ++i)
         out.push_back(static_cast<unsigned char>(v >> (8 * i)));
   }
   Checksum256 hash(const Bytes& b)
   {
      return sha256(b.data(), b.size());
   }

   // Leaf i of a test tree: nothing of it is the tree's, any 32 bytes do
   Checksum256 leafOf(std::uint32_t i)
   {
      Bytes b = {'l', 'e', 'a', 'f'};
      put32(b, i);
      return hash(b);
   }
   std::vector<Checksum256> leavesOf(std::uint32_t n)
   {
      std::vector<Checksum256> result;
      for (std::uint32_t i = 0; i < n; ++i)
         result.push_back(leafOf(i));
      return result;
   }
   Checksum256 previousOf(unsigned char fill)
   {
      Checksum256 result;
      result.fill(fill);
      return result;
   }

   // The node of the issue's text, byte by byte
   Bytes nodeBytes(const Checksum256& previous,
                   std::uint32_t      level,
                   std::uint32_t      index,
                   const Bytes&       left,
                   const Bytes&       right)
   {
      Bytes pre = {0x01};
      put(pre, previous);
      put32(pre, level);
      put32(pre, index);
      put(pre, left);
      put(pre, right);
      REQUIRE(pre.size() == 41 + left.size() + right.size());
      auto full = hash(pre);
      return Bytes(full.begin(), full.begin() + 16);
   }

   // A node the plain tree made: (level, index) over [a, b)
   using Made = std::tuple<std::uint32_t, std::uint32_t, std::uint32_t, std::uint32_t>;

   // The tree over the leaves [a, b), as the text defines it and no
   // cleverer: one leaf is the leaf; more is the node of the tree over
   // [a, a+k) and the tree over [a+k, b), k the largest power of two
   // smaller than b - a, level = log2(k) + 1, index = a / 2^level.
   Bytes plainTree(const Checksum256&              previous,
                   const std::vector<Checksum256>& leaves,
                   std::uint32_t                   a,
                   std::uint32_t                   b,
                   std::vector<Made>*              made = nullptr)
   {
      REQUIRE(b > a);
      if (b - a == 1)
         return Bytes(leaves[a].begin(), leaves[a].end());
      std::uint32_t k = 1, log = 0;
      while (k * 2 < b - a)
      {
         k *= 2;
         ++log;
      }
      const std::uint32_t level = log + 1;
      REQUIRE(a % (std::uint32_t{1} << level) == 0);
      const std::uint32_t index = a / (std::uint32_t{1} << level);
      auto                left  = plainTree(previous, leaves, a, a + k, made);
      auto                right = plainTree(previous, leaves, a + k, b, made);
      // (the text: left is 32 bytes when level is 1 and 16 otherwise;
      // right is 32 bytes when it is a single leaf and 16 otherwise)
      CHECK(left.size() == (level == 1 ? 32u : 16u));
      CHECK(right.size() == (b - (a + k) == 1 ? 32u : 16u));
      if (made)
         made->push_back({level, index, a, b});
      return nodeBytes(previous, level, index, left, right);
   }
   Bytes plainRoot(const Checksum256& previous, const std::vector<Checksum256>& leaves)
   {
      if (leaves.empty())
         return {};
      return plainTree(previous, leaves, 0, static_cast<std::uint32_t>(leaves.size()));
   }

   Bytes bytesOf(const TreeHash& h)
   {
      auto s = h.span();
      return Bytes(s.begin(), s.end());
   }
   TreeHash growing(const Checksum256& previous, const std::vector<Checksum256>& leaves)
   {
      TransactionTree tree(previous);
      for (const auto& leaf : leaves)
         tree.push(leaf);
      CHECK(tree.size() == leaves.size());
      return tree.root();
   }
}  // namespace

TEST_CASE("A transaction's leaf is SHA-256(00, its id, the hash of its subjective data)",
          "[transaction-tree]")
{
   const Checksum256 id = previousOf(0xa1);
   // list(S): le32(number of items), then le32(length) and the item, for each
   const std::vector<std::vector<char>> subjective = {{'\x01', '\x02', '\x03'}, {}, {'\x7f'}};
   Bytes                                list;
   put32(list, 3);
   put32(list, 3);
   list.insert(list.end(), {0x01, 0x02, 0x03});
   put32(list, 0);
   put32(list, 1);
   list.push_back(0x7f);
   REQUIRE(list.size() == 20);
   CHECK(subjectiveDataHash(subjective) == hash(list));
   // (no item at all is le32(0))
   CHECK(subjectiveDataHash({}) == hash(Bytes{0, 0, 0, 0}));

   Bytes pre = {0x00};
   put(pre, id);
   put(pre, hash(list));
   REQUIRE(pre.size() == 65);
   CHECK(transactionLeaf(id, hash(list)) == hash(pre));
}

TEST_CASE("The leaves of the two sections are SHA-256(02, the record) and SHA-256(03, the commits)",
          "[transaction-tree]")
{
   const std::vector<char> section = {'\x10', '\x20', '\x30', '\x40', '\x50'};
   Bytes                   failed  = {0x02, 0x10, 0x20, 0x30, 0x40, 0x50};
   Bytes                   commits = {0x03, 0x10, 0x20, 0x30, 0x40, 0x50};
   CHECK(failedEventsLeaf(section) == hash(failed));
   CHECK(deltaCommitsLeaf(section) == hash(commits));
   // (a section of no bytes is still a leaf: of the one byte)
   CHECK(failedEventsLeaf({}) == hash(Bytes{0x02}));
   CHECK(deltaCommitsLeaf({}) == hash(Bytes{0x03}));
   CHECK(failedEventsLeaf(section) != deltaCommitsLeaf(section));
}

TEST_CASE("A node is the first 16 bytes of SHA-256(01, previous, level, index, left, right)",
          "[transaction-tree]")
{
   const auto previous = previousOf(0x5c);
   const auto a        = leafOf(0);
   const auto b        = leafOf(1);
   // two leaves: 64 bytes after the index
   const auto two = treeNode(previous, 1, 0, a, b);
   CHECK(two.size == 16);
   CHECK(bytesOf(two) ==
         nodeBytes(previous, 1, 0, Bytes(a.begin(), a.end()), Bytes(b.begin(), b.end())));
   // a node and a lone leaf: 48 bytes; two nodes: 32 bytes
   const auto other = treeNode(previous, 1, 1, b, a);
   const auto lone  = treeNode(previous, 2, 0, two, b);
   const auto both  = treeNode(previous, 2, 0, two, other);
   CHECK(bytesOf(lone) == nodeBytes(previous, 2, 0, bytesOf(two), Bytes(b.begin(), b.end())));
   CHECK(bytesOf(both) == nodeBytes(previous, 2, 0, bytesOf(two), bytesOf(other)));
   // level and index are little-endian and each is in the hash, and so
   // is the block before
   CHECK(bytesOf(treeNode(previous, 0x01020304, 0x0a0b0c0d, a, b)) ==
         nodeBytes(previous, 0x01020304, 0x0a0b0c0d, Bytes(a.begin(), a.end()),
                   Bytes(b.begin(), b.end())));
   CHECK(!(treeNode(previous, 1, 0, a, b) == treeNode(previous, 2, 0, a, b)));
   CHECK(!(treeNode(previous, 1, 0, a, b) == treeNode(previous, 1, 1, a, b)));
   CHECK(!(treeNode(previous, 1, 0, a, b) == treeNode(previousOf(0x5d), 1, 0, a, b)));
   CHECK(!(treeNode(previous, 1, 0, a, b) == treeNode(previous, 1, 0, b, a)));
}

TEST_CASE("The plain tree makes the nodes of the issue's table", "[transaction-tree]")
{
   // (level, index, a, b), bottom up, as the table of the issue gives
   // them for 2, 3, 5, 6 and 7 leaves
   const std::vector<std::pair<std::uint32_t, std::vector<Made>>> table = {
       {2, {{1, 0, 0, 2}}},
       {3, {{1, 0, 0, 2}, {2, 0, 0, 3}}},
       {5, {{1, 0, 0, 2}, {1, 1, 2, 4}, {2, 0, 0, 4}, {3, 0, 0, 5}}},
       {6, {{1, 0, 0, 2}, {1, 1, 2, 4}, {1, 2, 4, 6}, {2, 0, 0, 4}, {3, 0, 0, 6}}},
       {7, {{1, 0, 0, 2}, {1, 1, 2, 4}, {1, 2, 4, 6}, {2, 0, 0, 4}, {2, 1, 4, 7}, {3, 0, 0, 7}}},
   };
   for (const auto& [count, expected] : table)
   {
      INFO(count << " leaves");
      std::vector<Made> made;
      plainTree(previousOf(1), leavesOf(count), 0, count, &made);
      // The table lists a level's nodes together; the plain tree makes a
      // node when both its sides are made. The same nodes either way.
      auto sorted = expected;
      std::sort(sorted.begin(), sorted.end());
      std::sort(made.begin(), made.end());
      CHECK(made == sorted);
   }
}

TEST_CASE("The growing tree is the plain tree for every number of leaves from 0 to 70",
          "[transaction-tree]")
{
   const auto previous = previousOf(0x33);
   for (std::uint32_t count = 0; count <= 70; ++count)
   {
      INFO(count << " leaves");
      const auto leaves = leavesOf(count);
      const auto root   = growing(previous, leaves);
      CHECK(bytesOf(root) == plainRoot(previous, leaves));
      // no bytes, the leaf itself, or a node
      CHECK(root.size == (count == 0 ? 0 : count == 1 ? 32 : 16));
      if (count == 1)
         CHECK(root == TreeHash{leaves[0]});
   }
   // One tree, read after each leaf it is fed: reading the root changes
   // nothing in it
   TransactionTree tree(previous);
   CHECK(tree.root().size == 0);
   for (std::uint32_t count = 1; count <= 70; ++count)
   {
      tree.push(leafOf(count - 1));
      CHECK(bytesOf(tree.root()) == plainRoot(previous, leavesOf(count)));
      CHECK(tree.root() == tree.root());
   }
   // The block before is under every node, and under no leaf
   CHECK(!(growing(previous, leavesOf(2)) == growing(previousOf(0x34), leavesOf(2))));
   CHECK(growing(previous, leavesOf(1)) == growing(previousOf(0x34), leavesOf(1)));
}

TEST_CASE("trxHash is SHA-256(executionRoot, proofHash): 32, 64 or 48 bytes", "[transaction-tree]")
{
   const auto previous  = previousOf(0x33);
   const auto proofHash = previousOf(0xee);
   for (std::uint32_t count : {0u, 1u, 2u, 9u})
   {
      INFO(count << " leaves");
      const auto root = growing(previous, leavesOf(count));
      Bytes      pre  = plainRoot(previous, leavesOf(count));
      put(pre, proofHash);
      CHECK(pre.size() == (count == 0 ? 32u : count == 1 ? 64u : 48u));
      CHECK(trxHashOf(root, proofHash) == hash(pre));
   }
}

TEST_CASE("A path folds to the root for every leaf of every tree from 1 to 70 leaves",
          "[transaction-tree]")
{
   const auto previous = previousOf(0x33);
   for (std::uint32_t count = 1; count <= 70; ++count)
   {
      const auto leaves = leavesOf(count);
      const auto root   = growing(previous, leaves);
      for (std::uint32_t i = 0; i < count; ++i)
      {
         INFO("leaf " << i << " of " << count);
         const auto made = transactionTreePath(previous, leaves, i);
         REQUIRE(made.has_value());
         const auto& path = *made;
         const auto top  = foldTransactionTreePath(previous, leaves[i], i, count, path);
         REQUIRE(top.has_value());
         CHECK(*top == root);
         // By hand, from the text alone: walk down from [0, count) to the
         // leaf, and the other side at each step is the path, top first
         std::vector<Bytes> others;
         std::uint32_t      a = 0, b = count;
         while (b - a > 1)
         {
            std::uint32_t k = 1;
            while (k * 2 < b - a)
               k *= 2;
            if (i < a + k)
            {
               others.push_back(plainTree(previous, leaves, a + k, b));
               b = a + k;
            }
            else
            {
               others.push_back(plainTree(previous, leaves, a, a + k));
               a += k;
            }
         }
         std::reverse(others.begin(), others.end());
         REQUIRE(path.size() == others.size());
         for (std::size_t step = 0; step < path.size(); ++step)
            CHECK(bytesOf(path[step]) == others[step]);
      }
   }
}

namespace
{
   // The form of the path of leaf i of n leaves, from the text: for each
   // node from the top down, its level, its index, whether the leaf is
   // under its left, and the length of the other side. Nothing where
   // there is no such leaf.
   using Step = std::tuple<std::uint32_t, std::uint32_t, bool, std::uint32_t>;
   std::optional<std::vector<Step>> formOf(std::uint32_t i, std::uint32_t n)
   {
      if (i >= n)
         return std::nullopt;
      std::vector<Step> form;
      std::uint32_t     a = 0, b = n;
      while (b - a > 1)
      {
         std::uint32_t k = 1, level = 1;
         while (k * 2 < b - a)
         {
            k *= 2;
            ++level;
         }
         const bool left = i < a + k;
         form.push_back({level, a >> level, left,
                         left ? (b - (a + k) == 1 ? 32u : 16u) : (level == 1 ? 32u : 16u)});
         if (left)
            b = a + k;
         else
            a += k;
      }
      return form;
   }
}  // namespace

TEST_CASE("The form of a path is the same under two numbers of leaves only where the text says",
          "[transaction-tree]")
{
   // Leaf 0 of 6 and of 7: the top is (3,0) with a node at its right
   // under both, so one path folds to one root under both numbers.
   CHECK(formOf(0, 6) == formOf(0, 7));
   // Leaf 0 of 5: the top's right is the lone leaf 4, 32 bytes
   CHECK(formOf(0, 5) != formOf(0, 6));
   // A leaf under the right of the top differs between 6 and 7
   CHECK(formOf(4, 6) != formOf(4, 7));
   CHECK(formOf(0, 8) != formOf(0, 9));
}

TEST_CASE("A path proves its leaf and the leaf's place, and nothing folds a wrong one",
          "[transaction-tree]")
{
   const auto previous = previousOf(0x33);
   for (std::uint32_t count : {1u, 2u, 3u, 5u, 6u, 7u, 8u, 9u, 33u})
   {
      const auto leaves = leavesOf(count);
      const auto root   = growing(previous, leaves);
      for (std::uint32_t i = 0; i < count; ++i)
      {
         INFO("leaf " << i << " of " << count);
         const auto made = transactionTreePath(previous, leaves, i);
         REQUIRE(made.has_value());
         const auto& path = *made;
         auto folds = [&](const Checksum256& leaf, std::uint32_t index, std::uint32_t n,
                          const std::vector<TreeHash>& p, const Checksum256& prev = previousOf(0x33))
         {
            auto top = foldTransactionTreePath(prev, leaf, index, n, p);
            return top && *top == root;
         };
         REQUIRE(folds(leaves[i], i, count, path));
         // another leaf, another place, another number of leaves
         CHECK(!folds(leafOf(1000), i, count, path));
         for (std::uint32_t other = 0; other < count + 2; ++other)
            if (other != i)
               CHECK(!folds(leaves[i], other, count, path));
         // Another number of leaves folds to another root or to nothing,
         // unless the leaf's path has the same form under both numbers
         // (the same levels, indexes, sides and lengths: leaf 0 of 6 and
         // of 7): then the nodes are the same nodes.
         for (std::uint32_t n = 0; n < count + 3; ++n)
            if (n != count)
               CHECK(folds(leaves[i], i, n, path) == (formOf(i, n) == formOf(i, count)));
         // no such place
         CHECK(!foldTransactionTreePath(previous, leaves[i], count, count, path));
         CHECK(!foldTransactionTreePath(previous, leaves[i], 0, 0, path));
         if (count > 1)
         {
            // another block before
            CHECK(!folds(leaves[i], i, count, path, previousOf(0x34)));
            // a hash too few, a hash too many
            auto fewer = path;
            fewer.pop_back();
            CHECK(!foldTransactionTreePath(previous, leaves[i], i, count, fewer));
            auto more = path;
            more.push_back(path.back());
            CHECK(!foldTransactionTreePath(previous, leaves[i], i, count, more));
            for (std::size_t step = 0; step < path.size(); ++step)
            {
               // one bit of one hash
               auto changed = path;
               changed[step].bytes[changed[step].size - 1] ^= 1;
               CHECK(!folds(leaves[i], i, count, changed));
               // a hash of the other length: there is no such path
               auto length = path;
               length[step].size = path[step].size == 32 ? 16 : 32;
               CHECK(!foldTransactionTreePath(previous, leaves[i], i, count, length));
            }
         }
         else
         {
            CHECK(path.empty());
            CHECK(!foldTransactionTreePath(previous, leaves[i], 0, 1, {&root, 1}));
         }
      }
   }
}

TEST_CASE("The tree made once from all its leaves has the growing tree's root and every path",
          "[transaction-tree]")
{
   const auto previous = previousOf(0x33);
   CHECK(TransactionTreeLevels(previous, {}).root().size == 0);
   CHECK(!TransactionTreeLevels(previous, {}).path(0).has_value());
   for (std::uint32_t count = 1; count <= 70; ++count)
   {
      const auto                  leaves = leavesOf(count);
      const TransactionTreeLevels levels(previous, leaves);
      CHECK(levels.size() == count);
      // (the plain tree of the text, not the growing one)
      CHECK(bytesOf(levels.root()) == plainRoot(previous, leaves));
      for (std::uint32_t i = 0; i < count; ++i)
      {
         INFO("leaf " << i << " of " << count);
         const auto made = levels.path(i);
         REQUIRE(made.has_value());
         const auto& path = *made;
         const auto  top  = foldTransactionTreePath(previous, leaves[i], i, count, path);
         REQUIRE(top.has_value());
         CHECK(bytesOf(*top) == plainRoot(previous, leaves));
         CHECK(made == transactionTreePath(previous, leaves, i));
      }
      // No such place: not the empty path, which is the path of the
      // only leaf of a tree of one
      CHECK(!levels.path(count).has_value());
      CHECK(!levels.path(count + 1).has_value());
      CHECK(!levels.path(0xffffffffu).has_value());
      if (count == 1)
         CHECK(levels.path(0)->empty());
   }
}

TEST_CASE("A path's hashes lie one after the other and are cut by the lengths its place gives",
          "[transaction-tree]")
{
   const auto previous = previousOf(0x33);
   // The lengths of the text: leaf 0 of 5 has a leaf, a node, and the
   // lone leaf 4 beside it; leaf 4 of 5 only the node over the first four
   CHECK(transactionTreePathLengths(0, 5) == std::vector<std::uint8_t>{32, 16, 32});
   CHECK(transactionTreePathLengths(4, 5) == std::vector<std::uint8_t>{16});
   CHECK(transactionTreePathLengths(0, 6) == std::vector<std::uint8_t>{32, 16, 16});
   CHECK(transactionTreePathLengths(6, 7) == std::vector<std::uint8_t>{16, 16});
   CHECK(transactionTreePathLengths(0, 1) == std::vector<std::uint8_t>{});
   CHECK(!transactionTreePathLengths(0, 0));
   CHECK(!transactionTreePathLengths(5, 5));
   for (std::uint32_t count : {1u, 2u, 3u, 5u, 6u, 7u, 9u, 33u})
   {
      const auto leaves = leavesOf(count);
      for (std::uint32_t i = 0; i < count; ++i)
      {
         INFO("leaf " << i << " of " << count);
         const auto made = transactionTreePath(previous, leaves, i);
         REQUIRE(made.has_value());
         const auto&       path = *made;
         std::vector<char> bytes;
         for (const auto& hash : path)
            bytes.insert(bytes.end(), hash.bytes.begin(), hash.bytes.begin() + hash.size);
         const auto cut = splitTransactionTreePath(i, count, bytes);
         REQUIRE(cut.has_value());
         CHECK(*cut == path);
         // a byte more, a byte fewer, no such leaf
         auto longer = bytes;
         longer.push_back(0);
         CHECK(!splitTransactionTreePath(i, count, longer));
         if (!bytes.empty())
            CHECK(!splitTransactionTreePath(i, count, {bytes.data(), bytes.size() - 1}));
         CHECK(!splitTransactionTreePath(count, count, bytes));
      }
   }
}

// A proof says its own number of leaves, and whoever checks one is handed
// it by somebody else: every place and number that fit in 32 bits are
// folded as the definition says, or refused. Above 2^31 leaves the top
// node is of level 32 (index 0), and the split and the indices are
// counted past 32 bits. What is expected is the definition in 64 bits
// (tree_by_hand.hpp).
TEST_CASE("There is no path to a place the tree does not have", "[transaction-tree]")
{
   const auto previous = previousOf(0x44);
   // One leaf: the path to it is there and has no step. That is not
   // the same answer as "no such place".
   {
      const auto leaves = leavesOf(1);
      const auto only   = transactionTreePath(previous, leaves, 0);
      REQUIRE(only.has_value());
      CHECK(only->empty());
      CHECK(!transactionTreePath(previous, leaves, 1).has_value());
   }
   for (std::uint32_t count : {0u, 1u, 2u, 3u, 8u, 13u})
   {
      const auto leaves = leavesOf(count);
      for (std::uint32_t place : {count, count + 1, count + 64, 0xffffffffu})
      {
         INFO("place " << place << " of " << count);
         CHECK(!transactionTreePath(previous, leaves, place).has_value());
      }
      for (std::uint32_t place = 0; place < count; ++place)
      {
         INFO("place " << place << " of " << count);
         CHECK(transactionTreePath(previous, leaves, place).has_value());
      }
   }
}

TEST_CASE("A path in a tree of more than 2^31 leaves folds as the definition says",
          "[transaction-tree]")
{
   Checksum256 previous, leaf;
   previous.fill(0x5a);
   leaf.fill(0xc3);
   const std::uint32_t half = std::uint32_t{1} << 31;
   const std::uint32_t most = ~std::uint32_t{0};
   struct Place
   {
      std::uint32_t index, count;
   };
   for (const auto [index, count] :
        {Place{half, half + 1}, Place{0, half + 1}, Place{half - 1, half + 1}, Place{0, most},
         Place{most - 1, most}, Place{half, most}, Place{half - 1, most}, Place{0, half},
         Place{half - 1, half}, Place{half + 7, half + (half >> 1) + 5}, Place{12345, most - 12345}})
   {
      INFO("leaf " << index << " of " << count);
      const auto expected = tree_by_hand::pathLengths(index, count);
      const auto lengths  = transactionTreePathLengths(index, count);
      REQUIRE(lengths.has_value());
      CHECK(*lengths == expected);

      std::vector<std::vector<char>> byHand;
      std::vector<TreeHash>          path;
      std::vector<char>              bytes;
      for (std::size_t i = 0; i < expected.size(); ++i)
      {
         byHand.emplace_back(expected[i], static_cast<char>(0x10 + i));
         TreeHash hash;
         hash.size = expected[i];
         std::memcpy(hash.bytes.data(), byHand.back().data(), expected[i]);
         path.push_back(hash);
         bytes.insert(bytes.end(), byHand.back().begin(), byHand.back().end());
      }
      const auto root   = tree_by_hand::rootFromPath(previous, leaf, index, 0, count, byHand);
      const auto folded = foldTransactionTreePath(previous, leaf, index, count, path);
      REQUIRE(folded.has_value());
      CHECK(*folded == tree_by_hand::treeHash(root));
      const auto cut = splitTransactionTreePath(index, count, bytes);
      REQUIRE(cut.has_value());
      CHECK(*cut == path);

      // No such leaf; a hash too few or too many; a hash of the other length
      CHECK(!foldTransactionTreePath(previous, leaf, count, count, path));
      CHECK(!transactionTreePathLengths(count, count));
      auto fewer = path;
      fewer.pop_back();
      CHECK(!foldTransactionTreePath(previous, leaf, index, count, fewer));
      auto more = path;
      more.push_back(path.back());
      CHECK(!foldTransactionTreePath(previous, leaf, index, count, more));
      auto other      = path;
      other[0].size   = other[0].size == 32 ? 16 : 32;
      CHECK(!foldTransactionTreePath(previous, leaf, index, count, other));
   }

   // The last leaf of 2^31 + 1, written out: its path is the one node
   // over the 2^31 leaves before it, and the root is the node of level
   // 32, index 0
   {
      TreeHash left;
      left.size = 16;
      left.bytes.fill(0x77);
      std::vector<char> pre{'\x01'};
      pre.insert(pre.end(), previous.begin(), previous.end());
      for (unsigned char byte : {32, 0, 0, 0, 0, 0, 0, 0})
         pre.push_back(static_cast<char>(byte));
      pre.insert(pre.end(), 16, '\x77');
      pre.insert(pre.end(), leaf.begin(), leaf.end());
      const auto full = sha256(pre.data(), pre.size());
      const auto top  = foldTransactionTreePath(previous, leaf, half, half + 1, {&left, 1});
      REQUIRE(top.has_value());
      CHECK(top->size == 16);
      CHECK(std::memcmp(top->bytes.data(), full.data(), 16) == 0);
   }
}
