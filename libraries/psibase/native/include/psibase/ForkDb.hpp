#pragma once

#include <psibase/chainLimits.hpp>

#include <algorithm>
#include <boost/container/flat_map.hpp>
#include <boost/log/attributes/constant.hpp>
#include <iostream>
#include <psibase/UiEvents.hpp>
#include <psibase/finally.hpp>
#include <psibase/BlockContext.hpp>
#include <psibase/HealthCounters.hpp>
#include <psibase/IndexThreads.hpp>
#include <psibase/KvMerkle.hpp>
#include <psibase/Prover.hpp>
#include <psibase/Socket.hpp>
#include <psibase/UsageMeter.hpp>
#include <psibase/VerifyProver.hpp>
#include <psibase/block.hpp>
#include <psibase/db.hpp>
#include <psibase/deltaAttest.hpp>
#include <psibase/headerValidation.hpp>
#include <psibase/log.hpp>
#include <psibase/serviceEntry.hpp>
#include <psibase/stateDelta.hpp>
#include <psibase/stateDeltaMerger.hpp>
#include <exception>
#include <fstream>
#include <limits>
#include <psio/to_hex.hpp>

#include <psibase/deploymentTree.hpp>
#include <ranges>
#include <set>

namespace psibase
{

   inline BlockNum getBlockNum(const Checksum256& id)
   {
      BlockNum result;
      auto     src  = id.data();
      auto     dest = reinterpret_cast<char*>(&result + 1);
      while (dest != reinterpret_cast<char*>(&result))
      {
         *--dest = *src++;
      }
      return result;
   }

   // TODO: num is encoded in id now
   struct ExtendedBlockId
   {
      Checksum256 _id;
      BlockNum    _num;
      Checksum256 id() const { return _id; }
      BlockNum    num() const { return _num; }
      friend bool operator==(const ExtendedBlockId&, const ExtendedBlockId&) = default;
   };
   PSIO_REFLECT(ExtendedBlockId, _id, _num)

   enum class ConsensusAlgorithm : std::uint8_t
   {
      cft,
      bft
   };
   inline std::tuple<ConsensusAlgorithm, const std::vector<Producer>&> split(const CftConsensus& c)
   {
      return {ConsensusAlgorithm::cft, c.producers};
   }
   inline std::tuple<ConsensusAlgorithm, const std::vector<Producer>&> split(const BftConsensus& c)
   {
      return {ConsensusAlgorithm::bft, c.producers};
   }

   struct consensus_failure
   {
   };

   struct BlockAuthState;

   struct ProducerSet
   {
      ConsensusAlgorithm                               algorithm;
      boost::container::flat_map<AccountNumber, Claim> activeProducers;
      // Holds the services that can be used to verify producer
      // signatures.
      std::shared_ptr<BlockAuthState> authState;
      // The consensus the set is of (of a set made of producers alone:
      // those, with no verify service). What a header's change is held
      // against (header-v2.md, L5).
      Consensus consensus;
      ProducerSet() = default;
      ProducerSet(const ConsensusData& c) : consensus{.data = c}
      {
         const auto& [alg, prods] = std::visit([](auto& c) { return split(c); }, c);
         algorithm                = alg;
         decltype(activeProducers)::sequence_type result;
         // (The key a producer signs blocks and its own messages with.
         // Producer::finality, the key of an aggregated finality proof, is
         // not kept here yet: gofractally/psibase#2399.)
         for (const auto& prod : prods)
         {
            result.emplace_back(prod.name, prod.auth);
         }
         activeProducers.adopt_sequence(std::move(result));
      }
      ProducerSet(const Consensus& c) : ProducerSet(c.data) { consensus = c; }
      bool isProducer(AccountNumber producer) const
      {
         return activeProducers.find(producer) != activeProducers.end();
      }
      std::optional<std::size_t> getIndex(AccountNumber producer) const
      {
         auto iter = activeProducers.find(producer);
         if (iter != activeProducers.end())
         {
            return iter - activeProducers.begin();
         }
         else
         {
            return {};
         }
      }
      std::optional<std::size_t> getIndex(AccountNumber producer, const Claim& claim) const
      {
         auto iter = activeProducers.find(producer);
         if (iter != activeProducers.end() && iter->second == claim)
         {
            return iter - activeProducers.begin();
         }
         else
         {
            return {};
         }
      }
      std::optional<Claim> getClaim(AccountNumber producer) const
      {
         auto iter = activeProducers.find(producer);
         if (iter != activeProducers.end())
         {
            return iter->second;
         }
         else
         {
            return {};
         }
      }
      std::size_t size() const { return activeProducers.size(); }
      // (The producers and what verifies their signatures: what two
      // sets were equal by before `consensus` was kept.)
      friend bool operator==(const ProducerSet& lhs, const ProducerSet& rhs)
      {
         return lhs.algorithm == rhs.algorithm && lhs.activeProducers == rhs.activeProducers &&
                lhs.authState == rhs.authState;
      }
      std::size_t threshold() const
      {
         if (algorithm == ConsensusAlgorithm::cft)
         {
            return activeProducers.size() / 2 + 1;
         }
         else
         {
            assert(algorithm == ConsensusAlgorithm::bft);
            return activeProducers.size() * 2 / 3 + 1;
         }
      }
      std::size_t weak_threshold() const
      {
         if (algorithm == ConsensusAlgorithm::cft)
         {
            return 1;
         }
         else
         {
            assert(algorithm == ConsensusAlgorithm::bft);
            return (activeProducers.size() + 2) / 3;
         }
      }
      std::string to_string() const
      {
         std::string result;
         if (algorithm == ConsensusAlgorithm::cft)
         {
            result += "CFT:";
         }
         else if (algorithm == ConsensusAlgorithm::bft)
         {
            result += "BFT:";
         }
         result += '[';
         bool first = true;
         for (const auto& [name, auth] : activeProducers)
         {
            if (first)
            {
               first = false;
            }
            else
            {
               result += ',';
            }
            result += name.str();
         }
         result += ']';
         return result;
      }
   };

   inline std::ostream& operator<<(std::ostream& os, const ProducerSet& prods)
   {
      return os << prods.to_string();
   }

   // THE STATE A PRODUCER'S CLAIM IS CHECKED ON, AND THE LIST IT STANDS FOR,
   // AS ONE VALUE (doc/consensus/claims-build.md, 5.3, "Where P1's list
   // comes from"): the revision that holds the code, and the `services` of
   // the consensus record whose producers sign. Whoever asks the check
   // hands both, so that none hands a state without its list: the code of
   // a claim and every code it calls is asked of the list before the state
   // is. The Rust node's `ListedState`
   // (rust/node/psinode-native/src/verify_prover.rs).
   struct ListedState
   {
      ConstRevisionPtr                    revision;
      std::vector<BlockHeaderAuthAccount> services;
   };

   struct BlockAuthState
   {
      ConstRevisionPtr                    revision;
      std::vector<BlockHeaderAuthAccount> services;
      BlockHeaderWasmConfig               wasmConfig;

      // The state with its list: THE ONE PLACE THAT PAIRS THE TWO, for
      // every check of a producer's claim.
      ListedState listed() const { return {revision, services}; }

      // Reads the next or current state
      BlockAuthState(SystemContext* systemContext, const WriterPtr& writer, Database& db)
      {
         revision = systemContext->sharedDatabase.emptyRevision();
         if (auto status = db.kvGet<StatusRow>(StatusRow::db, StatusRow::key()))
         {
            Database dst{systemContext->sharedDatabase, revision};
            auto     session   = dst.startWrite(writer);
            auto&    consensus = status->consensus.next ? status->consensus.next->consensus
                                                        : status->consensus.current;
            services           = consensus.services;
            wasmConfig         = consensus.wasmConfig;
            // The state is this node's own: limits for proofs in it that
            // no block could have written are the node's own failure, and
            // such a state gives no database to check signatures with.
            checkOwnStateLimits(wasmConfig);
            copyServices(dst, db, services, wasmConfig);
            revision = dst.getModifiedRevision();
         }
      }

      // Loads the current state: `revision` is what prevAuthServices
      // holds. The verify services and the limits for proofs are those of
      // the consensus in office, so that a header which announces them
      // again is no change of them (getUpdatedAuthServices).
      BlockAuthState(SystemContext*   systemContext,
                     const WriterPtr& writer,
                     Database&        db,
                     ConstRevisionPtr revision)
          : revision(revision ? std::move(revision) : systemContext->sharedDatabase.emptyRevision())
      {
         if (auto status = db.kvGet<StatusRow>(StatusRow::db, StatusRow::key()))
         {
            services   = status->consensus.current.services;
            wasmConfig = status->consensus.current.wasmConfig;
         }
      }

      const Consensus* getUpdatedAuthServices(const BlockHeader& header) const
      {
         if (header.newConsensus)
         {
            auto& result = *header.newConsensus;
            if (result.services != services || result.wasmConfig != wasmConfig)
               return &result;
         }
         return nullptr;
      }

      static std::shared_ptr<BlockAuthState> next(SystemContext*   systemContext,
                                                  const WriterPtr& writer,
                                                  const std::shared_ptr<BlockAuthState>& prev,
                                                  const BlockHeader&                     header)
      {
         if (const auto* newConsensus = prev->getUpdatedAuthServices(header))
         {
            // The limits first, before the header is asked for its code:
            // a header that fails on both is refused in the words of its
            // limits, whether it carries too little code or none. The
            // failure is the header's own: a block with such a header is
            // refused as it arrives, and no state is made of its header.
            if (auto words = announcedLimitsRefusal(prev->wasmConfig, newConsensus->wasmConfig))
               abortMessage(*words);
            check(!!header.authCode, "code must be provided when changing auth services");
            return std::make_shared<BlockAuthState>(systemContext, writer, *prev, header,
                                                    newConsensus->services,
                                                    newConsensus->wasmConfig);
         }
         else
         {
            check(!header.authCode, "authCode unexpected");
            return prev;
         }
      }

      BlockAuthState(SystemContext*                             systemContext,
                     const WriterPtr&                           writer,
                     const BlockAuthState&                      prev,
                     const BlockHeader&                         header,
                     const std::vector<BlockHeaderAuthAccount>& newServices,
                     const BlockHeaderWasmConfig&               newWasmConfig)
      {
         // (the limits are asked again, before any code of the header is
         // read: of a header with limits no block could have written
         // nothing is written)
         if (auto words = announcedLimitsRefusal(prev.wasmConfig, newWasmConfig))
            abortMessage(*words);
         check(!!header.authCode, "code must be provided when changing auth services");
         services   = newServices;
         wasmConfig = newWasmConfig;
         Database db{systemContext->sharedDatabase, prev.revision};
         auto     session = db.startWrite(writer);
         updateServices(db, prev.services, prev.wasmConfig, services, wasmConfig, *header.authCode);
         revision = db.getModifiedRevision();
      }
   };

   // The events databases a state checksum and a snapshot cover: those of
   // index threads 1 to 3, in this order. Not events0 (writeOnly), which
   // is not the same on every node.
   inline constexpr DbId snapshotEventsDbs[] = {DbId::events1, DbId::events2, DbId::events3};

   struct BuildStateChecksum
   {
      snapshot::StateChecksum operator()()
      {
         Database                db{sharedDatabase, revision};
         auto                    session = db.startRead();
         snapshot::StateChecksum result{.serviceRoot = hash(db, DbId::service),
                                        .nativeRoot  = hash(db, DbId::native)};
         // The databases of index threads 1 to 3
         // (rust/node/psinode-native/INDEX-THREADS.md, "The state
         // checksum"): the member is there when any of the three has a
         // row and only then, so a chain that makes no index request
         // signs the bytes it signed before.
         bool                  any = false;
         snapshot::EventsRoots events{.events1 = hash(db, DbId::events1, &any),
                                      .events2 = hash(db, DbId::events2, &any),
                                      .events3 = hash(db, DbId::events3, &any)};
         if (any)
            result.eventsRoots = events;
         result.headDelta = headDelta;
         return result;
      }
      // `any` is set if the database has a row.
      Checksum256 hash(Database& database, DbId db, bool* any = nullptr)
      {
         KvMerkle       merkle;
         KvMerkle::Item item{{}, {}};
         while (true)
         {
            auto key = item.key();
            auto kv  = database.kvGreaterEqualRaw(db, key, 0);
            if (!kv)
               return std::move(merkle).root();
            if (any)
               *any = true;
            item.from(kv->key, kv->value);
            merkle.push(item);
            item.nextKey();
         }
      }
      ConstRevisionPtr revision;
      SharedDatabase   sharedDatabase;
      // What names the state delta of the block this is the state of
      // (doc/consensus/state-deltas.md, section 6a). The state does not
      // hold it, so whoever asks for the checksum gives it.
      std::optional<StateDeltaRef> headDelta = {};
   };

   class SnapshotLoader;

   struct BlockHeaderState
   {
      BlockInfo info;
      // May be null if the block has not been executed
      ConstRevisionPtr revision;
      // The producer set for this block
      std::shared_ptr<ProducerSet> producers;
      std::shared_ptr<ProducerSet> nextProducers;
      // Only valid if nextProducers is non-null
      BlockNum nextProducersBlockNum;
      // Set to true if this block or an ancestor failed validation
      bool invalid = false;
      // Creates the initial state
      BlockHeaderState() : info()
      {
         info.header.blockNum = 1;
         producers            = std::make_shared<ProducerSet>();
      }
      // This constructor is used to load a state from the database
      // It should be followed by either initAuthState or loadAuthState
      BlockHeaderState(const BlockInfo& info,
                       SystemContext*   systemContext,
                       ConstRevisionPtr revision)
          : info(info), revision(revision)
      {
         // Reads the active producer set from the database
         Database db{systemContext->sharedDatabase, revision};
         auto     session = db.startRead();
         // The state holds the deployment tree its head names
         // (doc/consensus/deployment-directory.md, 7.4): the header has
         // the root, the id is that header's, and the root row names the
         // root. Every caller passes a state of this node's own store,
         // which nobody else wrote: one that fails is this node's own
         // damage (a StoreFailure), and a node that meets it where it
         // opens its store does not start.
         deployment::checkOwnHead(db, info);
         auto     status  = db.kvGet<StatusRow>(StatusRow::db, statusKey());
         if (!status)
         {
            producers = std::make_shared<ProducerSet>();
         }
         else
         {
            producers = std::make_shared<ProducerSet>(status->consensus.current);
            if (status->consensus.next)
            {
               const auto& [prods, num] = *status->consensus.next;
               nextProducers            = std::make_shared<ProducerSet>(prods);
               nextProducersBlockNum    = num;
            }
         }
      }
      BlockHeaderState(SystemContext*          systemContext,
                       const WriterPtr&        writer,
                       const BlockHeaderState& prev,
                       const BlockInfo&        info,
                       ConstRevisionPtr        revision = nullptr)
          : info(info),
            revision(revision),
            producers(prev.producers),
            nextProducers(prev.nextProducers),
            nextProducersBlockNum(prev.nextProducersBlockNum)
      {
         // Every header has the root of the deployment tree, the first
         // block's too (doc/consensus/deployment-directory.md, section
         // 2): a block without it gets no state, and so is never
         // executed. (Where a block arrives, insert, the block itself is
         // kept before this is asked, as before any failure here: it
         // stays known, with no state, until it is collected.)
         (void)deployment::rootOf(info.header);
         // Handling of the producer schedule must match BlockContext::writeRevision
         if (prev.endsJointConsensus())
         {
            producers = std::move(nextProducers);
         }
         if (info.header.newConsensus)
         {
            // One change at a time (doc/consensus/header-v2.md, L6), and
            // it changes one thing (L5).
            check(!nextProducers, consensusChange::changePending);
            checkConsensusChange(producers->consensus, *info.header.newConsensus);
            // The auth services the header's change is against are the
            // current producers': what the producer listed authCode
            // against (updateAuthServices in BlockContext.cpp) and what
            // initAuthState below uses for a block read from the database.
            auto base     = producers->authState;
            nextProducers = std::make_shared<ProducerSet>(*info.header.newConsensus);
            if (base)
            {
               nextProducers->authState =
                   BlockAuthState::next(systemContext, writer, base, info.header);
            }
            else
            {
               loadAuthState(systemContext, writer);
            }
            // N.B. joint consensus with two identical producer sets
            // is functionally indistinguishable from non-joint consensus.
            // Don't both detecting this case here.
            nextProducersBlockNum = info.header.blockNum;
         }
      }

      BlockHeaderState(SystemContext* systemContext, SnapshotLoader&& loader);

      // initAuthState and loadAuthState should only be used when
      // loading blocks from the database. initAuthState is preferred
      // because it saves space.
      void initAuthState(SystemContext*          systemContext,
                         const WriterPtr&        writer,
                         const BlockHeaderState& prev)
      {
         if (prev.endsJointConsensus())
         {
            producers->authState = prev.nextProducers->authState;
         }
         else
         {
            producers->authState = prev.producers->authState;
         }
         if (nextProducers)
         {
            if (producers->authState)
            {
               auto prevAuthState =
                   (prev.nextProducers ? prev.nextProducers : prev.producers)->authState;
               nextProducers->authState =
                   BlockAuthState::next(systemContext, writer, prevAuthState, info.header);
            }
            else
            {
               loadAuthState(systemContext, writer);
            }
         }
         else
         {
            check(!info.header.authCode, "Unexpected authCode");
         }
      }
      void loadAuthState(SystemContext* systemContext, const WriterPtr& writer)
      {
         auto&    authState = nextProducers ? nextProducers->authState : producers->authState;
         Database db{systemContext->sharedDatabase, revision};
         auto     session = db.startRead();
         authState        = std::make_shared<BlockAuthState>(systemContext, writer, db);
         if (nextProducers)
         {
            producers->authState = std::make_shared<BlockAuthState>(systemContext, writer, db,
                                                                    db.getPrevAuthServices());
         }
      }
      JointConsensus readState(SystemContext* systemContext) const
      {
         Database db{systemContext->sharedDatabase, revision};
         auto     session = db.startRead();
         if (auto status = db.kvGet<StatusRow>(StatusRow::db, StatusRow::key()))
         {
            return status->consensus;
         }
         return JointConsensus{};
      }
      bool endsJointConsensus() const
      {
         return nextProducers && info.header.commitNum >= nextProducersBlockNum;
      }
      // Returns the claim for an immediate successor of this block
      std::optional<Claim> getNextProducerClaim(AccountNumber producer)
      {
         // N.B. The producers that may confirm a block are not necessarily the
         // same as the producers that may produce a block. In particular,
         // new joint producers are included in the confirm set, but NOT
         // in the producer set.
         if (!nextProducers || info.header.commitNum < nextProducersBlockNum)
         {
            if (producers->size() == 0 && !nextProducers)
            {
               assert(blockNum() == 1);
               return Claim{};
            }
            if (auto result = producers->getClaim(producer))
            {
               return *result;
            }
         }
         if (nextProducers)
         {
            if (auto result = nextProducers->getClaim(producer))
            {
               return *result;
            }
         }
         return {};
      }
      ConstRevisionPtr getProdsAuthRevision() const
      {
         check(!!producers->authState,
               "Auth services not loaded (this should only be possible for blocks that are already "
               "committed, which we shouldn't need signatures for...)");
         return producers->authState->revision;
      }
      ConstRevisionPtr getNextAuthRevision() const
      {
         if (endsJointConsensus())
         {
            return nextProducers->authState->revision;
         }
         else
         {
            return getProdsAuthRevision();
         }
      }
      // The same two auth states, each with the list a producer's claim
      // is checked under (ListedState): what a check of a signature is
      // handed.
      ListedState getProdsListed() const
      {
         check(!!producers->authState,
               "Auth services not loaded (this should only be possible for blocks that are already "
               "committed, which we shouldn't need signatures for...)");
         return producers->authState->listed();
      }
      ListedState getNextListed() const
      {
         if (endsJointConsensus())
         {
            return nextProducers->authState->listed();
         }
         else
         {
            return getProdsListed();
         }
      }
      // The auth state a signature of `producer` under `claim` is
      // verified in at this block, with its list: that of the producer
      // set in which the producer has the claim, the current one or the
      // one that is coming. A producer or a claim that is in neither set
      // is refused.
      ListedState getListed(AccountNumber producer, const Claim& claim) const
      {
         if (producers->getIndex(producer, claim))
         {
            return getProdsListed();
         }
         else if (nextProducers && nextProducers->getIndex(producer, claim))
         {
            check(!!nextProducers->authState, "Auth services not loaded");
            return nextProducers->authState->listed();
         }
         else
         {
            abortMessage(producer.str() + " is not an active producer at block " +
                         loggers::to_string(info.blockId));
            return {};
         }
      }
      // The block that finalizes a swap to a new producer set needs to
      // contain proof that the block that started the switch is irreversible.
      bool needsIrreversibleSignature() const
      {
         return nextProducers && info.header.commitNum >= nextProducersBlockNum;
      }
      bool singleProducer() const
      {
         if (producers->size() == 1)
         {
            return !nextProducers;
         }
         else if (producers->size() == 0)
         {
            if (!nextProducers)
            {
               return true;
            }
            return nextProducers->size() == 1 && nextProducers->isProducer(info.header.producer);
         }
         return false;
      }
      auto order() const
      {
         return std::tuple(info.header.term, info.header.blockNum, info.blockId);
      }
      BlockNum           blockNum() const { return info.header.blockNum; }
      const Checksum256& blockId() const { return info.blockId; }
      ExtendedBlockId    xid() const { return ExtendedBlockId{blockId(), blockNum()}; }
   };

   // The members of a BlockConfirm (net/bft.hpp), to read which block
   // one is of.
   struct LightProducerConfirm
   {
      AccountNumber     producer;
      std::vector<char> signature;
      PSIO_REFLECT(LightProducerConfirm, producer, signature)
   };
   struct LightAggregateConfirm
   {
      std::vector<char> signers;
      std::vector<char> signature;
      PSIO_REFLECT(LightAggregateConfirm, signers, signature)
   };
   struct LightBlockConfirm
   {
      BlockNum                                         blockNum;
      std::vector<LightProducerConfirm>                commits;
      std::optional<std::vector<LightProducerConfirm>> nextCommits;
      std::optional<LightAggregateConfirm>             aggregate;
      std::optional<LightAggregateConfirm>             nextAggregate;
      PSIO_REFLECT(LightBlockConfirm, blockNum, commits, nextCommits, aggregate, nextAggregate)
   };

   // A header as the node's light records hold it: without authCode. The
   // SHA-256 of these bytes, with the block number over its first four
   // bytes, is the block's id.
   //
   // This packs the header: for a header this node made, or holds only
   // as a value. A block the node holds has lightHeaderOf (P of
   // doc/consensus/header-v2.md: the bytes received).
   inline std::vector<char> lightHeaderBytes(BlockHeader header)
   {
      header.authCode.reset();
      return psio::to_pssz(header);
   }

