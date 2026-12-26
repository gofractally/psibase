#include <psibase/TransactionTree.hpp>

#include <bit>

namespace psibase
{
   namespace
   {
      void feed32(Sha256Stream& hash, std::uint32_t value)
      {
         const char bytes[4] = {static_cast<char>(value), static_cast<char>(value >> 8),
                                static_cast<char>(value >> 16), static_cast<char>(value >> 24)};
         hash.update(bytes);
      }

      void feed(Sha256Stream& hash, std::span<const unsigned char> bytes)
      {
         hash.update({reinterpret_cast<const char*>(bytes.data()), bytes.size()});
      }

      Sha256Stream sectionLeafOfPieces(char kind)
      {
         Sha256Stream hash;
         hash.update({&kind, 1});
         return hash;
      }

      Checksum256 sectionLeaf(char kind, std::span<const char> section)
      {
         auto hash = sectionLeafOfPieces(kind);
         hash.update(section);
         return hash.digest();
      }

      // first / 2^level, for a level up to 32: the node at the top of a
      // tree of more than 2^31 leaves is of level 32, and a 32-bit number
      // is not shifted by 32 (the split itself, 2^(level - 1), and
      // first + split stay inside 32 bits: both are at most the number
      // of leaves)
      std::uint32_t indexAt(std::uint32_t first, std::uint32_t level)
      {
         return static_cast<std::uint32_t>(std::uint64_t{first} >> level);
      }

      // The largest power of two smaller than n (n > 1), as its exponent
      std::uint32_t splitOf(std::uint32_t n)
      {
         return static_cast<std::uint32_t>(std::bit_width(n - 1)) - 1;
      }

      // The length a tree over `leaves` leaves has: a leaf's or a node's
      std::uint8_t lengthOf(std::uint32_t leaves)
      {
         return leaves == 1 ? treeLeafBytes : treeNodeBytes;
      }

      TreeHash treeOver(const Checksum256&           previous,
                        std::span<const Checksum256> leaves,
                        std::uint32_t                a,
                        std::uint32_t                b)
      {
         if (b - a == 1)
            return leaves[a];
         const auto log = splitOf(b - a);
         const auto k   = std::uint32_t{1} << log;
         return treeNode(previous, log + 1, indexAt(a, log + 1), treeOver(previous, leaves, a, a + k),
                         treeOver(previous, leaves, a + k, b));
      }
   }  // namespace

   Checksum256 subjectiveDataHash(const std::vector<std::vector<char>>& subjectiveData)
   {
      Sha256Stream hash;
      feed32(hash, static_cast<std::uint32_t>(subjectiveData.size()));
      for (const auto& item : subjectiveData)
      {
         feed32(hash, static_cast<std::uint32_t>(item.size()));
         hash.update(item);
      }
      return hash.digest();
   }

   Checksum256 transactionLeaf(const Checksum256& transactionId,
                               const Checksum256& subjectiveDataHash)
   {
      Sha256Stream hash;
      const char   kind = 0x00;
      hash.update({&kind, 1});
      feed(hash, transactionId);
      feed(hash, subjectiveDataHash);
      return hash.digest();
   }

   Checksum256 failedEventsLeaf(std::span<const char> record)
   {
      return sectionLeaf(0x02, record);
   }

   Checksum256 deltaCommitsLeaf(std::span<const char> packed)
   {
      return sectionLeaf(0x03, packed);
   }

   Sha256Stream failedEventsLeafOfPieces()
   {
      return sectionLeafOfPieces(0x02);
   }

   Sha256Stream deltaCommitsLeafOfPieces()
   {
      return sectionLeafOfPieces(0x03);
   }

   TreeHash treeNode(const Checksum256& previous,
                     std::uint32_t      level,
                     std::uint32_t      index,
                     const TreeHash&    left,
                     const TreeHash&    right)
   {
      Sha256Stream hash;
      const char   kind = 0x01;
      hash.update({&kind, 1});
      feed(hash, previous);
      feed32(hash, level);
      feed32(hash, index);
      feed(hash, left.span());
      feed(hash, right.span());
      const auto full = hash.digest();
      TreeHash   result;
      result.size = treeNodeBytes;
      std::memcpy(result.bytes.data(), full.data(), treeNodeBytes);
      return result;
   }

