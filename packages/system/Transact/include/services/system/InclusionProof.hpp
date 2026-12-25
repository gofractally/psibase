#pragma once

#include <psibase/TransactionTree.hpp>
#include <psibase/block.hpp>
#include <psibase/exactPssz.hpp>
#include <psio/psio.hpp>

#include <algorithm>
#include <cstdint>
#include <cstring>
#include <optional>
#include <span>
#include <utility>
#include <vector>

// The proof that a transaction is in a block (gofractally/psibase#3278):
// one record, the ONE function that makes it and the ONE function that
// checks it. RTransact hands it to the sender of a transaction in the
// reply to a push and in the answer to /tx_proof.
//
// WHAT IT PROVES: that the block with THIS ID holds the transaction, at
// this place, and what the transaction was billed (its subjective data).
// WHAT IT DOES NOT: that the block is the chain's. That stays the word of
// the node, or of whatever shows the block's id to be final.
//
// Nothing here calls the host: a native test makes and checks the same
// records (libraries/psibase/common/tests/inclusion_proof.cpp).
namespace SystemService
{
   struct InclusionProof
   {
      /// The place of the transaction's leaf in the block's tree, from 0
      std::uint32_t place = 0;
      /// The number of leaves of the block's tree
      std::uint32_t leaves = 0;
      /// The transaction's subjective data, the items as the block holds
      /// them: what it was billed
      std::vector<std::vector<char>> subjective;
      /// The other sides from the leaf up, one after the other: 32 bytes
      /// where the other side is a lone leaf, 16 where it is a node
      std::vector<char> siblings;
      /// The hash of the block's signatures section
      psibase::Checksum256 proofHash = {};
      /// The block's header, the bytes exactly as they are hashed to the
      /// block's id: a packed BlockHeader with `authCode` absent and every
      /// other member as the block has it (psibase::headerWithoutAuthCode).
      /// A reader unpacks it as a BlockHeader for `previous`, the block's
      /// number and `trxHash`; optional members move what lies after them,
      /// so nothing in it is read by a fixed place.
      std::vector<char> header;
      friend bool operator==(const InclusionProof&, const InclusionProof&) = default;
   };
   PSIO_REFLECT(InclusionProof, place, leaves, subjective, siblings, proofHash, header)

   /// The id of the block that `proof` shows the transaction `id` to be
   /// in, or nothing if it shows no such thing: the header is not a
   /// header, there is no such place, the path has not the bytes its
   /// place asks for, or what it folds to is not under the header's
   /// trxHash.
   ///
   /// The whole check: leaf = transactionLeaf(id, SHA-256(list(subjective)));
   /// fold with place, leaves, siblings and the header's `previous`;
   /// SHA-256(root ‖ proofHash) is the header's trxHash; the block's id is
   /// SHA-256(header) with the block's number, high byte first, over its
   /// first four bytes.
   inline std::optional<psibase::Checksum256> inclusionProofBlock(
       const psibase::Checksum256& id,
       const InclusionProof&       proof)
   {
      using namespace psibase;
      const std::span<const char> header{proof.header};
      // Exactly a packed header, and the one that is hashed: one with
      // the code of auth services is not
      if (!psio::validate_pssz<BlockHeader>(header).ok() || !isExactPssz<BlockHeader>(header))
         return std::nullopt;
      const auto read = psio::from_pssz<BlockHeader>(psio::trusted{header});
      if (read.authCode)
         return std::nullopt;
      const Checksum256& previous = read.previous;
      const Checksum256& trxHash  = read.trxHash;

      const auto path = splitTransactionTreePath(proof.place, proof.leaves, proof.siblings);
      if (!path)
         return std::nullopt;
      const auto leaf = transactionLeaf(id, subjectiveDataHash(proof.subjective));
      const auto root = foldTransactionTreePath(previous, leaf, proof.place, proof.leaves, *path);
      if (!root || trxHashOf(*root, proof.proofHash) != trxHash)
         return std::nullopt;

      auto blockId = sha256(header.data(), header.size());
      // (the number, high byte first, over the first four bytes)
      for (int i = 0; i < 4; ++i)
         blockId[i] = static_cast<std::uint8_t>(read.blockNum >> (24 - 8 * i));
      return blockId;
   }