   // P: the header of a block the node holds, as the records hold it,
   // from the bytes the block is held as (`signedBlock`: the signed
   // block as it came): headerWithoutAuthCode of the header as it lies in
   // them, not of the header packed again. `num`: the block's number, as
   // the caller knows it.
   //
   // L2: where those bytes do not give a header, nothing is packed in
   // their place and the caller has an error. (After L3 at insert this
   // does not happen: a block is held only as bytes that were read as
   // exactly a signed block.) The twin of light_header_of.
   inline std::vector<char> lightHeaderOfHeld(std::span<const char> signedBlock, BlockNum num)
   {
      std::string why;
      try
      {
         return headerWithoutAuthCode(packedSignedBlockHeaderBytes(signedBlock));
      }
      catch (std::exception& e)
      {
         why = e.what();
      }
      throw std::runtime_error("block " + std::to_string(num) +
                               ": the bytes this node holds for it do not give its header (" +
                               why + "); a header is not packed again in their place");
   }
   inline std::vector<char> lightHeaderOf(const psio::shared_pssz<SignedBlock>& block,
                                          BlockNum                              num)
   {
      return lightHeaderOfHeld(psio::bytes(block), num);
   }

   // The light records that headers which passed the light check give
   // (LightHeaderState::push). Written when the snapshot they came with is
   // verified (ForkDb::apply_snapshot), not before.
   struct PendingLightRecords
   {
      // The header of block 2, if it was sent
      std::optional<std::vector<char>>      firstBlock;
      std::vector<ProducerChangeRecord>     changes;
      // The headers of the change that is pending, by block number
      std::map<BlockNum, std::vector<char>> headers;
      // Rows of the node's own database (nativeSubjective) that the
      // headers gave, in order, as key and value: the ConsensusChangeRow
      // of each change that was verified, and the BlockDataRow of a
      // header's block. Nothing of them is in the store until what the
      // headers lead to is verified (ForkDb::writePendingOwnRows): a
      // transfer that is refused or given up leaves no row
      // (gofractally/psibase#2503). The twin of
      // PendingLightRecords::own_rows in
      // rust/node/psinode-native/src/fork_db_light_records.rs.
      std::vector<std::pair<std::vector<char>, std::vector<char>>> ownRows;
      void holdRow(std::span<const char> key, std::span<const char> value)
      {
         ownRows.emplace_back(std::vector<char>(key.begin(), key.end()),
                              std::vector<char>(value.begin(), value.end()));
      }
   };

   // What a node says of a part of a snapshot that is of its own database
   // (nativeSubjective, 65): the words of the loader of a snapshot file
   // (programs/snapshot/load-snapshot.cpp), followed by the key of the
   // part's first row in hex. Nothing signed covers that database, so no
   // part of it is a part of a snapshot. The twin of NOT_BLOCK_DATA in
   // rust/node/psinode-native/src/fork_db_snapshot.rs.
   inline constexpr std::string_view snapshotNotBlockData =
       "the snapshot holds a row of the node's own database that is not the data of one of its "
       "blocks: key ";

   // What a node says of a header given with a snapshot (a file's block
   // log, the headers a peer sends before the parts, the headers of the
   // proof a join by deltas comes with) that is the neighbour of another
   // block it was given, or of one the node holds, or of the snapshot's
   // block, and is not the block before it: the text is followed by the
   // number of the block that the next one does not build on.
   //
   // Only neighbours can be held to this: a header carries the id of the
   // block before it and nothing of the blocks further back, and the
   // headers given are not every block (gofractally/psibase#2502). The
   // twin of HEADER_DOES_NOT_LINK in
   // rust/node/psinode-native/src/fork_db_snapshot.rs.
   inline constexpr std::string_view snapshotHeaderDoesNotLink =
       "a header of the snapshot does not link to the block after it: block ";

   // The block of a header given with a snapshot transfer is its header
   // and nothing else: `transactions` and `subjectiveData` the empty list,
   // `proofHash` 32 zero bytes, `proofs`, `failedEvents` and
   // `deltaCommits` absent (not present and empty either). Packed, such a
   // block is its header and headerOnlyBlockBytes more. Both senders send
   // exactly that (gofractally/psibase#2503). The twin of
   // HEADER_CARRIES_BODY in rust/node/psinode-native/src/fork_db_snapshot.rs.
   inline constexpr std::string_view snapshotHeaderCarriesBody =
       "a header of a snapshot transfer carries a block's body";
   // The size of a packed block with nothing but its header, without the
   // header: the size of its fixed part (4), three offsets (12) and the
   // hash of the proofs (32).
   inline constexpr std::size_t headerOnlyBlockBytes = 48;

   // What one light validator may hold for the headers pushed since the
   // last end of a change it verified
   // (LightHeaderState::bytesSinceVerified): for each header, its packed
   // header, its signature, and its consensus data if that is kept (data
   // that is dropped counts nothing). The twins of
   // MAX_UNVERIFIED_HEADER_BYTES and HEADERS_OVER_BUDGET in
   // rust/node/psinode-native/src/fork_db_snapshot.rs
   // (gofractally/psibase#2503).
   inline constexpr std::uint64_t    maxUnverifiedHeaderBytes = std::uint64_t{32} << 20;
   inline constexpr std::string_view snapshotHeadersOverBudget =
       "the headers of this snapshot transfer since the last verified change are more than a "
       "transfer may hold";

   struct LightHeaderState
   {
      PendingLightRecords records;

      LightHeaderState(SystemContext* context, const BlockHeaderState* base)
          : prevBlockNum(base->blockNum()),
            producers(base->producers),
            nextProducers(base->nextProducers),
            state(base->readState(context)),
            stateHash(sha256(state)),
            revision(base->revision),
            lastHeader(std::pair{base->blockNum(), base->blockId()})
      {
         if (state.next && base->info.header.commitNum >= state.next->blockNum)
         {
            state.current = std::move(state.next->consensus);
            state.next.reset();
            stateHash = sha256(state);
         }
      }
      BlockNum                     prevBlockNum;
      std::shared_ptr<ProducerSet> producers;
      std::shared_ptr<ProducerSet> nextProducers;
      std::vector<ExtendedBlockId> pendingBlocks;

      JointConsensus state;
      Checksum256    stateHash;
      bool           consensusChangeReady = false;

      ConstRevisionPtr revision;

      // The last block the validator knows the id of (the block it
      // started from, then the last header pushed): the header of the
      // next number must build on it (snapshotHeaderDoesNotLink). None:
      // nothing is known (a validator made for one record).
      std::optional<std::pair<BlockNum, Checksum256>> lastHeader;

      // What is held for the headers pushed since the last end of a
      // change that was verified (from the start, before the first): each
      // one's packed header, signature and kept consensus data. Never
      // above maxUnverifiedHeaderBytes.
      std::uint64_t bytesSinceVerified = 0;

      // Holds the header of block `num` whose `previous` is `previous`
      // to the last block known, if it is the next number.
      void checkLink(BlockNum num, const Checksum256& previous) const
      {
         if (lastHeader && lastHeader->first + 1 == num && lastHeader->first + 1 != 0 &&
             lastHeader->second != previous)
            throw std::runtime_error(std::string(snapshotHeaderDoesNotLink) +
                                     std::to_string(lastHeader->first));
      }

      template <typename Consensus>
      void push(SystemContext*                            systemContext,
                const WriterPtr&                          writer,
                const psio::shared_pssz<SignedBlock>& block,
                Consensus&                                consensus)
      {
         // P (doc/consensus/header-v2.md, L2): `block` is the signed
         // block as it came, held to its packing by whoever took it in.
         // The id, the light record's header and the block log's row are
         // of those bytes, not of the block packed again.
         const auto receivedHeader = packedSignedBlockHeaderBytes(psio::bytes(block));
         BlockInfo  info;
         info.blockId = packedHeaderBlockId(receivedHeader);
         info.header  = block->block().header().unpack();
         // The block is its header and nothing else
         // (snapshotHeaderCarriesBody): held to that before anything of
         // it is used, whatever its number. Its size is looked at first,
         // so no body is unpacked for this.
         {
            bool headerOnly = packedSignedBlockBlockBytes(psio::bytes(block)).size() ==
                              receivedHeader.size() + headerOnlyBlockBytes;
            if (headerOnly)
            {
               const Block body = block->block().unpack();
               headerOnly       = body.transactions.empty() && body.subjectiveData.empty() &&
                                  body.proofHash == Checksum256{} && !body.proofs &&
                                  !body.failedEvents && !body.deltaCommits;
            }
            check(headerOnly, snapshotHeaderCarriesBody);
         }
         // The initial state used to contruct the light validator
         // might be ahead of the point that the peer starts sending.
         if (info.header.blockNum <= prevBlockNum)
            return;
         checkLink(info.header.blockNum, info.header.previous);
         // Every header has the root of the deployment tree, whatever
         // blocks lie between it and the one before
         // (doc/consensus/deployment-directory.md, section 2)
         (void)deployment::rootOf(info.header);
         maybeAdvance();
         if (info.header.newConsensus)
         {
            // header-v2.md, L6 and L5, as where a header's state is made
            check(!nextProducers, consensusChange::changePending);
            checkConsensusChange(state.current, *info.header.newConsensus);
            nextProducers = std::make_shared<ProducerSet>(*info.header.newConsensus);
            nextProducers->authState =
                BlockAuthState::next(systemContext, writer, producers->authState, info.header);
            state.next = {*info.header.newConsensus, info.header.blockNum};
            stateHash  = sha256(state);
         }
         check(stateHash == info.header.consensusState, "consensus state does not match");
         if (state.next)
         {
            pendingBlocks.push_back({info.blockId, info.header.blockNum});
            records.headers[info.header.blockNum] = headerWithoutAuthCode(receivedHeader);
         }
         // Whether the header's consensus data has passed the check the
         // data of the end of a change gets: under BFT, a BlockConfirm of
         // one of the blocks of the pending change by the producers
         // before and the producers after. Only such data is kept
         // (below).
         const bool bft       = producers->algorithm == ConsensusAlgorithm::bft;
         bool       dataHolds = false;
         if (state.next && info.header.commitNum < state.next->blockNum)
         {
            // A header of a change that is pending and that does not end
            // it (the block that announces it, the block that is
            // committed, every block up to a snapshot taken inside the
            // change): its data is held to the same check, and dropped
            // if it does not pass. It never refuses the header.
            if (bft && block->auxConsensusData())
            {
               try
               {
                  consensus.light_verify(*this, info, block);
                  dataHolds = true;
               }
               catch (std::exception&)
               {
               }
            }
         }
         if (state.next && info.header.commitNum >= state.next->blockNum)
         {
            auto start           = state.next->blockNum;
            auto commit          = consensus.light_verify(*this, info, block);
            dataHolds            = bft;
            consensusChangeReady = true;
            // The record of the change, from the headers that were sent
            // and the proof this one came with. (A change whose start or
            // commit block was not sent, because this node had it, gets no
            // record here: it made its own when the change ended.)
            {
               auto startHeader  = records.headers.find(start);
               auto commitHeader = records.headers.find(commit);
               bool bft          = producers->algorithm == ConsensusAlgorithm::bft;
               if (startHeader != records.headers.end() &&
                   commitHeader != records.headers.end() && (!bft || block->auxConsensusData()))
               {
                  ProducerChangeRecord record{.start        = start,
                                              .commit       = commit,
                                              .end          = info.header.blockNum,
                                              .startHeader  = startHeader->second,
                                              .commitHeader = commitHeader->second,
                                              .endHeader =
                                                  headerWithoutAuthCode(receivedHeader)};
                  if (bft)
                  {
                     record.proofKind = ProducerChangeRecord::blockConfirm;
                     record.proof     = block->auxConsensusData()->unpack();
                  }
                  else
                  {
                     record.proofKind = ProducerChangeRecord::endSignature;
                     record.proof     = block->signature().unpack();
                  }
                  if (start == 2)
                     records.firstBlock = record.startHeader;
                  records.changes.push_back(std::move(record));
               }
            }
            // (kept with the validator; written when what the headers
            // lead to is verified)
            ConsensusChangeRow changeRow{start, commit, info.header.blockNum};
            records.holdRow(psio::to_key(changeRow.key()), psio::to_pssz(changeRow));
         }
         // What is held for this header, in memory and on the validator's
         // own revision: the header, the signature and the data if it is
         // kept. A verified end starts the count again.
         if (consensusChangeReady)
         {
            bytesSinceVerified = 0;
         }
         else
         {
            std::uint64_t held = receivedHeader.size();
            held += std::span<const char>{block->signature()}.size();
            if (dataHolds && block->auxConsensusData())
               held += std::span<const char>{*block->auxConsensusData()}.size();
            bytesSinceVerified =
                held > std::numeric_limits<std::uint64_t>::max() - bytesSinceVerified
                    ? std::numeric_limits<std::uint64_t>::max()
                    : bytesSinceVerified + held;
            check(bytesSinceVerified <= maxUnverifiedHeaderBytes, snapshotHeadersOverBudget);
         }
         prevBlockNum         = info.header.blockNum;
         lastHeader           = std::pair{info.header.blockNum, info.blockId};
         auto     blockNumKey = psio::encode(psio::key{}, info.header.blockNum);
         Database database(systemContext->sharedDatabase, revision);
         auto     session = database.startWrite(writer);
         database.kvPutRaw(DbId::blockLog, blockNumKey,
                           storedFromPacked(packedSignedBlockBlockBytes(psio::bytes(block))));
         if (!block->signature().empty())
         {
            database.kvPutRaw(DbId::blockProof, blockNumKey,
                              psio::to_pssz(block->signature().unpack()));
         }
         // The consensus data of a header is kept only if it passed that
         // check: the end of a change (verified above, as always), and a
         // header of a pending change whose data is a confirm of one of
         // its blocks. A joiner needs the second kind: the block it makes
         // next carries the data of the block it commits, which after a
         // snapshot inside a change is the snapshot's block, and a block
         // that ends the change without it is refused by every node.
         // Every other header's data is dropped here, when the header is
         // pushed: nothing a peer sends is held unverified, and what is
         // held does not grow with the headers it sends
         // (gofractally/psibase#2502, #2503).
         if (block->auxConsensusData() && dataHolds)
         {
            // The data of this header's block, under its key, and no
            // other row of the node's own database. Kept with the
            // validator until what the headers lead to is verified.
            BlockDataRow row{info.blockId, *block->auxConsensusData().unpack()};
            records.holdRow(psio::to_key(row.key()), psio::to_pssz(row));
         }
         revision = database.getModifiedRevision();
      }

      void maybeAdvance()
      {
         if (consensusChangeReady)
         {
            state.current = std::move(state.next->consensus);
            state.next.reset();
            stateHash = sha256(state);
            pendingBlocks.clear();
            records.headers.clear();
            producers            = std::move(nextProducers);
            consensusChangeReady = false;
         }
      }
   };

   struct SnapshotItem
   {
      std::vector<char> key;
      std::vector<char> value;
      PSIO_REFLECT(SnapshotItem, key, value)
   };

   struct SnapshotLoader
   {
      struct KeyRange
      {
         std::vector<char> low;
         std::vector<char> high;
      };
      struct KeyRanges
      {
         // sorted, non-overlapping
         std::vector<KeyRange> ranges;
         // returns false if the new range overlaps with an existing range
         bool add(std::vector<char>&& low, std::vector<char>&& high)
         {
            auto pos = std::ranges::lower_bound(ranges, low, blob_less{}, &KeyRange::low);
            if (pos != ranges.begin())
            {
               auto prev = pos;
               --prev;
               if (prev->high.empty())
                  return false;
               if (auto cmp = compare_blob(low, prev->high); cmp == 0)
               {
                  if (pos != ranges.end())
                  {
                     if (high.empty())
                        return false;
                     if (auto cmp = compare_blob(high, pos->low); cmp == 0)
                     {
                        // merge both
                        prev->high = std::move(pos->high);
                        ranges.erase(pos);
                     }
                     else if (cmp > 0)
                     {
                        return false;
                     }
                  }
                  // merge left
                  prev->high = high;
                  return true;
               }
               else if (cmp < 0)
               {
                  return false;
               }
            }
            if (pos != ranges.end())
            {
               if (high.empty())
                  return false;
               if (auto cmp = compare_blob(high, pos->low); cmp == 0)
               {
                  // merge right
                  pos->low = std::move(low);
                  return true;
               }
               else if (cmp > 0)
               {
                  return false;
               }
            }
            // insert new range
            ranges.insert(pos, {std::move(low), std::move(high)});
            return true;
         }
         bool complete() const
         {
            return ranges.size() == 1 && ranges.front().low.empty() && ranges.front().high.empty();
         }
      };
      Checksum256      blockId;
      ConstRevisionPtr revision;
      KeyRanges        serviceKeys;
      KeyRanges        nativeKeys;
      // The databases of index threads 1 to 3 (snapshotEventsDbs). One
      // that is empty has no part.
      KeyRanges eventsKeys[3];

      std::unique_ptr<LightHeaderState> validator;

      SnapshotLoader(std::unique_ptr<LightHeaderState>&& state, const Checksum256& blockId)
          : blockId(blockId), revision(state->revision), validator(std::move(state))
      {
      }

      KeyRanges* getRanges(DbId db)
      {
         switch (db)
         {
            case DbId::service:
               return &serviceKeys;
            case DbId::native:
               return &nativeKeys;
            case DbId::events1:
               return &eventsKeys[0];
            case DbId::events2:
               return &eventsKeys[1];
            case DbId::events3:
               return &eventsKeys[2];
            default:
               abortMessage("Wrong database in snapshot");
         }
      }
      void add(SystemContext*                   systemContext,
               const WriterPtr&                 writer,
               DbId                             db,
               std::vector<char>                low,
               std::vector<char>                high,
               const std::vector<SnapshotItem>& rows)
      {
         // A part of the node's own database: no part of it is a part
         // of a snapshot. Said with the words of the loader of a
         // snapshot file, of the first row of the part.
         if (db == DbId::nativeSubjective)
         {
            const auto& key = rows.empty() ? low : rows.front().key;
            throw std::runtime_error(std::string(snapshotNotBlockData) + psio::to_hex(key));
         }
         // TODO: consider allowing overlapping ranges, but verify that the contents
         // are identical.
         if (!getRanges(db)->add(std::move(low), std::move(high)))
            abortMessage("Snapshot parts overlap");
         Database database(systemContext->sharedDatabase, revision);
         auto     session = database.startWrite(writer);
         for (const SnapshotItem& row : rows)
         {
            database.kvPutRaw(db, row.key, row.value);
         }
         revision = database.getModifiedRevision();
      }
      bool complete() const
      {
         // (an events database that is empty is not sent: no part of it,
         // or all of it. What is missing shows in the checksum.)
         return serviceKeys.complete() && nativeKeys.complete() &&
                std::ranges::all_of(eventsKeys, [](const KeyRanges& keys)
                                    { return keys.ranges.empty() || keys.complete(); });
      }
   };

   struct SnapshotSender
   {
      SnapshotSender(SystemContext* context, ConstRevisionPtr revision)
          : database(context->sharedDatabase, std::move(revision))
      {
      }
      std::vector<char> currentKey;
      DbId              currentDb = DbId::service;
      Database          database;
      static constexpr DbId nullDb = static_cast<DbId>(0xffffffffu);
      // The database after `db`: `service`, `native`, then each database
      // of index threads 1 to 3 that has a row. (In a read session.)
      DbId after(DbId db)
      {
         std::size_t rest = std::size(snapshotEventsDbs);
         switch (db)
         {
            case DbId::service:
               return DbId::native;
            case DbId::native:
               rest = 0;
               break;
            case DbId::events1:
               rest = 1;
               break;
            case DbId::events2:
               rest = 2;
               break;
            default:
               break;
         }
         for (; rest < std::size(snapshotEventsDbs); ++rest)
            if (database.kvGreaterEqualRaw(snapshotEventsDbs[rest], {}, 0))
               return snapshotEventsDbs[rest];
         return nullDb;
      }
      bool              next(DbId&                      db,
                             std::vector<char>&         low,
                             std::vector<char>&         high,
                             std::vector<SnapshotItem>& rows)
      {
         if (currentDb == nullDb)
            return false;
         db                              = currentDb;
         low                             = currentKey;
         constexpr std::size_t limit     = 1024 * 1024;
         std::size_t           totalSize = 0;
         {
            auto sesssion = database.startRead();
            while (totalSize < limit)
            {
               if (auto row = database.kvGreaterEqualRaw(currentDb, currentKey, 0))
               {
                  auto key   = std::vector<char>(row->key.begin(), row->key.end());
                  auto value = std::vector<char>(row->value.begin(), row->value.end());
                  currentKey = key;
                  totalSize += key.size() + value.size() + 16;
                  rows.push_back({std::move(key), std::move(value)});
               }
               else
               {
                  currentKey.clear();
                  currentDb = after(currentDb);
                  break;
               }
               currentKey.push_back(0);
            }
         }
         high = currentKey;
         return true;
      }
   };

   ExtendedBlockId orderToXid(const auto& order)
   {
      return ExtendedBlockId{std::get<2>(order), std::get<1>(order)};
   }

   TermNum orderToTerm(const auto& order)
   {
      return std::get<0>(order);
   }