   void TransactionTree::push(const Checksum256& leaf)
   {
      parts.push_back({leaf, 0, count});
      ++count;
      // Two trees of one size, side by side, are the two sides of a node
      while (parts.size() >= 2 && parts[parts.size() - 2].level == parts.back().level)
      {
         const auto right = parts.back();
         parts.pop_back();
         auto& left = parts.back();
         left.hash  = treeNode(previous, left.level + 1, indexAt(left.first, left.level + 1), left.hash,
                               right.hash);
         left.level += 1;
      }
   }

   TreeHash TransactionTree::root() const
   {
      if (parts.empty())
         return {};
      // The parts are whole trees, each smaller than the one before it:
      // the last is the right side of a node whose left is the part
      // before, and so on up to the first.
      TreeHash top = parts.back().hash;
      for (std::size_t i = parts.size() - 1; i-- > 0;)
      {
         const auto& left = parts[i];
         top = treeNode(previous, left.level + 1, indexAt(left.first, left.level + 1), left.hash, top);
      }
      return top;
   }

   TransactionTreeLevels::TransactionTreeLevels(const Checksum256&       previous,
                                                std::vector<Checksum256> theLeaves)
       : leaves(std::move(theLeaves)), count(static_cast<std::uint32_t>(leaves.size()))
   {
      if (count == 0)
         return;
      for (std::uint32_t level = 1; indexAt(count, level) != 0; ++level)
      {
         std::vector<Node> row;
         row.reserve(indexAt(count, level));
         for (std::uint32_t j = 0; j < indexAt(count, level); ++j)
         {
            const auto node =
                treeNode(previous, level, j, whole(level - 1, 2 * j), whole(level - 1, 2 * j + 1));
            Node kept;
            std::memcpy(kept.data(), node.bytes.data(), kept.size());
            row.push_back(kept);
         }
         nodes.push_back(std::move(row));
      }
      // The trees that are not whole: [first, count) for each place the
      // top's right side, and its right side, and so on, begins at. From
      // the bottom up, so that each finds its right side made.
      std::vector<std::uint32_t> firsts;
      for (std::uint32_t a = 0; !std::has_single_bit(count - a);)
      {
         firsts.push_back(a);
         a += std::uint32_t{1} << splitOf(count - a);
      }
      ragged.resize(firsts.size());
      for (std::size_t i = firsts.size(); i-- > 0;)
      {
         const auto a   = firsts[i];
         const auto log = splitOf(count - a);
         const auto k   = std::uint32_t{1} << log;
         ragged[i]      = {a, treeNode(previous, log + 1, indexAt(a, log + 1), over(a, a + k),
                                       over(a + k, count))};
      }
   }

   TreeHash TransactionTreeLevels::whole(std::uint32_t level, std::uint32_t j) const
   {
      if (level == 0)
         return leaves[j];
      TreeHash    result;
      const auto& node = nodes[level - 1][j];
      result.size      = static_cast<std::uint8_t>(node.size());
      std::memcpy(result.bytes.data(), node.data(), node.size());
      return result;
   }

   TreeHash TransactionTreeLevels::over(std::uint32_t a, std::uint32_t b) const
   {
      if (std::has_single_bit(b - a))
      {
         const auto log = static_cast<std::uint32_t>(std::bit_width(b - a)) - 1;
         return whole(log, a >> log);
      }
      for (const auto& tree : ragged)
         if (tree.first == a)
            return tree.hash;
      return {};
   }

   TreeHash TransactionTreeLevels::root() const
   {
      return count == 0 ? TreeHash{} : over(0, count);
   }

   std::optional<std::vector<TreeHash>> TransactionTreeLevels::path(std::uint32_t place) const
   {
      std::vector<TreeHash> path;
      if (place >= count)
         return std::nullopt;
      std::uint32_t a = 0, b = count;
      while (b - a > 1)
      {
         const auto k = std::uint32_t{1} << splitOf(b - a);
         if (place < a + k)
         {
            path.push_back(over(a + k, b));
            b = a + k;
         }
         else
         {
            path.push_back(over(a, a + k));
            a += k;
         }
      }
      return std::vector<TreeHash>{path.rbegin(), path.rend()};
   }

