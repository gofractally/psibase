#pragma once

#include <algorithm>
#include <iterator>
#include <optional>
#include <ranges>
#include <span>
#include <variant>
#include <psibase/block.hpp>
#include <psibase/check.hpp>
#include <psibase/crypto.hpp>
#include <psibase/headerValidation.hpp>
#include <psibase/serviceEntry.hpp>
#include <psibase/testerApi.hpp>
#include <psio/shapes.hpp>
#include <psio/pssz.hpp>
#include <psio/pssz_view.hpp>
#include <vector>

namespace psibase
{
   struct ChainHandle
   {
      std::optional<std::vector<char>> kvGetRaw(psibase::DbId db, std::span<const char> key)
      {
         auto size = tester::raw::kvGet(id, db, key.data(), key.size());
         if (size == -1)
            return std::nullopt;
         return psibase::getResult(size);
      }

      template <typename V, typename K>
      std::optional<V> kvGet(psibase::DbId db, const K& key)
      {
         auto v = kvGetRaw(db, psio::encode(psio::key{}, key));
         if (!v)
            return std::nullopt;
         // A row of a database this program did not write: validate.
         return psio::from_pssz<V>(*v);
      }

      void kvPutRaw(psibase::DbId db, std::span<const char> key, std::span<const char> value)
      {
         tester::raw::kvPut(id, db, key.data(), key.size(), value.data(), value.size());
      }
      template <typename K, typename V>
         requires(!psio::is_optional<V>::value)
      void kvPut(DbId db, const K& key, const V& value)
      {
         kvPutRaw(db, psio::encode(psio::key{}, key), psio::to_pssz(value));
      }

      void kvRemoveRaw(psibase::DbId db, std::span<const char> key)
      {
         tester::raw::kvRemove(id, db, key.data(), key.size());
      }
      template <typename K>
      void kvRemove(DbId db, const K& key)
      {
         kvRemoveRaw(db, psio::encode(psio::key{}, key));
      }

      std::uint32_t id;
   };

   struct ScopedChain : ChainHandle
   {
      explicit ScopedChain(const DatabaseConfig& config = DatabaseConfig())
          : ScopedChain(tester::raw::createChain(config.hotBytes,
                                                 config.warmBytes,
                                                 config.coolBytes,
                                                 config.coldBytes))
      {
      }
      explicit ScopedChain(std::uint32_t id) : ChainHandle{id} {}
      ~ScopedChain() { tester::raw::destroyChain(id); }
      ChainHandle& base() { return *this; }
   };

   struct CommitMessage
   {
      static constexpr unsigned type = 39;
      Checksum256               block_id;
      AccountNumber             producer;
      Claim                     signer;
      // To save space, we're picking this apart and reconstituting it, while
      // assuming that the signature remains valid.
      PSIO_REFLECT(CommitMessage, definitionWillNotChange(), block_id, producer, signer)
   };

   Checksum256 makeSignatureHash(const CommitMessage& msg)
   {
      std::vector<char> result{static_cast<char>(CommitMessage::type)};
      psio::to_pssz(msg, result);
      return sha256(result.data(), result.size());
   }

   struct ProducerConfirm
   {
      AccountNumber     producer;
      std::vector<char> signature;
      friend bool       operator==(const ProducerConfirm&, const ProducerConfirm&) = default;
   };
   PSIO_REFLECT(ProducerConfirm, producer, signature)

   // As in psibase/bft.hpp
   struct AggregateConfirm
   {
      std::vector<std::uint8_t> signers;
      std::vector<char>         signature;
      PSIO_REFLECT(AggregateConfirm, signers, signature)
   };

   // As in psibase/bft.hpp. The two trailing members are the proof by one
   // aggregated signature (gofractally/psibase#2399); this validator reads
   // them and does not verify them yet.
   struct BlockConfirm
   {
      BlockNum                                    blockNum;
      std::vector<ProducerConfirm>                commits;
      std::optional<std::vector<ProducerConfirm>> nextCommits;
      std::optional<AggregateConfirm>             aggregate;
      std::optional<AggregateConfirm>             nextAggregate;
      PSIO_REFLECT(BlockConfirm, blockNum, commits, nextCommits, aggregate, nextAggregate)
   };

   inline std::size_t strongThreshold(const BftConsensus& c)
   {
      return c.producers.size() * 2 / 3 + 1;
   }

   inline std::size_t strongThreshold(const CftConsensus& c)
   {
      return c.producers.size() / 2 + 1;
   }