   class ForkDb
   {
     public:
      using id_type = Checksum256;
      // \return a pointer to the header state for the block and a bool indicating
      // whether a new block was inserted.
      // \post if the block was successfully inserted, a fork switch is required.
      using StoredRow = std::shared_ptr<const std::vector<char>>;
      // `row`: the block's stored form as a peer sent it. It is kept
      // beside the block, written to the block log as it is and sent on
      // as it is (doc/consensus/block-sections.md, W4). The caller made
      // `b` from it.
      std::pair<const BlockHeaderState*, bool> insert(const psio::shared_pssz<SignedBlock>& b,
                                                      StoredRow row = nullptr)
      {
         // L3 of doc/consensus/header-v2.md: the block's bytes are
         // exactly the packing of the block they hold, or it is not a
         // block: refused before any hash is taken, any signature is
         // checked or anything is kept. They are the bytes this node
         // stores and sends on. (Walked where they lie; nothing is
         // unpacked for it.)
         if (!isExactPssz(b))
            throw std::runtime_error("block: " + std::string(notExactPssz));
         // L2: the id is the hash of the header's bytes as they lie in
         // the block's bytes (received, or packed once by this node), not
         // of the header packed again. Before the block is looked up.
         BlockInfo info;
         info.blockId = packedHeaderBlockId(packedSignedBlockHeaderBytes(psio::bytes(b)));
         info.header  = b->block().header().unpack();
         PSIBASE_LOG_CONTEXT_BLOCK(blockLogger, info.header, info.blockId);
         if (info.header.blockNum <= commitIndex)
         {
            PSIBASE_LOG(blockLogger, debug) << "Block ignored because it is before commitIndex";
            return {nullptr, false};
         }
         auto [iter, inserted] = blocks.try_emplace(info.blockId, b);
         if (!inserted)
         {
            PSIBASE_LOG(blockLogger, debug) << "Block skipped because it is already known";
            return {get_state(info.blockId), false};
         }
         if (auto* prev = get_state(info.header.previous))
         {
            try
            {
               // The body is held to the header when the block arrives,
               // before the signature: it costs less and needs nothing
               // but the block (doc/consensus/block-sections.md, R7). A
               // block that fails is not kept, so the same id with its
               // right body is still taken.
               //
               // The block is read where its bytes lie: it is not
               // unpacked for this check, and the check allocates
               // nothing.
               {
                  auto body = b->block();
                  // This node verifies proofs
                  check(!!body.proofs(), "block has no proofs section");
                  check(Block::bodyMatchesHeader(body), "block body does not match trxHash");
               }
               validateBlockSignature(prev, info, b->signature());
            }
            catch (...)
            {
               blocks.erase(iter);
               throw;
            }
            auto [pos, inserted] =
                states.try_emplace(info.blockId, systemContext, writer, *prev, info);
            assert(inserted);
            if (prev->invalid)
            {
               PSIBASE_LOG(blockLogger, debug) << "Block parent is invalid";
               pos->second.invalid = true;
            }
            else if (byOrderIndex.find(prev->order()) != byOrderIndex.end())
            {
               byOrderIndex.insert({pos->second.order(), info.blockId});
            }
            else
            {
               PSIBASE_LOG(blockLogger, debug) << "Block is outside current tree";
            }
            if (row)
               storedRows[info.blockId] = std::move(row);
            return {&pos->second, true};
         }
         else
         {
            blocks.erase(iter);
            PSIBASE_LOG(blockLogger, debug) << "Block dropped because its parent is missing";
         }
         return {nullptr, false};
      }
      // \pre The block must not be in the current chain and
      // must not have any children. Practially speaking, this
      // function can only be called immediately after insert,
      // before any fork switch.
      // \post This removes the need for a fork switch if the
      // the erased block is the only reason why a fork switch
      // is needed.
      void erase(const BlockHeaderState* state)
      {
         assert(!in_best_chain(state->xid()));
         const Checksum256 id  = state->blockId();
         const BlockNum    num = state->blockNum();
         byOrderIndex.erase(state->order());
         blocks.erase(id);
         storedRows.erase(id);
         states.erase(id);
         // (The row under its id goes with it, as in gc; never the row
         // of a block of the node's chain. The Rust node: erase.)
         const bool marked = verifiedBlockData.erase(id) != 0;
         if (marked || get_block_id(num) != id)
         {
            try
            {
               removeBlockData(id);
            }
            catch (std::exception& e)
            {
               PSIBASE_LOG(logger, warning)
                   << "the consensus data stored under block " << num << " "
                   << loggers::to_string(id) << " was not removed: " << e.what();
            }
         }
      }
      // ---- state deltas (doc/consensus/state-deltas.md) ----
      //
      // A block's delta is a file, `state-deltas/<block id>.delta` beside
      // the database, as in the Rust node. It is made on the thread that
      // runs the block and written before the block can be head.
      // Whether this node makes, names and checks state deltas. A node
      // does (psinode turns it on before it runs a block). Off, a header
      // carries the member it is given and a produced block has none:
      // tests that build blocks by hand, which cannot know a delta.
      bool                  stateDeltas = false;
      std::filesystem::path deltaFile(const id_type& id) const
      {
         return state_delta::blockDeltaFile(
             state_delta::deltasDirectory(systemContext->sharedDatabase.directory()), id);
      }
      void keepDelta(const id_type& id, const BlockContext& ctx)
      {
         // (a block that was opened before deltas were turned on made none)
         if (!ctx.makeDelta)
            return;
         state_delta::keepBlockDelta(
             state_delta::deltasDirectory(systemContext->sharedDatabase.directory()), id,
             ctx.delta);
         deltaRefs[id] = ctx.deltaRef;
      }
      // What names the delta of `block`: what the header of the next block
      // carries. None for a state with no block (the first block's header
      // has none).
      //
      // It is the reference in the block's entry in the fork database
      // (doc/consensus/state-deltas.md, section 6), whatever the state
      // came from: a block this node ran or produced, or a snapshot. The
      // delta's file is not asked: it may be gone, and a state from a
      // snapshot never had one. A node without the reference neither runs
      // nor produces the next block (section 1, rule 6).
      std::optional<StateDeltaRef> deltaOf(const BlockHeaderState* block)
      {
         if (block->blockNum() < 2)
            return std::nullopt;
         auto id = block->blockId();
         if (auto pos = deltaRefs.find(id); pos != deltaRefs.end())
            return pos->second;
         // After a stop: the store
         auto stored = systemContext->sharedDatabase.getDeltaRef(*writer, id);
         if (!stored)
            throw std::runtime_error("this node has no reference of the state delta of block " +
                                     loggers::to_string(id));
         deltaRefs[id] = *stored;
         return stored;
      }

      // The block in its stored form (doc/consensus/block-sections.md,
      // section 11), for a peer that asked for blocks in parts: the row
      // it came in, else the row this node wrote or would write for it.
      // The parts are deflated once for a block, here or when it is
      // written, whichever is first.
      // \pre A fork switch is not required
      StoredRow getStored(const id_type& id)
      {
         if (auto pos = storedRows.find(id); pos != storedRows.end())
            return pos->second;
         if (auto pos = blocks.find(id); pos != blocks.end())
         {
            // (P: of the bytes the block came as, not of the block packed
            // again)
            auto row = std::make_shared<const std::vector<char>>(
                storedFromPacked(packedSignedBlockBlockBytes(psio::bytes(pos->second))));
            storedRows[id] = row;
            return row;
         }
         Database db{systemContext->sharedDatabase, head->revision};
         auto     session = db.startRead();
         if (auto row = db.kvGetRaw(DbId::blockLog, psio::encode(psio::key{}, getBlockNum(id))))
         {
            // (the id of the header's bytes as they lie in the row)
            if (storedBlockId(*row) == id)
               return std::make_shared<const std::vector<char>>(row->begin(), row->end());
         }
         return nullptr;
      }
      // \pre A fork switch is not required
      BlockHeader* get_head() const { return &head->info.header; }
      // \pre A fork switch is not required
      const BlockHeaderState*            get_head_state() const { return head; }
      std::optional<psio::shared_pssz<SignedBlock>> get(const id_type& id) const
      {
         auto pos = blocks.find(id);
         if (pos != blocks.end())
         {
            return pos->second;
         }
         else
         {
            Database db{systemContext->sharedDatabase, head->revision};
            auto     session  = db.startRead();
            auto     blockNum = getBlockNum(id);
            // The id of the row's header, from its bytes as they lie
            // there; the row is inflated only if it is the block asked
            // for
            std::optional<Block> block;
            if (auto row = db.kvGetRaw(DbId::blockLog, psio::encode(psio::key{}, blockNum)))
            {
               if (storedBlockId(*row) == id)
                  block = fromStored(*row);
            }
            if (block)
            {
               auto proof = db.kvGet<std::vector<char>>(DbId::blockProof, blockNum);
               return psio::shared_pssz<SignedBlock>(
                   SignedBlock{*block, proof ? *proof : std::vector<char>(), getBlockData(id)});
            }
            return std::nullopt;
         }
      }
      // \pre A fork switch is not required
      Checksum256 get_block_id(BlockNum num) const
      {
         auto iter = byBlocknumIndex.find(num);
         if (iter != byBlocknumIndex.end())
         {
            return iter->second;
         }
         else
         {
            Database db{systemContext->sharedDatabase, head->revision};
            auto     session = db.startRead();
            // The headers only: nothing of a row is inflated
            if (auto next = db.getBlockHeader(num + 1))
            {
               return next->previous;
            }
            else if (auto id = db.storedBlockId(num))
            {
               return *id;
            }
            else
            {
               return {};
            }
         }
      }
      // \pre A fork switch is not required
      std::optional<psio::shared_pssz<SignedBlock>> get_block_by_num(BlockNum num) const
      {
         auto iter = byBlocknumIndex.find(num);
         if (iter != byBlocknumIndex.end())
         {
            return get(iter->second);
         }
         else
         {
            Database db{systemContext->sharedDatabase, head->revision};
            auto     session = db.startRead();
            // (the block and its id from one read of the row: the id
            // from the header's bytes as they lie there)
            std::optional<Block> block;
            Checksum256          id;
            if (auto row = db.kvGetRaw(DbId::blockLog, psio::encode(psio::key{}, num)))
            {
               id    = storedBlockId(*row);
               block = fromStored(*row);
            }
            if (block)
            {
               auto proof = db.kvGet<std::vector<char>>(DbId::blockProof, num);
               return psio::shared_pssz<SignedBlock>(
                   SignedBlock{*block, proof ? *proof : std::vector<char>(), getBlockData(id)});
            }
            else
            {
               return std::nullopt;
            }
         }
      }
      // \pre id represents a known block
      auto get_prev_id(const id_type& id)
      {
         return (*get(id))->block().header().previous().unpack();
      }

      void setTerm(TermNum term) { currentTerm = term; }

      // \post fork switch needed
      // \post only blocks that are descendents of root will be considered
      // as the head block
      void set_subtree(const BlockHeaderState* root, const char* reason)
      {
         assert(root->info.header.term <= currentTerm);
         PSIBASE_LOG_CONTEXT_BLOCK(logger, root->info.header, root->blockId());
         if (root->invalid)
         {
            PSIBASE_LOG(logger, critical) << "Consensus failure: invalid block " << reason;
            throw consensus_failure{};
         }
         PSIBASE_LOG(logger, debug) << "Setting subtree " << reason;
         if (byOrderIndex.find(root->order()) == byOrderIndex.end())
         {
            // The new root is not a descendant of the current root.
            // refill the index with all blocks
            byOrderIndex.clear();
            for (const auto& [id, state] : states)
            {
               if (!state.invalid)
               {
                  byOrderIndex.insert({state.order(), id});
               }
            }
         }
         // Prune blocks that are not descendants of root
         std::set<Checksum256> ids;
         for (auto iter = byOrderIndex.begin(), end = byOrderIndex.end(); iter != end;)
         {
            if (iter->second == root->blockId() ||
                ids.find(states.find(iter->second)->second.info.header.previous) != ids.end())
            {
               ids.insert(iter->second);
               ++iter;
            }
            else
            {
               iter = byOrderIndex.erase(iter);
            }
         }
         assert(!byOrderIndex.empty());
      }

      void blacklist_subtree(BlockHeaderState* root)
      {
         assert(!root->invalid);
         root->invalid = true;
         if (byOrderIndex.find(root->order()) == byOrderIndex.end())
         {
            // The block is not a candidate itself: fork choice is confined
            // to the descendants of a later block (set_subtree: a block that
            // later headers made irreversible before this one was executed).
            // Everything on it is invalid all the same, that block too;
            // nothing is left to choose, and async_switch_fork ends with a
            // consensus failure. (Before: nothing was removed, and
            // async_switch_fork chose the same block and executed this one
            // again, without end.) The Rust node: ForkDb::blacklist_subtree.
            //
            // An id begins with its block number, so `states` holds a block
            // after the block it is on.
            for (auto iter = states.lower_bound(root->blockId()), end = states.end(); iter != end;
                 ++iter)
            {
               auto prev = states.find(iter->second.info.header.previous);
               if (prev != states.end() && prev->second.invalid)
                  iter->second.invalid = true;
            }
            std::erase_if(byOrderIndex,
                          [&](const auto& entry)
                          {
                             auto state = states.find(entry.second);
                             return state != states.end() && state->second.invalid;
                          });
            return;
         }
         for (auto iter = byOrderIndex.find(root->order()), end = byOrderIndex.end(); iter != end;)
         {
            auto current = states.find(iter->second);
            auto prev    = states.find(current->second.info.header.previous);
            if (prev != states.end() && prev->second.invalid)
            {
               current->second.invalid = true;
            }
            if (current->second.invalid)
            {
               iter = byOrderIndex.erase(iter);
            }
            else
            {
               ++iter;
            }
         }
      }

