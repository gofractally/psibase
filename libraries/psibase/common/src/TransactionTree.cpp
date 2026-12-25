#include <psibase/TransactionTree.hpp>

namespace psibase
{
   Checksum256 subjectiveDataHash(const std::vector<std::vector<char>>&)
   {
      return {};
   }
   Checksum256 transactionLeaf(const Checksum256&, const Checksum256&)
   {
      return {};
   }
   Checksum256 failedEventsLeaf(std::span<const char>)
   {
      return {};
   }
   Checksum256 deltaCommitsLeaf(std::span<const char>)
   {
      return {};
   }
   TreeHash treeNode(const Checksum256&, std::uint32_t, std::uint32_t, const TreeHash&, const TreeHash&)
   {
      return {};
   }
   void TransactionTree::push(const Checksum256&)
   {
      ++count;
   }
   TreeHash TransactionTree::root() const
   {
      return {};
   }
   Checksum256 trxHashOf(const TreeHash&, const Checksum256&)
   {
      return {};
   }
   std::vector<TreeHash> transactionTreePath(const Checksum256&, std::span<const Checksum256>, std::uint32_t)
   {
      return {};
   }
   std::optional<TreeHash> foldTransactionTreePath(const Checksum256&,
                                                   const Checksum256&,
                                                   std::uint32_t,
                                                   std::uint32_t,
                                                   std::span<const TreeHash>)
   {
      return std::nullopt;
   }
}  // namespace psibase
