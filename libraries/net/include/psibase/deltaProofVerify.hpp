#pragma once

// The check a node that joins makes of a DeltaSetProof
// (doc/consensus/delta-set-attestation.md, section 5, steps 1 and 2),
// with nothing but the id of the chain's first block: it then knows the
// id of a block and the delta set its header names. The twin of verify in
// rust/node/psinode/src/delta_proof.rs. What a node gives is in
// psibase/deltaProof.hpp.
//
// | Step | verifyDeltaProof |
// |---|---|
// | 1. The headers that change the producers | The first is block 2 and
// |   has the id the operator gave. Each is pushed through the light
// |   validator a snapshot's headers go through
// |   (ForkDb::push_light_header, with the light check of the producers'
// |   consensus): a change is accepted by the signatures of the producers
// |   before it |
// | 2. The header with `deltaSet` and its proof | The headers from the
// |   revealing block to the proven one link by `previous`, each has the
// |   `consensusState` of the producers of step 1 with no change pending
// |   (so no change was left out, and none is under way), and the last is
// |   proven: under BFT by a BlockConfirm of it with commits of two
// |   thirds, under CFT by its producer's signature with `commitNum` at or
// |   after the revealing block |
// | 3. The set's block | Not here: state_delta::Join takes only the set of
// |   that checkpoint and that id (JoinOptions::attested) |
//
// A proof that is refused throws std::runtime_error with the Rust node's
// text.

#include <psibase/SystemContext.hpp>
#include <psibase/bft.hpp>
#include <psibase/cft.hpp>
#include <psibase/deltaProof.hpp>
#include <psibase/exactPssz.hpp>
#include <psibase/log.hpp>

#include <stdexcept>
#include <string>

namespace psibase::net
{
   // The light check of a header that ends a change of the producers, of
   // whichever consensus the producers before it have, on a chain alone:
   // what a node's consensus does (light_verify of
   // basic_bft_consensus<basic_cft_consensus<...>>) for code that has no
   // node. The twin of light_verify in rust/node/psinode/src/snapshot.rs.
   template <typename Chain>
   struct LightVerifier
   {
      Chain&   chain;
      BlockNum light_verify(const LightHeaderState&               state,
                            const BlockInfo&                      info,
                            const psio::shared_pssz<SignedBlock>& block)
      {
         switch (state.producers->algorithm)
         {
            case ConsensusAlgorithm::cft:
               return cftLightVerify(chain, state, info, block);
            case ConsensusAlgorithm::bft:
               return bftLightVerify(chain, state, info, block);
         }
         throw std::runtime_error("light verify: Unknown consensus algorithm");
      }
   };