   /// Whether `proof` shows the transaction `id` to be in the block
   /// `blockId`.
   inline bool checkInclusionProof(const psibase::Checksum256& id,
                                   const InclusionProof&       proof,
                                   const psibase::Checksum256& blockId)
   {
      const auto shown = inclusionProofBlock(id, proof);
      return shown && *shown == blockId;
   }

   /// The proof of the leaf at `place` of a block whose tree is `tree`.
   /// `header` is the block's header as it is hashed to the block's id.
   inline InclusionProof makeInclusionProof(const psibase::TransactionTreeLevels&  tree,
                                            std::uint32_t                         place,
                                            std::vector<std::vector<char>>        subjective,
                                            const psibase::Checksum256&           proofHash,
                                            std::vector<char>                     header)
   {
      InclusionProof proof{.place      = place,
                           .leaves     = tree.size(),
                           .subjective = std::move(subjective),
                           .proofHash  = proofHash,
                           .header     = std::move(header)};
      for (const auto& hash : tree.path(place))
         proof.siblings.insert(proof.siblings.end(), hash.bytes.begin(),
                               hash.bytes.begin() + hash.size);
      return proof;
   }

   /// Everything the proofs of ONE block are made from, built once from
   /// the block's parts: the tree's levels, the transactions' ids, their
   /// subjective data. The proof of each transaction is then read out of
   /// it and nothing more is hashed.
   ///
   /// Nothing here aborts: parts that are not what a block's parts are
   /// give nothing (`make`), and so does a block whose tree is not under
   /// its header's trxHash.
   class BlockProofs
   {
     public:
      /// `header`: the packed header as the block's row has it (with the
      /// code of auth services, if the block set one). `transactions` and
      /// `subjectiveData`: the packing of the block's two lists, which
      /// are kept as they are and never unpacked: a transaction or its
      /// subjective data is read where it lies. `failedEventsLeaf` and
      /// `deltaCommitsLeaf`: the leaves of the two sections, where the
      /// block has them (psibase/TransactionTree.hpp).
      ///
      /// A block of more than `maxTransactions` transactions gives
      /// nothing, and `tooMany`, where given, is set: what is kept for
      /// each transaction is what bounds the memory this takes (36 bytes
      /// for its id and place, 32 for its leaf, and less than 16 for the
      /// nodes above it).
      static std::optional<BlockProofs> make(
          std::span<const char>               header,
          const psibase::Checksum256&         proofHash,
          std::vector<char>                   transactions,
          std::vector<char>                   subjectiveData,
          std::optional<psibase::Checksum256> failedEventsLeaf,
          std::optional<psibase::Checksum256> deltaCommitsLeaf,
          std::uint32_t                       maxTransactions = 0xffff'ffffu,
          bool*                               tooMany         = nullptr)
      {
         using namespace psibase;
         if (tooMany)
            *tooMany = false;
         if (!psio::validate_pssz<BlockHeader>(header).ok() || !isExactPssz<BlockHeader>(header))
            return std::nullopt;
         if (!psio::validate_pssz<Transactions>(transactions).ok() ||
             !psio::validate_pssz<Subjective>(subjectiveData).ok())
            return std::nullopt;

         BlockProofs result;
         result.proofHash    = proofHash;
         result.header       = headerWithoutAuthCode(header);
         const auto read     = psio::from_pssz<BlockHeader>(psio::trusted{header});
         result.transactions = std::move(transactions);
         result.subjective   = std::move(subjectiveData);
         const auto all      = result.transactionsView();
         const auto count    = all.size();
         if (count != result.subjectiveView().size())
            return std::nullopt;
         if (count > maxTransactions)
         {
            if (tooMany)
               *tooMany = true;
            return std::nullopt;
         }

         std::vector<Checksum256> leaves;
         leaves.reserve(count + 2);
         result.places.reserve(count);
         for (std::size_t i = 0; i < count; ++i)
         {
            const auto trx = psio::bytes(all[i]);
            const auto id  = sha256(trx.data(), trx.size());
            result.places.emplace_back(id, static_cast<std::uint32_t>(i));
            leaves.push_back(transactionLeaf(
                id, subjectiveDataHash(result.subjectiveOf(static_cast<std::uint32_t>(i)))));
         }
         if (failedEventsLeaf)
            leaves.push_back(*failedEventsLeaf);
         if (deltaCommitsLeaf)
            leaves.push_back(*deltaCommitsLeaf);
         std::sort(result.places.begin(), result.places.end());

         result.tree.emplace(read.previous, std::move(leaves));
         // The service's own check, once for the block: the tree made
         // here is the one the header is over
         if (trxHashOf(result.tree->root(), proofHash) != read.trxHash)
            return std::nullopt;
         result.id = sha256(result.header.data(), result.header.size());
         for (int i = 0; i < 4; ++i)
            result.id[i] = static_cast<std::uint8_t>(read.blockNum >> (24 - 8 * i));
         return result;
      }

