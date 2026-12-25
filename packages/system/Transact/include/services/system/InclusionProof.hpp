#pragma once

#include <psibase/TransactionTree.hpp>
#include <psibase/block.hpp>
#include <psibase/exactPssz.hpp>
#include <psio/psio.hpp>

#include <cstdint>
#include <cstring>
#include <optional>
#include <span>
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
}  // namespace SystemService