   // Checks `proof` from the chain's first block, whose id is `genesis`.
   // `chain`: a fork database on a database with no state (the headers
   // are given to its light validator, which writes them nowhere a node
   // reads its state from).
   template <typename Chain>
   delta_proof::Attested verifyDeltaProof(Chain&               chain,
                                          const Checksum256&   genesis,
                                          const DeltaSetProof& proof)
   {
      auto refuse = [](const std::string& text) { throw std::runtime_error(text); };
      auto state  = chain.light_validate();
      if (state.prevBlockNum != 1)
         refuse("the database has a state: the headers are checked from the chain's first block");
      LightVerifier<Chain> consensus{chain};
      // Step 1.
      BlockNum previous = 1;
      for (std::size_t i = 0; i < proof.changes.size(); ++i)
      {
         const auto& bytes = proof.changes[i];
         BlockNum    num   = 0;
         Checksum256 id{};
         try
         {
            // (bytes that are exactly a block's packing, and the id of
            // the header's bytes as the proof has them: P of
            // doc/consensus/header-v2.md)
            if (!isExactPssz<SignedBlock>(std::span<const char>{bytes}))
               exactPssz<SignedBlock>(std::span<const char>{bytes});
            const auto header = packedSignedBlockHeaderBytes(bytes);
            id                = packedHeaderBlockId(header);
            num               = BlockInfo::fromPacked(header).header.blockNum;
         }
         catch (std::exception& e)
         {
            refuse("header " + std::to_string(i) + " of the proof: " + e.what());
         }
         if (i == 0 && (num != 2 || id != genesis))
            refuse("the proof begins at block " + std::to_string(num) + " " +
                   loggers::to_string(id) + ", not at the chain's first block " +
                   loggers::to_string(genesis));
         if (num <= previous)
            refuse("the headers of the proof are out of order at block " + std::to_string(num));
         previous = num;
         try
         {
            chain.push_light_header(state, psio::shared_pssz<SignedBlock>{bytes}, consensus);
         }
         catch (std::exception& e)
         {
            refuse("the header of block " + std::to_string(num) + ": " + e.what());
         }
      }
      if (proof.changes.empty())
         refuse("the proof has no header of the chain's first block");
      state.maybeAdvance();
      if (state.nextProducers || state.state.next)
         refuse("the headers of the proof end inside a change of the producers");
      // Step 2.
      const auto& record = proof.reveal;
      if (record.headers.empty() ||
          record.headers.size() > std::size_t{ProducerChangeRecord::maxFinalityDistance} + 1)
         refuse("the proof has no headers from its revealing block, or too many");
      std::vector<BlockInfo> headers;
      for (const auto& bytes : record.headers)
      {
         auto info = ForkDb::readLightHeader(bytes);
         if (headers.empty())
         {
            if (info.header.blockNum != record.reveal || record.reveal <= state.prevBlockNum)
               refuse("the revealing block " + std::to_string(record.reveal) +
                      " is not after the last change of the producers (block " +
                      std::to_string(state.prevBlockNum) + ")");
            // (the revealing block, if it is the next block after the
            // last header of a change, builds on that header)
            state.checkLink(info.header.blockNum, info.header.previous);
            const DeltaSetRef named{.through = record.through, .id = record.id};
            if (info.header.deltaSet != std::optional{named})
               refuse("the header of block " + std::to_string(record.reveal) +
                      " does not name the delta set the proof is for");
         }
         else
         {
            const auto& before = headers.back();
            if (info.header.blockNum != before.header.blockNum + 1 ||
                info.header.previous != before.blockId)
               refuse("the header of block " + std::to_string(info.header.blockNum) +
                      " does not build on the one before it");
         }
         if (info.header.consensusState != state.stateHash)
            refuse("the header of block " + std::to_string(info.header.blockNum) +
                   " is not under the producers the proof's headers lead to: a change of the "
                   "producers is missing or under way");
         headers.push_back(std::move(info));
      }
      const auto& first = headers.front();
      const auto& last  = headers.back();
      if (!state.producers->authState)
         refuse("Auth services not loaded");
      const auto revision  = state.producers->authState->revision;
      const auto algorithm = state.producers->algorithm;
      if (algorithm == ConsensusAlgorithm::bft &&
          record.proofKind == DeltaRevealRecord::blockConfirm)
      {
         BlockConfirm confirm;
         try
         {
            confirm = exactPssz<BlockConfirm>(std::span<const char>{record.proof});
         }
         catch (std::exception& e)
         {
            refuse(std::string("BlockConfirm: ") + e.what());
         }
         if (confirm.blockNum != last.header.blockNum)
            refuse("the BlockConfirm of the proof is of another block");
         try
         {
            verifyMsigOn<CommitMessage>(chain, revision, last.blockId, confirm.commits,
                                        *state.producers);
         }
         catch (std::exception& e)
         {
            refuse("the BlockConfirm of block " + std::to_string(last.header.blockNum) + ": " +
                   e.what());
         }
      }
      else if (algorithm == ConsensusAlgorithm::cft &&
               record.proofKind == DeltaRevealRecord::endSignature)
      {
         if (last.header.commitNum < record.reveal)
            refuse("block " + std::to_string(last.header.blockNum) +
                   " does not commit the revealing block " + std::to_string(record.reveal));
         const auto claim = state.producers->getClaim(last.header.producer);
         if (!claim)
            refuse(last.header.producer.str() + " is not a producer at block " +
                   std::to_string(last.header.blockNum));
         try
         {
            chain.verify(revision, BlockSignatureInfo(last), *claim, record.proof);
         }
         catch (std::exception& e)
         {
            refuse("the signature of block " + std::to_string(last.header.blockNum) + ": " +
                   e.what());
         }
      }
      else
         refuse("the proof is not of the kind the producers' consensus gives");
      // The proof holds: the node's own rows that its headers gave (the
      // changes of the producers, the consensus data of their blocks) are
      // written now, and not before.
      chain.writePendingOwnRows(state.records);
      return delta_proof::Attested{
          .reveal   = record.reveal,
          .revealId = first.blockId,
          .set      = DeltaSetRef{.through = record.through, .id = record.id},
          .proven   = last.header.blockNum,
          .changes  = state.records.changes.size(),
      };
   }

   // The check as a node that joins makes it before it has started
   // (http::DeltaSync::verifyProof): on a fork database of its own over
   // `empty`, a database with no state that nothing else uses meanwhile.
   // The verify services of the producers run in it; no state is
   // written. What rust/node/psinode/src/delta_join.rs does in `attested`
   // and `unfinished` around its call of verify.
   inline delta_proof::Attested verifyDeltaProofOn(SharedDatabase       empty,
                                                   const Checksum256&   genesis,
                                                   const DeltaSetProof& proof)
   {
      SharedState shared{std::move(empty), WasmCache{16}};
      auto        system = shared.getSystemContext();
      ForkDb      chain{system.get()};
      return verifyDeltaProof(chain, genesis, proof);
   }
}  // namespace psibase::net