      /// The block's id: the hash of its header
      const psibase::Checksum256& blockId() const { return id; }

      /// The place of the transaction `id` in the block, if it is in it
      std::optional<std::uint32_t> placeOf(const psibase::Checksum256& id) const
      {
         auto pos = std::lower_bound(places.begin(), places.end(), std::pair{id, std::uint32_t{0}});
         if (pos == places.end() || pos->first != id)
            return std::nullopt;
         return pos->second;
      }

      /// The proof of the transaction at `place` (one of placeOf)
      InclusionProof proof(std::uint32_t place) const
      {
         return makeInclusionProof(*tree, place, subjectiveOf(place), proofHash, header);
      }

      /// Whether one of the top-level actions of the transaction at
      /// `place` was sent as `account`
      bool sentAs(std::uint32_t place, psibase::AccountNumber account) const
      {
         const std::span<const char> bytes = psio::bytes(transactionsView()[place]);
         if (!psio::validate_pssz<psibase::Transaction>(bytes).ok())
            return false;
         for (const auto& action : psio::pssz_view<psibase::Transaction>{bytes}.actions())
            if (action.sender().unpack() == account)
               return true;
         return false;
      }

     private:
      using Transactions = std::vector<psio::shared_pssz<psibase::Transaction>>;
      using Subjective   = std::vector<std::vector<std::vector<char>>>;
      BlockProofs()      = default;
      psio::pssz_view<Transactions> transactionsView() const
      {
         return psio::pssz_view<Transactions>{std::span<const char>{transactions}};
      }
      psio::pssz_view<Subjective> subjectiveView() const
      {
         return psio::pssz_view<Subjective>{std::span<const char>{subjective}};
      }
      // The subjective data of the transaction at `place`, unpacked
      std::vector<std::vector<char>> subjectiveOf(std::uint32_t place) const
      {
         return psio::from_pssz<std::vector<std::vector<char>>>(
             psio::trusted{psio::bytes(subjectiveView()[place])});
      }
      psibase::Checksum256                                         id        = {};
      psibase::Checksum256                                         proofHash = {};
      // As it is hashed
      std::vector<char>                                            header;
      // The packing of the block's two lists, as the block has them
      std::vector<char>                                            transactions;
      std::vector<char>                                            subjective;
      // (id, place), in the order of the ids
      std::vector<std::pair<psibase::Checksum256, std::uint32_t>>  places;
      std::optional<psibase::TransactionTreeLevels>                tree;
   };
}  // namespace SystemService
