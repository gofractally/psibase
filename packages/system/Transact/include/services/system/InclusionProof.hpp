#pragma once

#include <psibase/TransactionTree.hpp>
#include <psibase/block.hpp>
#include <psibase/check.hpp>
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
// WHO IT IS FOR: the sender of the transaction, about the sender's own
// transaction, and nobody else. The tree's inner nodes are 16 bytes
// (psibase::treeNodeBytes). A block's own producer could, with about 2^64
// hashes within its own unbroken turn of blocks, make one block id stand
// over two sets of transactions, and the only one fooled would be the
// sender. Nothing that pays or releases anything to a third party may
// rely on this proof: proofs for another party or another chain are the
// merkle service's events, whose hashes are 32 bytes.
//
// THE RECORD'S PACKING IS EXACT. The record will never gain a member (a
// later link, such as the producers' signatures, is another member of the
// reply, beside the proof), and it is declared so: its packing has no
// leading length and no room for one. Whoever is handed the bytes checks
// them with the form that takes the bytes, which refuses whatever is not
// exactly the record's packing; a record that was unpacked by other means
// has lost what that check looks at.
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
   PSIO_REFLECT(InclusionProof,
                definitionWillNotChange(),
                place,
                leaves,
                subjective,
                siblings,
                proofHash,
                header)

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
   /// `blockId`. THE CALLER NAMES THE BLOCK IT EXPECTS: a proof says which
   /// block it is of, and a record with one bit of its header changed is
   /// a proof of another block (one that does not exist), not a refused
   /// proof. Only the comparison with an id the caller already trusts
   /// makes it a proof of anything.
   inline bool checkInclusionProof(const psibase::Checksum256& id,
                                   const InclusionProof&       proof,
                                   const psibase::Checksum256& blockId)
   {
      const auto shown = inclusionProofBlock(id, proof);
      return shown && *shown == blockId;
   }

   /// The same of the record's PACKED bytes, as they are received and
   /// kept. Bytes that are not exactly the packing of a record are
   /// refused: offsets that are out of order or leave bytes between the
   /// parts, a list packed another way than the one way, the older form
   /// with a leading length. (A byte added after the record is one more
   /// byte of `header`, its last member, which is then not exactly a
   /// packed header.)
   ///
   /// For THIS record the exact check and psio's plain validation refuse
   /// the same bytes as far as could be found: of two million byte
   /// strings made from a record's packing (offsets moved, bytes put in
   /// and taken out), every one that validated was also exact. So no
   /// test fails if the exact check is dropped here. It stays because it
   /// is the rule. Where exactness bites is the header inside the
   /// record, which has places a reader could skip.
   inline std::optional<psibase::Checksum256> inclusionProofBlock(
       const psibase::Checksum256& id,
       std::span<const char>       packedProof)
   {
      if (!psibase::isExactPssz<InclusionProof>(packedProof))
         return std::nullopt;
      return inclusionProofBlock(
          id, psio::from_pssz<InclusionProof>(psio::trusted{packedProof}));
   }
   inline bool checkInclusionProof(const psibase::Checksum256& id,
                                   std::span<const char>       packedProof,
                                   const psibase::Checksum256& blockId)
   {
      const auto shown = inclusionProofBlock(id, packedProof);
      return shown && *shown == blockId;
   }

   /// The proof of the leaf at `place` of a block whose tree is `tree`.
   /// `header` is the block's header as it is hashed to the block's id.
   /// `place` is a place of the tree; one that is not stops the caller
   /// (a proof with no path would read as the proof of a block of one).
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
      const auto path = tree.path(place);
      psibase::check(path.has_value(), "no such place in the block's tree");
      for (const auto& hash : *path)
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