   inline std::size_t strongThreshold(const Consensus& consensus)
   {
      return std::visit([](const auto& c) { return strongThreshold(c); }, consensus.data);
   }

   struct LightValidator
   {
      explicit LightValidator(ChainHandle handle, const std::optional<psibase::StatusRow>& status)
      {
         if (status)
         {
            state                 = status->consensus;
            stateHash             = sha256(state);
            const auto& consensus = state.next ? state.next->consensus : status->consensus.current;
            check(!!status->head, "Missing head");
            current = status->head->header;
            psibase::copyServices(authServices.base(), handle, consensus.services,
                                  consensus.wasmConfig);
         }
      }
      // Writes the current set of auth services to prevAuthServices.
      // The caller is responsible for determining when it is needed,
      // i.e. out has a state in which joint consensus is active
      // and matches the current state of the validator.
      void writePrevAuthServices(ChainHandle out)
      {
         std::vector<char> key;
         std::vector<char> value;
         std::size_t       size;
         while ((size = tester::raw::kvGreaterEqual(authServices.id, DbId::native, key.data(),
                                                    key.size(), 0)) != -1)
         {
            value.resize(size);
            tester::raw::getResult(value.data(), value.size(), 0);
            key.resize(tester::raw::getKey(nullptr, 0));
            tester::raw::getKey(key.data(), key.size());
            out.kvPutRaw(DbId::prevAuthServices, key, value);
            key.push_back(0);
         }
      }
      // Requires up to three blocks for each consensus change:
      // - The block that starts joint consensus
      // - The block in joint consensus that is made irreversible
      // - The block that ends joint consensus
      //
      // Note that all these blocks are required, but they are
      // not necessarily distinct.
      //
      std::optional<ConsensusChangeRow> push(SignedBlock block)
      {
         auto& header = block.block.header;
         check(header.blockNum > current.blockNum, "Blocks must be added in order");
         if (header.newConsensus)
         {
            // doc/consensus/header-v2.md, L6 and L5
            check(!state.next, psibase::consensusChange::changePending);
            psibase::checkConsensusChange(state.current, *header.newConsensus);
            state.next = {*header.newConsensus, header.blockNum};
            stateHash  = sha256(state);
            if (header.authCode)
            {
               pendingCode = std::move(*header.authCode);
            }
         }
         check(stateHash == header.consensusState, "consensus state does not match");
         if (state.next)
         {
            pendingBlocks.push_back({header.blockNum, BlockInfo{header}.blockId});
         }
         if (state.next && header.commitNum >= state.next->blockNum)
         {
            auto start    = state.next->blockNum;
            auto commit   = verifyIrreversible(state, block);
            state.current = std::move(state.next->consensus);
            state.next.reset();
            stateHash = sha256(state);
            pendingBlocks.clear();
            return ConsensusChangeRow{start, commit, header.blockNum};
         }
         return {};
      }
      // Whether the consensus data of `block` passes the check the data
      // of the end of a change gets, while a change is pending: under
      // BFT, a BlockConfirm of one of the blocks of the change by the
      // producers before and the producers after. Changes nothing of
      // the validator and ends nothing: the producers after are verified
      // on a copy of the verify services (verifying them loads their
      // services), and what does not hold is `false` here where
      // verifyIrreversible ends the program. The twin of data_holds in
      // rust/node/psinode/src/load_snapshot.rs.
      bool dataHolds(const SignedBlock& block)
      {
         const auto* consensus = std::get_if<BftConsensus>(&state.current.data);
         if (!consensus || !state.next || !block.auxConsensusData)
            return false;
         const std::span<const char> aux{*block.auxConsensusData};
         if (!psibase::isExactPssz<BlockConfirm>(aux))
            return false;
         const auto         confirms = psibase::exactPssz<BlockConfirm>(aux);
         // (the range a block's data is held to as it arrives)
         if (!(confirms.blockNum >= block.block.header.commitNum &&
               confirms.blockNum <= block.block.header.blockNum))
            return false;
         const Checksum256* blockId  = nullptr;
         for (const auto& pending : pendingBlocks)
         {
            if (pending.blockNum == confirms.blockNum)
            {
               blockId = &pending.blockId;
               break;
            }
         }
         if (!blockId)
            return false;
         auto holds = [&](std::uint32_t                       services,
                          const std::vector<Producer>&        producers,
                          const std::vector<ProducerConfirm>& commits, std::size_t threshold)
         {
            if (commits.size() < threshold)
               return false;
            AccountNumber prevAccount{};
            for (const auto& msg : commits)
            {
               if (!(prevAccount < msg.producer))
                  return false;
               const auto key = std::ranges::find(producers, msg.producer, &Producer::name);
               if (key == producers.end())
                  return false;
               auto hash = makeSignatureHash(CommitMessage{*blockId, msg.producer, key->auth});
               if (!signatureHolds(services, hash, key->auth, msg.signature))
                  return false;
               prevAccount = msg.producer;
            }
            return true;
         };
         if (!holds(authServices.id, consensus->producers, confirms.commits,
                    strongThreshold(*consensus)))
            return false;
         const auto& next = state.next->consensus;
         if (!confirms.nextCommits ||
             !canUpdateServices(state.current.services, next.services, pendingCode))
            return false;
         // The producers after are verified by the verify services of the
         // consensus after, as updateVerifyState would leave them, on a
         // chain of their own: the code the validator's services have,
         // and the code the header that announced the change came with.
         // (Not a clone of the validator's chain: a clone starts from
         // what a chain last committed, and these rows never were.)
         ScopedChain after;
         {
            const auto code = psibase::makeCodeIndex(pendingCode);
            for (const auto& key : psibase::getCodeKeys(next.services))
            {
               if (auto row = authServices.kvGet<CodeByHashRow>(CodeByHashRow::db, key))
               {
                  after.kvPut(CodeByHashRow::db, key, *row);
               }
               else if (auto pos = code.find(key); pos != code.end())
               {
                  const auto& [prefix, index, codeHash, vmType, vmVersion] = key;
                  // (a header states no size: it is read from the
                  // stream, by the tester's decoder; code that is no
                  // stream is a header that does not hold)
                  const auto size = psibase::inflatedSizeOfHeaderCodeOrNone(pos->second->code);
                  if (!size)
                     return false;
                  after.kvPut(CodeByHashRow::db, key,
                              CodeByHashRow{.codeHash     = codeHash,
                                            .vmType       = vmType,
                                            .vmVersion    = vmVersion,
                                            .inflatedSize = *size,
                                            .code         = pos->second->code});
               }
               else
               {
                  return false;
               }
            }
            psibase::writeCode(after.base(), next.services);
            psibase::writeWasmConfig(after.base(), next.wasmConfig);
         }
         const auto& producers =
             std::visit([](const auto& c) -> const auto& { return c.producers; }, next.data);
         return holds(after.id, producers, *confirms.nextCommits, strongThreshold(next));
      }
      // Whether updateServices would go through (it ends the program
      // where the code a header came with is not the code of the
      // services it announces, or is not one stream of at most the
      // limit)
      static bool canUpdateServices(const std::vector<BlockHeaderAuthAccount>& oldServices,
                                    const std::vector<BlockHeaderAuthAccount>& newServices,
                                    const std::vector<BlockHeaderCode>&        authCode)
      {
         auto               prevKeys = psibase::getCodeKeys(oldServices);
         auto               nextKeys = psibase::getCodeKeys(newServices);
         decltype(prevKeys) added;
         std::ranges::set_difference(nextKeys, prevKeys, std::back_inserter(added));
         auto code = psibase::makeCodeIndex(authCode);
         if (!std::ranges::includes(nextKeys,
                                    code | std::views::transform([](auto& arg) -> auto&
                                                                 { return arg.first; })))
            return false;
         return std::ranges::all_of(
             added,
             [&](const auto& key)
             {
                auto pos = code.find(key);
                return pos != code.end() &&
                       psibase::inflatedSizeOfHeaderCodeOrNone(pos->second->code).has_value();
             });
      }
      // verifySignature that says no where that ends the program
      static bool signatureHolds(std::uint32_t            services,
                                 const Checksum256&       hash,
                                 const Claim&             claim,
                                 const std::vector<char>& signature)
      {
         if (claim.service == psibase::AccountNumber{})
            return signature.empty();
         psibase::VerifyArgs args{hash, claim, signature};
         psibase::Action     act{.service = claim.service,
                                 .method  = MethodNumber{"verifySys"},
                                 .rawData = psio::to_pssz(args)};
         auto trace = tester::runAction(services, RunMode::verify, false, act);
         return !(trace.error && !trace.error->empty());
      }
      static const Claim& getProducerKey(const std::vector<Producer>& producers, AccountNumber prod)
      {
         if (producers.empty())
         {
            static const Claim empty;
            return empty;
         }
         for (const auto& producer : producers)
         {
            if (prod == producer.name)
               return producer.auth;
         }
         abortMessage(prod.str() + " is not an active producer");
      }
      BlockNum verifyIrreversible(const CftConsensus& consensus,
                                  const JointConsensus&,
                                  const SignedBlock& block)
      {
         BlockSignatureInfo    info{BlockInfo{block.block.header}};
         std::span<const char> buf{info};
         verifySignature(sha256(buf.data(), buf.size()),
                         getProducerKey(consensus.producers, block.block.header.producer),
                         block.signature);
         updateVerifyState();
         return block.block.header.commitNum;
      }
      BlockNum verifyIrreversible(const BftConsensus&   consensus,
                                  const JointConsensus& jointConsensus,
                                  const SignedBlock&    block)
      {
         check(!!block.auxConsensusData, "BFT requires auxConsensusData to prove irreversibility");
         // (exactly a packed BlockConfirm: L3 of
         // doc/consensus/header-v2.md)
         auto confirms =
             psibase::exactPssz<BlockConfirm>(std::span<const char>{*block.auxConsensusData});
         // (the range a block's data is held to as it arrives: the node's
         // validate_aux_consensus_data)
         check(confirms.blockNum >= block.block.header.commitNum &&
                   confirms.blockNum <= block.block.header.blockNum,
               "blockNum out of range");
         auto blockId  = getBlockId(confirms.blockNum);

         check(confirms.commits.size() >= strongThreshold(consensus), "Not enough confirmations");
         // verify old producers
         AccountNumber prevAccount{};
         for (const auto& msg : confirms.commits)
         {
            check(prevAccount < msg.producer, "Confirmations must be ordered by producer");
            auto key  = getProducerKey(consensus.producers, msg.producer);
            auto hash = makeSignatureHash(CommitMessage{blockId, msg.producer, key});
            verifySignature(hash, key, msg.signature);
            prevAccount = msg.producer;
         }
         updateVerifyState();
         // verify new producers
         if (jointConsensus.next)
         {
            check(!!confirms.nextCommits, "Missing commits");
            auto& producers = std::visit([](auto& c) -> auto& { return c.producers; },
                                         jointConsensus.next->consensus.data);
            check(confirms.nextCommits->size() >= strongThreshold(jointConsensus.next->consensus),
                  "Not enough confirmations");
            AccountNumber prevAccount{};
            for (const auto& msg : *confirms.nextCommits)
            {
               check(prevAccount < msg.producer, "Confirmations must be ordered by producer");
               auto key  = getProducerKey(producers, msg.producer);
               auto hash = makeSignatureHash(CommitMessage{blockId, msg.producer, key});
               verifySignature(hash, key, msg.signature);
               prevAccount = msg.producer;
            }
         }
         return confirms.blockNum;
      }
      BlockNum verifyIrreversible(const JointConsensus& consensus, const SignedBlock& block)
      {
         return std::visit([&](const auto& c) { return verifyIrreversible(c, consensus, block); },
                           consensus.current.data);
      }
      void updateVerifyState()
      {
         updateServices(authServices.base(), state.current.services, state.current.wasmConfig,
                        state.next->consensus.services, state.next->consensus.wasmConfig,
                        pendingCode);
         pendingCode.clear();
      }
      Checksum256 getBlockId(BlockNum num)
      {
         for (const auto& block : pendingBlocks)
         {
            if (block.blockNum == num)
               return block.blockId;
         }
         abortMessage("Block " + std::to_string(num) + " not known");
      }
      void verifySignature(const Checksum256&       hash,
                           const Claim&             claim,
                           const std::vector<char>& signature)
      {
         // A claim that names no service has exactly the empty proof
         // (L4 of doc/consensus/header-v2.md)
         if (claim.service == psibase::AccountNumber{})
         {
            psibase::check(signature.empty(), psibase::noServiceProof);
            return;
         }
         psibase::VerifyArgs args{hash, claim, signature};
         psibase::Action     act{.service = claim.service,
                                 .method  = MethodNumber{"verifySys"},
                                 .rawData = psio::to_pssz(args)};
         auto trace = tester::runAction(authServices.id, RunMode::verify, false, act);

         if (trace.error && !trace.error->empty())
         {
            abortMessage("Signature verification failed: " + *trace.error);
         }
      }

      struct PendingBlock
      {
         BlockNum    blockNum;
         Checksum256 blockId;
      };
      JointConsensus               state;
      std::vector<BlockHeaderCode> pendingCode;
      Checksum256                  stateHash;
      BlockHeader                  current;
      std::vector<PendingBlock>    pendingBlocks;
      ScopedChain                  authServices;
   };
}  // namespace psibase