      template <typename F, typename Accept>
      void async_switch_fork(F&& callback, Accept&& on_accept_block)
      {
         auto original_head = head;
         while (true)
         {
            auto pos =
                byOrderIndex.lower_bound(std::tuple(currentTerm + 1, BlockNum(0), Checksum256{}));
            if (pos == byOrderIndex.begin())
            {
               PSIBASE_LOG(logger, critical) << "Consensus failure: failed to switch forks, "
                                                "because there is no viable head block";
               throw consensus_failure{};
            }
            --pos;
            auto new_head = get_state(pos->second);
            // Also consider the block currently being built, if it exists
            if (blockContext)
            {
               if (  // We should always abandon an unbooted chain
                   !blockContext->needGenesisAction &&
                   // If the previous head block is no longer viable, we need
                   // to abort the pending block regardless of block ordering.
                   byOrderIndex.find(original_head->order()) != byOrderIndex.end() &&
                   // The block id of the pending block is still unknown.  Only
                   // keep the pending block if it is definitely better than new_head.
                   new_head->order() < std::tuple(blockContext->current.header.term,
                                                  blockContext->current.header.blockNum,
                                                  Checksum256{}))
               {
                  if (original_head != head)
                  {
                     bool res = trySetHead(original_head, std::forward<Accept>(on_accept_block));
                     // We were already on this fork, so we know that it's definitely good.
                     assert(res);
                  }
                  return;
               }
            }
            if (trySetHead(new_head, std::forward<Accept>(on_accept_block)))
               break;
         }
         if (head != original_head)
         {
            // Says nothing if the head is the last block published
            uiEventsHeadIs();
            callback(head->info);
         }
      }
      template <typename Accept>
      bool trySetHead(BlockHeaderState* new_head, Accept&& on_accept_block)
      {
         if (head == new_head)
            return true;
         if (new_head->blockNum() < head->blockNum())
         {
            if (new_head->blockNum() < commitIndex)
            {
               PSIBASE_LOG_CONTEXT_BLOCK(logger, new_head->info.header, new_head->blockId());
               PSIBASE_LOG(logger, critical)
                   << "Consensus failure: multiple conflicting forks confirmed";
               throw consensus_failure{};
            }
            byBlocknumIndex.erase(byBlocknumIndex.find(new_head->blockNum() + 1),
                                  byBlocknumIndex.end());
         }
         auto id = new_head->blockId();
         for (auto i = new_head->blockNum(); i > head->blockNum(); --i)
         {
            byBlocknumIndex.insert({i, id});
            id = get_prev_id(id);
         }
         for (auto iter = byBlocknumIndex.upper_bound(
                       std::min(new_head->blockNum(), head->blockNum())),
                   begin = byBlocknumIndex.begin();
              ;)
         {
            assert(iter != begin);
            --iter;
            if (iter->second == id)
            {
               if (execute_fork(iter, byBlocknumIndex.end(), on_accept_block))
               {
                  head = new_head;
                  assert(!!head->revision);
                  publishHealthHead(head);
                  return true;
               }
               else
               {
                  return false;
               }
            }
            if (iter->first <= commitIndex)
            {
               PSIBASE_LOG_CONTEXT_BLOCK(logger, new_head->info.header, new_head->blockId());
               PSIBASE_LOG(logger, critical)
                   << "Consensus failure: multiple conflicting forks confirmed";
               throw consensus_failure{};
            }
            iter->second = id;
            id           = get_prev_id(id);
         }
      }
      // TODO: somehow prevent poisoning the cache if a malicious peer
      // sends a correct block with the wrong signature.
      Claim validateBlockSignature(BlockHeaderState* prev, const BlockInfo& info, const auto& sig)
      {
         auto         listed = prev->getNextListed();
         BlockContext verifyBc(*systemContext, std::move(listed.revision));
         VerifyProver prover{verifyBc, std::move(listed.services), psio::value_of(sig)};
         auto         claim = prev->getNextProducerClaim(info.header.producer);
         if (!claim)
         {
            throw std::runtime_error("Invalid producer for block");
         }
         prover.prove(BlockSignatureInfo(info), *claim);
         return std::move(*claim);
      }
      // The key a commit to a delta set is signed with, in a block that
      // follows `prev` (doc/consensus/delta-set-attestation.md, C1): the
      // producer's key in the set the block is made under, and in the
      // next set if it is in that one only. The twin of
      // delta_commit_claim in rust/node/psinode-native/src/fork_db.rs.
      static std::optional<Claim> deltaCommitClaim(const BlockHeaderState& prev,
                                                   AccountNumber           producer)
      {
         std::optional<Claim> next;
         if (prev.nextProducers)
            next = prev.nextProducers->getClaim(producer);
         if (prev.endsJointConsensus())
            return next;
         if (auto claim = prev.producers->getClaim(producer))
            return claim;
         return next;
      }
      // C1: the signature of a commit to a delta set, by the verify
      // service of the producer's claim, in the auth revision of the
      // block before
      void validateDeltaCommitSignature(BlockHeaderState* prev, const DeltaCommit& commit)
      {
         auto claim = deltaCommitClaim(*prev, commit.producer);
         if (!claim)
            throw std::runtime_error("delta commit of " + commit.producer.str() +
                                     ": not a producer of this block");
         auto         listed = prev->getNextListed();
         BlockContext verifyBc(*systemContext, std::move(listed.revision));
         VerifyProver prover{verifyBc, std::move(listed.services), commit.proof};
         try
         {
            prover.prove(deltaCommitSigned(commit.producer, commit.through, commit.commit),
                         *claim);
         }
         catch (std::exception& e)
         {
            throw std::runtime_error("delta commit of " + commit.producer.str() + " for block " +
                                     std::to_string(commit.through) +
                                     ": its signature does not verify: " + e.what());
         }
      }
      // TODO: this can run concurrently.
      std::vector<BlockContext::ProofsChecked> validateTransactionSignatures(
          BlockContext&           bc,
          const Block&            b,
          const ConstRevisionPtr& revision)
      {
         // (the one function of this door, which the tester asks too and
         // a test can: BlockContext.hpp)
         return psibase::validateTransactionSignatures(*systemContext, bc, b, revision);
      }
      // \pre the state of prev has been set
      bool execute_block(BlockHeaderState* prev, BlockHeaderState* state, auto&& on_accept_block)
      {
         std::error_code ec{};
         if (!state->revision)
         {
            BlockContext ctx(*systemContext, prev->revision, writer, false);
            ctx.keepUiEvents = true;
            auto blockPtr    = *get(state->blockId());
            PSIBASE_LOG_CONTEXT_BLOCK(blockLogger, state->info.header, state->blockId());
            try
            {
               using clock    = std::chrono::steady_clock;
               const auto t0  = clock::now();
               auto claim = validateBlockSignature(prev, state->info, blockPtr->signature());
               // The header must name this node's delta of the block before
               // (doc/consensus/state-deltas.md, section 1, rule 5)
               if (stateDeltas)
               {
                  ctx.makeDelta     = true;
                  ctx.previousDelta = deltaOf(prev);
               }
               auto block = blockPtr->block().unpack();
               // C1 (doc/consensus/delta-set-attestation.md, section 9),
               // by every node that runs the block: the block's own
               // signature does not cover how its commits are signed.
               // They are few: at most one a producer.
               if (block.deltaCommits)
                  for (const auto& commit : *block.deltaCommits)
                     validateDeltaCommitSignature(prev, commit);
               ctx.start(std::move(block));
               // A block that came in parts is written in those parts
               if (auto row = storedRows.find(state->blockId()); row != storedRows.end())
                  ctx.storedRow = row->second;
               // P: a block that came whole is written as the bytes that
               // came: the row's header and parts are those of the block's
               // bytes, none is packed again. (A block read back from the
               // block log to be run again was packed by this node.)
               if (!ctx.storedRow)
                  ctx.storedRow = std::make_shared<const std::vector<char>>(
                      storedFromPacked(packedSignedBlockBlockBytes(psio::bytes(blockPtr))));
               const auto t1 = clock::now();
               // (what each check left, in the block's order: the run of
               // the block's transactions takes them by position)
               auto       checked = validateTransactionSignatures(ctx, ctx.current, prev->revision);
               const auto t2 = clock::now();
               ctx.execAllInBlock(std::move(checked));
               const auto t3 = clock::now();
               auto [newRevision, id] = ctx.writeRevision(FixedProver(blockPtr->signature().unpack()), claim,
                                                          state->getProdsAuthRevision());
               // The row that was written is the one that is sent
               storedRows[state->blockId()] = ctx.storedRow;
               // The delta's file is written before the block can be head
               if (stateDeltas)
                  keepDelta(id, ctx);
               // Where validating a block spends its time. Checking the
               // transactions' signatures and executing them are separate
               // passes; a node that trusts a block's signatures already
               // (replaying its own log, say) would need only the second.
               if (!ctx.current.transactions.empty())
               {
                  auto ms = [](auto d)
                  { return std::chrono::duration<double, std::milli>(d).count(); };
                  PSIBASE_LOG(blockLogger, info)
                      << "Validated block: " << ctx.current.transactions.size() << " transactions, "
                      << ctx.transactionBytes << " bytes; block signature " << ms(t1 - t0)
                      << " ms, transaction signatures " << ms(t2 - t1) << " ms, execution "
                      << ms(t3 - t2) << " ms, commit " << ms(clock::now() - t3) << " ms";
               }
               // TODO: diff header fields
               check(id == state->blockId(), "blockId does not match");
               state->revision = newRevision;
               // Node-local statistics (gofractally/psibase#2396): this
               // thread's own block of counters. No lock, nothing another
               // thread writes, no allocation.
               health::blockApplied(
                   state->blockNum(),
                   static_cast<std::uint64_t>(
                       std::chrono::duration_cast<std::chrono::microseconds>(clock::now() - t0)
                           .count()),
                   blockPtr.size(), ctx.current.transactions.size());
               // For execute_fork, which makes the block the head
               executedUiEvents = ctx.takeUiEvents(id);

               try
               {
                  on_accept_block(state);
               }
               catch (std::exception& e)
               {
                  PSIBASE_LOG(blockLogger, error)
                      << "on_accept_block needs to handle any errors, but it failed with: "
                      << e.what();
               }
               PSIBASE_LOG(blockLogger, info) << "Accepted block";
            }
            catch (std::exception& e)
            {
               PSIBASE_LOG(blockLogger, warning) << e.what();
               return false;
            }
         }
         return true;
      }
      // TODO: run this in a separate thread and make it interruptable
      bool execute_fork(auto iter, auto end, auto&& on_accept_block)
      {
         if (iter != end)
         {
            auto* prev = get_state(iter->second);
            assert(prev->revision);
            ++iter;
            for (; iter != end; ++iter)
            {
               BlockHeaderState* nextState = get_state(iter->second);
               if (!execute_block(prev, nextState, on_accept_block))
               {
                  byBlocknumIndex.erase(iter, end);
                  blacklist_subtree(nextState);
                  head = prev;
                  return false;
               }
               systemContext->sharedDatabase.setHead(*writer, nextState->revision);
               releaseHeldSends(nextState);
               publishHealthHead(nextState);
               publishUiEvents(nextState);
               prev = nextState;
            }
         }
         return true;
      }
      // Node-local statistics (gofractally/psibase#2396): the head and the
      // irreversible block for the health sampler, written to the chain
      // thread's own gauges, each only if it changed. A few loads of a
      // line this thread owns when nothing did.
      void publishHealthHead(const BlockHeaderState* state)
      {
         auto seconds = std::chrono::duration_cast<std::chrono::seconds>(
                            state->info.header.time.time_since_epoch())
                            .count();
         health::Counters::global().setHead(
             state->blockId() != Checksum256{}, state->blockNum(),
             static_cast<std::uint32_t>(std::clamp<std::int64_t>(seconds, 0, 0xffffffffll)),
             commitIndex);
      }
      // UI events (gofractally/psibase#2311). A block's events are given
      // to the node's hub once the block is the head, so that state read
      // after seeing them is at least as new as they are.
      //
      // The events of the block execute_block ran last. A block that was
      // executed earlier (a fork that is switched back to) has none: its
      // subscribers are told to read their state again.
      std::unique_ptr<UiEventBlock> executedUiEvents;
      void publishUiEvents(const BlockHeaderState* state)
      {
         auto events = std::move(executedUiEvents);
         if (auto& hub = systemContext->uiEvents)
         {
            if (events && events->blockId == state->blockId())
            {
               BlockContext::addBlockEvent(*events, state->info.header);
               hub->publish(std::move(events));
            }
            else
               hub->headChanged(state->blockNum(), state->blockId());
         }
      }
      // `state` was just published as the head. What services sent from
      // the block callback of a block on its chain was kept until now
      // (Sockets::holdForBlock) and is sent; what was kept for another
      // block at or below it is lost (gofractally/psibase#2419).
      void releaseHeldSends(const BlockHeaderState* state)
      {
         releaseHeldSends(state->blockNum(), state->blockId());
      }
      void releaseHeldSends(BlockNum headNum, const Checksum256& headId)
      {
         auto& sockets = systemContext->sockets;
         if (!sockets || !sockets->blockHoldSize())
            return;
         sockets->releaseBlockHold(*writer, headNum,
                                   [&](BlockNum num)
                                   {
                                      if (num == headNum)
                                         return headId;
                                      auto iter = byBlocknumIndex.find(num);
                                      return iter == byBlocknumIndex.end() ? Checksum256{}
                                                                           : iter->second;
                                   });
      }
      // The head is `head`, however it got there
      void uiEventsHeadIs()
      {
         if (auto& hub = systemContext->uiEvents)
            hub->headChanged(head->blockNum(), head->blockId());
      }
      LightHeaderState light_validate()
      {
         return LightHeaderState{systemContext, get_state(get_block_id(commitIndex))};
      }
      void push_light_header(LightHeaderState&                         state,
                             const psio::shared_pssz<SignedBlock>& block,
                             auto&                                     consensus)
      {
         state.push(systemContext, writer, block, consensus);
      }
      std::optional<BlockNum> get_next_light_header_num(BlockNum           prev,
                                                        const Checksum256& snapshotId)
      {
         // If the snapshot is in joint consensus, send all the headers after
         // the new producers were set.
         {
            auto revision = systemContext->sharedDatabase.getRevision(*writer, snapshotId);
            auto status   = getStatus(revision);
            if (status.consensus.next && status.consensus.next->blockNum <= prev)
            {
               return prev + 1;
            }
         }
         Database database{systemContext->sharedDatabase, systemContext->sharedDatabase.getHead()};
         auto     session = database.startRead();
         auto prefixLen = psio::key_size(consensusChangePrefix());
         auto key       = psio::encode(psio::key{}, consensusChangeKey(prev + 1));
         if (auto row = database.kvLessThanRaw(ConsensusChangeRow::db, key, prefixLen))
         {
            auto value = psio::from_pssz<ConsensusChangeRow>(row->value);
            if (value.start > prev)
               return value.start;
            if (value.commit > prev)
               return value.commit;
            if (value.end > prev)
               return value.end;
         }
         if (auto row = database.kvGreaterEqualRaw(ConsensusChangeRow::db, key, prefixLen))
         {
            auto value = psio::from_pssz<ConsensusChangeRow>(row->value);
            return value.start;
         }
         return {};
      }
      SnapshotLoader start_snapshot(std::unique_ptr<LightHeaderState>&& state,
                                    const Checksum256&                  blockId)
      {
         if (getBlockNum(blockId) > state->prevBlockNum)
         {
            state->maybeAdvance();
         }
         return SnapshotLoader(std::move(state), blockId);
      }
      void add_to_snapshot(SnapshotLoader&                  loader,
                           DbId                             db,
                           std::vector<char>                low,
                           std::vector<char>                high,
                           const std::vector<SnapshotItem>& rows)
      {
         loader.add(systemContext, writer, db, std::move(low), std::move(high), rows);
      }
      // Checks the signatures that come with a snapshot: each one valid and
      // by a producer of `producers`, and together from at least the weak
      // threshold of them.
      //
      // The threshold is a number of distinct producers, so they are
      // counted, not the signatures: one producer's signature repeated must
      // not verify a snapshot. No order is required. The list is the
      // SnapshotRow of the sender, which holds the signatures in the order
      // they arrived (on_state_checksum, on_state_signature), or in the
      // order of a snapshot file, where a producer can also appear twice
      // (psibase create-snapshot -s). load-snapshot counts the same way.
      void verifySnapshotSignatures(const ProducerSet&                           producers,
                                    const snapshot::StateChecksum&               hash,
                                    const std::vector<snapshot::StateSignature>& signatures)
      {
         snapshot::StateSignatureInfo preimage{hash};
         std::vector<AccountNumber>   signers;
         for (const auto& sig : signatures)
         {
            check(!!producers.getIndex(sig.account, sig.claim),
                  "Not a producer " + sig.account.str());
            verify(producers.authState->listed(), preimage, sig.claim, sig.rawData);
            signers.push_back(sig.account);
         }
         std::sort(signers.begin(), signers.end());
         signers.erase(std::unique(signers.begin(), signers.end()), signers.end());
         check(signers.size() >= producers.weak_threshold(), "Not enough signatures on snapshot");
      }
      // The time of the block that a snapshot which has all its rows is
      // the state of, as that state says it. The state is not verified
      // yet (apply_snapshot holds it to the signed checksum and to the
      // block's id): its status row is a peer's bytes, and is read as
      // such, not as a row of this node's database (getStatus, kvGet,
      // which trust what they read). None if the snapshot is not whole or
      // has no status row with a head: apply_snapshot refuses those.
      std::optional<BlockTime> snapshot_block_time(const SnapshotLoader& loader) const
      {
         if (!loader.complete() || !loader.revision)
            return {};
         Database   db{systemContext->sharedDatabase, loader.revision};
         auto       session = db.startRead();
         const auto row     = db.kvGetRaw(StatusRow::db, psio::encode(psio::key{}, statusKey()));
         if (!row)
            return {};
         if (!psio::validate_pssz<StatusRow>(*row).ok())
            throw std::runtime_error("The status row of the snapshot is not a status row");
         const auto status = psio::from_pssz<StatusRow>(psio::trusted{*row});
         if (!status.head)
            return {};
         return status.head->header.time;
      }
      // \post fork switch needed to execute any post-snapshot blocks
      // returns the state for the snapshot or nullptr if the snapshot was not ignored.
      BlockHeaderState* apply_snapshot(SnapshotLoader&&                             loader,
                                       snapshot::StateChecksum                      hash,
                                       const std::vector<snapshot::StateSignature>& signatures)
      {
         check(loader.complete(), "Incomplete snapshot");
         // THE HEAD CHECK COMES FIRST: the state that came has a head, the
         // head's header has the root of the deployment tree and is the
         // header of the head's id, and the state's root row names that
         // root (doc/consensus/deployment-directory.md, 7.3). Two rows
         // are read, before any signature is verified and before the
         // state is hashed: a peer cannot have this node do that work for
         // a snapshot one row refuses. The state is this node's own rows
         // with the snapshot's put on top of them, so it is a plain
         // refusal, laid to what came. From here to where this state is
         // written as the state of its block nothing writes a row of it.
         (void)takenStatus(loader.revision);
         // verify signatures
         PSIBASE_LOG(logger, info)
             << "Verifying snapshot with producers: " << *loader.validator->producers;
         verifySnapshotSignatures(*loader.validator->producers, hash, signatures);
         // verify hash
         auto revision   = loader.revision;
         check(hash.isCanonical(), "State checksum is not in its one form");
         // A state does not hold what names the delta of its head: the
         // checksum's word for it is under the signatures verified above
         // (doc/consensus/state-deltas.md, section 6a, 9)
         auto actualHash =
             BuildStateChecksum{revision, systemContext->sharedDatabase, hash.headDelta}();
         check(actualHash == hash, "State checksum does not match");
         // THE LIMITS OF THE STATE: its two rows of limits, and the limits
         // for proofs its consensus announces, are held to what a block
         // could have written (verifyStateLimits). The rows were stored as
         // they came. The state is the one the producers signed by now;
         // whether this node runs code under its limits is the node's own
         // to say, and it says so here, before anything of the snapshot
         // is its own.
         {
            Database state{systemContext->sharedDatabase, revision};
            auto     reading = state.startRead();
            verifyStateLimits(state);
         }
         // A node that has state deltas holds the header of the next block
         // to this, and names it in the next block it produces: without
         // it the snapshot is refused
         if (stateDeltas && !hash.headDelta && getBlockNum(loader.blockId) >= 2)
            throw std::runtime_error("The snapshot does not name the state delta of its head");
         // The node's light records and the rows of its own database
         // that the headers the snapshot came with gave (each passed the
         // light check). The first block that was sent must be this
         // chain's, and a node must not end up without one. They are
         // written below, when the snapshot is applied, and not before: a
         // snapshot that is refused or not needed leaves nothing
         // (gofractally/psibase#2503).
         auto records = std::move(loader.validator->records);
         loader.validator->records = {};
         // The last header given, if it is the snapshot's block or the
         // one before it, is that block or the one it builds on.
         if (const auto status = takenStatus(revision); loader.validator->lastHeader && status.head)
         {
            const auto& [last, lastId] = *loader.validator->lastHeader;
            const auto& head           = *status.head;
            const bool  linked =
                last == head.header.blockNum
                    ? lastId == head.blockId
                    : !(last + 1 == head.header.blockNum && lastId != head.header.previous);
            if (!linked)
               throw std::runtime_error(std::string(snapshotHeaderDoesNotLink) +
                                        std::to_string(last));
         }
         if (records.firstBlock)
         {
            check(readLightHeader(*records.firstBlock).blockId == takenStatus(revision).chainId,
                  "The first block that came with the snapshot is not the first block of "
                  "the chain");
         }
         else
         {
            check(!!lightRecord(DbId::firstBlock, 2),
                  "The snapshot came without the first block of the chain");
         }
         // Load state
         auto id              = loader.blockId;
         auto [pos, inserted] = states.try_emplace(id, systemContext, std::move(loader));
         if (id != pos->second.blockId())
         {
            states.erase(pos);
            throw std::runtime_error("Wrong id in snapshot: " + loggers::to_string(id) +
                                     " != " + loggers::to_string(pos->second.blockId()));
         }
         if (!inserted)
         {
            if (pos->second.revision)
               // We've already executed the block. The snapshot isn't needed
               return nullptr;
            else if (pos->second.invalid)
            {
               PSIBASE_LOG_CONTEXT_BLOCK(logger, pos->second.info.header, pos->second.info.blockId);
               PSIBASE_LOG(logger, critical) << "Received verified snapshot for invalid block";
               throw consensus_failure{};
            }
            else
               pos->second.revision = revision;
         }
         else if (pos->second.blockNum() < commitIndex)
         {
            states.erase(pos);
            return nullptr;
         }
         currentTerm = std::max(currentTerm, pos->second.info.header.term);
         set_subtree(&pos->second, "received snapshot");
         // The reference of the head's delta is what the snapshot's
         // checksum says. A peer has the bytes; this node names them.
         std::optional<StateDeltaRef> headDelta;
         if (stateDeltas && hash.headDelta)
            headDelta = deltaRefs[id] = *hash.headDelta;
         {
            Database database{systemContext->sharedDatabase, revision};
            auto     session = database.startWrite(writer);
            // The stored revision is the block's entry in the fork database:
            // the loaded state, the light tree made from it, and the
            // reference of the head's delta (section 6a, rule 9: written
            // with the entry, before the head moves to it).
            revision             = database.writeRevision(session, id, headDelta);
            pos->second.revision = revision;
         }
         systemContext->sharedDatabase.setHead(*writer, revision);
         head = &pos->second;
         releaseHeldSends(head);
         uiEventsHeadIs();
         // Do not call commit(). It tries to step forward over blocks that
         // we don't have.
         commitIndex = head->blockNum();
         publishHealthHead(head);
         byBlocknumIndex.clear();
         byBlocknumIndex.insert({head->blockNum(), head->blockId()});
         // Record the snapshot
         SnapshotRow snapshotRow{id, SnapshotRow::Item{hash, signatures}};
         systemContext->sharedDatabase.kvPutSubjective(*writer, SnapshotRow::db,
                                                       psio::to_key(snapshotRow.key()),
                                                       psio::to_pssz(snapshotRow));
         logStart = head->blockNum();
         LogTruncateRow logTruncateRow{logStart};
         systemContext->sharedDatabase.kvPutSubjective(*writer, LogTruncateRow::db,
                                                       psio::to_key(logTruncateRow.key()),
                                                       psio::to_pssz(logTruncateRow));
         writePendingLightRecords(records);
         return head;
      }
      // Writes PendingLightRecords::ownRows: called when the snapshot the
      // headers came with is verified and applied (apply_snapshot), or
      // the proof they are a part of holds (net::verifyDeltaProof). The
      // twin of write_pending_own_rows in
      // rust/node/psinode-native/src/fork_db_light_records.rs.
      void writePendingOwnRows(const PendingLightRecords& records)
      {
         for (const auto& [key, value] : records.ownRows)
            systemContext->sharedDatabase.kvPutSubjective(*writer, DbId::nativeSubjective, key,
                                                          value);
      }
      // The records a light validator derived, written when the snapshot
      // its headers led to has been verified and applied.
      void writePendingLightRecords(const PendingLightRecords& records)
      {
         writePendingOwnRows(records);
         if (records.firstBlock)
            putLightRecord(DbId::firstBlock, 2, *records.firstBlock);
         for (const auto& record : records.changes)
         {
            putLightRecord(DbId::producerChange, record.start, psio::to_pssz(record));
            if (record.proofKind == ProducerChangeRecord::blockConfirm)
            {
               putLightRecord(DbId::blockConfirm, record.commit, record.proof);
               keptConfirms().insert(record.commit);
            }
         }
         awaitingRevealSet.reset();
      }
      Checksum256 get_last_snapshot_id()
      {
         Database db(systemContext->sharedDatabase, systemContext->sharedDatabase.getHead());
         auto     session = db.startRead();
         auto key       = psio::encode(psio::key{}, snapshotPrefix());
         auto prefixLen = key.size();
         for (auto row = db.kvMaxRaw(DbId::nativeSubjective, key); row;
              row      = db.kvLessThanRaw(DbId::nativeSubjective, key, prefixLen))
         {
            std::span<const char> bytes = row->value;
            if (!psio::validate_pssz<SnapshotRow>(bytes).ok())
               throw std::runtime_error("SnapshotRow has invalid format");
            auto value = psio::pssz_view<SnapshotRow>(bytes);
            if (value.state())
            {
               auto        id       = value.id().unpack();
               auto        revision = systemContext->sharedDatabase.getRevision(*writer, id);
               auto        status   = getStatus(revision);
               ProducerSet producers(status.consensus.current.data);
               if (value.state()->signatures().size() >= producers.weak_threshold())
               {
                  return id;
               }
               else
               {
                  PSIBASE_LOG(logger, debug)
                      << "Snapshot " << loggers::to_string(value.id().unpack())
                      << " cannot be sent because it does not have enough producer signatures "
                      << value.state()->signatures().size() << "/" << producers.size();
               }
            }
            else
            {
               PSIBASE_LOG(logger, debug)
                   << "Snapshot " << loggers::to_string(value.id().unpack())
                   << " cannot be sent, because its checksum is not available";
            }
            key.assign(row->key.begin(), row->key.end());
         }
         return Checksum256{};
      }
      SnapshotSender send_snapshot(const Checksum256& id)
      {
         return SnapshotSender(systemContext,
                               systemContext->sharedDatabase.getRevision(*writer, id));
      }
      SnapshotRow get_snapshot_info(const Checksum256& id)
      {
         auto row = systemContext->sharedDatabase.kvGetSubjective(*writer, SnapshotRow::db,
                                                                  psio::to_key(snapshotKey(id)));
         if (!row)
            return SnapshotRow{id};
         return psio::from_pssz<SnapshotRow>(*row);
      }
      BlockHeaderState* get_state(const id_type& id)
      {
         auto pos = states.find(id);
         if (pos != states.end())
         {
            return &pos->second;
         }
         else
         {
            return nullptr;
         }
      }
      bool is_complete_chain(const id_type& id) { return get_state(id) != nullptr; }
      std::pair<std::shared_ptr<ProducerSet>, std::shared_ptr<ProducerSet>> getProducers()
      {
         if (head->endsJointConsensus())
         {
            return {head->nextProducers, nullptr};
         }
         else
         {
            return {head->producers, head->nextProducers};
         }
      }
      bool commit(BlockNum num)
      {
         auto newCommitIndex = std::max(std::min(num, head->blockNum()), commitIndex);
         auto result         = newCommitIndex != commitIndex;
         if (result)
            PSIBASE_LOG(logger, debug) << "Committing block " << newCommitIndex;
         if (result)
            settleBlockDataLeft();
         for (auto i = commitIndex; i < newCommitIndex; ++i)
         {
            auto id    = get_block_id(i);
            auto state = get_state(id);
            // The block's stored consensus data is settled (for the
            // block that was irreversible already it was, when it became
            // so, below: a row that stands is not checked again).
            settleBlockData(state);
            // C8: the set a block reveals is attested when the block is
            // irreversible
            if (state->info.header.deltaSet)
               deltaSetsAttested.emplace_back(state->blockNum(), *state->info.header.deltaSet);
            onCommitFn(state);
         }
         // The node's records for a light client: one pass over the blocks
         // that are irreversible from now on (LightRecords below).
         for (auto i = commitIndex + 1; i <= newCommitIndex; ++i)
         {
            if (auto state = get_state(get_block_id(i)))
            {
               // The row of the block that becomes irreversible now is
               // settled before the block's record is written: a record
               // has a confirm only from a row that passed the check
               // (recordIrreversible). (The blocks before it were settled
               // above.)
               if (i == newCommitIndex)
                  settleBlockData(state);
               recordIrreversible(state);
            }
         }
         if (newCommitIndex != commitIndex)
         {
            pruneConfirms(newCommitIndex);
            // (Blocks below the irreversible one, and blocks of forks
            // that were left behind. The mark of the irreversible block
            // itself stays: its row is looked at once more at the next
            // commit, and stands.)
            std::erase_if(verifiedBlockData, [&](const Checksum256& id)
                          { return getBlockNum(id) < newCommitIndex; });
         }
         // ensure that only descendants of the committed block
         // are considered when searching for the best block.
         // The subtree should not be changed if it is already ahead
         // of the committed block.
         if (std::get<1>(byOrderIndex.begin()->first) < newCommitIndex)
         {
            // no error is possible, because the committed block is in the
            // current chain.
            set_subtree(get_state(get_block_id(newCommitIndex)), "commitIndex");
         }
         commitIndex = newCommitIndex;
         // Node-local statistics: the irreversible block, if it changed
         health::Counters::global().setIrreversible(commitIndex);
         return result;
      }

      // A block that needs a proof of irreversibility (it ends a change of
      // producers) is not passed on without one, and the proof is not part
      // of the block. It used to be written only when the block became
      // irreversible here (commit): a node stopped before that came back
      // holding the block without its proof, sent it so, and was refused
      // ("Missing irreversibility proof"). So the proof is written when
      // the block is accepted or made. Only a proof this node verified, or
      // made, is in the block it holds. The Rust node: keep_proof.
      // (gofractally/psibase#2469)
      void keepProof(const BlockHeaderState* state)
      {
         if (!state->needsIrreversibleSignature())
            return;
         auto pos = blocks.find(state->blockId());
         if (pos == blocks.end() || !pos->second->auxConsensusData())
            return;
         // (the data the block came with was verified as it came: this is
         // called for nothing else)
         const Checksum256 id  = state->blockId();
         std::vector<char> aux = *pos->second->auxConsensusData().unpack();
         auto              row = getBlockData(id);
         if (!row)
            setVerifiedBlockData(id, std::move(aux));
         else if (*row == aux)
            verifiedBlockData.insert(id);
         // Another row: left if it passes the check, replaced if not.
         else if (!verifiedBlockData.contains(id) &&
                  checkBlockData(state, *row) == RowCheck::fails)
            setVerifiedBlockData(id, std::move(aux));
      }

      // Whether the node holds this block without a proof of
      // irreversibility
      bool lacksProof(const Checksum256& id) const
      {
         auto pos = blocks.find(id);
         return pos != blocks.end() && !pos->second->auxConsensusData();
      }

      // The block is held without a proof, and `b` is the same block with
      // one that the caller verified: the copy with the proof is the one
      // kept. A copy without a proof never takes the place of one with.
      void takeProof(const BlockHeaderState* state, const psio::shared_pssz<SignedBlock>& b)
      {
         auto pos = blocks.find(state->blockId());
         if (pos == blocks.end() || pos->second->auxConsensusData() || !b->auxConsensusData())
            return;
         pos->second = b;
         keepProof(state);
      }