   Checksum256 trxHashOf(const TreeHash& executionRoot, const Checksum256& proofHash)
   {
      Sha256Stream hash;
      feed(hash, executionRoot.span());
      feed(hash, proofHash);
      return hash.digest();
   }

   std::optional<std::vector<TreeHash>> transactionTreePath(const Checksum256&           previous,
                                                            std::span<const Checksum256> leaves,
                                                            std::uint32_t                place)
   {
      std::vector<TreeHash> path;
      std::uint32_t         a = 0, b = static_cast<std::uint32_t>(leaves.size());
      if (place >= b)
         return std::nullopt;
      // From the top down; the path is from the leaf up
      while (b - a > 1)
      {
         const auto k = std::uint32_t{1} << splitOf(b - a);
         if (place < a + k)
         {
            path.push_back(treeOver(previous, leaves, a + k, b));
            b = a + k;
         }
         else
         {
            path.push_back(treeOver(previous, leaves, a, a + k));
            a += k;
         }
      }
      return std::vector<TreeHash>{path.rbegin(), path.rend()};
   }

   namespace
   {
      // A node over a leaf: where it is, and on which side of it the
      // leaf lies
      struct Step
      {
         std::uint32_t level;
         std::uint32_t index;
         bool          left;   // the leaf is under the node's left
         std::uint8_t  other;  // the length of the other side
      };

      // The nodes over the leaf at `place` of `numberOfLeaves` leaves, from
      // the top down
      std::optional<std::vector<Step>> stepsTo(std::uint32_t place, std::uint32_t numberOfLeaves)
      {
         if (place >= numberOfLeaves)
            return std::nullopt;
         std::vector<Step> steps;
         std::uint32_t     a = 0, b = numberOfLeaves;
         while (b - a > 1)
         {
            const auto log  = splitOf(b - a);
            const auto k    = std::uint32_t{1} << log;
            const bool left = place < a + k;
            steps.push_back(
                {log + 1, indexAt(a, log + 1), left, left ? lengthOf(b - (a + k)) : lengthOf(k)});
            if (left)
               b = a + k;
            else
               a += k;
         }
         return steps;
      }
   }  // namespace

   std::optional<std::vector<std::uint8_t>> transactionTreePathLengths(std::uint32_t place,
                                                                       std::uint32_t numberOfLeaves)
   {
      const auto steps = stepsTo(place, numberOfLeaves);
      if (!steps)
         return std::nullopt;
      std::vector<std::uint8_t> lengths;
      for (auto step = steps->rbegin(); step != steps->rend(); ++step)
         lengths.push_back(step->other);
      return lengths;
   }

   std::optional<std::vector<TreeHash>> splitTransactionTreePath(std::uint32_t         place,
                                                                 std::uint32_t         numberOfLeaves,
                                                                 std::span<const char> bytes)
   {
      const auto lengths = transactionTreePathLengths(place, numberOfLeaves);
      if (!lengths)
         return std::nullopt;
      std::vector<TreeHash> path;
      std::size_t           pos = 0;
      for (const auto length : *lengths)
      {
         if (bytes.size() - pos < length)
            return std::nullopt;
         TreeHash hash;
         hash.size = length;
         std::memcpy(hash.bytes.data(), bytes.data() + pos, length);
         path.push_back(hash);
         pos += length;
      }
      if (pos != bytes.size())
         return std::nullopt;
      return path;
   }

   std::optional<TreeHash> foldTransactionTreePath(const Checksum256&        previous,
                                                   const Checksum256&        leaf,
                                                   std::uint32_t             place,
                                                   std::uint32_t             numberOfLeaves,
                                                   std::span<const TreeHash> path)
   {
      const auto steps = stepsTo(place, numberOfLeaves);
      if (!steps || path.size() != steps->size())
         return std::nullopt;
      TreeHash top = leaf;
      for (std::size_t i = 0; i < path.size(); ++i)
      {
         const auto& step = (*steps)[steps->size() - 1 - i];
         if (path[i].size != step.other)
            return std::nullopt;
         top = step.left ? treeNode(previous, step.level, step.index, top, path[i])
                         : treeNode(previous, step.level, step.index, path[i], top);
      }
      return top;
   }
}  // namespace psibase