      // The block the node holds is held, and sent on, without the
      // consensus data it came with: the block's and the signature's
      // bytes as they came, in a record of those two
      // (packedSignedBlockWithoutData). The Rust node: drop_block_data.
      // (gofractally/psibase#2504)
      void dropBlockData(const Checksum256& id)
      {
         auto pos = blocks.find(id);
         if (pos == blocks.end() || !pos->second->auxConsensusData())
            return;
         pos->second = psio::shared_pssz<SignedBlock>(
             packedSignedBlockWithoutData(psio::bytes(pos->second)));
      }

      // ── The consensus data the node stores for its blocks ────────────────
      // (gofractally/psibase#2503; the Rust node: fork_db.rs,
      // set_block_data_verify to check_block_data_at_start, and
      // rust/node/psinode/SNAPSHOT-AND-BLOCKLOG.md, which has the table.)

      // The check a row of consensus data stored under a block's id is
      // held to (bft.hpp, verifyBlockDataOf): exactly a BlockConfirm; of a
      // block from the row's block's commitNum to the row's block; signed
      // by the producers, and the next producers, of the row's block's own
      // state, over the id of the block of that number in the row's
      // block's own ancestry. Under CFT no data passes. It throws if the
      // data does not pass, and returns the number of the block the data
      // confirms.
      using BlockDataVerifyFn =
          std::function<BlockNum(const BlockHeaderState*, std::span<const char>)>;
      void onBlockDataVerify(BlockDataVerifyFn fn) { blockDataVerifyFn = std::move(fn); }

      // What the check of a row of consensus data answered (checkBlockData)
      enum class RowCheck
      {
         holds,
         // The check answered no.
         fails,
         // This node could not run the check: nothing is known of the row.
         notRun,
      };

      // Holds `data`, as the row of the block of `state`, to the check.
      // Nothing: no check is installed (a fork database without a node),
      // and rows are left as they are. A row FAILS only where the check
      // answers no; where this node could not run the check (a failure of
      // its own: blockDataNotChecked) the answer is notRun. The Rust
      // node: check_block_data.
      std::optional<RowCheck> checkBlockData(const BlockHeaderState* state,
                                             std::span<const char>   data)
      {
         if (!blockDataVerifyFn)
            return {};
         ++blockDataCheckCount;
         try
         {
            takeBlockDataFault();
            blockDataVerifyFn(state, data);
            return RowCheck::holds;
         }
         catch (std::exception&)
         {
            if (blockDataNotChecked(state, "its stored consensus data was not checked",
                                    std::current_exception()))
               return RowCheck::notRun;
            return RowCheck::fails;
         }
      }

      // Whether what a check of the consensus data of the block of `state`
      // ended with is a failure of this node's own and so no answer about
      // the data: the engine, a timeout, work put off, memory, the store
      // (IndexThreads.hpp, isNodeFailure: the closed list). Such a failure
      // is logged and counted here, and the caller leaves the data as not
      // checked. The Rust node: block_data_not_checked. There a failure
      // of the store stops the node, as it does anywhere. This node has
      // no such stop yet (gofractally/psibase#2500): for it too the data
      // is left as not checked, and the line is an error.
      bool blockDataNotChecked(const BlockHeaderState*   state,
                               std::string_view          what,
                               const std::exception_ptr& error)
      {
         if (!isNodeFailure(error))
            return false;
         bool        store = false;
         std::string why;
         try
         {
            std::rethrow_exception(error);
         }
         catch (const StoreFailure& e)
         {
            store = true;
            why   = e.what();
         }
         catch (const std::exception& e)
         {
            why = e.what();
         }
         const std::string line = "block " + std::to_string(state->blockNum()) + " " +
                                  loggers::to_string(state->blockId()) + ": " +
                                  std::string(what) +
                                  ", this node could not run the check: " + why;
         if (store)
            PSIBASE_LOG(logger, error) << line;
         else
            PSIBASE_LOG(logger, warning) << line;
         ++blockDataChecksPutOffCount;
         return true;
      }

      // Rows that did not pass the check and were replaced by data the
      // node verified, and rows that did not pass and were removed.
      std::uint64_t blockDataReplaced() const { return blockDataReplacedCount; }
      std::uint64_t blockDataRemoved() const { return blockDataRemovedCount; }
      // How often a row of consensus data stored under a block's id was
      // held to the check (onBlockDataVerify).
      std::uint64_t blockDataChecks() const { return blockDataCheckCount; }
      // How often the node could not run a check of a block's consensus
      // data (a failure of its own): the row, or the data a block came
      // with, was left as it was.
      std::uint64_t blockDataChecksPutOff() const { return blockDataChecksPutOffCount; }

      // For a test: the `n`th check of a block's consensus data from now
      // on (of a stored row: checkBlockData; of the data a block arrives
      // with: bft.hpp, validate_aux_consensus_data) ends in a failure of
      // the node's own, of this kind. The Rust node:
      // fork_db::block_data_fault.
      struct BlockDataFault
      {
         enum Kind
         {
            engine,
            timeout,
            deferred,
            store,
         };
         Kind          kind;
         std::uint64_t n = 1;
      };
      std::optional<BlockDataFault> blockDataFault;
      void                          takeBlockDataFault()
      {
         if (!blockDataFault) [[likely]]
            return;
         if (blockDataFault->n > 1)
         {
            --blockDataFault->n;
            return;
         }
         const auto kind = blockDataFault->kind;
         blockDataFault.reset();
         switch (kind)
         {
            case BlockDataFault::engine:
               throw EngineFailure(
                   "test fault: the engine fails under the check of a block's data");
            case BlockDataFault::timeout:
               throw TimeoutException{};
            case BlockDataFault::deferred:
               throw TransactionDeferred("test fault: put off under the check of a block's data");
            case BlockDataFault::store:
               throw StoreFailure("test fault: the store fails under the check of a block's data");
         }
      }

      void removeBlockData(const Checksum256& id)
      {
         systemContext->sharedDatabase.kvRemoveSubjective(*writer, BlockDataRow::db,
                                                          psio::to_key(blockDataKey(id)));
      }

      // Stores, under the id of a block, consensus data this node has
      // verified for it: its own count of the block's commits, or data a
      // block carried that passed the check as it came. It replaces any
      // row. Two verified confirms of one block are rarely the same bytes
      // (each holds the commits its maker counted), so a row that differs
      // is nothing to report; one that does not pass the check is.
      void setVerifiedBlockData(const Checksum256& id, std::vector<char>&& data)
      {
         if (!verifiedBlockData.contains(id))
         {
            auto old   = getBlockData(id);
            auto state = get_state(id);
            if (old && state && *old != data &&
                checkBlockData(state, *old) == RowCheck::fails)
            {
               PSIBASE_LOG(logger, warning)
                   << "the stored consensus data of block " << state->blockNum()
                   << " was not what this node verified; replaced";
               ++blockDataReplacedCount;
            }
         }
         setBlockData(id, std::move(data));
         // (The irreversible block's own row is looked at once more, at
         // the next commit: its mark is kept until then.)
         if (getBlockNum(id) >= commitIndex)
            verifiedBlockData.insert(id);
      }

      // A block becomes irreversible (commit). If the node wrote the row
      // under its id from data it verified in this run, the row stands
      // and is not checked. Any other row (one from before a restart, one
      // that anything else put there) is held to the check: if it passes
      // it is from then on a row the node verified; if the check answers
      // no it is removed; if the node could not run the check it is left
      // as it is, not as a row the node verified, and is checked again at
      // the next commit (settleBlockDataLeft). Then, for a block that
      // ends a change of the producers and has no row, the data the block
      // came with is stored if it passes.
      //
      // Called for a block more than once (when it becomes irreversible,
      // before its light record is written; and at the commit after): a
      // row that stands is not checked again.
      void settleBlockData(const BlockHeaderState* state)
      {
         const Checksum256 id = state->blockId();
         if (!verifiedBlockData.contains(id))
         {
            if (auto row = getBlockData(id))
            {
               const auto answer = checkBlockData(state, *row);
               if (answer == RowCheck::fails)
               {
                  PSIBASE_LOG(logger, warning)
                      << "the stored consensus data of block " << state->blockNum()
                      << " does not verify; removed";
                  ++blockDataRemovedCount;
                  removeBlockData(id);
               }
               else if (answer == RowCheck::notRun)
               {
                  if (!std::ranges::any_of(blockDataUnsettled,
                                           [&](const BlockHeaderState& waiting)
                                           { return waiting.blockId() == id; }))
                     blockDataUnsettled.push_back(*state);
               }
               else
               {
                  verifiedBlockData.insert(id);
               }
            }
         }
         // A block that needs proof of irreversibility is not necessarily
         // committed itself.
         if (state->needsIrreversibleSignature() && !getBlockData(id))
         {
            auto pos = blocks.find(id);
            if (pos != blocks.end() && pos->second->auxConsensusData())
            {
               std::vector<char> aux    = *pos->second->auxConsensusData().unpack();
               const auto        answer = checkBlockData(state, aux);
               if (!answer || answer == RowCheck::holds)
               {
                  setBlockData(id, std::move(aux));
                  verifiedBlockData.insert(id);
               }
            }
         }
      }

      // The rows the node could not check when their blocks became
      // irreversible are checked now (settleBlockData); one that passes
      // gives its block's light record its confirm. The Rust node:
      // settle_block_data_left.
      void settleBlockDataLeft()
      {
         for (const BlockHeaderState& state : std::exchange(blockDataUnsettled, {}))
         {
            const Checksum256 id = state.blockId();
            settleBlockData(&state);
            if (verifiedBlockData.contains(id))
            {
               if (auto row = getBlockData(id))
                  recordLateConfirm(id, *row);
            }
         }
      }

      // At start, once the check is installed: the blocks after the
      // irreversible one were read with the row under their id as their
      // data, and are sent from that copy. A row that does not pass the
      // check is removed and the block is held without it.
      void checkBlockDataAtStart()
      {
         std::vector<const BlockHeaderState*> above;
         for (const auto& [id, state] : states)
            if (state.blockNum() > commitIndex)
               above.push_back(&state);
         for (const BlockHeaderState* state : above)
         {
            const Checksum256 id  = state->blockId();
            auto              row = getBlockData(id);
            // (a row the node could not check now stays, and is checked
            // when its block becomes irreversible)
            if (!row || checkBlockData(state, *row) != RowCheck::fails)
               continue;
            PSIBASE_LOG(logger, warning) << "the stored consensus data of block "
                                         << state->blockNum() << " does not verify; removed";
            ++blockDataRemovedCount;
            removeBlockData(id);
            if (auto pos = blocks.find(id); pos != blocks.end())
            {
               // (the block's and the signature's bytes stay as they
               // are: dropBlockData)
               if (auto aux = pos->second->auxConsensusData();
                   aux && std::ranges::equal(std::span<const char>{*aux}, *row))
                  dropBlockData(id);
            }
         }
      }

      // The blocks at and above the irreversible one whose row is, in this
      // run, data this node verified: written from its own count of the
      // block's commits or from data a block carried that passed the
      // check as it came, or a row that passed the check when its block
      // became irreversible. In memory only: after a restart every row is
      // checked again when its block becomes irreversible.
      std::set<Checksum256> verifiedBlockData;
      // Blocks that became irreversible with a row the node could not
      // check then; checked again at the next commit.
      std::vector<BlockHeaderState> blockDataUnsettled;

      void setBlockData(const Checksum256& id, std::vector<char>&& data)
      {
         BlockDataRow row{id, std::move(data)};
         systemContext->sharedDatabase.kvPutSubjective(
             *writer, BlockDataRow::db, psio::to_key(row.key()), psio::to_pssz(row));
         if (row.auxConsensusData)
            recordLateConfirm(id, *row.auxConsensusData);
      }

      // ── The node's records for a light client ────────────────────────────
      //
      // blockConfirm, producerChange, firstBlock: written here and nowhere
      // else, for blocks that are irreversible, so there is nothing to undo.
      // Not consensus. The Rust node's fork_db_light_records.rs;
      // rust/node/psinode-native/LIGHT-RECORDS.md says what a row is.

      // The light check of the consensus in use (cft.hpp, bft.hpp): what a
      // snapshot's headers go through. A producer change record is written
      // only if it passes. Without one no such record is written.
      using LightVerifyFn = std::function<BlockNum(const LightHeaderState&,
                                                   const BlockInfo&,
                                                   const psio::shared_pssz<SignedBlock>&)>;
      void onLightVerify(LightVerifyFn fn) { lightVerifyFn = std::move(fn); }
      // The consensus's own check of a BlockConfirm of a block against the
      // producers of that block (bft.hpp, verifyIrreversibleSignature);
      // throws if it does not hold. The finality part of a producer change
      // record is written only with a confirm that passes.
      using ConfirmVerifyFn =
          std::function<void(const BlockHeaderState*, std::span<const char>)>;
      void onConfirmVerify(ConfirmVerifyFn fn) { confirmVerifyFn = std::move(fn); }

      // The block a BlockConfirm is of, if the bytes are one
      static std::optional<BlockNum> confirmBlockNum(std::span<const char> confirm)
      {
         if (!psio::validate_strict<LightBlockConfirm>(psio::pssz{}, confirm).ok())
            return {};
         return psio::from_pssz<LightBlockConfirm>(confirm).blockNum;
      }

      // A header as the records hold it: without authCode. The SHA-256 of
      // these bytes, with the block number over its first four bytes, is
      // the block's id.
      static std::vector<char> lightHeaderBytes(BlockHeader header)
      {
         return psibase::lightHeaderBytes(std::move(header));
      }
      // lightHeaderOf the block of a state, where the fork database
      // holds the block (P: of the bytes it came as); of the header
      // packed otherwise (a state made from a snapshot or by a join).
      std::vector<char> lightHeaderOfState(const BlockHeaderState* state) const
      {
         if (auto pos = blocks.find(state->blockId()); pos != blocks.end())
            return lightHeaderOf(pos->second, state->blockNum());
         return lightHeaderBytes(state->info.header);
      }
      // The header and id of a header a record holds (L1 and L2 of
      // doc/consensus/header-v2.md): the id is the hash of the bytes the
      // record holds, which are exactly a packed header or are refused,
      // and a header with authCode is not a record's. The twin of
      // read_light_header.
      static BlockInfo readLightHeader(std::span<const char> bytes)
      {
         auto info = BlockInfo::fromPacked(bytes);
         check(!info.header.authCode, "a header of a light record has authCode");
         // As every header: it has the root of the deployment tree
         (void)deployment::rootOf(info.header);
         return info;
      }

      std::optional<std::vector<char>> lightRecord(DbId db, BlockNum num) const
      {
         return systemContext->sharedDatabase.kvGetSubjective(*writer, db, psio::to_key(num));
      }

      // Every row of one of the record databases, in order of block number
      std::vector<std::pair<BlockNum, std::vector<char>>> lightRecords(DbId db) const
      {
         std::vector<std::pair<BlockNum, std::vector<char>>> rows;
         systemContext->sharedDatabase.kvScanSubjective(
             *writer, db, {},
             [&](std::span<const char> key, std::span<const char> value)
             {
                if (key.size() == 4)
                   rows.push_back({BlockNum{static_cast<unsigned char>(key[0])} << 24 |
                                       BlockNum{static_cast<unsigned char>(key[1])} << 16 |
                                       BlockNum{static_cast<unsigned char>(key[2])} << 8 |
                                       BlockNum{static_cast<unsigned char>(key[3])},
                                   std::vector<char>(value.begin(), value.end())});
             });
         return rows;
      }

      std::uint64_t lightRecordErrors() const { return lightRecordErrorCount; }
      // How many revealing blocks this node has recorded with their proof
      // since it started (rule L1)
      std::uint64_t deltaRevealsRecorded() const { return deltaRevealsRecordedCount; }

      // How long a row of blockConfirm is kept, by block time, behind the
      // newest irreversible block (`confirm-retention`). Nothing: for good.
      void setConfirmRetention(std::optional<std::chrono::seconds> retention)
      {
         confirmRetention = retention;
         confirmPruneFrom = 0;
      }
      static constexpr std::chrono::seconds defaultConfirmRetention{30 * 24 * 60 * 60};

     private:
      void putLightRecord(DbId db, BlockNum num, std::span<const char> value)
      {
         systemContext->sharedDatabase.kvPutSubjective(*writer, db, psio::to_key(num), value);
      }

      // `state` is irreversible from now on. A failure is logged and
      // counted; the node goes on.
      void recordIrreversible(const BlockHeaderState* state)
      {
         auto failed = [&](std::exception& e)
         {
            ++lightRecordErrorCount;
            PSIBASE_LOG(logger, error)
                << "the block's light records were not written: " << e.what();
         };
         std::optional<std::vector<char>> ownConfirm;
         try
         {
            auto num = state->blockNum();
            if (num == 2)
               putLightRecord(DbId::firstBlock, num, lightHeaderOfState(state));
            if (state->producers->algorithm == ConsensusAlgorithm::bft)
            {
               // A confirm is taken only from a row that is settled
               // (settleBlockData, called for this block before this):
               // data this node verified in this run, or a row that
               // passed the check. A row that did not is gone.
               std::optional<std::vector<char>> confirm;
               if (verifiedBlockData.contains(state->blockId()))
                  confirm = getBlockData(state->blockId());
               if (confirm)
               {
                  if (confirmBlockNum(*confirm) == num)
                  {
                     putLightRecord(DbId::blockConfirm, num, *confirm);
                     ownConfirm = std::move(confirm);
                  }
               }
            }
         }
         catch (std::exception& e)
         {
            failed(e);
            return;
         }
         // The finality part of an earlier change, if this is the first
         // confirm at or after its end. A failure there does not keep this
         // block's own record from being written.
         if (ownConfirm)
         {
            try
            {
               recordFinality(state, *ownConfirm);
            }
            catch (std::exception& e)
            {
               failed(e);
            }
         }
         // (rule L1 of delta-set-attestation.md)
         try
         {
            recordDeltaReveal(state, ownConfirm);
         }
         catch (std::exception& e)
         {
            failed(e);
         }
         if (!state->endsJointConsensus())
            return;
         try
         {
            if (!lightVerifyFn)
            {
               PSIBASE_LOG(logger, debug) << "no producer change record: no light check";
               return;
            }
            auto record = producerChangeRecord(state);
            putLightRecord(DbId::producerChange, record.start, psio::to_pssz(record));
            if (record.proofKind == ProducerChangeRecord::blockConfirm)
            {
               putLightRecord(DbId::blockConfirm, record.commit, record.proof);
               keptConfirms().insert(record.commit);
            }
            // Only the newest change waits for its finality part: a further
            // change has ended, and the earlier one stays without.
            auto& waiting = awaitingFinality();
            waiting.clear();
            waiting[record.end] = record.start;
            // (a confirm of the end block itself, by both sets)
            if (ownConfirm)
               recordFinality(state, *ownConfirm);
         }
         catch (std::exception& e)
         {
            failed(e);
         }
      }

      // The revealing blocks from `from` on whose record has no proof.
      // Read once, then kept up to date.
      std::set<BlockNum>& awaitingReveal(BlockNum from)
      {
         if (!awaitingRevealSet)
         {
            awaitingRevealSet.emplace();
            for (BlockNum at = from;;)
            {
               auto row = systemContext->sharedDatabase.kvGreaterEqualSubjective(
                   *writer, DbId::deltaReveal, psio::to_key(at));
               if (!row || row->first.size() != 4)
                  break;
               const auto& key = row->first;
               const auto  num = BlockNum{static_cast<unsigned char>(key[0])} << 24 |
                                 BlockNum{static_cast<unsigned char>(key[1])} << 16 |
                                 BlockNum{static_cast<unsigned char>(key[2])} << 8 |
                                 BlockNum{static_cast<unsigned char>(key[3])};
               if (psio::validate_strict<DeltaRevealRecord>(psio::pssz{}, row->second).ok() &&
                   psio::from_pssz<DeltaRevealRecord>(row->second).proofKind ==
                       DeltaRevealRecord::none)
                  awaitingRevealSet->insert(num);
               if (num == std::numeric_limits<BlockNum>::max())
                  break;
               at = num + 1;
            }
         }
         return *awaitingRevealSet;
      }

      // Rule L1 (doc/consensus/delta-set-attestation.md): the block of
      // `state` is irreversible. If its header reveals a delta set it gets
      // a record; and every revealing block that has no proof yet gets
      // this block's, if this block proves it: no change of the producers
      // is pending from the revealing block to this one, and the node
      // holds a BlockConfirm of this block that passes the check (BFT;
      // `ownConfirm`), or this block's header commits the revealing block
      // (CFT: the proof is this block's signature). The twin of
      // record_delta_reveal.
      void recordDeltaReveal(const BlockHeaderState*                 state,
                             const std::optional<std::vector<char>>& ownConfirm)
      {
         const auto num = state->blockNum();
         // (key 0 is not a record: the headers a node that joined was
         // given)
         const BlockNum distance = ProducerChangeRecord::maxFinalityDistance;
         const BlockNum from     = std::max<BlockNum>(num > distance ? num - distance : 0, 1);
         if (const auto& set = state->info.header.deltaSet)
         {
            DeltaRevealRecord record{.reveal = num, .through = set->through, .id = set->id};
            putLightRecord(DbId::deltaReveal, num, psio::to_pssz(record));
            awaitingReveal(from).insert(num);
         }
         const std::vector<BlockNum> due(awaitingReveal(from).begin(), awaitingReveal(from).end());
         std::exception_ptr          failure;
         for (auto reveal : due)
         {
            if (reveal > num)
               continue;
            if (num - reveal > distance)
            {
               // (a reveal inside a change of the producers, or a node
               // that never held a confirm: no proof is kept for it)
               awaitingReveal(from).erase(reveal);
               continue;
            }
            try
            {
               if (auto record = deltaRevealProof(reveal, state, ownConfirm))
               {
                  putLightRecord(DbId::deltaReveal, reveal, psio::to_pssz(*record));
                  awaitingReveal(from).erase(reveal);
                  ++deltaRevealsRecordedCount;
               }
            }
            catch (...)
            {
               failure = std::current_exception();
            }
         }
         if (failure)
            std::rethrow_exception(failure);
      }

      // The record of the revealing block `reveal` with the proof the
      // irreversible block of `state` gives, if it gives one.
      std::optional<DeltaRevealRecord> deltaRevealProof(
          BlockNum                                reveal,
          const BlockHeaderState*                 state,
          const std::optional<std::vector<char>>& ownConfirm)
      {
         const auto num = state->blockNum();
         if (state->nextProducers)
            return {};
         auto bytes = lightRecord(DbId::deltaReveal, reveal);
         if (!bytes)
            return {};
         check(psio::validate_strict<DeltaRevealRecord>(psio::pssz{}, *bytes).ok(),
               "DeltaRevealRecord: the record of a revealing block is not one");
         auto record = psio::from_pssz<DeltaRevealRecord>(*bytes);
         if (record.proofKind != DeltaRevealRecord::none)
            return {};
         std::vector<std::vector<char>> headers;
         std::optional<Checksum256>     previous;
         for (BlockNum between = reveal; between <= num; ++between)
         {
            // (P: the headers of the record are of the bytes the blocks
            // came as, and each id is of the bytes the record holds)
            std::vector<char> header;
            if (between == num)
               header = lightHeaderOfState(state);
            else if (auto block = get_block_by_num(between))
               header = lightHeaderOf(*block, between);
            else
               return {};
            auto info = readLightHeader(header);
            // (a change of the producers between the two: no proof)
            if (info.header.consensusState != state->info.header.consensusState ||
                (previous && *previous != info.header.previous))
               return {};
            previous = info.blockId;
            headers.push_back(std::move(header));
         }
         if (state->producers->algorithm == ConsensusAlgorithm::bft)
         {
            if (!ownConfirm || !confirmVerifyFn)
               return {};
            confirmVerifyFn(state, *ownConfirm);
            record.proofKind = DeltaRevealRecord::blockConfirm;
            record.proof     = *ownConfirm;
         }
         else
         {
            if (state->info.header.commitNum < reveal)
               return {};
            auto block = get(state->blockId());
            if (!block)
               return {};
            record.proofKind = DeltaRevealRecord::endSignature;
            record.proof     = (*block)->signature().unpack();
         }
         record.headers = std::move(headers);
         return record;
      }

      // The changes whose record has no finality part yet: end -> start.
      // After a start of the node, the newest record if it has none.
      std::map<BlockNum, BlockNum>& awaitingFinality()
      {
         if (!awaitingFinalityMap)
         {
            awaitingFinalityMap.emplace();
            auto rows = lightRecords(DbId::producerChange);
            if (!rows.empty() &&
                psio::validate_strict<ProducerChangeRecord>(psio::pssz{}, rows.back().second).ok())
            {
               auto record = psio::from_pssz<ProducerChangeRecord>(rows.back().second);
               if (!record.finality)
                  (*awaitingFinalityMap)[record.end] = record.start;
            }
         }
         return *awaitingFinalityMap;
      }

      // `confirm` is a BlockConfirm of `state`'s block, which is
      // irreversible. If a change that ended at or before it has no
      // finality part, this is the first confirm the node holds at or
      // after its end: the record is written again, once, with the part.
      void recordFinality(const BlockHeaderState* state, std::span<const char> confirm)
      {
         auto                                     num = state->blockNum();
         std::vector<std::pair<BlockNum, BlockNum>> due;
         for (const auto& [end, start] : awaitingFinality())
         {
            if (end <= num)
               due.push_back({end, start});
         }
         for (const auto& [end, start] : due)
         {
            awaitingFinality().erase(end);
            try
            {
               if (auto record = withFinality(start, end, state, confirm))
               {
                  putLightRecord(DbId::producerChange, start, psio::to_pssz(*record));
                  putLightRecord(DbId::blockConfirm, num, confirm);
                  keptConfirms().insert(num);
               }
            }
            catch (...)
            {
               awaitingFinality()[end] = start;
               throw;
            }
         }
      }

      // The record of the change start..end with its finality part, or
      // nothing if it is not to have one (it has one, the confirm is too
      // far from the end, a header between is gone, no check is at hand).
      std::optional<ProducerChangeRecord> withFinality(BlockNum                start,
                                                       BlockNum                end,
                                                       const BlockHeaderState* state,
                                                       std::span<const char>   confirm)
      {
         auto num = state->blockNum();
         if (!confirmVerifyFn)
            return {};
         auto bytes = lightRecord(DbId::producerChange, start);
         if (!bytes || !psio::validate_strict<ProducerChangeRecord>(psio::pssz{}, *bytes).ok())
            return {};
         auto record = psio::from_pssz<ProducerChangeRecord>(*bytes);
         if (record.finality || record.end != end || num < end ||
             num - end > ProducerChangeRecord::maxFinalityDistance)
            return {};
         ProducerChangeFinality finality{.blockNum = num,
                                         .confirm  = {confirm.begin(), confirm.end()}};
         Checksum256 previous = readLightHeader(record.endHeader).blockId;
         for (BlockNum between = end + 1; between <= num; ++between)
         {
            // (P: the headers of the record are of the bytes the blocks
            // came as, and each id is of the bytes the record holds)
            std::vector<char> header;
            if (between == num)
               header = lightHeaderOfState(state);
            else if (auto block = get_block_by_num(between))
               header = lightHeaderOf(*block, between);
            else
               return {};
            auto info = readLightHeader(header);
            check(info.header.previous == previous,
                  "the headers after the end of a producer change are not a chain from its end");
            previous = info.blockId;
            finality.headers.push_back(std::move(header));
         }
         check(previous == state->blockId(),
               "the headers after the end of a producer change do not lead to the confirmed "
               "block");
         check(confirmBlockNum(confirm) == num,
               "the BlockConfirm of the finality part of a producer change record is not of "
               "its block");
         confirmVerifyFn(state, confirm);
         record.finality = std::move(finality);
         return record;
      }

      // A confirm that is stored after its block became irreversible (a
      // single producer commits its block before it signs the commit)
      void recordLateConfirm(const Checksum256& id, std::span<const char> confirm)
      {
         try
         {
            auto num = getBlockNum(id);
            if (num > commitIndex || num < 2 || confirmBlockNum(confirm) != num)
               return;
            if (get_block_id(num) != id)
               return;
            putLightRecord(DbId::blockConfirm, num, confirm);
            if (auto state = get_state(id))
            {
               if (state->producers->algorithm == ConsensusAlgorithm::bft)
                  recordFinality(state, confirm);
            }
         }
         catch (std::exception& e)
         {
            ++lightRecordErrorCount;
            PSIBASE_LOG(logger, error)
                << "the block's light records were not written: " << e.what();
         }
      }

      // The record of the change that `state`, its end block, ends: this
      // node's own headers, and as the proof the signature of the end block
      // (out of a CFT set) or a confirm the node holds of a block of the
      // change (out of a BFT set), whichever passes the light check.
      ProducerChangeRecord producerChangeRecord(const BlockHeaderState* state)
      {
         auto start   = state->nextProducersBlockNum;
         auto end     = state->blockNum();
         auto missing = [&](BlockNum num)
         {
            return std::runtime_error("producer change " + std::to_string(start) + ".." +
                                      std::to_string(end) + ": block " + std::to_string(num) +
                                      " is missing");
         };
         // (P: the headers of the record are of the bytes the blocks came
         // as)
         auto headerOf = [&](BlockNum num) -> std::vector<char>
         {
            if (num == end)
               return lightHeaderOfState(state);
            if (auto block = get_block_by_num(num))
               return lightHeaderOf(*block, num);
            throw missing(num);
         };
         auto xidOf = [&](BlockNum num)
         {
            return ExtendedBlockId{num == end ? state->blockId() : get_block_id(num), num};
         };
         auto endBlock = get(state->blockId());
         if (!endBlock)
            throw missing(end);
         std::vector<char> signature = (*endBlock)->signature().unpack();
         auto lightState             = [&](std::optional<BlockNum> commit)
         {
            LightHeaderState light{systemContext, state};
            light.lastHeader.reset();
            light.prevBlockNum = end - 1;
            light.pendingBlocks.push_back(xidOf(start));
            if (commit)
               light.pendingBlocks.push_back(xidOf(*commit));
            light.pendingBlocks.push_back(xidOf(end));
            return light;
         };
         auto signedBlock = [&](std::optional<std::vector<char>> aux)
         {
            return psio::shared_pssz<SignedBlock>(
                SignedBlock{Block{state->info.header, {}}, signature, std::move(aux)});
         };

         ProducerChangeRecord record{.start = start, .end = end};
         if (state->producers->algorithm == ConsensusAlgorithm::cft)
         {
            // (An outgoing set without producers, the first block's, has
            // no key to verify with: the light check of a CFT set does
            // nothing for it, and a node built without CFT need not be
            // asked.)
            record.commit    = state->producers->size() == 0
                                   ? state->info.header.commitNum
                                   : lightVerifyFn(lightState({}), state->info, signedBlock({}));
            record.proofKind = ProducerChangeRecord::endSignature;
            record.proof     = signature;
         }
         else
         {
            std::vector<std::vector<char>> candidates;
            if (auto aux = (*endBlock)->auxConsensusData())
               candidates.push_back(aux->unpack());
            if (auto data = getBlockData(state->blockId()))
               candidates.push_back(std::move(*data));
            auto committed = state->info.header.commitNum;
            if (committed >= start && committed < end)
            {
               if (auto data = getBlockData(get_block_id(committed)))
                  candidates.push_back(std::move(*data));
            }
            bool        found = false;
            std::string lastError = "producer change " + std::to_string(start) + ".." +
                                    std::to_string(end) + ": the node holds no BlockConfirm for it";
            for (auto& aux : candidates)
            {
               auto of = confirmBlockNum(aux);
               if (!of || *of < start || *of > end)
                  continue;
               try
               {
                  record.commit    = lightVerifyFn(lightState(*of), state->info, signedBlock(aux));
                  record.proofKind = ProducerChangeRecord::blockConfirm;
                  record.proof     = std::move(aux);
                  found            = true;
                  break;
               }
               catch (std::exception& e)
               {
                  lastError = e.what();
               }
            }
            if (!found)
               throw std::runtime_error(lastError);
         }
         check(record.commit >= start && record.commit <= end,
               "the block a producer change commits is outside the change");
         record.startHeader  = headerOf(start);
         record.commitHeader = record.commit == start ? record.startHeader : headerOf(record.commit);
         record.endHeader    = lightHeaderOfState(state);
         return record;
      }

      // The confirms that are never dropped: the one each producer change
      // record names as its proof, and the one of its finality part.
      std::set<BlockNum>& keptConfirms()
      {
         if (!keptConfirmSet)
         {
            keptConfirmSet.emplace();
            systemContext->sharedDatabase.kvScanSubjective(
                *writer, DbId::producerChange, {},
                [&](std::span<const char>, std::span<const char> value)
                {
                   if (!psio::validate_strict<ProducerChangeRecord>(psio::pssz{}, value).ok())
                      return;
                   auto record = psio::from_pssz<ProducerChangeRecord>(value);
                   if (record.proofKind == ProducerChangeRecord::blockConfirm)
                      keptConfirmSet->insert(record.commit);
                   if (record.finality)
                      keptConfirmSet->insert(record.finality->blockNum);
                });
         }
         return *keptConfirmSet;
      }

      // Drops the rows of blockConfirm whose block's time is more than the
      // retention before the time of block `irreversible`: at most
      // pruneBatch a call, so a backlog is worked off over many blocks.
      // Kept: keptConfirms(), and while a change of the producers is
      // pending every confirm from its start on (its record is not written
      // yet). A confirm of a block whose header the node no longer has is
      // dropped as old.
      void pruneConfirms(BlockNum irreversible)
      {
         if (!confirmRetention)
            return;
         try
         {
            auto newest = get_state(get_block_id(irreversible));
            if (!newest)
               return;
            // (in 64 bits: a block's time is unsigned, and the retention
            // may be longer than the chain is old)
            const std::int64_t limit =
                secondsOf(newest->info.header.time) - confirmRetention->count();
            BlockNum pendingStart =
                newest->nextProducers && !newest->endsJointConsensus()
                    ? newest->nextProducersBlockNum
                    : std::numeric_limits<BlockNum>::max();
            auto& kept = keptConfirms();
            for (std::size_t i = 0; i < pruneBatch; ++i)
            {
               auto row = systemContext->sharedDatabase.kvGreaterEqualSubjective(
                   *writer, DbId::blockConfirm, psio::to_key(confirmPruneFrom));
               if (!row || row->first.size() != 4)
                  return;
               auto num = BlockNum{static_cast<unsigned char>(row->first[0])} << 24 |
                          BlockNum{static_cast<unsigned char>(row->first[1])} << 16 |
                          BlockNum{static_cast<unsigned char>(row->first[2])} << 8 |
                          BlockNum{static_cast<unsigned char>(row->first[3])};
               if (num >= pendingStart || num >= irreversible)
                  return;
               auto block = get_block_by_num(num);
               if (block && secondsOf((*block)->block().header().time().unpack()) >= limit)
                  return;  // the rows from here on are newer
               if (!kept.contains(num))
                  systemContext->sharedDatabase.kvRemoveSubjective(*writer, DbId::blockConfirm,
                                                                   row->first);
               confirmPruneFrom = num + 1;
            }
         }
         catch (std::exception& e)
         {
            PSIBASE_LOG(logger, warning) << "confirms were not pruned: " << e.what();
         }
      }
      static constexpr std::size_t        pruneBatch = 64;
      std::optional<std::chrono::seconds> confirmRetention = defaultConfirmRetention;
      BlockNum                            confirmPruneFrom = 0;
      std::optional<std::set<BlockNum>>   keptConfirmSet;

      LightVerifyFn                               lightVerifyFn;
      ConfirmVerifyFn                             confirmVerifyFn;
      BlockDataVerifyFn                           blockDataVerifyFn;
      std::uint64_t                               blockDataReplacedCount = 0;
      std::uint64_t                               blockDataRemovedCount  = 0;
      std::uint64_t                               blockDataCheckCount    = 0;
      std::uint64_t                               blockDataChecksPutOffCount = 0;
      std::optional<std::map<BlockNum, BlockNum>> awaitingFinalityMap;
      std::optional<std::set<BlockNum>>           awaitingRevealSet;
      std::uint64_t                               deltaRevealsRecordedCount = 0;
      std::uint64_t lightRecordErrorCount = 0;

     public:
      std::optional<std::vector<char>> getBlockData(const Checksum256& id) const
      {
         if (auto data = systemContext->sharedDatabase.kvGetSubjective(
                 *writer, BlockDataRow::db, psio::to_key(blockDataKey(id))))
         {
            auto row = psio::from_pssz<BlockDataRow>(*data);
            if (row.auxConsensusData)
               return std::move(*row.auxConsensusData);
         }
         return {};
      }

      // removes blocks and states before irreversible
      void gc(auto&& f)
      {
         for (auto iter = blocks.begin(), end = blocks.end(); iter != end;)
         {
            auto        blockNum = getBlockNum(iter->first);
            bool        remove   = false;
            bool        forked   = false;
            const char* msg      = nullptr;
            if (blockNum < commitIndex)
            {
               msg    = "block before irreversible";
               remove = true;
            }
            else if ((blockNum == commitIndex &&
                      !in_best_chain(ExtendedBlockId{iter->first, blockNum})) ||
                     (blockNum > commitIndex &&
                      states.find(iter->second->block().header().previous()) == states.end()))
            {
               msg    = "forked block";
               remove = true;
               forked = true;
            }
            if (remove)
            {
               PSIBASE_LOG_CONTEXT_BLOCK(blockLogger, iter->second->block().header().unpack(), iter->first);
               PSIBASE_LOG(blockLogger, debug) << "GC " << msg;
               // A block that never became irreversible takes the row
               // under its id with it: the row of a block is of a block
               // the node holds or of a block of its chain, never of a
               // fork that died (gofractally/psibase#2469). A block
               // before the irreversible one is such a block when it is
               // not the chain's block at its number. The Rust node: gc.
               if (!forked)
               {
                  const Checksum256 onChain = get_block_id(blockNum);
                  forked = onChain != Checksum256{} && onChain != iter->first;
               }
               if (forked)
               {
                  removeBlockData(iter->first);
                  verifiedBlockData.erase(iter->first);
               }
               f(iter->first);
               storedRows.erase(iter->first);
               deltaRefs.erase(iter->first);
               auto state_iter = states.find(iter->first);
               if (state_iter != states.end())
               {
                  // TODO: is removal from byOrderIndex still needed here
                  // now that commit updates byOrderIndex?
                  byOrderIndex.erase(state_iter->second.order());
                  states.erase(state_iter);
               }
               iter = blocks.erase(iter);
            }
            else
            {
               ++iter;
            }
         }
         assert(!byOrderIndex.empty());
         byBlocknumIndex.erase(byBlocknumIndex.begin(), byBlocknumIndex.find(commitIndex));

         systemContext->sharedDatabase.removeRevisions(*writer,
                                                       byBlocknumIndex.find(commitIndex)->second);
      }

      template <typename T>
      T get_prev_id(const T& t)
      {
         return T{get_prev_id(t.id()), t.num() - 1};
      }
      auto            commit_index() const { return commitIndex; }
      ExtendedBlockId xid(const ExtendedBlockId& id) { return id; }
      ExtendedBlockId xid(const Checksum256& id) { return {id, getBlockNum(id)}; }
      id_type         get_ancestor(id_type id, auto n)
      {
         for (; n > 0; --n)
         {
            id = get_prev_id(id);
         }
         return id;
      }
      template <typename T>
      T get_common_ancestor(const T& t)
      {
         auto iter = byBlocknumIndex.find(t.num());
         auto id   = t.id();
         if (iter == byBlocknumIndex.end())
         {
            --iter;
            if (iter->first < t.num())
            {
               id = get_ancestor(id, t.num() - iter->first);
            }
            else
            {
               auto existing = get_block_id(t.num());
               if (existing == t.id())
               {
                  return t;
               }
               else if (existing != Checksum256{})
               {
                  throw std::runtime_error("Cannot find common ancestor for block " +
                                           loggers::to_string(t.id()) +
                                           " because it has been irreversibly forked");
               }
               else
               {
                  throw std::runtime_error("Cannot find common ancestor for block " +
                                           loggers::to_string(t.id()) + " because it is not known");
               }
            }
         }
         while (true)
         {
            if (iter->second == id)
            {
               return {iter->second, iter->first};
            }
            else
            {
               if (iter == byBlocknumIndex.begin())
               {
                  throw std::runtime_error("no common ancestor");
               }
               else
               {
                  --iter;
                  id = get_prev_id(id);
               }
            }
         }
      }
      bool is_ancestor(const ExtendedBlockId& ancestor, const ExtendedBlockId& descendant)
      {
         Checksum256 tmp = descendant.id();
         for (auto idx = descendant.num(); idx >= ancestor.num(); --idx)
         {
            if (tmp == ancestor.id())
            {
               return true;
            }
            if (auto current_block = get(tmp))
            {
               tmp = (*current_block)->block().header().previous();
            }
            else
            {
               return false;
            }
         }
         return false;
      }
      bool is_ancestor(const Checksum256& ancestor, const ExtendedBlockId& descendant)
      {
         return is_ancestor(xid(ancestor), descendant);
      }
      bool in_best_chain(const ExtendedBlockId& t)
      {
         auto iter = byBlocknumIndex.find(t.num());
         return iter != byBlocknumIndex.end() && iter->second == t.id();
      }

      bool in_best_chain(const Checksum256& id)
      {
         return in_best_chain(ExtendedBlockId{id, getBlockNum(id)});
      }

      // Block production:
      template <typename... A>
      void start_block(A&&... a)
      {
         assert(!blockContext);
         if (startBlockFails)
            throw std::runtime_error(*startBlockFails);
         // The header names this node's delta of the block it builds on.
         // Read before the block is opened: a node without the reference
         // does not produce (doc/consensus/state-deltas.md, section 1,
         // rule 6), and no block is left open.
         std::optional<StateDeltaRef> previousDelta;
         if (stateDeltas)
            previousDelta = deltaOf(head);
         blockContext.emplace(*systemContext, head->revision, writer, true);
         blockContext->keepUiEvents = true;
         if (stateDeltas)
         {
            blockContext->makeDelta     = true;
            blockContext->previousDelta = previousDelta;
         }
         // The commits to delta sets this node holds and the sets it
         // knows the id of: the block takes those its state takes
         if (auto offered = deltaAttestForBlock(*blockContext))
            blockContext->attestDeltaSets(std::move(offered->commits), std::move(offered->known));
         blockContext->start(std::forward<A>(a)...);
         blockContext->callStartBlock();
      }
      void abort_block()
      {
         assert(!!blockContext);
         blockContext.reset();
      }
      // Returns a function that can safely be run in another thread
      auto snapshot_builder(const BlockHeaderState* state)
      {
         PSIBASE_LOG_CONTEXT_BLOCK(logger, state->info.header, state->info.blockId);
         PSIBASE_LOG(logger, info) << "Calculating state checksum";
         // A producer takes headDelta from the reference it keeps of the
         // block (section 6a, 6). A chain whose headers carry no
         // previousDelta (blocks built by hand in tests) has none.
         return BuildStateChecksum{state->revision, systemContext->sharedDatabase,
                                   stateDeltas ? deltaOf(state) : std::nullopt};
      }
      bool should_make_snapshot(const BlockHeaderState* state)
      {
         Database db(systemContext->sharedDatabase, state->revision);
         auto     session = db.startRead();
         if (db.kvGet<ScheduledSnapshotRow>(ScheduledSnapshotRow::db,
                                            scheduledSnapshotKey(state->info.header.blockNum)))
         {
            return true;
         }
         return false;
      }

      enum class ChecksumLog
      {
         never,
         exact,
         always,
      };

      std::optional<snapshot::StateSignature> on_state_checksum(
          const Checksum256&             id,
          const snapshot::StateChecksum& checksum,
          AccountNumber                  me)
      {
         auto        revision = systemContext->sharedDatabase.getRevision(*writer, id);
         auto        status   = getStatus(revision);
         ProducerSet producers(status.consensus.current.data);
         bool        inserted = false;
         SnapshotRow row{.id = id};
         auto        key = psio::to_key(row.key());
         if (auto bytes =
                 systemContext->sharedDatabase.kvGetSubjective(*writer, SnapshotRow::db, key))
         {
            check(psio::validate_pssz<SnapshotRow>(*bytes).ok(), "Invalid snapshot row");
            row = psio::from_pssz<SnapshotRow>(psio::trusted{*bytes});
         }
         // Check whether there are existing signatures for the same state
         if (row.state)
         {
            if (row.state->state != checksum)
            {
               PSIBASE_LOG_CONTEXT_BLOCK(logger, status.head->header, id);
               PSIBASE_LOG(logger, error)
                   << "The recorded state checksum (" << psio::to_ijson(row.state->state)
                   << ") does not match the newly computed checksum (" << psio::to_ijson(checksum)
                   << ")";
               row.state = {.state = checksum};
            }
         }
         else
         {
            auto pos = std::ranges::find(row.other, checksum, &SnapshotRow::Item::state);
            if (pos != row.other.end())
            {
               row.state = std::move(*pos);
               row.other.erase(pos);
            }
            else
            {
               row.state = {.state = checksum};
            }
         }
         // Add my signature
         if (auto claim = producers.getClaim(me))
         {
            if (std::ranges::find(row.state->signatures, me, &snapshot::StateSignature::account) ==
                row.state->signatures.end())
            {
               auto sig = prover.prove(snapshot::StateSignatureInfo{checksum}, *claim);
               row.state->signatures.push_back({me, *claim, sig});
               inserted = true;
            }
         }
         systemContext->sharedDatabase.kvPutSubjective(*writer, SnapshotRow::db, key,
                                                       psio::to_pssz(row));
         PSIBASE_LOG_CONTEXT_BLOCK(logger, status.head->header, id);
         verify_state_checksum(row, producers, ChecksumLog::always);
         if (inserted)
         {
            return std::move(row.state->signatures.back());
         }
         else
         {
            return {};
         }
      }

      // The id of the chain (the id of its first block), or zero while
      // this node has no block of it. A node that started from a snapshot
      // has it with the snapshot's state.
      Checksum256 chainId() const
      {
         if (head->blockId() == Checksum256{})
            return {};
         return getStatus(head->revision).chainId;
      }

      // The status row of a state this node's store has for a block it
      // executed or took, with the state held to the head the row names
      // (doc/consensus/deployment-directory.md, 7.4). The state was
      // written by this node, so one that is not the state of its head is
      // the store's failure (deployment::checkOwnHead: a StoreFailure).
      StatusRow getStatus(ConstRevisionPtr revision) const
      {
         return statusHeld(std::move(revision), deployment::checkOwnHead);
      }
      // The status row of the state of a snapshot's loader (this node's
      // own rows with the snapshot's put on top of them), with the state
      // held to the head the row names (7.3 of the same document). A
      // state that fails that is refused in plain words, laid to what
      // came (deployment::checkHead).
      StatusRow takenStatus(ConstRevisionPtr revision) const
      {
         return statusHeld(std::move(revision), deployment::checkHead);
      }
      StatusRow statusHeld(ConstRevisionPtr revision,
                           void (*headCheck)(Database&, const BlockInfo&)) const
      {
         check(!!revision, "Missing revision for state signature");
         // look up active producers
         Database db{systemContext->sharedDatabase, std::move(revision)};
         auto     session = db.startRead();
         auto     status  = db.kvGet<StatusRow>(StatusRow::db, statusKey());
         check(!!status, "Missing status row");
         check(!!status->head, "StatusRow missing head");
         headCheck(db, *status->head);
         return std::move(*status);
      }

      // This can lag significantly behind irreversibility, so we can't rely
      // on the BlockHeaderState being available
      // Returns true if the signature is new
      bool on_state_signature(const Checksum256&              id,
                              const snapshot::StateChecksum&  checksum,
                              const snapshot::StateSignature& sig)
      {
         auto        revision = systemContext->sharedDatabase.getRevision(*writer, id);
         auto        status   = getStatus(revision);
         ProducerSet producers(status.consensus.current.data);
         if (!producers.getIndex(sig.account, sig.claim))
         {
            abortMessage(sig.account.str() + " is not a producer for block " +
                         loggers::to_string(id));
         }
         // A STATE SIGNATURE IS CHECKED ON THE AUTH SERVICES THE BLOCK'S
         // STATE KEEPS, AND NEVER ON THE WHOLE STATE
         // (doc/consensus/claims-build.md, 5.3): those of the producers in
         // office, whom the signer was held to above. Where a change is
         // pending they are the outgoing producers'; where none is, those
         // of the newest consensus of the block. The whole state holds
         // every code the chain stores and the chain's own limits, which
         // are not what a producer's check runs under. The list handed
         // with them is that of the record in office in the block's status
         // row. (The Rust node's `on_state_signature`.)
         ConstRevisionPtr authRevision;
         {
            Database db{systemContext->sharedDatabase, revision};
            auto     session = db.startRead();
            authRevision =
                status.consensus.next ? db.getPrevAuthServices() : db.getBaseAuthServices();
         }
         // (the node's own: closed, and not open)
         check(!!authRevision, "Missing auth services for state signature");
         verify(ListedState{std::move(authRevision), status.consensus.current.services},
                snapshot::StateSignatureInfo{checksum}, sig.claim, sig.rawData);

         // Check whether we already have a signature from this producers
         // and insert it if we don't.
         bool        inserted = false;
         auto        log      = ChecksumLog::never;
         SnapshotRow row{.id = id};
         auto        key = psio::to_key(row.key());
         if (auto bytes =
                 systemContext->sharedDatabase.kvGetSubjective(*writer, SnapshotRow::db, key))
         {
            check(psio::validate_pssz<SnapshotRow>(*bytes).ok(), "Invalid snapshot row");
            row = psio::from_pssz<SnapshotRow>(psio::trusted{*bytes});
         }
         if (row.state && row.state->state == checksum)
         {
            if (std::ranges::find(row.state->signatures, sig.account,
                                  &snapshot::StateSignature::account) ==
                row.state->signatures.end())
            {
               row.state->signatures.push_back(sig);
               inserted = true;
            }
            log = ChecksumLog::exact;
         }
         else
         {
            auto pos = std::ranges::find(row.other, checksum, &SnapshotRow::Item::state);
            if (pos == row.other.end())
            {
               row.other.push_back({.state = checksum, .signatures = {sig}});
               inserted = true;
            }
            else
            {
               if (std::ranges::find(pos->signatures, sig.account,
                                     &snapshot::StateSignature::account) == pos->signatures.end())
               {
                  pos->signatures.push_back(sig);
                  inserted = true;
               }
            }
         }
         if (inserted)
         {
            systemContext->sharedDatabase.kvPutSubjective(*writer, SnapshotRow::db, key,
                                                          psio::to_pssz(row));
            PSIBASE_LOG_CONTEXT_BLOCK(logger, status.head->header, id);
            verify_state_checksum(row, producers, log);
         }
         return inserted;
      }

      // returns true if the number of producers is exactly the threshold
      void verify_state_checksum(const SnapshotRow& row,
                                 const ProducerSet& prods,
                                 ChecksumLog        shouldLog)
      {
         auto        threshold = prods.weak_threshold();
         std::size_t total     = 0;
         std::size_t max       = 0;
         for (const auto& item : row.other)
         {
            total += item.signatures.size();
            max = std::max(max, item.signatures.size());
         }
         if (row.state)
         {
            if (total >= threshold)
            {
               PSIBASE_LOG(logger, critical) << "Consensus failure: state does not match producers";
               throw consensus_failure{};
            }
            if (shouldLog == ChecksumLog::exact && row.state->signatures.size() == threshold ||
                shouldLog == ChecksumLog::always && row.state->signatures.size() >= threshold)
            {
               PSIBASE_LOG(logger, info) << "Verified state checksum";
            }
            else if (shouldLog == ChecksumLog::always)
            {
               PSIBASE_LOG(logger, info) << "Finished state checksum";
            }
         }
         else
         {
            if (total - max >= threshold)
            {
               PSIBASE_LOG(logger, critical) << "Consensus failure: producer state has diverged";
               throw consensus_failure{};
            }
         }
      }
      BlockHeaderState* finish_block(auto&& makeData)
      {
         assert(!!blockContext);
         if (blockContext->needGenesisAction)
         {
            abort_block();
            return nullptr;
         }
         try
         {
            // (for the health record: the time to finish the block; its
            // transactions ran as they arrived)
            const auto finishStarted = std::chrono::steady_clock::now();
            auto claim = head->getNextProducerClaim(blockContext->current.header.producer);
            // If we're not a valid producer for the next block, then
            // we shouldn't have started block production.
            assert(!!claim);
            // If the head block is changed, the pending block needs to be cancelled.
            assert(blockContext->current.header.previous == head->blockId());
            auto [revision, id] =
                blockContext->writeRevision(prover, *claim, head->getNextAuthRevision());
            // The delta's file is written before the head moves, so the
            // node can name its head's delta after any stop
            // (doc/consensus/state-deltas.md, section 6)
            if (stateDeltas)
               keepDelta(id, *blockContext);
            systemContext->sharedDatabase.setHead(*writer, revision);
            releaseHeldSends(blockContext->current.header.blockNum, id);
            assert(head->blockId() == blockContext->current.header.previous);
            if (auto events = blockContext->takeUiEvents(id))
            {
               if (auto& hub = systemContext->uiEvents)
               {
                  BlockContext::addBlockEvent(*events, blockContext->current.header);
                  hub->publish(std::move(events));
               }
            }
            BlockInfo info;
            info.header  = blockContext->current.header;
            info.blockId = id;
            auto [state_iter, ins2] =
                states.try_emplace(id, systemContext, writer, *head, info, revision);
            byOrderIndex.insert({state_iter->second.order(), id});
            head = &state_iter->second;
            assert(!!head->revision);
            byBlocknumIndex.insert({head->blockNum(), head->blockId()});
            auto proof = getBlockProof(revision, blockContext->current.header.blockNum);
            auto stored =
                blocks.try_emplace(id, SignedBlock{blockContext->current, proof, makeData(head)})
                    .first;
            keepProof(head);
            storedRows[id] = blockContext->storedRow;
            // Node-local statistics (gofractally/psibase#2396): this
            // thread's own block of counters, as in execute_block
            health::blockApplied(
                head->blockNum(),
                static_cast<std::uint64_t>(std::chrono::duration_cast<std::chrono::microseconds>(
                                               std::chrono::steady_clock::now() - finishStarted)
                                               .count()),
                stored->second.size(), blockContext->current.transactions.size());
            publishHealthHead(head);
            PSIBASE_LOG_CONTEXT_BLOCK(blockLogger, blockContext->current.header, id);
            // Counted above, not told (gofractally/psibase#2401)
            PSIBASE_LOG(blockLogger, debug) << "Produced block";
            blockContext.reset();
            return head;
         }
         catch (std::exception& e)
         {
            blockContext.reset();
            PSIBASE_LOG(logger, error) << e.what() << std::endl;
            return nullptr;
         }
      }

      // Whether the block being produced may take this transaction as well
      // (ConfigRow::maxBlockSize). False means it belongs in the next block.
      // A transaction no block can take (BlockContext::fitsAlone) is not
      // made to wait either: pushTransaction fails it.
      bool fitsInBlock(const SignedTransaction& trx)
      {
         auto bc = getBlockContext();
         return bc->fits(trx) || !bc->fitsAlone(trx);
      }

      // Applies a transaction from the producer's queue to the block being
      // produced. Returns the transaction if it was deferred instead: it
      // needs service code this node has not compiled yet, and a producer
      // does not compile or wait for a compile here (BlockContext::
      // deferUncompiledCode). The caller offers it again in a later block.
      std::optional<SignedTransaction> pushTransaction(SignedTransaction&& trx)
      {
         auto bc = getBlockContext();
         bc->deferUncompiledCode = true;
         auto restore            = psibase::finally{[&] { bc->deferUncompiledCode = false; }};

         auto             revisionAtBlockStart = getHeadRevision();
         TransactionTrace trace;
         try
         {
            if (bc->needGenesisAction)
               trace.error = "Node is not connected to any psibase network.";
            else
            {
               if (!bc->fitsAlone(trx))
               {
                  // No block can take it. It is failed here, with a trace
                  // for whoever waits on it, instead of being held for a
                  // block it will not fit either (gofractally/psibase#2319).
                  auto id     = sha256(trx.transaction.data(), trx.transaction.size());
                  trace.error = "transaction is " + std::to_string(BlockContext::blockBytes(trx)) +
                                " bytes with its proofs; a block holds at most " +
                                std::to_string(bc->maxBlockSize - bc->startBytes) +
                                " (maxBlockSize)";
                  BOOST_LOG_SCOPED_THREAD_TAG("TransactionId", id);
                  PSIBASE_LOG(logger, info) << "Transaction failed: " << *trace.error;
                  health::transactionFailed();
                  bc->callOnTransaction(id, trace);
                  return std::nullopt;
               }

               BlockContext proofBC{*systemContext, revisionAtBlockStart};
               proofBC.start(bc->current.header.time);

               // All its proofs, by the one function
               // (doc/consensus/claims-build.md, 4.3). THIS DOOR ASKS
               // NOTHING OF THE TRANSACTION FIRST. It asked the count of
               // proofs here, and a count that failed left as this
               // function's own error, which is how a failure of the
               // producer is answered. A refused transaction is one that
               // was not taken: the check answers it so, with its trace
               // for whoever waits (it tells `bc`), and the queue goes on.
               // The node's pre-check is asked through the check too; a
               // failure of that question is the node's own, leaves the
               // check with no trace, and leaves here as this function's
               // error.
               //
               // What the check left is handed to the push, which hands
               // it to the run (G6).
               auto checked = proofBC.verifyProofs(trx, trace, proofWatchdogLimit, bc,
                                                   [&] { return bc->callPreverify(trx); });

               // A TRANSACTION THAT CARRIES SUBJECTIVE DATA IS NOT TAKEN,
               // AND THAT IS NO FAILURE OF THE PRODUCER. A producer sets
               // that data itself when it runs the transaction, and the
               // push refuses one that comes with it
               // (BlockContext::pushTransaction). The refusal is of the
               // transaction, which anyone can send: it is answered here
               // as a transaction that was not taken, and the queue goes
               // on. (It left as this function's own error. The
               // producer's loop over its queue catches nothing, so the
               // error left the node's event loop with it.) Nobody is
               // told by a trace, as the Rust node tells nobody
               // (push_transaction_deferring).
               if (trx.subjectiveData)
               {
                  auto id = sha256(trx.transaction.data(), trx.transaction.size());
                  BOOST_LOG_SCOPED_THREAD_TAG("TransactionId", id);
                  PSIBASE_LOG(logger, info)
                      << "Transaction not taken: it carries subjective data, which a "
                         "producer sets itself";
                  return std::nullopt;
               }

               bc->pushTransaction(std::move(trx), trace, std::nullopt, true, true,
                                   std::move(checked));
            }
         }
         catch (std::bad_alloc&)
         {
            throw;
         }
         catch (TransactionDeferred&)
         {
            // Nothing was applied and the transaction is as it was taken.
            return std::move(trx);
         }
         catch (...)
         {
            // Don't give a false positive
            if (!trace.error)
               throw;
         }
         return std::nullopt;
      }

      std::optional<SignedTransaction> nextTransaction()
      {
         auto bc = getBlockContext();
         if (!bc || bc->needGenesisAction)
            return {};
         auto session = bc->db.startWrite(writer);
         auto result  = bc->callNextTransaction();
         session.commit();
         return result;
      }

      void onChangeNextTransaction(auto&& fn) { dbCallbacks.nextTransaction = fn; }
      void onChangeRunQueue(auto&& fn) { dbCallbacks.runQueue = fn; }
      void onChangeHostConfig(auto&& fn) { dbCallbacks.hostConfig = fn; };
      void onValidateHostConfig(auto&& fn) { dbCallbacks.validateHostConfig = fn; }
      void onChangeShutdown(auto&& fn) { dbCallbacks.shutdown = fn; }
      void onSocketOpen(auto&& fn) { dbCallbacks.socketOpen = fn; }
      void onSocketP2P(auto&& fn) { dbCallbacks.socketP2P = fn; }

      // `usage`: who the message is charged to (the owner of the connection
      // it arrived on); null if nobody is.
      void recvMessage(const Socket&                sock,
                       const std::vector<char>&     data,
                       std::shared_ptr<UsageRecord> usage = nullptr)
      {
         Action action{.service = proxyServiceNum,
                       .rawData = psio::to_pssz(std::tuple(sock.id, data, std::uint32_t{0}))};

         // TODO: This can run concurrently
         BlockContext     bc{*systemContext, systemContext->sharedDatabase.getHead(),
                             systemContext->sharedDatabase.createWriter(), true};
         // Usage metering: the wall clock of handling the message; runs it
         // posts are charged to the same record.
         bc.usage          = usage;
         auto usageStart   = std::chrono::steady_clock::now();
         auto chargeUsage  = psibase::finally{
             [&]
             {
                if (usage)
                   usage->add(UsageField::requestNs,
                              std::chrono::steady_clock::now() - usageStart);
             }};
         TransactionTrace trace;
         try
         {
            auto& atrace = bc.execAsyncExport("recv", std::move(action), trace);
            BOOST_LOG_SCOPED_LOGGER_TAG(bc.trxLogger, "Trace", std::move(trace));
            PSIBASE_LOG(bc.trxLogger, debug) << action.service.str() << "::recv succeeded";
         }
         catch (std::exception& e)
         {
            BOOST_LOG_SCOPED_LOGGER_TAG(bc.trxLogger, "Trace", std::move(trace));
            PSIBASE_LOG(bc.trxLogger, warning)
                << action.service.str() << "::recv failed: " << e.what();
         }
      }

      void setSocket(std::int32_t fd, const std::shared_ptr<Socket>& sock)
      {
         systemContext->sockets->set(*writer, fd, sock);
      }

      std::vector<char> getBlockProof(ConstRevisionPtr revision, BlockNum blockNum)
      {
         Database db{systemContext->sharedDatabase, std::move(revision)};
         auto     session = db.startRead();
         if (auto row = db.kvGet<std::vector<char>>(DbId::blockProof, blockNum))
         {
            return *row;
         }
         else
         {
            return {};
         }
      }

      void onCommit(std::function<void(BlockHeaderState*)> fn) { onCommitFn = std::move(fn); }

      bool isProducing() const { return !!blockContext; }

      // Admission policy only; never changes consensus proof verification.
      void setProofWatchdogLimit(std::chrono::microseconds limit)
      {
         check(limit.count() > 0, "proof watchdog limit must be positive");
         proofWatchdogLimit = limit;
      }


      auto& getLogger() { return logger; }
      auto& getBlockLogger() { return blockLogger; }

      explicit ForkDb(SystemContext*          sc,
                      std::shared_ptr<Prover> prover = std::make_shared<CompoundProver>())
          : prover{std::move(prover)}
      {
         logger.add_attribute("Channel", boost::log::attributes::constant(std::string("chain")));
         blockLogger.add_attribute("Channel",
                                   boost::log::attributes::constant(std::string("block")));
         systemContext = sc;
         writer        = sc->sharedDatabase.createWriter();

         Database db{sc->sharedDatabase, sc->sharedDatabase.getHead()};
         auto     session = db.startRead();
         // (a row that cannot be read: the database is not this version's)
         auto status = readStatusAtOpen(db);
         if (!status || !status->head)
         {
            // Initialize new chain state
            states.emplace();
            head = &states.begin()->second;
            byBlocknumIndex.insert({head->blockNum(), head->blockId()});
            byOrderIndex.insert({head->order(), head->blockId()});
            head->revision = systemContext->sharedDatabase.getHead();
            assert(!!head->revision);
         }
         else
         {
            // Add blocks in [irreversible, head]
            // for now ignore other forks
            auto blockId  = status->head->blockId;
            auto revision = sc->sharedDatabase.getHead();
            do
            {
               // Initialize state
               BlockInfo info = readHead(revision);
               auto [state_iter, _] =
                   states.try_emplace(info.blockId, info, systemContext, revision);
               byOrderIndex.try_emplace(state_iter->second.order(), info.blockId);
               byBlocknumIndex.try_emplace(info.header.blockNum, info.blockId);
               if (!head)
               {
                  head = &state_iter->second;
                  assert(!!head->revision);
                  PSIBASE_LOG_CONTEXT_BLOCK(logger, info.header, info.blockId);
                  PSIBASE_LOG(logger, debug) << "Read head block";
               }

               // load block
               auto block = db.getBlock(info.header.blockNum);
               if (!block)
               {
                  break;
               }
               auto proof = db.kvGet<std::vector<char>>(DbId::blockProof, info.header.blockNum);
               if (!proof)
               {
                  proof.emplace();
               }
               // With the proof of irreversibility that was kept with it
               // (keepProof), if it has one: a block that ends a change of
               // producers is refused without (gofractally/psibase#2469)
               blocks.try_emplace(info.blockId,
                                  SignedBlock{*block, *proof, getBlockData(info.blockId)});

               // Find the previous block
               blockId  = info.header.previous;
               revision = sc->sharedDatabase.getRevision(*this->writer, blockId);
            } while (revision);
            const auto& info = states.begin()->second.info;
            PSIBASE_LOG_CONTEXT_BLOCK(logger, info.header, info.blockId);
            PSIBASE_LOG(logger, debug) << "Read last committed block";
         }
         // Initialize AuthState. This is a separate step because it needs
         // to run forwards, while the blocks are loaded in reverse order.
         {
            BlockHeaderState* prev = nullptr;
            for (auto& [id, state] : states)
            {
               if (prev)
               {
                  state.initAuthState(systemContext, writer, *prev);
               }
               else
               {
                  state.loadAuthState(systemContext, writer);
               }
               prev = &state;
            }
         }
         // TODO: if this doesn't exist, the database is corrupt
         assert(!byBlocknumIndex.empty());
         commitIndex = byBlocknumIndex.begin()->first;
         currentTerm = head->info.header.term;

         // If the block log is truncated, find where it starts
         if (auto row = sc->sharedDatabase.kvGetSubjective(*writer, LogTruncateRow::db,
                                                           psio::to_key(logTruncateKey())))
         {
            logStart = psio::from_pssz<LogTruncateRow>(*row).start;
         }

         systemContext->sharedDatabase.setCallbacks(&dbCallbacks);
         publishHealthHead(head);
      }
      ~ForkDb() { systemContext->sharedDatabase.setCallbacks(nullptr); }

      BlockContext* getBlockContext()
      {
         if (blockContext)
         {
            return &*blockContext;
         }
         else
         {
            return nullptr;
         }
      }
      ConstRevisionPtr getHeadRevision() { return head->revision; }

      std::vector<char> sign(std::span<char> data, const Claim& claim)
      {
         return prover.prove(data, claim);
      }

      // Attesting delta sets (doc/consensus/delta-set-attestation.md,
      // sections 2 and 3): what this node holds for the blocks it makes,
      // and what its head says of the sets. The twins of
      // hold_delta_commit to delta_attest_for_block in
      // rust/node/psinode-native/src/fork_db.rs.

      // A commit for the blocks this node makes (its own, or one that
      // came from a peer: message 48 is not signed and any peer sends
      // it).
      //
      // It is held only if it verifies now as C1 asks of a block that
      // follows the head: the producer has a key there and the signature
      // over the 60 bytes verifies with it. So what is held of a
      // (producer, checkpoint) is that producer's own word, and a commit
      // anybody made up cannot take the place of the real one. (A block
      // checks C1 again when it takes the commit.) What does not verify
      // now is not held, also when it would verify later (the producer's
      // new key is not at this node's head yet): the producer offers its
      // commit again until it is in an irreversible block (blocknet,
      // offer_own_delta_commits_again), so nothing has to be kept on
      // trust.
      //
      // A producer signs a commit again when its key changes before the
      // commit is in the chain. So one held for the producer and the
      // checkpoint gives way to another only when the held one was
      // verified under a claim that is not the producer's at the head any
      // more (it can enter no block now) and the new one verifies. A held
      // commit that is still good is never replaced, whatever comes.
      //
      // True: held. False: one of this producer for this checkpoint is
      // held already and is still good, or this is the one held (this
      // one is not looked at). Throws: refused, and why.
      bool holdDeltaCommit(DeltaCommit commit)
      {
         bool replaces = false;
         auto same     = [&](const auto& of)
         { return of.producer == commit.producer && of.through == commit.through; };
         if (auto held = std::ranges::find_if(deltaCommitsHeld, same);
             held != deltaCommitsHeld.end())
         {
            if (*held == commit)
               return false;
            const auto under = std::ranges::find_if(deltaCommitsHeldUnder, same);
            const auto now   = deltaCommitClaim(*head, commit.producer);
            if (under == deltaCommitsHeldUnder.end() || !now || under->claim == *now)
               return false;
            replaces = true;
         }
         // The checks that cost nothing first. What a reveal has closed is
         // of no use to any block; a checkpoint is a block that is
         // irreversible (C2), so one above this node's head is not one
         // yet (its producer offers the commit again).
         const auto of = "delta commit of " + commit.producer.str() + ": ";
         if (deltaRevealedAtHead() >= commit.through)
            throw std::runtime_error(of + "a set at or after block " +
                                     std::to_string(commit.through) + " is revealed");
         if (commit.through > head->blockNum())
            throw std::runtime_error(of + "block " + std::to_string(commit.through) +
                                     " is above this node's head");
         if (!deltaCommitClaim(*head, commit.producer))
            throw std::runtime_error(of + "not a producer at this node's head");
         auto unverified = std::ranges::find_if(
             deltaCommitsUnverified, [&](const auto& entry) { return entry.first == commit.producer; });
         if (unverified != deltaCommitsUnverified.end() &&
             unverified->second >= deltaAttest::maxUnverifiedABlock)
            throw std::runtime_error(of + std::to_string(unverified->second) +
                                     " in its name did not verify since the last block; no more "
                                     "are looked at until the next");
         try
         {
            validateDeltaCommitSignature(head, commit);
         }
         catch (std::exception& e)
         {
            if (unverified != deltaCommitsUnverified.end())
               ++unverified->second;
            else
            {
               // (said once a producer a block)
               PSIBASE_LOG(logger, warning)
                   << "A delta commit of " << commit.producer.str() << " for block "
                   << commit.through << " is dropped: " << e.what();
               deltaCommitsUnverified.emplace_back(commit.producer, 1);
            }
            throw;
         }
         // What a node holds of a producer is bounded as the rows are: the
         // commits to its newest checkpoints. (While nothing is revealed
         // every checkpoint adds one of each producer.)
         const auto producer = commit.producer;
         if (replaces)
         {
            PSIBASE_LOG(logger, info)
                << "The delta commit of " << producer.str() << " for block " << commit.through
                << " held under the key it had is replaced by one under the key it has";
            std::erase_if(deltaCommitsHeld, same);
         }
         std::erase_if(deltaCommitsHeldUnder, same);
         if (auto claim = deltaCommitClaim(*head, producer))
            deltaCommitsHeldUnder.push_back({producer, commit.through, std::move(*claim)});
         deltaCommitsHeld.push_back(std::move(commit));
         std::size_t count  = 0;
         BlockNum    lowest = std::numeric_limits<BlockNum>::max();
         for (const auto& held : deltaCommitsHeld)
         {
            if (held.producer == producer)
            {
               ++count;
               lowest = std::min(lowest, held.through);
            }
         }
         if (count > deltaAttest::maxOpenCommits)
            std::erase_if(deltaCommitsHeld, [&](const DeltaCommit& held)
                          { return held.producer == producer && held.through == lowest; });
         return true;
      }

      // Whether the commit of `producer` for `through` needs no more
      // offering: the state of the chain's irreversible block has it, or
      // a reveal there has closed the checkpoint.
      bool deltaCommitIsSettled(AccountNumber producer, BlockNum through)
      {
         auto state = get_state(get_block_id(commitIndex));
         if (!state || !state->revision)
            return false;
         const auto held = deltaAttestAt(state->revision);
         if (held.revealed && held.revealed->through >= through)
            return true;
         return std::ranges::any_of(held.commits, [&](const DeltaCommitRow& row)
                                    { return row.producer == producer && row.through == through; });
      }

      // The checkpoint of the set revealed last in the state at the head
      // (0: none)
      BlockNum deltaRevealedAtHead()
      {
         const auto& revealed = deltaAttestOfHead().revealed;
         return revealed ? revealed->through : 0;
      }

      // A set this node made: it knows the id. Nothing is checked (it is
      // this node's own merge). False if it knew it already.
      bool knowDeltaSet(const DeltaSetRef& set)
      {
         if (std::ranges::find(deltaSetsKnown, set) != deltaSetsKnown.end())
            return false;
         deltaSetsKnown.push_back(set);
         boundDeltaSetsKnown();
         return std::ranges::find(deltaSetsKnown, set) != deltaSetsKnown.end();
      }

      // The id of a set a peer says a block can reveal (message 49: not
      // signed, from any peer). It is kept only if a producer's commit
      // vouches for it: the checkpoint is above the revealed one, and a
      // commit for it, in the state at the head or held here (so
      // verified, C1), is the hash of this id with its producer and the
      // checkpoint. A made-up checkpoint or id has no such commit and is
      // not stored. Several ids for one checkpoint may be known (no more
      // than it has commits): a wrong one does not take the place of the
      // right one, and a block reveals the one C5 allows.
      //
      // True: kept. False: known already. Throws: refused, and why.
      bool learnDeltaSet(const DeltaSetRef& set)
      {
         if (std::ranges::find(deltaSetsKnown, set) != deltaSetsKnown.end())
            return false;
         const auto& atHead = deltaAttestOfHead();
         const auto  of     = "the id of the delta set at block " + std::to_string(set.through) + ": ";
         if (atHead.revealed && atHead.revealed->through >= set.through)
            throw std::runtime_error(of + "a set at or after it is revealed");
         auto vouches = [&](AccountNumber producer, const Checksum256& commit)
         { return deltaCommitHash(set.id, producer, set.through) == commit; };
         const bool vouched =
             std::ranges::any_of(*atHead.commits,
                                 [&](const DeltaCommitRow& row) {
                                    return row.through == set.through &&
                                           vouches(row.producer, row.commit);
                                 }) ||
             std::ranges::any_of(deltaCommitsHeld, [&](const DeltaCommit& held) {
                return held.through == set.through && vouches(held.producer, held.commit);
             });
         if (!vouched)
            throw std::runtime_error(of + "no commit this node has is to it");
         deltaSetsKnown.push_back(set);
         boundDeltaSetsKnown();
         return std::ranges::find(deltaSetsKnown, set) != deltaSetsKnown.end();
      }

      // Forgets what is of no use to any block any more: commits and ids
      // at or below the checkpoint revealed in the state at the head, and
      // commits of an account that has no key to commit with at the head.
      // Every node does this after each block, whether it makes blocks or
      // not; what it holds is then at most 16 commits a producer and the
      // ids of 16 checkpoints.
      void forgetClosedDeltaAttest()
      {
         deltaCommitsUnverified.clear();
         if (deltaCommitsHeld.empty() && deltaSetsKnown.empty())
            return;
         const auto revealed = deltaRevealedAtHead();
         std::erase_if(deltaCommitsHeld,
                       [&](const DeltaCommit& held) { return held.through <= revealed; });
         std::erase_if(deltaSetsKnown,
                       [&](const DeltaSetRef& known) { return known.through <= revealed; });
         std::erase_if(deltaCommitsHeld, [&](const DeltaCommit& held)
                       { return !deltaCommitClaim(*head, held.producer); });
         std::erase_if(
             deltaCommitsHeldUnder,
             [&](const DeltaCommitHeldUnder& under)
             {
                return std::ranges::none_of(
                    deltaCommitsHeld, [&](const DeltaCommit& held)
                    { return held.producer == under.producer && held.through == under.through; });
             });
         std::erase_if(deltaWithinChangeSaid,
                       [&](BlockNum through) { return through <= revealed; });
      }

      // This node's commit to the set `id` at `through`, as `producer`,
      // signed with its key for `claim`. Throws if it has no such key.
      DeltaCommit makeDeltaCommit(AccountNumber      producer,
                                  const Claim&       claim,
                                  BlockNum           through,
                                  const Checksum256& id)
      {
         const auto commit = deltaCommitHash(id, producer, through);
         const auto data   = deltaCommitSigned(producer, through, commit);
         return deltaAttest::makeCommit(producer, through, id, prover.prove(data, claim));
      }

      // The row of attested delta sets in the state at the head: the set
      // revealed last, the set attested last, and the blocks that
      // revealed them
      DeltaAttestRow deltaAttestRowAtHead()
      {
         Database                  db{systemContext->sharedDatabase, head->revision};
         auto                      session = db.startRead();
         deltaAttest::DatabaseRows rows{db};
         return deltaAttest::state(rows);
      }

      // What the state at a revision holds of attesting delta sets: the
      // set revealed last, and the commits
      struct DeltaAttestHeld
      {
         std::optional<DeltaSetRef>  revealed;
         std::vector<DeltaCommitRow> commits;
      };
      DeltaAttestHeld deltaAttestAt(ConstRevisionPtr revision)
      {
         Database                  db{systemContext->sharedDatabase, std::move(revision)};
         auto                      session = db.startRead();
         deltaAttest::DatabaseRows rows{db};
         return {deltaAttest::state(rows).revealed, deltaAttest::commits(rows)};
      }
      DeltaAttestHeld deltaAttestAtHead() { return deltaAttestAt(head->revision); }

      // What C9 goes by, at the head: whether the state after the head
      // block has a change of the producers pending (the status row as
      // the block left it, before a block that follows promotes), and the
      // ranges of blocks within a change that the state records.
      std::pair<bool, std::vector<ProducerChangeBlocks>> deltaAttestChangesAtHead()
      {
         Database                  db{systemContext->sharedDatabase, head->revision};
         auto                      session = db.startRead();
         auto                      status  = db.kvGet<StatusRow>(StatusRow::db, statusKey());
         deltaAttest::DatabaseRows rows{db};
         return {status && status->consensus.next.has_value(), deltaAttest::state(rows).changes};
      }

      // deltaCommitClaim for a block that follows the head
      std::optional<Claim> deltaCommitClaimAtHead(AccountNumber producer)
      {
         return deltaCommitClaim(*head, producer);
      }

      // Whether the commits in the state at the head let a block reveal
      // `set` (C5)
      bool deltaSetRevealable(const DeltaSetRef& set)
      {
         Database                  db{systemContext->sharedDatabase, head->revision};
         auto                      session = db.startRead();
         deltaAttest::DatabaseRows rows{db};
         auto                      names = [](const ProducerSet& set)
         {
            std::vector<AccountNumber> result;
            for (const auto& [name, claim] : set.activeProducers)
               result.push_back(name);
            return result;
         };
         const auto                                current = names(*head->producers);
         std::optional<std::vector<AccountNumber>> next;
         if (head->nextProducers)
            next = names(*head->nextProducers);
         deltaAttest::Producers producers{.current = current};
         if (next)
            producers.next = std::span<const AccountNumber>{*next};
         try
         {
            deltaAttest::checkReveal(rows, producers, set);
            return true;
         }
         catch (std::exception&)
         {
            return false;
         }
      }

      // The commits this node holds, the sets it knows the id of, and the
      // sets that became attested (the block that reveals them became
      // irreversible) with that block's number, which the node takes
      const std::vector<DeltaCommit>& getDeltaCommitsHeld() const { return deltaCommitsHeld; }
      // For tests: a leader that leaves out of its blocks what it holds
      // (no commit, no reveal), and a node that loses the commits it
      // holds
      bool deltaAttestLeftOut = false;
      void loseDeltaCommitsHeld() { deltaCommitsHeld.clear(); }
      // For tests: starting a block fails with this error.
      std::optional<std::string> startBlockFails;

      const std::vector<DeltaSetRef>& getDeltaSetsKnown() const { return deltaSetsKnown; }
      std::vector<std::pair<BlockNum, DeltaSetRef>> takeDeltaSetsAttested()
      {
         return std::exchange(deltaSetsAttested, {});
      }

      // Verifies a signature on a message associated with a block.
      void verify(const Checksum256&       blockId,
                  std::span<char>          data,
                  AccountNumber            producer,
                  const Claim&             claim,
                  const std::vector<char>& signature)
      {
         auto stateIter = states.find(blockId);
         check(stateIter != states.end(), "Unknown block");
         // TODO: if the producer has the same key but the authServices changed, should
         // we check the signature twice?
         verify(stateIter->second.getListed(producer, claim), data, claim, signature);
      }

      // Verifies a signature of a message that names no block: at the
      // head, in the auth state of the producer set in which `producer`
      // has `claim` (the current set, or the next while a change is
      // pending), as the function above does at a block. While a change
      // is pending, a claim of the next set can need a verify service
      // that only the next set's auth state has. A producer or a claim
      // that is in neither set is refused.
      void verifyAtHead(std::span<const char>    data,
                        AccountNumber            producer,
                        const Claim&             claim,
                        const std::vector<char>& signature)
      {
         verify(head->getListed(producer, claim), data, claim, signature);
      }

      // For a test: under the next call of a verify service (verify,
      // below) the engine fails (TransactionContext::engineFailsNext), or
      // the store fails under the first row the call reads
      // (Database::failNextStoreCall).
      enum class VerifyFault
      {
         none,
         engine,
         store,
      };
      VerifyFault verifyFault = VerifyFault::none;

      void verify(ListedState              listed,
                  std::span<const char>    data,
                  const Claim&             claim,
                  const std::vector<char>& signature)
      {
         BlockContext verifyBc(*systemContext, std::move(listed.revision));
         VerifyProver prover{verifyBc, std::move(listed.services), signature};
         if (verifyFault != VerifyFault::none) [[unlikely]]
         {
            if (verifyFault == VerifyFault::engine)
               prover.engineFailsNext = true;
            else
               verifyBc.db.failNextStoreCall();
            verifyFault = VerifyFault::none;
         }
         try
         {
            prover.prove(data, claim);
         }
         catch (...)
         {
            // What the call ended with, as a caller sees it that must
            // tell a failure of this node from the verify service's
            // answer (blockDataNotChecked): a failure of the store as
            // StoreFailure, the engine's own failure as EngineFailure,
            // everything else (the service's refusal, a trap, a service
            // that is not there) as it is.
            if (verifyBc.db.storeFailed())
            {
               std::string what = "the store failed";
               try
               {
                  throw;
               }
               catch (const std::exception& e)
               {
                  what = e.what();
               }
               catch (...)
               {
               }
               throw StoreFailure(what);
            }
            rethrowForIndexThread();
         }
      }

      BlockInfo readHead(ConstRevisionPtr revision)
      {
         Database db{systemContext->sharedDatabase, std::move(revision)};
         auto     session = db.startRead();
         auto     status  = db.kvGet<StatusRow>(StatusRow::db, statusKey());
         check(status && status->head, "Missing head");
         return *status->head;
      }

      BlockNum getLogStart() const { return logStart; }

     private:
      // What the block this node is about to make is offered: the held
      // commits whose signature verifies with the producer's key as the
      // head has it (C1), and the known sets. What a reveal has closed is
      // forgotten here, and what is held for a checkpoint within a change
      // of the producers is left out (and stays held). Nothing held and
      // nothing known: nothing.
      std::optional<BlockContext::OfferedForAttest> deltaAttestForBlock(BlockContext& bc)
      {
         if (deltaAttestLeftOut || (deltaCommitsHeld.empty() && deltaSetsKnown.empty()))
            return std::nullopt;
         deltaAttest::DatabaseRows rows{bc.db};
         if (auto revealed = deltaAttest::state(rows).revealed)
         {
            std::erase_if(deltaCommitsHeld, [&](const DeltaCommit& held)
                          { return held.through <= revealed->through; });
            std::erase_if(deltaSetsKnown,
                          [&](const DeltaSetRef& known) { return known.through <= revealed->through; });
         }
         // C9: a checkpoint within a change of the producers is not
         // attested. The block would refuse a commit for it, so it is
         // left out; said once a checkpoint.
         std::vector<std::pair<BlockNum, ProducerChangeBlocks>> within;
         auto                                                   isWithin = [&](BlockNum through)
         {
            return std::ranges::any_of(within,
                                       [&](const auto& found) { return found.first == through; });
         };
         for (const auto& held : deltaCommitsHeld)
         {
            if (isWithin(held.through))
               continue;
            if (auto change = deltaAttest::changeAround(rows, held.through))
               within.emplace_back(held.through, *change);
         }
         for (const auto& [through, change] : within)
         {
            if (std::ranges::find(deltaWithinChangeSaid, through) == deltaWithinChangeSaid.end())
            {
               const auto held = std::ranges::count_if(deltaCommitsHeld,
                                                       [&, through = through](const DeltaCommit& c)
                                                       { return c.through == through; });
               PSIBASE_LOG(logger, info)
                   << "Delta commits for block " << through
                   << " are left out of this node's blocks (" << held
                   << " held): the block is within a change of the producers that began at block "
                   << change.first << ", so its set is not attested";
               deltaWithinChangeSaid.push_back(through);
            }
         }
         BlockContext::OfferedForAttest offered;
         std::erase_if(deltaCommitsHeld,
                       [&](const DeltaCommit& held)
                       {
                          if (isWithin(held.through))
                             return false;
                          // (one the chain has already: kept until a reveal
                          // closes it, for another fork, and not verified
                          // again for this block)
                          if (deltaAttest::hasCommit(rows, held.through, held.producer))
                             return false;
                          try
                          {
                             validateDeltaCommitSignature(head, held);
                          }
                          catch (std::exception& e)
                          {
                             PSIBASE_LOG(logger, warning)
                                 << "A delta commit of " << held.producer.str() << " for block "
                                 << held.through << " is dropped: " << e.what();
                             return true;
                          }
                          offered.commits.push_back(held);
                          return false;
                       });
         offered.known = deltaSetsKnown;
         return offered;
      }

      // Attesting delta sets. The commits this node holds for the blocks
      // it makes: its own and those other producers sent it, until a set
      // at or after their checkpoint is revealed.
      std::vector<DeltaCommit> deltaCommitsHeld;
      // The claim each held commit verified with when it was taken. A
      // producer whose key changes signs its commits again: the one held
      // under the claim it had gives way to one that verifies under the
      // claim it has (holdDeltaCommit).
      struct DeltaCommitHeldUnder
      {
         AccountNumber producer;
         BlockNum      through;
         Claim         claim;
      };
      std::vector<DeltaCommitHeldUnder> deltaCommitsHeldUnder;
      // The checkpoints within a change of the producers whose held
      // commits this node has said it leaves out of its blocks
      std::vector<BlockNum> deltaWithinChangeSaid;
      // Commits in a producer's name that came and did not verify since
      // the last block (deltaAttest::maxUnverifiedABlock)
      std::vector<std::pair<AccountNumber, std::uint32_t>> deltaCommitsUnverified;
      // What the state at a head says of attesting (the head's id, the
      // set revealed, the commits): read once a head for the checks of
      // what arrives
      struct DeltaAttestOfHead
      {
         Checksum256                                        head;
         std::optional<DeltaSetRef>                         revealed;
         std::shared_ptr<const std::vector<DeltaCommitRow>> commits;
      };
      std::optional<DeltaAttestOfHead> deltaAttestOfHeadRead;
      const DeltaAttestOfHead&         deltaAttestOfHead()
      {
         if (!deltaAttestOfHeadRead || deltaAttestOfHeadRead->head != head->blockId())
         {
            auto held = deltaAttestAtHead();
            deltaAttestOfHeadRead.emplace(DeltaAttestOfHead{
                head->blockId(), held.revealed,
                std::make_shared<const std::vector<DeltaCommitRow>>(std::move(held.commits))});
         }
         return *deltaAttestOfHeadRead;
      }
      // The known sets are those of the newest maxKnownCheckpoints
      // checkpoints
      void boundDeltaSetsKnown()
      {
         std::vector<BlockNum> checkpoints;
         for (const auto& known : deltaSetsKnown)
            checkpoints.push_back(known.through);
         std::ranges::sort(checkpoints);
         checkpoints.erase(std::unique(checkpoints.begin(), checkpoints.end()), checkpoints.end());
         if (checkpoints.size() > deltaAttest::maxKnownCheckpoints)
         {
            const auto lowestKept = checkpoints[checkpoints.size() - deltaAttest::maxKnownCheckpoints];
            std::erase_if(deltaSetsKnown,
                          [&](const DeltaSetRef& known) { return known.through < lowestKept; });
         }
      }
      // The sets this node knows the id of: those its merge thread made,
      // and those a producer told it (DeltaReveal; held to the commits in
      // the state by hashing before it is used).
      std::vector<DeltaSetRef> deltaSetsKnown;
      // Sets that became attested, with the number of the block that
      // revealed them, for the node to report
      std::vector<std::pair<BlockNum, DeltaSetRef>> deltaSetsAttested;
      // TODO: Use command line argument (read from database?, rearrange so services can set it explicitly?)
      std::chrono::microseconds                                 proofWatchdogLimit{200000};
      std::optional<BlockContext>                               blockContext;
      SystemContext*                                            systemContext = nullptr;
      WriterPtr                                                 writer;
      CheckedProver                                             prover;
      BlockNum                                                  commitIndex = 1;
      BlockNum                                                  logStart    = 0;
      TermNum                                                   currentTerm = 1;
      BlockHeaderState*                                         head        = nullptr;
      std::map<Checksum256, psio::shared_pssz<SignedBlock>> blocks;
      // The stored form of some of `blocks`: of those that came in parts,
      // were written or were sent in parts
      std::map<Checksum256, StoredRow> storedRows;
      // What names the state delta of some of `blocks`; the rest are in
      // their files
      std::map<Checksum256, StateDeltaRef> deltaRefs;
      std::map<Checksum256, BlockHeaderState>                   states;

      std::map<decltype(std::declval<BlockHeaderState>().order()), Checksum256> byOrderIndex;
      std::map<BlockNum, Checksum256>                                           byBlocknumIndex;

      std::function<void(BlockHeaderState*)> onCommitFn;
      DatabaseCallbacks                      dbCallbacks;

      loggers::common_logger logger;
      loggers::common_logger blockLogger;
   };
}  // namespace psibase
